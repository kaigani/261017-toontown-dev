//! The pictures of a particle block's sprites for a view (`docs/canvas-format.md` §25.6; M7 C7.3b, design note
//! `reviews/M7-design-particles-window.md` §4): each sprite once, drawn by the final renderer, all in one sheet with its
//! halvings, which the view lays at the places of [`crate::particle_view`].
//!
//! They are drawn off the document thread ([`crate::offload`]), and the kernel keeps none.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tt_model::entities::palette::{SwatchKind, SwatchValue};
use tt_persist::container::Blobs;
use tt_registry::CommandError;
use tt_render::scope::{Batch, Node, Stamp, Variant};
use tt_render::{El, Item, Paint};
use tt_vector::geom::P;

use crate::commands::draw_render::Builder;
use crate::commands::render;
use crate::commands::render_list::Picture;
use crate::offload::Work;
use crate::particle_view::{Kept, Shown, hex, read_stamp};
use crate::particles::{self, Sprites, Swarm};
use crate::planar::SharedCache;

/// Most bytes of one sheet, its halvings included.
pub const MAX_SHEET_BYTES: u64 = 64 * 1024 * 1024;
/// Most steps of a sheet's scale either way from one texel a drawing unit.
pub const MAX_STEP: i32 = 20;
/// The longest side of a sheet: what every device takes.
const MAX_SIDE: u32 = 4096;
/// A sheet and its halvings.
const LEVELS: u32 = 4;
/// What a sprite's cell begins and ends on, so that it does in every halving.
const GRID: u32 = 1 << (LEVELS - 1);
/// Most colours being chosen in one request.
pub const MAX_HELD: usize = 16;
/// Clear texels around a sprite: two of the last halving.
const MARGIN: u32 = 2 * GRID;

/// What the window asks for: the sprites of one artwork of a view's scene answer.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SpritesRequest {
    /// The Camera view.
    pub view_id: String,
    /// The draw's `sprites`.
    pub sprites: String,
    /// The scale asked for: the square root of two to this power, in texels a drawing unit.
    pub step: i32,
    /// The most bytes of pixels. The scale is lowered a step at a time until they suffice.
    pub most_bytes: u64,
    /// The colours being chosen in the colour editor, with their values before the release.
    #[serde(default)]
    pub held: Vec<HeldColour>,
    /// The scene answer's `opening`.
    pub opening: u64,
}

/// A colour being chosen in the colour editor.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeldColour {
    /// The colour.
    pub colour: String,
    /// `{rgba}` or `{stops}`, as a swatch's value (03 §13.2).
    pub value: Value,
}

/// A sprite's cell in the sheet.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Cell {
    /// Left, top, width and height in texels, its margin included; all 0 for a sprite that draws nothing.
    rect: [u32; 4],
    /// Where the sprite's origin lies, in texels.
    origin: [f64; 2],
}

/// The pictures of an artwork's sprites.
#[derive(Debug)]
pub struct SpriteSheet {
    opening: u64,
    stamp: u64,
    step: i32,
    soft: bool,
    /// The sprites are the scene's own drawings, in its palettes' colours.
    own: bool,
    size: [u32; 2],
    cells: Vec<Cell>,
    /// The levels one after another, each premultiplied RGBA8.
    pixels: Vec<Vec<u8>>,
}

const MAGIC: &[u8; 4] = b"TTSP";
const HEADER: usize = 64;
const CELL: usize = 16;

impl SpriteSheet {
    /// The binary answer (`docs/canvas-format.md` §25.6): little-endian, a header of 64 bytes, 16 bytes for each
    /// sprite, then the pixels of each level.
    #[must_use]
    pub fn to_bytes(&self, generation: u64) -> Vec<u8> {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let total = HEADER + self.cells.len() * CELL + self.pixels.iter().map(Vec::len).sum::<usize>();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&1u32.to_le_bytes());
        for n in [generation, self.opening, self.stamp] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.extend_from_slice(&self.step.to_le_bytes());
        let flags = u32::from(self.soft) | u32::from(self.own) << 1;
        for n in [flags, self.size[0], self.size[1], LEVELS, count(self.cells.len())] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        out.extend_from_slice(&u64::try_from(total).unwrap_or(u64::MAX).to_le_bytes());
        for c in &self.cells {
            for n in c.rect {
                // A side is at most `MAX_SIDE`.
                out.extend_from_slice(&u16::try_from(n).unwrap_or(u16::MAX).to_le_bytes());
            }
            for v in c.origin {
                out.extend_from_slice(&(v as f32).to_le_bytes());
            }
        }
        for level in &self.pixels {
            out.extend_from_slice(level);
        }
        out
    }
}

/// Checks a request and takes what its sheet is drawn from.
///
/// # Errors
/// `arg.invalid`; `canvas.stale` when the artwork is of neither of the view's last two answers.
pub(crate) fn plan(
    r: &SpritesRequest,
    (opening, kept): (u64, Option<&Kept>),
    blobs: Option<Blobs>,
    cache: SharedCache,
) -> Result<Work<SpriteSheet>, CommandError> {
    let bad = |pointer: &str, why: String| {
        CommandError::with_details(tt_registry::codes::ARG_INVALID, why, json!({ "pointer": pointer }))
    };
    if !(-MAX_STEP..=MAX_STEP).contains(&r.step) {
        return Err(bad("/step", format!("a sheet's step is -{MAX_STEP} to {MAX_STEP}, not {}", r.step)));
    }
    if !(1..=MAX_SHEET_BYTES).contains(&r.most_bytes) {
        return Err(bad("/mostBytes", format!("a sheet holds 1 to {MAX_SHEET_BYTES} bytes, not {}", r.most_bytes)));
    }
    let chosen = chosen(&r.held, &bad)?;
    let stamp = read_stamp(&r.sprites).ok_or_else(|| bad("/sprites", format!("`{}` is not a stamp", r.sprites)))?;
    let found = kept.filter(|_| r.opening == opening).and_then(|k| k.artwork(stamp));
    let (shown, swarm) = found.ok_or_else(|| {
        CommandError::with_details("canvas.stale", "the view shows other particles by now", json!({}))
    })?;
    let (shown, swarm) = (Arc::clone(shown), swarm.clone());
    let (step, most) = (r.step, r.most_bytes);
    Ok(Box::new(move || {
        let (variants, work) = drawn(&shown, &swarm, (blobs.as_ref(), chosen), &cache)?;
        let soft = !variants.is_empty() && variants.iter().all(|v| v.cut.is_none() && soft(&v.items));
        let (step, size, cells) = fitted(&variants, step, most).ok_or_else(|| {
            CommandError::with_details(
                tt_registry::codes::LIMIT_EXCEEDED,
                format!("the block's {} sprites need more than {most} bytes at any scale", variants.len()),
                json!({ "limit": "spriteBytes", "maximum": most, "sprites": hex(stamp) }),
            )
        })?;
        let pixels = levels(variants, size, &cells, (scale(step), work))?;
        let own = matches!(swarm.sprites, Sprites::Drawings(_));
        Ok(SpriteSheet { opening, stamp, step, soft, own, size, cells, pixels })
    }))
}

/// The values of the colours being chosen.
fn chosen(
    held: &[HeldColour],
    bad: &dyn Fn(&str, String) -> CommandError,
) -> Result<Vec<(String, SwatchValue)>, CommandError> {
    if held.len() > MAX_HELD {
        return Err(bad("/held", format!("at most {MAX_HELD} colours are held at once, not {}", held.len())));
    }
    let value = |(i, h): (usize, &HeldColour)| {
        let at = format!("/held/{i}/value");
        let kind = if h.value.get("stops").is_some() { SwatchKind::LinearGradient } else { SwatchKind::Solid };
        let value = tt_colour::value::value(kind, &h.value, &at).map_err(|e| bad(&e.pointer, e.message))?;
        Ok((h.colour.clone(), value))
    };
    held.iter().enumerate().map(value).collect()
}

/// The sprites as the final renderer draws them, without the effects' colours, and the work that took.
fn drawn(
    shown: &Shown,
    s: &Swarm,
    (blobs, chosen): (Option<&Blobs>, Vec<(String, SwatchValue)>),
    cache: &SharedCache,
) -> Result<(Vec<Variant>, u64), CommandError> {
    let mut b = Builder::in_drawing_units(&shown.doc, blobs, shown.styles.clone(), 0);
    b.choosing(chosen);
    let pictures = particles::pictures(&mut b, &shown.doc, cache, &s.sprites)?;
    let broken = particles::broken(&shown.doc, cache, &s.sprites, &s.input)?;
    Ok((particles::variants(pictures, broken.as_ref()), b.work()))
}

/// The texels a drawing unit at a step.
fn scale(step: i32) -> f64 {
    let odd = if step.rem_euclid(2) == 1 { std::f64::consts::SQRT_2 } else { 1.0 };
    2f64.powi(step.div_euclid(2)) * odd
}

/// The greatest step up to `step` whose sheet takes at most `most` bytes, its size and its cells.
fn fitted(variants: &[Variant], step: i32, most: u64) -> Option<(i32, [u32; 2], Vec<Cell>)> {
    let boxes: Vec<Option<[f64; 4]>> = variants.iter().map(Variant::bounds).collect();
    (-MAX_STEP..=step).rev().find_map(|step| {
        let (size, cells) = packed(&boxes, scale(step))?;
        (bytes(size) <= most).then_some((step, size, cells))
    })
}

/// The bytes of a sheet with its halvings.
fn bytes([w, h]: [u32; 2]) -> u64 {
    (0..LEVELS).map(|k| u64::from(w >> k) * u64::from(h >> k) * 4).sum()
}

/// Lays the cells of sprites with these boxes in rows, the tallest first; `None` past [`MAX_SIDE`].
fn packed(boxes: &[Option<[f64; 4]>], scale: f64) -> Option<([u32; 2], Vec<Cell>)> {
    let whole = |v: f64| (v.is_finite() && v.abs() < f64::from(MAX_SIDE) * 64.0).then_some(v as i64);
    let mut cells = Vec::with_capacity(boxes.len());
    for b in boxes {
        let Some([x0, y0, x1, y1]) = *b else {
            cells.push(Cell::default());
            continue;
        };
        let (left, top) = (whole((x0 * scale).floor())?, whole((y0 * scale).floor())?);
        let side = |from: i64, to: f64| {
            let texels = u32::try_from(whole((to * scale).ceil())? - from).ok()?.max(1);
            Some((texels + 2 * MARGIN).next_multiple_of(GRID)).filter(|n| *n <= MAX_SIDE)
        };
        let rect = [0, 0, side(left, x1)?, side(top, y1)?];
        cells.push(Cell { rect, origin: [left, top].map(|v| f64::from(MARGIN) - v as f64) });
    }
    let area: u64 = cells.iter().map(|c| u64::from(c.rect[2]) * u64::from(c.rect[3])).sum();
    let widest = cells.iter().map(|c| c.rect[2]).max().unwrap_or(0).max(GRID);
    // About square, a little wider than its area asks for, since rows leave gaps.
    let square = ((area as f64 * 1.1).sqrt().ceil() as u32).next_multiple_of(GRID);
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by_key(|i| (std::cmp::Reverse(cells.get(*i).map(|c| c.rect[3])), *i));
    for width in [square.clamp(widest, MAX_SIDE), MAX_SIDE] {
        let (mut x, mut y, mut row, mut used) = (0, 0, 0, GRID);
        for i in &order {
            let Some(c) = cells.get_mut(*i) else { continue };
            let [.., w, h] = c.rect;
            // A sprite that draws nothing has no place: its cell stays all 0, its origin too (ruling G-63 item 3).
            if w == 0 {
                continue;
            }
            if x + w > width {
                (x, y, row) = (0, y + row, 0);
            }
            c.rect = [x, y, w, h];
            x += w;
            row = row.max(h);
            used = used.max(x);
        }
        let height = (y + row).max(GRID);
        if height <= MAX_SIDE {
            for c in cells.iter_mut().filter(|c| c.rect[2] > 0) {
                c.origin = [c.origin[0] + f64::from(c.rect[0]), c.origin[1] + f64::from(c.rect[1])];
            }
            return Some(([used, height], cells));
        }
    }
    None
}

/// Draws every cell at each level: a halving is drawn again, never averaged.
fn levels(
    variants: Vec<Variant>,
    size: [u32; 2],
    cells: &[Cell],
    (scale, work): (f64, u64),
) -> Result<Vec<Vec<u8>>, CommandError> {
    let mut out = Vec::new();
    for k in 0..LEVELS {
        let part = 1.0 / f64::from(1u32 << k);
        let (s, at) = (scale * part, |c: &Cell| c.origin.map(|v| v * part));
        let place = |(i, c): (usize, &Cell)| {
            let [x, y] = at(c);
            Some(Stamp { transform: [s, 0.0, 0.0, s, x, y], variant: u32::try_from(i).ok()?, alpha: 1.0 })
        };
        let places = cells.iter().enumerate().filter_map(place).collect();
        let nodes = vec![Node::Batch(Batch { variants: variants.clone(), places })];
        let picture = Picture { nodes, effects: Vec::new(), warnings: Vec::new(), work, smooth: true };
        out.push(render::rasterise_picture(picture, (size[0] >> k, size[1] >> k), [0; 4], &|| false)?);
    }
    Ok(out)
}

/// The most a channel of a soft gradient changes over its whole length at the rate it changes anywhere.
const GENTLE: f32 = 8.0 * 255.0;
/// The most opacity left at the edge of a soft shape, of 255.
const CLEAR: f64 = 4.0;

/// Whether nothing in a picture is finer than its gradients: each item is one that changes gently and is clear along
/// the whole of its outline.
fn soft(items: &[Item]) -> bool {
    let gentle = |stops: &[(f32, [u8; 4])]| {
        stops.windows(2).all(|w| {
            let [(p, a), (q, b)] = w else { return true };
            a.iter().zip(b).all(|(a, b)| f32::from(a.abs_diff(*b)) <= (q - p) * GENTLE)
        })
    };
    !items.is_empty()
        && items.iter().all(|item| match item {
            Item::Layer { items, .. } => soft(items),
            Item::Fill { path, paint: paint @ (Paint::Linear { stops, .. } | Paint::Radial { stops, .. }), .. } => {
                gentle(stops) && outline(path).iter().all(|p| paint.alpha_at(p.x, p.y) <= CLEAR)
            }
            _ => false,
        })
}

/// Points along a path, four to a segment.
fn outline(path: &[El]) -> Vec<P> {
    let mut out = Vec::new();
    let (mut at, mut start) = (P { x: 0.0, y: 0.0 }, P { x: 0.0, y: 0.0 });
    let mix = |a: P, b: P, t: f64| P { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
    for el in path {
        let (a, b, to) = match *el {
            El::MoveTo(x, y) => {
                (at, start) = (P { x, y }, P { x, y });
                out.push(at);
                continue;
            }
            El::LineTo(x, y) => (mix(at, P { x, y }, 1.0 / 3.0), mix(at, P { x, y }, 2.0 / 3.0), P { x, y }),
            El::CubicTo(x1, y1, x2, y2, x, y) => (P { x: x1, y: y1 }, P { x: x2, y: y2 }, P { x, y }),
            El::Close => (mix(at, start, 1.0 / 3.0), mix(at, start, 2.0 / 3.0), start),
        };
        for t in [0.25, 0.5, 0.75, 1.0] {
            let (p, q, r) = (mix(at, a, t), mix(a, b, t), mix(b, to, t));
            out.push(mix(mix(p, q, t), mix(q, r, t), t));
        }
        at = to;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sprite that draws nothing, between two that do, keeps a cell of zeros, its origin too, wherever the others lie
    /// (ruling G-63 item 3, the orchestrator's O-1). An attached drawing without strokes is no sprite at all, so the
    /// sheet is made here from the cells as `fitted` lays them; the window's decoder reads the same bytes
    /// (`desktop/src/canvas/particles.test.ts`, "an empty sprite"). `TT_UPDATE_GOLDEN=1` writes them.
    #[test]
    fn an_empty_sprite_that_is_not_first_has_a_cell_of_zeros() {
        let boxes = [Some([-30.0, -20.0, 30.0, 20.0]), None, Some([-5.0, -5.0, 5.0, 5.0])];
        let (size, cells) = packed(&boxes, 1.0).unwrap();
        assert_eq!(cells[1], Cell::default(), "the empty sprite's cell");
        for c in [cells[0], cells[2]] {
            let [x, y, w, h] = c.rect;
            assert!(c.rect.iter().all(|n| n % GRID == 0) && w.min(h) >= 2 * MARGIN + GRID, "{c:?}");
            assert!(c.origin[0] > f64::from(x) && c.origin[1] > f64::from(y), "{c:?}");
            assert!(x + w <= size[0] && y + h <= size[1], "{c:?}");
        }
        let level = |k: u32| vec![0u8; usize::try_from((size[0] >> k) * (size[1] >> k) * 4).unwrap()];
        let pixels = (0..LEVELS).map(level).collect();
        let sheet = SpriteSheet { opening: 3, stamp: 0x5eed, step: 0, soft: false, own: true, size, cells, pixels };
        let bytes = sheet.to_bytes(1);
        let file =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/canvas/testdata/sheet-empty.ttsp");
        if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
            std::fs::write(&file, &bytes).unwrap();
            return;
        }
        assert_eq!(bytes, std::fs::read(&file).unwrap(), "the window's file is the kernel's");
    }
}

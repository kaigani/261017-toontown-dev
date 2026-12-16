//! Paints under a colour transform that has no image of its own (06 §3.2 flatten off, §6.5; M7 C7.2a, design note
//! `reviews/M7-design-render-pipeline.md` §5): each drawable's own paint is transformed, so overlapping translucent
//! drawables still show through each other.
//!
//! The result is the transform of every fragment, as a flatten of one drawable alone gives it: a gradient gets a stop
//! wherever a transformed channel reaches its end of the range, and an image's texels are transformed once.

use std::sync::Arc;

use crate::scope::ColourTransform;
use crate::{Item, Paint, Rgba};

/// One more transformed image would pass the caller's bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManyTexels {
    /// The bytes held.
    pub held: u64,
    /// The bytes of the next image.
    pub next: u64,
}

/// One image under one transform.
struct Made {
    from: Arc<Vec<u8>>,
    by: ColourTransform,
    to: Arc<Vec<u8>>,
}

/// The images of one render under its colour transforms, each made once for each transform. A render keeps them until
/// its last item is drawn, so they are counted against a bound and dropped with the render; nothing is kept from one
/// frame to the next, however the transform is animated.
#[derive(Default)]
pub struct Texels {
    made: Vec<Made>,
    held: u64,
}

impl Texels {
    /// The bytes held.
    #[must_use]
    pub fn held(&self) -> u64 {
        self.held
    }

    /// Straight-alpha RGBA8 `image` under `t`, with at most `max` bytes held.
    ///
    /// # Errors
    /// [`TooManyTexels`] when one more image would pass the bound.
    fn of(&mut self, image: &Arc<Vec<u8>>, t: &ColourTransform, max: u64) -> Result<Arc<Vec<u8>>, TooManyTexels> {
        if let Some(m) = self.made.iter().find(|m| Arc::ptr_eq(&m.from, image) && m.by == *t) {
            return Ok(m.to.clone());
        }
        let next = image.len() as u64;
        if self.held.saturating_add(next) > max {
            return Err(TooManyTexels { held: self.held, next });
        }
        self.held += next;
        let mut texels = image.as_ref().clone();
        texels.as_chunks_mut::<4>().0.iter_mut().for_each(|px| *px = t.apply(*px));
        let to = Arc::new(texels);
        self.made.push(Made { from: image.clone(), by: *t, to: to.clone() });
        Ok(to)
    }
}

/// Transforms the paints of `items`, layers and mosaics included, with at most `max` bytes of images in `texels`. The
/// identity changes nothing.
///
/// # Errors
/// [`TooManyTexels`].
pub fn transform_items(
    items: &mut [Item],
    t: &ColourTransform,
    texels: &mut Texels,
    max: u64,
) -> Result<(), TooManyTexels> {
    if *t == ColourTransform::IDENTITY {
        return Ok(());
    }
    for item in items {
        match item {
            Item::Fill { paint, .. } | Item::Stroke { paint, .. } => match paint {
                Paint::Solid(c) => *c = t.apply(*c),
                Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => *stops = transform_stops(stops, t),
                Paint::Image { rgba, .. } => *rgba = texels.of(rgba, t, max)?,
            },
            Item::Layer { items, .. } | Item::Mosaic { tiles: items, .. } => transform_items(items, t, texels, max)?,
        }
    }
    Ok(())
}

/// Pieces a part of a gradient is cut into where its transformed colour is not linear between its stops.
const PIECES: u32 = 16;

/// A gradient's stops under `t`. The rasteriser interpolates premultiplied colour `p = c a`; with `c' = m c + n` and
/// `a' = m_a a + n_a`, `p'` is linear in `p` and `a` except for the term `m n_a c`. So a part between two stops needs
/// stops only where `c'` or `a'` is clamped, and is cut into [`PIECES`] where that term curves (an added alpha over a
/// part whose alpha changes). Fragments of alpha 0 stay clear (06 §3.2): where an added alpha makes the fragments next
/// to a clear stop visible, the clear stop and the visible one stand at one position.
#[must_use]
pub fn transform_stops(stops: &[(f32, Rgba)], t: &ColourTransform) -> Vec<(f32, Rgba)> {
    let mut out: Vec<(f32, Rgba)> = Vec::new();
    let mut put = |at: f32, c: Rgba| {
        if out.last() != Some(&(at, c)) {
            out.push((at, c));
        }
    };
    if let [(at, c)] = stops {
        put(*at, t.apply(*c));
    }
    for ((from, c0), (to, c1)) in stops.iter().zip(stops.iter().skip(1)) {
        if c0[3] == 0 && c1[3] == 0 {
            put(*from, *c0);
            put(*to, *c1);
            continue;
        }
        if c0[3] == 0 {
            put(*from, *c0);
        }
        for at in places(c0, c1, t) {
            let c = between(c0, c1, at);
            put((f64::from(*from) + (f64::from(*to) - f64::from(*from)) * at) as f32, t.straight(c));
        }
        if c1[3] == 0 {
            put(*to, *c1);
        }
    }
    out
}

/// The straight colour, alpha on the 0-255 scale, at `at` (0 to 1) between two stops, one of them not clear. At a clear
/// stop it is the colour its neighbours tend to.
fn between(c0: &Rgba, c1: &Rgba, at: f64) -> [f64; 4] {
    let (w0, w1) = ((1.0 - at) * f64::from(c0[3]), at * f64::from(c1[3]));
    let alpha = w0 + w1;
    let mut out = [0.0, 0.0, 0.0, alpha];
    for (o, (a, b)) in out.iter_mut().take(3).zip(c0.iter().zip(c1)) {
        *o = if alpha > 0.0 {
            (w0 * f64::from(*a) + w1 * f64::from(*b)) / alpha
        } else {
            f64::from(if c0[3] == 0 { *b } else { *a })
        };
    }
    out
}

/// Where the part between two stops needs a stop: its ends, where a transformed channel is clamped, and the cuts.
fn places(c0: &Rgba, c1: &Rgba, t: &ColourTransform) -> Vec<f64> {
    let mut at = vec![0.0, 1.0];
    let (a0, a1) = (f64::from(c0[3]), f64::from(c1[3]));
    // `f` linear from v0 to v1: where it is zero.
    let mut zero = |v0: f64, v1: f64| {
        if (v0 < 0.0 && v1 > 0.0) || (v0 > 0.0 && v1 < 0.0) {
            at.push(v0 / (v0 - v1));
        }
    };
    for end in [0.0, 255.0] {
        for (c, (v0, v1)) in c0.iter().zip(c1).take(3).enumerate() {
            // m c + n = end, times the alpha: linear.
            let side = |v: u8, a: f64| (t.mult[c] * f64::from(v) + t.add[c] - end) * a;
            zero(side(*v0, a0), side(*v1, a1));
        }
        zero(t.mult[3] * a0 + t.add[3] - end, t.mult[3] * a1 + t.add[3] - end);
    }
    if t.add[3] != 0.0 && c0[3] != c1[3] && c0[..3] != c1[..3] {
        at.extend((1..PIECES).map(|i| f64::from(i) / f64::from(PIECES)));
    }
    at.sort_by(f64::total_cmp);
    at
}

impl Paint {
    /// The paint's alpha at a point of the space its mapping leads to, on the 0-255 scale and before any blending: a
    /// solid's own, a gradient's between its stops, and the alpha of the texel at the point (0 beside an image that
    /// does not repeat).
    #[must_use]
    pub fn alpha_at(&self, x: f64, y: f64) -> f64 {
        let unit = |m: &[f64; 6]| {
            let det = m[0] * m[3] - m[1] * m[2];
            let (dx, dy) = (x - m[4], y - m[5]);
            (det != 0.0 && det.is_finite()).then(|| ((m[3] * dx - m[2] * dy) / det, (m[0] * dy - m[1] * dx) / det))
        };
        match self {
            Self::Solid(c) => f64::from(c[3]),
            Self::Linear { stops, unit_to_pixel } => unit(unit_to_pixel).map_or(0.0, |(u, _)| stop_alpha(stops, u)),
            Self::Radial { stops, unit_to_pixel } => unit(unit_to_pixel)
                .map_or(0.0, |(u, v)| stop_alpha(stops, 2.0 * ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt())),
            Self::Image { rgba, width, height, unit_to_pixel, repeat } => {
                let Some((u, v)) = unit(unit_to_pixel) else { return 0.0 };
                let (u, v) = if *repeat { (u - u.floor(), v - v.floor()) } else { (u, v) };
                if !((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)) {
                    return 0.0;
                }
                let at = |t: f64, n: u16| ((t * f64::from(n)) as usize).min(usize::from(n).saturating_sub(1));
                let texel = at(v, *height) * usize::from(*width) + at(u, *width);
                rgba.get(texel * 4 + 3).copied().map_or(0.0, f64::from)
            }
        }
    }
}

/// The alpha of a gradient's stops at `t`, held before the first and after the last.
fn stop_alpha(stops: &[(f32, Rgba)], t: f64) -> f64 {
    let after = stops.iter().position(|(at, _)| f64::from(*at) > t).unwrap_or(stops.len());
    let (before, next) = (after.checked_sub(1).and_then(|i| stops.get(i)), stops.get(after));
    match (before, next) {
        (Some((a, c)), Some((b, d))) => {
            let (a, b) = (f64::from(*a), f64::from(*b));
            f64::from(c[3]) + (f64::from(d[3]) - f64::from(c[3])) * (t - a) / (b - a)
        }
        (Some((_, c)), None) | (None, Some((_, c))) => f64::from(c[3]),
        (None, None) => 0.0,
    }
}

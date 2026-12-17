//! The pictures of a block's sprites (design note 7 §4.2, §5; `docs/canvas-format.md` §25.6): laid at the block's places
//! as a canvas lays them they make the final renderer's picture; their sheet, its bounds and its requests. And what a
//! colour transform does with a particle's opacity (ruling G-58, Q19).

use std::time::Duration;

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, SpritesRequest};

use crate::c33_support::{Img, render, solids, square};
use crate::common::*;
use crate::support::*;
use crate::swarm::*;

const FULL: u64 = 64 * 1024 * 1024;

/// What a canvas shows of a block, `scale` device pixels an output pixel, premultiplied: the shaders' rules of §25.6 done
/// in plain numbers, into a target of 8 bits a channel.
fn laid(sheet: &Sheet, places: &[Place], scale: f64, (w, h): (u32, u32)) -> Vec<u8> {
    let unit = 2f64.powf(f64::from(sheet.step) / 2.0);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for p in places {
        let ([x0, y0, cw, ch], origin) = sheet.cells[usize::from(p.variant)];
        let m = p.transform.map(|v| f64::from(v) * scale);
        let det = m[0] * m[3] - m[1] * m[2];
        if cw == 0 || det.abs() < 1e-12 {
            continue;
        }
        let q = 0.5 * (m[0] * m[0] + m[1] * m[1] + m[2] * m[2] + m[3] * m[3]);
        let longest = (q + (q * q - det * det).max(0.0).sqrt()).sqrt();
        let level = (unit / longest / 2.0).log2().floor().clamp(0.0, 3.0);
        let (k, texel) = (level as u32, level.exp2());
        let wide = (sheet.size[0] >> k) as usize;
        let (low, high) = (
            [f64::from(x0) / texel, f64::from(y0) / texel],
            [f64::from(x0 + cw) / texel - 1.0, f64::from(y0 + ch) / texel - 1.0],
        );
        // One read between four texels of the halving, inside the sprite's own cell.
        let read = |x: f64, y: f64, c: usize| {
            let at = [x / texel - 0.5, y / texel - 0.5];
            let at: [f64; 2] = std::array::from_fn(|i| at[i].clamp(low[i], high[i]));
            let (fx, fy) = (at[0].fract(), at[1].fract());
            let one = |dx: f64, dy: f64| {
                let x = (at[0].floor() + dx).min(high[0]) as usize;
                let y = (at[1].floor() + dy).min(high[1]) as usize;
                f64::from(sheet.levels[k as usize][(y * wide + x) * 4 + c])
            };
            (one(0.0, 0.0) * (1.0 - fx) + one(1.0, 0.0) * fx) * (1.0 - fy)
                + (one(0.0, 1.0) * (1.0 - fx) + one(1.0, 1.0) * fx) * fy
        };
        let corners = [(x0, y0), (x0 + cw, y0), (x0, y0 + ch), (x0 + cw, y0 + ch)].map(|(x, y)| {
            let (u, v) = ((f64::from(x) - origin[0]) / unit, (f64::from(y) - origin[1]) / unit);
            (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5])
        });
        let span = |f: fn(&(f64, f64)) -> f64, side: u32| {
            let (a, b) = corners.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            (a.floor().clamp(0.0, f64::from(side)) as u32, b.ceil().clamp(0.0, f64::from(side)) as u32)
        };
        let ((left, right), (top, bottom)) = (span(|c| c.0, w), span(|c| c.1, h));
        for y in top..bottom {
            for x in left..right {
                let mut c = [0.0; 4];
                for (dx, dy) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                    let (px, py) = (f64::from(x) + 0.5 + dx - m[4], f64::from(y) + 0.5 + dy - m[5]);
                    let (u, v) = ((m[3] * px - m[2] * py) / det, (m[0] * py - m[1] * px) / det);
                    let (sx, sy) = (u * unit + origin[0], v * unit + origin[1]);
                    if sx < f64::from(x0) || sy < f64::from(y0) || sx > f64::from(x0 + cw) || sy > f64::from(y0 + ch) {
                        continue;
                    }
                    for (i, c) in c.iter_mut().enumerate() {
                        *c += 0.25 * read(sx, sy, i);
                    }
                }
                let part = f64::from(p.alpha) / 65_535.0;
                let at = ((y * w + x) * 4) as usize;
                let below = 1.0 - c[3] * part / 255.0;
                for (o, c) in out[at..at + 4].iter_mut().zip(c) {
                    *o = (c * part + f64::from(*o) * below).round().min(255.0) as u8;
                }
            }
        }
    }
    out
}

/// The final renderer's picture, premultiplied.
fn picture(h: &ExecutorHandle, frame: i64, (w, hh): (u32, u32)) -> Vec<u8> {
    let p = json!({ "frame": frame, "width": w, "height": hh, "background": "transparent", "quality": "final" });
    let mut of = render(h, p).rgba;
    for px in of.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        px[..3].iter_mut().for_each(|c| *c = ((u32::from(*c) * a + 127) / 255) as u8);
    }
    of
}

/// How two pictures differ: the mean over the pixels either has something in, and the part of the pixels inside shapes
/// (the first picture flat for two pixels around) that differ by more than 3.
fn apart(a: &[u8], b: &[u8], (w, h): (u32, u32)) -> (f64, f64) {
    let px = |of: &[u8], x: u32, y: u32| -> [u8; 4] {
        let at = ((y * w + x) * 4) as usize;
        of[at..at + 4].try_into().unwrap()
    };
    let (mut sum, mut seen, mut inside, mut off) = (0u64, 0u64, 0u64, 0u64);
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            let (p, q) = (px(a, x, y), px(b, x, y));
            if p == [0; 4] && q == [0; 4] {
                continue;
            }
            let far = p.iter().zip(q).map(|(a, b)| a.abs_diff(b)).max().unwrap();
            (sum, seen) = (sum + u64::from(far), seen + 1);
            let flat = (y - 2..=y + 2).all(|v| {
                (x - 2..=x + 2).all(|u| {
                    let n = px(a, u, v);
                    n.iter().zip(p).all(|(a, b)| a.abs_diff(b) <= 2)
                })
            });
            if flat && p[3] > 0 {
                (inside, off) = (inside + 1, off + u64::from(far > 3));
            }
        }
    }
    (sum as f64 / seen.max(1) as f64, off as f64 / inside.max(1) as f64)
}

/// The step a canvas asks for: two to 2.83 texels a pixel of the largest place.
fn step_for(places: &[Place], scale: f64) -> i32 {
    let longest = |p: &Place| {
        let m = p.transform.map(|v| f64::from(v) * scale);
        let q = 0.5 * (m[0] * m[0] + m[1] * m[1] + m[2] * m[2] + m[3] * m[3]);
        (q + (q * q - (m[0] * m[3] - m[1] * m[2]).powi(2)).max(0.0).sqrt()).sqrt()
    };
    let most = places.iter().map(longest).fold(0.0, f64::max);
    ((2.0 * most).log2() * 2.0).ceil() as i32
}

/// Laid at their places the pictures make the final renderer's picture, within the bounds of design note 7 §5: 16 on the
/// mean of the pixels with a particle at 640 wide, and 3 inside shapes. One frame later they do not.
#[test]
fn the_pictures_at_the_places_make_the_final_renderers_picture() {
    let size = (640, 360);
    for (ty, fixed) in [
        ("snow", json!({ "simulationStart": -40 })),
        ("hail", json!({ "simulationStart": -40 })),
        ("fog", json!({})),
        ("magic", json!({ "simulationStart": -20 })),
        ("explosion", json!({})),
        ("shatter", json!({ "maxParticles": 60 })),
        ("fire", json!({ "simulationStart": -20 })),
    ] {
        let h = empty();
        block(&h, "Swarm", ty, fixed);
        lift(&h, "Swarm", "Lift");
        // Mirrored, turned and out of the plane.
        place(&h, "Lift", 0.4, 0.2, -1.0, 12.0);
        let mirrored = json!({ "x": -0.9, "y": 1.1 });
        ok(&h, "anim.transform.set", json!({ "nodeIds": [el("Lift")], "target": "static", "scale": mirrored }));
        frame(&h, 10);
        let draw = only(&h);
        let wide = scene(&h)["camera"]["size"][0].as_f64().unwrap();
        let scale = f64::from(size.0) / wide;
        let places = places(&h, &draw);
        let sheet = sheet(&h, &draw, step_for(&places, scale), FULL).unwrap();
        let made = laid(&sheet, &places, scale, size);
        let (mean, off) = apart(&picture(&h, 10, size), &made, size);
        println!("{ty}: mean {mean:.2}, {:.3} % inside shapes over 3", off * 100.0);
        assert!(mean <= 16.0 && off <= 0.005, "{ty}: mean {mean:.2}, {off:.4}");
        let (other, _) = apart(&picture(&h, 12, size), &made, size);
        assert!(other > 1.5 * mean, "{ty}: the control, two frames later, {other:.2} beside {mean:.2}");
    }
}

/// The controls of the case above (design note 7 §5): the places drawn front to back, and the opacity counted twice, are
/// each past the bound inside shapes that the block as it is keeps far under. Squares of two colours that
/// lie over each other, of 60 in 100 opacity.
#[test]
fn the_order_and_the_opacity_of_the_places_are_seen() {
    let size = (640, 360);
    let h = empty();
    let (id, block_id) = block(&h, "Swarm", "snow", json!({}));
    let colours = solids(&h, 2);
    let own = [("Red", &colours[0].0), ("Blue", &colours[1].0)].map(|(name, colour)| square(&h, name, 120.0, colour));
    ok(&h, "fx.paramElement.add", json!({ "effectId": id, "slot": "sprites", "elementIds": own }));
    let crowd = json!({ "simulationStart": -20, "maxParticles": 40 });
    ok(&h, "fx.block.set", json!({ "blockId": block_id, "values": crowd }));
    let dense = json!({ "intensity": 60, "scale": 100 });
    ok(&h, "fx.params.set", json!({ "effectId": id, "frame": 10, "values": dense }));
    over(&h, "colourTransform", "Pale", &["Swarm"], json!({ "multAlpha": 0.6 }));
    frame(&h, 10);
    let draw = only(&h);
    let scale = f64::from(size.0) / scene(&h)["camera"]["size"][0].as_f64().unwrap();
    let mut places = places(&h, &draw);
    places.iter_mut().for_each(|p| p.alpha = (f64::from(p.alpha) * 0.6).round() as u16);
    let sheet = sheet(&h, &draw, step_for(&places, scale), FULL).unwrap();
    let want = picture(&h, 10, size);
    let off = |places: &[Place]| apart(&want, &laid(&sheet, places, scale, size), size);
    let (mean, right) = off(&places);
    places.reverse();
    let (_, turned) = off(&places);
    places.reverse();
    places.iter_mut().for_each(|p| p.alpha = (f64::from(p.alpha) * 0.6).round() as u16);
    let (_, twice) = off(&places);
    println!("mean {mean:.2}, inside shapes {right:.4}; reversed {turned:.4}; the opacity twice {twice:.4}");
    assert!(mean <= 16.0 && right <= 0.005, "mean {mean:.2}, {right:.4}");
    assert!(turned > 0.05 && twice > 0.5, "the controls: reversed {turned:.4}, the opacity twice {twice:.4}");
}

/// Each sprite has a cell of its own with a clear rim in every halving, at multiples of eight.
#[test]
fn a_sheets_cells_are_apart_and_clear_around() {
    for (ty, fixed) in [("snow", json!({})), ("celestial", json!({})), ("shatter", json!({ "maxParticles": 400 }))] {
        let h = empty();
        block(&h, "Swarm", ty, fixed);
        let draw = only(&h);
        for step in [-2, 1] {
            let s = sheet(&h, &draw, step, FULL).unwrap();
            assert!(s.size.iter().all(|n| (8..=4096).contains(n) && n % 8 == 0), "{ty}: {:?}", s.size);
            assert!(s.cells.len() > 2);
            for (i, ([x, y, w, hh], origin)) in s.cells.iter().enumerate() {
                assert!([x, y, w, hh].iter().all(|n| *n % 8 == 0) && x + w <= s.size[0] && y + hh <= s.size[1]);
                assert!(*w > 32 && *hh > 32 && origin.iter().all(|v| v.fract() == 0.0), "{ty} {i}");
                for ([x2, y2, w2, h2], _) in &s.cells[..i] {
                    assert!(x + w <= *x2 || x2 + w2 <= *x || y + hh <= *y2 || y2 + h2 <= *y, "{ty} {i}: over another");
                }
                for (k, level) in s.levels.iter().enumerate() {
                    let (wide, [l, t, w, hh]) = ((s.size[0] >> k) as usize, [x, y, w, hh].map(|n| (n >> k) as usize));
                    let alpha = |u: usize, v: usize| level[((t + v) * wide + l + u) * 4 + 3];
                    let rim = |u: usize, v: usize| u < 1 || v < 1 || u + 1 >= w || v + 1 >= hh;
                    let cell = || (0..hh).flat_map(|v| (0..w).map(move |u| (u, v)));
                    assert!(cell().all(|(u, v)| !rim(u, v) || alpha(u, v) == 0), "{ty} {i} level {k}");
                    assert!(k > 1 || cell().any(|(u, v)| alpha(u, v) > 0), "{ty} {i} level {k}: empty");
                }
            }
        }
    }
}

/// The scale asked for, or the largest below it whose pixels are no more bytes than asked for.
#[test]
fn a_sheet_keeps_to_the_bytes_asked_for() {
    let h = empty();
    block(&h, "Smoke", "fire", json!({}));
    let draw = only(&h);
    let bytes = |s: &Sheet| s.levels.iter().map(|l| l.len() as u64).sum::<u64>();
    let whole = sheet(&h, &draw, 0, FULL).unwrap();
    assert_eq!(whole.step, 0, "{} bytes", bytes(&whole));
    let small = sheet(&h, &draw, 0, 200_000).unwrap();
    assert!(small.step < 0 && bytes(&small) <= 200_000, "{}", small.step);
    // One step more would not have fitted.
    let next = sheet(&h, &draw, small.step + 1, FULL).unwrap();
    assert!(next.step == small.step + 1 && bytes(&next) > 200_000);
    let largest = sheet(&h, &draw, 20, FULL).unwrap();
    assert!(largest.step > 0 && bytes(&largest) <= FULL && largest.size.iter().all(|n| *n <= 4096));
    let e = sheet(&h, &draw, 0, 100).err().unwrap();
    assert_eq!((e.code.as_str(), &e.details["limit"]), ("limit.exceeded", &json!("spriteBytes")));
    for (step, most) in [(-21, FULL), (21, FULL), (0, 0), (0, FULL + 1)] {
        assert_eq!(sheet(&h, &draw, step, most).err().unwrap().code, "arg.invalid", "{step} {most}");
    }
    let of = sprites_request(&h, &draw, 0, FULL);
    let code = |r: SpritesRequest| h.canvas_sprites(r).unwrap_err().code;
    assert_eq!(code(SpritesRequest { sprites: "12".into(), ..of.clone() }), "arg.invalid");
    assert_eq!(code(SpritesRequest { sprites: "0123456789abcdef".into(), ..of.clone() }), "canvas.stale");
    assert_eq!(code(SpritesRequest { view_id: "nobody".into(), ..of.clone() }), "canvas.stale");
    assert_eq!(code(SpritesRequest { opening: of.opening + 1, ..of }), "canvas.stale");
}

/// Only an artwork of nothing but gentle gradients that end clear is soft.
#[test]
fn a_soft_artwork_is_told_from_one_with_edges() {
    for (ty, set, soft) in [
        ("fog", None, true),
        ("snow", None, false),
        ("snow", Some("builtin.sprites.snow.soft"), true),
        ("rain", None, false),
        ("shatter", None, false),
    ] {
        let h = empty();
        block(&h, "Swarm", ty, set.map_or(json!({}), |s| json!({ "spriteSetId": s })));
        assert_eq!(sheet(&h, &only(&h), 0, FULL).unwrap().soft, soft, "{ty} {set:?}");
    }
}

/// A newer request for an artwork ends the older one; one for another artwork and the places' are nothing to it.
#[test]
fn each_artwork_has_its_own_newest_request() {
    let h = empty();
    block(&h, "Flakes", "snow", json!({}));
    block(&h, "Stones", "hail", json!({}));
    let found = swarms(&scene(&h));
    let of = |i: usize| sprites_request(&h, &found[i], 0, FULL);
    let (snow, hail, at) = (of(0), of(1), request(&h, &[stamp(&found[0])]));
    h.hold_pictures(true);
    let held = |of: SpritesRequest| {
        let handle = h.clone();
        std::thread::spawn(move || handle.canvas_sprites(of).map(drop))
    };
    let first = held(snow.clone());
    assert!(h.wait_pictures_held(1, Duration::from_secs(20)));
    let second = held(hail);
    assert!(h.wait_pictures_held(2, Duration::from_secs(20)));
    let third = {
        let h = h.clone();
        std::thread::spawn(move || h.canvas_particles(at).map(drop))
    };
    assert!(h.wait_pictures_held(3, Duration::from_secs(20)));
    let fourth = held(snow);
    assert_eq!(first.join().unwrap().unwrap_err().code, "canvas.stale");
    h.hold_pictures(false);
    for asked in [second, third, fourth] {
        asked.join().unwrap().unwrap();
    }
}

/// A drawing whose half-clear fill has a half-clear stroke over it, as the one sprite of a block.
fn overlapping(h: &ExecutorHandle) -> String {
    let c = solids(h, 2);
    for (colour, rgba) in [(&c[0].0, "#C0204080"), (&c[1].0, "#2060E080")] {
        ok(h, "colour.swatch.set", json!({ "colourId": colour, "rgba": rgba }));
    }
    let card = square(h, "Card", 60.0, &c[0].0);
    let stroke = json!({ "elementId": card, "frame": 1, "kind": "pencil", "fit": false, "thickness": 40,
        "colourId": c[1].0, "points": [{ "x": -60, "y": 0 }, { "x": 60, "y": 0 }] });
    ok(h, "draw.stroke.add", stroke);
    let one = json!({ "maxParticles": 1, "lifetimeFrames": -1, "fade": false });
    let (id, _) = block(h, "Swarm", "cloud", one);
    ok(h, "fx.paramElement.add", json!({ "effectId": id, "slot": "sprites", "elementIds": [card] }));
    id
}

/// Ruling G-58, Q19: a particle is one picture, so `multAlpha` takes its part of it once, however many fills lie over
/// each other. `addAlpha` stays each fill's own, and the canvas rule of §25.6 then differs where fills overlap.
#[test]
fn an_opacity_multiplied_takes_its_part_of_the_whole_particle_once() {
    let h = empty();
    overlapping(&h);
    frame(&h, 8);
    let size = (640, 360);
    let shot = |h: &ExecutorHandle| -> Img {
        render(
            h,
            json!({ "frame": 8, "width": size.0, "height": size.1, "background": "transparent", "quality": "final" }),
        )
    };
    let plain = shot(&h);
    let fx = over(&h, "colourTransform", "Pale", &["Swarm"], json!({ "multAlpha": 0.5 }));
    let half = shot(&h);
    // Where the stroke covers the fill the particle is darker than a fill alone.
    let alphas = |of: &Img| of.rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect::<Vec<u8>>();
    let (a, b) = (alphas(&plain), alphas(&half));
    let (one, both) = (128u8, 192u8);
    let count = |v: &[u8], at: u8| v.iter().filter(|a| a.abs_diff(at) <= 1).count();
    assert!(count(&a, one) > 50 && count(&a, both) > 50, "{} and {}", count(&a, one), count(&a, both));
    for (a, b) in a.iter().zip(&b) {
        assert!((f64::from(*b) - f64::from(*a) / 2.0).abs() <= 1.0, "{a} became {b}");
    }
    // With an addition each fill keeps its own: 128 + 64 and the same over it.
    set(&h, &fx, json!({ "multAlpha": 1, "addAlpha": 64 }));
    let added = alphas(&shot(&h));
    let union = |a: f64| 255.0 * (1.0 - (1.0 - a / 255.0).powi(2));
    let (alone, over) = (192u8, union(192.0).round() as u8);
    assert!(count(&added, alone) > 50 && count(&added, over) > 50, "{alone} {over}");
}

/// Ruling G-61: a square with an outline over its fill, as a particle and as a drawing at the same place. The particle takes
/// the opacity once, as the drawing does under a transform with flatten, and not on each paint, as it does without.
#[test]
fn a_particle_takes_an_opacity_as_the_flattened_drawing_does() {
    let h = empty();
    let colour = solids(&h, 2)[1].0.clone();
    let source = square(&h, "Source", 40.0, &colour);
    let drawing = square(&h, "Drawing", 40.0, &colour);
    let seen = |id: &str, on: bool| {
        ok(&h, "element.visibility.set", json!({ "elementIds": [id], "scope": "scene", "visible": on }));
    };
    let fixed = json!({ "maxParticles": 1, "areaWidth": 0, "areaHeight": 700, "areaDepth": 0, "fade": false });
    let (swarm, _) = block(&h, "Swarm", "hail", fixed);
    ok(
        &h,
        "fx.params.set",
        json!({ "effectId": swarm, "frame": 1, "values": { "intensity": 1, "speedMin": 0, "speedMax": 0 } }),
    );
    ok(&h, "fx.paramElement.add", json!({ "effectId": swarm, "slot": "sprites", "elementIds": [source] }));
    let p = ok(&h, "fx.particles.get", json!({ "effectId": swarm, "frame": 8 }))["particles"][0].clone();
    let at = |axis: &str| p["pos"][axis].as_f64().unwrap() / 100.0;
    // The block stands half a frame up, as `fx.create` puts it: the drawing goes where the particle is drawn.
    let moved = json!({ "x": at("x"), "y": at("y") - 6.0, "z": at("z") });
    let scale = json!({ "x": p["size"], "y": p["size"] });
    ok(
        &h,
        "anim.transform.set",
        json!({ "nodeIds": [drawing], "target": "static", "position": moved, "rotation": p["rotation"], "scale": scale }),
    );
    let fx = over(&h, "colourTransform", "Pale", &["Swarm", "Drawing"], json!({ "multRed": 0.4, "multAlpha": 0.7 }));
    let shot = || picture(&h, 8, (640, 360));
    let apart = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
    seen(&drawing, false);
    let particle = shot();
    assert!(particle.as_chunks::<4>().0.iter().filter(|p| p[3] > 100).count() > 100, "no particle");
    seen(&swarm, false);
    seen(&drawing, true);
    let each = shot();
    set(&h, &fx, json!({ "flatten": true }));
    let once = shot();
    assert!(apart(&particle, &once) <= 1, "{} from the flattened drawing", apart(&particle, &once));
    assert!(apart(&particle, &each) > 4, "{} from the drawing without", apart(&particle, &each));
}

/// A frame of the block's places asks nothing of its pictures: the artwork keeps its stamp and its sheet its pixels.
#[test]
fn a_sheet_serves_every_frame() {
    let h = empty();
    block(&h, "Flakes", "snow", json!({}));
    let first: Value = only(&h);
    let a = h.canvas_sprites(sprites_request(&h, &first, 2, FULL)).unwrap().to_bytes(7);
    frame(&h, 20);
    let later = only(&h);
    assert_eq!(artwork(&first), artwork(&later));
    assert!(a == h.canvas_sprites(sprites_request(&h, &later, 2, FULL)).unwrap().to_bytes(7));
}

/// Ruling G-58 condition 2: the particles of one type or variant never stand in for those of another, also when both draw
/// the same attached drawings. A change of a value keeps the artwork.
#[test]
fn another_type_has_an_artwork_of_its_own() {
    let h = empty();
    let (id, block_id) = block(&h, "Own", "snow", json!({}));
    let colour = solids(&h, 2)[1].0.clone();
    let source = square(&h, "Source", 40.0, &colour);
    ok(&h, "fx.paramElement.add", json!({ "effectId": id, "slot": "sprites", "elementIds": [source] }));
    let mut seen = vec![artwork(&only(&h))];
    ok(&h, "fx.block.set", json!({ "blockId": block_id, "values": { "maxParticles": 9 } }));
    assert_eq!(seen[0], artwork(&only(&h)));
    for set in [json!({ "type": "hail" }), json!({ "type": "fog" })] {
        let mut args = set.clone();
        args["blockId"] = json!(block_id);
        ok(&h, "fx.block.type.set", args);
        let now = artwork(&only(&h));
        assert!(!seen.contains(&now), "{set} has the artwork of one before it");
        seen.push(now);
    }
}

/// Design note 7 §4.2: a colour being chosen in the colour editor is drawn in its value of the moment, a solid and a
/// gradient, as the release then makes it (D-53). Only the scene's own drawings take one, the sheet says which they are,
/// and a value of another kind than the swatch's changes nothing.
#[test]
fn a_colour_being_chosen_is_drawn_as_its_release_makes_it() {
    let h = empty();
    let (id, _) = block(&h, "Own", "snow", json!({}));
    let solid = solids(&h, 1)[0].0.clone();
    let palette = ok(&h, "colour.palette.list", json!({}))["palettes"][0]["id"].clone();
    let stops = |a: &str, b: &str| json!({ "stops": [{ "position": 0, "rgba": a }, { "position": 1, "rgba": b }] });
    let blend = json!({ "paletteId": palette, "name": "Blend", "kind": "linearGradient", "value": stops("#FF0000FF", "#00FF00FF") });
    let blend = ok(&h, "colour.swatch.create", blend)["colourId"].as_str().unwrap().to_owned();
    let cards = [square(&h, "Card", 40.0, &solid), square(&h, "Sweep", 40.0, &blend)];
    ok(&h, "fx.paramElement.add", json!({ "effectId": id, "slot": "sprites", "elementIds": cards }));
    let drawn = |held: Value| {
        let mut of = sprites_request(&h, &only(&h), 2, FULL);
        of.held = serde_json::from_value(held).unwrap();
        h.canvas_sprites(of).map(|s| read_sheet(&s.to_bytes(7)))
    };
    let before = drawn(json!([])).unwrap();
    assert!(before.own);
    let blue = json!({ "rgba": "#1020F0C0" });
    let sweep = stops("#0000FFFF", "#FFFF0080");
    let held = drawn(json!([{ "colour": solid, "value": blue }, { "colour": blend, "value": sweep }])).unwrap();
    assert!(held.own && held.levels != before.levels);
    assert_eq!(held.stamp, before.stamp, "the answer is for the artwork that was asked for");
    let wrong = drawn(json!([{ "colour": solid, "value": sweep }, { "colour": blend, "value": blue }])).unwrap();
    assert!(wrong.levels == before.levels, "a value of another kind");
    assert!(drawn(json!([{ "colour": "nobody", "value": blue }])).unwrap().levels == before.levels);
    // The release.
    ok(&h, "colour.swatch.set", json!({ "colourId": solid, "rgba": "#1020F0C0" }));
    let mut release = sweep.clone();
    release["colourId"] = json!(blend);
    ok(&h, "colour.swatch.set", release);
    let after = drawn(json!([])).unwrap();
    assert!(after.stamp != before.stamp && after.levels == held.levels && after.cells == held.cells);
    // The bound, and a value that is none.
    let many = |n: usize| json!(vec![json!({ "colour": solid, "value": blue }); n]);
    assert!(drawn(many(16)).is_ok());
    for bad in
        [many(17), json!([{ "colour": solid, "value": { "rgba": "blue" } }]), json!([{ "colour": solid, "value": 4 }])]
    {
        assert_eq!(drawn(bad).err().unwrap().code, "arg.invalid");
    }
    // A built-in set has colours of its own.
    ok(&h, "fx.paramElement.remove", json!({ "effectId": id, "slot": "sprites", "elementIds": cards }));
    let plain = drawn(json!([])).unwrap();
    assert!(!plain.own && drawn(json!([{ "colour": solid, "value": blue }])).unwrap().levels == plain.levels);
}

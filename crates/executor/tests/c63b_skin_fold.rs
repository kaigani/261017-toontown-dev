//! M6 C6.3b (ruling F-92 item 3; design note 12 §6): at a sharp bend the inner side of the joint folds over itself,
//! and the kernel covers the folded region once. The raster row (`scripts/c63b-skin-raster.py`) found the export
//! leaving a hole there: the deformed outline's folded part runs the other way, and its non-zero winding cancelled to
//! 0. Each skin fill is now drawn as the non-zero union of its deformed rest triangles, each turned counter-clockwise.
//!
//! A square of half-side 100 du (±1 field) in a skeleton of two chained elliptical bones, Arm (0, −1) → (0, 0) and
//! Hand to (0, 1), radii 1.6 (every point of the square weighted), vector quality highest, Hand turned 130 degrees,
//! rendered at scale 0.25 (40 pixels a field, the origin at pixel (240, 135)). Every rest point of the square at least
//! 0.2 field (8 pixels) inside its edge, deformed by `anim.skeleton.deform.get` (the kernel's one deformation), must
//! land on a pixel of the skin's colour: a hole leaves paper under the folded points.
//!
//! The translucent case (ruling F-130 item 9; design note 12 §10): the same fold painted with a colour of alpha 128.
//! Where the folded flap lies over the rest of the skin, the export covers it once: its pixels are the colour over
//! paper once, not twice (a per-triangle draw would darken them to the colour over itself).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle};

const PAPER: [u8; 4] = [255, 255, 255, 255];

fn closer_to(px: [u8; 4], a: [u8; 4], b: [u8; 4]) -> bool {
    let d = |c: [u8; 4]| (0..3).map(|k| (i32::from(px[k]) - i32::from(c[k])).abs()).max().unwrap_or(0);
    d(a) < d(b)
}

/// The fold's rig on `h`, its square painted `colour`: (the deformed rest points, the rendered frame).
fn folded(h: &ExecutorHandle, colour: &str) -> (Vec<Value>, Vec<Value>, Img) {
    let sq = square(h, "Square", 100.0, colour);
    let sk = ok(h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let arm = ok(h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": 0, "y": -1}, "tip": {"x": 0, "y": 0}}))
        ["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    let hand =
        ok(h, "anim.bone.create", json!({"skeletonId": sk, "parentBoneId": arm, "tip": {"x": 0, "y": 1}}))["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
    for b in [&arm, &hand] {
        ok(
            &h,
            "anim.bone.influence.set",
            json!({"boneId": b, "type": "elliptical", "lengthRadius": 1.6, "widthRadius": 1.6}),
        );
    }
    ok(h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": "highest"}));
    ok(h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": hand, "rotation": 130}]}));

    let mut rest = Vec::new();
    for i in 0..=32 {
        for j in 0..=32 {
            rest.push(json!({"x": -0.8 + 0.05 * f64::from(i), "y": -0.8 + 0.05 * f64::from(j)}));
        }
    }
    let moved = ok(h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 1, "points": rest}))["points"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(moved.len(), 33 * 33);
    let img = render(h, json!({ "frame": 1, "scale": 0.25 }));
    (rest, moved, img)
}

/// The pixel a deformed point lands on (scale 0.25: 40 pixels a field, the origin at pixel (240, 135)).
fn pixel(img: &Img, q: &Value) -> [u8; 4] {
    let (x, y) = (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
    let (px, py) = ((240.0 + x * 40.0).floor(), (135.0 - y * 40.0).floor());
    assert!(px >= 0.0 && py >= 0.0 && px < f64::from(img.w) && py < f64::from(img.h), "({x}, {y}) off the frame");
    img.at(px as u32, py as u32)
}

#[test]
fn a_fold_at_a_130_degree_bend_is_covered_once_not_cancelled() {
    let h = fixture();
    clear(&h);
    let (c, rgba) = solids(&h, 1)[0].clone();
    let (_, moved, img) = folded(&h, &c);
    let mut uncovered = Vec::new();
    for q in &moved {
        let at = pixel(&img, q);
        if !closer_to(at, rgba, PAPER) {
            uncovered.push((q["x"].clone(), q["y"].clone(), at));
        }
    }
    assert!(
        uncovered.is_empty(),
        "{} folded points over paper, e.g. {:?}",
        uncovered.len(),
        &uncovered[..uncovered.len().min(5)]
    );
}

/// The one skeleton of the document.
fn skeleton(h: &ExecutorHandle) -> String {
    let doc = h.snapshot().unwrap().unwrap();
    doc.elements().find(|e| e.name() == "Body").unwrap().id().as_str().to_owned()
}

fn replace(path: &str, value: Value) -> tt_model::change::PatchOp {
    tt_model::change::PatchOp {
        op: "replace",
        from: None,
        path: path.into(),
        range: None,
        value: Some(value),
        old_value: None,
        elided: false,
    }
}

/// `c` over `under` at alpha `a` (0-1), per channel.
fn over(c: [u8; 4], a: f64, under: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|k| f64::from(c[k]) * a + under[k] * (1.0 - a))
}

#[test]
fn a_translucent_fold_is_covered_once_in_the_export() {
    // The sample document with its Main palette's first swatch at #2050A0, alpha 128, in every style (as the raster
    // row's fixture, `examples/c63b_skin_fixture.rs`).
    let doc = tt_model::fixture::sample_document(1).unwrap();
    let main = doc.palettes().find(|p| p.name() == "Main").unwrap();
    let colour = main.swatches()[0].colour_id().as_str().to_owned();
    let ops: Vec<_> = main
        .styles()
        .iter()
        .map(|st| replace(&format!("/swatches/0/values/{}/rgba", st.id().as_str()), json!("#2050A080")))
        .collect();
    let (doc, _) =
        doc.with_patched_entries(&[(tt_model::document::EntryKey::Palette(main.id().clone()), ops)]).unwrap();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(doc, None, false).is_ok());
    clear(&h);
    assert_eq!(solid(&h, &colour), [0x20, 0x50, 0xA0, 0x80]);
    let (rest, moved, img) = folded(&h, &colour);

    // Where the fold overlaps: a deformed point within a pixel of another whose rest point is more than 0.3 field away
    // (the folded flap over the rest of the skin).
    let at = |v: &Value| [v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap()];
    let overlapped: Vec<usize> = (0..moved.len())
        .filter(|&i| {
            let (p, r) = (at(&moved[i]), at(&rest[i]));
            (0..moved.len()).any(|j| {
                let (q, s) = (at(&moved[j]), at(&rest[j]));
                (r[0] - s[0]).hypot(r[1] - s[1]) > 0.3 && (p[0] - q[0]).hypot(p[1] - q[1]) < 1.0 / 40.0
            })
        })
        .collect();
    // Away from the square's outline (`draw.rectangle.add`'s line, drawn over the fill in the current colour, which is
    // this swatch): within 3 pixels of its deformed place a point is under the line too, which is the line over the
    // fill, not a second coverage of the fill.
    let edge: Vec<Value> = (0..=400)
        .flat_map(|k| {
            let s = -1.0 + 2.0 * f64::from(k) / 400.0;
            [(s, -1.0), (s, 1.0), (-1.0, s), (1.0, s)].map(|(x, y)| json!({"x": x, "y": y}))
        })
        .collect();
    let line: Vec<[f64; 2]> =
        ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": skeleton(&h), "frame": 1, "points": edge}))["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(at)
            .collect();
    let overlapped: Vec<usize> = overlapped
        .into_iter()
        .filter(|&i| {
            let p = at(&moved[i]);
            line.iter().all(|q| (p[0] - q[0]).hypot(p[1] - q[1]) > 3.0 / 40.0)
        })
        .collect();
    assert!(overlapped.len() >= 20, "the fold overlaps away from the line: {} points", overlapped.len());

    // Once: the colour over paper (#2050A0 at 128/255 over white); twice would be the colour over that.
    let a = 128.0 / 255.0;
    let once = over([0x20, 0x50, 0xA0, 0x80], a, [255.0; 3]);
    let twice = over([0x20, 0x50, 0xA0, 0x80], a, once);
    let mut doubled = Vec::new();
    for &i in &overlapped {
        let px = pixel(&img, &moved[i]);
        // Antialiasing at the crease can only lighten a pixel towards paper, never darken it towards twice: darker than
        // once by more than 3 levels in any channel is a second coverage.
        if (0..3).any(|k| f64::from(px[k]) < once[k] - 3.0) {
            doubled.push((moved[i].clone(), px));
        }
    }
    assert!(
        doubled.is_empty(),
        "{} overlapped points drawn darker than once (once {once:?}, twice {twice:?}), e.g. {:?}",
        doubled.len(),
        &doubled[..doubled.len().min(5)]
    );
}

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
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::json;

const PAPER: [u8; 4] = [255, 255, 255, 255];

fn closer_to(px: [u8; 4], a: [u8; 4], b: [u8; 4]) -> bool {
    let d = |c: [u8; 4]| (0..3).map(|k| (i32::from(px[k]) - i32::from(c[k])).abs()).max().unwrap_or(0);
    d(a) < d(b)
}

#[test]
fn a_fold_at_a_130_degree_bend_is_covered_once_not_cancelled() {
    let h = fixture();
    clear(&h);
    let (c, rgba) = solids(&h, 1)[0].clone();
    let sq = square(&h, "Square", 100.0, &c);
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let arm = ok(&h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": 0, "y": -1}, "tip": {"x": 0, "y": 0}}))
        ["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    let hand =
        ok(&h, "anim.bone.create", json!({"skeletonId": sk, "parentBoneId": arm, "tip": {"x": 0, "y": 1}}))["boneId"]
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
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": "highest"}));
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": hand, "rotation": 130}]}));

    let mut rest = Vec::new();
    for i in 0..=32 {
        for j in 0..=32 {
            rest.push(json!({"x": -0.8 + 0.05 * f64::from(i), "y": -0.8 + 0.05 * f64::from(j)}));
        }
    }
    let moved = ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 1, "points": rest}))["points"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(moved.len(), 33 * 33);
    let img = render(&h, json!({ "frame": 1, "scale": 0.25 }));
    let mut uncovered = Vec::new();
    for q in &moved {
        let (x, y) = (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
        let (px, py) = ((240.0 + x * 40.0).floor(), (135.0 - y * 40.0).floor());
        assert!(px >= 0.0 && py >= 0.0 && px < f64::from(img.w) && py < f64::from(img.h), "({x}, {y}) off the frame");
        let at = img.at(px as u32, py as u32);
        if !closer_to(at, rgba, PAPER) {
            uncovered.push((x, y, at));
        }
    }
    assert!(
        uncovered.is_empty(),
        "{} folded points over paper, e.g. {:?}",
        uncovered.len(),
        &uncovered[..uncovered.len().min(5)]
    );
}

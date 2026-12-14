//! M6 C6.3b round 2 (ruling F-138 item 1; C63B-R2L-03; design note 12 §13): a skin's fill is tessellated cell by cell of
//! the skin's fill grid, so no rest triangle is wider than a cell. A triangle's sides stay straight under the deformation:
//! the live review's bar, tessellated whole, had rest triangles joining its two ends, and at a bend their sides cut
//! across it, so the fill ran past its own deformed edge (and past the outline, which follows that edge).
//!
//! The live review's drawing and rig: a bar 600 x 60 drawing units (6 x 0.6 fields) with a 2-unit line, filled; Arm
//! (−3, 0) → (−1, 0), Hand to (1, 0), Finger to (3, 0), chained, and a free Leg (0, −1.3) → (0, −0.5), all of unlimited
//! influence; Hand turned 60 degrees at frame 12. Rendered at scale 0.25 (40 pixels a field, the origin at pixel
//! (240, 135)).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const PAPER: [u8; 4] = [255, 255, 255, 255];

/// The live review's bar and rig on a new project, Hand turned 60 degrees at frame 12: (the bar, the skeleton).
fn bar(h: &ExecutorHandle, quality: &str) -> (String, String) {
    ok(h, "project.create", json!({"name": "Bar", "onUnsaved": "discard"}));
    let id = ok(h, "element.create", json!({ "type": "drawing", "name": "Bob" }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        h,
        "draw.rectangle.add",
        json!({ "elementId": id, "frame": 1, "from": {"x": -300, "y": -30}, "to": {"x": 300, "y": 30}, "layer": "new", "thickness": 2 }),
    );
    let d = drawing_at(h, &id, 1);
    ok(
        h,
        "colour.paint.apply",
        json!({ "drawingId": d, "points": [{"x": 0, "y": 0}], "colourId": "palette:\"Default\"/swatch:\"Colour 14\"" }),
    );
    let name = get(h, &d)["name"].as_str().unwrap().to_owned();
    ok(
        h,
        "xsheet.exposures.set",
        json!({ "columns": [{ "elementId": id, "from": 1, "to": 48, "exposures": [{ "drawing": name, "from": 1, "to": 48 }] }] }),
    );
    let sk = ok(h, "anim.skeleton.create", json!({"name": "Rig", "skinIds": [id]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": quality}));
    let mut parent: Option<String> = None;
    let mut hand = String::new();
    for (name, root, tip) in [
        ("Arm", Some([-3.0, 0.0]), [-1.0, 0.0]),
        ("Hand", None, [1.0, 0.0]),
        ("Finger", None, [3.0, 0.0]),
        ("Leg", Some([0.0, -1.3]), [0.0, -0.5]),
    ] {
        let mut p = json!({"skeletonId": sk, "name": name, "tip": {"x": tip[0], "y": tip[1]}});
        match root {
            Some(r) => p["root"] = json!({"x": r[0], "y": r[1]}),
            None => p["parentBoneId"] = json!(parent),
        }
        let b = ok(h, "anim.bone.create", p)["boneId"].as_str().unwrap().to_owned();
        if name == "Hand" {
            hand.clone_from(&b);
        }
        parent = Some(b);
    }
    ok(h, "anim.bone.pose.set", json!({"frame": 12, "bones": [{"boneId": hand, "rotation": 60}]}));
    (id, sk)
}

/// Rest points (fields) deformed at frame 12, in output pixels.
fn deformed(h: &ExecutorHandle, sk: &str, rest: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let points: Vec<Value> = rest.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect();
    ok(h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 12, "points": points}))["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| [240.0 + 40.0 * q["x"].as_f64().unwrap(), 135.0 - 40.0 * q["y"].as_f64().unwrap()])
        .collect()
}

/// The non-zero winding number of the closed polygon `ring` about `p`.
fn winding(ring: &[[f64; 2]], p: [f64; 2]) -> i32 {
    let mut w = 0;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let side = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
        if a[1] <= p[1] && b[1] > p[1] && side > 0.0 {
            w += 1;
        } else if a[1] > p[1] && b[1] <= p[1] && side < 0.0 {
            w -= 1;
        }
    }
    w
}

/// The distance from `p` to the closed polyline `ring`.
fn distance(ring: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let mut best = f64::INFINITY;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx * dx + dy * dy;
        let t = if l > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min((p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy));
    }
    best
}

fn closer_to(px: [u8; 4], a: [u8; 4], b: [u8; 4]) -> bool {
    let d = |c: [u8; 4]| (0..3).map(|k| (i32::from(px[k]) - i32::from(c[k])).abs()).max().unwrap_or(0);
    d(a) < d(b)
}

/// The export: points 0.1 field (4 pixels) inside the bar's long sides are the fill; points 0.1 field outside them are
/// paper, unless the bar's densely deformed edge (an independent oracle: `anim.skeleton.deform.get` on its rest ring every
/// 0.02 field) has them inside it or within 3 pixels of it. Before the grid, the fill's long rest triangles cut across
/// the bend and covered the outside points on its inner side (both tests fail with the grid off). At medium (the
/// default), high and highest: low samples a side every 1.5 fields, and its edge lies more than 4 pixels off the exact
/// deformation near the joint by its own coarseness.
#[test]
fn a_bent_bar_s_fill_stays_inside_its_deformed_edge() {
    for quality in ["medium", "high", "highest"] {
        let h = fixture();
        let (_, sk) = bar(&h, quality);
        let img = render(&h, json!({ "frame": 12, "scale": 0.25 }));
        assert_eq!((img.w, img.h), (480, 270));

        // The rest ring, counter-clockwise, every 0.02 field.
        let mut ring_rest = Vec::new();
        for i in 0..300 {
            ring_rest.push([-3.0 + 0.02 * f64::from(i), -0.3]);
        }
        for i in 0..30 {
            ring_rest.push([3.0, -0.3 + 0.02 * f64::from(i)]);
        }
        for i in 0..300 {
            ring_rest.push([3.0 - 0.02 * f64::from(i), 0.3]);
        }
        for i in 0..30 {
            ring_rest.push([-3.0, 0.3 - 0.02 * f64::from(i)]);
        }
        let ring = deformed(&h, &sk, &ring_rest);

        let xs: Vec<f64> = (0..=56).map(|i| -2.8 + 0.1 * f64::from(i)).collect();
        let inside_rest: Vec<[f64; 2]> = xs.iter().flat_map(|x| [[*x, 0.2], [*x, -0.2]]).collect();
        let outside_rest: Vec<[f64; 2]> = xs.iter().flat_map(|x| [[*x, 0.4], [*x, -0.4]]).collect();
        let fill = {
            let c = deformed(&h, &sk, &[[-2.5, 0.0]])[0];
            img.at(c[0] as u32, c[1] as u32)
        };
        assert!(closer_to(fill, [146, 146, 146, 255], PAPER), "{quality}: the fill is drawn: {fill:?}");

        let mut wrong = Vec::new();
        let mut judged = (0, 0);
        for (rest, p) in inside_rest.iter().zip(deformed(&h, &sk, &inside_rest)) {
            if distance(&ring, p) < 3.0 {
                continue;
            }
            judged.0 += 1;
            let px = img.at(p[0].round() as u32, p[1].round() as u32);
            if !closer_to(px, fill, PAPER) {
                wrong.push(("inside", *rest, p, px));
            }
        }
        for (rest, p) in outside_rest.iter().zip(deformed(&h, &sk, &outside_rest)) {
            if distance(&ring, p) < 3.0 || winding(&ring, p) != 0 {
                continue;
            }
            judged.1 += 1;
            let px = img.at(p[0].round() as u32, p[1].round() as u32);
            if !closer_to(px, PAPER, fill) {
                wrong.push(("outside", *rest, p, px));
            }
        }
        assert!(judged.0 > 80 && judged.1 > 80, "{quality}: judged {judged:?}");
        assert!(wrong.is_empty(), "{quality}: {} of {judged:?} wrong: {wrong:?}", wrong.len());
    }
}

/// The window's payload (TTSK records, the skeleton's rest space in drawing units): no fill triangle is wider than a cell
/// of the skin's fill grid (its fills' larger rest side over the quality's divisions: 600 / 16 = 37.5 units at medium),
/// so the window deforms the same cut as the export.
#[test]
fn the_payload_s_fill_triangles_fit_in_a_grid_cell() {
    let h = fixture();
    let (el, _) = bar(&h, "medium");
    let err = h.canvas_skin("cameraView", &el, "0000000000000000", 0).unwrap_err();
    let stamp = err.details["stamp"].as_str().unwrap().to_owned();
    let p = tt_render::skin::decode_skin(&h.canvas_skin("cameraView", &el, &stamp, 0).unwrap()).unwrap();
    let cell = 600.0 / 16.0;
    let mut widest = 0.0f64;
    let mut triangles = 0;
    for r in &p.records {
        if let tt_render::canvas::Record::Solid { vertices, indices } = r {
            if vertices.iter().any(|v| v.flags & tt_render::canvas::VERTEX_STROKE != 0) {
                continue;
            }
            for t in indices.chunks(3) {
                let q: Vec<[f64; 2]> =
                    t.iter().map(|i| &vertices[*i as usize]).map(|v| [f64::from(v.x), f64::from(v.y)]).collect();
                for k in 0..3 {
                    let (a, b) = (q[k], q[(k + 1) % 3]);
                    widest = widest.max((a[0] - b[0]).hypot(a[1] - b[1]));
                }
                triangles += 1;
            }
        }
    }
    assert!(triangles >= 2 * 16 * 2, "the bar is cut into its cells: {triangles} triangles");
    assert!(widest <= cell * std::f64::consts::SQRT_2 + 1e-3, "a fill triangle {widest} units wide (cell {cell})");
}

/// The line and the outline on the grid (design note 12 §13): the fill's edge has a vertex wherever it crosses a grid
/// line, so the outline (and the line) must too, or they cut across what the fill's edge follows. On the review's rig the
/// free Leg holds the bottom edge back below the bar's middle while Hand turns the rest: the exactly deformed edge has a
/// dent there that the path's own samples (8 a side at medium, every 75 units) skip. The outline payload at frame 12
/// (the finest bucket, lines 0.0039 units wide) has a vertex at the deformed place of every crossing of the bar's long
/// sides with a grid line (every 37.5 units at medium), within 0.01 unit; before, half of them had none.
#[test]
fn the_outline_passes_through_the_fill_s_grid_crossings() {
    let h = fixture();
    let (el, sk) = bar(&h, "medium");
    ok(&h, "app.context.set", json!({"elementId": el, "frame": 12}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [el]}));
    ok(&h, "drawAid.selectionDisplay.set", json!({"outlineOnSelection": true, "boxHighlighting": true}));
    let sc = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    let entry = sc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["elementId"] == el.as_str() && e["outline"] == true)
        .unwrap_or_else(|| panic!("no outline entry: {sc}"))
        .clone();
    let pose = entry["skinOutline"]["pose"].as_str().unwrap().to_owned();
    let d = tt_render::canvas::decode(&h.canvas_skin_outline("cameraView", &el, &pose, 8, 0).unwrap()).unwrap();
    let mut vertices = Vec::new();
    for r in &d.records {
        if let tt_render::canvas::Record::Solid { vertices: v, .. } = r {
            vertices.extend(v.iter().map(|q| [f64::from(q.x), f64::from(q.y)]));
        }
    }
    let cell = 600.0 / 16.0;
    let crossings: Vec<[f64; 2]> =
        (-7..=7).flat_map(|k| [[f64::from(k) * cell / 100.0, -0.3], [f64::from(k) * cell / 100.0, 0.3]]).collect();
    let points: Vec<Value> = crossings.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect();
    let exact = ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 12, "points": points}))["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| [100.0 * q["x"].as_f64().unwrap(), 100.0 * q["y"].as_f64().unwrap()])
        .collect::<Vec<_>>();
    let missing: Vec<_> = crossings
        .iter()
        .zip(&exact)
        .filter(|(_, p)| !vertices.iter().any(|v| (v[0] - p[0]).hypot(v[1] - p[1]) < 0.01))
        .map(|(rest, p)| (*rest, *p))
        .collect();
    assert!(vertices.len() > 100, "{} vertices", vertices.len());
    assert!(
        missing.is_empty(),
        "{} of {} crossings have no outline vertex: {missing:?}",
        missing.len(),
        crossings.len()
    );
}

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
/// so the window deforms the same cut as the export; and the cells share their vertices (one per place in a record, as
/// the export's geometry has), so the window deforms each place once.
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
            // The cells share their corners and crossings: each place is one vertex of the record.
            let mut places: Vec<(u32, u32)> = vertices.iter().map(|v| (v.x.to_bits(), v.y.to_bits())).collect();
            places.sort_unstable();
            places.dedup();
            assert_eq!(places.len(), vertices.len(), "each fill vertex once");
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

/// Rest points (fields) deformed at `frame`, in output pixels (scale 0.25).
fn deformed_at(h: &ExecutorHandle, sk: &str, frame: u32, rest: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let points: Vec<Value> = rest.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect();
    ok(h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": frame, "points": points}))["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| [240.0 + 40.0 * q["x"].as_f64().unwrap(), 135.0 - 40.0 * q["y"].as_f64().unwrap()])
        .collect()
}

/// The bar of [`bar`] with its fill colour replaced by a translucent one (`#2050A080`), reopened in a new engine (no
/// M6 command changes a palette).
fn translucent_bar(quality: &str) -> (ExecutorHandle, String, String) {
    let h = fixture();
    let (el, sk) = bar(&h, quality);
    let doc = h.snapshot().unwrap().unwrap();
    let pal = doc.palettes().find(|p| p.name() == "Default").unwrap();
    let index = pal.swatches().iter().position(|s| s.name() == "Colour 14").unwrap();
    let ops = pal
        .styles()
        .iter()
        .map(|s| tt_model::change::PatchOp {
            op: "replace",
            from: None,
            path: format!("/swatches/{index}/values/{}/rgba", s.id()),
            range: None,
            value: Some(json!("#2050A080")),
            old_value: None,
            elided: false,
        })
        .collect();
    let (doc, _) = doc.with_patched_entries(&[(tt_model::document::EntryKey::Palette(pal.id().clone()), ops)]).unwrap();
    let out =
        tt_executor::ExecutorHandle::spawn(tt_executor::ExecutorConfig { budget: std::time::Duration::from_secs(60) })
            .unwrap();
    assert!(out.open_document(doc, None, false).is_ok());
    (out, el, sk)
}

/// F-140 item 2: the fill grid's cells never show. On the review's bar, at rest (frame 1) and bent (frame 12), at medium
/// and highest, opaque and translucent (`#2050A080` over the paper): every pixel the bar's deformed grid lines pass
/// through (each line's rest points inside the bar every 0.005 field, deformed by `anim.skeleton.deform.get`), more
/// than 3 pixels from the bar's deformed edge, has the fill's own colour within 1 level, and so do the pixels at the
/// cells' centres. An opaque fill so has no paper pixel along any grid line, and a translucent one one colour across
/// them (the rig has no fold: its Jacobian is positive everywhere, design note 12 §13). The export draws a skin's fill
/// as the union of its deformed triangles, one path, so no edge between two cells is drawn on its own.
#[test]
fn no_grid_line_shows_in_an_opaque_or_a_translucent_fill() {
    for (translucent, quality) in [(false, "medium"), (false, "highest"), (true, "medium"), (true, "highest")] {
        let (h, sk) = if translucent {
            let (h, _, sk) = translucent_bar(quality);
            (h, sk)
        } else {
            let h = fixture();
            let (_, sk) = bar(&h, quality);
            (h, sk)
        };
        ok(&h, "anim.skeleton.restPose.apply", json!({"skeletonId": sk, "scope": "frame", "frame": 1}));
        let cell: f64 = 6.0 / if quality == "medium" { 16.0 } else { 64.0 };
        // The grid's lines through the bar's inside (fields): x = k cell across it, y = k cell along it.
        let mut on_lines: Vec<[f64; 2]> = Vec::new();
        let mut k = (-3.0 / cell).ceil() as i32;
        while f64::from(k) * cell < 3.0 {
            let x = f64::from(k) * cell;
            if x > -2.9 && x < 2.9 {
                on_lines.extend((0..=80).map(|i| [x, -0.2 + 0.005 * f64::from(i)]));
            }
            k += 1;
        }
        let mut k = (-0.3 / cell).ceil() as i32;
        while f64::from(k) * cell < 0.3 {
            let y = f64::from(k) * cell;
            if y > -0.2 && y < 0.2 {
                on_lines.extend((0..=1160).map(|i| [-2.9 + 0.005 * f64::from(i), y]));
            }
            k += 1;
        }
        let centres: Vec<[f64; 2]> = (-8..8)
            .flat_map(|i| [-1, 0].map(move |j| [(f64::from(i) + 0.5) * cell, (f64::from(j) + 0.5) * cell]))
            .filter(|p| p[0].abs() < 2.9 && p[1].abs() < 0.2)
            .collect();
        let ring_rest: Vec<[f64; 2]> = (0..300)
            .map(|i| [-3.0 + 0.02 * f64::from(i), -0.3])
            .chain((0..30).map(|i| [3.0, -0.3 + 0.02 * f64::from(i)]))
            .chain((0..300).map(|i| [3.0 - 0.02 * f64::from(i), 0.3]))
            .chain((0..30).map(|i| [-3.0, 0.3 - 0.02 * f64::from(i)]))
            .collect();
        for frame in [1u32, 12] {
            let img = render(&h, json!({ "frame": frame, "scale": 0.25 }));
            let ring = deformed_at(&h, &sk, frame, &ring_rest);
            let reference = {
                let c = deformed_at(&h, &sk, frame, &[[-2.46, 0.04]])[0];
                img.at(c[0] as u32, c[1] as u32)
            };
            assert!(
                closer_to(reference, if translucent { [144, 167, 207, 255] } else { [146, 146, 146, 255] }, PAPER),
                "{quality} frame {frame}: the fill {reference:?}"
            );
            let mut pixels = std::collections::BTreeSet::new();
            for (kind, rest) in [("line", &on_lines), ("centre", &centres)] {
                for p in deformed_at(&h, &sk, frame, rest) {
                    if distance(&ring, p) > 3.0 {
                        pixels.insert((kind, p[0].floor() as u32, p[1].floor() as u32));
                    }
                }
            }
            let off: Vec<_> = pixels
                .iter()
                .map(|&(kind, x, y)| (kind, x, y, img.at(x, y)))
                .filter(|(_, _, _, px)| (0..3).any(|c| (i32::from(px[c]) - i32::from(reference[c])).abs() > 1))
                .collect();
            let lines = pixels.iter().filter(|p| p.0 == "line").count();
            assert!(lines > 200, "{quality} frame {frame}: {lines} grid-line pixels judged");
            assert!(
                off.is_empty(),
                "translucent {translucent}, {quality}, frame {frame}: {} of {} pixels off the fill {reference:?}: {:?}",
                off.len(),
                pixels.len(),
                &off[..off.len().min(12)]
            );
        }
    }
}

/// F-140 item 2, the gradient warp's seams where weights blend (design note 12 §10, §13): a deformable gradient is drawn
/// triangle by triangle under each one's own map, every edge grown by `SEAM_PX`; where the weights blend, every triangle
/// has a map of its own. The fixture's Glow (a radial gradient, deformable, translucent) on a square 2 x 2 fields, two
/// chained bones (0, -1) -> (0, 0) -> (0, 1) of elliptical zones 1.6 fields, the upper turned 30 degrees (no fold), at
/// medium and highest. A seam is a pixel that differs from its four neighbours' mean (the gradient itself is smooth:
/// its rest render's largest such difference inside the square is the baseline, 1 level). The worst figure, inside the
/// square more than 3 pixels from its edge, is printed and bounded at 2 levels above the baseline. With the grown
/// overlaps drawn over each other (before the mosaic, `Item::Mosaic`) it was 21 levels at medium, a lattice over the
/// whole bend.
#[test]
fn the_gradient_warp_s_seams_where_weights_blend() {
    for quality in ["medium", "highest"] {
        let h = fixture();
        clear(&h);
        let doc = h.snapshot().unwrap().unwrap();
        let glow = doc
            .palettes()
            .flat_map(|p| p.swatches().iter())
            .find(|s| s.name() == "Glow")
            .unwrap()
            .colour_id()
            .as_str()
            .to_owned();
        let sq = square(&h, "Square", 100.0, &glow);
        let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}))["skeletonId"]
            .as_str()
            .unwrap()
            .to_owned();
        let a = ok(
            &h,
            "anim.bone.create",
            json!({"skeletonId": sk, "root": {"x": 0, "y": -1}, "tip": {"x": 0, "y": 0}}),
        )["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
        let b =
            ok(&h, "anim.bone.create", json!({"skeletonId": sk, "parentBoneId": a, "tip": {"x": 0, "y": 1}}))["boneId"]
                .as_str()
                .unwrap()
                .to_owned();
        for bone in [&a, &b] {
            ok(
                &h,
                "anim.bone.influence.set",
                json!({"boneId": bone, "type": "elliptical", "lengthRadius": 1.6, "widthRadius": 1.6}),
            );
        }
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": quality}));
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": false}));
        let rest = render(&h, json!({ "frame": 1, "scale": 0.25 }));
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": true}));
        ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": b, "rotation": 30}]}));
        let bent = render(&h, json!({ "frame": 1, "scale": 0.25 }));
        let ring_rest: Vec<[f64; 2]> = (0..100)
            .map(|i| [-1.0 + 0.02 * f64::from(i), -1.0])
            .chain((0..100).map(|i| [1.0, -1.0 + 0.02 * f64::from(i)]))
            .chain((0..100).map(|i| [1.0 - 0.02 * f64::from(i), 1.0]))
            .chain((0..100).map(|i| [-1.0, 1.0 - 0.02 * f64::from(i)]))
            .collect();
        let points: Vec<Value> = ring_rest.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect();
        let ring: Vec<[f64; 2]> =
            ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 1, "points": points}))["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| [240.0 + 40.0 * q["x"].as_f64().unwrap(), 135.0 - 40.0 * q["y"].as_f64().unwrap()])
                .collect();
        let rest_ring: Vec<[f64; 2]> = ring_rest.iter().map(|p| [240.0 + 40.0 * p[0], 135.0 - 40.0 * p[1]]).collect();
        let worst = |img: &Img, ring: &[[f64; 2]]| {
            let mut most = (0i32, 0u32, 0u32);
            for y in 1..img.h - 1 {
                for x in 1..img.w - 1 {
                    let p = [f64::from(x) + 0.5, f64::from(y) + 0.5];
                    if winding(ring, p) == 0 || distance(ring, p) <= 3.0 {
                        continue;
                    }
                    let n = [img.at(x - 1, y), img.at(x + 1, y), img.at(x, y - 1), img.at(x, y + 1)];
                    let c = img.at(x, y);
                    for k in 0..3 {
                        let mean = n.iter().map(|q| i32::from(q[k])).sum::<i32>();
                        let d = (4 * i32::from(c[k]) - mean).abs() / 4;
                        if d > most.0 {
                            most = (d, x, y);
                        }
                    }
                }
            }
            most
        };
        let base = worst(&rest, &rest_ring);
        let seam = worst(&bent, &ring);
        println!("{quality}: the rest render's largest difference from the neighbours {base:?}; bent {seam:?}");
        assert!(seam.0 <= base.0 + 2, "{quality}: a seam of {seam:?} levels (rest {base:?})");
    }
}

/// Ruling F-145 item 2 (C63B-R3L-01): the expected edge of a gridded skin's fill is the polygon through its deformed
/// rest samples (05 line 956: each side sampled by the quality) and the rest ring's crossings of the fill grid's lines
/// (ruling F-140), not the exactly deformed curve. On the review's bar and rig at frame 12, at each quality:
/// - **the edge is that polygon**: every polygon point (in rest units) is a vertex of the payload's fill, and every fill
///   vertex on the bar's ring is a polygon point;
/// - **the sampling's own gap**, reported: the largest distance from the densely deformed ring (every 0.02 field) to the
///   deformed polygon, in fields and in pixels at 80 pixels a field (the live session's zoom 1).
#[test]
fn the_fill_s_edge_is_the_sampled_polygon_and_its_gap_to_the_dense_curve() {
    let corners = [[-300.0, -30.0], [300.0, -30.0], [300.0, 30.0], [-300.0, 30.0]];
    let mut figures = Vec::new();
    for (quality, samples, divisions) in [("low", 4, 8), ("medium", 8, 16), ("high", 16, 32), ("highest", 32, 64)] {
        let h = fixture();
        let (el, sk) = bar(&h, quality);
        let cell = 600.0 / f64::from(divisions);
        // The rest polygon: each side's samples at t = k / n, with the side's crossings of the grid's lines between.
        let mut rest: Vec<[f64; 2]> = Vec::new();
        for (i, a) in corners.iter().enumerate() {
            let b: [f64; 2] = corners[(i + 1) % 4];
            let mut ts: Vec<f64> = (0..samples).map(|k| f64::from(k) / f64::from(samples)).collect();
            for axis in 0..2 {
                if (b[axis] - a[axis]).abs() < 1e-12 {
                    continue;
                }
                let (lo, hi) = (a[axis].min(b[axis]), a[axis].max(b[axis]));
                let mut m = (lo / cell).ceil();
                while m * cell <= hi {
                    let t = (m * cell - a[axis]) / (b[axis] - a[axis]);
                    if t > 1e-9 && t < 1.0 - 1e-9 {
                        ts.push(t);
                    }
                    m += 1.0;
                }
            }
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
            rest.extend(ts.iter().map(|t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]));
        }
        // The edge is that polygon: the payload's fill vertices (rest units) against it.
        let err = h.canvas_skin("cameraView", &el, "0000000000000000", 0).unwrap_err();
        let stamp = err.details["stamp"].as_str().unwrap().to_owned();
        let p = tt_render::skin::decode_skin(&h.canvas_skin("cameraView", &el, &stamp, 0).unwrap()).unwrap();
        let mut fill: Vec<[f64; 2]> = Vec::new();
        for r in &p.records {
            if let tt_render::canvas::Record::Solid { vertices, .. } = r
                && vertices.iter().all(|v| v.flags & tt_render::canvas::VERTEX_STROKE == 0)
            {
                fill.extend(vertices.iter().map(|v| [f64::from(v.x), f64::from(v.y)]));
            }
        }
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-3;
        let missing: Vec<_> = rest.iter().filter(|q| !fill.iter().any(|v| near(**q, *v))).collect();
        assert!(missing.is_empty(), "{quality}: polygon points not in the fill: {missing:?}");
        let on_ring = |v: [f64; 2]| (v[0].abs() - 300.0).abs() < 1e-6 || (v[1].abs() - 30.0).abs() < 1e-6;
        let extra: Vec<_> = fill.iter().filter(|v| on_ring(**v) && !rest.iter().any(|q| near(**v, *q))).collect();
        assert!(extra.is_empty(), "{quality}: fill vertices on the ring off the polygon: {extra:?}");
        // The gap: the dense ring (every 2 units) deformed, against the deformed polygon, in fields.
        let mut dense: Vec<[f64; 2]> = Vec::new();
        for (i, a) in corners.iter().enumerate() {
            let b: [f64; 2] = corners[(i + 1) % 4];
            let n = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()) / 2.0).round() as u32;
            dense.extend(
                (0..n)
                    .map(|k| f64::from(k) / f64::from(n))
                    .map(|t| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]),
            );
        }
        let fields = |pts: &[[f64; 2]]| -> Vec<[f64; 2]> {
            let points: Vec<Value> = pts.iter().map(|q| json!({"x": q[0] / 100.0, "y": q[1] / 100.0})).collect();
            ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 12, "points": points}))["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| [q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()])
                .collect()
        };
        let polygon = fields(&rest);
        let curve = fields(&dense);
        let (mut gap, mut at) = (0.0f64, [0.0, 0.0]);
        for (q, r) in curve.iter().zip(&dense) {
            let d = distance(&polygon, *q);
            if d > gap {
                (gap, at) = (d, *r);
            }
        }
        figures.push(json!({
            "quality": quality, "polygonPoints": rest.len(), "gapFields": gap, "gapPixelsAt80": gap * 80.0,
            "worstRestPointUnits": at,
        }));
    }
    println!("{}", serde_json::to_string_pretty(&figures).unwrap());
}

/// The review's rig (`bar`'s bones, Hand turned `angle` degrees at frame 12) skinning a filled ring: the outer
/// rectangle 600 x 200 drawing units, the inner 440 x 100, both centred at the origin, the band between filled.
fn ring(h: &ExecutorHandle, quality: &str, angle: f64) -> (String, String) {
    ok(h, "project.create", json!({"name": "Ring", "onUnsaved": "discard"}));
    let id = ok(h, "element.create", json!({ "type": "drawing", "name": "Ring" }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        h,
        "draw.rectangle.add",
        json!({ "elementId": id, "frame": 1, "from": {"x": -300, "y": -100}, "to": {"x": 300, "y": 100}, "layer": "new", "thickness": 0.1 }),
    );
    let d = drawing_at(h, &id, 1);
    let layer = get(h, &d)["nodes"][0]["id"].clone();
    ok(
        h,
        "draw.rectangle.add",
        json!({ "drawingId": d, "from": {"x": -220, "y": -50}, "to": {"x": 220, "y": 50}, "layer": layer, "thickness": 0.1 }),
    );
    ok(
        h,
        "colour.paint.apply",
        json!({ "drawingId": d, "points": [{"x": -270, "y": 0}], "colourId": "palette:\"Default\"/swatch:\"Colour 14\"" }),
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
    ok(h, "anim.bone.pose.set", json!({"frame": 12, "bones": [{"boneId": hand, "rotation": angle}]}));
    (id, sk)
}

/// F-146 item 2 (design note 12 §13, a known limit): the grid's cells are triangulated with zero-area triangles where
/// a straight side has several points in one cell (A, B, C collinear, B between). Each such triangle's middle point
/// lies inside an edge of a triangle with area (the chord), possibly with others of its chain. The deformed fill is the
/// union of the deformed triangles, each turned counter-clockwise, so where a hidden point moves to the inner side of
/// its deformed chord the fill's edge is the chord, outside the outline's polygon (through the point) by the point's
/// distance from the chord: the sagitta. The chord lies in one cell, so it is bounded by the curve's deviation across
/// one cell. Measured on the bar (its zero-area triangles are on its rigid ends: 0) and on a ring whose inner side's
/// straight top bends with Hand, at 80 pixels a field.
#[test]
fn a_zero_area_rest_triangle_lies_on_a_chord_and_its_sagitta_is_bounded() {
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let between = |q: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        cross(a, b, q) == 0.0
            && (q[0] - a[0]) * (b[0] - a[0]) + (q[1] - a[1]) * (b[1] - a[1]) > 0.0
            && (q[0] - b[0]) * (a[0] - b[0]) + (q[1] - b[1]) * (a[1] - b[1]) > 0.0
    };
    let mut figures = Vec::new();
    let mut worst = 0.0f64;
    for (shape, quality, angle) in [
        ("bar", "medium", 60.0),
        ("bar", "highest", 60.0),
        ("ring", "medium", 60.0),
        ("ring", "medium", 130.0),
        ("ring", "medium", -60.0),
        ("ring", "highest", 130.0),
    ] {
        let h = fixture();
        let (el, sk) = if shape == "bar" { bar(&h, quality) } else { ring(&h, quality, angle) };
        let err = h.canvas_skin("cameraView", &el, "0000000000000000", 0).unwrap_err();
        let stamp = err.details["stamp"].as_str().unwrap().to_owned();
        let p = tt_render::skin::decode_skin(&h.canvas_skin("cameraView", &el, &stamp, 0).unwrap()).unwrap();
        let (mut zero, mut chords, mut sagitta) = (0usize, 0usize, 0.0f64);
        for r in &p.records {
            let tt_render::canvas::Record::Solid { vertices, indices } = r else { continue };
            if vertices.iter().any(|v| v.flags & tt_render::canvas::VERTEX_STROKE != 0) {
                continue;
            }
            let at = |i: u32| [f64::from(vertices[i as usize].x), f64::from(vertices[i as usize].y)];
            let tris: Vec<[u32; 3]> = indices.as_chunks::<3>().0.to_vec();
            let area = |t: &[u32; 3]| cross(at(t[0]), at(t[1]), at(t[2]));
            let used: std::collections::BTreeSet<u32> = tris.iter().flatten().copied().collect();
            // The middles of the zero-area triangles, and the points hidden inside an edge of a triangle with area.
            let mut middles = std::collections::BTreeSet::new();
            for t in tris.iter().filter(|t| area(t) == 0.0) {
                zero += 1;
                for k in 0..3 {
                    if between(at(t[(k + 1) % 3]), at(t[k]), at(t[(k + 2) % 3])) {
                        middles.insert(t[(k + 1) % 3]);
                    }
                }
            }
            let mut hidden_all = std::collections::BTreeSet::new();
            for t in tris.iter().filter(|t| area(t) != 0.0) {
                for k in 0..3 {
                    let (a, b, o) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                    let hidden: Vec<u32> =
                        used.iter().copied().filter(|q| *q != a && *q != b && between(at(*q), at(a), at(b))).collect();
                    if hidden.is_empty() {
                        continue;
                    }
                    chords += 1;
                    hidden_all.extend(hidden.iter().copied());
                    let mut pts = vec![at(a), at(b), at(o)];
                    pts.extend(hidden.iter().map(|q| at(*q)));
                    let points: Vec<Value> =
                        pts.iter().map(|q| json!({"x": q[0] / 100.0, "y": q[1] / 100.0})).collect();
                    let d: Vec<[f64; 2]> = ok(
                        &h,
                        "anim.skeleton.deform.get",
                        json!({"skeletonId": sk, "frame": 12, "points": points}),
                    )["points"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|q| [80.0 * q["x"].as_f64().unwrap(), -80.0 * q["y"].as_f64().unwrap()])
                        .collect();
                    let len = (d[1][0] - d[0][0]).hypot(d[1][1] - d[0][1]);
                    let side = cross(d[0], d[1], d[2]);
                    for q in &d[3..] {
                        let s = cross(d[0], d[1], *q) / len;
                        if s * side > 0.0 {
                            sagitta = sagitta.max(s.abs());
                        }
                    }
                }
            }
            let lost: Vec<_> = middles.difference(&hidden_all).collect();
            assert!(lost.is_empty(), "{shape} {quality}: zero-area middles on no chord: {lost:?}");
        }
        assert!(zero > 0, "{shape} {quality}: the fixture has zero-area triangles");
        worst = worst.max(sagitta);
        figures.push(json!({
            "shape": shape, "quality": quality, "handDegrees": angle, "zeroAreaTriangles": zero, "chords": chords,
            "worstSagittaPixelsAt80": sagitta,
        }));
    }
    println!("{}", serde_json::to_string_pretty(&figures).unwrap());
    assert!(worst < 2.0, "a sagitta of {worst} px at 80 px a field");
}

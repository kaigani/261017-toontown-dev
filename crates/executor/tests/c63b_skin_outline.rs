//! M6 C6.3 fix pass (builder), ruling F-126 (`docs/canvas-format.md` §19.7; design note 12 §11): a ready skin's
//! outline entry ("Show outline on selection") is drawn deformed. The scene answer names it `skinOutline {skeletonId,
//! pose}`; `canvas_skin_outline` (the host's `canvas_load {elementId, pose}`) answers the outline payload in the
//! skeleton's drawing units, refusing an old pose with `canvas.stale`.
//!
//! The model test: a pencil centre line around the square of half-side 100 du (±1 field) in the fold's rig (two chained
//! bones, Hand turned 130 degrees). Its outline payload at the finest bucket (lines 0.0039 du wide) lies on the centre
//! line `anim.skeleton.deform.get` gives for the same rest points, within 1e-4 du: every payload vertex within half the
//! width (plus 1e-4) of that line, and every deformed point within half the width (plus 1e-4) of a vertex.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

/// Samples per segment at the highest quality (05 line 956: `bezier_samples(Highest)`).
const SAMPLES: u32 = 32;
const BUCKET: i16 = 8;

/// The rig: (handle, line element, skeleton, hand bone).
fn rig() -> (ExecutorHandle, String, String, String) {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let line = ok(&h, "element.create", json!({ "type": "drawing", "name": "Line", "sceneId": INTRO }))["elementIds"]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    let corners = [[-100.0, -100.0], [100.0, -100.0], [100.0, 100.0], [-100.0, 100.0]];
    let points: Vec<_> = corners.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect();
    ok(
        &h,
        "draw.stroke.add",
        json!({ "elementId": line, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 4, "colourId": c }),
    );
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [line]}))["skeletonId"]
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
    ok(&h, "app.context.set", json!({"frame": 1}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [line]}));
    ok(&h, "drawAid.selectionDisplay.set", json!({"outlineOnSelection": true, "boxHighlighting": true}));
    (h, line, sk, hand)
}

fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}

/// The outline entry of `element` in the answer.
fn outline_entry(sc: &Value, element: &str) -> Value {
    sc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["elementId"] == element && e["outline"] == true)
        .unwrap_or_else(|| panic!("no outline entry: {sc}"))
        .clone()
}

fn dist_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qy) = (a[0] + t * dx, a[1] + t * dy);
    ((p[0] - qx).powi(2) + (p[1] - qy).powi(2)).sqrt()
}

#[test]
fn the_outline_payload_is_the_deformed_centre_line() {
    let (h, line, sk, _) = rig();
    let sc = scene(&h);
    let en = outline_entry(&sc, &line);
    let so = &en["skinOutline"];
    assert_eq!(so["skeletonId"], sk.as_str(), "{en}");
    let pose = so["pose"].as_str().unwrap().to_owned();
    assert_eq!(pose.len(), 16);
    assert!(en["matrix"].is_array(), "the undeformed fallback's matrix: {en}");
    assert!(sc["skeletons"].as_array().unwrap().iter().any(|k| k["id"] == sk.as_str()), "its skeleton is listed: {sc}");

    let bytes = h.canvas_skin_outline("cameraView", &line, &pose, BUCKET, 0).unwrap();
    let d = tt_render::canvas::decode(&bytes).unwrap();
    assert_eq!(d.flags & 1, 1, "the outline-only form");
    let mut vertices = Vec::new();
    for r in &d.records {
        if let tt_render::canvas::Record::Solid { vertices: v, .. } = r {
            vertices.extend(v.iter().map(|q| [f64::from(q.x), f64::from(q.y)]));
        }
    }
    assert!(vertices.len() > 100, "{} vertices", vertices.len());

    // The rest centre line, sampled as the kernel samples it: the stroke's stored anchors as cubic segments, each at
    // the quality's samples (`tt_anim::skin::sample_cubic`), in fields (the identity placement: 100 du a field).
    let doc = h.snapshot().unwrap().unwrap();
    let drawing = doc.drawing(&tt_model::Id::parse(&drawing_at(&h, &line, 1)).unwrap()).unwrap();
    let stroke = drawing
        .nodes()
        .iter()
        .filter_map(|n| n.strokes().as_ref())
        .flatten()
        .next()
        .expect("the pencil stroke")
        .clone();
    let path = tt_vector::path::Path::from_points(stroke.points(), *stroke.closed());
    let segments = path.segments();
    let mut rest_du = vec![[segments[0].p0.x, segments[0].p0.y]];
    for c in &segments {
        rest_du.extend(tt_anim::skin::sample_cubic(
            [c.p0.x, c.p0.y],
            [c.p1.x, c.p1.y],
            [c.p2.x, c.p2.y],
            [c.p3.x, c.p3.y],
            SAMPLES as usize,
        ));
    }
    let rest: Vec<Value> = rest_du.iter().map(|q| json!({"x": q[0] / 100.0, "y": q[1] / 100.0})).collect();
    let moved: Vec<[f64; 2]> =
        ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 1, "points": rest}))["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| [q["x"].as_f64().unwrap() * 100.0, q["y"].as_f64().unwrap() * 100.0])
            .collect();
    let half = tt_render::canvas::tolerance(BUCKET) * 4.0 / 2.0;
    let slack = half + 1e-4;
    for v in &vertices {
        let near = moved.windows(2).map(|s| dist_to_segment(*v, s[0], s[1])).fold(f64::INFINITY, f64::min);
        assert!(near <= slack, "vertex {v:?} is {near} du from the deformed centre line (at most {slack})");
    }
    for q in &moved {
        let near = vertices
            .iter()
            .map(|v| ((v[0] - q[0]).powi(2) + (v[1] - q[1]).powi(2)).sqrt())
            .fold(f64::INFINITY, f64::min);
        assert!(near <= slack, "deformed point {q:?} is {near} du from the outline (at most {slack})");
    }
    // Bent: the deformed line is not the rest square (the Hand's half turned 130 degrees).
    let far = moved.iter().zip(&rest).map(|(q, r)| {
        let (rx, ry) = (r["x"].as_f64().unwrap() * 100.0, r["y"].as_f64().unwrap() * 100.0);
        ((q[0] - rx).powi(2) + (q[1] - ry).powi(2)).sqrt()
    });
    assert!(far.fold(0.0, f64::max) > 50.0, "the pose bends the line");
}

#[test]
fn a_pose_change_is_a_new_pose_and_an_old_one_is_stale() {
    let (h, line, _, hand) = rig();
    let pose = outline_entry(&scene(&h), &line)["skinOutline"]["pose"].as_str().unwrap().to_owned();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": hand, "rotation": 60}]}));
    let next = outline_entry(&scene(&h), &line)["skinOutline"]["pose"].as_str().unwrap().to_owned();
    assert_ne!(next, pose, "a pose change is a new key");
    let e = h.canvas_skin_outline("cameraView", &line, &pose, BUCKET, 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    assert_eq!(e.details["pose"], next.as_str());
    assert!(h.canvas_skin_outline("cameraView", &line, &next, BUCKET, 0).is_ok());
    // The skin entry's stamp is unchanged by a pose (design note 12 §3): only the outline's key moves.
    let skin = scene(&h)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["elementId"] == line.as_str() && e["outline"] == false)
        .unwrap()["skin"]
        .clone();
    assert_eq!(skin["state"], "ready");
}

#[test]
fn without_deformation_the_outline_entry_has_no_skin_outline() {
    let (h, line, sk, _) = rig();
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": false}));
    let en = outline_entry(&scene(&h), &line);
    assert!(en.get("skinOutline").is_none(), "an ordinary outline entry: {en}");
}

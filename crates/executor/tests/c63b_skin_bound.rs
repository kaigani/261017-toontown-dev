//! M6 C6.3 fix pass (builder), ruling F-127 (`docs/canvas-format.md` §18.6, §19; design note 12 §9): a skin whose
//! non-zero weights pass 8,388,608 is too large to deform. The kernel stops at the bound and builds no payload; the
//! scene answer names the entry `tooLarge` with its `matrix`; `canvas_skin` refuses with `canvas.tooLarge`, an explicit
//! ask does not start it again; the kernel's renders draw it undeformed with the warning `render.skinTooLarge`. Under
//! the bound (the same skin with small zones) the payload is built and lists only the non-zero weights.
//!
//! The skin is a long pencil line under 600 bones with infinite zones: every vertex lists all 600 bones, so the bound
//! is passed at about 14,000 vertices (F-127 item 5: a test at a size over the bound).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use std::time::Duration;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, JobState};

const BONES: u32 = 600;

/// A long pencil line in a skeleton's skin under 600 freestanding bones along it (each 0.02 field long, overlapping:
/// a bone is longer than 0.01 field), their zones infinite (a new bone's):
/// (handle, line element, skeleton, bones).
fn rig() -> (ExecutorHandle, String, String, Vec<String>) {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let line = ok(&h, "element.create", json!({ "type": "drawing", "name": "Line", "sceneId": INTRO }))["elementIds"]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    let points: Vec<_> = (0..4000)
        .map(|i| {
            let t = f64::from(i) / 3999.0;
            json!({"x": -150.0 + 300.0 * t, "y": 40.0 * (t * 97.0).sin()})
        })
        .collect();
    ok(
        &h,
        "draw.stroke.add",
        json!({ "elementId": line, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 6, "colourId": c }),
    );
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [line]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let bones = (0..BONES)
        .map(|i| {
            let x = -1.5 + 3.0 * f64::from(i) / f64::from(BONES);
            ok(
                &h,
                "anim.bone.create",
                json!({"skeletonId": sk, "root": {"x": x, "y": 0}, "tip": {"x": x + 0.02, "y": 0}}),
            )["boneId"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    ok(&h, "app.context.set", json!({"frame": 1}));
    (h, line, sk, bones)
}

fn stamp_of(h: &ExecutorHandle, element: &str) -> String {
    let e = h.canvas_skin("cameraView", element, "0000000000000000", 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    e.details["stamp"].as_str().unwrap().to_owned()
}

fn entry(h: &ExecutorHandle, element: &str) -> Value {
    let scene = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    scene["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == element).unwrap().clone()
}

/// Waits for the skin's job (the scene answer starts it) to end; its record.
fn job_end(h: &ExecutorHandle, element: &str, stamp: &str) -> tt_executor::JobRecord {
    let e = h.canvas_skin("cameraView", element, stamp, 0).unwrap_err();
    assert_eq!(e.code, "canvas.pending", "a job: {e:?}");
    let job = e.details["jobId"].as_str().unwrap().to_owned();
    h.jobs().wait(&job, Duration::from_secs(600)).unwrap().0
}

#[test]
fn a_skin_past_the_bound_is_drawn_undeformed_and_said_so() {
    let (h, line, sk, bones) = rig();
    let stamp = stamp_of(&h, &line);
    let rec = job_end(&h, &line, &stamp);
    assert_eq!(rec.state, JobState::Failed, "the job stops at the bound: {rec:?}");

    // canvas_skin: canvas.tooLarge, stating the figures; asking again does not start it again.
    for _ in 0..2 {
        let e = h.canvas_skin("cameraView", &line, &stamp, 0).unwrap_err();
        assert_eq!(e.code, "canvas.tooLarge", "{e:?}");
        assert_eq!(e.details["limit"], 8_388_608);
        assert_eq!(e.details["stamp"], stamp.as_str());
        let reached = e.details["weights"].as_u64().unwrap();
        assert!(
            reached > 8_388_608 && reached <= 8_388_608 + u64::from(BONES),
            "stopped at the vertex past it: {reached}"
        );
    }

    // The scene answer: `tooLarge`, with the element's own matrix (F-127 item 6), no skeleton listed for it.
    let en = entry(&h, &line);
    assert_eq!(en["skin"]["state"], "tooLarge", "{en}");
    assert_eq!(en["skin"]["stamp"], stamp.as_str());
    assert!(en["matrix"].is_array(), "drawn through its own matrix: {en}");

    // The kernel's render at a bent pose: undeformed, with the warning, and the same pixels as with deformation off.
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bones[300], "rotation": 60, "length": 3}]}));
    assert_eq!(stamp_of(&h, &line), stamp, "a pose keeps the key");
    assert_eq!(entry(&h, &line)["skin"]["state"], "tooLarge", "and the state");
    let frame = json!({"frame": 1, "scale": 0.25});
    let posed = ok(&h, "render.frame.run", frame.clone());
    let warned = posed["warnings"].as_array().unwrap();
    let w = warned.iter().find(|w| w["code"] == "render.skinTooLarge").unwrap_or_else(|| panic!("{warned:?}"));
    assert_eq!(w["objectId"], line.as_str());
    assert_eq!(w["limit"], 8_388_608);
    // Again from the kept geometry (its mark), with the warning again.
    let again = ok(&h, "render.frame.run", frame.clone());
    assert!(again["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "render.skinTooLarge"));
    assert_eq!(again["data"], posed["data"], "the same picture from the kept mark");
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": false}));
    let off = ok(&h, "render.frame.run", frame);
    assert_eq!(posed["data"], off["data"], "drawn exactly as with deformation off");
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": true}));

    // Small zones change the key and bring it under the bound: the payload is built, sparse.
    for b in &bones {
        ok(
            &h,
            "anim.bone.influence.set",
            json!({"boneId": b, "type": "elliptical", "lengthRadius": 0.01, "widthRadius": 0.6, "regionPath": []}),
        );
    }
    let small = stamp_of(&h, &line);
    assert_ne!(small, stamp, "a zone change is a new key");
    let rec = job_end(&h, &line, &small);
    assert_eq!(rec.state, JobState::Succeeded, "{rec:?}");
    let p = tt_render::skin::decode_skin(&h.canvas_skin("cameraView", &line, &small, 0).unwrap()).unwrap();
    assert_eq!(p.bone_count, BONES);
    let n = p.weights.vertex_count();
    assert!(n * BONES as usize > 8_388_608, "dense, it would pass the bound: {n} vertices");
    assert!(p.weights.len() < n * 8, "sparse: {} weights for {n} vertices", p.weights.len());
    for v in 0..n {
        let (bones_of, values) = p.weights.vertex(v);
        assert!(values.iter().all(|w| *w > 0.0), "only non-zero weights listed");
        assert!(bones_of.windows(2).all(|b| b[0] < b[1]));
    }
    assert_eq!(entry(&h, &line)["skin"]["state"], "ready");
    let rendered = ok(&h, "render.frame.run", json!({"frame": 1, "scale": 0.25}));
    assert!(
        !rendered["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "render.skinTooLarge"),
        "under the bound: deformed, no warning"
    );
}

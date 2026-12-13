//! M6 C6.3a (builder), ruling F-93 (05 §13.3; design note 12 §5): a skin payload whose weights take more than about a
//! frame is built as a cancellable job; `canvas_skin` answers `canvas.pending` meanwhile; while the job runs, a staged
//! change to the skin's drawing and a change of the skeleton's skin answer `anim.busyDeforming`; posing never waits.
//!
//! The skin is a long pencil line under 60 bones, about a million point-bone pairs: in a debug build the job runs for a
//! good part of a second, against the millisecond of the next call.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use std::time::Duration;

use c33_support::*;
use common::*;
use serde_json::json;
use tt_executor::{ExecutorHandle, JobState};

/// A long pencil line in a skeleton's skin under 60 bones: (handle, line element, its drawing, skeleton, first bone).
fn heavy_skin() -> (ExecutorHandle, String, String, String, String) {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let line = ok(&h, "element.create", json!({ "type": "drawing", "name": "Line", "sceneId": INTRO }))["elementIds"]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    let points: Vec<_> = (0..1200)
        .map(|i| {
            let t = f64::from(i) / 1199.0;
            json!({"x": -150.0 + 300.0 * t, "y": 40.0 * (t * 37.0).sin()})
        })
        .collect();
    ok(
        &h,
        "draw.stroke.add",
        json!({ "elementId": line, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 6, "colourId": c }),
    );
    let d = drawing_at(&h, &line, 1);
    let name = get(&h, &d)["name"].as_str().unwrap().to_owned();
    ok(
        &h,
        "xsheet.exposures.set",
        json!({ "columns": [{ "elementId": line, "from": 1, "to": 48, "exposures": [{ "drawing": name, "from": 1, "to": 48 }] }] }),
    );
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [line]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let first =
        ok(&h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": -1.5, "y": 0}, "tip": {"x": -1.45, "y": 0}}))
            ["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
    // 59 more, freestanding along the line (a chain of 60 would nest deeper than the document allows).
    for i in 1..60 {
        let x = -1.5 + 0.05 * f64::from(i);
        ok(&h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": x, "y": 0}, "tip": {"x": x + 0.04, "y": 0}}));
    }
    (h, line, d, sk, first)
}

fn stamp_of(h: &ExecutorHandle, element: &str) -> String {
    let e = h.canvas_skin("cameraView", element, "0000000000000000", 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    e.details["stamp"].as_str().unwrap().to_owned()
}

#[test]
fn a_long_weight_computation_is_a_job_and_the_skin_waits_for_it() {
    let (h, line, d, sk, first) = heavy_skin();
    let stamp = stamp_of(&h, &line);
    // Over about a frame's work: a job, and `canvas.pending` naming it.
    let e = h.canvas_skin("cameraView", &line, &stamp, 0).unwrap_err();
    assert_eq!(e.code, "canvas.pending", "{e:?}");
    let job = e.details["jobId"].as_str().unwrap().to_owned();
    // While it runs: the skin's drawing and the skeleton's skin cannot change; posing never waits.
    let bob = get(&h, BOB)["id"].as_str().unwrap().to_owned();
    let refused = err(
        &h,
        "draw.rectangle.add",
        json!({ "drawingId": d, "from": {"x": 0, "y": 0}, "to": {"x": 10, "y": 10}, "layer": "new" }),
    );
    assert_eq!(refused.code, "anim.busyDeforming", "{refused:?}");
    assert_eq!(refused.details["jobId"], job.as_str());
    let refused = err(&h, "anim.skeleton.skin.add", json!({"skeletonId": sk, "elementIds": [bob]}));
    assert_eq!(refused.code, "anim.busyDeforming", "{refused:?}");
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": first, "rotation": 5}]}));
    // The job ends; the payload is there, and the skin's content can change again.
    let (rec, _) = h.jobs().wait(&job, Duration::from_secs(120)).unwrap();
    assert_eq!(rec.state, JobState::Succeeded, "{rec:?}");
    let bytes = h.canvas_skin("cameraView", &line, &stamp, 0).unwrap();
    let p = tt_render::skin::decode_skin(&bytes).unwrap();
    assert_eq!(p.bone_count, 60);
    assert!(p.weights.vertex_count() > 1000, "a heavy skin: {} vertices", p.weights.vertex_count());
    // Infinite zones (a new bone's): every vertex lists all 60 bones, about half `docs/canvas-format.md` §18.6's bound.
    assert_eq!(p.weights.len(), p.weights.vertex_count() * 60, "every bone at every vertex");
    assert!(p.weights.len() < tt_render::skin::MAX_WEIGHTS, "under the bound: {}", p.weights.len());
    eprintln!("the heavy skin: {} vertices, {} weights", p.weights.vertex_count(), p.weights.len());
    ok(
        &h,
        "draw.rectangle.add",
        json!({ "drawingId": d, "from": {"x": 0, "y": 0}, "to": {"x": 10, "y": 10}, "layer": "new" }),
    );
}

#[test]
fn a_cancelled_computation_frees_the_skin_and_the_next_ask_starts_again() {
    let (h, line, d, _, _) = heavy_skin();
    let stamp = stamp_of(&h, &line);
    let e = h.canvas_skin("cameraView", &line, &stamp, 0).unwrap_err();
    assert_eq!(e.code, "canvas.pending", "{e:?}");
    let job = e.details["jobId"].as_str().unwrap().to_owned();
    h.jobs().cancel(&job).unwrap();
    let (rec, _) = h.jobs().wait(&job, Duration::from_secs(120)).unwrap();
    // A cancel that came after the last chunk lets the job finish; otherwise it is cancelled. Either way it has ended.
    assert!(matches!(rec.state, JobState::Cancelled | JobState::Succeeded), "{rec:?}");
    if rec.state == JobState::Cancelled {
        // Freed: the drawing can change (a new key), and the next ask for the old stamp is stale.
        ok(
            &h,
            "draw.rectangle.add",
            json!({ "drawingId": d, "from": {"x": 0, "y": 0}, "to": {"x": 10, "y": 10}, "layer": "new" }),
        );
        assert_eq!(h.canvas_skin("cameraView", &line, &stamp, 0).unwrap_err().code, "canvas.stale");
        // The new key's payload is asked for: a job again.
        let next = stamp_of(&h, &line);
        let e = h.canvas_skin("cameraView", &line, &next, 0).unwrap_err();
        assert_eq!(e.code, "canvas.pending", "{e:?}");
    }
}

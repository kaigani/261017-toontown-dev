//! M6 C6.3 fix pass (builder), ruling F-132's question (design note 12 §12): a skin's rest tessellation is built on the
//! calling thread only when small. Past the bound (4,000 estimated sampled points) the scene answer names the entry
//! `pending` at once and the job builds the records ("Preparing the skin") before the weights; no canvas request waits
//! for a tessellation (the window fixture's dense line at the highest quality took more than the 60 s command budget).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use std::time::{Duration, Instant};

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, JobState};

/// A pencil line of `n` points in a skeleton's skin under one bone along it, at `quality`: (handle, line, bone).
fn rig(n: u32, quality: &str) -> (ExecutorHandle, String, String) {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let line = ok(&h, "element.create", json!({ "type": "drawing", "name": "Line", "sceneId": INTRO }))["elementIds"]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    // The window fixture's line (scripts/c63b-skin-job-window.py): a sine across 600 units.
    let points: Vec<_> = (0..n)
        .map(|i| {
            let t = f64::from(i) / f64::from(n - 1);
            json!({"x": -300.0 + 600.0 * t, "y": 80.0 * (23.0 * t).sin()})
        })
        .collect();
    ok(
        &h,
        "draw.stroke.add",
        json!({ "elementId": line, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 8, "colourId": c }),
    );
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [line]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": quality}));
    let bone = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": sk, "root": {"x": -3, "y": 0}, "tip": {"x": 3, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "app.context.set", json!({"frame": 1}));
    (h, line, bone)
}

fn entry(h: &ExecutorHandle, element: &str) -> Value {
    let scene = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    scene["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == element).unwrap().clone()
}

fn stamp_of(h: &ExecutorHandle, element: &str) -> String {
    let e = h.canvas_skin("cameraView", element, "0000000000000000", 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    e.details["stamp"].as_str().unwrap().to_owned()
}

/// The skin's running job, from `canvas_skin`'s pending answer.
fn job_of(h: &ExecutorHandle, element: &str, stamp: &str) -> String {
    let e = h.canvas_skin("cameraView", element, stamp, 0).unwrap_err();
    assert_eq!(e.code, "canvas.pending", "a job: {e:?}");
    e.details["jobId"].as_str().unwrap().to_owned()
}

#[test]
fn a_small_skin_is_still_built_in_its_first_answer() {
    let (h, line, _) = rig(40, "medium");
    let en = entry(&h, &line);
    assert_eq!(en["skin"]["state"], "ready", "{en}");
    let stamp = stamp_of(&h, &line);
    assert!(h.canvas_skin("cameraView", &line, &stamp, 0).is_ok(), "the payload at once");
}

#[test]
fn past_the_bound_the_job_prepares_the_skin_and_keeps_its_records() {
    // One bone: the weights alone would be a frame's work (vertices × 1 under 60,000), so the job is the preparation's.
    let (h, line, bone) = rig(400, "medium");
    let en = entry(&h, &line);
    assert_eq!(en["skin"]["state"], "pending", "the tessellation is the job's: {en}");
    let stamp = stamp_of(&h, &line);
    let job = job_of(&h, &line, &stamp);
    let (rec, _) = h.jobs().wait(&job, Duration::from_secs(600)).unwrap();
    assert_eq!(rec.state, JobState::Succeeded, "{rec:?}");
    assert!(h.canvas_skin("cameraView", &line, &stamp, 0).is_ok(), "the payload after the job");
    assert_eq!(entry(&h, &line)["skin"]["state"], "ready");
    // A rest change keeps the records (design note 12 §5): only the weights again, a frame's work, so ready at once.
    ok(&h, "anim.bone.rest.set", json!({"boneId": bone, "rotation": 5}));
    let after = entry(&h, &line);
    assert_ne!(after["skin"]["stamp"], en["skin"]["stamp"], "a rest change is a new key");
    assert_eq!(after["skin"]["state"], "ready", "the kept records: {after}");
}

#[test]
fn the_window_fixtures_dense_line_answers_pending_at_once() {
    // The live review's fixture line at the highest quality: its tessellation on the calling thread passed the 60 s
    // command budget (the scene answer was `command.timeout`). Now the answer is pending and the job prepares it.
    let (h, line, _) = rig(4800, "highest");
    let en = entry(&h, &line);
    assert_eq!(en["skin"]["state"], "pending", "{en}");
    let stamp = stamp_of(&h, &line);
    let job = job_of(&h, &line, &stamp);
    let end = Instant::now() + Duration::from_secs(30);
    let mut seen = String::new();
    while Instant::now() < end {
        let rec = h.jobs().list(Some(&job), None).into_iter().next().unwrap();
        seen = rec.message;
        if seen == "Preparing the skin" {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(seen, "Preparing the skin", "the job's first step");
    // The scene answer never waits on it meanwhile.
    assert_eq!(entry(&h, &line)["skin"]["state"], "pending");
    h.jobs().cancel(&job).unwrap();
}

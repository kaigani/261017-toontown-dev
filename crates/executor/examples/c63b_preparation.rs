//! M6 C6.3 fix pass, ruling F-134 items 3 and 4: a skin's preparation (its rest tessellation, design note 12 §12) and
//! its growth, printed as one JSON receipt; run pinned both ways (`scripts/pinned-receipt.ps1`, F-39).
//!
//! - **The plan's receipt skin** (`c63_budgets`' large skin: a pencil line of 480 points, thickness 8, 30 bones, the
//!   default vector quality; about 10,000 payload vertices): the first payload in a fresh session, from the request to
//!   the payload in hand (the preparation and the weights; inline or through the job by design note 12 §12's rule),
//!   10 sessions.
//! - **The growth**: the 600-bone window fixture's line (the same shape, thickness 8) at the highest vector quality under
//!   one bone (so the weights are negligible and the time is the preparation's), at 600, 1,200, 2,400 and 4,800 points,
//!   one session each.
//!
//! Run: `cargo run --release -p tt-executor --example c63b_preparation > c63b-preparation.json`.
#![allow(
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    missing_docs,
    reason = "measurement tool"
)]

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn session() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(600) }).unwrap();
    ok(&h, "project.create", json!({"name": "Preparation"}));
    h
}

/// A pencil line of `line` points (the budgets' and the window fixture's shape) in a skeleton of `bones` freestanding
/// bones along it, at `quality` (the skeleton's default when `None`). Answers the element.
fn line_skin(h: &ExecutorHandle, line: u32, bones: u32, quality: Option<&str>) -> String {
    let el = ok(h, "element.create", json!({"type": "drawing", "name": "Skin"}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let points: Vec<Value> = (0..line)
        .map(|i| {
            let t = f64::from(i) / f64::from(line - 1);
            json!({"x": -300.0 + 600.0 * t, "y": 80.0 * (t * 23.0).sin()})
        })
        .collect();
    ok(
        h,
        "draw.stroke.add",
        json!({"elementId": el, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 8,
               "colourId": "palette:\"Default\"/swatch:\"Colour 2\""}),
    );
    let sk = ok(h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [el]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    if let Some(q) = quality {
        ok(h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": q}));
    }
    for i in 0..bones {
        let x = -3.0 + 0.2 * f64::from(i);
        ok(h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": x, "y": 0}, "tip": {"x": x + 0.18, "y": 0}}));
    }
    el
}

/// The first payload of `el`: milliseconds from the request (its stamp read) to the payload in hand, whether a job ran,
/// and the payload's vertex count.
fn first_payload(h: &ExecutorHandle, el: &str) -> (f64, bool, usize) {
    let t = Instant::now();
    let e = h.canvas_skin("cameraView", el, "0000000000000000", 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    let st = e.details["stamp"].as_str().unwrap().to_owned();
    let (bytes, job) = match h.canvas_skin("cameraView", el, &st, 0) {
        Ok(b) => (b, false),
        Err(e) if e.code == "canvas.pending" => {
            let job = e.details["jobId"].as_str().unwrap().to_owned();
            h.jobs().wait(&job, Duration::from_secs(600)).unwrap();
            (h.canvas_skin("cameraView", el, &st, 0).unwrap(), true)
        }
        Err(e) => panic!("{e:?}"),
    };
    let ms = t.elapsed().as_secs_f64() * 1e3;
    let vertices = tt_render::skin::decode_skin(&bytes).unwrap().weights.vertex_count();
    (ms, job, vertices)
}

fn main() {
    let mut receipt_ms = Vec::new();
    let mut receipt_job = Vec::new();
    let mut receipt_vertices = 0;
    for _ in 0..10 {
        let h = session();
        let el = line_skin(&h, 480, 30, None);
        let (ms, job, v) = first_payload(&h, &el);
        receipt_ms.push(ms);
        receipt_job.push(job);
        receipt_vertices = v;
    }
    receipt_ms.sort_by(f64::total_cmp);
    let growth: Vec<Value> = [600_u32, 1200, 2400, 4800]
        .iter()
        .map(|&n| {
            let h = session();
            let el = line_skin(&h, n, 1, Some("highest"));
            let (ms, job, v) = first_payload(&h, &el);
            json!({"linePoints": n, "ms": ms, "job": job, "payloadVertices": v})
        })
        .collect();
    let receipt = json!({
        "tool": "c63b_preparation",
        "cores": std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned()),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "receiptSkin": {
            "linePoints": 480, "bones": 30, "payloadVertices": receipt_vertices, "sessions": receipt_ms.len(),
            "p50Ms": receipt_ms[receipt_ms.len() / 2], "maxMs": receipt_ms[receipt_ms.len() - 1],
            "throughJob": receipt_job.iter().filter(|j| **j).count(),
        },
        "growthHighestOneBone": growth,
    });
    println!("{}", serde_json::to_string_pretty(&receipt).unwrap());
}

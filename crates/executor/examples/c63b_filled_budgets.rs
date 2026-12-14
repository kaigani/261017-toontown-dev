//! M6 C6.3b round 2, ruling F-140 item 3 (targets, F-96): the cost of the fill grid (design note 12 §13) on a filled
//! receipt skin, printed as one JSON receipt; run pinned both ways (`scripts/pinned-receipt.ps1`, F-39), the worse
//! compared.
//!
//! The skin: a filled shape of about the receipt skin's size (`c63_budgets`: a line 600 drawing units long swinging
//! ±80): a closed pencil band of 2 x 240 points, its centre line `y = 80 sin(23 t)` over `x` from -300 to 300 and 80
//! units thick, painted inside, in a skeleton of 30 freestanding bones along it (as `c63_budgets`). At medium and at
//! highest:
//!
//! - **Vertices**: the payload's (`canvas_skin`) fill and line vertices, and its weight pairs against the 2^23 bound
//!   (`docs/canvas-format.md` §18.6);
//! - **The preparation**: the payload from a cold start (a new project each sample, so neither its records nor its
//!   weights are kept): the walk, the tessellation, the weights and the encoding, through its job when it takes one;
//! - **The deformation per frame**: a skinned frame at 64 x 36 with the payload warm (the pose changed each sample), less
//!   the same frame with the deformation off (as `c63_budgets`);
//! - **The 1080 render**: a skinned frame at 1920 x 1080, and the same frame with the deformation off.
//!
//! The view's work per frame in playback is `scripts/c63b-skin-playback-measure.py --filled`. Built at the head before
//! the grid (`e5dee713`), the same example gives the figures without it.
//!
//! Run: `cargo run --release -p tt-executor --example c63b_filled_budgets > c63b-filled-budgets.json`.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    missing_docs,
    reason = "measurement tool"
)]

use std::time::Instant;

use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

const SAMPLES: usize = 30;

/// Points of each long side of the band.
const SIDE: u32 = 240;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn summary(mut ms: Vec<f64>) -> Value {
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms[((ms.len() as f64 - 1.0) * q).round() as usize];
    json!({ "samples": ms.len(), "p50Ms": at(0.5), "p95Ms": at(0.95), "maxMs": ms[ms.len() - 1] })
}

fn time(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

/// A new project with the filled band in a skeleton of 30 bones at `quality`: (element, skeleton, bones).
fn band(h: &ExecutorHandle, quality: &str) -> (String, String, Vec<String>) {
    ok(h, "project.create", json!({"name": "Filled budgets", "onUnsaved": "discard"}));
    let el = ok(h, "element.create", json!({"type": "drawing", "name": "Band"}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let centre = |t: f64| (-300.0 + 600.0 * t, 80.0 * (t * 23.0).sin());
    let mut points: Vec<Value> = (0..SIDE)
        .map(|i| {
            let (x, y) = centre(f64::from(i) / f64::from(SIDE - 1));
            json!({"x": x, "y": y + 40.0})
        })
        .collect();
    points.extend((0..SIDE).rev().map(|i| {
        let (x, y) = centre(f64::from(i) / f64::from(SIDE - 1));
        json!({"x": x, "y": y - 40.0})
    }));
    // Black, the default palette's second swatch (as `c63_budgets`, ruling F-128).
    let made = ok(
        h,
        "draw.stroke.add",
        json!({"elementId": el, "frame": 1, "kind": "pencil", "points": points, "closed": true, "fit": false,
               "thickness": 2, "colourId": "palette:\"Default\"/swatch:\"Colour 2\""}),
    );
    let (x, y) = centre(0.5);
    ok(
        h,
        "colour.paint.apply",
        json!({"drawingId": made["drawingId"], "points": [{"x": x, "y": y}],
               "colourId": "palette:\"Default\"/swatch:\"Colour 14\""}),
    );
    let sk = ok(h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [el]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": quality}));
    let bones = (0..30)
        .map(|i| {
            let x = -3.0 + 0.2 * f64::from(i);
            let b = ok(
                h,
                "anim.bone.create",
                json!({"skeletonId": sk, "root": {"x": x, "y": 0}, "tip": {"x": x + 0.18, "y": 0}}),
            );
            b["boneId"].as_str().unwrap().to_owned()
        })
        .collect();
    (el, sk, bones)
}

/// The skin's payload now, through its job when it takes one.
fn payload(h: &ExecutorHandle, el: &str) -> Vec<u8> {
    let e = h.canvas_skin("cameraView", el, "0000000000000000", 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    let stamp = e.details["stamp"].as_str().unwrap().to_owned();
    match h.canvas_skin("cameraView", el, &stamp, 0) {
        Ok(b) => b,
        Err(e) if e.code == "canvas.pending" => {
            let job = e.details["jobId"].as_str().unwrap().to_owned();
            h.jobs().wait(&job, std::time::Duration::from_secs(600)).unwrap();
            h.canvas_skin("cameraView", el, &stamp, 0).unwrap()
        }
        Err(e) => panic!("{e:?}"),
    }
}

fn measure(quality: &str) -> Value {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    // Vertices.
    let (el, _, _) = band(&h, quality);
    let p = tt_render::skin::decode_skin(&payload(&h, &el)).unwrap();
    let (mut fill, mut line) = (0usize, 0usize);
    for r in &p.records {
        if let tt_render::canvas::Record::Solid { vertices, .. }
        | tt_render::canvas::Record::Gradient { vertices, .. } = r
        {
            let stroke = vertices.iter().filter(|v| v.flags & tt_render::canvas::VERTEX_STROKE != 0).count();
            line += stroke;
            fill += vertices.len() - stroke;
        }
    }
    let pairs = p.weights.len();
    // The preparation, cold: a new project each sample.
    let preparation: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            let (el, _, _) = band(&h, quality);
            time(|| drop(payload(&h, &el)))
        })
        .collect();
    // The deformation per frame and the 1080 render, on a warm payload.
    let (el, sk, bones) = band(&h, quality);
    drop(payload(&h, &el));
    let small = json!({"frame": 1, "width": 64, "height": 36});
    let frame_with = |deform: bool, params: &Value| -> Vec<f64> {
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": deform}));
        ok(&h, "render.frame.run", params.clone());
        (0..SAMPLES)
            .map(|i| {
                ok(
                    &h,
                    "anim.bone.pose.set",
                    json!({"frame": 1, "bones": [{"boneId": bones[i % 30], "rotation": (i % 7) as f64 * 3.0}]}),
                );
                time(|| drop(ok(&h, "render.frame.run", params.clone())))
            })
            .collect()
    };
    let skinned_small = frame_with(true, &small);
    let rigid_small = frame_with(false, &small);
    let share: Vec<f64> = {
        let mut a = skinned_small.clone();
        let mut b = rigid_small.clone();
        a.sort_by(f64::total_cmp);
        b.sort_by(f64::total_cmp);
        a.iter().zip(&b).map(|(x, y)| (x - y).max(0.0)).collect()
    };
    let full = json!({"frame": 1, "width": 1920, "height": 1080});
    let skinned_full = frame_with(true, &full);
    let rigid_full = frame_with(false, &full);
    json!({
        "quality": quality,
        "vertices": { "fill": fill, "line": line, "total": fill + line, "weightPairs": pairs,
                      "weightPairsBound": tt_render::skin::MAX_WEIGHTS,
                      "shareOfBound": pairs as f64 / tt_render::skin::MAX_WEIGHTS as f64 },
        "preparation": summary(preparation),
        "deformationPerFrame": summary(share),
        "smallFrameSkinned": summary(skinned_small),
        "smallFrameUndeformed": summary(rigid_small),
        "skinnedRender1080": summary(skinned_full),
        "undeformedRender1080": summary(rigid_full),
    })
}

fn main() {
    let receipt = json!({
        "tool": "c63b_filled_budgets",
        "cores": std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned()),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "skin": { "bones": 30, "bandPoints": 2 * SIDE, "bandWidth": 80, "length": 600, "swing": 80 },
        "medium": measure("medium"),
        "highest": measure("highest"),
    });
    println!("{}", serde_json::to_string_pretty(&receipt).unwrap());
}

//! M6 C6.3a, plan §12's CI shapes (ruling D-45: ratios and ceilings that catch a gross regression; the budgets
//! themselves are the workstation's pinned receipts, `examples/c63_budgets.rs`, F-96), on the receipt's own skins:
//!
//! - weights (05 §13.3 steps 2-3, through the skin's TTSK payload after a rest change) for a skin of about 10,000
//!   vertices over a skin of about 1,000, each in a session of its own: ≤ 15;
//! - the deformation's share of a 64 × 36 frame (skinned less deformation off, the pose changed each sample): a ceiling
//!   of 40 ms;
//! - a bone tool's drag preview (an IK dry run on a 10-bone chain): a ceiling of 160 ms;
//! - a skinned 1920 × 1080 frame over the same frame unskinned: ≤ 3.
//!
//! Medians of 9 samples. Release only (a debug build's unoptimised skinning would be what it measured): CI runs it in the
//! release properties job.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]
#![allow(clippy::cast_precision_loss, reason = "statistics")]

mod common;

use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation, InvokeOptions};

const SAMPLES: usize = 9;

/// Line points of the receipt's large skin (10,095 payload vertices) and small skin (1,040).
const LARGE_LINE: u32 = 480;
const SMALL_LINE: u32 = 24;

fn median(mut ms: Vec<f64>) -> f64 {
    ms.sort_by(f64::total_cmp);
    ms[ms.len() / 2]
}

fn time(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

fn session() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(600) }).unwrap();
    ok(&h, "project.create", json!({"name": "Shapes"}));
    h
}

/// The receipt's skin: a pencil line of `line` points, in a skeleton with 30 freestanding bones along it.
fn skin(h: &ExecutorHandle, line: u32) -> (String, String, Vec<String>) {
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
        json!({"elementId": el, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 8}),
    );
    let sk = ok(h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [el]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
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

/// The median time of the skin's payload after a rest change (its weights computed again), and its vertex count.
fn weights(line: u32) -> (usize, f64) {
    let h = session();
    let (el, _, bones) = skin(&h, line);
    let stamp = || -> String {
        let e = h.canvas_skin("cameraView", &el, "0000000000000000", 0).unwrap_err();
        assert_eq!(e.code, "canvas.stale", "{e:?}");
        e.details["stamp"].as_str().unwrap().to_owned()
    };
    let payload = |st: &str| -> Vec<u8> {
        match h.canvas_skin("cameraView", &el, st, 0) {
            Ok(b) => b,
            Err(e) if e.code == "canvas.pending" => {
                let job = e.details["jobId"].as_str().unwrap().to_owned();
                h.jobs().wait(&job, Duration::from_secs(600)).unwrap();
                h.canvas_skin("cameraView", &el, st, 0).unwrap()
            }
            Err(e) => panic!("{e:?}"),
        }
    };
    let first = payload(&stamp());
    let vertices = tt_render::skin::decode_skin(&first).unwrap().weights.vertex_count();
    let samples = (0..SAMPLES)
        .map(|i| {
            ok(&h, "anim.bone.rest.set", json!({"boneId": bones[0], "rotation": 1e-4 * (i + 1) as f64}));
            time(|| {
                let st = stamp();
                drop(payload(&st));
            })
        })
        .collect();
    (vertices, median(samples))
}

#[test]
fn bones_and_skinning_keep_their_ci_shapes() {
    if cfg!(debug_assertions) {
        println!("SHAPE {}", json!({ "skipped": "release only (debug skinning is unoptimised)" }));
        return;
    }
    // Weights: the large skin over the small.
    let (large_vertices, large) = weights(LARGE_LINE);
    let (small_vertices, small) = weights(SMALL_LINE);
    let weights_ratio = large / small.max(1e-3);
    // The deformation's share of a small frame.
    let h = session();
    let (_, sk, bones) = skin(&h, LARGE_LINE);
    let frame = json!({"frame": 1, "width": 64, "height": 36});
    let frames = |deform: bool| -> f64 {
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": deform}));
        ok(&h, "render.frame.run", frame.clone());
        median(
            (0..SAMPLES)
                .map(|i| {
                    ok(
                        &h,
                        "anim.bone.pose.set",
                        json!({"frame": 1, "bones": [{"boneId": bones[i % 30], "rotation": (i % 7) as f64 * 3.0}]}),
                    );
                    time(|| drop(ok(&h, "render.frame.run", frame.clone())))
                })
                .collect(),
        )
    };
    let deformation = (frames(true) - frames(false)).max(0.0);
    // A skinned 1080 frame over the unskinned one.
    let full = json!({"frame": 1, "width": 1920, "height": 1080});
    let render = |deform: bool| -> f64 {
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": deform}));
        ok(&h, "render.frame.run", full.clone());
        median((0..SAMPLES).map(|_| time(|| drop(ok(&h, "render.frame.run", full.clone())))).collect())
    };
    let (skinned, unskinned) = (render(true), render(false));
    let render_ratio = skinned / unskinned.max(1e-3);
    // The IK preview on a 10-bone chain.
    let chain = ok(&h, "anim.skeleton.create", json!({"name": "Chain"}))["skeletonId"].as_str().unwrap().to_owned();
    let mut tip = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": chain, "root": {"x": 0, "y": 0}, "tip": {"x": 0.3, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    for i in 1..10 {
        let params = json!({"skeletonId": chain, "parentBoneId": tip,
                            "tip": {"x": 0.3 * f64::from(i + 1), "y": 0.05 * f64::from(i)}});
        tip = ok(&h, "anim.bone.create", params)["boneId"].as_str().unwrap().to_owned();
    }
    let preview = median(
        (0..SAMPLES)
            .map(|i| {
                let a = i as f64 * 0.2;
                let params = json!({"boneId": tip, "frame": 1, "mode": "ik",
                                    "target": {"x": 2.0 * a.cos(), "y": 2.0 * a.sin()}});
                time(|| {
                    let env = h.invoke(Invocation {
                        options: InvokeOptions { dry_run: true, ..InvokeOptions::default() },
                        ..Invocation::user("anim.bone.reach.apply", params)
                    });
                    assert!(env.error.is_none(), "{:?}", env.error);
                })
            })
            .collect(),
    );
    println!(
        "SHAPE {}",
        json!({ "largeVertices": large_vertices, "smallVertices": small_vertices, "weightsLargeMs": large,
                "weightsSmallMs": small, "weightsRatio": weights_ratio, "deformationMs": deformation,
                "skinned1080Ms": skinned, "unskinned1080Ms": unskinned, "renderRatio": render_ratio,
                "ikPreviewMs": preview,
                "bounds": { "weightsRatio": 15, "deformationCeilingMs": 40, "renderRatio": 3, "ikCeilingMs": 160 } })
    );
    assert!(large_vertices >= 9_000 && (900..=1_200).contains(&small_vertices), "{large_vertices} {small_vertices}");
    assert!(weights_ratio <= 15.0, "weights {large:.1} ms over {small:.1} ms = {weights_ratio:.2}");
    assert!(deformation <= 40.0, "the deformation's share of a frame {deformation:.1} ms");
    assert!(render_ratio <= 3.0, "skinned 1080 {skinned:.1} ms over unskinned {unskinned:.1} ms = {render_ratio:.2}");
    assert!(preview <= 160.0, "an IK preview {preview:.1} ms");
}

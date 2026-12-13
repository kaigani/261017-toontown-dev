//! M6 C6.3a, plan §12 and ruling F-96: the kernel budgets of bones and skinning on the workstation (30 samples each),
//! printed as one JSON receipt; run pinned both ways (`scripts/pinned-receipt.ps1`, F-39), the worse compared.
//!
//! - **Weights** for a skin of about 10,000 vertices and 30 bones (bound p95 ≤ 100 ms): the skin's TTSK payload
//!   (`canvas_skin`, through its job), each sample after a rest change, so its weights (05 §13.3 steps 2-3) are computed
//!   again; the payload's vertex count is in the receipt. Its CI shape (plan §12), the ratio to a skin of about 1,000
//!   vertices measured the same way (≤ 15), the smaller skin in a session of its own so that it is not in the frames
//!   below. For reference only (no bound), `anim.skeleton.deform.get` on 10,000 and 1,000 rest points: its answer names
//!   every bone's weight of every point (300,000 numbers at 10,000 points), and their ratio;
//! - **Deformation per frame**, the same skin (bound p95 ≤ 4 ms): a skinned frame at 64 × 36 with the weights warm (the
//!   pose changed each sample, the rest not), less the same frame with the skin not deformed (deformation off): the
//!   deformation's own share of a frame;
//! - **A bone tool's drag preview** (bound p95 ≤ 16 ms): a dry run of `anim.bone.reach.apply` (IK) on a 10-bone chain,
//!   as the drag previews it (F-62's rule);
//! - **The live redraw's per-move cost on the receipt skin** (ruling F-131 item 1, a target p95 ≤ 16 ms, F-96): the host
//!   read `scene_bone_preview` per pointer move of the Bone manipulator's body drag (the window's deformation of the
//!   skin by the answer's matrices is the playback receipt's per-frame work);
//! - **A skinned frame's render** at 1920 × 1080 (bound p95 ≤ 100 ms; the ratio to the unskinned frame ≤ 3).
//!
//! The CI shapes of these are `tests/c63a_budget_shapes.rs`.
//!
//! Run: `cargo run --release -p tt-executor --example c63_budgets > c63-budgets.json`.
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
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation, InvokeOptions, Origin};

const SAMPLES: usize = 30;

/// Line points of the large skin (about 10,000 payload vertices) and of the small one (about 1,000).
const LARGE_LINE: u32 = 480;
const SMALL_LINE: u32 = 24;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn summary(mut ms: Vec<f64>, bound: f64) -> Value {
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms[((ms.len() as f64 - 1.0) * q).round() as usize];
    let p95 = at(0.95);
    json!({ "samples": ms.len(), "p50Ms": at(0.5), "p95Ms": p95, "maxMs": ms[ms.len() - 1], "boundP95Ms": bound,
            "withinBound": p95 <= bound })
}

fn p95(mut ms: Vec<f64>) -> f64 {
    ms.sort_by(f64::total_cmp);
    ms[((ms.len() as f64 - 1.0) * 0.95).round() as usize]
}

fn time(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

fn session() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    ok(&h, "project.create", json!({"name": "Budgets"}));
    h
}

/// A skin: a pencil line of `line` points on a drawing element, in a skeleton with 30 freestanding bones along it.
/// Answers the element, the skeleton and the bones.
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
    // Black, the default palette's second swatch (ruling F-128): the first, a new project's current colour, is
    // transparent, so the line would be rendered unseen.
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

/// Weights as the product computes them once per rest change: the skin's TTSK payload (`canvas_skin`, its job when past
/// a frame's work), each sample after a rest change of `bone`, to the payload in hand. Answers the payload's vertex
/// count and the samples.
fn weights(h: &ExecutorHandle, el: &str, bone: &str) -> (usize, Vec<f64>) {
    let stamp = || -> String {
        let e = h.canvas_skin("cameraView", el, "0000000000000000", 0).unwrap_err();
        assert_eq!(e.code, "canvas.stale", "{e:?}");
        e.details["stamp"].as_str().unwrap().to_owned()
    };
    let payload = |st: &str| -> Vec<u8> {
        match h.canvas_skin("cameraView", el, st, 0) {
            Ok(b) => b,
            Err(e) if e.code == "canvas.pending" => {
                let job = e.details["jobId"].as_str().unwrap().to_owned();
                h.jobs().wait(&job, std::time::Duration::from_secs(600)).unwrap();
                h.canvas_skin("cameraView", el, st, 0).unwrap()
            }
            Err(e) => panic!("{e:?}"),
        }
    };
    let first = payload(&stamp());
    let vertices = tt_render::skin::decode_skin(&first).unwrap().weights.vertex_count();
    let samples = (0..SAMPLES)
        .map(|i| {
            ok(h, "anim.bone.rest.set", json!({"boneId": bone, "rotation": 1e-4 * (i + 1) as f64}));
            time(|| {
                let st = stamp();
                drop(payload(&st));
            })
        })
        .collect();
    (vertices, samples)
}

fn main() {
    let h = session();
    let (el, sk, bones) = skin(&h, LARGE_LINE);
    // 1. Weights for the large skin; its CI shape against the small skin, in a session of its own.
    let (vertices, weights_payload) = weights(&h, &el, &bones[0]);
    let (small_vertices, weights_small) = {
        let h = session();
        let (el, _, bones) = skin(&h, SMALL_LINE);
        weights(&h, &el, &bones[0])
    };
    let weights_ratio = p95(weights_payload.clone()) / p95(weights_small.clone()).max(1e-9);
    // 1b. For reference: anim.skeleton.deform.get on 10,000 and 1,000 rest points (each point's weights, its deformation
    // and a JSON answer naming every bone's weight).
    let rest_points = |n: usize| -> Vec<Value> {
        (0..n)
            .map(|i| {
                let t = i as f64 / n as f64;
                json!({"x": -3.0 + 6.0 * t, "y": 0.8 * (t * 41.0).sin()})
            })
            .collect()
    };
    let (p10k, p1k) = (rest_points(10_000), rest_points(1_000));
    let deform_get = |points: &Vec<Value>| -> Vec<f64> {
        (0..SAMPLES)
            .map(|_| {
                time(|| {
                    drop(ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 1, "points": points})));
                })
            })
            .collect()
    };
    let (deform10k, deform1k) = (deform_get(&p10k), deform_get(&p1k));
    let deform_ratio = p95(deform10k.clone()) / p95(deform1k.clone()).max(1e-9);
    // 2. Deformation per frame: a small frame, weights warm, the pose changed each sample; less deformation off.
    let small = json!({"frame": 1, "width": 64, "height": 36});
    let frame_with = |deform: bool| -> Vec<f64> {
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": deform}));
        ok(&h, "render.frame.run", small.clone());
        (0..SAMPLES)
            .map(|i| {
                ok(
                    &h,
                    "anim.bone.pose.set",
                    json!({"frame": 1, "bones": [{"boneId": bones[i % 30], "rotation": (i % 7) as f64 * 3.0}]}),
                );
                time(|| drop(ok(&h, "render.frame.run", small.clone())))
            })
            .collect()
    };
    let skinned_small = frame_with(true);
    let rigid_small = frame_with(false);
    let deform_share: Vec<f64> = {
        let mut a = skinned_small.clone();
        let mut b = rigid_small.clone();
        a.sort_by(f64::total_cmp);
        b.sort_by(f64::total_cmp);
        a.iter().zip(&b).map(|(x, y)| (x - y).max(0.0)).collect()
    };
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": true}));
    // 3. The IK drag preview: a 10-bone chain, the reach dry-run toward a moving target.
    let chain_sk = ok(&h, "anim.skeleton.create", json!({"name": "Chain"}))["skeletonId"].as_str().unwrap().to_owned();
    let mut parent = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": chain_sk, "root": {"x": 0, "y": 0}, "tip": {"x": 0.3, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    for i in 1..10 {
        parent = ok(&h, "anim.bone.create", json!({"skeletonId": chain_sk, "parentBoneId": parent, "tip": {"x": 0.3 * f64::from(i + 1), "y": 0.05 * f64::from(i)}}))
            ["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
    }
    let preview: Vec<f64> = (0..SAMPLES)
        .map(|i| {
            let a = i as f64 * 0.2;
            let params =
                json!({"boneId": parent, "frame": 1, "mode": "ik", "target": {"x": 2.0 * a.cos(), "y": 2.0 * a.sin()}});
            time(|| {
                let env = h.invoke(Invocation {
                    options: InvokeOptions { dry_run: true, ..InvokeOptions::default() },
                    ..Invocation::user("anim.bone.reach.apply", params)
                });
                assert!(env.error.is_none(), "{:?}", env.error);
            })
        })
        .collect();
    // 3b. A bone drag's live preview on the receipt skin (ruling F-131 item 1; design note 13 §11): the host read
    // `scene_bone_preview` per pointer move, the Bone manipulator's body drag of the middle bone turning about its root
    // (a pose drag: the release's commands as one dry run, the bone overlay, the furniture and the skin's matrices).
    ok(&h, "anim.tool.set", json!({"tool": "boneManipulate"}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bones[15]]}));
    let sc = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    let m: Vec<f64> = sc["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let to_view = |p: &Value| {
        let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    };
    let mid_bone = sc["staging"]["bones"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["bones"].as_array().unwrap().clone())
        .find(|b| b["boneId"] == bones[15].as_str())
        .unwrap();
    let (root, tip) = (to_view(&mid_bone["root"]), to_view(&mid_bone["tip"]));
    let body = ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0);
    let grab =
        h.scene_press(json!({"view": "cameraView", "x": body.0, "y": body.1})).unwrap()["grabId"].as_u64().unwrap();
    let per_move: Vec<f64> = (0..SAMPLES)
        .map(|i| {
            let a = 0.05 * (i + 1) as f64;
            let (dx, dy) = (body.0 - root.0, body.1 - root.1);
            let p = (root.0 + dx * a.cos() - dy * a.sin(), root.1 + dx * a.sin() + dy * a.cos());
            time(|| {
                let out = h.scene_bone_preview(json!({"view": "cameraView", "grabId": grab, "x": p.0, "y": p.1,
                                                      "modifiers": []}));
                assert!(out.is_ok(), "{out:?}");
            })
        })
        .collect();
    h.scene_abort(grab).unwrap();
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": []}));
    // 4. A skinned frame at 1920 × 1080 against the unskinned one.
    let full = json!({"frame": 1, "width": 1920, "height": 1080});
    let render = |deform: bool| -> Vec<f64> {
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": deform}));
        ok(&h, "render.frame.run", full.clone());
        (0..SAMPLES).map(|_| time(|| drop(ok(&h, "render.frame.run", full.clone())))).collect()
    };
    let skinned_full = render(true);
    let rigid_full = render(false);
    let render_ratio = p95(skinned_full.clone()) / p95(rigid_full.clone()).max(1e-9);
    let receipt = json!({
        "tool": "c63_budgets",
        "cores": std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned()),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "skin": { "bones": 30, "linePoints": LARGE_LINE, "payloadVertices": vertices },
        "smallSkin": { "bones": 30, "linePoints": SMALL_LINE, "payloadVertices": small_vertices },
        "weightsPayload": summary(weights_payload, 100.0),
        "weightsPayloadSmall": summary(weights_small, f64::INFINITY),
        "weightsRatioLargeToSmall": { "value": weights_ratio, "bound": 15.0, "withinBound": weights_ratio <= 15.0 },
        "deformGet10k": summary(deform10k, f64::INFINITY),
        "deformGet1k": summary(deform1k, f64::INFINITY),
        "deformGetRatio10kTo1k": { "value": deform_ratio, "reference": "no bound: the answer names 30 weights a point" },
        "deformationPerFrame": summary(deform_share, 4.0),
        "smallFrameSkinned": summary(skinned_small, f64::INFINITY),
        "smallFrameUndeformed": summary(rigid_small, f64::INFINITY),
        "ikPreview10Bones": summary(preview, 16.0),
        "bonePreviewPerMoveReceiptSkin": summary(per_move, 16.0),
        "skinnedRender1080": summary(skinned_full, 100.0),
        "unskinnedRender1080": summary(rigid_full, f64::INFINITY),
        "renderRatio": { "value": render_ratio, "bound": 3.0, "withinBound": render_ratio <= 3.0 },
        "origin": format!("{:?}", Origin::User),
    });
    println!("{}", serde_json::to_string_pretty(&receipt).unwrap());
}

//! M6 C6.3a (builder), design note 11 §2: bone kinematics, checked against matrices this test builds from 05 §13.2's
//! text (not from the product's answer, F-98 item 2):
//! - "A root bone (no parent bone) has its own position: B = T(x, y, 0) · R(θ), θ measured from the skeleton's +X axis."
//! - "Design decision — absolute channels: bone channels hold absolute values (not offsets from rest). A channel with
//!   no keys uses the rest value."
//! - "World transform of a bone = W(skeleton) · B."
//! - "The bone points along its local +X axis from root (0, 0) to tip (L, 0)."
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const ARM: &str = "scene:\"Intro\"/element:\"Arm\"";
const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";

type M = [f64; 16];

fn mul(a: &M, b: &M) -> M {
    let mut out = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            out[r * 4 + c] = (0..4).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    out
}

fn translate(x: f64, y: f64) -> M {
    [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn rotate(deg: f64) -> M {
    let (s, c) = deg.to_radians().sin_cos();
    [c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn apply(m: &M, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[1] * y + m[3], m[4] * x + m[5] * y + m[7])
}

fn world(h: &ExecutorHandle, node: &str, frame: u32) -> (M, Value) {
    let r = ok(h, "anim.evaluate", json!({"nodeIds": [node], "frames": [frame]}));
    let n = r["frames"][0]["nodes"][0].clone();
    let m: Vec<f64> = n["world"]["matrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    (m.try_into().unwrap(), n)
}

fn close(a: &M, b: &M) {
    for i in 0..16 {
        assert!((a[i] - b[i]).abs() < 1e-6, "element {i}: {} against {}\n{a:?}\n{b:?}", a[i], b[i]);
    }
}

#[test]
fn a_root_bone_is_its_matrix_under_the_skeleton_rest_values_where_unkeyed() {
    let h = fixture();
    let (skel, _) = world(&h, RIG, 1);
    let (arm, n) = world(&h, ARM, 1);
    // The fixture's rest: x 0, y 1, rotation 90, length 1.5; its rotation is keyed 0 at frame 1 (absolute: the key's 0,
    // not the rest 90); x, y and length have no keys and are the rest values.
    let expect = mul(&skel, &mul(&translate(0.0, 1.0), &rotate(0.0)));
    close(&arm, &expect);
    // The box is the root-to-tip segment (root (0, 0) and tip (L, 0) through the world matrix).
    let (rx, ry) = apply(&expect, 0.0, 0.0);
    let (tx, ty) = apply(&expect, 1.5, 0.0);
    let b = &n["bounds"];
    assert!((b["minX"].as_f64().unwrap() - rx.min(tx)).abs() < 1e-6, "{b}");
    assert!((b["maxY"].as_f64().unwrap() - ry.max(ty)).abs() < 1e-6, "{b}");
}

#[test]
fn keyed_channels_are_absolute_and_a_channel_without_keys_is_its_rest_value() {
    let h = fixture();
    let arm = get(&h, ARM)["id"].as_str().unwrap().to_owned();
    // Rotation keyed 30 at frame 1 (absolute, not added to the rest 90); x and y unkeyed keep the rest 0 and 1.
    ok(&h, "anim.function.key.set", json!({"nodeId": arm, "channel": "rotation", "frame": 1, "value": 30}));
    ok(&h, "anim.function.key.add", json!({"nodeId": arm, "channel": "bone.length", "frame": 1, "value": 2}));
    let (skel, _) = world(&h, RIG, 1);
    let (got, n) = world(&h, ARM, 1);
    let expect = mul(&skel, &mul(&translate(0.0, 1.0), &rotate(30.0)));
    close(&got, &expect);
    // The tip follows the keyed length 2.
    let (tx, ty) = apply(&expect, 2.0, 0.0);
    let (rx, ry) = apply(&expect, 0.0, 0.0);
    let b = &n["bounds"];
    assert!((b["maxX"].as_f64().unwrap() - rx.max(tx)).abs() < 1e-6, "{b}");
    assert!((b["minY"].as_f64().unwrap() - ry.min(ty)).abs() < 1e-6, "{b}");
    // Keyed x moves the root bone (a root bone's position channels are used).
    ok(&h, "anim.function.key.add", json!({"nodeId": arm, "channel": "bone.x", "frame": 1, "value": 0.5}));
    let (moved, _) = world(&h, ARM, 1);
    close(&moved, &mul(&skel, &mul(&translate(0.5, 1.0), &rotate(30.0))));
}

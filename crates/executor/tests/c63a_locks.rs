//! M6 C6.3a fix round, ruling F-120 (04 line 72: "A locked element cannot be selected or edited in the scene-planning
//! views"; D-80: the element lock is a scene-planning aid, an agent addressing the element by id still acts): a node
//! selected and then locked. Every scene tool: no furniture in the scene answer and no press grabs it; the Rotate tool's
//! arms leave it out; the arrow and depth nudges have no target; the Properties fields' commands and an agent's commands
//! still act. The bone tools: 04 §10.4 makes the lock per element (it does not pass to children), so a bone under a
//! locked parent bone is still grabbed, but no natural-movement gesture rotates a locked bone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Map, Value, json};
use tt_executor::{ExecutorHandle, Origin};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";
const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";
const ARM: &str = "scene:\"Intro\"/element:\"Arm\"";

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn staging(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()["staging"].clone()
}

fn events(points: &[(f64, f64)]) -> Vec<Value> {
    let n = points.len();
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let ty = if i == 0 {
                "down"
            } else if i + 1 == n {
                "up"
            } else {
                "move"
            };
            json!({"type": ty, "x": p.0, "y": p.1, "modifiers": []})
        })
        .collect()
}

/// The commands a drag from `a` to `b` in the Camera view sends.
fn sent(h: &ExecutorHandle, a: (f64, f64), b: (f64, f64)) -> Vec<Value> {
    let pts: Vec<(f64, f64)> =
        (0..=6).map(|k| (a.0 + (b.0 - a.0) * f64::from(k) / 6.0, a.1 + (b.1 - a.1) * f64::from(k) / 6.0)).collect();
    let env = h.pointer(Origin::User, json!({"view": "cameraView", "events": events(&pts)}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().cloned().unwrap_or_default()
}

fn params(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

/// Every scene tool with furniture: Bob selected, then locked. Before the lock the furniture is there (so the test
/// would see it); after it there is none, and a drag on the box's centre, a corner and the rotation zone sends nothing.
#[test]
fn a_locked_selected_node_has_no_furniture_and_takes_no_press() {
    for tool in ["select", "transform", "rotate", "skew", "scale", "record"] {
        let h = fixture();
        ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
        ok(&h, "anim.tool.set", json!({"tool": tool}));
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [id(&h, BOB)]}));
        let f = staging(&h)["furniture"].clone();
        assert!(f["box"].is_array(), "{tool}: furniture before the lock: {f}");
        let b: Vec<f64> = f["box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let centre = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let corner = (b[0], b[1]);
        let outside = (b[2] + 12.0, b[3] + 12.0);
        ok(&h, "element.lock.set", json!({"elementIds": [BOB], "locked": true}));
        let st = staging(&h);
        assert!(st["furniture"].is_null(), "{tool}: no furniture for a locked node: {}", st["furniture"]);
        assert_eq!(
            ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"],
            json!([id(&h, BOB)]),
            "{tool}: still selected"
        );
        let before = h.snapshot().unwrap().unwrap().document_rev();
        for (what, at) in [("centre", centre), ("corner", corner), ("outside", outside)] {
            let s = sent(&h, at, (at.0 + 30.0, at.1 + 10.0));
            assert!(
                s.iter().all(|c| c["params"].to_string().find(&id(&h, BOB)).is_none()),
                "{tool}, the {what}: a command names the locked node: {s:?}"
            );
        }
        assert_eq!(h.snapshot().unwrap().unwrap().document_rev(), before, "{tool}: nothing changed");
    }
}

/// The Rotate tool's arms (05 line 374) leave a locked selected peg out.
#[test]
fn the_rotate_tools_arms_leave_a_locked_peg_out() {
    let h = fixture();
    ok(&h, "anim.display.arms.set", json!({"enabled": true}));
    ok(&h, "anim.tool.set", json!({"tool": "rotate"}));
    let kid =
        ok(&h, "element.create", json!({"type": "drawing", "name": "Kid", "parentId": PEG}))["elementIds"][0].clone();
    let _ = kid;
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [id(&h, PEG)]}));
    let arms = |h: &ExecutorHandle| staging(h)["arms"].as_array().map_or(0, Vec::len);
    let before = arms(&h);
    assert!(before > 0, "the peg has its arms before the lock");
    ok(&h, "element.lock.set", json!({"elementIds": [PEG], "locked": true}));
    assert_eq!(arms(&h), 0, "no arms for a locked peg (there were {before})");
}

/// F-120 item 3: the arrow nudge and the depth nudge on a locked selected node have no target (view interaction); the
/// Properties fields' command (`anim.transform.set` by id) and an agent's command still act.
#[test]
fn nudges_skip_a_locked_node_and_commands_by_id_still_act() {
    let h = fixture();
    let bob = id(&h, BOB);
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bob]}));
    ok(&h, "element.lock.set", json!({"elementIds": [BOB], "locked": true}));
    let nudge = h
        .availability(vec![(
            "anim.transform.set".into(),
            params(json!({"relative": true, "target": "static", "position": {"x": 1.0, "y": 0.0, "z": 0.0}})),
        )])
        .unwrap()
        .remove(0);
    assert_eq!(nudge.params["nodeIds"], json!([]), "the arrow nudge has no target: {nudge:?}");
    let depth =
        h.availability(vec![("anim.depth.move".into(), params(json!({"direction": "forward"})))]).unwrap().remove(0);
    assert_eq!(depth.params["nodeIds"], json!([]), "the depth nudge has no target either: {depth:?}");
    // The Properties panel's transform fields and an agent's commands address the node by id: they act.
    let before = get(&h, BOB)["transform"]["offset"]["x"].as_f64().unwrap_or(0.0);
    ok(&h, "anim.transform.set", json!({"nodeIds": [bob], "target": "static", "position": {"x": before + 1.0}}));
    let after = get(&h, BOB)["transform"]["offset"]["x"].as_f64().unwrap_or(0.0);
    assert!((after - before - 1.0).abs() < 1e-9, "a command by id acts: {before} -> {after}");
}

/// The bone tools (04 §10.4: the lock is per element; F-117 item 1: a locked skeleton locks its bones): a bone whose
/// parent bone is locked is still grabbed by the manipulator; the inverse tool does not grab it (its chain would turn
/// the locked parent); the forward tool does not grab the parent of a locked bone (its follow-through would turn it).
#[test]
fn bone_locks_are_per_bone_and_no_natural_movement_turns_a_locked_bone() {
    let setup = |tool: &str| {
        let h = fixture();
        ok(&h, "app.context.set", json!({"frame": 1}));
        let hand = ok(
            &h,
            "anim.bone.create",
            json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 2.5, "y": 3.5}, "name": "Hand"}),
        )["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(&h, "anim.tool.set", json!({"tool": tool}));
        (h, hand)
    };
    let view = |h: &ExecutorHandle, bone: &str| {
        let s = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
        let m: Vec<f64> = s["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let b =
            s["staging"]["bones"][0]["bones"].as_array().unwrap().iter().find(|b| b["boneId"] == bone).unwrap().clone();
        let p = |q: &Value| {
            let (x, y) = (q[0].as_f64().unwrap(), q[1].as_f64().unwrap());
            (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
        };
        (p(&b["root"]), p(&b["tip"]))
    };
    let arm_id = |h: &ExecutorHandle| id(h, ARM);
    // The manipulator: the Hand (its parent Arm locked) is grabbed.
    let (h, hand) = setup("boneManipulate");
    ok(&h, "element.lock.set", json!({"elementIds": [ARM], "locked": true}));
    let (_, tip) = view(&h, &hand);
    let s = sent(&h, (tip.0 - 1.0, tip.1), (tip.0 + 20.0, tip.1 - 20.0));
    assert_eq!(s.last().map(|c| c["commandId"].clone()), Some(json!("anim.bone.pose.set")), "{s:?}");
    // The inverse tool on the Hand: its chain holds the locked Arm, so nothing is sent.
    let (h, hand) = setup("boneInverse");
    ok(&h, "element.lock.set", json!({"elementIds": [ARM], "locked": true}));
    let (_, tip) = view(&h, &hand);
    assert!(sent(&h, (tip.0 - 1.0, tip.1), (tip.0 + 20.0, tip.1 - 20.0)).is_empty(), "inverse: the Arm is locked");
    // The forward tool on the Arm: its child Hand is locked, so nothing is sent.
    let (h, hand) = setup("boneForward");
    ok(&h, "element.lock.set", json!({"elementIds": [hand], "locked": true}));
    let arm = arm_id(&h);
    let (r, t) = view(&h, &arm);
    let mid = ((r.0 + t.0) / 2.0, (r.1 + t.1) / 2.0);
    assert!(sent(&h, mid, (mid.0 + 10.0, mid.1 - 30.0)).is_empty(), "forward: the Hand is locked");
}

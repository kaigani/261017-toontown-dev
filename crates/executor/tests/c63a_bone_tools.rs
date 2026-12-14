//! M6 C6.3a step 4 (builder), design note 11 §6 (05 §13.4): the bone tools in the gesture kernel, Camera view only.
//! Each drag starts from points the scene answer's bone overlay gives (`docs/canvas-format.md` §19.6), mapped to view
//! pixels by the answer's `cameraToView`. Each expected result comes from the gesture's own geometry in view pixels
//! (ruling F-98 item 2): a tip dragged ends at the release point; a body dragged keeps its length and turns its tip
//! onto the ray from its root through the release point; a root dragged moves by the drag.
//!
//! The fixture's skeleton "Rig" has the bone "Arm" (rest at (0, 1) pointing up, length 1.5; rotation keyed 0 at frame 1,
//! so at frame 1 it points along +X).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";
const ARM: &str = "scene:\"Intro\"/element:\"Arm\"";
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

type V = (f64, f64);

fn events(points: &[V], mods: &[&str]) -> Vec<Value> {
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
            json!({"type": ty, "x": p.0, "y": p.1, "modifiers": mods})
        })
        .collect()
}

/// A drag in a view from `a` to `b` in eight steps; the commands it sent.
fn drag(h: &ExecutorHandle, view: &str, a: V, b: V, mods: &[&str]) -> Vec<Value> {
    let pts: Vec<V> =
        (0..=8).map(|k| (a.0 + (b.0 - a.0) * f64::from(k) / 8.0, a.1 + (b.1 - a.1) * f64::from(k) / 8.0)).collect();
    let env = h.pointer(Origin::User, json!({"view": view, "events": events(&pts, mods)}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().cloned().unwrap_or_default()
}

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}

/// A bone's root and tip in view pixels, from the overlay (camera output pixels) and the answer's `cameraToView`.
fn bone_view(h: &ExecutorHandle, bone: &str) -> (V, V) {
    let sc = scene(h);
    let m: Vec<f64> = sc["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let to_view = |p: &Value| {
        let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    };
    let b = sc["staging"]["bones"]
        .as_array()
        .unwrap_or_else(|| panic!("no bone overlay: {}", sc["staging"]))
        .iter()
        .flat_map(|s| s["bones"].as_array().unwrap().clone())
        .find(|b| b["boneId"] == bone)
        .unwrap_or_else(|| panic!("no bone {bone} in the overlay"));
    (to_view(&b["root"]), to_view(&b["tip"]))
}

fn near(a: V, b: V, tol: f64, what: &str) {
    let d = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    assert!(d <= tol, "{what}: {a:?} against {b:?} ({d} px)");
}

fn len(a: V, b: V) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// The fixture at frame 1 with `tool`, the Arm selected.
fn ready(tool: &str) -> (ExecutorHandle, String) {
    let h = fixture();
    ok(&h, "app.context.set", json!({"frame": 1}));
    ok(&h, "anim.tool.set", json!({"tool": tool}));
    let arm = id(&h, ARM);
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [arm]}));
    (h, arm)
}

/// A point turned about `c` by `deg` degrees in view pixels.
fn turned(c: V, p: V, deg: f64) -> V {
    let (s, co) = deg.to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * co - dy * s, c.1 + dx * s + dy * co)
}

#[test]
fn the_bone_tools_are_chosen_and_the_overlay_draws_the_bones() {
    let (h, arm) = ready("boneManipulate");
    assert_eq!(ok(&h, "anim.tool.get", json!({}))["tool"], "boneManipulate");
    let sc = scene(&h);
    let rig = &sc["staging"]["bones"][0];
    assert_eq!(rig["skeletonId"], id(&h, RIG));
    assert_eq!(rig["bones"][0]["boneId"], arm);
    assert_eq!(rig["bones"][0]["selected"], true);
    assert!(rig["rootMarker"].is_array(), "show root is on in the fixture");
    let (root, tip) = bone_view(&h, &arm);
    assert!(len(root, tip) > 5.0, "the Arm is drawn with a length: {root:?} {tip:?}");
}

/// The Bone manipulator's round tip handle (05 §13.4: "rotate and stretch in one movement"): the tip ends at the release
/// point; keyed at the current frame.
#[test]
fn the_manipulators_tip_handle_puts_the_tip_at_the_pointer() {
    let (h, arm) = ready("boneManipulate");
    let (root, tip) = bone_view(&h, &arm);
    let to = turned(root, (root.0 + (tip.0 - root.0) * 1.4, root.1 + (tip.1 - root.1) * 1.4), 40.0);
    let sent = drag(&h, "cameraView", tip, to, &[]);
    assert_eq!(sent.last().unwrap()["commandId"], "anim.bone.pose.set", "{sent:?}");
    let (r2, t2) = bone_view(&h, &arm);
    near(r2, root, 1e-6, "the root stays");
    near(t2, to, 0.5, "the tip at the pointer");
}

/// The Bone manipulator's body drag (05 §13.4: "drag the body → rotate"): the length kept, the tip on the ray from the
/// root through the release point.
#[test]
fn the_manipulators_body_drag_turns_the_bone_about_its_root() {
    let (h, arm) = ready("boneManipulate");
    let (root, tip) = bone_view(&h, &arm);
    let mid = ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0);
    let to = turned(root, mid, -60.0);
    drag(&h, "cameraView", mid, to, &[]);
    let (r2, t2) = bone_view(&h, &arm);
    near(r2, root, 1e-6, "the root stays");
    assert!((len(r2, t2) - len(root, tip)).abs() < 0.5, "the length kept");
    near(t2, turned(root, tip, -60.0), 0.5, "the tip turned by the swept angle");
}

/// The Bone manipulator's square root handle (root bones): the root moves by the drag.
#[test]
fn the_manipulators_root_handle_moves_a_root_bone() {
    let (h, arm) = ready("boneManipulate");
    let (root, tip) = bone_view(&h, &arm);
    let to = (root.0 + 30.0, root.1 + 18.0);
    drag(&h, "cameraView", root, to, &[]);
    let (r2, t2) = bone_view(&h, &arm);
    near(r2, to, 0.5, "the root moved by the drag");
    near(t2, (tip.0 + 30.0, tip.1 + 18.0), 0.5, "the tip with it");
}

/// Bone setup (05 §13.4: "Edits rest values without animation"): the tip handle sets the rest, no key is made.
#[test]
fn bone_setup_edits_the_rest_values() {
    let (h, arm) = ready("boneSetup");
    // At rest the Arm points up: its rotation key (0 at frame 1) is removed so the frame shows the rest.
    ok(&h, "anim.function.key.remove", json!({"nodeId": ARM, "channel": "rotation", "frames": [1]}));
    let (root, tip) = bone_view(&h, &arm);
    let to = turned(root, tip, 30.0);
    let sent = drag(&h, "cameraView", tip, to, &[]);
    assert_eq!(sent.last().unwrap()["commandId"], "anim.bone.rest.set", "{sent:?}");
    let (_, t2) = bone_view(&h, &arm);
    near(t2, to, 0.5, "the rest tip at the pointer");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    let keys =
        ok(&h, "anim.function.get", json!({"nodeId": ARM, "channel": "rotation"}))["keys"].as_array().unwrap().len();
    assert_eq!(keys, 0, "no key: {sk}");
}

/// The Bone creator (05 §13.4): chained to the selected bone (its root at that bone's tip, its tip at the release);
/// with the new-chain modifier (interim: the alternate one) freestanding from the press point.
#[test]
fn the_bone_creator_chains_to_the_selected_bone_or_starts_a_new_chain() {
    let (h, arm) = ready("boneCreate");
    let (_, tip) = bone_view(&h, &arm);
    let to = (tip.0 + 40.0, tip.1 - 25.0);
    let sent = drag(&h, "cameraView", (tip.0 + 5.0, tip.1 + 5.0), to, &[]);
    assert_eq!(sent.last().unwrap()["commandId"], "anim.bone.create", "{sent:?}");
    let new = ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"][0].as_str().unwrap().to_owned();
    let (r, t) = bone_view(&h, &new);
    near(r, tip, 0.5, "chained: the root at the Arm's tip");
    near(t, to, 0.5, "the tip at the release");
    // The new bone is selected, so the next is chained to it; with the alternate modifier, freestanding.
    let (a, b) = ((tip.0 - 60.0, tip.1 + 40.0), (tip.0 - 20.0, tip.1 + 70.0));
    drag(&h, "cameraView", a, b, &["alt"]);
    let free = ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"][0].as_str().unwrap().to_owned();
    let (r, t) = bone_view(&h, &free);
    near(r, a, 0.5, "freestanding: the root at the press");
    near(t, b, 0.5, "the tip at the release");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    let parent =
        |b: &str| sk["bones"].as_array().unwrap().iter().find(|x| x["id"] == b).unwrap()["parentBoneId"].clone();
    assert_eq!(parent(&new), json!(arm));
    assert_eq!(parent(&free), Value::Null);
}

/// The Bone creator with no skeleton active and a drawing element selected (05 §13.4): a skeleton is made, the element
/// in its skin, and the bone, in one undo step.
#[test]
fn the_bone_creator_makes_a_skeleton_for_a_selected_drawing_in_one_step() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"frame": 1}));
    ok(&h, "anim.tool.set", json!({"tool": "boneCreate"}));
    let bob = id(&h, BOB);
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bob]}));
    let steps = |h: &ExecutorHandle| ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
    let before = steps(&h);
    let (a, b) = ((300.0, 300.0), (360.0, 260.0));
    let sent = drag(&h, "cameraView", a, b, &[]);
    let ids: Vec<&str> = sent.iter().map(|c| c["commandId"].as_str().unwrap()).collect();
    assert_eq!(ids, ["anim.skeleton.create", "anim.bone.create"], "{sent:?}");
    assert_eq!(steps(&h), before + 1, "one undo step");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": "scene:\"Intro\"/element:\"Skeleton 1\""}));
    assert_eq!(sk["skinIds"], json!([bob]));
    let bone = sk["bones"][0]["id"].as_str().unwrap().to_owned();
    let (r, t) = bone_view(&h, &bone);
    near(r, a, 0.5, "the root at the press");
    near(t, b, 0.5, "the tip at the release");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(
        err(&h, "anim.skeleton.get", json!({"skeletonId": "scene:\"Intro\"/element:\"Skeleton 1\""})).code,
        "anim.notFound"
    );
}

/// Ruling F-98 item 3: a Bone creator drag cancelled with Escape (the window drops its press, `scene_abort`) leaves no
/// skeleton behind: no element, no undo step, the selected drawing still where it was; the release of the dropped grab
/// is refused as an unknown grab and sends nothing.
#[test]
fn a_cancelled_bone_creator_drag_leaves_no_skeleton() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"frame": 1}));
    ok(&h, "anim.tool.set", json!({"tool": "boneCreate"}));
    let bob = id(&h, BOB);
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bob]}));
    let history = ok(&h, "edit.history.get", json!({}))["entries"].clone();
    let elements = ok(&h, "element.list", json!({}));
    let before = get(&h, BOB);
    let (a, b) = ((300.0, 300.0), (360.0, 260.0));
    let grab = h.scene_press(json!({"view": "cameraView", "x": a.0, "y": a.1})).unwrap()["grabId"].as_u64().unwrap();
    h.scene_abort(grab).unwrap();
    let env = h.pointer_in_window_grab(
        Origin::User,
        json!({"view": "cameraView", "events": events(&[a, b], &[])}),
        Some(grab),
    );
    let e = env.error.as_ref().unwrap_or_else(|| panic!("the dropped grab was released: {env:?}"));
    assert_eq!((e.code.as_str(), e.details["reason"].as_str()), ("gesture.targetChanged", Some("unknownGrab")));
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"], history, "no undo step");
    assert_eq!(ok(&h, "element.list", json!({})), elements, "no skeleton");
    assert_eq!(get(&h, BOB), before, "the drawing where it was");
}

/// Natural movement, inverse (05 §13.4): the chain's tip follows the pointer (CCD); forward: a rotation Δ of a bone adds
/// −Δ · 0.5 to its child's local rotation.
#[test]
fn natural_movement_inverse_reaches_and_forward_lags_the_child() {
    let (h, arm) = ready("boneCreate");
    let (_, tip) = bone_view(&h, &arm);
    let to = (tip.0 + 50.0, tip.1);
    drag(&h, "cameraView", (tip.0 + 3.0, tip.1), to, &[]);
    let child = ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"][0].as_str().unwrap().to_owned();
    // Inverse: the child's tip dragged to a point the two-bone chain reaches.
    ok(&h, "anim.tool.set", json!({"tool": "boneInverse"}));
    let (root, _) = bone_view(&h, &arm);
    let (_, ctip) = bone_view(&h, &child);
    let target = turned(root, ctip, -25.0);
    let sent = drag(&h, "cameraView", ctip, target, &[]);
    assert_eq!(sent.last().unwrap()["commandId"], "anim.bone.reach.apply", "{sent:?}");
    let (_, reached) = bone_view(&h, &child);
    // CCD stops after at most 20 iterations (05 line 974), so the tip may stop short of the 0.001-field tolerance: it
    // comes most of the way, within 2 view pixels here.
    assert!(len(reached, target) < len(ctip, target) / 10.0, "the tip moved toward the target");
    near(reached, target, 2.0, "the chain's tip at the target");
    // Forward: the Arm's body turned by 30 degrees in view pixels; the child's local rotation moves by −15.
    ok(&h, "anim.tool.set", json!({"tool": "boneForward"}));
    let local = |h: &ExecutorHandle| {
        let sk = ok(h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
        sk["bones"].as_array().unwrap().iter().find(|x| x["id"] == child).unwrap()["current"]["rotation"]
            .as_f64()
            .unwrap()
    };
    let (arm_rot, before) = {
        let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
        let a = sk["bones"].as_array().unwrap().iter().find(|x| x["id"] == arm).unwrap()["current"]["rotation"]
            .as_f64()
            .unwrap();
        (a, local(&h))
    };
    let (r, t) = bone_view(&h, &arm);
    let mid = ((r.0 + t.0) / 2.0, (r.1 + t.1) / 2.0);
    drag(&h, "cameraView", mid, turned(r, mid, -30.0), &[]);
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    let arm_after = sk["bones"].as_array().unwrap().iter().find(|x| x["id"] == arm).unwrap()["current"]["rotation"]
        .as_f64()
        .unwrap();
    // Ruling F-117 item 4 (F-95: the expected angle from the gesture's geometry): the pointer turned −30 degrees about
    // the Arm's root in view pixels (y down); the skeleton's plane here is a similarity with y up, so in skeleton space
    // the turn is +30 degrees. The Arm turns by exactly that, and its child's local rotation moves by −15 (05 line 975:
    // "adds −Δ · 0.5ᵏ … k = 1 for direct children").
    let delta = arm_after - arm_rot;
    assert!((delta - 30.0).abs() < 1e-6, "the Arm turned {delta}, not the drag's 30");
    assert!(
        (local(&h) - (before - 15.0)).abs() < 1e-6,
        "the child lags by 15: {} against {}",
        local(&h),
        before - 15.0
    );
}

/// Bone influence (05 §13.4): an elliptical zone's length radius handle dragged along the bone's axis ends at the
/// release point (the zone's outline point on the axis, from the overlay).
#[test]
fn bone_influence_drags_a_zone_radius() {
    let (h, arm) = ready("boneInfluence");
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": ARM, "type": "elliptical", "lengthRadius": 1.0, "widthRadius": 0.4, "regionPath": []}),
    );
    ok(&h, "anim.display.envelopes.set", json!({"enabled": true}));
    let sc = scene(&h);
    let m: Vec<f64> = sc["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let v = |p: &Value| {
        let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    };
    let zone = &sc["staging"]["bones"][0]["zones"][0]["points"];
    let (handle, opposite) = (v(&zone[0]), v(&zone[16]));
    let mid = ((handle.0 + opposite.0) / 2.0, (handle.1 + opposite.1) / 2.0);
    let to = (mid.0 + (handle.0 - mid.0) * 1.5, mid.1 + (handle.1 - mid.1) * 1.5);
    let sent = drag(&h, "cameraView", handle, to, &[]);
    assert_eq!(sent.last().unwrap()["commandId"], "anim.bone.influence.set", "{sent:?}");
    let sc = scene(&h);
    let zone = &sc["staging"]["bones"][0]["zones"][0]["points"];
    near(v(&zone[0]), to, 0.5, "the length radius handle at the release");
    let _ = arm;
}

/// Bone parent (05 §13.4): a freestanding bone dropped onto another becomes its child; onto empty space, a root again.
#[test]
fn bone_parent_drops_a_chain_onto_a_bone_or_empty_space() {
    let (h, arm) = ready("boneCreate");
    let (root, _) = bone_view(&h, &arm);
    let (a, b) = ((root.0 - 80.0, root.1 + 60.0), (root.0 - 40.0, root.1 + 90.0));
    drag(&h, "cameraView", a, b, &["alt"]);
    let free = ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"][0].as_str().unwrap().to_owned();
    ok(&h, "anim.tool.set", json!({"tool": "boneParent"}));
    let (r, t) = bone_view(&h, &free);
    let (ar, at) = bone_view(&h, &arm);
    let mid = ((r.0 + t.0) / 2.0, (r.1 + t.1) / 2.0);
    let sent = drag(&h, "cameraView", mid, ((ar.0 + at.0) / 2.0, (ar.1 + at.1) / 2.0), &[]);
    assert_eq!(sent.last().unwrap()["commandId"], "anim.bone.parent.set", "{sent:?}");
    let parent = |h: &ExecutorHandle| {
        let sk = ok(h, "anim.skeleton.get", json!({"skeletonId": RIG}));
        sk["bones"].as_array().unwrap().iter().find(|x| x["id"] == free).unwrap()["parentBoneId"].clone()
    };
    assert_eq!(parent(&h), json!(arm));
    let (r, t) = bone_view(&h, &free);
    let mid = ((r.0 + t.0) / 2.0, (r.1 + t.1) / 2.0);
    drag(&h, "cameraView", mid, (mid.0 + 200.0, mid.1 + 150.0), &[]);
    assert_eq!(parent(&h), Value::Null);
}

/// The commands a drag answers, refused or not (the tests below expect none or a refusal).
fn answered(h: &ExecutorHandle, a: V, b: V) -> tt_executor::Envelope {
    let pts: Vec<V> =
        (0..=8).map(|k| (a.0 + (b.0 - a.0) * f64::from(k) / 8.0, a.1 + (b.1 - a.1) * f64::from(k) / 8.0)).collect();
    h.pointer(Origin::User, json!({"view": "cameraView", "events": events(&pts, &[])}))
}

fn sent_nothing(h: &ExecutorHandle, a: V, b: V, what: &str) {
    let before = h.snapshot().unwrap().unwrap().document_rev();
    let env = answered(h, a, b);
    assert!(env.is_ok(), "{what}: {env:?}");
    let sent = env.result.unwrap()["commands"].as_array().cloned().unwrap_or_default();
    assert!(sent.is_empty(), "{what}: {sent:?}");
    assert_eq!(h.snapshot().unwrap().unwrap().document_rev(), before, "{what}: nothing changed");
}

/// Ruling F-117 item 1 (04 line 72: "A locked element cannot be selected or edited in the scene-planning views"): no
/// bone tool's press grabs a handle, the tip, the body or a zone handle of a locked bone, selected or not, nor of a
/// bone under a locked skeleton.
#[test]
fn a_locked_bone_or_skeleton_takes_no_press() {
    for (tool, lock) in [
        ("boneSetup", ARM),
        ("boneManipulate", ARM),
        ("boneForward", ARM),
        ("boneInverse", ARM),
        ("boneInfluence", ARM),
        ("boneParent", ARM),
        ("boneManipulate", RIG),
        ("boneInfluence", RIG),
    ] {
        let (h, arm) = ready(tool);
        ok(
            &h,
            "anim.bone.influence.set",
            json!({"boneId": ARM, "type": "elliptical", "lengthRadius": 1.0, "widthRadius": 0.4, "regionPath": []}),
        );
        ok(&h, "anim.display.envelopes.set", json!({"enabled": true}));
        let sc = scene(&h);
        let m: Vec<f64> =
            sc["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let zone = &sc["staging"]["bones"][0]["zones"][0]["points"][0];
        let (zx, zy) = (zone[0].as_f64().unwrap(), zone[1].as_f64().unwrap());
        let zone_at = (m[0] * zx + m[2] * zy + m[4], m[1] * zx + m[3] * zy + m[5]);
        let (root, tip) = bone_view(&h, &arm);
        let mid = ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0);
        ok(&h, "element.lock.set", json!({"elementIds": [lock], "locked": true}));
        for (what, at) in [("root handle", root), ("tip handle", tip), ("body", mid), ("zone handle", zone_at)] {
            sent_nothing(&h, at, (at.0 + 25.0, at.1 - 15.0), &format!("{tool}, {lock} locked: the {what}"));
        }
    }
}

/// Ruling F-117 item 2 (04 line 71: "A hidden element is not drawn in the scene-planning views"; canvas-format §19.6:
/// "One item per skeleton whose bones are shown"): a skeleton hidden in the scene, or under a hidden peg, is not in the
/// overlay and takes no press; with *selection always visible* on, a selected hidden skeleton is shown, as the Camera
/// view's entries are.
#[test]
fn a_hidden_skeleton_is_not_drawn_or_picked() {
    for under_peg in [false, true] {
        let (h, arm) = ready("boneForward");
        let (root, tip) = bone_view(&h, &arm);
        let mid = ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0);
        let hidden = if under_peg {
            let peg = ok(&h, "element.create", json!({"type": "peg", "name": "Holder", "above": RIG}))["elementIds"][0]
                .as_str()
                .unwrap()
                .to_owned();
            ok(&h, "anim.hierarchy.attach", json!({"childIds": [RIG], "parentId": peg}));
            peg
        } else {
            RIG.to_owned()
        };
        ok(&h, "element.visibility.set", json!({"elementIds": [hidden], "scope": "scene", "visible": false}));
        let sc = scene(&h);
        let listed = sc["staging"]["bones"].as_array().map_or(0, Vec::len);
        assert_eq!(listed, 0, "under a hidden peg: {under_peg}: {}", sc["staging"]["bones"]);
        sent_nothing(&h, mid, (mid.0 + 20.0, mid.1 - 30.0), &format!("hidden (under a peg: {under_peg})"));
        // Selection always visible: the selected skeleton is shown again.
        ok(&h, "prefs.set", json!({"values": {"staging.selection.alwaysVisible": true}}));
        ok(&h, "edit.selection.set", json!({"context": "timeline", "ids": [id(&h, RIG)]}));
        let listed = scene(&h)["staging"]["bones"].as_array().map_or(0, Vec::len);
        assert_eq!(listed, 1, "kept visible by its selection (under a peg: {under_peg})");
    }
}

/// Ruling F-117 item 2, a bone outside its own start and duration (05 §19.1.4: no key can be set there): it is drawn
/// (its held values still act on the skin) but takes no press.
#[test]
fn a_bone_outside_its_range_is_drawn_but_not_picked() {
    let (h, arm) = ready("boneManipulate");
    let (root, tip) = bone_view(&h, &arm);
    ok(&h, "element.timing.set", json!({"elementIds": [ARM], "start": 10, "duration": 5}));
    let sc = scene(&h);
    assert_eq!(sc["staging"]["bones"][0]["bones"][0]["boneId"], arm, "still drawn at frame 1");
    sent_nothing(&h, tip, (tip.0 + 20.0, tip.1 - 20.0), "outside its range: the tip");
    let _ = root;
}

/// Ruling F-117 item 3 (05 line 977: "Dropping in empty space unparents the bone"): a Bone parent drag released on the
/// dragged bone itself is not empty space and sends nothing; released on its descendant, the command's
/// `anim.hierarchyCycle` refusal is what the person sees.
#[test]
fn a_bone_parent_release_on_itself_or_its_descendant() {
    let (h, arm) = ready("boneCreate");
    let (_, tip) = bone_view(&h, &arm);
    drag(&h, "cameraView", (tip.0 + 3.0, tip.1), (tip.0 + 60.0, tip.1 - 10.0), &[]);
    let child = ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"][0].as_str().unwrap().to_owned();
    ok(&h, "anim.tool.set", json!({"tool": "boneParent"}));
    let (r, t) = bone_view(&h, &arm);
    let (a, b) =
        (((r.0 * 3.0 + t.0) / 4.0, (r.1 * 3.0 + t.1) / 4.0), ((r.0 + t.0 * 3.0) / 4.0, (r.1 + t.1 * 3.0) / 4.0));
    sent_nothing(&h, a, b, "released on the dragged bone itself");
    let (cr, ct) = bone_view(&h, &child);
    let env = answered(&h, a, ((cr.0 + ct.0) / 2.0, (cr.1 + ct.1) / 2.0));
    let code = env.error.as_ref().map(|e| e.code.clone()).or_else(|| {
        env.result.as_ref().and_then(|r| {
            r["commands"]
                .as_array()
                .and_then(|c| c.last())
                .and_then(|c| c["envelope"]["error"]["code"].as_str().map(str::to_owned))
        })
    });
    assert_eq!(code.as_deref(), Some("anim.hierarchyCycle"), "{env:?}");
}

/// "All bone tools act in the Camera view": in the Top view a bone tool's drag does nothing.
#[test]
fn a_bone_tool_does_nothing_in_the_top_view() {
    let (h, _) = ready("boneManipulate");
    ok(&h, "window.panel.set", json!({"panelId": "topView", "visible": true}));
    let sent = drag(&h, "topView", (100.0, 100.0), (150.0, 120.0), &[]);
    assert!(sent.is_empty(), "{sent:?}");
}

/// Form 1.9's bone furniture (`docs/canvas-format.md` §19.6; design note 13 §1.3): with Bone setup and the Arm (a root
/// bone) selected, the furniture's `boneRoot` and `boneTip` are the overlay's root and tip in view pixels (the points a
/// press grabs); with Bone influence and an elliptical zone, `zoneLength` and `zoneWidth`; with another tool, no bone
/// handles.
#[test]
fn the_bone_tools_furniture_is_the_handles_a_press_grabs() {
    let (h, arm) = ready("boneSetup");
    let (root, tip) = bone_view(&h, &arm);
    let f = scene(&h)["staging"]["furniture"].clone();
    assert_eq!(f["tool"], "scene:boneSetup", "{f}");
    let at = |kind: &str| -> Option<V> {
        let h = f["handles"].as_array().unwrap().iter().find(|x| x["kind"] == kind)?;
        Some((h["at"][0].as_f64().unwrap(), h["at"][1].as_f64().unwrap()))
    };
    near(at("boneRoot").unwrap(), root, 1e-6, "boneRoot at the root");
    near(at("boneTip").unwrap(), tip, 1e-6, "boneTip at the tip");
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": ARM, "type": "elliptical", "lengthRadius": 1.0, "widthRadius": 0.4, "regionPath": []}),
    );
    ok(&h, "anim.tool.set", json!({"tool": "boneInfluence"}));
    let kinds: Vec<String> = scene(&h)["staging"]["furniture"]["handles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(kinds, ["zoneLength", "zoneWidth"], "{kinds:?}");
    ok(&h, "anim.tool.set", json!({"tool": "select"}));
    let f = scene(&h)["staging"]["furniture"].clone();
    assert!(
        f.is_null()
            || f["handles"].as_array().unwrap().iter().all(|x| !x["kind"].as_str().unwrap().starts_with("bone")),
        "{f}"
    );
}

/// The Scale tool on a bone (05 line 440: "On a bone, Scale grabs the bone tip and changes only that bone's length
/// (`bone.length`); children keep their length and follow the moved tip"; F-114): the furniture is the tip handle
/// alone; a drag of the tip outward along the bone by a quarter of its view length keys a length 1.25 times the old
/// one (the plane is a similarity), its rotation unchanged; a drag across the bone changes nothing of its length.
#[test]
fn the_scale_tool_on_a_bone_changes_its_length_only() {
    let (h, arm) = ready("scale");
    let current = |h: &ExecutorHandle| {
        let sk = ok(h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
        let b = sk["bones"].as_array().unwrap().iter().find(|x| x["id"] == arm).unwrap()["current"].clone();
        (b["length"].as_f64().unwrap(), b["rotation"].as_f64().unwrap())
    };
    let kinds: Vec<String> = scene(&h)["staging"]["furniture"]["handles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(kinds, ["boneTip"], "{kinds:?}");
    let (len0, rot0) = current(&h);
    let (root, tip) = bone_view(&h, &arm);
    let out = (tip.0 + (tip.0 - root.0) * 0.25, tip.1 + (tip.1 - root.1) * 0.25);
    let sent = drag(&h, "cameraView", tip, out, &[]);
    assert_eq!(sent.last().unwrap()["commandId"], "anim.bone.pose.set", "{sent:?}");
    let (len1, rot1) = current(&h);
    assert!((len1 - len0 * 1.25).abs() < 1e-6, "length {len0} -> {len1}, not 1.25 times");
    assert!((rot1 - rot0).abs() < 1e-9, "rotation unchanged");
    // Across the bone: the projection on its direction is the tip's own, so the length stays.
    let (root, tip) = bone_view(&h, &arm);
    let (nx, ny) = (-(tip.1 - root.1), tip.0 - root.0);
    let n = (nx * nx + ny * ny).sqrt();
    drag(&h, "cameraView", tip, (tip.0 + 30.0 * nx / n, tip.1 + 30.0 * ny / n), &[]);
    let (len2, _) = current(&h);
    assert!((len2 - len1).abs() < 1e-6, "a drag across keeps the length: {len1} -> {len2}");
}

/// The bone overlay's colour (`docs/canvas-format.md` §19.6; 05 §13.6: "Bone colour | colour | interface preference for
/// skeletons and bones"): the preference `interface.elementColours.bone` while the skeleton has none, its own once set.
#[test]
fn the_bone_overlay_carries_the_skeletons_bone_colour() {
    let (h, _) = ready("boneManipulate");
    let colour = |h: &ExecutorHandle| scene(h)["staging"]["bones"][0]["colour"].clone();
    ok(&h, "prefs.set", json!({"values": {"interface.elementColours.bone": "#102030FF"}}));
    assert_eq!(colour(&h), json!([16, 32, 48, 255]), "the preference");
    ok(&h, "anim.skeleton.set", json!({"skeletonId": RIG, "boneColour": "#FF8000FF"}));
    assert_eq!(colour(&h), json!([255, 128, 0, 255]), "the skeleton's own");
}

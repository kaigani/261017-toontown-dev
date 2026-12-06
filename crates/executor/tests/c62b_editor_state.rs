//! M6 C6.2b round 2's fix round (builder), ruling F-106:
//! - item 1 (05 line 829: "cameras → motion path, velocity, rotation (roll), FOV (when dynamic)"): a camera lists FOV only
//!   while its FOV mode is dynamic; the list follows a mode change; the editor showing FOV moves to a listed channel;
//! - items 3 and 4 (05 lines 834, 858; one cause): the editor's selected frames and the selected key objects are one state
//!   after every sequence of key click, ruler click (a frame change) and Sync toggle, and after a change of what the editor
//!   shows.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

fn listed(h: &ExecutorHandle, node: &Value) -> Vec<String> {
    ok(h, "anim.function.list", json!({"nodeId": node}))["channels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["channel"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_camera_lists_fov_only_while_its_fov_is_dynamic() {
    let h = fixture();
    let cam = ok(&h, "anim.camera.create", json!({"name": "Wide"}))["cameraId"].clone();
    assert!(!listed(&h, &cam).contains(&"fov".to_owned()), "a static FOV is not listed");
    let e = err(&h, "anim.functionEditor.open", json!({"nodeId": cam, "channel": "fov"}));
    assert_eq!(e.code, "anim.channelUnsupported", "{e:?}");
    ok(&h, "anim.camera.set", json!({"cameraId": cam, "fovMode": "dynamic"}));
    assert!(listed(&h, &cam).contains(&"fov".to_owned()), "a dynamic FOV is listed");
    ok(&h, "anim.functionEditor.open", json!({"nodeId": cam, "channel": "fov"}));
    assert_eq!(ok(&h, "anim.functionEditor.get", json!({}))["channel"], "fov");
    // Back to static: the editor moves to the first listed channel (the header names it).
    ok(&h, "anim.camera.set", json!({"cameraId": cam, "fovMode": "static"}));
    let g = ok(&h, "anim.functionEditor.get", json!({}));
    assert_eq!(g["channel"], listed(&h, &cam)[0].as_str(), "{g}");
}

fn key_id(h: &ExecutorHandle, frame: f64) -> Value {
    let p = h.function_plot(json!({"width": 300, "height": 100})).unwrap();
    p["keys"].as_array().unwrap().iter().find(|k| k["frame"] == frame).unwrap()["id"].clone()
}

fn state(h: &ExecutorHandle) -> (Value, Value) {
    let g = ok(h, "anim.functionEditor.get", json!({}));
    let sel = ok(h, "edit.selection.get", json!({"context": "functionEditor"}));
    (g["selectedFrames"].clone(), sel["ids"].clone())
}

#[test]
fn the_reviewers_sync_sequence_ends_with_one_state() {
    let h = fixture();
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "P"}))["elementIds"][0].clone();
    for (f, v) in [(1, 0), (20, 5)] {
        ok(&h, "anim.function.key.add", json!({"nodeId": peg, "channel": "rotation", "frame": f, "value": v}));
    }
    ok(&h, "anim.functionEditor.open", json!({"nodeId": peg, "channel": "rotation"}));
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": true}));
    let k20 = key_id(&h, 20.0);
    // Sync on, the key at 20 clicked: its frame selected and current.
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": [k20]}));
    assert_eq!(state(&h), (json!([20.0]), json!([k20])));
    // The ruler at 10: Sync moves the selected frame, and the key selection follows it (no key at 10: none).
    ok(&h, "timeline.currentFrame.set", json!({"frame": 10}));
    assert_eq!(state(&h), (json!([10.0]), json!([])));
    // Sync off, the key at 20 clicked again: the selection changes, its frame is selected (05 line 834).
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": false}));
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": [k20]}));
    assert_eq!(state(&h), (json!([20.0]), json!([k20])));
    // The ruler onto a key with Sync on selects that key.
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": true}));
    let k1 = key_id(&h, 1.0);
    ok(&h, "timeline.currentFrame.set", json!({"frame": 1}));
    assert_eq!(state(&h), (json!([1.0]), json!([k1])));
}

#[test]
fn a_keyframe_selected_before_its_projection_is_shown_has_its_frame_selected() {
    let h = fixture();
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "P"}))["elementIds"][0].clone();
    ok(
        &h,
        "anim.path.set",
        json!({"nodeId": peg, "points": [
        {"kind": "key", "frame": 1, "x": 0, "y": 0, "z": 0},
        {"kind": "control", "frame": 6, "x": 0.5, "y": 0.4, "z": 0},
        {"kind": "key", "frame": 12, "x": 1, "y": 0, "z": 0}]}),
    );
    let pts = ok(&h, "anim.path.get", json!({"nodeId": peg}))["points"].clone();
    let key12 =
        pts.as_array().unwrap().iter().find(|q| q["kind"] == "key" && q["frame"] == 12.0).unwrap()["id"].clone();
    ok(&h, "anim.functionEditor.open", json!({"nodeId": peg, "channel": "rotation"}));
    ok(&h, "anim.path.point.select", json!({"pointIds": [key12], "moveCurrentFrame": false}));
    // The motion path shown afterwards: the selected keyframe's frame is the editor's (its Frame and Value fields).
    ok(&h, "anim.functionEditor.open", json!({"nodeId": peg, "channel": "position", "projection": "x"}));
    assert_eq!(ok(&h, "anim.functionEditor.get", json!({}))["selectedFrames"], json!([12.0]));
}

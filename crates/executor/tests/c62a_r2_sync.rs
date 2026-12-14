//! M6 C6.2a (builder), design note 6 4 (05 11.1-11.2; ruling F-61): the function editor's state: `open` puts a node,
//! a channel and a projection in it and shows the panel, with its refusals; it follows the selection; `.get` answers
//! `syncFrame` as the Sync flag and `view` as the view object `.view.set` answers as `state`; `.view.set`'s zooms and
//! fit; the host-only `shell.functionEditor` on each change and only then; nothing shown is `anim.notFound`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]
#![allow(dead_code, unused_imports, reason = "review: helpers copied whole from the builder's test (F-71's lint-only rule)")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn state(h: &ExecutorHandle) -> Value {
    ok(h, "anim.functionEditor.get", json!({}))
}

fn panel_visible(h: &ExecutorHandle) -> bool {
    ok(h, "window.panel.list", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["panelId"] == "functionEditor" && p["visible"] == true)
}

// Spec 05:835, both directions and Sync off.
#[test]
fn sync_keeps_the_selected_frame_and_the_current_frame_together() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 5}));
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    assert_eq!(state(&h)["selectedFrames"], json!([]));
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": true}));
    assert_eq!(state(&h)["selectedFrames"], json!([5.0]), "turned on: the current frame");
    ok(&h, "timeline.currentFrame.set", json!({"frame": 9}));
    assert_eq!(state(&h)["selectedFrames"], json!([9.0]), "a new current frame is the selected frame");
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": false}));
    ok(&h, "timeline.currentFrame.set", json!({"frame": 14}));
    assert_eq!(state(&h)["selectedFrames"], json!([9.0]), "Sync off: the selection stays");
}
#[test]
fn the_editors_selection_is_its_contexts_and_sync_moves_the_frame_to_it() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    let key = |f: u32| format!("{BOB}/channel:\"rotation\"/key:\"{f}\"");
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": [key(24), key(12)]}));
    assert_eq!(state(&h)["selectedFrames"], json!([12.0, 24.0]));
    assert_eq!(ok(&h, "app.state.get", json!({}))["frame"], 1, "Sync off: the current frame stays");
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": true}));
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": [key(12)]}));
    assert_eq!(state(&h)["selectedFrames"], json!([12.0]));
    assert_eq!(ok(&h, "app.state.get", json!({}))["frame"], 12, "Sync on: the current frame follows the selected key");
}
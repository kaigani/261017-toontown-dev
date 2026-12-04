//! M6 C6.2a (builder), design note 6 §4 (05 §11.1-§11.2; ruling F-61): the function editor's state: `open` puts a node,
//! a channel and a projection in it and shows the panel, with its refusals; it follows the selection; `.get` answers
//! `syncFrame` as the Sync flag and `view` as the view object `.view.set` answers as `state`; `.view.set`'s zooms and
//! fit; the host-only `shell.functionEditor` on each change and only then; nothing shown is `anim.notFound`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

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

#[test]
fn open_sets_the_node_channel_and_projection_and_shows_the_panel() {
    let h = fixture();
    let r = ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    assert_eq!(r, json!({"editorId": "functionEditor"}));
    assert!(panel_visible(&h), "the panel is shown");
    let s = state(&h);
    assert_eq!(s["nodeId"], json!(id(&h, BOB)));
    assert_eq!((s["channel"].as_str(), s["projection"].as_str()), (Some("rotation"), Some("")));
    assert_eq!(s["syncFrame"], false, "Sync is a flag (F-61)");
    assert_eq!(
        s["view"],
        json!({"grid": true, "zoomX": 1.0, "zoomY": 1.0, "showPanel": true, "showToolbars": true, "panelSide": "left"})
    );
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "position", "projection": "z"}));
    assert_eq!((state(&h)["channel"].as_str(), state(&h)["projection"].as_str()), (Some("position"), Some("z")));
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "position"}));
    assert_eq!(state(&h)["projection"], "z", "the projection kept when not given");
}

#[test]
fn open_refuses_a_channel_the_node_lacks_and_a_projection_off_the_path() {
    let h = fixture();
    let e = err(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "fov"}));
    assert_eq!(e.code, "anim.channelUnsupported");
    let e = err(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation", "projection": "x"}));
    assert_eq!(e.code, "arg.invalid");
    assert_eq!(e.details["pointer"], "/projection");
    let e = err(
        &h,
        "anim.functionEditor.open",
        json!({"nodeId": "scene:\"Intro\"/element:\"Nobody\"", "channel": "rotation"}),
    );
    assert_eq!(e.code, "anim.notFound");
}

/// 05 §11.1: the editor shows the selected node and follows selection changes; the channel stays where the new node has
/// it, else the first the picker lists.
#[test]
fn the_editor_follows_the_selection() {
    let h = fixture();
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    ok(&h, "anim.functionEditor.open", json!({"channel": "skew"}));
    assert_eq!(state(&h)["nodeId"], json!(id(&h, BOB)), "the default node is the selected one");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [PEG]}));
    let s = state(&h);
    assert_eq!(s["nodeId"], json!(id(&h, PEG)), "followed");
    assert_eq!(s["channel"], "skew", "a peg has skew too");
    // Opened on another node than the selection, it shows that node until the selection changes.
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    assert_eq!(state(&h)["nodeId"], json!(id(&h, BOB)));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB, PEG]}));
    assert_eq!(state(&h)["nodeId"], json!(id(&h, BOB)), "the first selected node");
}

#[test]
fn sync_and_view() {
    let h = fixture();
    assert_eq!(ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": true})), json!({"enabled": true}));
    assert_eq!(state(&h)["syncFrame"], true);
    let r = ok(&h, "anim.functionEditor.view.set", json!({"zoomX": 3, "grid": false, "panelSide": "right"}));
    assert_eq!(
        r["state"],
        json!({"grid": false, "zoomX": 3.0, "zoomY": 1.0, "showPanel": true, "showToolbars": true, "panelSide": "right"})
    );
    assert_eq!(state(&h)["view"], r["state"], "get answers the same view object (F-61)");
    let r = ok(&h, "anim.functionEditor.view.set", json!({"fit": true, "showToolbars": false}));
    assert_eq!((r["state"]["zoomX"].as_f64(), r["state"]["zoomY"].as_f64()), (Some(1.0), Some(1.0)), "fit");
    assert_eq!(r["state"]["showToolbars"], false);
    for bad in [json!({"zoomX": 0}), json!({"zoomY": 2000})] {
        assert_eq!(err(&h, "anim.functionEditor.view.set", bad).code, "arg.invalid");
    }
}

/// The host-only notice follows each change of what `.get` answers, carrying it, and nothing else.
#[test]
fn shell_function_editor_announces_each_change() {
    let h = fixture();
    let rx = h.subscribe();
    let notices = |rx: &std::sync::mpsc::Receiver<tt_executor::Event>| -> Vec<Value> {
        rx.try_iter().filter(|e| e.name == "shell.functionEditor").map(|e| e.payload).collect()
    };
    let _ = notices(&rx);
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    let got = notices(&rx);
    assert_eq!(got.last(), Some(&state(&h)), "{got:?}");
    ok(&h, "anim.functionEditor.view.set", json!({"grid": false}));
    assert_eq!(notices(&rx).len(), 1);
    ok(&h, "anim.functionEditor.view.set", json!({"grid": false}));
    assert!(notices(&rx).is_empty(), "no change, no notice");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [PEG]}));
    assert_eq!(notices(&rx).last().map(|v| v["nodeId"].clone()), Some(json!(id(&h, PEG))), "the selection change");
}

/// A project always has a current element (a new one's camera): the editor shows nothing when the current node has no
/// channels (a sound element), and `.get` then refuses `anim.notFound`.
#[test]
fn nothing_shown_is_anim_not_found() {
    let h = fixture();
    let sound = ok(&h, "element.create", json!({"type": "sound", "name": "Voice"}))["elementIds"][0].clone();
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": []}));
    ok(&h, "edit.selection.set", json!({"context": "timeline", "ids": []}));
    ok(&h, "app.context.set", json!({"elementId": sound}));
    assert_eq!(err(&h, "anim.functionEditor.get", json!({})).code, "anim.notFound");
    // A new project's camera is current: the editor shows it.
    let fresh = ExecutorHandle::spawn(ExecutorConfig::default()).unwrap();
    ok(&fresh, "project.create", json!({"name": "Empty"}));
    assert_eq!(state(&fresh)["channel"], "position");
}

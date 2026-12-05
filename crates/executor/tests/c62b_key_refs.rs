//! M6 C6.2b, ruling F-80: the function editor's key selection. `function_plot` answers each key point's object id; the
//! plot's click selects with `edit.selection.set {context: "functionEditor", ids}`, and the editor's selected frames are
//! the keys' frames. An agent reaches the same ids through `doc.object.find` (type `key` or `motionPoint` within the
//! channel), a registry query, so the window and an agent select the same objects.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn plot(h: &ExecutorHandle) -> Value {
    h.function_plot(json!({"width": 400, "height": 200})).unwrap()
}

fn ids_of(plot: &Value) -> Vec<String> {
    plot["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["id"].as_str().expect("each key point has its id").to_owned())
        .collect()
}

fn frames_of(plot: &Value) -> Vec<f64> {
    plot["keys"].as_array().unwrap().iter().map(|k| k["frame"].as_f64().unwrap()).collect()
}

fn found(h: &ExecutorHandle, ty: &str, within: &str) -> Vec<String> {
    let r = ok(h, "doc.object.find", json!({"type": ty, "within": within, "limit": 1000}));
    let mut ids: Vec<String> =
        r["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_owned()).collect();
    ids.sort();
    ids
}

#[test]
fn the_plots_key_ids_select_their_keys_and_an_agent_finds_the_same_ids() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    let p = plot(&h);
    let ids = ids_of(&p);
    assert!(!ids.is_empty(), "the fixture keys Bob's rotation: {p}");
    // The window's click: the ids as the plot gives them.
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": ids}));
    let st = ok(&h, "anim.functionEditor.get", json!({}));
    let selected: Vec<f64> = st["selectedFrames"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert_eq!(selected, frames_of(&p), "the selected frames are the keys' frames");
    // An agent: the keys of the channel through a registry query, the same objects.
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(found(&h, "key", &format!("{BOB}/channel:\"rotation\"")), sorted);
}

#[test]
fn a_path_projections_key_ids_are_the_motion_keyframes() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "position", "projection": "x"}));
    let p = plot(&h);
    let ids = ids_of(&p);
    assert!(!ids.is_empty(), "Bob's path has keyframes: {p}");
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": [ids[0].clone()]}));
    let st = ok(&h, "anim.functionEditor.get", json!({}));
    assert_eq!(st["selectedFrames"], json!([frames_of(&p)[0]]), "{st}");
    // The agent's route: the motion points of the position channel; the plot's ids are among them (the keyframes).
    let points = found(&h, "motionPoint", &format!("{BOB}/channel:\"position\""));
    assert!(ids.iter().all(|i| points.contains(i)), "{ids:?} in {points:?}");
}

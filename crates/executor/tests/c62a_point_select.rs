//! M6 C6.2a, design note 6 §3 (05 §9.6; rulings F-60): `anim.path.point.select` selects motion points (by ID, or the
//! next or previous one along the path), puts them in the function editor's edit context, and moves the current frame
//! to a keyframe it selects (the declared default) but never to a control point.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

/// Bob's motion points in path order: `(id, kind, frame)`.
fn points(h: &tt_executor::ExecutorHandle) -> Vec<(String, String, f64)> {
    ok(h, "anim.path.get", json!({ "nodeId": BOB }))["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (p["id"].as_str().unwrap().to_owned(), p["kind"].as_str().unwrap().to_owned(), p["frame"].as_f64().unwrap())
        })
        .collect()
}

fn frame(h: &tt_executor::ExecutorHandle) -> u64 {
    ok(h, "app.state.get", json!({}))["frame"].as_u64().unwrap()
}

fn selected(h: &tt_executor::ExecutorHandle) -> Value {
    ok(h, "edit.selection.get", json!({ "context": "functionEditor" }))["ids"].clone()
}

fn set_frame(h: &tt_executor::ExecutorHandle, f: u32) {
    ok(h, "app.context.set", json!({ "frame": f }));
}

#[test]
fn selecting_a_keyframe_moves_the_current_frame_and_a_control_point_does_not() {
    let h = fixture();
    let pts = points(&h);
    let (key, control) = (
        pts.iter().rev().find(|p| p.1 == "key").unwrap().clone(),
        pts.iter().find(|p| p.1 == "control").expect("Bob's path holds a control point").clone(),
    );
    set_frame(&h, 5);
    let r = ok(&h, "anim.path.point.select", json!({ "pointIds": [key.0] }));
    assert_eq!(r["pointIds"], json!([key.0]));
    assert_eq!(r["frame"].as_f64(), Some(key.2));
    assert_eq!(selected(&h), json!([key.0]), "the function editor's edit context holds the point");
    assert_eq!(frame(&h) as f64, key.2, "a keyframe moves the current frame (F-60)");
    set_frame(&h, 5);
    ok(&h, "anim.path.point.select", json!({ "pointIds": [control.0] }));
    assert_eq!(frame(&h), 5, "a control point has no frame of its own");
    ok(&h, "anim.path.point.select", json!({ "pointIds": [key.0], "moveCurrentFrame": false }));
    assert_eq!(frame(&h), 5, "an agent may keep the frame");
}

#[test]
fn next_and_previous_step_from_the_given_point_the_selected_one_or_the_current_frame() {
    let h = fixture();
    let pts = points(&h);
    assert!(pts.len() >= 3, "Bob's path: {pts:?}");
    // From a given point.
    let r = ok(&h, "anim.path.point.select", json!({ "pointIds": [pts[0].0], "relation": "next" }));
    assert_eq!(r["pointIds"], json!([pts[1].0]));
    // From the selected point (the one just selected).
    let r = ok(&h, "anim.path.point.select", json!({ "nodeId": BOB, "relation": "next" }));
    assert_eq!(r["pointIds"], json!([pts[2].0]));
    let r = ok(&h, "anim.path.point.select", json!({ "nodeId": BOB, "relation": "prev" }));
    assert_eq!(r["pointIds"], json!([pts[1].0]));
    // From the current frame, with nothing of Bob's selected.
    ok(&h, "edit.selection.set", json!({ "context": "functionEditor", "ids": [] }));
    set_frame(&h, 2);
    let r = ok(&h, "anim.path.point.select", json!({ "nodeId": BOB, "relation": "prev" }));
    assert_eq!(r["pointIds"], json!([pts[0].0]), "the point before frame 2");
    let last = pts.last().unwrap();
    let e = err(&h, "anim.path.point.select", json!({ "pointIds": [last.0], "relation": "next" }));
    assert_eq!(e.code, "anim.notFound", "nothing after the last point");
}

#[test]
fn refusals() {
    let h = fixture();
    let pts = points(&h);
    assert_eq!(err(&h, "anim.path.point.select", json!({})).code, "arg.invalid");
    assert_eq!(err(&h, "anim.path.point.select", json!({ "nodeId": BOB })).code, "arg.invalid");
    assert_eq!(
        err(&h, "anim.path.point.select", json!({ "pointIds": ["ch_nothing/mp_nothing"] })).code,
        "anim.notFound"
    );
    // A node without a motion path.
    let peg = ok(&h, "element.create", json!({ "type": "peg", "name": "Pathless" }))["elementIds"][0].clone();
    assert_eq!(err(&h, "anim.path.point.select", json!({ "nodeId": peg, "relation": "next" })).code, "anim.notFound");
    // Points of one node, named with another node.
    assert_eq!(err(&h, "anim.path.point.select", json!({ "nodeId": peg, "pointIds": [pts[0].0] })).code, "arg.invalid");
}

#[test]
fn the_selected_point_is_what_the_edit_context_deletes() {
    let h = fixture();
    let pts = points(&h);
    let control = pts.iter().find(|p| p.1 == "control").unwrap().clone();
    ok(&h, "anim.path.point.select", json!({ "pointIds": [control.0] }));
    ok(&h, "edit.delete", json!({ "context": "functionEditor" }));
    assert!(points(&h).iter().all(|p| p.0 != control.0), "the selected control point went");
}

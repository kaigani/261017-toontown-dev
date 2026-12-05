//! C61C-R1-01 (ruling F-81 item 1): the navigation tools act on the view in the scene views as in every view (02 line
//! 660: "Grabber: drag pans the view; works in all views"; 05 §3.1). With the Grabber or the Zoom tool chosen last, a
//! drag or a click in a Top or Side view pans or zooms that view (`view.pan.set`, `view.zoom.set`: view state, no step,
//! the document unchanged); with a scene tool chosen last the scene tool acts, as before.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn events(points: &[(f64, f64)]) -> Vec<Value> {
    let mut out = Vec::new();
    let n = points.len();
    for (i, (x, y)) in points.iter().enumerate() {
        let ty = if i == 0 {
            "down"
        } else if i + 1 == n {
            "up"
        } else {
            "move"
        };
        out.push(json!({"type": ty, "x": x, "y": y, "dt": 16}));
    }
    out
}

fn commands(h: &ExecutorHandle, view: &str, points: &[(f64, f64)]) -> Vec<Value> {
    let env = h.pointer(Origin::User, json!({"view": view, "events": events(points)}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().unwrap().clone()
}

fn transform(h: &ExecutorHandle, view: &str) -> Value {
    ok(h, "view.transform.get", json!({"viewId": view}))
}

fn rev(h: &ExecutorHandle) -> Value {
    ok(h, "doc.state.get", json!({}))["documentRev"].clone()
}

#[test]
fn the_grabber_pans_the_top_and_side_views_and_changes_no_document() {
    for view in ["topView", "sideView"] {
        let h = fixture();
        ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
        ok(&h, "anim.tool.set", json!({"tool": "select"}));
        ok(&h, "tool.active.set", json!({"toolId": "grabber"}));
        let (before, doc) = (transform(&h, view), rev(&h));
        let cmds = commands(&h, view, &[(300.0, 200.0), (324.0, 212.0), (348.0, 224.0)]);
        assert_eq!(cmds.len(), 1, "{view}: {cmds:?}");
        assert_eq!(cmds[0]["commandId"], "view.pan.set", "{view}: {cmds:?}");
        assert_eq!(cmds[0]["params"]["by"], json!({"x": 48.0, "y": 24.0}), "{view}: {cmds:?}");
        assert_ne!(transform(&h, view)["centre"], before["centre"], "{view}: the view panned");
        assert_eq!(rev(&h), doc, "{view}: a pan is no step");
    }
}

#[test]
fn the_zoom_tool_zooms_the_top_view() {
    let h = fixture();
    ok(&h, "tool.active.set", json!({"toolId": "zoom"}));
    let before = transform(&h, "topView");
    let cmds = commands(&h, "topView", &[(300.0, 200.0), (300.0, 200.0)]);
    assert_eq!(cmds.last().unwrap()["commandId"], "view.zoom.set", "{cmds:?}");
    assert_ne!(transform(&h, "topView")["zoom"], before["zoom"]);
}

#[test]
fn a_scene_tool_chosen_after_the_grabber_acts_in_the_top_view() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "tool.active.set", json!({"toolId": "grabber"}));
    ok(&h, "anim.tool.set", json!({"tool": "select"}));
    let cmds = commands(&h, "topView", &[(5.0, 5.0), (5.0, 5.0)]);
    assert!(cmds.iter().all(|c| c["commandId"] != "view.pan.set"), "{cmds:?}");
}

/// View › Centre on Pointer (01 line 595): the window reports the pointer's last position over a view's canvas
/// (`ShellReport::view_pointer`); `view.pan.set {atPointer}` then centres there, without a gesture first. Before a
/// report the pointer is unknown and the call is refused, as before.
#[test]
fn centre_on_pointer_follows_the_reported_pointer() {
    let h = fixture();
    let refused =
        h.invoke(tt_executor::Invocation::user("view.pan.set", json!({"viewId": "topView", "atPointer": true})));
    assert!(refused.error.is_some(), "no pointer reported yet: {refused:?}");
    let report: tt_executor::host::ShellReport =
        serde_json::from_value(json!({"viewPointer": {"viewId": "topView", "at": [500.0, 120.0]}})).unwrap();
    h.report_shell(report);
    let before = transform(&h, "topView");
    ok(&h, "view.pan.set", json!({"viewId": "topView", "atPointer": true}));
    assert_ne!(transform(&h, "topView")["centre"], before["centre"], "centred on the reported point");
}

/// An agent's `pointer` naming the Grabber in a Top view pans it, as the person's does (11: an agent can do what a
/// person can); a drawing tool is still refused there (no drawing plane).
#[test]
fn an_agents_grabber_gesture_pans_the_top_view() {
    let h = fixture();
    let agent = || Origin::Agent {
        session: "nav".into(),
        name: "Nav".into(),
        scopes: [tt_registry::Scope::Read, tt_registry::Scope::Edit, tt_registry::Scope::Input, tt_registry::Scope::Ui]
            .into_iter()
            .collect(),
    };
    let env = h.pointer(
        agent(),
        json!({"view": "topView", "tool": "grabber", "events": events(&[(300.0, 200.0), (348.0, 224.0)])}),
    );
    assert!(env.is_ok(), "{env:?}");
    let cmds = env.result.unwrap()["commands"].as_array().unwrap().clone();
    assert!(cmds.iter().any(|c| c["commandId"] == "view.pan.set"), "{cmds:?}");
    let brush = h.pointer(
        agent(),
        json!({"view": "topView", "tool": "brush", "events": events(&[(300.0, 200.0), (348.0, 224.0)])}),
    );
    assert!(brush.error.is_some(), "a drawing tool has no plane in the Top view: {brush:?}");
}

/// A flat element edge-on in the Top view has a box of no height: a press a few pixels off its line (a person's press
/// lands on a whole pixel) is inside within the pick tolerance, so the Select drag moves it.
#[test]
fn a_press_near_a_flat_elements_line_moves_it_in_the_top_view() {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "anim.tool.set", json!({"tool": "select"}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let scene = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
    let b: Vec<f64> =
        scene["staging"]["furniture"]["box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert!((b[3] - b[1]).abs() < 1.0, "Bob is flat edge-on in the Top view: {b:?}");
    let (cx, cy) = ((b[0] + b[2]) / 2.0, b[1] + 3.0);
    let cmds = commands(&h, "topView", &[(cx, cy), (cx + 20.0, cy), (cx + 40.0, cy)]);
    assert_eq!(cmds.last().unwrap()["commandId"], "anim.transform.set", "{cmds:?}");
}

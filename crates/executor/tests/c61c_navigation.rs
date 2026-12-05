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

/// The view as a test sets it up: Bob current, the Zoom tool chosen, the view zoomed to 1.5, rotated 37 degrees and
/// panned (C61C-R2-01: a non-zero pan, a zoom other than 1, a rotated view).
fn navigated(view: &str) -> ExecutorHandle {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "tool.active.set", json!({"toolId": "zoom"}));
    ok(&h, "view.zoom.set", json!({"viewId": view, "zoom": 1.5}));
    ok(&h, "view.rotation.set", json!({"viewId": view, "degrees": 37.0}));
    ok(&h, "view.pan.set", json!({"viewId": view, "by": {"x": 40.0, "y": -25.0}}));
    h
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

/// The two transforms are the same view (zoom, rotation and centre, the centre within 1e-6).
fn same_view(a: &Value, b: &Value, what: &str) {
    assert!((number(&a["zoom"]) - number(&b["zoom"])).abs() < 1e-9, "{what}: zoom {a} / {b}");
    assert!((number(&a["rotationDegrees"]) - number(&b["rotationDegrees"])).abs() < 1e-9, "{what}: rotation {a} / {b}");
    for k in ["x", "y"] {
        assert!((number(&a["centre"][k]) - number(&b["centre"][k])).abs() < 1e-6, "{what}: centre {a} / {b}");
    }
}

/// C61C-R2-01 (02 line 658: "drag a rectangle zooms to fit it"): in a Top, Side or Camera view the Zoom tool's
/// rectangle zooms in and centres the view on the scene point that was under the rectangle's middle. The oracle is
/// Centre on Pointer (the point under a view pixel becomes the centre) at that middle, then the same zoom about the
/// centre.
#[test]
fn the_zoom_rectangle_centres_on_its_middle_in_the_scene_views() {
    for view in ["topView", "sideView", "cameraView"] {
        let (a, b) = (navigated(view), navigated(view));
        let before = number(&transform(&a, view)["zoom"]);
        let cmds = commands(&a, view, &[(400.0, 180.0), (460.0, 220.0), (520.0, 260.0)]);
        assert_eq!(
            cmds.iter().map(|c| c["commandId"].as_str().unwrap()).collect::<Vec<_>>(),
            ["view.zoom.set", "view.pan.set"],
            "{view}: {cmds:?}"
        );
        let after = transform(&a, view);
        assert!(number(&after["zoom"]) > before, "{view}: zoomed in: {after}");
        let report: tt_executor::host::ShellReport =
            serde_json::from_value(json!({"viewPointer": {"viewId": view, "at": [460.0, 220.0]}})).unwrap();
        b.report_shell(report);
        ok(&b, "view.pan.set", json!({"viewId": view, "atPointer": true}));
        ok(&b, "view.zoom.set", json!({"viewId": view, "zoom": number(&after["zoom"])}));
        same_view(&after, &transform(&b, view), view);
    }
}

/// C61C-R2-02 (02 line 659: "double-click resets zoom"), in all four view types: the double click's two clicks step
/// the zoom about the same point, and the double click then resets the zoom about it; so the view is the one a reset
/// about that point gives from the view before the clicks, whatever they did. No document change.
#[test]
fn a_double_click_with_the_zoom_tool_resets_the_zoom_in_every_view_type() {
    for view in ["drawingView", "cameraView", "topView", "sideView"] {
        for alternate in [false, true] {
            let (a, b) = (navigated(view), navigated(view));
            let doc = rev(&a);
            let mods: Vec<&str> = if alternate { vec!["alt"] } else { vec![] };
            let click = json!([
                {"type": "down", "x": 300.0, "y": 200.0, "dt": 16, "modifiers": mods},
                {"type": "up", "x": 300.0, "y": 200.0, "dt": 16, "modifiers": mods}
            ]);
            for _ in 0..2 {
                assert!(a.pointer(Origin::User, json!({"view": view, "events": click})).is_ok(), "{view}");
            }
            let stepped = transform(&a, view);
            assert!((number(&stepped["zoom"]) - 1.5).abs() > 1e-9, "{view}: the clicks stepped the zoom: {stepped}");
            let dbl = json!([{"type": "doubleClick", "x": 300.0, "y": 200.0, "dt": 0, "modifiers": mods}]);
            let env = a.pointer(Origin::User, json!({"view": view, "events": dbl}));
            assert!(env.is_ok(), "{view}: {env:?}");
            let sent = env.result.unwrap()["commands"].as_array().unwrap().clone();
            assert_eq!(sent.len(), 1, "{view}: {sent:?}");
            assert_eq!(sent[0]["commandId"], "view.zoom.set", "{view}: {sent:?}");
            ok(&b, "view.zoom.set", json!({"viewId": view, "zoom": 1.0, "anchor": {"x": 300.0, "y": 200.0}}));
            let reset = transform(&a, view);
            assert_eq!(number(&reset["zoom"]), 1.0, "{view}: the reset zoom");
            same_view(&reset, &transform(&b, view), view);
            assert_eq!(rev(&a), doc, "{view}: no document change");
        }
    }
}

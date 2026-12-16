//! M6 C6.2a (builder), design note 6 §2: the Motion tool in the scene views (05 §5.6; rulings F-60, F-62): each gesture
//! row's command and its effect on the document, the pick order (a point of the selected node, its current-frame
//! indicator, the path between points), the temporary Select, locked nodes, and the press's grab for the window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

/// The fixture with the Motion tool, Bob current and selected at `frame`, his path shown.
fn ready(frame: u32) -> ExecutorHandle {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": frame}));
    ok(&h, "anim.tool.set", json!({"tool": "motion"}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [BOB], "visible": true}));
    ok(&h, "anim.display.frameMarkers.set", json!({"enabled": false}));
    h
}

/// Bob's path in a view's answer.
fn path(h: &ExecutorHandle, view: &str) -> Value {
    let bob = id(h, BOB);
    let a = serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap();
    a["staging"]["paths"].as_array().unwrap().iter().find(|p| p["nodeId"] == json!(bob)).cloned().unwrap()
}

fn xy(v: &Value) -> (f64, f64) {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

fn events(points: &[(f64, f64)], mods: &[&str]) -> Vec<Value> {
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

/// The last command a `pointer` gesture sent.
fn gesture(h: &ExecutorHandle, view: &str, points: &[(f64, f64)], mods: &[&str]) -> Value {
    let env = h.pointer(Origin::User, json!({"view": view, "events": events(points, mods)}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().unwrap().last().cloned().unwrap_or(Value::Null)
}

fn refusal(h: &ExecutorHandle, view: &str, points: &[(f64, f64)], mods: &[&str]) -> tt_registry::CommandError {
    let env = h.pointer(Origin::User, json!({"view": view, "events": events(points, mods)}));
    let shown = format!("{env:?}");
    env.error.unwrap_or_else(|| panic!("the gesture was not refused: {shown}"))
}

/// Bob's motion points: `(id, kind, frame, x, y, z)`.
fn points(h: &ExecutorHandle) -> Vec<(String, String, f64, [f64; 3])> {
    ok(h, "anim.path.get", json!({"nodeId": BOB}))["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_owned(),
                p["kind"].as_str().unwrap().to_owned(),
                p["frame"].as_f64().unwrap(),
                [p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), p["z"].as_f64().unwrap()],
            )
        })
        .collect()
}

fn frame(h: &ExecutorHandle) -> u64 {
    ok(h, "app.state.get", json!({}))["frame"].as_u64().unwrap()
}

/// A drawn motion point of Bob's path in `view`, by kind (`key` or `control`) and, for a keyframe, its frame.
fn drawn_point(h: &ExecutorHandle, view: &str, kind: &str, frame: Option<f64>) -> (String, (f64, f64)) {
    let p = path(h, view);
    let q = p["motionPoints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["kind"] == kind && frame.is_none_or(|f| q["frame"].as_f64() == Some(f)))
        .cloned()
        .unwrap_or_else(|| panic!("no {kind} point at {frame:?} in {p}"));
    (q["id"].as_str().unwrap().to_owned(), xy(&q["at"]))
}

/// 05 §5.6 line 449 and F-60: a click on a keyframe selects it and moves the current frame to its frame; a click on a
/// control point selects it and moves nothing.
#[test]
fn a_click_selects_a_motion_point_and_a_keyframe_moves_the_frame() {
    let h = ready(5);
    let (key, at) = drawn_point(&h, "topView", "key", Some(24.0));
    let cmd = gesture(&h, "topView", &[at, at], &[]);
    assert_eq!(cmd["commandId"], "anim.path.point.select", "{cmd}");
    assert_eq!(cmd["params"], json!({"pointIds": [key]}));
    assert_eq!(frame(&h), 24, "the keyframe's frame (F-60)");
    assert_eq!(ok(&h, "edit.selection.get", json!({"context": "functionEditor"}))["ids"], json!([key]));
    ok(&h, "app.context.set", json!({"frame": 5}));
    let (control, at) = drawn_point(&h, "topView", "control", None);
    let cmd = gesture(&h, "topView", &[at, at], &[]);
    assert_eq!(cmd["params"], json!({"pointIds": [control]}));
    assert_eq!(frame(&h), 5, "a control point moves nothing");
}

/// 05 line 450: a drag of a motion point moves it in the view's two axes: Top X/Z, Side Z/Y.
#[test]
fn a_point_drag_moves_it_in_the_views_two_axes() {
    let h = ready(5);
    let (key, at) = drawn_point(&h, "topView", "key", Some(24.0));
    let before = points(&h).into_iter().find(|p| p.0 == key).unwrap().3;
    // Diagonally in the Top view: X and Z change, Y does not (the key then stands apart from the others in the Side
    // view, where Bob's path, laid along X, draws its points on one spot).
    let cmd = gesture(&h, "topView", &[at, (at.0 + 12.0, at.1 + 12.0), (at.0 + 24.0, at.1 + 24.0)], &[]);
    assert_eq!(cmd["commandId"], "anim.path.point.set", "{cmd}");
    assert_eq!(cmd["params"]["pointIds"], json!([key]));
    assert!(cmd["params"].get("y").is_none(), "the Top view leaves Y: {cmd}");
    let after = points(&h).into_iter().find(|p| p.0 == key).unwrap().3;
    assert!(after[0] > before[0], "moved east: {before:?} -> {after:?}");
    assert_ne!(after[2], before[2], "Z changed: {before:?} -> {after:?}");
    assert_eq!(after[1], before[1], "Y unchanged");
    // The Side view's vertical is the parent's Y; Bob's parent peg is not axis-aligned at this frame, so X takes a
    // small share as it does for the Transform tool's moves (the delta in the parent's space).
    let (side_key, at) = drawn_point(&h, "sideView", "key", Some(24.0));
    assert_eq!(side_key, key);
    let cmd = gesture(&h, "sideView", &[at, (at.0, at.1 - 12.0), (at.0, at.1 - 24.0)], &[]);
    assert_eq!(cmd["commandId"], "anim.path.point.set", "{cmd}");
    assert_eq!(cmd["params"]["pointIds"], json!([key]));
    let side = points(&h).into_iter().find(|p| p.0 == key).unwrap().3;
    assert!(side[1] > after[1], "moved up: {after:?} -> {side:?}");
    assert!((side[0] - after[0]).abs() < (side[1] - after[1]).abs() / 10.0, "X barely: {after:?} -> {side:?}");
}

/// 05 line 452: a click on the current-frame indicator adds a keyframe at the current frame where the node is.
#[test]
fn a_click_on_the_indicator_adds_a_keyframe_at_the_current_frame() {
    let h = ready(6);
    let at = xy(&path(&h, "topView")["current"]);
    let cmd = gesture(&h, "topView", &[at, at], &[]);
    assert_eq!(cmd["commandId"], "anim.path.point.add", "{cmd}");
    assert!(points(&h).iter().any(|p| p.1 == "key" && p.2 == 6.0), "{:?}", points(&h));
}

/// 05 line 451: a click on the path between points inserts a control point there; the keyframes keep their frames.
#[test]
fn a_click_on_the_path_inserts_a_control_point() {
    let h = ready(30);
    let p = path(&h, "topView");
    let before = points(&h);
    let pts = p["points"].as_array().unwrap();
    // A polyline sample a third of the way along, away from the drawn points.
    let at = xy(&pts[pts.len() / 3]);
    let cmd = gesture(&h, "topView", &[at, at], &[]);
    assert_eq!(cmd["commandId"], "anim.path.point.add", "{cmd}");
    assert_eq!(cmd["params"]["kind"], "control");
    let after = points(&h);
    assert_eq!(after.len(), before.len() + 1, "{before:?} -> {after:?}");
    let keys =
        |v: &[(String, String, f64, [f64; 3])]| v.iter().filter(|p| p.1 == "key").map(|p| p.2).collect::<Vec<_>>();
    assert_eq!(keys(&after), keys(&before), "keyframe frames unchanged (05 §9.5)");
}

/// 05 line 453 (the add-key modifier: the alternate modifier, interim SI-237): a click anywhere adds a keyframe at the
/// current frame at the clicked position; where a keyframe is, `anim.keyExists`.
#[test]
fn an_add_key_click_keys_the_clicked_position_at_the_current_frame() {
    let h = ready(6);
    let at = xy(&path(&h, "topView")["current"]);
    let to = (at.0 + 30.0, at.1);
    let cmd = gesture(&h, "topView", &[to, to], &["alt"]);
    assert_eq!(cmd["commandId"], "anim.transform.set", "{cmd}");
    assert_eq!(cmd["params"]["target"], "key");
    assert_eq!(cmd["params"]["frame"], 6);
    assert!(points(&h).iter().any(|p| p.1 == "key" && p.2 == 6.0), "{:?}", points(&h));
    ok(&h, "app.context.set", json!({"frame": 1}));
    let e = refusal(&h, "topView", &[to, to], &["alt"]);
    assert_eq!(e.code, "anim.keyExists");
}

/// 05 line 454: a drag of the node itself moves the motion keyframe at the current frame or creates one there.
#[test]
fn a_node_drag_keys_the_new_position_at_the_current_frame() {
    let h = ready(6);
    let at = xy(&path(&h, "topView")["current"]);
    // Drag from the indicator (the node's place at the current frame).
    let cmd = gesture(&h, "topView", &[at, (at.0 + 12.0, at.1), (at.0 + 24.0, at.1)], &[]);
    assert_eq!(cmd["commandId"], "anim.transform.set", "{cmd}");
    assert_eq!(cmd["params"]["target"], "key");
    assert!(points(&h).iter().any(|p| p.1 == "key" && p.2 == 6.0), "a keyframe created at frame 6");
    let before = points(&h).into_iter().find(|p| p.2 == 6.0).unwrap().3;
    let at = xy(&path(&h, "topView")["current"]);
    gesture(&h, "topView", &[at, (at.0 + 12.0, at.1), (at.0 + 24.0, at.1)], &[]);
    let after = points(&h).into_iter().find(|p| p.2 == 6.0).unwrap().3;
    assert!(after[0] > before[0], "the keyframe at frame 6 moved: {before:?} -> {after:?}");
    assert_eq!(points(&h).iter().filter(|p| p.2 == 6.0).count(), 1, "moved, not added");
}

/// 05 §5.0 line 394: the temporary-select modifier makes the Motion tool act as Select (a click on a point does not
/// select it as a motion point).
#[test]
fn the_temporary_select_modifier_acts_as_select() {
    let h = ready(5);
    let (_, at) = drawn_point(&h, "topView", "key", Some(24.0));
    let cmd = gesture(&h, "topView", &[at, at], &["ctrl"]);
    assert_ne!(cmd["commandId"], "anim.path.point.select", "{cmd}");
}

/// 05 §5.0 line 401: a locked node's points are not picked.
#[test]
fn a_locked_nodes_points_are_not_picked() {
    let h = ready(5);
    let (_, at) = drawn_point(&h, "topView", "key", Some(24.0));
    ok(&h, "element.lock.set", json!({"elementIds": [BOB], "locked": true}));
    let press = h.scene_press(json!({"view": "topView", "x": at.0, "y": at.1})).unwrap();
    assert_ne!(press["grab"]["kind"], "motionPoint", "{press}");
}

/// Design note 6 §2: the press answers its grab for the window (cursor, preview): a motion point, the indicator, the path.
#[test]
fn the_press_answers_the_motion_grab() {
    let h = ready(6);
    let bob = id(&h, BOB);
    let (key, at) = drawn_point(&h, "topView", "key", Some(24.0));
    let press = h.scene_press(json!({"view": "topView", "x": at.0, "y": at.1})).unwrap();
    assert_eq!(press["tool"], "scene:motion");
    assert_eq!(press["grab"], json!({"kind": "motionPoint", "nodeId": bob, "pointId": key}), "{press}");
    let at = xy(&path(&h, "topView")["current"]);
    let press = h.scene_press(json!({"view": "topView", "x": at.0, "y": at.1})).unwrap();
    assert_eq!(press["grab"], json!({"kind": "indicator", "nodeId": bob}), "{press}");
}

/// Ruling F-62 (a three-way row): the Motion drag's preview is a host read of the path as the release would leave it;
/// previews commit nothing; the window's release with the press's grab and the agent's command each give the path the
/// last preview showed.
#[test]
fn the_drag_preview_equals_the_committed_path() {
    let h = ready(5);
    let (_, at) = drawn_point(&h, "topView", "key", Some(24.0));
    let to = (at.0 + 30.0, at.1 + 18.0);
    let grab = h.scene_press(json!({"view": "topView", "x": at.0, "y": at.1})).unwrap()["grabId"].as_u64().unwrap();
    let preview = |x: f64, y: f64| {
        h.scene_path_preview(json!({"view": "topView", "grabId": grab, "x": x, "y": y})).unwrap()["path"].clone()
    };
    let before = (points(&h), ok(&h, "edit.history.get", json!({}))["entries"].clone());
    let midway = preview(at.0 + 10.0, at.1 + 6.0);
    let last = preview(to.0, to.1);
    assert_ne!(midway["motionPoints"], last["motionPoints"], "the preview follows the pointer");
    assert_eq!(
        (points(&h), ok(&h, "edit.history.get", json!({}))["entries"].clone()),
        before,
        "previews commit nothing"
    );
    // The window's release, with the press's grab.
    let env = h.pointer_in_window_grab(
        Origin::User,
        json!({"view": "topView", "events": events(&[at, (at.0 + 10.0, at.1 + 6.0), to], &[])}),
        Some(grab),
    );
    assert!(env.is_ok(), "{env:?}");
    let sent = env.result.unwrap()["commands"].as_array().unwrap().last().cloned().unwrap();
    assert_eq!(sent["commandId"], "anim.path.point.set");
    let committed = path(&h, "topView");
    assert_eq!(committed["motionPoints"], last["motionPoints"], "the committed points are the last preview's");
    assert_eq!(committed["points"], last["points"], "the committed curve is the last preview's");
    // The agent's command, after an undo, gives the same path.
    ok(&h, "edit.undo", json!({}));
    ok(&h, "anim.path.point.set", sent["params"].clone());
    let agent = path(&h, "topView");
    assert_eq!(
        (agent["motionPoints"].clone(), agent["points"].clone()),
        (last["motionPoints"].clone(), last["points"].clone())
    );
}

/// F-62's read answers only a Motion tool point drag: another press is `arg.invalid`, an unknown grab is
/// `gesture.targetChanged` as a release would be.
#[test]
fn the_preview_refuses_other_presses_and_unknown_grabs() {
    let h = ready(6);
    let at = xy(&path(&h, "topView")["current"]);
    let grab = h.scene_press(json!({"view": "topView", "x": at.0, "y": at.1})).unwrap()["grabId"].as_u64().unwrap();
    let e = h.scene_path_preview(json!({"view": "topView", "grabId": grab, "x": at.0 + 5.0, "y": at.1})).unwrap_err();
    assert_eq!(e.code, "arg.invalid", "an indicator press: {e:?}");
    h.scene_abort(grab).unwrap();
    let e = h.scene_path_preview(json!({"view": "topView", "grabId": grab, "x": at.0, "y": at.1})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["reason"].as_str()), ("gesture.targetChanged", Some("unknownGrab")));
}

/// F-67 item 1 (C62A-R1S-02; 05 §9.3, lines 450-451, 709-711): a constant segment is drawn though not travelled, and a
/// click on it inserts a control point at the curve location clicked (`at: {segment, s}`), not at a frame.
#[test]
fn a_click_on_a_constant_segment_inserts_a_control_point_there() {
    let h = ready(30);
    let (first, _) = drawn_point(&h, "topView", "key", Some(1.0));
    ok(&h, "anim.path.point.set", json!({"pointIds": [first], "constantSegment": true}));
    let before = points(&h);
    let pts = path(&h, "topView")["points"].as_array().unwrap().clone();
    // The drawn polyline holds the constant segment's geometry: a sample a third of the way along, away from the points.
    let at = xy(&pts[pts.len() / 3]);
    let cmd = gesture(&h, "topView", &[at, at], &[]);
    assert_eq!(cmd["commandId"], "anim.path.point.add", "{cmd}");
    assert_eq!(cmd["params"]["kind"], "control");
    assert!(cmd["params"]["at"]["segment"].is_u64() && cmd["params"]["at"]["s"].is_number(), "{cmd}");
    assert_eq!(points(&h).len(), before.len() + 1);
}

/// F-67 item 1: a segment the node travels within one frame is picked on its curve: a click an eighth of the way along
/// (between where time samples a quarter frame apart fall) inserts there.
#[test]
fn a_segment_travelled_within_one_frame_is_picked_on_its_curve() {
    let h = ready(1);
    let peg =
        ok(&h, "element.create", json!({"type": "peg", "name": "Fast"}))["elementIds"][0].as_str().unwrap().to_owned();
    for (frame, x) in [(1, -4.0), (2, 4.0)] {
        ok(
            &h,
            "anim.path.point.add",
            json!({"nodeId": peg, "kind": "key", "frame": frame, "position": {"x": x, "y": 0, "z": 0}}),
        );
    }
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [peg]}));
    ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [peg], "visible": true}));
    let r = ok(
        &h,
        "anim.view.coords.get",
        json!({"viewId": "topView", "points": [{"x": -3.0, "y": 0.0, "z": 0.0}], "from": "scene"}),
    );
    let at = (r["points"][0]["x"].as_f64().unwrap(), r["points"][0]["y"].as_f64().unwrap());
    let cmd = gesture(&h, "topView", &[at, at], &[]);
    assert_eq!(cmd["commandId"], "anim.path.point.add", "{cmd}");
    assert_eq!(cmd["params"]["at"]["segment"], 0, "{cmd}");
    let s = cmd["params"]["at"]["s"].as_f64().unwrap();
    assert!((s - 0.125).abs() < 0.02, "an eighth of the way along: {s}");
}

/// C6.2b, design note 10 §4: the motion point page's sliders preview through `scene_path_preview {view, set}`, the
/// path as `anim.path.point.set {..set}` would leave it; nothing is committed, and the committed path equals the
/// preview. A refused value refuses the preview with the command's own error; a set naming no point is `arg.invalid`.
#[test]
fn the_set_preview_equals_the_committed_path() {
    let h = ready(6);
    let ids: Vec<Value> =
        path(&h, "topView")["motionPoints"].as_array().unwrap().iter().map(|q| q["id"].clone()).collect();
    assert!(ids.len() >= 3, "{ids:?}");
    let set = json!({"pointIds": ids, "tension": 0.8});
    let before = (points(&h), ok(&h, "edit.history.get", json!({}))["entries"].clone());
    let preview = h.scene_path_preview(json!({"view": "topView", "set": set})).unwrap()["path"].clone();
    assert_ne!(preview["points"], path(&h, "topView")["points"], "the tension changes the curve");
    assert_eq!((points(&h), ok(&h, "edit.history.get", json!({}))["entries"].clone()), before, "commits nothing");
    ok(&h, "anim.path.point.set", set);
    assert_eq!(path(&h, "topView")["points"], preview["points"], "the committed curve is the preview's");
    let e = h.scene_path_preview(json!({"view": "topView", "set": {"pointIds": []}})).unwrap_err();
    assert_eq!(e.code, "arg.invalid", "{e:?}");
    let first = ids[0].clone();
    let refused =
        h.scene_path_preview(json!({"view": "topView", "set": {"pointIds": [first.clone()], "tension": 2.0}}));
    let direct = err(&h, "anim.path.point.set", json!({"pointIds": [first], "tension": 2.0}));
    assert_eq!(refused.unwrap_err().code, direct.code, "the command's own refusal");
}

/// C6.2b, design note 10 §2 and §4: the motion point page's read answers the selected points with their node, their
/// values and, for a keyframe, the node's rotation, scale and pivot at its frame; a control point carries none. Named
/// ids that are no motion points are refused; nothing is changed.
#[test]
fn the_motion_point_page_reads_the_selected_points() {
    let h = ready(6);
    let bob = id(&h, BOB);
    let (key, _) = drawn_point(&h, "topView", "key", None);
    let (control, _) = drawn_point(&h, "topView", "control", None);
    ok(&h, "anim.path.point.select", json!({"pointIds": [key.clone(), control.clone()], "moveCurrentFrame": false}));
    let before = ok(&h, "edit.history.get", json!({}))["entries"].clone();
    let got = h.motion_points(json!({})).unwrap()["points"].as_array().unwrap().clone();
    assert_eq!(got.len(), 2, "{got:?}");
    let path = ok(&h, "anim.path.get", json!({"nodeId": bob}));
    for (q, want) in got.iter().zip([&key, &control]) {
        assert_eq!(q["id"], json!(want));
        assert_eq!((q["nodeId"].as_str(), q["nodeName"].as_str()), (Some(bob.as_str()), Some("Bob")));
        let same = path["points"].as_array().unwrap().iter().find(|p| p["id"] == q["id"]).unwrap();
        for k in ["kind", "frame", "x", "y", "z", "tension", "continuity", "bias"] {
            assert_eq!(q[k], same[k], "{k}");
        }
    }
    let at = &got[0]["atFrame"];
    let frame = got[0]["frame"].as_f64().unwrap();
    let ev = ok(&h, "anim.evaluate", json!({"nodeIds": [bob], "frames": [frame], "include": ["animated"]}));
    let animated = &ev["frames"][0]["nodes"][0]["animated"];
    assert_eq!(
        (&at["rotation"], &at["scale"], &at["pivot"]),
        (&animated["rotation"], &animated["scale"], &animated["pivot"])
    );
    assert!(got[1].get("atFrame").is_none(), "a control point has no values at a frame");
    let named = h.motion_points(json!({"pointIds": [control.clone()]})).unwrap()["points"].as_array().unwrap().len();
    assert_eq!(named, 1);
    assert!(h.motion_points(json!({"pointIds": [bob.clone()]})).is_err(), "a node is no motion point");
    assert!(h.motion_points(json!({"pointIds": "x"})).is_err());
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"], before, "nothing changed");
}

/// C6.2b, form 1.6 (`docs/canvas-format.md` §15): the scene answer names the selected motion points it draws, in the
/// paths' order; a new selection replaces them; a selection of no motion point gives none.
#[test]
fn the_scene_answer_names_the_selected_motion_points() {
    let h = ready(6);
    let selection = |h: &ExecutorHandle| {
        let a = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
        assert_eq!(a["sceneForm"], "1.11");
        a["staging"]["pointSelection"].clone()
    };
    assert_eq!(selection(&h), json!([]), "nothing selected");
    let (key, _) = drawn_point(&h, "topView", "key", None);
    let (control, _) = drawn_point(&h, "topView", "control", None);
    ok(&h, "anim.path.point.select", json!({"pointIds": [control.clone(), key.clone()], "moveCurrentFrame": false}));
    let got = selection(&h);
    let drawn: Vec<Value> =
        path(&h, "topView")["motionPoints"].as_array().unwrap().iter().map(|q| q["id"].clone()).collect();
    let mut want: Vec<Value> = vec![json!(key), json!(control)];
    want.sort_by_key(|id| drawn.iter().position(|d| d == id));
    assert_eq!(got, json!(want), "in the paths' order");
    ok(&h, "anim.path.point.select", json!({"pointIds": [key.clone()], "moveCurrentFrame": false}));
    assert_eq!(selection(&h), json!([key]));
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": []}));
    assert_eq!(selection(&h), json!([]));
}

/// C6.2b, design note 10 §4 (05 §15: "with a motion point selected, the generic clipboard commands act on the point"):
/// with the Motion tool chosen and a motion point selected, Edit › Copy and Delete in a scene view (no context named)
/// act on the point; with another scene tool they act on the selected elements, as before; a context named is kept.
#[test]
fn the_generic_clipboard_commands_act_on_a_selected_motion_point() {
    let h = ready(6);
    ok(&h, "window.panel.set", json!({"panelId": "topView", "visible": true, "focus": true}));
    let (control, _) = drawn_point(&h, "topView", "control", None);
    ok(&h, "anim.path.point.select", json!({"pointIds": [control.clone()], "moveCurrentFrame": false}));
    let copied = ok(&h, "edit.copy", json!({}));
    assert_eq!(copied["clipboard"]["kind"], "motionPoint", "{copied}");
    // A context named is kept: the staging context copies the selected element.
    let named = ok(&h, "edit.copy", json!({"context": "staging"}));
    assert_eq!(named["clipboard"]["kind"], "elements", "{named}");
    let before = points(&h).len();
    ok(&h, "edit.delete", json!({}));
    assert_eq!(points(&h).len(), before - 1, "Delete removed the selected point");
    // Ruling F-99 item 5: leaving the Motion tool clears the selected motion points (the selection kept honest), so the
    // generic commands act on the elements again.
    let (key, _) = drawn_point(&h, "topView", "key", Some(24.0));
    ok(&h, "anim.path.point.select", json!({"pointIds": [key.clone()], "moveCurrentFrame": false}));
    ok(&h, "anim.tool.set", json!({"tool": "select"}));
    assert_eq!(ok(&h, "edit.selection.get", json!({"context": "functionEditor"}))["ids"], json!([]));
    let elements = ok(&h, "edit.copy", json!({}));
    assert_eq!(elements["clipboard"]["kind"], "elements", "{elements}");
    // F-99 item 5 (05 line 458: "While a motion point is selected, the generic edit commands cut/copy/paste/delete act on
    // points"; line 1088: "Deletes the selected motion point(s) if any"): no tool condition. A point selected under
    // Select (an agent's selection) is what Copy and Delete act on.
    ok(&h, "anim.path.point.select", json!({"pointIds": [key], "moveCurrentFrame": false}));
    let point = ok(&h, "edit.copy", json!({}));
    assert_eq!(point["clipboard"]["kind"], "motionPoint", "{point}");
    let before = points(&h).len();
    ok(&h, "edit.delete", json!({}));
    assert_eq!(points(&h).len(), before - 1, "Delete removed the selected point under Select");
}

/// Ruling F-87 (05 line 1103: "Unavailable properties are disabled in the interface"): the motion point page's read
/// answers whether each point's node takes a rotation pivot and a scale pivot, by the rule the paste skips with: a peg's
/// one pivot applies to rotation or to scaling by its *apply pivot to*; an element's two pivots both apply.
#[test]
fn the_motion_point_read_says_which_pivots_a_node_takes() {
    let h = ready(6);
    let (key, _) = drawn_point(&h, "topView", "key", None);
    let got = h.motion_points(json!({"pointIds": [key]})).unwrap()["points"][0].clone();
    assert_eq!(got["pivotApplies"], json!({"rotation": true, "scaling": true}), "an element's two pivots");
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "PivotPeg"}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    for (frame, x) in [(1, 0.0), (12, 3.0)] {
        ok(&h, "anim.transform.set", json!({"nodeIds": [peg], "frame": frame, "position": {"x": x, "y": 0, "z": 0}}));
    }
    let pkey = ok(&h, "anim.path.get", json!({"nodeId": peg}))["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["kind"] == "key")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (mode, want) in [
        ("scaling", json!({"rotation": false, "scaling": true})),
        ("rotation", json!({"rotation": true, "scaling": false})),
    ] {
        ok(&h, "doc.object.patch", json!({"targets": [peg], "props": {"transform": {"applyPivotTo": mode}}}));
        let q = h.motion_points(json!({"pointIds": [pkey.clone()]})).unwrap()["points"][0].clone();
        assert_eq!(q["pivotApplies"], want, "a peg whose pivot applies to {mode}");
    }
}

/// Ruling F-107 item 1 (SI-245; by analogy with 05 line 397: "Clicking with the extend modifier adds/removes nodes"): a
/// click on a motion point with the extend modifier adds it to the selected points of its path, a second one removes
/// it; 05 line 702's "several points selected" then applies one change to all of them, and Delete removes them all.
#[test]
fn an_extend_click_adds_and_removes_a_point_of_the_selection() {
    let h = ready(5);
    let (key, at_key) = drawn_point(&h, "topView", "key", Some(24.0));
    gesture(&h, "topView", &[at_key, at_key], &[]);
    // Read after the first click: it moved the current frame to 24, which the drawn path follows.
    let (key, at_key) = (key, drawn_point(&h, "topView", "key", Some(24.0)).1);
    let (control, at_control) = drawn_point(&h, "topView", "control", None);
    let cmd = gesture(&h, "topView", &[at_control, at_control], &["shift"]);
    assert_eq!(cmd["commandId"], "anim.path.point.select", "{cmd}");
    let sel = |h: &ExecutorHandle| {
        let mut ids: Vec<String> = ok(h, "edit.selection.get", json!({"context": "functionEditor"}))["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    };
    let mut both = vec![key.clone(), control.clone()];
    both.sort();
    assert_eq!(sel(&h), both, "added");
    // One change for both (05 line 702), one step.
    let before = ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
    ok(&h, "anim.path.point.set", json!({"pointIds": both, "tension": 0.5}));
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(), before + 1);
    // A second extend click removes it; the last one removed leaves none.
    gesture(&h, "topView", &[at_control, at_control], &["shift"]);
    assert_eq!(sel(&h), vec![key.clone()], "removed");
    gesture(&h, "topView", &[at_key, at_key], &["shift"]);
    assert_eq!(sel(&h), Vec::<String>::new(), "none left");
}

/// Ruling F-107 item 1, across paths (SI-245): `anim.path.point.select` takes one node's points, so an extend click on a
/// point of another path starts a new selection there.
#[test]
fn an_extend_click_on_another_paths_point_starts_a_new_selection() {
    let h = ready(5);
    let q = ok(&h, "element.create", json!({"type": "peg", "name": "Q"}))["elementIds"][0].as_str().unwrap().to_owned();
    // Q's path: Bob's keyframes moved a little along X, so both paths are drawn in the Top view.
    let shifted: Vec<Value> = points(&h)
        .iter()
        .filter(|p| p.1 == "key")
        .map(|p| json!({"kind": "key", "frame": p.2, "x": p.3[0] + 0.5, "y": p.3[1], "z": p.3[2]}))
        .collect();
    ok(&h, "anim.path.set", json!({"nodeId": q, "points": shifted}));
    ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [q], "visible": true}));
    let (control, at_control) = drawn_point(&h, "topView", "control", None);
    gesture(&h, "topView", &[at_control, at_control], &["shift"]);
    assert_eq!(ok(&h, "edit.selection.get", json!({"context": "functionEditor"}))["ids"], json!([control]));
    let a = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
    let theirs = a["staging"]["paths"].as_array().unwrap().iter().find(|p| p["nodeId"] == json!(q)).cloned().unwrap();
    let k = theirs["motionPoints"].as_array().unwrap().iter().find(|p| p["kind"] == "key").cloned().unwrap();
    let cmd = gesture(&h, "topView", &[xy(&k["at"]), xy(&k["at"])], &["shift"]);
    assert_eq!(cmd["commandId"], "anim.path.point.select", "{cmd}");
    assert_eq!(
        ok(&h, "edit.selection.get", json!({"context": "functionEditor"}))["ids"],
        json!([k["id"]]),
        "Q's point alone: one path's points at a time"
    );
}

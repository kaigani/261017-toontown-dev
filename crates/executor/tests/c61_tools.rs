//! M6 C6.1a (builder): the animation tools in the three scene views (design note 2 §9: T1-T5, T8): each gesture row's
//! command with its spec line, the pick priority, peg-only mode, the gesture rule through the window's grab path, the
//! cycle and the mirrored node.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";
const BG: &str = "scene:\"Intro\"/element:\"Background\"";

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn ready(tool: &str) -> ExecutorHandle {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "anim.tool.set", json!({"tool": tool}));
    h
}

fn answer(h: &ExecutorHandle, view: &str) -> Value {
    serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap()
}

fn furniture(h: &ExecutorHandle, view: &str) -> Value {
    answer(h, view)["staging"]["furniture"].clone()
}

fn bbox(f: &Value) -> [f64; 4] {
    let b = &f["box"];
    [0, 1, 2, 3].map(|i| b[i].as_f64().unwrap())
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

/// The commands a `pointer` gesture sent after the tool choice, and the envelope.
fn gesture(h: &ExecutorHandle, view: &str, points: &[(f64, f64)], mods: &[&str]) -> Vec<Value> {
    let env = h.pointer(Origin::User, json!({"view": view, "events": events(points, mods)}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().unwrap().clone()
}

/// The refusal of a gesture: the `pointer` call's error (its details name the gesture).
fn refusal(h: &ExecutorHandle, view: &str, points: &[(f64, f64)]) -> tt_registry::CommandError {
    let env = h.pointer(Origin::User, json!({"view": view, "events": events(points, &[])}));
    let shown = format!("{env:?}");
    env.error.unwrap_or_else(|| panic!("the gesture was not refused: {shown}"))
}

fn last(cmds: &[Value]) -> Value {
    cmds.last().cloned().unwrap_or(Value::Null)
}

/// T1 (05 §5.3 line 424): the Rotate tool turns about the rotation pivot from anywhere around it, keyed at the current
/// frame (05 line 398: only `rotation`).
#[test]
fn rotate_turns_about_the_pivot_and_keys_rotation() {
    let h = ready("rotate");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let f = furniture(&h, "cameraView");
    assert_eq!(f["tool"], "scene:rotate");
    let c = f["circle"]["centre"].clone();
    let (cx, cy) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
    let r = f["circle"]["radius"].as_f64().unwrap();
    let cmds = gesture(&h, "cameraView", &[(cx + r, cy), (cx, cy - r)], &[]);
    let cmd = last(&cmds);
    assert_eq!(cmd["commandId"], "anim.transform.set");
    assert_eq!(cmd["params"]["target"], "key");
    assert_eq!(cmd["params"]["frame"], 1);
    // A quarter turn anticlockwise on screen (view y down) is +90 (11 line 148).
    assert!((cmd["params"]["rotation"].as_f64().unwrap() - 90.0).abs() < 1e-9, "{cmd}");
    assert_eq!(cmd["envelope"]["result"]["keyedChannels"], json!(["rotation"]));
    assert_eq!(cmd["envelope"]["undo"]["label"], "Rotate Element");
}

/// T1 (05 §5.5): Scale's corner drag keys both scale channels; a side keys one; Rotate's and Skew's handles are absent.
#[test]
fn scale_keys_the_axes_its_handle_changes() {
    let h = ready("scale");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let f = furniture(&h, "cameraView");
    assert!(f["handles"].as_array().unwrap().iter().all(|h| h["kind"] != "skew"), "{f}");
    let b = bbox(&f);
    let cmd = last(&gesture(&h, "cameraView", &[(b[2], b[3]), (b[2] + 30.0, b[3] + 20.0)], &[]));
    assert_eq!(cmd["envelope"]["result"]["keyedChannels"], json!(["scale.x", "scale.y"]), "{cmd}");
    let b = bbox(&furniture(&h, "cameraView"));
    let mid = ((b[0] + b[2]) / 2.0, b[1]);
    let cmd = last(&gesture(&h, "cameraView", &[mid, (mid.0, mid.1 - 20.0)], &[]));
    assert_eq!(cmd["envelope"]["result"]["keyedChannels"], json!(["scale.y"]), "{cmd}");
}

/// T1 (05 §5.4, SI-151): the Skew tool shears from a top or bottom side, keyed; a corner drag sends nothing.
#[test]
fn skew_shears_from_a_side_and_nothing_from_a_corner() {
    let h = ready("skew");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let b = bbox(&furniture(&h, "cameraView"));
    let mid = ((b[0] + b[2]) / 2.0, b[1]);
    let cmd = last(&gesture(&h, "cameraView", &[mid, (mid.0 + 20.0, mid.1)], &[]));
    assert_eq!(cmd["envelope"]["result"]["keyedChannels"], json!(["skew"]), "{cmd}");
    let before = rev(&h);
    let cmds = gesture(&h, "cameraView", &[(b[2], b[3]), (b[2] + 20.0, b[3] + 20.0)], &[]);
    assert!(cmds.iter().all(|c| c["commandId"] != "anim.transform.set"), "{cmds:?}");
    assert_eq!(rev(&h), before);
}

/// T1 (05 §3.5 line 347): in the Top view a drag inside the box moves along X and Z only, in the Side view along Z and
/// Y only; the Transform tool keys `position`.
#[test]
fn top_and_side_moves_change_only_their_two_axes() {
    for (view, axes, gone) in [("topView", ["x", "z"], "y"), ("sideView", ["y", "z"], "x")] {
        let h = ready("transform");
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
        let b = bbox(&furniture(&h, view));
        let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let cmd = last(&gesture(&h, view, &[c, (c.0 + 32.0, c.1 + 16.0)], &[]));
        assert_eq!(cmd["commandId"], "anim.transform.set", "{view}: {cmd}");
        let pos = cmd["params"]["position"].as_object().unwrap();
        for a in axes {
            assert!(pos.get(a).is_some_and(|v| v.as_f64().unwrap() != 0.0), "{view}: {a} moves: {pos:?}");
        }
        assert!(!pos.contains_key(gone), "{view}: {gone} does not move: {pos:?}");
        assert_eq!(cmd["envelope"]["result"]["keyedChannels"], json!(["position"]));
    }
}

/// T1: in the Top view, Rotate, Skew and Scale move from inside the box and refuse other drags (design note 2 §4).
#[test]
fn top_view_rotation_outside_the_box_refuses() {
    let h = ready("rotate");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let b = bbox(&furniture(&h, "topView"));
    let before = rev(&h);
    let e = refusal(&h, "topView", &[(b[2] + 40.0, b[3] + 40.0), (b[2] + 80.0, b[3] + 90.0)]);
    assert_eq!(e.details["reason"], "orthographicView", "{e:?}");
    assert_eq!(rev(&h), before);
}

/// T2 (05 line 375): a click on a frame marker (not the current frame's) sets the current frame; the current frame's
/// marker lets the click reach the content.
#[test]
fn a_frame_marker_click_sets_the_frame() {
    let h = ready("select");
    let bob = id(&h, BOB);
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let a = answer(&h, "topView");
    let m = a["staging"]["markers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["nodeId"] == json!(bob) && m["frame"] == 7)
        .cloned()
        .unwrap();
    let at = (m["at"][0].as_f64().unwrap(), m["at"][1].as_f64().unwrap());
    let cmd = last(&gesture(&h, "topView", &[at, at], &[]));
    assert_eq!(cmd["commandId"], "timeline.currentFrame.set");
    assert_eq!(cmd["params"], json!({"frame": 7}));
    assert_eq!(ok(&h, "app.state.get", json!({}))["frame"], 7);
}

/// T2 (05 line 373, line 1178): a ghost drag moves the child's static offset in its parent's space; nothing keyed.
#[test]
fn a_ghost_drag_moves_the_childs_static_offset() {
    let h = ready("select");
    let bob = id(&h, BOB);
    ok(&h, "anim.display.pegGhosts.set", json!({"enabled": true}));
    ok(&h, "anim.display.frameMarkers.set", json!({"enabled": false}));
    ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [PEG], "visible": true}));
    let a = answer(&h, "topView");
    let g = a["staging"]["ghosts"].as_array().unwrap().iter().find(|g| g["elementId"] == json!(bob)).cloned().unwrap();
    let p = &g["points"][3];
    let at = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
    let before = get(&h, BOB)["transform"]["offset"].clone();
    let cmd = last(&gesture(&h, "topView", &[at, (at.0 + 24.0, at.1)], &[]));
    assert_eq!(cmd["commandId"], "anim.transform.set", "{cmd}");
    assert_eq!(cmd["params"]["target"], "static");
    assert_eq!(cmd["params"]["nodeIds"], json!([bob]));
    let after = get(&h, BOB)["transform"]["offset"].clone();
    assert!(after["x"].as_f64().unwrap() > before["x"].as_f64().unwrap(), "{before} {after}");
    assert_eq!(cmd["envelope"]["result"]["keyedChannels"], json!([]));
}

/// T3 (05 §6.1): peg-only mode picks the element's direct parent peg; an element without one is refused with
/// `anim.pegOnlyNoPeg` (info) and nothing changes.
#[test]
fn peg_only_picks_the_parent_peg_or_says_why_not() {
    let h = ready("select");
    ok(&h, "anim.pegOnlyMode.set", json!({"enabled": true}));
    let a = answer(&h, "topView");
    let seg = |r: &str| {
        let e = id(&h, r);
        let s = a["segments"].as_array().unwrap().iter().find(|s| s["elementId"] == json!(e)).cloned().unwrap();
        let o = &s["outline"];
        ((o[0][0].as_f64().unwrap() + o[1][0].as_f64().unwrap()) / 2.0, o[0][1].as_f64().unwrap())
    };
    let b = seg(BOB);
    let cmd = last(&gesture(&h, "topView", &[b, b], &[]));
    assert_eq!(cmd["params"]["ids"], json!([id(&h, PEG)]), "{cmd}");
    let g = seg(BG);
    let selection = ok(&h, "edit.selection.get", json!({"context": "staging"}));
    assert_eq!(refusal(&h, "topView", &[g, g]).code, "anim.pegOnlyNoPeg");
    assert_eq!(ok(&h, "edit.selection.get", json!({"context": "staging"})), selection);
}

/// T4 (E-23, E-28; design note 2 §7): the window's press fixes the targets; a lock between press and release refuses
/// the gesture with `gesture.targetChanged` and sends nothing.
#[test]
fn a_target_changed_between_press_and_release_is_refused() {
    let h = ready("transform");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let b = bbox(&furniture(&h, "cameraView"));
    let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let press = h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap();
    let grab = press["grabId"].as_u64().unwrap();
    assert_eq!(press["grab"], "Inside");
    ok(&h, "element.lock.set", json!({"elementIds": [BOB], "locked": true}));
    let before = get(&h, BOB);
    let env = h.pointer_in_window_grab(
        Origin::User,
        json!({"view": "cameraView", "events": events(&[c, (c.0 + 40.0, c.1)], &[])}),
        Some(grab),
    );
    assert_eq!(env.error.as_ref().map(|e| e.code.as_str()), Some("gesture.targetChanged"), "{env:?}");
    assert_eq!(get(&h, BOB), before);
    // Unchanged state: the grab's gesture commits, the targets fixed at the press.
    ok(&h, "element.lock.set", json!({"elementIds": [BOB], "locked": false}));
    let press = h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap();
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": []}));
    let env = h.pointer_in_window_grab(
        Origin::User,
        json!({"view": "cameraView", "events": events(&[c, (c.0 + 40.0, c.1)], &[])}),
        press["grabId"].as_u64(),
    );
    let last = env.result.unwrap()["commands"].as_array().unwrap().last().cloned().unwrap();
    assert_eq!(last["commandId"], "anim.transform.set", "the press's selection, not the release's: {last}");
    assert_eq!(last["params"]["nodeIds"], json!([id(&h, BOB)]));
}

/// F-3: a press on a camera's wedge handle in the Top view says its owner and sends nothing.
#[test]
fn a_wedge_handle_says_its_owner() {
    let h = ready("select");
    let a = answer(&h, "topView");
    let c = &a["cameras"][0]["handles"][0];
    let at = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
    let before = rev(&h);
    let e = refusal(&h, "topView", &[at, (at.0 + 10.0, at.1)]);
    assert_eq!((e.code.as_str(), e.details["owner"].as_str()), ("command.notImplemented", Some("M6 C6.2")));
    assert_eq!(rev(&h), before);
}

/// T8 (design note 2 §6): a mirrored node turns with the pointer: after a horizontal flip the same on-screen turn gives
/// the opposite rotation value.
#[test]
fn a_mirrored_node_turns_with_the_pointer() {
    let turn = |flip: bool| {
        let h = ready("rotate");
        if flip {
            ok(&h, "anim.flip.apply", json!({"nodeIds": [BOB], "axis": "horizontal"}));
        }
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
        let f = furniture(&h, "cameraView");
        let c = &f["circle"]["centre"];
        let (cx, cy) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
        let r = f["circle"]["radius"].as_f64().unwrap();
        last(&gesture(&h, "cameraView", &[(cx + r, cy), (cx, cy - r)], &[]))["params"]["rotation"].as_f64().unwrap()
    };
    let (plain, mirrored) = (turn(false), turn(true));
    assert!((plain + mirrored).abs() < 1e-9 && plain.abs() > 1.0, "{plain} {mirrored}");
}

/// The arrow keys' nudge (05 line 350; design note 2 §6): one view pixel right in the Top view is the parent-space delta
/// the answer states, and sending it moves the node's image by one view pixel.
#[test]
fn the_nudge_vector_moves_one_view_pixel() {
    let h = ready("select");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let a = answer(&h, "topView");
    let n = a["staging"]["nudge"].clone();
    assert_eq!(n["nodeId"], json!(id(&h, BOB)));
    let at = |h: &ExecutorHandle| {
        let w = ok(h, "anim.evaluate", json!({"nodeIds": [BOB], "frames": [1], "include": ["world"]}))["frames"][0]["nodes"][0]["world"]
            ["position"]
            .clone();
        let r = ok(h, "anim.view.coords.get", json!({"viewId": "topView", "points": [w], "from": "scene"}));
        (r["points"][0]["x"].as_f64().unwrap(), r["points"][0]["y"].as_f64().unwrap())
    };
    let before = at(&h);
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds": [BOB], "target": "static", "relative": true, "position": n["right"]}),
    );
    let after = at(&h);
    assert!((after.0 - before.0 - 1.0).abs() < 1e-9 && (after.1 - before.1).abs() < 1e-9, "{before:?} {after:?}");
}

//! M6 C6.2a (builder), design note 9 (05 §12.4; ruling F-3): a camera's wedge handle dragged in the Top or Side view sets
//! its field of view: the value computed here from the plane geometry (the pointer and the camera converted to scene
//! coordinates by `anim.view.coords.get`), static in static mode, keyed at the frame shown in dynamic mode, clamped to
//! 1…179, one undo step; the window's release and the agent's command give the same document (a three-way row).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn ready(tool: &str) -> ExecutorHandle {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "anim.tool.set", json!({"tool": tool}));
    h
}

fn camera_of(h: &ExecutorHandle, view: &str) -> Value {
    serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap()["cameras"][0].clone()
}

fn pt(v: &Value) -> (f64, f64) {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

fn drag(h: &ExecutorHandle, view: &str, from: (f64, f64), to: (f64, f64)) -> Vec<Value> {
    let mid = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    let events: Vec<Value> = [from, mid, to]
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let kind = match i {
                0 => "down",
                2 => "up",
                _ => "move",
            };
            json!({"type": kind, "x": p.0, "y": p.1})
        })
        .collect();
    let env = h.pointer(Origin::User, json!({"view": view, "events": events}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().unwrap().clone()
}

fn scene_of(h: &ExecutorHandle, view: &str, p: (f64, f64)) -> Value {
    ok(h, "anim.view.coords.get", json!({"viewId": view, "points": [{"x": p.0, "y": p.1}], "from": "view"}))["points"]
        [0]
    .clone()
}

/// The field of view the plane geometry gives for a handle dragged to `to` (design note 9 §2, computed here).
fn expected(h: &ExecutorHandle, view: &str, to: (f64, f64)) -> f64 {
    let cam = camera_of(h, view);
    let c = scene_of(h, view, pt(&cam["position"]));
    let q = scene_of(h, view, to);
    let f = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    // The camera looks along −Z: `along` is how far in front of it the pointer is.
    let along = f(&c, "z") - f(&q, "z");
    let side = view == "sideView";
    let lateral = if side { f(&q, "y") - f(&c, "y") } else { f(&q, "x") - f(&c, "x") };
    let half = lateral.abs().atan2(along);
    let half_h = if half >= std::f64::consts::FRAC_PI_2 {
        std::f64::consts::FRAC_PI_2
    } else if side {
        let r = ok(h, "anim.camera.get", json!({"cameraId": camera_id(h)}))["resolution"].clone();
        (half.tan() * r["w"].as_f64().unwrap() / r["h"].as_f64().unwrap()).atan()
    } else {
        half
    };
    (2.0 * half_h).to_degrees().clamp(1.0, 179.0)
}

fn camera_id(h: &ExecutorHandle) -> String {
    ok(h, "anim.camera.list", json!({}))["cameras"][0]["id"].as_str().unwrap().to_owned()
}

fn fov(h: &ExecutorHandle) -> f64 {
    ok(h, "anim.camera.get", json!({"cameraId": camera_id(h)}))["fov"].as_f64().unwrap()
}

#[test]
fn a_dragged_handle_sets_the_field_of_view_the_plane_geometry_gives() {
    for view in ["topView", "sideView"] {
        for scale in [1.6, 0.5] {
            let h = ready("select");
            let cam = camera_of(&h, view);
            let (c, a) = (pt(&cam["position"]), pt(&cam["handles"][0]));
            // Outward (wider) or inward (narrower): the handle moved perpendicular to the camera's axis, scaled from it.
            let axis = ((a.0 - c.0), (a.1 - c.1));
            let to = (
                c.0 + axis.0 * if view == "topView" { scale } else { 1.0 },
                c.1 + axis.1 * if view == "topView" { 1.0 } else { scale },
            );
            let want = expected(&h, view, to);
            let before = fov(&h);
            let cmds = drag(&h, view, a, to);
            assert_eq!(cmds.len(), 1, "{cmds:?}");
            let got = fov(&h);
            assert!((got - want).abs() < 1e-6, "{view} ×{scale}: {got} vs {want}");
            assert!(if scale > 1.0 { got > before } else { got < before }, "{view} ×{scale}: {before} → {got}");
            ok(&h, "edit.undo", json!({}));
            assert!((fov(&h) - before).abs() < 1e-9, "one undo step");
        }
    }
}

#[test]
fn dynamic_mode_keys_fov_at_the_frame_shown_and_the_value_is_clamped() {
    let h = ready("select");
    let id = camera_id(&h);
    ok(&h, "anim.camera.set", json!({"cameraId": id, "fovMode": "dynamic"}));
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 10}));
    let cam = camera_of(&h, "topView");
    let (c, a) = (pt(&cam["position"]), pt(&cam["handles"][1]));
    let to = (c.0 + (a.0 - c.0) * 1.3, a.1);
    drag(&h, "topView", a, to);
    let keys = ok(&h, "anim.function.get", json!({"nodeId": id, "channel": "fov"}))["keys"].clone();
    let frames: Vec<f64> = keys.as_array().unwrap().iter().map(|k| k["frame"].as_f64().unwrap()).collect();
    assert!(frames.contains(&10.0), "a key at the frame shown: {keys}");
    // Dragged level with the camera: the widest field of view; nearly onto its axis: the narrowest.
    let h = ready("select");
    let cam = camera_of(&h, "topView");
    let (c, a) = (pt(&cam["position"]), pt(&cam["handles"][0]));
    drag(&h, "topView", a, (c.0 + (a.0 - c.0) * 3.0, c.1));
    assert_eq!(fov(&h), 179.0);
    drag(&h, "topView", pt(&camera_of(&h, "topView")["handles"][0]), (c.0, a.1));
    assert_eq!(fov(&h), 1.0);
}

#[test]
fn the_window_release_and_the_agents_command_give_the_same_document() {
    let window = ready("transform");
    let cam = camera_of(&window, "sideView");
    let (c, a) = (pt(&cam["position"]), pt(&cam["handles"][0]));
    let cmds = drag(&window, "sideView", a, (a.0, c.1 + (a.1 - c.1) * 1.4));
    let params = cmds[0]["params"].clone();
    let agent = ready("transform");
    ok(&agent, "anim.camera.set", params.clone());
    let read = |h: &ExecutorHandle| ok(h, "anim.camera.get", json!({"cameraId": camera_id(h)}));
    assert_eq!(read(&window), read(&agent), "{params}");
    // The press answers the grab with its camera (at the handle where the drag left it).
    let now = pt(&camera_of(&window, "sideView")["handles"][0]);
    let press = window.scene_press(json!({"view": "sideView", "x": now.0, "y": now.1})).unwrap();
    assert_eq!(press["grab"], json!({"kind": "wedge", "cameraId": camera_id(&window)}), "{press}");
}

/// 05 §6.2 (`anim.camera.select`, the plan's pair "Select Current Camera and the scene's current camera"): the current
/// camera selected in the views and the Timeline, the same one `anim.camera.current.get` names.
#[test]
fn select_current_camera_selects_the_scenes_current_camera_in_the_views_and_the_timeline() {
    let h = ready("select");
    let current = ok(&h, "anim.camera.current.get", json!({}))["cameraId"].clone();
    let r = ok(&h, "anim.camera.select", json!({}));
    assert_eq!(r["cameraId"], current);
    for context in ["staging", "timeline"] {
        let sel = ok(&h, "edit.selection.get", json!({"context": context}));
        assert_eq!(sel["ids"], json!([current.clone()]), "{context}: {sel}");
    }
    // Another camera made current is the one selected.
    let wide = ok(&h, "anim.camera.create", json!({"name": "Wide"}))["cameraId"].clone();
    ok(&h, "anim.camera.current.set", json!({"cameraId": wide}));
    assert_eq!(ok(&h, "anim.camera.select", json!({}))["cameraId"], wide);
}

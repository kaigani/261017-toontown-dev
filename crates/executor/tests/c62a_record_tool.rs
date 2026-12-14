//! M6 C6.2a (builder), design note 7 §3-§4 (05 §14.3; ruling F-34): the Record tool in the gesture kernel: a drag inside
//! the box records the translation, a corner scales both axes, a side one, the rotation zone rotates; the Camera view
//! only; its furniture (scale handles and the rotation zone, no skew handles); the dots read, and F-34's three-way row:
//! the last read's dots, the window's release with the press's grab and the agent's command key the same frames.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn ready() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 30}));
    ok(&h, "anim.tool.set", json!({"tool": "record"}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    h
}

fn furniture(h: &ExecutorHandle, view: &str) -> Value {
    serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap()["staging"]["furniture"].clone()
}

fn handle(f: &Value, kind: &str, index: usize) -> (f64, f64) {
    let x = f["handles"].as_array().unwrap().iter().find(|x| x["kind"] == kind && x["index"] == index).unwrap().clone();
    (x["at"][0].as_f64().unwrap(), x["at"][1].as_f64().unwrap())
}

fn centre(f: &Value) -> (f64, f64) {
    let b = &f["box"];
    ((b[0].as_f64().unwrap() + b[2].as_f64().unwrap()) / 2.0, (b[1].as_f64().unwrap() + b[3].as_f64().unwrap()) / 2.0)
}

/// A drag from `from` by `(dx, dy)` over half a second: eleven events 50 ms apart.
fn drag_events(from: (f64, f64), dx: f64, dy: f64) -> Vec<Value> {
    (0..=10)
        .map(|i| {
            let u = f64::from(i) / 10.0;
            let ty = match i {
                0 => "down",
                10 => "up",
                _ => "move",
            };
            json!({"type": ty, "x": from.0 + dx * u, "y": from.1 + dy * u, "dt": if i == 0 { 0.0 } else { 50.0 }})
        })
        .collect()
}

/// The same drag as view samples with times (what the window holds while dragging).
fn view_samples(from: (f64, f64), dx: f64, dy: f64) -> Value {
    json!(
        (0..=10)
            .map(|i| {
                let u = f64::from(i) / 10.0;
                json!({"t": f64::from(i) * 0.05, "x": from.0 + dx * u, "y": from.1 + dy * u})
            })
            .collect::<Vec<_>>()
    )
}

fn released(h: &ExecutorHandle, view: &str, events: Vec<Value>) -> Value {
    let env = h.pointer(Origin::User, json!({"view": view, "events": events}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().unwrap().last().cloned().unwrap()
}

#[test]
fn each_press_records_its_kind() {
    let h = ready();
    let f = furniture(&h, "cameraView");
    let cmd = released(&h, "cameraView", drag_events(centre(&f), 60.0, 0.0));
    assert_eq!(cmd["commandId"], "anim.record.run", "{cmd}");
    assert_eq!((cmd["params"]["kind"].as_str(), cmd["params"]["startFrame"].as_u64()), (Some("translate"), Some(30)));
    assert_eq!(cmd["params"]["samples"][0]["t"], 0.0);
    assert!(cmd["envelope"]["result"]["lastFrame"].as_f64().unwrap() > 30.0);
    for (kind, index, expected) in [("corner", 2, "corner"), ("side", 1, "horizontal"), ("side", 2, "vertical")] {
        let h = ready();
        let f = furniture(&h, "cameraView");
        let at = handle(&f, kind, index);
        let cmd = released(&h, "cameraView", drag_events(at, 20.0, 20.0));
        assert_eq!(
            (cmd["params"]["kind"].as_str(), cmd["params"]["handle"].as_str()),
            (Some("scale"), Some(expected)),
            "{cmd}"
        );
    }
    let h = ready();
    let f = furniture(&h, "cameraView");
    let (x, y) = handle(&f, "corner", 2);
    let cmd = released(&h, "cameraView", drag_events((x + 12.0, y + 12.0), 0.0, 40.0));
    assert_eq!(cmd["params"]["kind"], "rotate", "the rotation zone outside a corner: {cmd}");
}

#[test]
fn the_record_tools_furniture_and_the_top_view() {
    let h = ready();
    let f = furniture(&h, "cameraView");
    let kinds: Vec<&str> = f["handles"].as_array().unwrap().iter().map(|x| x["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"corner") && kinds.contains(&"side") && !kinds.contains(&"skew"), "{kinds:?}");
    ok(&h, "anim.tool.set", json!({"tool": "motion"}));
    assert!(furniture(&h, "cameraView")["handles"].as_array().unwrap().is_empty(), "the Motion tool shows no handles");
    ok(&h, "anim.tool.set", json!({"tool": "record"}));
    let t = furniture(&h, "topView");
    let env = h.pointer(Origin::User, json!({"view": "topView", "events": drag_events(centre(&t), 30.0, 0.0)}));
    let e = env.error.unwrap();
    assert_eq!((e.code.as_str(), e.details["reason"].as_str()), ("arg.invalid", Some("orthographicView")));
}

/// Ruling F-102 item 2 (C62B-R1B-02; 05 lines 1045, 1047): the box shows a rotation handle (from this furniture, above
/// the top side), and a drag on it records rotation only: rotation keys from the start frame, no position or scale keys.
#[test]
fn the_rotation_handle_is_drawn_and_records_rotation_only() {
    let h = ready();
    let f = furniture(&h, "cameraView");
    let rotates: Vec<&Value> = f["handles"].as_array().unwrap().iter().filter(|x| x["kind"] == "rotate").collect();
    assert_eq!(rotates.len(), 1, "one rotation handle: {f}");
    let at = handle(&f, "rotate", 0);
    let b = &f["box"];
    let top = b[1].as_f64().unwrap().min(b[3].as_f64().unwrap());
    assert!(at.1 < top, "above the box: {at:?} against {b}");
    let channels = |h: &ExecutorHandle| -> Vec<(u64, Vec<String>)> {
        ok(h, "anim.key.list", json!({"nodeId": BOB}))["keys"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|k| k["frame"].as_f64().unwrap() >= 30.0)
            .map(|k| {
                let c = k["channels"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_owned()).collect();
                (k["frame"].as_f64().unwrap() as u64, c)
            })
            .collect()
    };
    let before = channels(&h);
    let cmd = released(&h, "cameraView", drag_events(at, 40.0, 30.0));
    assert_eq!((cmd["params"]["kind"].as_str(), cmd["params"]["handle"].as_str()), (Some("rotate"), Some("corner")));
    let after = channels(&h);
    let added: Vec<_> = after.iter().filter(|k| !before.contains(k)).collect();
    assert!(added.len() > 3, "keys on the recorded frames: {added:?}");
    assert!(added.iter().all(|(_, c)| c == &vec!["rotation".to_owned()]), "rotation keys only: {added:?}");
}

/// F-34: the dots of the last read are the frames the release keys; the agent's command on the sent samples keys the same.
#[test]
fn the_last_dots_are_the_committed_keys() {
    let h = ready();
    let f = furniture(&h, "cameraView");
    let c = centre(&f);
    let grab = h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap()["grabId"].as_u64().unwrap();
    let dots = h.record_dots(json!({"grabId": grab, "samples": view_samples(c, 60.0, -30.0)})).unwrap()["dots"].clone();
    let frames: Vec<u64> = dots.as_array().unwrap().iter().map(|d| d["frame"].as_u64().unwrap()).collect();
    assert_eq!(frames.first(), Some(&30));
    let env = h.pointer_in_window_grab(
        Origin::User,
        json!({"view": "cameraView", "events": drag_events(c, 60.0, -30.0)}),
        Some(grab),
    );
    assert!(env.is_ok(), "{env:?}");
    let sent = env.result.unwrap()["commands"].as_array().unwrap().last().cloned().unwrap();
    let keyed = |h: &ExecutorHandle| -> Vec<(u64, f64, f64)> {
        ok(h, "anim.path.get", json!({"nodeId": BOB}))["points"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|q| q["kind"] == "key" && q["frame"].as_f64().unwrap() >= 30.0)
            .map(|q| (q["frame"].as_f64().unwrap() as u64, q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap()))
            .collect()
    };
    let window = keyed(&h);
    assert_eq!(window.iter().map(|k| k.0).collect::<Vec<_>>(), frames, "one key per dot, at its frame");
    ok(&h, "edit.undo", json!({}));
    ok(&h, "anim.record.run", sent["params"].clone());
    assert_eq!(keyed(&h), window, "the agent's command keys what the window's release keyed");
}

#[test]
fn the_dots_read_refuses_other_presses() {
    let h = ready();
    ok(&h, "anim.tool.set", json!({"tool": "transform"}));
    let f = furniture(&h, "cameraView");
    let c = centre(&f);
    let grab = h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap()["grabId"].as_u64().unwrap();
    let e = h.record_dots(json!({"grabId": grab, "samples": [{"t": 0, "x": 0, "y": 0}]})).unwrap_err();
    assert_eq!(e.code, "arg.invalid");
}

/// Ruling F-99 item 8: the dots read takes at most `anim.record.run`'s own ceiling of samples (100,000); one more is
/// refused before any work, and the ceiling itself is read.
#[test]
fn the_dots_read_has_the_recordings_ceiling() {
    let h = ready();
    ok(&h, "anim.tool.set", json!({"tool": "record"}));
    let f = furniture(&h, "cameraView");
    let c = centre(&f);
    let grab = h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap()["grabId"].as_u64().unwrap();
    let many = |n: usize| -> Vec<serde_json::Value> {
        (0..n).map(|i| json!({"t": i as f64 * 0.00001, "x": c.0, "y": c.1})).collect()
    };
    assert!(h.record_dots(json!({"grabId": grab, "samples": many(100_000)})).is_ok());
    let e = h.record_dots(json!({"grabId": grab, "samples": many(100_001)})).unwrap_err();
    assert_eq!(e.code, "arg.invalid");
    assert!(e.message.contains("100000"), "{}", e.message);
}

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test")]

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

// Brief unknownGrab ruling and 05:400.
#[test]
fn a_release_of_an_unknown_grab_is_refused() {
    let h = ready("transform");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    let b = bbox(&furniture(&h, "cameraView"));
    let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let release = |grab: u64| {
        h.pointer_in_window_grab(
            Origin::User,
            json!({"view": "cameraView", "events": events(&[c, (c.0 + 40.0, c.1)], &[])}),
            Some(grab),
        )
    };
    let unknown = |env: &tt_executor::Envelope, grab: u64| {
        let e = env.error.as_ref().unwrap_or_else(|| panic!("refused: {env:?}"));
        assert_eq!((e.code.as_str(), e.details["reason"].as_str()), ("gesture.targetChanged", Some("unknownGrab")));
        assert_eq!(e.details["grabId"], json!(grab));
    };
    let (before, steps) = (get(&h, BOB), ok(&h, "edit.history.get", json!({}))["entries"].clone());
    // Released after an abort (Escape, a lost capture).
    let g = h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap()["grabId"].as_u64().unwrap();
    h.scene_abort(g).unwrap();
    unknown(&release(g), g);
    // Ruling unknownGrab: refusal leaves document and history unchanged.
    assert_eq!(get(&h, BOB), before);
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"], steps);
    // Released after eight newer presses dropped it (the ninth-oldest).
    let first = h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap()["grabId"].as_u64().unwrap();
    for _ in 0..8 {
        h.scene_press(json!({"view": "cameraView", "x": c.0, "y": c.1})).unwrap();
    }
    unknown(&release(first), first);
    assert_eq!(get(&h, BOB), before, "nothing sent");
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"], steps, "no step");

    // 05:400: a normal release still commits exactly one step after refusals.
    let g = h.scene_press(json!({"view":"cameraView","x":c.0,"y":c.1})).unwrap()["grabId"].as_u64().unwrap();
    let out = release(g);
    assert!(out.is_ok(), "{out:?}");
    assert_eq!(
        ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(),
        steps.as_array().unwrap().len() + 1
    );
}

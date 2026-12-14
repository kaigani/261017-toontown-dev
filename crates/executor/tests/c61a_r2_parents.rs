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

// 05:347-351: each parent conversion follows visible axes; 05:400: one step.
#[test]
fn a_move_of_nodes_under_different_parents_moves_each_with_the_pointer() {
    for view in ["topView", "cameraView"] {
        let h = ready("transform");
        let peg = ok(&h, "element.create", json!({"type": "peg", "name": "Turned"}))["elementIds"][0].clone();
        ok(
            &h,
            "anim.transform.set",
            json!({"nodeIds": [peg], "target": "static", "rotation": 90, "position": {"x": 1.5, "z": 3}}),
        );
        let kid = ok(&h, "element.create", json!({"type": "drawing", "name": "Kid"}))["elementIds"][0].clone();
        ok(&h, "element.parent.set", json!({"elementIds": [kid], "parentId": peg}));
        ok(
            &h,
            "draw.stroke.add",
            json!({"elementId": kid, "frame": 1, "kind": "pencil", "createDrawing": true, "points": [{"x": -40, "y": -30}, {"x": 40, "y": 30}]}),
        );
        let bob = id(&h, BOB);
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bob, kid]}));
        let world = |h: &ExecutorHandle, n: &Value| {
            let w = ok(h, "anim.evaluate", json!({"nodeIds": [n], "frames": [1], "include": ["world"]}));
            let p = &w["frames"][0]["nodes"][0]["world"]["position"];
            [p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), p["z"].as_f64().unwrap()]
        };
        let project = |p: [f64; 3]| {
            let r = ok(
                &h,
                "anim.view.coords.get",
                json!({"viewId":view,"from":"scene","points":[{"x":p[0],"y":p[1],"z":p[2]}]}),
            );
            [r["points"][0]["x"].as_f64().unwrap(), r["points"][0]["y"].as_f64().unwrap()]
        };
        let before = [world(&h, &json!(bob)), world(&h, &kid)];
        let steps = ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
        let a = answer(&h, view);
        let ppf = if view == "topView" { a["ortho"]["pixelsPerField"].as_f64().unwrap() } else { 80.0 };
        let b = bbox(&a["staging"]["furniture"]);
        let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let cmds = gesture(&h, view, &[c, (c.0 + ppf / 2.0, c.1), (c.0 + ppf, c.1)], &[]);
        let _ = cmds;
        for (n, b) in [json!(bob), kid].iter().zip(before) {
            let a = world(&h, n);
            if view == "topView" {
                assert!(
                    (a[0] - b[0] - 1.0).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9 && (a[2] - b[2]).abs() < 1e-9,
                    "{n}: {b:?} -> {a:?}"
                );
            } else {
                let av = project(a);
                let bv = project(b);
                assert!((av[0] - bv[0] - ppf).abs() < 0.5 && (av[1] - bv[1]).abs() < 0.5, "{n}: {bv:?} -> {av:?}");
            }
        }
        assert_eq!(
            ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(),
            steps + 1,
            "one undo step"
        );
    }
}

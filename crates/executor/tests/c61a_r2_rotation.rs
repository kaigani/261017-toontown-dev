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

// 05:194-209,374: pivot centre, arms and quarter-turn invariant.
#[test]
fn the_rotation_centre_is_the_position_plus_the_pivot() {
    let h = ready("rotate");
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "Wide"}))["elementIds"][0].clone();
    let kids = ok(&h, "element.create", json!({"type": "drawing", "name": "Kid", "count": 2}))["elementIds"].clone();
    ok(&h, "element.parent.set", json!({"elementIds": kids, "parentId": peg}));
    // Content, so the peg has a box and the Rotate tool its furniture.
    for (i, k) in kids.as_array().unwrap().iter().enumerate() {
        let x = 40.0 * i as f64;
        ok(
            &h,
            "draw.stroke.add",
            json!({"elementId": k, "frame": 1, "kind": "pencil", "createDrawing": true, "points": [{"x": x - 30.0, "y": -20}, {"x": x + 30.0, "y": 20}]}),
        );
    }
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds": [peg], "target": "static", "scale": {"x": 2, "y": 1}, "pivot": {"x": 1, "y": 0}}),
    );
    ok(&h, "anim.node.options.set", json!({"nodeIds": [peg], "pivotAppliesTo": "rotation"}));
    ok(&h, "anim.display.arms.set", json!({"enabled": true}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [peg]}));
    let to_view = |p: [f64; 3]| {
        let r = ok(
            &h,
            "anim.view.coords.get",
            json!({"viewId": "cameraView", "points": [{"x": p[0], "y": p[1], "z": p[2]}], "from": "scene"}),
        );
        (r["points"][0]["x"].as_f64().unwrap(), r["points"][0]["y"].as_f64().unwrap())
    };
    let expected = to_view([1.0, 0.0, 0.0]);
    let wrong = to_view([2.0, 0.0, 0.0]);
    assert!((expected.0 - wrong.0).hypot(expected.1 - wrong.1) > 5.0, "the two candidates are apart on screen");
    let a = answer(&h, "cameraView");
    // The arm's origin (camera output pixels) through the answer's camera-to-view map.
    let m: Vec<f64> = a["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let from = &a["staging"]["arms"][0]["from"];
    let (ox, oy) = (from[0].as_f64().unwrap(), from[1].as_f64().unwrap());
    let arm = (m[0] * ox + m[2] * oy + m[4], m[1] * ox + m[3] * oy + m[5]);
    assert!(
        (arm.0 - expected.0).hypot(arm.1 - expected.1) < 1e-6,
        "arm origin {arm:?} vs world (1, 0) at {expected:?}"
    );
    let f = &a["staging"]["furniture"];
    let c = (f["circle"]["centre"][0].as_f64().unwrap(), f["circle"]["centre"][1].as_f64().unwrap());
    assert!((c.0 - expected.0).hypot(c.1 - expected.1) < 1e-6, "circle centre {c:?} vs {expected:?}");
    let r = f["circle"]["radius"].as_f64().unwrap();
    let evaluate = || ok(&h, "anim.evaluate", json!({"nodeIds":[peg],"frames":[1],"include":["world"]}));
    let before = evaluate();
    let turn = last(&gesture(&h, "cameraView", &[(c.0 + r, c.1), (c.0, c.1 - r)], &[]))["params"]["rotation"]
        .as_f64()
        .unwrap();
    assert!((turn - 90.0).abs() < 0.5, "a quarter turn about the centre commits 90: {turn}");

    // 05:194-209: S maps artwork point (0.5,0) to rotation pivot (1,0).
    // Applying the committed world matrices must leave this point fixed.
    let after = evaluate();
    let point = |v: &Value| {
        let m = &v["frames"][0]["nodes"][0]["world"]["matrix"];
        [m[0].as_f64().unwrap() * 0.5 + m[3].as_f64().unwrap(), m[4].as_f64().unwrap() * 0.5 + m[7].as_f64().unwrap()]
    };
    let p = point(&before);
    let q = point(&after);
    assert!((p[0] - q[0]).hypot(p[1] - q[1]) < 1e-9, "{p:?} -> {q:?}");
}

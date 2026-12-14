//! M6 C6.1a (builder): the three ways of D-32 / E-85 / E-87 for the scene tools in the three scene views (design note 2
//! §7, T7): (1) the window's path, a press recorded with `scene_press` and the gesture committed with
//! `pointer_in_window_grab`; (2) the headless replay of the same samples through the gesture kernel, **applied**, on a
//! fixture of its own; (3) the direct command the window's gesture sent, on a third fixture. The plans (commands and
//! parameters), the envelopes' outcome (status, changes, undo label, keyed channels) and the resulting states
//! (document and staging selection) are compared exactly. The window's own event path is C6.1b's (`scene gui`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";

fn canonical(h: &ExecutorHandle) -> Vec<String> {
    let d = h.snapshot().unwrap().unwrap();
    d.entry_keys()
        .into_iter()
        .map(|k| {
            let mut v = d.entry_raw_json(&k).unwrap();
            // Objects a row's setup creates (elements, drawings) carry the wall-clock time of their creation, which
            // differs by fixture.
            if let Some(o) = v.as_object_mut() {
                o.remove("createdAt");
            }
            tt_model::canonical::to_canonical_string(&v).unwrap()
        })
        .collect()
}

fn state(h: &ExecutorHandle) -> Value {
    json!({
        "doc": canonical(h),
        "selection": ok(h, "edit.selection.get", json!({"context": "staging"})),
        "frame": ok(h, "app.state.get", json!({}))["frame"],
    })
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

/// An envelope's outcome, compared across the ways (revision numbers and step ids may differ between fixtures).
fn outcome(c: &Value) -> Value {
    let e = &c["envelope"];
    json!({
        "command": c["commandId"],
        "params": c["params"],
        "status": e["status"],
        "changes": e["changes"],
        "label": e["undo"]["label"],
        "keyed": e["result"]["keyedChannels"],
        "error": e["error"]["code"],
    })
}

/// One row: a setup, a view, a tool, the samples (from a point the setup's answer gives).
struct Row {
    name: &'static str,
    view: &'static str,
    tool: &'static str,
    setup: fn(&ExecutorHandle),
    points: fn(&ExecutorHandle, &str) -> Vec<(f64, f64)>,
    mods: &'static [&'static str],
}

fn fresh(row: &Row) -> ExecutorHandle {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 4}));
    ok(&h, "anim.tool.set", json!({"tool": row.tool}));
    (row.setup)(&h);
    h
}

fn furniture(h: &ExecutorHandle, view: &str) -> Value {
    serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap()["staging"]["furniture"].clone()
}

fn bbox(h: &ExecutorHandle, view: &str) -> [f64; 4] {
    let b = &furniture(h, view)["box"];
    [0, 1, 2, 3].map(|i| b[i].as_f64().unwrap())
}

fn select_bob(h: &ExecutorHandle) {
    ok(h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
}

fn select_peg(h: &ExecutorHandle) {
    ok(h, "edit.selection.set", json!({"context": "staging", "ids": [PEG]}));
}

fn inside(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let b = bbox(h, view);
    let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    vec![c, (c.0 + 12.0, c.1 + 5.0), (c.0 + 31.0, c.1 + 9.0)]
}

fn corner(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let b = bbox(h, view);
    vec![(b[2], b[3]), (b[2] + 10.0, b[3] + 4.0), (b[2] + 23.0, b[3] + 17.0)]
}

fn top_side(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let b = bbox(h, view);
    let m = ((b[0] + b[2]) / 2.0, b[1]);
    vec![m, (m.0 + 9.0, m.1), (m.0 + 21.0, m.1)]
}

fn right_side(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let b = bbox(h, view);
    let m = (b[2], (b[1] + b[3]) / 2.0);
    vec![m, (m.0, m.1 - 8.0), (m.0, m.1 - 19.0)]
}

fn circle(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let f = furniture(h, view);
    let c = &f["circle"]["centre"];
    let (cx, cy) = (c[0].as_f64().unwrap(), c[1].as_f64().unwrap());
    let r = f["circle"]["radius"].as_f64().unwrap();
    vec![(cx + r, cy), (cx + r * 0.9, cy - r * 0.4), (cx + r * 0.3, cy - r)]
}

fn pivot(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let p = &furniture(h, view)["pivot"];
    let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
    vec![(x, y), (x + 7.0, y - 3.0), (x + 17.0, y - 11.0)]
}

fn content_click(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let bob = get(h, BOB)["id"].as_str().unwrap().to_owned();
    let s = serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap();
    if view == "cameraView" {
        let e = s["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == json!(bob)).cloned().unwrap();
        let m: Vec<f64> = e["matrix"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let v: Vec<f64> = s["camera"]["cameraToView"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        // Bob's drawing at (40, 30) du: inside his painted shape.
        let o = (m[0] * 40.0 + m[2] * 30.0 + m[4], m[1] * 40.0 + m[3] * 30.0 + m[5]);
        let q = (v[0] * o.0 + v[2] * o.1 + v[4], v[1] * o.0 + v[3] * o.1 + v[5]);
        return vec![q, q];
    }
    let seg = s["segments"].as_array().unwrap().iter().find(|g| g["elementId"] == json!(bob)).cloned().unwrap();
    let o = &seg["outline"];
    let q = ((o[0][0].as_f64().unwrap() + o[1][0].as_f64().unwrap()) / 2.0 + 3.0, o[0][1].as_f64().unwrap());
    vec![q, q]
}

fn marker(h: &ExecutorHandle, view: &str) -> Vec<(f64, f64)> {
    let bob = get(h, BOB)["id"].as_str().unwrap().to_owned();
    let s = serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap();
    let m = s["staging"]["markers"]
        .as_array()
        .unwrap()
        .iter()
        // A tick the 2-pixel rule keeps (ruling F-19 item 5), not the current frame's (4).
        .filter(|m| m["nodeId"] == json!(bob) && m["frame"] != 4)
        .max_by_key(|m| m["frame"].as_u64())
        .cloned()
        .unwrap();
    let (x, y) = (m["at"][0].as_f64().unwrap(), m["at"][1].as_f64().unwrap());
    let (x, y) = if view == "cameraView" {
        let v: Vec<f64> = s["camera"]["cameraToView"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        (v[0] * x + v[2] * y + v[4], v[1] * x + v[3] * y + v[5])
    } else {
        (x, y)
    };
    vec![(x, y), (x, y)]
}

/// C61A-R1S-02 (ruling F-19 item 2): Bob, and a drawing under a peg turned 90 degrees, deeper (Z = -3), both selected.
fn two_parents(h: &ExecutorHandle) {
    let peg = ok(h, "element.create", json!({"type": "peg", "name": "Turned"}))["elementIds"][0].clone();
    ok(
        h,
        "anim.transform.set",
        json!({"nodeIds": [peg], "target": "static", "rotation": 90, "position": {"x": 1.5, "y": 0.5, "z": -3}}),
    );
    let kid = ok(h, "element.create", json!({"type": "drawing", "name": "Kid"}))["elementIds"][0].clone();
    ok(h, "element.parent.set", json!({"elementIds": [kid], "parentId": peg}));
    ok(
        h,
        "draw.stroke.add",
        json!({"elementId": kid, "frame": 4, "kind": "pencil", "createDrawing": true, "points": [{"x": -40, "y": -30}, {"x": 40, "y": 30}]}),
    );
    let bob = get(h, BOB)["id"].clone();
    ok(h, "edit.selection.set", json!({"context": "staging", "ids": [bob, kid]}));
}

fn rows() -> Vec<Row> {
    let mut out = Vec::new();
    for view in ["cameraView", "topView", "sideView"] {
        out.push(Row { name: "select move", view, tool: "select", setup: select_bob, points: inside, mods: &[] });
        out.push(Row { name: "transform move", view, tool: "transform", setup: select_bob, points: inside, mods: &[] });
        out.push(Row { name: "rotate move", view, tool: "rotate", setup: select_bob, points: inside, mods: &[] });
        out.push(Row { name: "peg move", view, tool: "transform", setup: select_peg, points: inside, mods: &[] });
        out.push(Row { name: "click", view, tool: "select", setup: |_| {}, points: content_click, mods: &[] });
        out.push(Row { name: "marker", view, tool: "transform", setup: select_bob, points: marker, mods: &[] });
    }
    for view in ["cameraView", "topView"] {
        out.push(Row { name: "two-parent move", view, tool: "select", setup: two_parents, points: inside, mods: &[] });
        out.push(Row {
            name: "two-parent keyed move",
            view,
            tool: "transform",
            setup: two_parents,
            points: inside,
            mods: &[],
        });
    }
    let cam = "cameraView";
    out.push(Row { name: "corner scale", view: cam, tool: "scale", setup: select_bob, points: corner, mods: &[] });
    out.push(Row {
        name: "constrained scale",
        view: cam,
        tool: "transform",
        setup: select_bob,
        points: corner,
        mods: &["shift"],
    });
    out.push(Row { name: "skew top side", view: cam, tool: "skew", setup: select_bob, points: top_side, mods: &[] });
    out.push(Row { name: "vertical shear", view: cam, tool: "skew", setup: select_bob, points: right_side, mods: &[] });
    out.push(Row { name: "rotate circle", view: cam, tool: "rotate", setup: select_bob, points: circle, mods: &[] });
    out.push(Row {
        name: "rotate snap",
        view: cam,
        tool: "rotate",
        setup: select_bob,
        points: circle,
        mods: &["shift"],
    });
    out.push(Row { name: "rotate pivot", view: cam, tool: "rotate", setup: select_bob, points: pivot, mods: &[] });
    out.push(Row { name: "scale pivot", view: cam, tool: "scale", setup: select_bob, points: pivot, mods: &[] });
    out.push(Row {
        name: "transform pivot",
        view: cam,
        tool: "transform",
        setup: select_bob,
        points: pivot,
        mods: &[],
    });
    out.push(Row {
        name: "temporary skew",
        view: cam,
        tool: "transform",
        setup: select_bob,
        points: top_side,
        mods: &["alt"],
    });
    out
}

#[test]
fn every_scene_tool_row_agrees_three_ways_with_the_replay_applied() {
    let mut checked = 0;
    for row in rows() {
        let what = format!("{} ({})", row.name, row.view);
        // (1) The window: the press recorded at the press, the release committing the samples.
        let a = fresh(&row);
        let pts = (row.points)(&a, row.view);
        let press =
            a.scene_press(json!({"view": row.view, "x": pts[0].0, "y": pts[0].1, "modifiers": row.mods})).unwrap();
        let env = a.pointer_in_window_grab(
            Origin::User,
            json!({"view": row.view, "events": events(&pts, row.mods)}),
            press["grabId"].as_u64(),
        );
        assert!(env.is_ok(), "{what}: the window's commit: {env:?}");
        let window: Vec<Value> = env.result.unwrap()["commands"].as_array().unwrap().clone();
        assert!(!window.is_empty(), "{what}: the window's gesture sent a command");
        // (2) The headless replay of the same samples, applied, on a fixture of its own.
        let b = fresh(&row);
        let env = b.pointer(Origin::User, json!({"view": row.view, "events": events(&pts, row.mods)}));
        assert!(env.is_ok(), "{what}: the replay: {env:?}");
        let replay: Vec<Value> = env.result.unwrap()["commands"].as_array().unwrap().clone();
        assert_eq!(
            window.iter().map(outcome).collect::<Vec<_>>(),
            replay.iter().map(outcome).collect::<Vec<_>>(),
            "{what}: the window and the applied replay"
        );
        // (3) The direct command on a third fixture.
        let c = fresh(&row);
        // A click's selection is several commands and no undo step (F-138 item 2: the staging selection, the Timeline's
        // rows, the current element): replayed one by one below.
        if window.len() > 1 && window[0]["envelope"]["undo"].is_object() {
            // Several commands are one undo step (a move of nodes under different parents, C61A-R1S-02): their direct
            // equivalent is one atomic batch, and the gesture's commands answer with that one step.
            let steps: Vec<Value> =
                window.iter().map(|w| json!({"id": w["commandId"], "params": w["params"]})).collect();
            let env =
                batch(&c, json!({"label": window[0]["envelope"]["undo"]["label"], "steps": steps, "atomic": true}));
            assert!(env.is_ok(), "{what}: the direct batch: {env:?}");
            let step = &window[0]["envelope"]["undo"]["stepId"];
            assert!(window.iter().all(|w| &w["envelope"]["undo"]["stepId"] == step), "{what}: one undo step");
        } else {
            for cmd in &window {
                ok(&c, cmd["commandId"].as_str().unwrap(), cmd["params"].clone());
            }
        }
        let (sa, sb, sc) = (state(&a), state(&b), state(&c));
        assert_eq!(sa, sb, "{what}: the window's and the replay's states");
        assert_eq!(sa, sc, "{what}: the window's and the direct command's states");
        checked += 1;
    }
    assert_eq!(checked, rows().len());
}

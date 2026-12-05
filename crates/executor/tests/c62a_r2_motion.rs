//! M6 C6.2a (builder), design note 6 2: the Motion tool in the scene views (05 5.6; rulings F-60, F-62): each gesture
//! row's command and its effect on the document, the pick order (a point of the selected node, its current-frame
//! indicator, the path between points), the temporary Select, locked nodes, and the press's grab for the window.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]
#![allow(dead_code, unused_imports, reason = "review: helpers copied whole from the builder's test (F-71's lint-only rule)")]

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


// Spec 05:451,684,710: insertion is geometric even without temporal travel.
#[test]
fn camera_constant_and_fast_click_locations() {
 for (end, constant) in [(24, true), (2, false)] {
  let h=ready(30);
  let peg=ok(&h,"element.create",json!({"type":"peg","name":"ReviewPath"}))["elementIds"][0].as_str().unwrap().to_owned();
  let mut first=Value::Null;
  for (frame,x) in [(1,-10.0),(end,10.0)] {
   let r=ok(&h,"anim.path.point.add",json!({"nodeId":peg,"kind":"key","frame":frame,"position":{"x":x,"y":0,"z":0}}));
   if frame==1 {first=r;}
  }
  if constant {
   let pts=ok(&h,"anim.path.get",json!({"nodeId":peg}));
   let pid=pts["points"][0]["id"].clone();
   ok(&h,"anim.path.point.set",json!({"pointIds":[pid],"constantSegment":true}));
  }
  let _=first;
  ok(&h,"edit.selection.set",json!({"context":"staging","ids":[peg]}));
  ok(&h,"anim.node.pathDisplay.set",json!({"nodeIds":[peg],"visible":true}));
  let r=ok(&h,"anim.view.coords.get",json!({"viewId":"cameraView","points":[{"x":0,"y":0,"z":0}],"from":"scene"}));
  let at=(r["points"][0]["x"].as_f64().unwrap(),r["points"][0]["y"].as_f64().unwrap());
  let cmd=gesture(&h,"cameraView",&[at,at],&[]);
  assert_eq!(cmd["commandId"],"anim.path.point.add","{cmd}");
  let pts=ok(&h,"anim.path.get",json!({"nodeId":peg}));
  let c=pts["points"].as_array().unwrap().iter().find(|p|p["kind"]=="control").unwrap();
  assert!(c["x"].as_f64().unwrap().abs()<0.1,"{c}");
  assert_eq!(pts["points"].as_array().unwrap().len(),3);
 }
}

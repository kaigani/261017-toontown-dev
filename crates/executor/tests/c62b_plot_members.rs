//! M6 C6.2b fix round: the function plot answer's members the window needs, in one answer (one state):
//! - F-99 item 4: `staticOffset`, the static offset this answer's values carry (05 line 836: "Path projections plot the
//!   effective position (static offset + animated); edits subtract the static offset"): a key's plotted value less it
//!   is the channel's own value; 0 for a 1-D channel.
//! - F-99 item 7: each spline key's `leftOffset` / `rightOffset` (05 lines 769-770: the handles' angle and length are
//!   shown from them; agents use the offset form {dt, dv}): equal to `anim.function.get`'s handles.
//! - F-99 item 7 (pan): a value window `values: [lo, hi]` is the range the answer plots; a reversed one is refused.
//! - F-99 items 3 and 7: each control point says whether it is selected.
//! - F-85 (c): a plain read (no preview) is read outside the staged run; its answer equals the committed state's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn plot(h: &ExecutorHandle, req: Value) -> Value {
    h.function_plot(req).unwrap()
}

#[test]
fn a_path_projections_static_offset_is_in_its_answer() {
    let h = fixture();
    let bob = get(&h, BOB)["id"].as_str().unwrap().to_owned();
    ok(&h, "anim.transform.set", json!({"nodeIds": [bob], "target": "static", "position": {"x": 2.5, "y": 0, "z": 0}}));
    let p = plot(&h, json!({"nodeId": bob, "channel": "position", "projection": "x", "width": 300, "height": 120}));
    let off = p["staticOffset"].as_f64().unwrap();
    assert!((off - 2.5).abs() < 1e-9, "{off}");
    let own = ok(&h, "anim.function.get", json!({"nodeId": bob, "channel": "position.x"}))["keys"].clone();
    for k in p["keys"].as_array().unwrap() {
        let f = k["frame"].as_f64().unwrap();
        let o = own.as_array().unwrap().iter().find(|q| q["frame"].as_f64() == Some(f)).unwrap();
        assert!((k["value"].as_f64().unwrap() - off - o["value"].as_f64().unwrap()).abs() < 1e-9, "frame {f}");
    }
    let r = plot(&h, json!({"nodeId": bob, "channel": "rotation", "width": 300, "height": 120}));
    assert_eq!(r["staticOffset"], json!(0.0), "a 1-D channel carries no offset");
}

/// The selected key's handle offsets are in the answer (the values panel's angle and length); the other keys carry
/// none (the fix round's measurement: a 1,000-key channel's offsets were about a fifth of the answer).
#[test]
fn a_spline_keys_handle_offsets_are_in_its_answer() {
    let h = fixture();
    ok(&h, "anim.function.curveType.set", json!({"nodeId": BOB, "channel": "rotation", "curveType": "spline"}));
    let own = ok(&h, "anim.function.get", json!({"nodeId": BOB, "channel": "rotation"}))["keys"].clone();
    let first = own[0]["frame"].as_f64().unwrap();
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": first as u32}));
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": true}));
    ok(&h, "anim.functionEditor.syncFrame.set", json!({"enabled": false}));
    assert_eq!(ok(&h, "anim.functionEditor.get", json!({}))["selectedFrames"], json!([first]));
    let p = plot(&h, json!({"nodeId": BOB, "channel": "rotation", "width": 300, "height": 120}));
    let keys = p["keys"].as_array().unwrap();
    assert!(keys.len() > 1, "{keys:?}");
    for k in keys {
        let f = k["frame"].as_f64().unwrap();
        let o = own.as_array().unwrap().iter().find(|q| q["frame"].as_f64() == Some(f)).unwrap();
        for side in ["left", "right"] {
            if (f - first).abs() < 1e-6 {
                assert_eq!(k[format!("{side}Offset")], o[side], "the selected key at {f}, {side}");
            } else {
                assert!(k.get(format!("{side}Offset")).is_none(), "an unselected key at {f} carries no offset");
            }
        }
    }
}

#[test]
fn a_value_window_is_what_the_answer_plots() {
    let h = fixture();
    let req =
        |values: Value| json!({"nodeId": BOB, "channel": "rotation", "width": 200, "height": 100, "values": values});
    let p = plot(&h, req(json!([-10.0, 50.0])));
    assert_eq!(p["values"], json!([-10.0, 50.0]));
    // The ruler's ticks lie inside the window.
    for t in p["rulers"]["values"].as_array().unwrap() {
        let v = t["value"].as_f64().unwrap();
        assert!((-10.0..=50.0).contains(&v), "{v}");
    }
    assert_eq!(h.function_plot(req(json!([5.0, 5.0]))).unwrap_err().code, "arg.invalid");
}

#[test]
fn each_control_point_says_whether_it_is_selected() {
    let h = fixture();
    let p = plot(&h, json!({"nodeId": BOB, "channel": "position", "projection": "x", "width": 300, "height": 120}));
    let cps = p["controlPoints"].as_array().unwrap().clone();
    assert!(!cps.is_empty(), "the fixture's path has a control point");
    assert!(cps.iter().all(|c| c["selected"] == json!(false)));
    let id = cps[0]["id"].as_str().unwrap().to_owned();
    ok(&h, "anim.path.point.select", json!({"pointIds": [id.clone()], "moveCurrentFrame": false}));
    let p = plot(&h, json!({"nodeId": BOB, "channel": "position", "projection": "x", "width": 300, "height": 120}));
    let sel: Vec<&Value> =
        p["controlPoints"].as_array().unwrap().iter().filter(|c| c["selected"] == json!(true)).collect();
    assert_eq!(sel.len(), 1);
    assert_eq!(sel[0]["id"], json!(id));
}

#[test]
fn a_plain_read_is_the_committed_state() {
    let h = fixture();
    let req = json!({"nodeId": BOB, "channel": "rotation", "width": 240, "height": 90, "frames": [1, 30]});
    let before = plot(&h, req.clone());
    assert_eq!(plot(&h, req.clone()), before, "a plain read changes nothing");
    ok(&h, "anim.function.key.set", json!({"nodeId": BOB, "channel": "rotation", "frame": 12, "value": 20}));
    let after = plot(&h, req.clone());
    assert_ne!(after["curve"], before["curve"], "a plain read sees the commit");
    let previewed = plot(
        &h,
        json!({"nodeId": BOB, "channel": "rotation", "width": 240, "height": 90, "frames": [1, 30],
                                    "preview": {"frame": 12, "value": 20}}),
    );
    assert_eq!(previewed["curve"], after["curve"], "the staged preview of the same edit equals the plain read");
}

/// F-99 items 3 and 7 (05 lines 858-859: "control points are shown at their derived passage frames and only their value
/// is editable"): a preview naming a control point is that point moved along the projected axis (`anim.path.point.set`
/// as a dry run, the effective value less the static offset); it commits nothing, and the committed plot equals it.
#[test]
fn a_control_points_preview_is_its_committed_move() {
    let h = fixture();
    let bob = get(&h, BOB)["id"].as_str().unwrap().to_owned();
    ok(&h, "anim.transform.set", json!({"nodeIds": [bob], "target": "static", "position": {"x": 1.0, "y": 0, "z": 0}}));
    let req = |preview: Option<Value>| {
        let mut r = json!({"nodeId": bob, "channel": "position", "projection": "x", "width": 300, "height": 120, "frames": [1, 30], "values": [-20.0, 20.0]});
        if let Some(p) = preview {
            r["preview"] = p;
        }
        r
    };
    let before = plot(&h, req(None));
    let cp = before["controlPoints"][0].clone();
    let id = cp["id"].as_str().unwrap().to_owned();
    let history = ok(&h, "edit.history.get", json!({}))["entries"].clone();
    let previewed = plot(&h, req(Some(json!({"frame": cp["frame"], "value": 7.5, "pointId": id}))));
    assert_ne!(previewed["curve"], before["curve"], "the preview moves the point");
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"], history, "a preview commits nothing");
    // The effective 7.5 less the static offset 1: the point's own x 6.5.
    ok(&h, "anim.path.point.set", json!({"pointIds": [id], "x": 6.5}));
    let committed = plot(&h, req(None));
    assert_eq!(committed["curve"], previewed["curve"], "the committed plot is the preview's");
    // A point preview on a 1-D channel is refused.
    let e = h
        .function_plot(json!({"nodeId": bob, "channel": "rotation", "width": 100, "height": 50,
                              "preview": {"frame": 1, "value": 1, "pointId": "x"}}))
        .unwrap_err();
    assert_eq!(e.code, "arg.invalid");
}

/// Ruling F-104 item 1 (05 lines 829, 831: the pivot path's projection, "pivot X or Y"): a pivot projection plots the
/// effective pivot, the static pivot plus the animated one (05 §2.3), as a motion path projection plots the effective
/// position: its `staticOffset` is the static pivot's coordinate and the keys carry it.
#[test]
fn a_pivot_projection_plots_the_static_pivot_plus_the_animated_one() {
    let h = fixture();
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "PivotPeg"}))["elementIds"][0].clone();
    ok(&h, "anim.transform.set", json!({"nodeIds": [peg], "target": "static", "pivot": {"x": 1.5, "y": -0.5}}));
    for (f, v) in [(1, 0.0), (10, 2.0)] {
        ok(&h, "anim.function.key.add", json!({"nodeId": peg, "channel": "pivot.x", "frame": f, "value": v}));
        ok(&h, "anim.function.key.add", json!({"nodeId": peg, "channel": "pivot.y", "frame": f, "value": v}));
    }
    for (channel, off) in [("pivot.x", 1.5), ("pivot.y", -0.5)] {
        let p = plot(&h, json!({"nodeId": peg, "channel": channel, "width": 300, "height": 120}));
        assert_eq!(p["staticOffset"].as_f64(), Some(off), "{channel}: {p}");
        let values: Vec<f64> = p["keys"].as_array().unwrap().iter().map(|k| k["value"].as_f64().unwrap()).collect();
        assert_eq!(values, vec![off, 2.0 + off], "{channel}: the keys carry the offset");
    }
}

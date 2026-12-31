//! Work in the Camera view on an element the picture does not show itself: one that shapes a clip, and one whose Drop
//! Shadow hides its elements (design note `reviews/M7-design-effects-window.md` §7.5; ruling G-30 condition 7). It is
//! moved by its handles and drawn on as any element is; a click and a rubber band find what is seen (06 §6.8).

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::common::*;
use crate::support::*;

/// A drag in the Camera view from the middle of Top, both being in view pixels; answers its commands.
fn drag(h: &ExecutorHandle, from: (f64, f64), by: (f64, f64)) -> Vec<Value> {
    let m = ok(h, "draw.viewMapping.get", json!({ "view": "cameraView" }))["drawingToView"].clone();
    let at = (m[4].as_f64().unwrap() + from.0, m[5].as_f64().unwrap() + from.1);
    let ev: Vec<Value> = [("down", 0.0), ("move", 0.5), ("up", 1.0)]
        .iter()
        .map(|(t, k)| json!({ "type": t, "x": at.0 + by.0 * k, "y": at.1 + by.1 * k, "modifiers": [] }))
        .collect();
    let env = h.pointer(Origin::User, json!({ "view": "cameraView", "events": ev }));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().unwrap().clone()
}

fn top_unseen(ty: &str) -> ExecutorHandle {
    let h = squares();
    if ty == "mask" {
        let clip = over(&h, "clipping", "Window", &["Low"], json!({}));
        mask(&h, &clip, &["Top"]);
    } else {
        over(&h, "dropShadow", "Cast", &["Top"], json!({ "hideElements": true }));
    }
    ok(&h, "app.context.set", json!({ "elementId": el("Top"), "frame": 1 }));
    h
}

#[test]
fn an_element_the_picture_does_not_show_is_moved_and_drawn_on() {
    for ty in ["mask", "shadow"] {
        let h = top_unseen(ty);
        let top = ok(&h, "element.get", json!({ "elementId": el("Top") }))["id"].clone();
        ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [el("Top")] }));
        ok(&h, "anim.tool.set", json!({ "tool": "transform" }));
        let a = scene(&h);
        let (handles, own) = (&a["staging"]["furniture"]["box"], &a["overlays"]["selectionBoxes"][0]);
        assert!(handles.is_array(), "{ty}: the handles the view draws can be grabbed: {}", a["staging"]);
        assert!(own.is_array(), "{ty}: the selection's box");
        let moved = drag(&h, (0.0, 0.0), (30.0, -18.0));
        assert_eq!(moved[0]["commandId"], "anim.transform.set", "{ty}: {moved:?}");
        assert_eq!(moved[0]["params"]["nodeIds"], json!([top]), "{ty}");
        ok(&h, "tool.active.set", json!({ "toolId": "rectangle" }));
        let drawn = drag(&h, (0.0, 0.0), (12.0, 9.0));
        assert_eq!(drawn[0]["commandId"], "draw.rectangle.add", "{ty}: {drawn:?}");
    }
}

#[test]
fn neither_a_click_nor_a_rubber_band_finds_it() {
    for ty in ["mask", "shadow"] {
        let h = top_unseen(ty);
        let low = ok(&h, "element.get", json!({ "elementId": el("Low") }))["id"].clone();
        ok(&h, "anim.tool.set", json!({ "tool": "select" }));
        for (what, from, by) in [("a click", (0.0, 0.0), (0.0, 0.0)), ("a band", (-400.0, -260.0), (800.0, 520.0))] {
            ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [] }));
            drag(&h, from, by);
            let ids = ok(&h, "edit.selection.get", json!({ "context": "staging" }))["ids"].clone();
            assert_eq!(ids, json!([low]), "{ty}, {what}: the square the picture shows there, and not Top");
        }
    }
}

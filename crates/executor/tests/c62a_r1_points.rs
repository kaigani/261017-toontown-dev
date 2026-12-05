#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
const NODE: &str = "scene:\"Intro\"/element:\"Bob\"";
#[test]
fn next_prev_with_both_frame_flags() {
    let h = fixture();
    let pts = ok(&h, "anim.path.get", json!({"nodeId":NODE}))["points"].as_array().unwrap().clone();
    // 05:716-717 and 1254: adjacency and optional frame movement.
    for flag in [true, false] {
        for (relation, indices) in [
            ("next", (0..pts.len() - 1).map(|i| (i, i + 1)).collect::<Vec<_>>()),
            ("prev", (1..pts.len()).rev().map(|i| (i, i - 1)).collect()),
        ] {
            for (from, to) in indices {
                ok(&h, "app.context.set", json!({"frame":5}));
                let r = ok(
                    &h,
                    "anim.path.point.select",
                    json!({"pointIds":[pts[from]["id"]],"relation":relation,"moveCurrentFrame":flag}),
                );
                assert_eq!(r["pointIds"], json!([pts[to]["id"]]));
                assert_eq!(ok(&h, "edit.selection.get", json!({"context":"functionEditor"}))["ids"], r["pointIds"]);
                let expected = if flag && pts[to]["kind"] == "key" { pts[to]["frame"].as_f64().unwrap() } else { 5.0 };
                assert_eq!(ok(&h, "app.state.get", json!({}))["frame"].as_f64(), Some(expected));
            }
        }
    }
}
fn property_names(v: &Value) -> Vec<String> {
    let mut names = v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_owned()).collect::<Vec<_>>();
    names.sort();
    names
}
#[test]
fn all_properties_control_source_and_scaling_only_target() {
    let h = fixture();
    let pts = ok(&h, "anim.path.get", json!({"nodeId":NODE}))["points"].as_array().unwrap().clone();
    let control = pts.iter().find(|p| p["kind"] == "control").unwrap();
    let key = pts.last().unwrap();
    ok(&h, "anim.point.copy", json!({"pointId":control["id"]}));
    let r = ok(&h, "anim.point.paste", json!({"targetPointIds":[pts[0]["id"]]}));
    // 05:1094-1104: control points supply only position and TCB; unavailable properties reported.
    assert_eq!(property_names(&r["applied"]), vec!["bias", "continuity", "tension", "x", "y", "z"]);
    let mut skipped: Vec<&str> =
        r["skipped"].as_array().unwrap().iter().map(|s| s["property"].as_str().unwrap()).collect();
    skipped.sort();
    assert_eq!(skipped, vec!["rotation", "rotationPivot", "scalePivot", "scaleX", "scaleY"]);
    ok(&h, "anim.point.copy", json!({"pointId":key["id"]}));
    let peg = "scene:\"Intro\"/element:\"Bob-P\"";
    ok(&h, "anim.key.add", json!({"nodeIds":[peg],"frame":1,"channels":["position"]}));
    let target = ok(&h, "anim.path.get", json!({"nodeId":peg}))["points"][0]["id"].clone();
    ok(&h, "doc.object.patch", json!({"targets":[peg],"props":{"transform":{"applyPivotTo":"scaling"}}}));
    let r = ok(&h, "anim.point.paste", json!({"targetPointIds":[target]}));
    assert_eq!(
        property_names(&r["applied"]),
        vec!["bias", "continuity", "rotation", "scalePivot", "scaleX", "scaleY", "tension", "x", "y", "z"]
    );
    assert_eq!(r["skipped"].as_array().unwrap().len(), 1);
    assert_eq!(r["skipped"][0]["property"], "rotationPivot");
    // 05:1105: channel clipboard does not fit a motion point.
    ok(&h, "anim.channel.copy", json!({"nodeId":NODE,"channels":["rotation"]}));
    assert_eq!(err(&h, "anim.point.paste", json!({"targetPointIds":[target]})).code, "anim.pasteIncompatible");
}

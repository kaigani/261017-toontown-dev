//! M6 C6.1c step (b) (design note M6-design-staging-window §8.4; docs/canvas-format.md §13, form 1.4): the scene answer
//! cut down to what changed. Every whole staging path and the segments carry a stamp; a part the window holds under the
//! same stamp is sent as kept; a part whose content changed is sent whole with its new stamp.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_executor::canvas::cut_answer;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn answer(h: &ExecutorHandle, known: Option<&Value>) -> Value {
    let mut v = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
    cut_answer(&mut v, known);
    v
}

fn ready() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId": BOB, "frame": 1}));
    ok(&h, "anim.display.allPegs.set", json!({"enabled": true}));
    ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [BOB], "visible": true}));
    h
}

/// The stamps an answer gives, as a `known` request names them.
fn known_of(v: &Value) -> Value {
    let paths: serde_json::Map<String, Value> = v["staging"]["paths"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["nodeId"].as_str().unwrap().to_owned(), p["stamp"].clone()))
        .collect();
    json!({"paths": paths, "segments": v["segmentsStamp"]})
}

fn is_stamp(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

#[test]
fn every_whole_part_carries_a_stamp_and_the_form_is_1_4() {
    let h = ready();
    let v = answer(&h, None);
    assert_eq!(v["sceneForm"], "1.4");
    let paths = v["staging"]["paths"].as_array().unwrap();
    assert!(!paths.is_empty());
    assert!(paths.iter().all(|p| is_stamp(&p["stamp"]) && p["points"].is_array()), "{paths:?}");
    assert!(is_stamp(&v["segmentsStamp"]) && v["segments"].is_array());
    // The same content, the same stamps.
    assert_eq!(known_of(&answer(&h, None)), known_of(&v));
}

#[test]
fn held_parts_are_kept_and_a_changed_part_is_sent_whole() {
    let h = ready();
    let first = answer(&h, None);
    let known = known_of(&first);
    // Nothing changed: every path and the segments kept.
    let same = answer(&h, Some(&known));
    let kept = same["staging"]["paths"].as_array().unwrap();
    assert!(kept.iter().all(|p| p.get("kept").is_some() && p.get("points").is_none()), "{kept:?}");
    assert_eq!(same["segments"], json!({"kept": first["segmentsStamp"]}));
    // Smaller (on the sample scene a few paths; on the plan's 1.88 MB answer the paths are 86 %).
    assert!(serde_json::to_string(&same).unwrap().len() < serde_json::to_string(&first).unwrap().len());
    // Bob's last keyframe moved: his path is sent whole with a new stamp; the others stay kept.
    let bob = ok(&h, "element.get", json!({"elementId": BOB}))["id"].as_str().unwrap().to_owned();
    ok(&h, "anim.path.point.set", json!({"pointIds": [format!("{BOB}/channel:\"position\"/key:\"24\"")], "x": 6.0}));
    let next = answer(&h, Some(&known));
    for p in next["staging"]["paths"].as_array().unwrap() {
        if p["nodeId"] == json!(bob) {
            assert!(p["points"].is_array() && p["stamp"] != known["paths"][&bob], "Bob's path whole: {p}");
        } else {
            assert!(p.get("kept").is_some(), "{p}");
        }
    }
    // A stamp the window does not hold is never assumed: an empty `known` sends everything whole.
    let fresh = answer(&h, Some(&json!({})));
    assert!(fresh["staging"]["paths"].as_array().unwrap().iter().all(|p| p.get("points").is_some()));
}

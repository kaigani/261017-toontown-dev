//! M6 C6.1c step (b) (design note M6-design-staging-window §8.4; docs/canvas-format.md §13, form 1.4): the scene answer
//! cut down to what changed. Every whole staging path and the segments carry a stamp; a part the window holds under the
//! same stamp is sent as kept; a part whose content changed is sent whole with its new stamp.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_executor::canvas::{cut_answer, plane_answer};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

/// The window's answer as the host sends it: in plane units (form 1.5), then cut by the stamps the window holds.
fn answer(h: &ExecutorHandle, known: Option<&Value>) -> Value {
    let mut v = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
    plane_answer(&mut v);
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
    assert_eq!(
        v["sceneForm"], "1.12",
        "form 1.12 since M7 C7.3b (1.11 C7.2b, 1.10 M7 C7.1a, 1.9 C6.3b, 1.8 the C6.2b fix round, 1.7 the build sequence)"
    );
    let paths = v["staging"]["paths"].as_array().unwrap();
    assert!(!paths.is_empty());
    assert!(paths.iter().all(|p| is_stamp(&p["stamp"]) && p["points"].is_array()), "{paths:?}");
    assert!(is_stamp(&v["segmentsStamp"]) && v["segments"].is_array());
    // The same content, the same stamps.
    assert_eq!(known_of(&answer(&h, None)), known_of(&v));
}

/// §13.1's stamp: FNV-1a 64 over the part's JSON text, as the window would compute it from the text.
fn fnv_of_text(part: &Value) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in serde_json::to_string(part).unwrap().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[test]
fn a_stamp_is_fnv1a_over_the_parts_json_text() {
    let h = ready();
    let v = answer(&h, None);
    assert_eq!(v["segmentsStamp"].as_str().unwrap(), fnv_of_text(&v["segments"]));
    for p in v["staging"]["paths"].as_array().unwrap() {
        // The stamp is taken before it is added to the part.
        let mut part = p.clone();
        let stamp = part.as_object_mut().unwrap().remove("stamp").unwrap();
        assert_eq!(stamp.as_str().unwrap(), fnv_of_text(&part), "{}", p["nodeId"]);
    }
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

/// Form 1.5 (docs/canvas-format.md §14; C6.1c step (a)): the Top view's geometry in plane units, so a pan or a zoom
/// within the thinning bucket changes no part: every path and the segments are kept; past the bucket the paths are
/// thinned again.
#[test]
fn plane_units_keep_every_part_through_a_pan_and_a_zoom_within_the_bucket() {
    let h = ready();
    let first = answer(&h, None);
    assert!(first["ortho"]["thinnedAt"].as_f64().unwrap() > 0.0);
    // Bob's last keyframe is at scene X 4, Z 0: plane (4, 0) in the Top view.
    let bob = ok(&h, "element.get", json!({"elementId": BOB}))["id"].as_str().unwrap().to_owned();
    let path =
        first["staging"]["paths"].as_array().unwrap().iter().find(|p| p["nodeId"] == json!(bob)).unwrap().clone();
    let last =
        path["motionPoints"].as_array().unwrap().iter().find(|q| q["frame"] == json!(24.0)).unwrap()["at"].clone();
    assert!((last[0].as_f64().unwrap() - 4.0).abs() < 1e-6 && last[1].as_f64().unwrap().abs() < 1e-6, "{last}");
    let known = known_of(&first);
    ok(&h, "view.pan.set", json!({"viewId": "topView", "by": {"x": 37, "y": -11}}));
    let panned = answer(&h, Some(&known));
    assert!(
        panned["staging"]["paths"].as_array().unwrap().iter().all(|p| p.get("kept").is_some()),
        "a pan keeps the paths"
    );
    assert_eq!(panned["segments"], json!({"kept": first["segmentsStamp"]}), "and the segments");
    assert_ne!(panned["ortho"]["planeToView"], first["ortho"]["planeToView"], "the new mapping is sent");
    ok(&h, "view.zoom.set", json!({"viewId": "topView", "steps": 1}));
    let zoomed = answer(&h, Some(&known));
    assert_eq!(zoomed["ortho"]["thinnedAt"], first["ortho"]["thinnedAt"], "one step stays in the bucket");
    assert!(
        zoomed["staging"]["paths"].as_array().unwrap().iter().all(|p| p.get("kept").is_some()),
        "a zoom within the bucket keeps the paths"
    );
    for _ in 0..4 {
        ok(&h, "view.zoom.set", json!({"viewId": "topView", "steps": 1}));
    }
    let far = answer(&h, Some(&known));
    assert_ne!(far["ortho"]["thinnedAt"], first["ortho"]["thinnedAt"], "past the bucket");
    // Past the bucket the path is thinned again (F-78 item 3): sent whole, with another set of points than the first
    // answer's (in plane units both, so the same points would be the same values).
    let again = far["staging"]["paths"].as_array().unwrap().iter().find(|p| p["nodeId"] == json!(bob)).unwrap();
    assert!(again.get("kept").is_none(), "past the bucket the path is sent whole: {again}");
    assert_ne!(again["points"], path["points"], "past the bucket the thinning changes");
}

/// C61C-R1S-01 (ruling F-78 item 1): through a rotated Top view the furniture's four plane corners, mapped back by the
/// answer's own mapping, are the box the kernel hits (view pixels, axis-aligned), and the handles lie in it.
#[test]
fn the_furniture_through_a_rotated_view_is_the_box_the_kernel_hits() {
    for degrees in [45.0, 37.3] {
        let h = ready();
        ok(&h, "anim.tool.set", json!({"tool": "rotate"}));
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
        ok(&h, "view.rotation.set", json!({"viewId": "topView", "degrees": degrees}));
        let kernel = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
        let b: Vec<f64> =
            kernel["staging"]["furniture"]["box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let plane = answer(&h, None);
        let fu = &plane["staging"]["furniture"];
        assert!(fu.get("box").is_none(), "{degrees}: the plane answer sends corners, not a box: {fu}");
        // The window's corpus answer has the same members (desktop/src/canvas/testdata/scene/valid).
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../desktop/src/canvas/testdata/scene/valid/top-1.5-rotated.json");
        let corpus: Value = serde_json::from_str(&std::fs::read_to_string(corpus).unwrap()).unwrap();
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            keys(fu),
            keys(&corpus["scene"]["staging"]["furniture"]),
            "{degrees}: the corpus furniture's members"
        );
        let m: Vec<f64> =
            plane["ortho"]["planeToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert!(m[1].abs() > 1e-6, "{degrees}: the mapping is rotated: {m:?}");
        let view = |p: &Value| {
            let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
            (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
        };
        let corners: Vec<(f64, f64)> = fu["corners"].as_array().unwrap().iter().map(view).collect();
        let want = [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])];
        assert_eq!(corners.len(), 4);
        for (got, want) in corners.iter().zip(want) {
            // 1e-6 field of rounding through the mapping's scale.
            assert!((got.0 - want.0).abs() < 1e-2 && (got.1 - want.1).abs() < 1e-2, "{degrees}: {corners:?} vs {b:?}");
        }
        for hd in fu["handles"].as_array().unwrap() {
            let (x, y) = view(&hd["at"]);
            assert!(
                x >= b[0] - 1e-2 && x <= b[2] + 1e-2 && y >= b[1] - 1e-2 && y <= b[3] + 1e-2,
                "{degrees}: {hd} in {b:?}"
            );
        }
    }
}

/// F-75 (design note 4 §8.5): the scene asked right after a commit, as the window's commit trip asks it, is at the
/// commit's revision.
#[test]
fn the_scene_after_a_commit_is_at_the_commits_revision() {
    let h = ready();
    let env = h.invoke(tt_executor::Invocation::user(
        "anim.transform.set",
        json!({"nodeIds": [BOB], "target": "static", "position": {"x": 0.5}, "relative": true}),
    ));
    assert!(env.error.is_none(), "{:?}", env.error);
    let v = answer(&h, None);
    assert_eq!(v["documentRev"].as_u64(), env.document_rev, "{}", v["documentRev"]);
}

/// Ruling F-83 item 6, form 1.7 (`docs/canvas-format.md` §16): every scene answer the engine builds takes the next
/// build sequence number, for any view and by either handle method (the window's own request and the commit trip both
/// build through `canvas_scene_numbered`; the metrics build through `canvas_scene_timed`), so two answers of the same
/// `documentRev` are ordered by it. The `Scene` itself carries no number (whole answers still compare equal).
#[test]
fn every_scene_answer_takes_the_next_build_sequence_number() {
    let h = ready();
    let (s1, a) = h.canvas_scene_numbered("topView").unwrap();
    let (_, b) = h.canvas_scene_numbered("cameraView").unwrap();
    let (_, _, c) = h.canvas_scene_timed("topView").unwrap();
    let (s2, d) = h.canvas_scene_numbered("topView").unwrap();
    assert!(a < b && b < c && c < d, "{a} {b} {c} {d}");
    assert_eq!(s1, s2, "the same state, the same answer; only the number differs");
}

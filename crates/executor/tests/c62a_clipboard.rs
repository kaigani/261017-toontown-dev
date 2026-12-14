//! M6 C6.2a (builder), design note 8 (05 §15): the motion-point and channel clipboard. `anim.point.copy` stores the
//! point and a keyframe's values at its frame (read against `anim.function.sample`); `anim.point.paste` pastes all,
//! chosen properties, or the last choice, skipping what does not apply row by row; the generic Edit commands share the
//! clipboard, the paste and the remembered choice; `anim.channel.copy` / `.cut` / `.paste` on 1-D keys and on the
//! motion path (merge, replace, offsets, one-to-many, n-to-n); the refusals; one undo step each.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";

/// A keyframe of a node's motion path by its frame.
fn key(node: &str, frame: u32) -> String {
    format!("{node}/channel:\"position\"/key:\"{frame}\"")
}

/// The points of a node's motion path: (id, kind, frame, x, y, z, tension).
fn path(h: &ExecutorHandle, node: &str) -> Vec<(String, String, f64, f64, f64, f64, f64)> {
    ok(h, "anim.path.get", json!({ "nodeId": node }))["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_owned(),
                p["kind"].as_str().unwrap().to_owned(),
                p["frame"].as_f64().unwrap(),
                p["x"].as_f64().unwrap(),
                p["y"].as_f64().unwrap(),
                p["z"].as_f64().unwrap(),
                p["tension"].as_f64().unwrap(),
            )
        })
        .collect()
}

/// The keys of a 1-D channel: (scene frame, value).
fn keys(h: &ExecutorHandle, node: &str, channel: &str) -> Vec<(f64, f64)> {
    let f = run(h, "anim.function.get", json!({ "nodeId": node, "channel": channel }));
    let Some(r) = f.result else { return Vec::new() };
    r["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| (k["frame"].as_f64().unwrap(), k["value"].as_f64().unwrap()))
        .collect()
}

fn sample(h: &ExecutorHandle, node: &str, channel: &str, frame: u32) -> f64 {
    ok(h, "anim.function.sample", json!({ "nodeId": node, "channel": channel, "from": frame, "to": frame }))["samples"]
        [0]["value"]
        .as_f64()
        .unwrap()
}

fn clipboard(h: &ExecutorHandle) -> Value {
    ok(h, "edit.clipboard.get", json!({ "includeData": true }))
}

fn control_point(h: &ExecutorHandle, node: &str) -> String {
    path(h, node).into_iter().find(|p| p.1 == "control").unwrap().0
}

#[test]
fn copying_a_keyframe_stores_its_values_at_its_frame_and_a_control_point_none() {
    let h = fixture();
    let r = ok(&h, "anim.point.copy", json!({ "pointId": key(BOB, 24) }));
    assert_eq!(r["isKeyframe"], true);
    let item = clipboard(&h)["items"][0].clone();
    assert_eq!(item["point"]["frame"], 24);
    for (name, channel) in
        [("rotation", "rotation"), ("scaleX", "scale.x"), ("scaleY", "scale.y"), ("pivotX", "pivot.x")]
    {
        let expected = sample(&h, BOB, channel, 24);
        assert!((item["values"][name].as_f64().unwrap() - expected).abs() < 1e-9, "{name}: {item}");
    }
    // A control point copies its position and TCB only.
    let c = control_point(&h, BOB);
    let r = ok(&h, "anim.point.copy", json!({ "pointId": c }));
    assert_eq!(r["isKeyframe"], false);
    assert!(clipboard(&h)["items"][0].get("values").is_none());
    // The generic copy builds the same clipboard.
    ok(&h, "anim.point.copy", json!({ "pointId": key(BOB, 24) }));
    let typed = clipboard(&h);
    ok(&h, "edit.copy", json!({ "context": "functionEditor", "objectIds": [key(BOB, 24)] }));
    assert_eq!(clipboard(&h)["items"], typed["items"]);
}

#[test]
fn a_reference_that_names_no_point_is_not_found() {
    let h = fixture();
    let e = err(&h, "anim.point.copy", json!({ "pointId": key(BOB, 12) }));
    assert_eq!(e.code, "anim.notFound");
}

#[test]
fn paste_writes_every_property_and_paste_special_the_chosen_ones() {
    let h = fixture();
    ok(&h, "anim.point.copy", json!({ "pointId": key(BOB, 24) }));
    let rotation_24 = sample(&h, BOB, "rotation", 24);
    // Paste special: X only.
    let r = ok(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)], "properties": ["x"] }));
    assert_eq!(r, json!({ "applied": ["x"], "skipped": [] }));
    let p = path(&h, BOB);
    assert_eq!((p[0].3, p[0].4), (4.0, 0.0), "X pasted, Y kept: {p:?}");
    assert_eq!(sample(&h, BOB, "rotation", 1), 0.0, "rotation untouched");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(path(&h, BOB)[0].3, -4.0, "one undo step");
    // A plain paste: everything, the rotation key at the target's frame included.
    let r = ok(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)] }));
    assert_eq!(r["applied"].as_array().unwrap().len(), 11, "{r}");
    assert!((sample(&h, BOB, "rotation", 1) - rotation_24).abs() < 1e-9);
    assert_eq!(path(&h, BOB)[0].3, 4.0);
}

#[test]
fn unavailable_properties_are_skipped_row_by_row() {
    let h = fixture();
    // A control point source: rotation, scale and pivots skipped (copiedControlPoint).
    ok(&h, "anim.point.copy", json!({ "pointId": control_point(&h, BOB) }));
    let r = ok(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)] }));
    assert_eq!(r["applied"], json!(["x", "y", "z", "tension", "continuity", "bias"]));
    let reasons: Vec<&str> = r["skipped"].as_array().unwrap().iter().map(|s| s["reason"].as_str().unwrap()).collect();
    assert_eq!(reasons, vec!["copiedControlPoint"; 5], "{r}");
    // A keyframe onto a control point target: its keys need a frame (targetControlPoint).
    ok(&h, "anim.point.copy", json!({ "pointId": key(BOB, 24) }));
    let c = control_point(&h, BOB);
    let r = ok(&h, "anim.point.paste", json!({ "targetPointIds": [c.clone()], "properties": ["rotation", "y"] }));
    assert_eq!(r["applied"], json!(["y"]));
    assert_eq!(r["skipped"], json!([{ "property": "rotation", "reason": "targetControlPoint", "pointIds": [c] }]));
    // A peg whose pivot applies to rotation only: the scale pivot is skipped, the rotation pivot written.
    ok(&h, "anim.key.add", json!({ "nodeIds": [PEG], "frame": 1, "channels": ["position"] }));
    ok(&h, "doc.object.patch", json!({ "targets": [PEG], "props": { "transform": { "applyPivotTo": "rotation" } } }));
    let r = ok(
        &h,
        "anim.point.paste",
        json!({ "targetPointIds": [key(PEG, 1)], "properties": ["rotationPivot", "scalePivot"] }),
    );
    assert_eq!(r["applied"], json!(["rotationPivot"]));
    assert_eq!(r["skipped"][0]["reason"], "pivotNotForScaling");
    ok(&h, "doc.object.patch", json!({ "targets": [PEG], "props": { "transform": { "applyPivotTo": "scaling" } } }));
    let r = ok(
        &h,
        "anim.point.paste",
        json!({ "targetPointIds": [key(PEG, 1)], "properties": ["rotationPivot", "scalePivot"] }),
    );
    assert_eq!(
        (r["applied"].clone(), r["skipped"][0]["reason"].clone()),
        (json!(["scalePivot"]), json!("pivotNotForRotation"))
    );
    // A camera has neither scale nor pivot channels (targetChannel).
    let camera = ok(&h, "anim.camera.list", json!({}))["cameras"][0]["id"].as_str().unwrap().to_owned();
    ok(&h, "anim.key.add", json!({ "nodeIds": [camera.clone()], "frame": 1, "channels": ["position"] }));
    let r = ok(
        &h,
        "anim.point.paste",
        json!({ "targetPointIds": [path(&h, &camera)[0].0.clone()], "properties": ["rotation", "scaleX", "scalePivot"] }),
    );
    assert_eq!(r["applied"], json!(["rotation"]));
    let reasons: Vec<&str> = r["skipped"].as_array().unwrap().iter().map(|s| s["reason"].as_str().unwrap()).collect();
    assert_eq!(reasons, vec!["targetChannel", "targetChannel"], "{r}");
}

#[test]
fn paste_special_again_is_one_state_with_the_generic_paste_special() {
    let h = fixture();
    ok(&h, "anim.point.copy", json!({ "pointId": key(BOB, 24) }));
    let e = err(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)], "again": true }));
    assert_eq!(e.code, "edit.noPreviousPasteSpecial");
    let e = err(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)], "again": true, "properties": ["x"] }));
    assert_eq!(e.code, "arg.invalid");
    // The typed paste special's choice is the generic one's last.
    ok(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)], "properties": ["tension"] }));
    let pref = ok(&h, "prefs.get", json!({ "keys": ["edit.pasteSpecial.motionPoint"] }))["values"]
        ["edit.pasteSpecial.motionPoint"]
        .clone();
    assert_eq!((pref["tension"].clone(), pref["x"].clone()), (json!(true), json!(false)), "{pref}");
    let r = ok(
        &h,
        "edit.pasteSpecial",
        json!({ "context": "functionEditor", "destination": { "objectIds": [key(BOB, 1)] }, "useLast": true }),
    );
    assert!(r["warnings"].as_array().unwrap().is_empty(), "{r}");
    // And the generic one's is the typed again's.
    ok(
        &h,
        "edit.pasteSpecial",
        json!({ "context": "functionEditor", "destination": { "objectIds": [key(BOB, 1)] },
                "options": { "x": true, "y": false, "z": false, "tension": false, "continuity": false, "bias": false,
                             "angle": false, "rotationPivot": false, "scaleX": false, "scaleY": false, "scalePivot": false } }),
    );
    let r = ok(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)], "again": true }));
    assert_eq!(r["applied"], json!(["x"]));
}

#[test]
fn the_generic_and_typed_pastes_give_the_same_document() {
    let typed = fixture();
    ok(&typed, "anim.point.copy", json!({ "pointId": key(BOB, 24) }));
    ok(&typed, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)] }));
    let generic = fixture();
    ok(&generic, "edit.copy", json!({ "context": "functionEditor", "objectIds": [key(BOB, 24)] }));
    ok(&generic, "edit.paste", json!({ "context": "functionEditor", "destination": { "objectIds": [key(BOB, 1)] } }));
    let strip = |p: Vec<(String, String, f64, f64, f64, f64, f64)>| -> Vec<_> {
        p.into_iter()
            .map(|q| (q.1, q.2.to_bits(), q.3.to_bits(), q.4.to_bits(), q.5.to_bits(), q.6.to_bits()))
            .collect()
    };
    assert_eq!(strip(path(&typed, BOB)), strip(path(&generic, BOB)));
    for channel in ["rotation", "scale.x", "scale.y", "pivot.x", "pivot.y"] {
        assert_eq!(keys(&typed, BOB, channel), keys(&generic, BOB, channel), "{channel}");
    }
}

#[test]
fn point_paste_refusals() {
    let h = fixture();
    let e = err(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)] }));
    assert_eq!(e.code, "edit.clipboardEmpty");
    ok(&h, "cell.clipboard.set", json!({ "elementIds": [BOB], "from": 1, "to": 1 }));
    assert_eq!(err(&h, "anim.point.paste", json!({ "targetPointIds": [key(BOB, 1)] })).code, "anim.pasteIncompatible");
    ok(&h, "anim.point.copy", json!({ "pointId": key(BOB, 24) }));
    let e = err(&h, "anim.point.paste", json!({ "targetPointIds": [BOB] }));
    assert_eq!(e.code, "anim.pasteIncompatible", "a node is not a motion point");
    assert_eq!(err(&h, "anim.point.paste", json!({ "targetPointIds": [] })).code, "arg.invalid");
    // A crafted clipboard value outside its domain is refused when set.
    let mut clip = clipboard(&h);
    clip["items"][0]["values"]["scaleX"] = json!(0.0);
    assert_eq!(err(&h, "edit.clipboard.set", json!({ "content": clip })).code, "edit.clipboardInvalid");
}

#[test]
fn channel_copy_and_paste_of_one_d_keys_merge_and_replace() {
    let h = fixture();
    let r = ok(&h, "anim.channel.copy", json!({ "nodeId": BOB, "channels": ["rotation"], "from": 10, "to": 30 }));
    assert_eq!(r["keyCount"], 2, "the keys at 12 and 24");
    // Merge at 30: keys at 30 and 42 added, the earlier ones kept.
    let before = keys(&h, BOB, "rotation");
    let r = ok(&h, "anim.channel.paste", json!({ "nodeIds": [BOB], "frame": 30 }));
    assert_eq!(r["keyCount"], 2);
    let mut expected = before.clone();
    expected.extend([(30.0, 45.0), (42.0, -10.5)]);
    assert_eq!(keys(&h, BOB, "rotation"), expected);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(keys(&h, BOB, "rotation"), before, "one undo step");
    // Merge at 1: the key at 1 replaced (0 → 45), 13 added, 12 and 24 kept.
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [BOB], "frame": 1, "mode": "merge" }));
    assert_eq!(keys(&h, BOB, "rotation"), vec![(1.0, 45.0), (12.0, 45.0), (13.0, -10.5), (24.0, -10.5)]);
    ok(&h, "edit.undo", json!({}));
    // Replace at 1: the keys from 1 to 13 go first (the key at 12 too).
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [BOB], "frame": 1, "mode": "replace" }));
    assert_eq!(keys(&h, BOB, "rotation"), vec![(1.0, 45.0), (13.0, -10.5), (24.0, -10.5)]);
    // Past the node's range: refused.
    assert_eq!(err(&h, "anim.channel.paste", json!({ "nodeIds": [BOB], "frame": 40 })).code, "anim.frameInvalid");
    // A Timeline key copy pastes the same way.
    ok(
        &h,
        "edit.copy",
        json!({ "context": "functionEditor", "objectIds": [format!("{BOB}/channel:\"rotation\"/key:\"24\"")] }),
    );
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [BOB], "frame": 30 }));
    assert!(keys(&h, BOB, "rotation").contains(&(30.0, -10.5)));
}

#[test]
fn channel_cut_copies_then_removes_in_one_step_and_one_to_many_and_n_to_n_pastes() {
    let h = fixture();
    let before = keys(&h, BOB, "rotation");
    let r = ok(&h, "anim.channel.cut", json!({ "nodeIds": [BOB], "channels": ["rotation", "scale"] }));
    assert_eq!(r["keyCount"], 4, "three rotation keys, one scale.x key");
    assert!(keys(&h, BOB, "rotation").is_empty());
    assert_eq!(clipboard(&h)["itemCount"], 4);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(keys(&h, BOB, "rotation"), before);
    assert_eq!(clipboard(&h)["itemCount"], 4, "the clipboard keeps the cut keys");
    // One source onto two nodes.
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [PEG, BOB], "frame": 1, "channels": ["rotation"] }));
    assert_eq!(keys(&h, PEG, "rotation"), before);
    // Two sources need one or two targets.
    let h = fixture();
    ok(&h, "anim.key.add", json!({ "nodeIds": [PEG], "frame": 5, "channels": ["rotation"] }));
    ok(&h, "anim.channel.cut", json!({ "nodeIds": [BOB, PEG], "channels": ["rotation"] }));
    let camera = ok(&h, "anim.camera.list", json!({}))["cameras"][0]["id"].as_str().unwrap().to_owned();
    let e = err(&h, "anim.channel.paste", json!({ "nodeIds": [BOB, PEG, camera], "frame": 1 }));
    assert_eq!(e.code, "anim.pasteIncompatible");
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [PEG, BOB], "frame": 1 }));
    assert_eq!(keys(&h, PEG, "rotation").len(), 3, "Bob's keys onto the peg");
    assert_eq!(keys(&h, BOB, "rotation").len(), 1, "the peg's key onto Bob");
    // Nothing in the range: refused, the clipboard kept.
    let held = clipboard(&h);
    let e = err(&h, "anim.channel.copy", json!({ "nodeId": BOB, "channels": ["skew"] }));
    assert_eq!(e.code, "anim.notFound");
    assert_eq!(clipboard(&h), held);
    // A channel the target kind lacks: refused.
    ok(&h, "anim.channel.copy", json!({ "nodeId": BOB, "channels": ["scale"] }));
    let camera = ok(&h, "anim.camera.list", json!({}))["cameras"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(
        err(&h, "anim.channel.paste", json!({ "nodeIds": [camera], "frame": 1 })).code,
        "anim.pasteIncompatible"
    );
    assert_eq!(
        err(&h, "anim.channel.copy", json!({ "nodeId": BOB, "channels": ["position.x"] })).code,
        "anim.channelUnsupported"
    );
}

#[test]
fn the_motion_path_copies_with_its_control_points_and_pastes_merged_or_replaced() {
    let h = fixture();
    let r = ok(&h, "anim.channel.copy", json!({ "nodeId": BOB, "channels": ["position"] }));
    assert_eq!(r["keyCount"], 3, "two keyframes and the control point between them");
    // Onto the peg, which has no path: the same shape, moved to frame 10.
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [PEG], "frame": 10 }));
    let bob = path(&h, BOB);
    let peg = path(&h, PEG);
    assert_eq!(peg.iter().map(|p| p.1.as_str()).collect::<Vec<_>>(), vec!["key", "control", "key"]);
    assert_eq!((peg[0].2, peg[2].2), (10.0, 33.0));
    for (a, b) in bob.iter().zip(&peg) {
        assert_eq!((a.3, a.4, a.5, a.6), (b.3, b.4, b.5, b.6), "positions and tension");
    }
    ok(&h, "edit.undo", json!({}));
    // Merge onto Bob at frame 12: keyframes at 12 and 35 added; Bob's keyframe at 24 lies between them, so the copied
    // control point is not pasted (the segment is Bob's).
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [BOB], "frame": 12 }));
    let kinds: Vec<(String, f64)> = path(&h, BOB).into_iter().map(|p| (p.1, p.2)).collect();
    assert_eq!(kinds.iter().filter(|k| k.0 == "key").map(|k| k.1).collect::<Vec<_>>(), vec![1.0, 12.0, 24.0, 35.0]);
    assert_eq!(kinds.iter().filter(|k| k.0 == "control").count(), 1, "Bob's own control point only: {kinds:?}");
    ok(&h, "edit.undo", json!({}));
    // Replace at 12: Bob's keyframe at 24 goes (it is in the span), the copied control point goes between 12 and 35.
    ok(&h, "anim.channel.paste", json!({ "nodeIds": [BOB], "frame": 12, "mode": "replace" }));
    let kinds: Vec<(String, f64)> = path(&h, BOB).into_iter().map(|p| (p.1, p.2)).collect();
    assert_eq!(
        kinds.iter().filter(|k| k.0 == "key").map(|k| k.1).collect::<Vec<_>>(),
        vec![1.0, 12.0, 35.0],
        "{kinds:?}"
    );
    let p = path(&h, BOB);
    let i12 = p.iter().position(|q| q.1 == "key" && q.2 == 12.0).unwrap();
    assert_eq!(p[i12 + 1].1, "control", "the copied control point follows the pasted keyframe: {p:?}");
    // Cutting the whole path removes it in one step.
    let h = fixture();
    ok(&h, "anim.channel.cut", json!({ "nodeIds": [BOB], "channels": ["position"] }));
    assert!(path(&h, BOB).is_empty());
    ok(&h, "edit.undo", json!({}));
    assert_eq!(path(&h, BOB).len(), 3);
}

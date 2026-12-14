//! M6 C6.2b fix round 3 (builder), ruling F-108 item 1 (C62B-R3-01; design note 10 §3): the function editor's selected
//! frames are the frames of the selected keys on the shown channel after every way a key moves in time. They are derived
//! from the selection on every read; a key keeps its object id when it moves, so the selection names the moved key.
//!
//! After every step, the selection, `anim.functionEditor.get`'s `selectedFrames` and the plot's highlighted keys (its
//! keys whose id the selection names) must name the same keys. A table of the routes, then generated sequences.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

fn selection(h: &ExecutorHandle) -> Vec<String> {
    ok(h, "edit.selection.get", json!({"context": "functionEditor"}))["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

fn selected_frames(h: &ExecutorHandle) -> Vec<f64> {
    ok(h, "anim.functionEditor.get", json!({}))["selectedFrames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

/// The plot's keys: `(id, frame)`.
fn plot_keys(h: &ExecutorHandle) -> Vec<(String, f64)> {
    let p = h.function_plot(json!({"width": 300, "height": 100})).unwrap();
    p["keys"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|k| Some((k["id"].as_str()?.to_owned(), k["frame"].as_f64()?)))
        .collect()
}

/// The one-state check (F-108 item 1).
fn one_state(h: &ExecutorHandle, step: &str) {
    let sel = selection(h);
    let frames = selected_frames(h);
    let keys = plot_keys(h);
    let mut highlighted: Vec<f64> = keys.iter().filter(|(id, _)| sel.contains(id)).map(|(_, f)| *f).collect();
    highlighted.sort_by(f64::total_cmp);
    highlighted.dedup();
    if highlighted.is_empty() {
        // No key of the shown channel selected: at most the frame Sync chose, never a key's old frame.
        assert!(frames.len() <= 1, "{step}: {frames:?} with no key of the channel selected ({sel:?})");
        if let Some(f) = frames.first() {
            assert!(
                !keys.iter().any(|(_, k)| k == f) || ok(h, "anim.functionEditor.get", json!({}))["syncFrame"] == true,
                "{step}: the frame {f} of an unselected key without Sync"
            );
        }
    } else {
        assert_eq!(frames, highlighted, "{step}: selectedFrames against the selected keys' frames ({sel:?})");
    }
}

fn key_at(h: &ExecutorHandle, frame: f64) -> String {
    plot_keys(h).into_iter().find(|(_, f)| *f == frame).unwrap_or_else(|| panic!("no key at {frame}")).0
}

/// A peg with rotation keys at 1, 10 and 20 and a motion path with keyframes at 1, 10 and 20, the editor on rotation.
fn setup() -> (ExecutorHandle, Value) {
    let h = fixture();
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "P"}))["elementIds"][0].clone();
    for (f, v) in [(1, 0), (10, 30), (20, 5)] {
        ok(&h, "anim.function.key.add", json!({"nodeId": peg, "channel": "rotation", "frame": f, "value": v}));
    }
    ok(
        &h,
        "anim.path.set",
        json!({"nodeId": peg, "points": [
            {"kind": "key", "frame": 1, "x": 0, "y": 0, "z": 0},
            {"kind": "key", "frame": 10, "x": 1, "y": 0.5, "z": 0},
            {"kind": "key", "frame": 20, "x": 2, "y": 0, "z": 0}]}),
    );
    ok(&h, "anim.functionEditor.open", json!({"nodeId": peg, "channel": "rotation"}));
    (h, peg)
}

/// The routes of C62B-R3-01, each followed by undo and redo: the typed Frame and the timing drag (both
/// `anim.function.key.set {newFrame}`), the Timeline's or an agent's move (`anim.key.move`), and in projection X the typed
/// Frame of a keyframe and the motion point page's Frame (`anim.path.point.set {frame}`).
#[test]
fn every_route_that_moves_a_selected_key_keeps_the_editor_on_it() {
    let (h, peg) = setup();
    let k10 = key_at(&h, 10.0);
    ok(&h, "edit.selection.set", json!({"context": "functionEditor", "ids": [k10]}));
    one_state(&h, "selected at 10");
    assert_eq!(selected_frames(&h), vec![10.0]);
    // The typed Frame and the timing drag: 10 → 12 (the review's step 6), then undo and redo.
    ok(&h, "anim.function.key.set", json!({"nodeId": peg, "channel": "rotation", "frame": 10, "newFrame": 12}));
    one_state(&h, "typed Frame 12");
    assert_eq!(selected_frames(&h), vec![12.0], "the moved key stays selected, its frame the editor's");
    assert_eq!(selection(&h), vec![k10.clone()], "the same key object");
    ok(&h, "edit.undo", json!({}));
    one_state(&h, "undo");
    assert_eq!(selected_frames(&h), vec![10.0]);
    ok(&h, "edit.redo", json!({}));
    one_state(&h, "redo");
    assert_eq!(selected_frames(&h), vec![12.0]);
    // The timing drag of the review's step 15: 12 → 19.
    ok(&h, "anim.function.key.set", json!({"nodeId": peg, "channel": "rotation", "frame": 12, "newFrame": 19}));
    one_state(&h, "timing drag to 19");
    assert_eq!(selected_frames(&h), vec![19.0]);
    // The Timeline's or an agent's move of the keyframe: 19 → 15, undo, redo.
    ok(&h, "anim.key.move", json!({"nodeId": peg, "fromFrame": 19, "toFrame": 15, "channels": ["rotation"]}));
    one_state(&h, "anim.key.move to 15");
    assert_eq!(selected_frames(&h), vec![15.0]);
    ok(&h, "edit.undo", json!({}));
    one_state(&h, "undo the move");
    assert_eq!(selected_frames(&h), vec![19.0]);
    ok(&h, "edit.redo", json!({}));
    one_state(&h, "redo the move");
    assert_eq!(selected_frames(&h), vec![15.0]);
    // Projection X: the keyframe at 10 selected, its Frame typed 12 (the review's step 6), then the motion point page's
    // Frame 14, undo, redo.
    ok(&h, "anim.functionEditor.open", json!({"nodeId": peg, "channel": "position", "projection": "x"}));
    let p10 = key_at(&h, 10.0);
    ok(&h, "anim.path.point.select", json!({"pointIds": [p10], "moveCurrentFrame": false}));
    one_state(&h, "projection: keyframe at 10");
    assert_eq!(selected_frames(&h), vec![10.0]);
    ok(&h, "anim.function.key.set", json!({"nodeId": peg, "channel": "position.x", "frame": 10, "newFrame": 12}));
    one_state(&h, "projection: typed Frame 12");
    assert_eq!(selected_frames(&h), vec![12.0]);
    ok(&h, "anim.path.point.set", json!({"pointIds": [p10], "frame": 14}));
    one_state(&h, "the motion point page's Frame 14");
    assert_eq!(selected_frames(&h), vec![14.0]);
    ok(&h, "edit.undo", json!({}));
    one_state(&h, "undo the page's Frame");
    assert_eq!(selected_frames(&h), vec![12.0]);
    ok(&h, "edit.redo", json!({}));
    one_state(&h, "redo the page's Frame");
    assert_eq!(selected_frames(&h), vec![14.0]);
}

/// Generated sequences: moves by every route, undo, redo, Sync on and off, frame changes, channel changes and key
/// clicks, in a seeded order; the one-state check after every step.
#[test]
fn generated_sequences_keep_one_state() {
    for seed in [1u64, 7, 42] {
        let (h, peg) = setup();
        let mut x = seed;
        let mut next = |n: u64| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (x >> 33) % n
        };
        let mut log = Vec::new();
        for step in 0..120 {
            let keys = plot_keys(&h);
            let frames = selected_frames(&h);
            let sel_frame = frames.first().copied().unwrap_or(1.0);
            let shown = ok(&h, "anim.functionEditor.get", json!({}));
            let channel = if shown["channel"] == "position" {
                format!("position.{}", shown["projection"].as_str().unwrap())
            } else {
                shown["channel"].as_str().unwrap().to_owned()
            };
            let to = (next(30) + 1) as i64;
            // Undo can take the setup's own keys away: with none shown, redo (or change the frame).
            let choice = if keys.is_empty() { 4 } else { next(9) };
            let (what, cmd, params) = match choice {
                0 => {
                    let (id, _) = &keys[next(keys.len() as u64) as usize];
                    ("click a key", "edit.selection.set", json!({"context": "functionEditor", "ids": [id]}))
                }
                1 => (
                    "typed Frame",
                    "anim.function.key.set",
                    json!({"nodeId": peg, "channel": channel, "frame": sel_frame, "newFrame": to}),
                ),
                2 => {
                    let ch = if channel.starts_with("position") { "position" } else { channel.as_str() };
                    (
                        "anim.key.move",
                        "anim.key.move",
                        json!({"nodeId": peg, "fromFrame": sel_frame as i64, "toFrame": to, "channels": [ch]}),
                    )
                }
                3 => ("undo", "edit.undo", json!({})),
                4 => ("redo", "edit.redo", json!({})),
                5 => ("sync", "anim.functionEditor.syncFrame.set", json!({"enabled": next(2) == 0})),
                6 => ("frame", "timeline.currentFrame.set", json!({"frame": to})),
                7 => {
                    let open = match next(3) {
                        0 => json!({"nodeId": peg, "channel": "rotation"}),
                        1 => json!({"nodeId": peg, "channel": "position", "projection": "x"}),
                        _ => json!({"nodeId": peg, "channel": "position", "projection": "y"}),
                    };
                    ("channel", "anim.functionEditor.open", open)
                }
                _ => {
                    let sel = selection(&h);
                    if channel.starts_with("position") && !sel.is_empty() {
                        ("page Frame", "anim.path.point.set", json!({"pointIds": sel, "frame": to}))
                    } else {
                        ("click a key", "edit.selection.set", json!({"context": "functionEditor", "ids": [keys[0].0]}))
                    }
                }
            };
            // A refused move (an occupied frame, an end key, nothing to undo) leaves the state as it was: checked too.
            let refused = run(&h, cmd, params.clone()).error.map(|e| e.code);
            log.push(format!("{step} {what} {params} -> {refused:?}"));
            one_state(&h, &format!("seed {seed}, after:\n{}", log.join("\n")));
        }
    }
}

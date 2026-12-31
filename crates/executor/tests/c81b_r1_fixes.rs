//! M8 C8.1b round 1 fixes (rulings H-23, H-25).
//!
//! C81B-R1L-01 (P1): a click on a Timeline sound clip selects its element and its frames (design note 5 §3), and Delete
//! must then remove the placement (07 line 244), not the element. The press left the Camera view as the focused panel,
//! so the Delete key's `edit.delete` resolved to the staging context and deleted the selected element. The window now
//! reports the panel a press lands in (`pressedPanel`), which becomes the focused panel.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_executor::host::{KeyResolution, ShellReport};

const SOUND: &str = "scene:\"Intro\"/element:\"Dialogue\"";
const P1: &str = "scene:\"Intro\"/element:\"Dialogue\"/placement:#1";

/// What a click on the clip selects: its element (the row's click) and its frames (`sound.range.select whole`).
fn click_clip(h: &ExecutorHandle) {
    ok(h, "edit.selection.set", json!({ "context": "staging", "ids": [SOUND] }));
    ok(h, "sound.range.select", json!({ "placementId": P1, "mode": "whole", "frame": 1 }));
}

/// The window's sensor report of a press in `panel`.
fn pressed(h: &ExecutorHandle, panel: &str) {
    let report: ShellReport = serde_json::from_value(json!({ "pressedPanel": panel })).expect("pressedPanel is a fact");
    h.report_shell(report);
}

/// Runs what the Delete key runs, as the window's key dispatch resolves it.
fn delete_key(h: &ExecutorHandle) -> Value {
    match h.resolve_key("Delete").unwrap() {
        KeyResolution::Command { command_id, params, .. } => {
            assert_eq!(command_id, "edit.delete");
            ok(h, &command_id, params)
        }
        other => panic!("Delete resolves to {other:?}"),
    }
}

fn focused(h: &ExecutorHandle) -> Value {
    ok(h, "app.state.get", json!({}))["focusedPanel"].clone()
}

fn dialogue_exists(h: &ExecutorHandle) -> bool {
    run(h, "sound.placement.list", json!({ "elementId": SOUND })).error.is_none()
}

fn placements(h: &ExecutorHandle) -> usize {
    ok(h, "sound.placement.list", json!({ "elementId": SOUND }))["placements"].as_array().unwrap().len()
}

#[test]
fn delete_after_a_press_on_a_timeline_clip_removes_the_placement_not_the_element() {
    let h = fixture();
    // The Camera view is the focused panel, as after the project opened.
    ok(&h, "window.panel.set", json!({ "panelId": "cameraView", "focus": true }));
    pressed(&h, "timeline");
    assert_eq!(focused(&h), "timeline", "a press in the Timeline focuses it");
    click_clip(&h);
    let deleted = delete_key(&h);
    assert!(dialogue_exists(&h), "Delete kept the element: {deleted}");
    assert_eq!(placements(&h), 0, "Delete removed the placement");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(placements(&h), 1, "one undo step");
}

#[test]
fn a_press_in_a_view_takes_the_focus_back_and_a_hidden_or_unknown_panel_changes_nothing() {
    let h = fixture();
    pressed(&h, "timeline");
    pressed(&h, "cameraView");
    assert_eq!(focused(&h), "cameraView");
    // With the Camera view focused, Delete acts on the selected element (the staging context), as before.
    click_clip(&h);
    delete_key(&h);
    assert!(!dialogue_exists(&h), "Delete in the Camera view deletes the selected element");

    let h = fixture();
    pressed(&h, "xsheet");
    let before = focused(&h);
    ok(&h, "window.panel.set", json!({ "panelId": "functionEditor", "visible": false }));
    pressed(&h, "functionEditor");
    pressed(&h, "noSuchPanel");
    assert_eq!(focused(&h), before, "a hidden or unknown panel is not focused");
}

/// H-25's check: a clip drag in the Timeline is one undo step (design note 5 §3). The release sends one
/// `sound.placement.move` (`timing_gesture.rs`), and the Undo key, pressed with the Timeline focused, takes it back
/// whole.
#[test]
fn a_clip_drag_is_one_undo_step_and_the_undo_key_in_the_timeline_takes_it_back() {
    let h = fixture();
    let span = |h: &ExecutorHandle| {
        let p = ok(h, "sound.placement.get", json!({ "placementId": P1 }));
        (p["startFrame"].as_u64().unwrap(), p["stopFrame"].as_u64().unwrap())
    };
    let before = span(&h);
    pressed(&h, "timeline");
    click_clip(&h);
    let moved = ok(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": before.0 + 3 }));
    assert_eq!(span(&h), (before.0 + 3, before.1 + 3), "{moved}");
    let undo = if cfg!(target_os = "macos") { "Meta+Z" } else { "Ctrl+Z" };
    match h.resolve_key(undo).unwrap() {
        KeyResolution::Command { command_id, params, .. } => {
            assert_eq!(command_id, "edit.undo");
            ok(&h, &command_id, params);
        }
        other => panic!("{undo} resolves to {other:?}"),
    }
    assert_eq!(span(&h), before, "one undo step takes the whole drag back");
}

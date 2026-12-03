//! M6 C6.1b (builder), ruling F-44: the scene views' display options are one state. `anim.display.get` is agent-only
//! because the window reads the same state from the scene answer (its staging overlay's `display`, which the canvas
//! draws by: 05 §4, F-45 item 4) and from the availability marks (the display items' check marks, the kernel's
//! completion). Each option toggled by its command, both ways: the three readings agree after every change.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Map, Value, json};
use tt_executor::ExecutorHandle;

/// The eight display options of View › Staging Display (05 §4 lines 366-379), by their member in `anim.display.get`.
const OPTIONS: [&str; 8] =
    ["allPegs", "pivotPath", "pegGhosts", "arms", "frameMarkers", "envelopes", "smoothPaths", "antialiasToolOverlays"];

/// The menu item's check mark: the availability of its reference (`{}`, the kernel completes the next state).
fn mark(h: &ExecutorHandle, option: &str) -> Option<bool> {
    let a = h.availability(vec![(format!("anim.display.{option}.set"), Map::new())]).unwrap().remove(0);
    a.checked
}

/// The staging overlay's display options in the Camera view's scene answer.
fn answered(h: &ExecutorHandle) -> Value {
    let s = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    s["staging"]["display"].clone()
}

fn readings(h: &ExecutorHandle, option: &str) -> (Value, Value, Option<bool>) {
    let got = ok(h, "anim.display.get", json!({}));
    (got[option].clone(), answered(h)[option].clone(), mark(h, option))
}

#[test]
fn each_display_option_reads_the_same_by_query_answer_and_check_mark() {
    let h = fixture();
    // The scene tools' family, so the Camera view's answer carries the staging overlay.
    ok(&h, "anim.tool.set", json!({ "tool": "select" }));
    assert!(answered(&h).is_object(), "the Camera view's answer carries the overlay's display options");
    for option in OPTIONS {
        let start = ok(&h, "anim.display.get", json!({}))[option].as_bool().unwrap();
        for value in [!start, start] {
            ok(&h, &format!("anim.display.{option}.set"), json!({ "enabled": value }));
            let (query, answer, checked) = readings(&h, option);
            assert_eq!(query, json!(value), "{option}: anim.display.get after setting {value}");
            assert_eq!(answer, json!(value), "{option}: the scene answer's overlay after setting {value}");
            assert_eq!(checked, Some(value), "{option}: the menu item's check mark after setting {value}");
        }
    }
}

#[test]
fn the_check_mark_completes_the_toggle_the_answer_then_shows() {
    let h = fixture();
    ok(&h, "anim.tool.set", json!({ "tool": "select" }));
    for option in OPTIONS {
        let before = readings(&h, option);
        // The menu item's reference, completed by the kernel (the item sends no state of its own).
        let a = h.availability(vec![(format!("anim.display.{option}.set"), Map::new())]).unwrap().remove(0);
        ok(&h, &format!("anim.display.{option}.set"), a.params.clone());
        let after = readings(&h, option);
        assert_eq!(after.0, json!(!before.0.as_bool().unwrap()), "{option}: the item toggled the option");
        assert_eq!(after.1, after.0, "{option}: the answer follows");
        assert_eq!(after.2, after.0.as_bool(), "{option}: the mark follows");
    }
}

#[test]
fn anim_display_get_is_agent_only_with_its_reason() {
    let r = tt_executor::registry().unwrap();
    let c = r.get("anim.display.get").unwrap().command.unwrap();
    let why = c.decl.agent_only.unwrap_or_default();
    assert!(why.contains("scene answer") && why.contains("availability"), "{why}");
}

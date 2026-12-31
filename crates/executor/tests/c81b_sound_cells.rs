//! M8 C8.1b: a sound column's frames deleted through the window's path, the cell selection's `edit.delete`
//! (07 §7.2: "Delete empties the selected frames: a placement crossing the range is split around it"; design
//! note 5 §3: a click on a Timeline clip selects its frames, and Delete then removes it). The sample's `Dialogue` holds
//! one placement at frames 1-8.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const SOUND: &str = "scene:\"Intro\"/element:\"Dialogue\"";
const P1: &str = "scene:\"Intro\"/element:\"Dialogue\"/placement:#1";

fn spans(h: &ExecutorHandle) -> Vec<(u64, u64)> {
    let rows = ok(h, "timeline.rows.list", json!({}))["rows"].as_array().unwrap().clone();
    let row = rows.iter().find(|r| r["name"] == "Dialogue").unwrap().clone();
    row["clips"].as_array().unwrap().iter().map(|c| (c["from"].as_u64().unwrap(), c["to"].as_u64().unwrap())).collect()
}

fn xsheet() -> serde_json::Map<String, Value> {
    json!({ "context": "xsheet" }).as_object().cloned().unwrap()
}

fn selected(h: &ExecutorHandle, mode: &str, frame: u64) -> Value {
    ok(h, "sound.range.select", json!({ "placementId": P1, "mode": mode, "frame": frame }))
}

#[test]
fn delete_on_a_clips_frames_removes_the_placement_in_both_views() {
    for context in ["timeline", "xsheet"] {
        let h = fixture();
        selected(&h, "whole", 1);
        ok(&h, "edit.delete", json!({ "context": context }));
        assert_eq!(spans(&h), Vec::<(u64, u64)>::new(), "{context}");
        ok(&h, "edit.undo", json!({}));
        assert_eq!(spans(&h), vec![(1, 8)], "{context}: one undo step");
    }
}

#[test]
fn delete_on_part_of_a_clip_empties_those_frames_and_keeps_the_rest_in_place() {
    let h = fixture();
    // Frames 1-3 selected (from the start to frame 3): the placement keeps frames 4-8, where they were.
    selected(&h, "fromStart", 3);
    ok(&h, "edit.delete", json!({ "context": "xsheet" }));
    assert_eq!(spans(&h), vec![(4, 8)]);
}

#[test]
fn a_locked_sound_columns_frames_are_refused_by_the_precheck_and_the_handler() {
    let h = fixture();
    selected(&h, "whole", 1);
    ok(&h, "element.lock.set", json!({ "elementIds": [SOUND], "locked": true }));
    let facts = h.availability(vec![("edit.delete".into(), xsheet())]).unwrap();
    assert!(!facts[0].enabled, "{:?}", facts[0]);
    assert_eq!(err(&h, "edit.delete", json!({ "context": "xsheet" })).code, "element.locked");
    assert_eq!(spans(&h), vec![(1, 8)]);
}

#[test]
fn cut_and_copy_of_sound_frames_still_refuse_with_no_sound_clipboard() {
    // A known limit of M8 C8.1b (its handoff): Delete empties a sound column's frames; Cut and Copy have no sound
    // clipboard.
    let h = fixture();
    selected(&h, "whole", 1);
    for command in ["edit.cut", "edit.copy"] {
        let facts = h.availability(vec![(command.into(), xsheet())]).unwrap();
        assert!(!facts[0].enabled, "{command}: {:?}", facts[0]);
        assert_eq!(err(&h, command, json!({ "context": "xsheet" })).code, "edit.wrongElementType", "{command}");
    }
    assert_eq!(spans(&h), vec![(1, 8)]);
}

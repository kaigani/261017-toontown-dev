//! M6 C6.2b fix round (builder), ruling F-102 item 6 (C62B-R1B-06; 05 line 480): after Select Current Camera the
//! camera's row is the Timeline's selected row (what the Timeline draws: `cell.selection.get`'s selected rows, announced
//! by `cell.selection.changed`), not only the views' selection; an earlier cell selection gives way to the row, and the
//! camera is the current element (the Properties panel's Element page shows its fields).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::json;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

#[test]
fn select_current_camera_makes_the_cameras_row_the_timelines_selected_row() {
    let h = fixture();
    // A cell selection first: the camera's row replaces it.
    ok(&h, "cell.select", json!({"elementIds": [BOB], "from": 1, "to": 2}));
    ok(&h, "element.current.set", json!({"elementId": BOB}));
    let current = ok(&h, "anim.camera.current.get", json!({}))["cameraId"].clone();
    let ev = h.subscribe();
    ok(&h, "anim.camera.select", json!({}));
    let sel = ok(&h, "cell.selection.get", json!({}));
    assert_eq!(sel["rowsSelected"], 1, "{sel}");
    assert_eq!(sel["elementIds"], json!([current]), "{sel}");
    assert_eq!(sel["from"], 0, "no cells: {sel}");
    // The camera is the current element (as a click on its row name makes it), so its page is the Element page.
    assert_eq!(sel["currentElementId"], current, "{sel}");
    let names: Vec<String> = ev.try_iter().map(|e| e.name).collect();
    assert!(names.iter().any(|n| n == "cell.selection.changed"), "{names:?}");
}

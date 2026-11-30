//! M5 C5.2b, ruling E-54: `xsheet.exposures.set` is the agents' whole-window form of typing into cells (04 line 1175),
//! agent-only, and one state with the in-cell editor's `cell.label.set {createMissing}`: the same cells written either
//! way leave the same sheet and the same bank, each in one undo step. `element.drawing.create` is agent-only too (04
//! line 1161: the GUI creates drawings by drawing into a blank cell or typing a new name, never through it).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c13_support;
mod common;

use std::path::Path;

use c13_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

/// A project with a drawing element `Bob` exposing drawings 1 to 3 on frames 1 to 3; returns the handle, Bob and the
/// scene.
fn project(dir: &Path) -> (ExecutorHandle, String, String) {
    let h = spawn(&dir.join("user"));
    ok(&h, "project.create", json!({ "name": "Sheet" }));
    let bob = ok(&h, "element.create", json!({ "type": "drawing", "name": "Bob" }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    for i in 1..=3 {
        ok(
            &h,
            "element.drawing.create",
            json!({ "elementId": bob, "name": format!("{i}"), "exposeFrom": i, "exposeTo": i }),
        );
    }
    let scene = ok(&h, "app.state.get", json!({}))["scene"]["id"].as_str().unwrap().to_owned();
    (h, bob, scene)
}

/// Bob's runs on frames 1 to 6 by drawing name, and the bank's names, sorted.
fn state(h: &ExecutorHandle) -> (Vec<(String, u64, u64)>, Vec<String>) {
    let sheet = ok(h, "xsheet.exposures.get", json!({ "from": 1, "to": 6 }));
    let col = sheet["columns"].as_array().unwrap().iter().find(|c| c["name"] == "Bob").unwrap().clone();
    let runs = col["exposures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["drawing"].as_str().unwrap().to_owned(), r["from"].as_u64().unwrap(), r["to"].as_u64().unwrap()))
        .collect();
    let bob = col["elementId"].as_str().unwrap().to_owned();
    let bank = ok(h, "element.drawing.list", json!({ "elementId": bob }));
    let mut names: Vec<String> =
        bank["drawings"].as_array().unwrap().iter().map(|d: &Value| d["name"].as_str().unwrap().to_owned()).collect();
    names.sort();
    (runs, names)
}

#[test]
fn typing_a_new_name_into_a_cell_and_the_agents_whole_window_write_are_one_state() {
    let (da, db) = (tmp(), tmp());
    let (a, bob_a, _) = project(&da);
    let (b, bob_b, scene_b) = project(&db);
    let before = state(&a);
    assert_eq!(before, state(&b), "the two projects start equal");

    // The in-cell editor: frame 2 typed as a new name, `X` (E-54: one command, the drawing created with it).
    ok(
        &a,
        "cell.label.set",
        json!({ "elementIds": [bob_a], "from": 2, "to": 2, "drawing": "X", "createMissing": true }),
    );
    // The agents' form: Bob's frames 1 to 3 written whole, with frame 2 exposing a new drawing `X`.
    ok(
        &b,
        "xsheet.exposures.set",
        json!({
            "sceneId": scene_b,
            "columns": [{ "elementId": bob_b, "from": 1, "to": 3, "exposures": [
                { "drawing": "1", "from": 1, "to": 1 },
                { "drawing": "X", "from": 2, "to": 2 },
                { "drawing": "3", "from": 3, "to": 3 },
            ] }],
            "createMissingDrawings": true,
        }),
    );
    let after = state(&a);
    assert_eq!(after, state(&b), "the same cells and the same bank either way");
    assert_eq!(after.0, vec![("1".into(), 1, 1), ("X".into(), 2, 2), ("3".into(), 3, 3)]);
    assert!(after.1.contains(&"X".to_owned()), "the new drawing is in the bank: {:?}", after.1);
    assert_ne!(after, before);

    // Each is one undo step: one undo restores the sheet and the bank.
    ok(&a, "edit.undo", json!({}));
    ok(&b, "edit.undo", json!({}));
    assert_eq!(state(&a), before);
    assert_eq!(state(&b), before);
}

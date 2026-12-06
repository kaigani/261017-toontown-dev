//! M6 C6.2b fix round, ruling F-89: what the Timeline's Cut Special and Paste Special do on a peg's row, and whether 04
//! §11.14's Pegs group options apply there. A peg has no exposure cells, so a cell range on its row is not a Cut Special
//! target; with the row itself selected, Cut Special and Paste Special move the whole node, every key with it: the Pegs
//! group's options (create/delete motion, rotation, ... keyframes) do not apply to a row. They apply to keys picked in
//! the function editor's context (`Picked::Keys`) and to a keyframes clipboard pasted there.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

/// A peg keyed in position and rotation at frames 1 and 12; its id.
fn keyed_peg(h: &ExecutorHandle) -> String {
    let peg = ok(h, "element.create", json!({"type": "peg", "name": "KeyedPeg"}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    for (frame, x, angle) in [(1, 0.0, 0.0), (12, 3.0, 90.0)] {
        ok(
            h,
            "anim.transform.set",
            json!({"nodeIds": [peg], "frame": frame, "position": {"x": x, "y": 0, "z": 0}, "rotation": angle}),
        );
    }
    peg
}

fn keyed_channels(h: &ExecutorHandle, node: &str) -> Vec<String> {
    let keys = ok(h, "anim.key.list", json!({"nodeId": node}))["keys"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<String> = keys
        .iter()
        .flat_map(|k| k["channels"].as_array().cloned().unwrap_or_default())
        .filter_map(|c| c.as_str().map(str::to_owned))
        .collect();
    out.sort();
    out.dedup();
    out
}

fn named(h: &ExecutorHandle, name: &str) -> Vec<String> {
    ok(h, "doc.object.find", json!({"type": "element", "name": name}))["items"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|i| i["id"].as_str().map(str::to_owned))
        .collect()
}

/// The Pegs group's options naming every key group off.
fn pegs_off() -> Value {
    json!({"motionKeys": false, "rotationKeys": false, "scaleKeys": false, "pivotKeys": false, "velocityKeys": false, "skewKeys": false})
}

#[test]
fn a_cell_range_on_a_pegs_row_is_no_cut_special_target() {
    let h = fixture();
    let peg = keyed_peg(&h);
    let before = keyed_channels(&h, &peg);
    // A peg has no exposure cells: the cell range on its row is selectable (the Timeline draws it), and Cut Special over
    // it is refused naming the peg (`edit.wrongElementType`).
    ok(&h, "cell.select", json!({"elementIds": [peg], "from": 1, "to": 12}));
    let e = err(&h, "edit.cutSpecial", json!({"context": "timeline", "options": pegs_off()}));
    assert_eq!(e.code, "edit.wrongElementType", "{e:?}");
    assert_eq!(e.details["elementId"], json!(peg), "{e:?}");
    assert_eq!(keyed_channels(&h, &peg), before, "no key was cut");
}

#[test]
fn a_pegs_row_cut_and_pasted_special_moves_the_node_with_every_key() {
    let h = fixture();
    let peg = keyed_peg(&h);
    let channels = keyed_channels(&h, &peg);
    assert!(channels.contains(&"position".to_owned()) && channels.contains(&"rotation".to_owned()), "{channels:?}");
    ok(&h, "edit.selection.set", json!({"context": "timeline", "ids": [peg]}));
    // Cut Special with every Pegs key group off: the row goes whole (the options do not reach a row).
    let cut = ok(&h, "edit.cutSpecial", json!({"context": "timeline", "options": pegs_off()}));
    assert_eq!(cut["clipboard"]["kind"], "elements", "{cut}");
    assert!(named(&h, "KeyedPeg").is_empty(), "the peg's row was cut whole");
    // Paste Special with every Pegs key group off: the node comes back with every key.
    ok(&h, "edit.pasteSpecial", json!({"context": "timeline", "options": pegs_off()}));
    let back = named(&h, "KeyedPeg");
    assert_eq!(back.len(), 1, "{back:?}");
    assert_eq!(keyed_channels(&h, &back[0]), channels, "every key came back with the node");
}

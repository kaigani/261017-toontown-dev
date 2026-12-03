//! M6 C6.1b (builder): the kernel side of the window's bindings (design note 4): the Timeline row's motion-path switch
//! is a toggle the kernel completes and marks (O-10; 05 §4 line 371; SI-229), one node at a time; `anim.evaluate` is
//! the Properties panel's read (F-19 item 1); the Stretch menu item leaves its node and duration to a dialog.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Map, Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn params(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn path_ref(h: &ExecutorHandle, ids: &[&str]) -> tt_executor::host::Availability {
    h.availability(vec![("anim.node.pathDisplay.set".into(), params(json!({ "nodeIds": ids })))]).unwrap().remove(0)
}

#[test]
fn the_path_switch_completes_the_next_state_and_marks_the_current_one() {
    let h = fixture();
    let bob = id(&h, BOB);
    let a = path_ref(&h, &[&bob]);
    assert!(a.enabled && !a.dialog, "{a:?}");
    assert_eq!(a.checked, Some(false), "hidden: unmarked");
    assert_eq!(a.params, json!({ "nodeIds": [bob], "visible": true }), "the next state: shown");
    ok(&h, "anim.node.pathDisplay.set", a.params.clone());
    let a = path_ref(&h, &[&bob]);
    assert_eq!(a.checked, Some(true), "shown: marked");
    assert_eq!(a.params, json!({ "nodeIds": [bob], "visible": false }), "the next state: hidden");
    ok(&h, "anim.node.pathDisplay.set", a.params);
    assert_eq!(path_ref(&h, &[&bob]).checked, Some(false));
}

#[test]
fn the_path_switch_is_per_node_and_leaves_several_nodes_to_the_caller() {
    let h = fixture();
    let (bob, peg) = (id(&h, BOB), id(&h, PEG));
    ok(&h, "anim.node.pathDisplay.set", json!({ "nodeIds": [peg], "visible": true }));
    assert_eq!(path_ref(&h, &[&bob]).checked, Some(false), "Bob's own switch, not the peg's");
    assert_eq!(path_ref(&h, &[&peg]).checked, Some(true));
    // Two nodes: no single state to complete or mark; `visible` stays the caller's (a dialog reference).
    let two = path_ref(&h, &[&bob, &peg]);
    assert_eq!(two.checked, None);
    assert!(two.dialog, "{two:?}");
}

#[test]
fn anim_evaluate_is_a_gui_read_not_agent_only() {
    let r = tt_executor::registry().unwrap();
    let c = r.get("anim.evaluate").unwrap().command.unwrap();
    assert!(c.decl.agent_only.is_none(), "{:?}", c.decl.agent_only);
    assert!(c.decl.gui.is_some_and(|g| g.contains("Properties")), "{:?}", c.decl.gui);
}

#[test]
fn the_stretch_item_opens_its_dialog_and_the_dialogs_value_stretches() {
    let h = fixture();
    let a = h.availability(vec![("anim.stretch.apply".into(), Map::new())]).unwrap().remove(0);
    assert!(a.enabled && a.dialog, "the node and the duration come from the dialog: {a:?}");
    let peg = id(&h, PEG);
    ok(&h, "anim.transform.set", json!({ "nodeIds": [peg], "frame": 1, "rotation": 0 }));
    ok(&h, "anim.transform.set", json!({ "nodeIds": [peg], "frame": 12, "rotation": 90 }));
    let r = ok(&h, "anim.stretch.apply", json!({ "nodeId": peg, "duration": 23 }));
    assert_eq!(r["nodeId"], json!(peg), "{r}");
}

#[test]
fn a_slot_switch_is_announced_even_when_both_slots_hold_the_same_view() {
    // The view chrome's slot label reads `anim.view.get` again on `shell.view` (M6 C6.1b, found by the D-39 rows): a
    // first switch copies the view to both slots and changes only the active slot, which is state too.
    let h = fixture();
    let rx = h.subscribe();
    let r = ok(&h, "anim.view.slot.select", json!({ "viewId": "cameraView" }));
    assert_eq!(r["slot"], json!("B"));
    let views: Vec<_> = rx.try_iter().filter(|e| e.name == "shell.view").collect();
    assert_eq!(views.len(), 1, "one notice for the switch");
    assert_eq!(ok(&h, "anim.view.get", json!({ "viewId": "cameraView" }))["slot"], json!("B"));
}

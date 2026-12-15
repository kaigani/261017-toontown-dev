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

/// The arrow nudge's reference as the window asks it (design note 4 §4): no nodes, the kernel completes them.
fn nudge(h: &ExecutorHandle) -> tt_executor::host::Availability {
    let r = json!({ "relative": true, "target": "static", "position": { "x": 1.0, "y": 0.0, "z": 0.0 } });
    h.availability(vec![("anim.transform.set".into(), params(r))]).unwrap().remove(0)
}

#[test]
fn a_nudge_acts_on_the_staging_selection_peg_only_resolved_as_a_press() {
    // Ruling F-45 item 2 (C61B-R1S-02; 05 lines 472-476): Peg-Only Mode turned on after a child was selected; the nudge
    // moves the child's parent peg, through the resolution a press uses.
    let h = fixture();
    let (bob, peg) = (id(&h, BOB), id(&h, PEG));
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [bob] }));
    let a = nudge(&h);
    assert!(a.enabled, "{a:?}");
    assert_eq!(a.params["nodeIds"], json!([bob]), "peg-only mode off: the selection itself");
    ok(&h, "anim.pegOnlyMode.set", json!({ "enabled": true }));
    let a = nudge(&h);
    assert!(a.enabled, "{a:?}");
    assert_eq!(a.params["nodeIds"], json!([peg]), "peg-only mode on: the child's parent peg");
    let before = get(&h, PEG)["transform"]["offset"]["x"].as_f64().unwrap_or(0.0);
    ok(&h, "anim.transform.set", a.params);
    let after = get(&h, PEG)["transform"]["offset"]["x"].as_f64().unwrap_or(0.0);
    assert!((after - before - 1.0).abs() < 1e-9, "the peg moved: {before} -> {after}");
}

#[test]
fn a_nudge_on_a_child_without_a_peg_is_refused_with_the_reason() {
    // The same: a top-level drawing element has no parent peg; peg-only mode refuses it as a press would, and says why.
    let h = fixture();
    let made = ok(&h, "element.create", json!({ "type": "drawing", "name": "Lone" }));
    let lone = made["elementIds"][0].as_str().unwrap().to_owned();
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [lone] }));
    ok(&h, "anim.pegOnlyMode.set", json!({ "enabled": true }));
    let a = nudge(&h);
    assert!(!a.enabled, "{a:?}");
    let why = a.reason.unwrap_or_default();
    assert!(why.contains("no parent peg"), "{why}");
}

fn depth(h: &ExecutorHandle) -> tt_executor::host::Availability {
    h.availability(vec![("anim.depth.move".into(), params(json!({ "direction": "forward" })))]).unwrap().remove(0)
}

#[test]
fn the_depth_nudge_acts_on_the_staging_selection_not_the_selected_rows() {
    // Found by the F-41 D-39 row (Primary+Alt+Up in the Camera view): the key, the menu item and the scene views'
    // context act on what the person selected in the scene view, as the arrow nudge does, peg-only resolved; the rows
    // the Timeline has selected stay where they are.
    let h = fixture();
    let (bob, peg) = (id(&h, BOB), id(&h, PEG));
    ok(&h, "edit.selection.set", json!({ "context": "timeline", "ids": [peg] }));
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [bob] }));
    let a = depth(&h);
    assert!(a.enabled, "{a:?}");
    assert_eq!(a.params["nodeIds"], json!([bob]), "the staging selection, not the selected rows");
    let r = ok(&h, "anim.depth.move", a.params);
    assert_eq!(r["nodeIds"], json!([bob]), "{r}");
    ok(&h, "anim.pegOnlyMode.set", json!({ "enabled": true }));
    assert_eq!(depth(&h).params["nodeIds"], json!([peg]), "peg-only mode on: the child's parent peg");
    // Nothing selected in the scene view: the command's own default (the selected rows, 05 §19.1.3) stays.
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [] }));
    let a = depth(&h);
    assert!(a.params.get("nodeIds").is_none(), "{a:?}");
}

#[test]
fn effects_in_views_is_enabled_and_marked_as_the_views_show() {
    // Ruling F-47 item 1 (C61B-R1B-02; SI-226): the item is `fx.allEffects.set`, its mark the views' state (effects
    // shown, `anim.display.get`'s `effects`). Disabled with its owner until M7 C7.2a, which implements it.
    let h = fixture();
    let asked = || h.availability(vec![("fx.allEffects.set".into(), Map::new())]).unwrap().remove(0);
    for shown in [true, false, true] {
        ok(&h, "fx.allEffects.set", json!({ "enabled": shown }));
        let a = asked();
        assert!(a.enabled && a.reason.is_none(), "{a:?}");
        assert_eq!(a.checked, Some(shown));
        assert_eq!(ok(&h, "anim.display.get", json!({}))["effects"], json!(shown));
    }
}

#[test]
fn a_peg_only_nudge_moves_the_peg_one_view_pixel_whatever_its_scale_and_rotation() {
    // Ruling F-53 item 1 (C61B-R2S-01; 05 line 350): the vector is the moving node's (the peg's), in its own parent
    // space; one press moves the peg's world position one view pixel along the view's axis, scaled or rotated.
    for (scale, rotation) in [(2.0, 0.0), (1.0, 30.0), (2.0, 45.0)] {
        let h = fixture();
        let (bob, peg) = (id(&h, BOB), id(&h, PEG));
        ok(&h, "app.context.set", json!({ "elementId": BOB, "frame": 1 }));
        ok(&h, "anim.tool.set", json!({ "tool": "select" }));
        ok(
            &h,
            "anim.transform.set",
            json!({ "nodeIds": [peg], "target": "static", "scale": { "x": scale, "y": scale }, "rotation": rotation }),
        );
        ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [bob] }));
        ok(&h, "anim.pegOnlyMode.set", json!({ "enabled": true }));
        for (dir, want) in [("right", (1.0, 0.0)), ("up", (0.0, -1.0))] {
            let s = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
            let n = &s["staging"]["nudge"];
            assert_eq!(n["nodeId"], json!(peg), "the vector is the peg's: {n}");
            let before = camera_furniture(&h).expect("the peg's box");
            let r = json!({ "relative": true, "target": "static", "position": n[dir] });
            let a = h.availability(vec![("anim.transform.set".into(), params(r))]).unwrap().remove(0);
            assert_eq!(a.params["nodeIds"], json!([peg]));
            ok(&h, "anim.transform.set", a.params);
            let after = camera_furniture(&h).expect("the peg's box");
            let moved = (
                (after[0] + after[2] - before[0] - before[2]) / 2.0,
                (after[1] + after[3] - before[1] - before[3]) / 2.0,
            );
            assert!(
                (moved.0 - want.0).abs() < 1e-6 && (moved.1 - want.1).abs() < 1e-6,
                "scale {scale}, rotation {rotation}, {dir}: the box moved {moved:?} view pixels"
            );
        }
    }
}

fn camera_furniture(h: &ExecutorHandle) -> Option<[f64; 4]> {
    let s = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    let b = s["staging"]["furniture"]["box"].as_array()?.clone();
    Some([0, 1, 2, 3].map(|i| b[i].as_f64().unwrap()))
}

/// A person's drag in the Camera view (the `pointer` path the window's gestures take), from `a` to `b`.
fn camera_drag(h: &ExecutorHandle, a: (f64, f64), b: (f64, f64)) -> tt_executor::Envelope {
    let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let events: Vec<Value> = [("down", a), ("move", mid), ("up", b)]
        .iter()
        .map(|(ty, p)| json!({ "type": ty, "x": p.0, "y": p.1, "modifiers": [] }))
        .collect();
    h.pointer(tt_executor::Origin::User, json!({ "view": "cameraView", "events": events }))
}

#[test]
fn after_a_peg_only_pick_the_nudge_moves_the_selected_peg() {
    // The peg a peg-only pick selected is its own target: the nudge does not climb to its parent or refuse it.
    let h = fixture();
    let peg = id(&h, PEG);
    ok(&h, "anim.pegOnlyMode.set", json!({ "enabled": true }));
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [peg] }));
    let a = nudge(&h);
    assert!(a.enabled, "{a:?}");
    assert_eq!(a.params["nodeIds"], json!([peg]));
    assert_eq!(depth(&h).params["nodeIds"], json!([peg]));
}

#[test]
fn a_drag_of_the_selection_in_peg_only_mode_moves_the_parent_peg_as_the_nudge_does() {
    // Found by the F-47 real-input check (design note 2 §7): Peg-Only Mode turned on after Bob was selected; a drag
    // inside the furniture moves Bob's peg, the target the arrow nudge takes, and Bob's own offset stays.
    let h = fixture();
    let (bob, peg) = (id(&h, BOB), id(&h, PEG));
    ok(&h, "app.context.set", json!({ "elementId": BOB, "frame": 1 }));
    ok(&h, "anim.tool.set", json!({ "tool": "select" }));
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [bob] }));
    ok(&h, "anim.pegOnlyMode.set", json!({ "enabled": true }));
    let b = camera_furniture(&h).expect("the peg's furniture (its shown descendants' box)");
    let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let bob_before = get(&h, BOB)["transform"].clone();
    let env = camera_drag(&h, c, (c.0 + 30.0, c.1));
    assert!(env.is_ok(), "{env:?}");
    let cmds = env.result.unwrap()["commands"].as_array().unwrap().clone();
    let moved: Vec<Value> = cmds.iter().map(|c| c["params"]["nodeIds"].clone()).collect();
    assert_eq!(moved, vec![json!([peg])], "{cmds:?}");
    assert_eq!(get(&h, BOB)["transform"], bob_before, "the child stays");
}

#[test]
fn a_selection_without_a_parent_peg_has_no_furniture_and_its_drag_says_why() {
    // The same, for an element with no parent peg: nothing to drag (no furniture); a drag over it is the pick's
    // refusal, `anim.pegOnlyNoPeg`, and nothing changes.
    let h = fixture();
    let bob = id(&h, BOB);
    ok(&h, "app.context.set", json!({ "elementId": BOB, "frame": 1 }));
    ok(&h, "anim.tool.set", json!({ "tool": "select" }));
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [bob] }));
    let b = camera_furniture(&h).expect("Bob's furniture");
    let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    ok(&h, "anim.hierarchy.detach", json!({ "nodeIds": [bob] }));
    ok(&h, "anim.pegOnlyMode.set", json!({ "enabled": true }));
    assert_eq!(camera_furniture(&h), None, "no target to drag");
    let before = get(&h, BOB)["transform"].clone();
    let env = camera_drag(&h, c, (c.0 + 30.0, c.1));
    let e = env.error.unwrap_or_else(|| panic!("not refused"));
    assert_eq!(e.code, "anim.pegOnlyNoPeg", "{e:?}");
    assert_eq!(get(&h, BOB)["transform"], before);
}

#[test]
fn a_lost_captures_comparison_runs_before_an_agent_change_held_behind_the_gate() {
    // Ruling F-51: the window ends the gesture's modal state only once the lost capture's checked abort has answered
    // (as a commit's end follows its answer, SI-157). Here an agent's move of the pressed node is held behind the
    // user-priority gate (11 §6.4, D-12) while the press lasts; the abort compares first and finds the target as it
    // was; the end of the modal state then lets the agent's change run, after the comparison.
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use tt_executor::host::ShellReport;
    use tt_executor::{Invocation, Origin};
    let h = fixture();
    let bob = id(&h, BOB);
    ok(&h, "anim.tool.set", json!({ "tool": "select" }));
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [bob] }));
    let grab = press_on_selection(&h);
    let before = get(&h, BOB)["transform"].clone();
    h.report_shell(ShellReport {
        modal: Some(Some(tt_executor::shell::ModalReport { kind: "gesture".into(), title: "select".into() })),
        ..Default::default()
    });
    h.set_wait_for_user(Duration::from_secs(10));
    let waiting = Arc::new(AtomicBool::new(false));
    let (w, h2, node) = (waiting.clone(), h.clone(), bob.clone());
    let agent = std::thread::spawn(move || {
        let call = Invocation {
            command: "anim.transform.set".into(),
            params: json!({ "nodeIds": [node], "target": "static", "relative": true, "position": { "x": 1.0 } }),
            options: Default::default(),
            origin: Origin::Agent {
                session: "f51".into(),
                name: "f51".into(),
                scopes: [tt_registry::Scope::Read, tt_registry::Scope::Edit].into_iter().collect(),
            },
        };
        h2.invoke_served_until(call, &|| {
            w.store(true, Ordering::Release);
            false
        })
        .0
    });
    let start = Instant::now();
    while !waiting.load(Ordering::Acquire) && start.elapsed() < Duration::from_secs(5) {
        std::thread::yield_now();
    }
    assert!(waiting.load(Ordering::Acquire), "the agent's change is held behind the gate");
    assert_eq!(get(&h, BOB)["transform"], before, "nothing moved while the press lasts");
    // The lost capture's checked abort answers first: the target is as the press found it.
    assert!(h.scene_abort_checked(grab).is_ok(), "the comparison ran before the agent's change");
    // Then the end of the modal state: the held change runs.
    h.report_shell(ShellReport { modal: Some(None), ..Default::default() });
    let env = agent.join().unwrap();
    assert!(env.error.is_none(), "{env:?}");
    assert_ne!(get(&h, BOB)["transform"], before, "the agent's change ran after the gesture");
}

/// A press inside the staging selection's furniture box in the Camera view; its grab id.
fn press_on_selection(h: &ExecutorHandle) -> u64 {
    let s = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    let b =
        s["staging"]["furniture"]["box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let a = h.scene_press(json!({ "view": "cameraView", "x": x, "y": y, "modifiers": [] })).unwrap();
    a["grabId"].as_u64().unwrap()
}

#[test]
fn a_lost_capture_asks_what_a_release_would_and_sends_nothing() {
    // Ruling F-45 item 1 (C61B-R1S-01; plan lines 225-228, E-86 item 1): a target changed meanwhile is refused with
    // `gesture.targetChanged`, as at a release; an unchanged one drops quietly; either way nothing is committed.
    let h = fixture();
    let bob = id(&h, BOB);
    ok(&h, "anim.tool.set", json!({ "tool": "select" }));
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [bob] }));
    let grab = press_on_selection(&h);
    let before = get(&h, BOB)["transform"].clone();
    assert!(h.scene_abort_checked(grab).is_ok(), "nothing changed: a quiet drop");
    assert_eq!(get(&h, BOB)["transform"], before, "nothing committed");
    let grab = press_on_selection(&h);
    // An agent moves Bob while the person's button is down.
    ok(
        &h,
        "anim.transform.set",
        json!({ "nodeIds": [bob], "target": "static", "relative": true, "position": { "x": 1.0 } }),
    );
    let moved = get(&h, BOB)["transform"].clone();
    let e = h.scene_abort_checked(grab).unwrap_err();
    assert_eq!(e.code, "gesture.targetChanged");
    assert_eq!(e.details["reason"], json!("captureLost"));
    assert_eq!(get(&h, BOB)["transform"], moved, "the refusal committed nothing");
    assert!(h.scene_abort_checked(grab).is_ok(), "the grab is gone: a second abort finds nothing to compare");
}

//! M6 C6.1p (design note `reviews/M6-design-commit-path.md`, rulings F-21 to F-25): the commit path's incremental
//! derivation. In a debug build every commit already compares the incremental index with the full one (the commit
//! oracle, `Document::rebuild_derived_from`); these tests add what the oracle alone cannot see:
//!
//! - **F-25 item 3:** sharing does not leak between documents. After a rolled-back transaction, a handler panic
//!   contained by `run_step`, a checkpoint restore, an undo across that snapshot step and a `doc.diff` from a kept
//!   revision, every document the session holds (the live one, the revision log's earlier documents and snapshots, the
//!   undo snapshots, the checkpoints) has an index equal to the full derivation's (`hooks::index_check`).
//! - **F-25 item 1:** no observable order comes from a hash map: one command sequence in two processes (each with its
//!   own `std` hash seed) answers byte for byte the same (time stamps masked).
//! - **F-21:** a property test drives random command sequences through the oracle (`TT_C61P_CASES` and
//!   `TT_C61P_STEPS` raise the counts; the release properties job runs it with the `commit-oracle` feature).
//! - **F-22:** the cross-entry integrity check keeps a linear shape: its cost per entry on a document of 1,000
//!   elements stays within 4 times its cost per entry on one of 100.
//! - **F-23:** the verified diff's fallback to the whole-entry replace is rare: under 2 per cent of the diffs of a
//!   varied command sequence.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]
#![allow(clippy::cast_precision_loss, reason = "statistics")]

mod common;

use std::time::{Duration, Instant};

use common::*;
use proptest::prelude::*;
use serde_json::{Value, json};
use tt_executor::{Cx, ExecutorConfig, ExecutorHandle, Invocation, Origin};
use tt_registry::{CommandError, Registry};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";
const D: &str = "dr_01K742SG0KKMCAP9X1E6Z5P4SW";

fn clean(h: &ExecutorHandle, what: &str) {
    let (checked, found) = tt_executor::hooks::index_check(h).unwrap();
    assert!(checked > 0, "{what}: no document checked");
    assert!(found.is_empty(), "{what}: {found:?}");
}

// ----- F-25 item 3 ----------------------------------------------------------------------------------------------------

/// A command that stages a change and then panics (the panic `run_step` contains), as `c51a_r2_panics` injects it.
#[tt_registry::command(id = "colour.palette.create", kind = action, label = "Panic probe",
    scopes = [edit], undo = "Panic probe", needs_project,
    example(title = "Probe", params = "{}"))]
fn probe(cx: &mut Cx, _p: Value) -> Result<Value, CommandError> {
    let id = cx.resolve_as(BOB, tt_model::ObjectType::Element)?;
    cx.patch_objects(vec![(
        id,
        vec![tt_model::change::PatchOp {
            op: "replace",
            from: None,
            path: "/name".into(),
            range: None,
            value: Some(json!("Half")),
            old_value: None,
            elided: false,
        }],
    )])?;
    panic!("c61p: a staged handler panics");
}

fn injected() -> ExecutorHandle {
    let mut commands: Vec<_> = tt_executor::registry()
        .unwrap()
        .entries()
        .filter(|e| e.id() != "colour.palette.create")
        .filter_map(|e| e.command)
        .collect();
    commands.push(&PROBE);
    let registry = Box::leak(Box::new(Registry::assemble(&commands).unwrap()));
    let h = ExecutorHandle::spawn_with_registry(ExecutorConfig { budget: Duration::from_secs(60) }, registry).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    h
}

#[test]
fn sharing_does_not_leak_between_the_documents_the_session_keeps() {
    let h = injected();
    // Some history first: every later path then shares shards with kept documents.
    for f in [3, 7, 11] {
        ok(&h, "anim.key.add", json!({"nodeIds": [PEG], "frame": f}));
    }
    ok(&h, "draw.stroke.add", json!({"drawingId": D, "points": [{"x": 0, "y": 0}, {"x": 30, "y": 10}]}));
    clean(&h, "after ordinary commits");
    // A rolled-back transaction: an atomic batch whose second step fails after the first staged a change.
    let env = batch(
        &h,
        json!({"label": "Rolled back", "atomic": true, "steps": [
            {"id": "element.rename", "params": {"elementId": BOB, "name": "Rolled"}},
            {"id": "element.rename", "params": {"elementId": "scene:\"Intro\"/element:\"Nobody\"", "name": "X"}},
        ]}),
    );
    assert!(env.error.is_some(), "the batch rolls back: {env:?}");
    assert_eq!(get(&h, BOB)["name"], "Bob");
    clean(&h, "after a rolled-back transaction");
    // A handler panic contained by run_step.
    let env = h.invoke(Invocation::user("colour.palette.create", json!({})));
    assert!(env.error.is_some(), "the panic is contained: {env:?}");
    assert_eq!(get(&h, BOB)["name"], "Bob");
    clean(&h, "after a contained handler panic");
    // A checkpoint restore (a snapshot step), then an undo across it and a redo.
    ok(&h, "checkpoint.create", json!({"name": "c61p"}));
    ok(&h, "element.rename", json!({"elementId": BOB, "name": "Robert"}));
    ok(&h, "anim.key.add", json!({"nodeIds": [PEG], "frame": 15}));
    ok(&h, "checkpoint.restore", json!({"name": "c61p"}));
    clean(&h, "after a checkpoint restore");
    ok(&h, "element.rename", json!({"elementId": BOB, "name": "Roberta"}));
    ok(&h, "edit.undo", json!({"steps": 2}));
    clean(&h, "after an undo across the snapshot step");
    ok(&h, "edit.redo", json!({"steps": 2}));
    clean(&h, "after the redo");
    // A doc.diff from a kept revision (the revision log rebuilds the earlier document).
    let now = rev(&h);
    let d = ok(&h, "doc.diff", json!({"sinceRev": now.saturating_sub(5)}));
    assert!(d.get("changes").is_some() || d.get("entries").is_some() || d.is_object(), "{d}");
    clean(&h, "after a doc.diff from a kept revision");
}

// ----- F-25 item 1 ----------------------------------------------------------------------------------------------------

/// Masks the values that legitimately differ between two runs (wall-clock times and durations).
fn masked(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| {
                    let timed = k.ends_with("At") || k.ends_with("Ms") || k == "time" || k.contains("duration");
                    (k.clone(), if timed { json!("<masked>") } else { masked(x) })
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(masked).collect()),
        x => x.clone(),
    }
}

/// The sequence each process runs; every envelope's observable members and every event, masked, one line each.
fn sequence() -> Vec<String> {
    let h = fixture();
    let rx = h.subscribe();
    let mut out = Vec::new();
    let mut push = |what: &str, env: tt_executor::Envelope| {
        let v = json!({"what": what, "status": env.status, "result": env.result, "changes": env.changes,
                       "warnings": env.warnings, "error": env.error.map(|e| json!({"code": e.code, "message": e.message, "details": e.details}))});
        out.push(masked(&v).to_string());
    };
    let steps: Vec<(&str, Value)> = vec![
        ("element.create", json!({"type": "peg", "count": 5, "name": "Order"})),
        ("anim.key.add", json!({"nodeIds": [PEG], "frame": 5})),
        ("anim.key.add", json!({"nodeIds": [PEG, BOB], "frame": 9})),
        ("draw.stroke.add", json!({"drawingId": D, "points": [{"x": 0, "y": 0}, {"x": 30, "y": 10}]})),
        ("element.rename", json!({"elementId": BOB, "name": "Robert"})),
        // The registered query (F-30 item 4: `doc.find` was not registered); it sorts by canonical path (AG-06).
        ("doc.object.find", json!({"limit": 1000})),
        ("doc.object.find", json!({"type": "key", "limit": 1000})),
        ("doc.object.find", json!({"type": "stroke", "limit": 1000})),
        ("doc.validate", json!({})),
        ("element.list", json!({})),
        // Select-all (`edit.selection.set` takes ids; F-30 item 4's success rule found the earlier call refused).
        ("edit.selectAll", json!({"context": "drawing"})),
        ("edit.selection.get", json!({"context": "drawing"})),
        ("edit.undo", json!({"steps": 2})),
        ("doc.diff", json!({"sinceRev": 1})),
        ("edit.redo", json!({"steps": 2})),
        ("edit.history.get", json!({})),
        ("doc.state.get", json!({})),
    ];
    for (c, p) in steps {
        let env = h.invoke(Invocation::user(c, p));
        // Every step of the sequence is meant to succeed (F-30 item 4: two identical refusals proved nothing).
        assert!(env.error.is_none(), "{c}: {:?}", env.error);
        push(c, env);
    }
    for e in rx.try_iter() {
        out.push(masked(&json!({"event": e.name, "payload": e.payload})).to_string());
    }
    out
}

/// The child half of the two-process comparison (runs only when the parent starts it).
#[test]
fn hash_order_child() {
    if std::env::var_os("TT_C61P_CHILD").is_none() {
        return;
    }
    for line in sequence() {
        println!("C61P {line}");
    }
}

#[test]
fn observable_outputs_are_the_same_in_two_processes() {
    let run = || {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "hash_order_child", "--nocapture", "--test-threads", "1"])
            .env("TT_C61P_CHILD", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.strip_prefix("C61P ").map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let (a, b) = (run(), run());
    assert!(a.len() > 15, "the sequence ran: {}", a.len());
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        assert_eq!(x, y, "line {i} differs between two processes");
    }
    assert_eq!(a.len(), b.len());
}

// ----- F-21 -----------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Op {
    CreatePegs(u8),
    CreateDrawing,
    Delete(u8),
    Rename(u8),
    Reparent(u8, u8),
    KeyAdd(u8, u16),
    KeyRemove(u8, u16),
    Static(u8, i8),
    Stroke(u8),
    Undo(u8),
    Redo(u8),
    Checkpoint,
    Restore,
    Batch(u8, u16),
    /// An atomic batch that changes entries, then fails on its last step: it rolls back (F-30 item 3).
    Rollback(u8, u16),
    KeyMove(u8, u16, u16),
    Segment(u8, u16, bool),
    PathAdd(u8, u16),
    PathSet(u8, u8, i8),
    PathRemove(u8, u8),
    StrokeSet(u8),
    StrokeDelete(u8),
    /// A scene exported and imported as a new scene (scene creation, new elements, banks and drawings).
    SceneImport,
    /// The first scene's elements imported into the second scene (elements arriving in another scene).
    ImportInto,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (1u8..4).prop_map(Op::CreatePegs),
        Just(Op::CreateDrawing),
        any::<u8>().prop_map(Op::Delete),
        any::<u8>().prop_map(Op::Rename),
        (any::<u8>(), any::<u8>()).prop_map(|(a, b)| Op::Reparent(a, b)),
        (any::<u8>(), 1u16..48).prop_map(|(a, f)| Op::KeyAdd(a, f)),
        (any::<u8>(), 1u16..48).prop_map(|(a, f)| Op::KeyRemove(a, f)),
        (any::<u8>(), any::<i8>()).prop_map(|(a, x)| Op::Static(a, x)),
        any::<u8>().prop_map(Op::Stroke),
        (1u8..4).prop_map(Op::Undo),
        (1u8..4).prop_map(Op::Redo),
        Just(Op::Checkpoint),
        Just(Op::Restore),
        (any::<u8>(), 1u16..48).prop_map(|(a, f)| Op::Batch(a, f)),
        (any::<u8>(), 1u16..48).prop_map(|(a, f)| Op::Rollback(a, f)),
        (any::<u8>(), 1u16..48, 1u16..48).prop_map(|(a, f, g)| Op::KeyMove(a, f, g)),
        (any::<u8>(), 1u16..48, any::<bool>()).prop_map(|(a, f, c)| Op::Segment(a, f, c)),
        (any::<u8>(), 1u16..48).prop_map(|(a, f)| Op::PathAdd(a, f)),
        (any::<u8>(), any::<u8>(), any::<i8>()).prop_map(|(a, i, x)| Op::PathSet(a, i, x)),
        (any::<u8>(), any::<u8>()).prop_map(|(a, i)| Op::PathRemove(a, i)),
        any::<u8>().prop_map(Op::StrokeSet),
        any::<u8>().prop_map(Op::StrokeDelete),
        Just(Op::SceneImport),
        Just(Op::ImportInto),
    ]
}

fn elements(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "element.list", json!({}))["elements"].as_array().unwrap().iter().map(|e| e["id"].clone()).collect()
}

/// Whether an envelope carries `internal` anywhere: its own error, a batch step's error in its details, or a step's
/// envelope in its result (F-30 item 3: an oracle refusal inside a batch fails the sequence).
fn has_internal(v: &Value) -> bool {
    match v {
        Value::Object(m) => m.get("code").and_then(Value::as_str) == Some("internal") || m.values().any(has_internal),
        Value::Array(a) => a.iter().any(has_internal),
        _ => false,
    }
}

fn no_internal(what: &str, env: &tt_executor::Envelope) {
    let v = json!({
        "error": env.error.as_ref().map(|e| json!({"code": e.code, "details": e.details})),
        "result": env.result,
    });
    assert!(!has_internal(&v), "{what}: {v}");
}

/// The motion point ids of `node` (`anim.path.get`), none when it has no path.
fn points(h: &ExecutorHandle, node: &Value) -> Vec<Value> {
    let env = h.invoke(Invocation::user("anim.path.get", json!({"nodeId": node})));
    env.result
        .and_then(|r| r["points"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|p| p["id"].clone())
        .collect()
}

/// The stroke ids (local) of the fixture's drawing `D`: its pencil lines only with `pencil` (a thickness applies to
/// them; a brush stroke's width is its pen's).
fn strokes(h: &ExecutorHandle, pencil: bool) -> Vec<Value> {
    let env = h.invoke(Invocation::user("draw.drawing.get", json!({"drawingId": D, "flatten": true})));
    env.result
        .and_then(|r| r["nodes"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter(|n| n["type"] == "stroke" && (!pencil || n["kind"] == "pencil"))
        .map(|n| n["id"].clone())
        .collect()
}

/// The scene ids, in project order.
fn scenes(h: &ExecutorHandle) -> Vec<Value> {
    let found = ok(h, "doc.object.find", json!({"type": "scene", "limit": 100}));
    found["items"].as_array().cloned().unwrap_or_default().iter().map(|i| i["id"].clone()).collect()
}

fn apply(h: &ExecutorHandle, op: &Op, n: &mut u32) {
    let els = elements(h);
    let pick = |i: u8| els.get(usize::from(i) % els.len().max(1)).cloned().unwrap_or(json!(BOB));
    *n += 1;
    let (c, p): (&str, Value) = match op {
        Op::CreatePegs(k) => ("element.create", json!({"type": "peg", "count": k, "name": format!("Prop{n}")})),
        Op::CreateDrawing => ("element.create", json!({"type": "drawing", "name": format!("Draw{n}")})),
        Op::Delete(i) => ("element.delete", json!({"elementIds": [pick(*i)]})),
        Op::Rename(i) => ("element.rename", json!({"elementId": pick(*i), "name": format!("Renamed{n}")})),
        Op::Reparent(a, b) => ("element.parent.set", json!({"elementIds": [pick(*a)], "parentId": pick(*b)})),
        Op::KeyAdd(i, f) => ("anim.key.add", json!({"nodeIds": [pick(*i)], "frame": f})),
        Op::KeyRemove(i, f) => ("anim.key.remove", json!({"nodeIds": [pick(*i)], "frame": f})),
        Op::Static(i, x) => (
            "anim.transform.set",
            json!({"nodeIds": [pick(*i)], "target": "static", "position": {"x": f64::from(*x) / 10.0}}),
        ),
        Op::Stroke(i) => (
            "draw.stroke.add",
            json!({"elementId": pick(*i), "frame": 1, "kind": "pencil", "createDrawing": true,
                                                    "points": [{"x": f64::from(*i), "y": 0}, {"x": f64::from(*i) + 9.0, "y": 4}]}),
        ),
        Op::Undo(k) => ("edit.undo", json!({"steps": k})),
        Op::Redo(k) => ("edit.redo", json!({"steps": k})),
        Op::Checkpoint => ("checkpoint.create", json!({"name": format!("p{n}")})),
        Op::Restore => {
            let list = ok(h, "checkpoint.list", json!({}));
            let Some(name) = list["checkpoints"]
                .as_array()
                .and_then(|a| a.last())
                .and_then(|c| c["name"].as_str())
                .map(str::to_owned)
            else {
                return;
            };
            ("checkpoint.restore", json!({"name": name}))
        }
        Op::Batch(i, f) => {
            let env = batch(
                h,
                json!({"label": "Mixed", "atomic": true, "steps": [
                    {"id": "anim.key.add", "params": {"nodeIds": [pick(*i)], "frame": f}},
                    {"id": "element.rename", "params": {"elementId": pick(i.wrapping_add(1)), "name": format!("Batch{n}")}},
                ]}),
            );
            no_internal("batch", &env);
            return;
        }
        Op::Rollback(i, f) => {
            let rev = ok(h, "doc.state.get", json!({}))["documentRev"].clone();
            let env = batch(
                h,
                json!({"label": "Rolled back", "atomic": true, "steps": [
                    {"id": "anim.key.add", "params": {"nodeIds": [pick(*i)], "frame": f}},
                    {"id": "element.rename", "params": {"elementId": pick(i.wrapping_add(1)), "name": format!("Roll{n}")}},
                    {"id": "element.rename", "params": {"elementId": "el_00000000000000000000000000", "name": "x"}},
                ]}),
            );
            no_internal("rolled-back batch", &env);
            assert!(env.error.is_some(), "the batch's last step fails");
            assert_eq!(ok(h, "doc.state.get", json!({}))["documentRev"], rev, "an atomic batch rolls back whole");
            return;
        }
        Op::KeyMove(i, f, g) => ("anim.key.move", json!({"nodeId": pick(*i), "fromFrame": f, "toFrame": g})),
        Op::Segment(i, f, c) => ("anim.segment.set", json!({"nodeIds": [pick(*i)], "frame": f, "constant": c})),
        Op::PathAdd(i, f) => (
            "anim.path.point.add",
            json!({"nodeId": pick(*i), "kind": "key", "frame": f, "position": {"x": f64::from(*f) / 10.0, "y": 1.0, "z": 0.0}}),
        ),
        Op::PathSet(i, k, x) => {
            let ps = points(h, &pick(*i));
            let Some(p) = ps.get(usize::from(*k) % ps.len().max(1)).cloned() else { return };
            ("anim.path.point.set", json!({"pointIds": [p], "x": f64::from(*x) / 10.0, "tension": 0.25}))
        }
        Op::PathRemove(i, k) => {
            let ps = points(h, &pick(*i));
            let Some(p) = ps.get(usize::from(*k) % ps.len().max(1)).cloned() else { return };
            ("anim.path.point.remove", json!({"pointIds": [p]}))
        }
        Op::StrokeSet(k) => {
            let ss = strokes(h, true);
            let Some(st) = ss.get(usize::from(*k) % ss.len().max(1)).cloned() else { return };
            // The compound ID: a bare local one needs its drawing (found by `the_added_operations_commit_on_the_fixture`).
            let st = format!("{D}/{}", st.as_str().unwrap_or_default());
            ("draw.stroke.set", json!({"strokeId": st, "thickness": 1 + u32::from(*k) % 9}))
        }
        Op::StrokeDelete(k) => {
            let ss = strokes(h, false);
            let Some(st) = ss.get(usize::from(*k) % ss.len().max(1)).cloned() else { return };
            ("draw.object.delete", json!({"drawingId": D, "ids": [st]}))
        }
        Op::SceneImport | Op::ImportInto => {
            let ss = scenes(h);
            let Some(first) = ss.first().cloned() else { return };
            let exported = h.invoke(Invocation::user(
                "doc.export.json",
                json!({"scope": "scenes", "refs": [first], "binaries": "omit", "pretty": false}),
            ));
            let Some(bundle) = exported.result.and_then(|r| r.get("bundle").cloned()) else { return };
            let target = if matches!(op, Op::ImportInto) { ss.get(1).cloned() } else { None };
            let mut p = json!({"source": bundle});
            if let Some(t) = target {
                p["target"] = t;
            }
            ("doc.import.json", p)
        }
    };
    // Refusals are fine (a deleted element, a frame outside a bar); a commit the oracle refuses answers `internal`,
    // here or inside any envelope the answer carries.
    let env = h.invoke(Invocation::user(c, p));
    no_internal(c, &env);
}

fn cases() -> u32 {
    std::env::var("TT_C61P_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(24)
}

fn steps() -> usize {
    std::env::var("TT_C61P_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(30)
}

/// F-30 item 3: the operations the property test gained commit on the fixture (a generator whose every call is refused
/// would reach nothing): each once, in a row, every commit through the oracle. (No command changes an element's bank:
/// `drawingBankId` is read-only to `doc.object.patch`, `doc.readOnlyProperty`; a bank change is not generated.)
#[test]
fn the_added_operations_commit_on_the_fixture() {
    let h = fixture();
    let peg = ok(&h, "element.get", json!({"elementId": PEG}))["id"].clone();
    let bob = ok(&h, "element.get", json!({"elementId": BOB}))["id"].clone();
    let must = |c: &str, p: Value| {
        let env = h.invoke(Invocation::user(c, p));
        no_internal(c, &env);
        assert!(env.error.is_none(), "{c}: {:?}", env.error);
    };
    must("anim.key.add", json!({"nodeIds": [peg], "frame": 5}));
    must("anim.key.add", json!({"nodeIds": [peg], "frame": 9}));
    must("anim.key.move", json!({"nodeId": peg, "fromFrame": 9, "toFrame": 12}));
    must("anim.segment.set", json!({"nodeIds": [peg], "frame": 5, "constant": true}));
    must(
        "anim.path.point.add",
        json!({"nodeId": peg, "kind": "key", "frame": 20, "position": {"x": 1.0, "y": 1.0, "z": 0.0}}),
    );
    let ps = points(&h, &peg);
    assert!(ps.len() >= 2, "{ps:?}");
    must("anim.path.point.set", json!({"pointIds": [ps[1]], "x": 0.5, "tension": 0.25}));
    must("anim.path.point.remove", json!({"pointIds": [ps[1]]}));
    let pencil = strokes(&h, true);
    assert!(!pencil.is_empty(), "the fixture's drawing has a pencil line");
    must("draw.stroke.set", json!({"strokeId": format!("{D}/{}", pencil[0].as_str().unwrap()), "thickness": 3}));
    let all = strokes(&h, false);
    assert!(all.len() >= 2, "{all:?}");
    must("draw.object.delete", json!({"drawingId": D, "ids": [all[1]]}));
    let sc = scenes(&h);
    let bundle = ok(
        &h,
        "doc.export.json",
        json!({"scope": "scenes", "refs": [sc[0]], "binaries": "omit", "pretty": false}),
    )["bundle"]
        .clone();
    must("doc.import.json", json!({"source": bundle}));
    must("doc.import.json", json!({"source": bundle, "target": sc[1]}));
    let (_, found) = tt_executor::hooks::index_check(&h).unwrap();
    assert!(found.is_empty(), "{found:?}");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(), ..ProptestConfig::default() })]
    #[test]
    fn random_sequences_keep_every_index_equal_to_the_full_derivation(ops in prop::collection::vec(op(), 1..=steps())) {
        let h = fixture();
        let mut n = 0;
        for o in &ops {
            apply(&h, o, &mut n);
        }
        let (_, found) = tt_executor::hooks::index_check(&h).unwrap();
        prop_assert!(found.is_empty(), "{:?}", found);
    }
}

// ----- F-22 -----------------------------------------------------------------------------------------------------------

/// The fixture with `n` more pegs, keyed.
fn sized(n: usize) -> tt_model::document::Document {
    let h = fixture();
    let mut made = 0;
    while made < n {
        let k = (n - made).min(99);
        ok(&h, "element.create", json!({"type": "peg", "count": k, "name": format!("Size{made}")}));
        made += k;
    }
    h.snapshot().unwrap().unwrap()
}

#[test]
fn the_cross_entry_check_keeps_a_linear_shape() {
    let per_entry = |doc: &tt_model::document::Document| {
        let best = (0..5)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(doc.issues());
                t.elapsed().as_secs_f64()
            })
            .fold(f64::INFINITY, f64::min);
        best / doc.entry_keys().len() as f64
    };
    let (small, large) = (sized(100), sized(1_000));
    let (s, l) = (per_entry(&small), per_entry(&large));
    println!("cross-entry check per entry: 100 elements {:.3} us, 1,000 elements {:.3} us", s * 1e6, l * 1e6);
    assert!(l <= 4.0 * s, "the check's cost per entry grew {:.1} times from 100 to 1,000 elements", l / s);
}

// ----- F-23 -----------------------------------------------------------------------------------------------------------

#[test]
fn the_verified_diffs_fallback_is_rare() {
    let (d0, f0) = tt_model::document::diff_fallbacks();
    let h = fixture();
    let mut n = 0;
    let ops = [
        Op::KeyAdd(1, 5),
        Op::KeyAdd(2, 9),
        Op::Static(1, 4),
        Op::Rename(3),
        Op::CreatePegs(3),
        Op::KeyAdd(4, 12),
        Op::KeyRemove(1, 5),
        Op::Stroke(2),
        Op::Reparent(5, 1),
        Op::Undo(2),
        Op::Redo(2),
        Op::Batch(2, 20),
    ];
    for _ in 0..8 {
        for o in &ops {
            apply(&h, o, &mut n);
        }
    }
    let (d1, f1) = tt_model::document::diff_fallbacks();
    let (diffs, fallbacks) = (d1 - d0, f1 - f0);
    println!("verified diffs {diffs}, whole-entry fallbacks {fallbacks}");
    assert!(diffs > 50, "the sequence diffed entries: {diffs}");
    assert!(
        (fallbacks as f64) < 0.02 * diffs as f64,
        "{fallbacks} of {diffs} diffs fell back to the whole-entry replace"
    );
    let _ = Origin::User;
}

//! M6 C6.1p (rulings F-24, F-25 item 2): the measurements the commit path's handoff states, taken before and after
//! the change on the M5 fixtures. Release, ignored by default:
//! `cargo test --release -p tt-executor --features test-hooks --test c61p_measurements -- --ignored --nocapture --test-threads 1`
//! (`TT_BUDGETS_SCENE=<package>` for the plan's §6.2 scene that `c61_budgets` keeps). Each test prints one JSON line
//! `MEASURE {...}`.
//!
//! - A commit that touches the 20,000-stroke drawing (F-25 item 2), and a note change beside it, wall time.
//! - The memory held per change on that drawing (M5: about 10 MB per change, `c52a_history_size` at 20,000 strokes):
//!   the counting allocator's net growth over 100 note changes after the drawing is edited.
//! - A 2,500-key build's history memory (M5: undo memory grows with the square of the keys): 2,500 `anim.key.add` on
//!   one peg, one frame each, the history's counted bytes and the allocator's net growth.
//! - `anim.key.add` on 200 pegs at one frame (M5: about 1.2 s with no keys, 10.8 s with 75 to 100 keys each): on the
//!   plan's scene (its pegs carry their keys) and on 200 new pegs in it without keys.
#![cfg(feature = "test-hooks")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    missing_docs,
    reason = "measurement"
)]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_wrap, reason = "statistics")]

mod common;

use std::alloc::System;
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use tt_executor::{ExecutorConfig, ExecutorHandle};

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

const D: &str = "dr_01K742SG0KKMCAP9X1E6Z5P4SW";
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn net(r: &Region<'_, System>) -> i64 {
    let c = r.change();
    c.bytes_allocated as i64 - c.bytes_deallocated as i64
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() as f64 - 1.0) * q).round() as usize];
    json!({"samples": v.len(), "p50Ms": at(0.5), "p95Ms": at(0.95), "maxMs": at(1.0)})
}

/// The sample document with `n` simple strokes in drawing `D` (as `c52a_history_size`'s crowded drawing), open.
fn crowded(n: usize) -> ExecutorHandle {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let index = parts.drawings.iter().position(|d| d.id().as_str() == D).unwrap();
    let mut drawing = serde_json::to_value(&parts.drawings[index]).unwrap();
    let template = drawing["nodes"][0]["strokes"][1].clone();
    let mut layer = drawing["nodes"][0].clone();
    layer["strokes"] = json!(
        (0..n)
            .map(|i| {
                let mut s = template.clone();
                s["id"] = json!(format!("st_e70_{i}"));
                s["points"] = json!([[i * 3, 2000, 0, 0, 0, 0], [i * 3 + 1, 2001, 0, 0, 0, 0]]);
                s
            })
            .collect::<Vec<_>>()
    );
    drawing["nodes"] = json!([layer]);
    parts.drawings[index] = tt_model::object::from_json(&drawing).unwrap();
    let doc = tt_model::document::Document::from_parts(parts).unwrap();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(600) }).unwrap();
    assert!(h.open_document(doc, None, false).is_ok());
    h
}

/// F-25 item 2 and F-24: the 20,000-stroke drawing: a commit touching it, a note change beside it, and the memory held
/// per change after it.
#[test]
#[ignore = "release measurement"]
fn the_twenty_thousand_stroke_drawing() {
    let h = crowded(20_000);
    let stroke = |h: &ExecutorHandle, i: usize| {
        ok(
            h,
            "draw.stroke.add",
            json!({"drawingId": D, "points": [{"x": i as f64, "y": 0}, {"x": i as f64 + 20.0, "y": 5}]}),
        );
    };
    let mut touch = Vec::new();
    for i in 0..20 {
        let t = Instant::now();
        stroke(&h, i);
        touch.push(ms(t));
        ok(&h, "edit.undo", json!({}));
    }
    let bob = get(&h, BOB)["id"].as_str().unwrap().to_owned();
    let mut note = Vec::new();
    for i in 0..20 {
        let t = Instant::now();
        ok(&h, "element.note.set", json!({"elementId": bob, "text": format!("t{i}")}));
        note.push(ms(t));
    }
    // The memory held per change: the drawing edited once, then 100 note changes (each keeps a revision).
    stroke(&h, 99);
    let region = Region::new(GLOBAL);
    for i in 0..100 {
        ok(&h, "element.note.set", json!({"elementId": bob, "text": format!("m{i:03}")}));
    }
    let held = net(&region);
    println!(
        "MEASURE {}",
        json!({"what": "twentyThousandStrokes", "commitTouchingTheDrawing": stats(touch), "noteChange": stats(note),
               "heldPerChangeBytes": held / 100, "heldOver100ChangesBytes": held})
    );
}

/// F-24: a 2,500-key build's history memory: 2,500 `anim.key.add` on one peg, one frame each.
#[test]
#[ignore = "release measurement"]
fn a_two_thousand_five_hundred_key_build() {
    tt_executor::hooks::set_history_bound(u64::MAX);
    let h = fixture();
    // A scene of 2,500 frames (a drawing exposed over them), so every key lies in the peg's bar.
    let long = ok(&h, "element.create", json!({"type": "drawing", "name": "Long"}))["elementIds"][0].clone();
    ok(&h, "element.drawing.create", json!({"elementId": long, "name": "1", "exposeFrom": 1, "exposeTo": 2500}));
    // A new peg: its bar is the scene's (Bob-P's own bar ends at frame 48).
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "Built"}))["elementIds"][0].clone();
    let region = Region::new(GLOBAL);
    let t = Instant::now();
    let mut slow = Vec::new();
    for f in 1..=2_500u32 {
        let s = Instant::now();
        ok(&h, "anim.key.add", json!({"nodeIds": [peg], "frame": f, "channels": ["position"]}));
        if f % 500 == 0 {
            slow.push(json!({"frame": f, "ms": ms(s)}));
        }
    }
    let total = ms(t);
    let (steps, counted) = tt_executor::hooks::history_counted(&h).unwrap();
    let held = net(&region);
    println!(
        "MEASURE {}",
        json!({"what": "twoThousandFiveHundredKeys", "steps": steps, "historyCountedBytes": counted,
               "allocatorNetBytes": held, "totalMs": total, "keyAddAt": slow})
    );
}

/// F-24: `anim.key.add` on 200 pegs at one frame, on the plan's scene (`TT_BUDGETS_SCENE`): its pegs with their keys,
/// and 200 new pegs without keys.
#[test]
#[ignore = "release measurement"]
fn key_add_on_two_hundred_pegs() {
    let Ok(path) = std::env::var("TT_BUDGETS_SCENE") else {
        println!("MEASURE {}", json!({"what": "keyAdd200", "skipped": "TT_BUDGETS_SCENE unset"}));
        return;
    };
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(600) }).unwrap();
    let opened = ok(&h, "project.open", json!({"path": path, "onUnsaved": "fail"}));
    if let Some(job) = opened.get("jobId").and_then(Value::as_str) {
        ok(&h, "job.wait", json!({"jobId": job, "timeoutMs": 600_000}));
    }
    let list = ok(&h, "element.list", json!({}));
    let keyed: Vec<Value> = list["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "peg" && e["name"].as_str().is_some_and(|n| n.starts_with('P')))
        .map(|e| e["id"].clone())
        .collect();
    let mut fresh: Vec<Value> = Vec::new();
    for batch in 0.. {
        if fresh.len() >= 200 {
            break;
        }
        let n = (200 - fresh.len()).min(99);
        let made = ok(&h, "element.create", json!({"type": "peg", "count": n, "name": format!("Fresh{batch}")}));
        fresh.extend(made["elementIds"].as_array().unwrap().iter().cloned());
    }
    let time = |ids: &[Value]| {
        let mut v = Vec::new();
        for _ in 0..5 {
            let t = Instant::now();
            ok(&h, "anim.key.add", json!({"nodeIds": ids, "frame": 401}));
            v.push(ms(t));
            ok(&h, "edit.undo", json!({}));
        }
        stats(v)
    };
    let with_keys = time(&keyed);
    let without = time(&fresh);
    println!(
        "MEASURE {}",
        json!({"what": "keyAdd200", "keyedPegs": keyed.len(), "withTheirKeys": with_keys, "newPegsWithoutKeys": without})
    );
}

/// Ruling F-30 item 5: the revision log's budget accounting (`OpenProject::fit_log_budget`, which sums every kept
/// record's weight at each commit) on a log of 10,000 records: 10,050 renames, then the mean of 100 calls.
#[test]
#[ignore = "release measurement"]
fn log_budget_accounting_at_ten_thousand_records() {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(120) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let bob = ok(&h, "element.get", json!({ "elementId": BOB }))["id"].clone();
    for i in 0..10_050 {
        ok(&h, "element.rename", json!({ "elementId": bob, "name": if i % 2 == 0 { "Bobby" } else { "Bob" } }));
    }
    let (records, each) = tt_executor::hooks::log_budget_time(&h, 100).unwrap();
    println!(
        "MEASURE {}",
        json!({"what": "logBudgetAccounting", "records": records, "meanMs": each.as_secs_f64() * 1000.0})
    );
    assert!(records >= 10_000, "{records}");
}

/// The plan's scene (`TT_BUDGETS_SCENE`) open, with its 200 keyed pegs and 200 new pegs without keys (F-32's two
/// cases); `None` (and a skipped line) when the scene is not given.
fn plan_scene(what: &str) -> Option<(ExecutorHandle, Vec<Value>, Vec<Value>)> {
    let Ok(path) = std::env::var("TT_BUDGETS_SCENE") else {
        println!("MEASURE {}", json!({"what": what, "skipped": "TT_BUDGETS_SCENE unset"}));
        return None;
    };
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(600) }).unwrap();
    let opened = ok(&h, "project.open", json!({"path": path, "onUnsaved": "fail"}));
    if let Some(job) = opened.get("jobId").and_then(Value::as_str) {
        ok(&h, "job.wait", json!({"jobId": job, "timeoutMs": 600_000}));
    }
    let list = ok(&h, "element.list", json!({}));
    let keyed: Vec<Value> = list["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "peg" && e["name"].as_str().is_some_and(|n| n.starts_with('P')))
        .map(|e| e["id"].clone())
        .collect();
    let mut fresh: Vec<Value> = Vec::new();
    for batch in 0.. {
        if fresh.len() >= 200 {
            break;
        }
        let n = (200 - fresh.len()).min(99);
        let made = ok(&h, "element.create", json!({"type": "peg", "count": n, "name": format!("Fresh{batch}")}));
        fresh.extend(made["elementIds"].as_array().unwrap().iter().cloned());
    }
    Some((h, keyed, fresh))
}

/// F-32 (ruling F-58): `anim.key.remove` on the 200 pegs at one frame, on the plan's scene, against the 200 new pegs:
/// each sample keys the frame first (not timed), then times the removal.
#[test]
#[ignore = "release measurement"]
fn key_remove_on_two_hundred_pegs() {
    let Some((h, keyed, fresh)) = plan_scene("keyRemove200") else { return };
    let time = |ids: &[Value]| {
        let mut v = Vec::new();
        for _ in 0..5 {
            ok(&h, "anim.key.add", json!({"nodeIds": ids, "frame": 401}));
            let t = Instant::now();
            ok(&h, "anim.key.remove", json!({"nodeIds": ids, "frame": 401}));
            v.push(ms(t));
        }
        stats(v)
    };
    let with_keys = time(&keyed);
    let without = time(&fresh);
    println!(
        "MEASURE {}",
        json!({"what": "keyRemove200", "keyedPegs": keyed.len(), "withTheirKeys": with_keys, "newPegsWithoutKeys": without})
    );
}

/// F-32 (ruling F-58): `anim.key.move` (one node a call) on each of the 200 pegs, from a frame keyed first (not timed)
/// to another, on the plan's scene, against the 200 new pegs: one sample a peg.
#[test]
#[ignore = "release measurement"]
fn key_move_on_two_hundred_pegs() {
    let Some((h, keyed, fresh)) = plan_scene("keyMove200") else { return };
    let time = |ids: &[Value]| {
        ok(&h, "anim.key.add", json!({"nodeIds": ids, "frame": 401}));
        let mut v = Vec::new();
        for id in ids {
            let t = Instant::now();
            ok(&h, "anim.key.move", json!({"nodeId": id, "fromFrame": 401, "toFrame": 403}));
            v.push(ms(t));
        }
        let total: f64 = v.iter().sum();
        (stats(v), total)
    };
    let (with_keys, with_total) = time(&keyed);
    let (without, without_total) = time(&fresh);
    println!(
        "MEASURE {}",
        json!({"what": "keyMove200", "keyedPegs": keyed.len(), "withTheirKeys": with_keys, "withTheirKeysTotalMs": with_total,
            "newPegsWithoutKeys": without, "newPegsTotalMs": without_total})
    );
}

/// F-32 (ruling F-58): the 1,000-key `anim.function.key.set` sequence: a new peg's rotation keyed at 1,000 frames (not
/// timed), then one `anim.function.key.set` a key, each changing its value, on the plan's scene.
#[test]
#[ignore = "release measurement"]
fn function_key_set_sequence_on_a_thousand_keys() {
    let Some((h, _, fresh)) = plan_scene("functionKeySet1000") else { return };
    let peg = fresh[0].clone();
    for f in 1..=1000 {
        ok(&h, "anim.key.add", json!({"nodeIds": [peg], "frame": f, "channels": ["rotation"]}));
    }
    let mut v = Vec::new();
    for f in 1..=1000 {
        let t = Instant::now();
        ok(
            &h,
            "anim.function.key.set",
            json!({"nodeId": peg, "channel": "rotation", "frame": f, "value": f64::from(f) * 0.5}),
        );
        v.push(ms(t));
    }
    let total: f64 = v.iter().sum();
    println!("MEASURE {}", json!({"what": "functionKeySet1000", "keys": 1000, "calls": stats(v), "totalMs": total}));
}

/// Ruling F-59 item 3: the undo and the redo of `anim.key.add`, `anim.key.remove` (200 pegs at one frame) and
/// `anim.key.move` (one node a call, 50 pegs) beside the commands themselves, on the plan's scene, the keyed pegs and the
/// new ones: an undo or a redo of a key edit costs about what the edit costs.
#[test]
#[ignore = "release measurement"]
fn key_edit_undo_and_redo_on_two_hundred_pegs() {
    let Some((h, keyed, fresh)) = plan_scene("keyEditUndoRedo") else { return };
    let timed = |id: &str, params: Value| {
        let t = Instant::now();
        ok(&h, id, params);
        ms(t)
    };
    let mut out = serde_json::Map::new();
    for (case, ids) in [("withTheirKeys", &keyed), ("newPegsWithoutKeys", &fresh)] {
        let (mut add, mut add_undo, mut add_redo) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..5 {
            add.push(timed("anim.key.add", json!({"nodeIds": ids, "frame": 401})));
            add_undo.push(timed("edit.undo", json!({})));
            add_redo.push(timed("edit.redo", json!({})));
            ok(&h, "edit.undo", json!({}));
        }
        let (mut remove, mut remove_undo, mut remove_redo) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..5 {
            ok(&h, "anim.key.add", json!({"nodeIds": ids, "frame": 401}));
            remove.push(timed("anim.key.remove", json!({"nodeIds": ids, "frame": 401})));
            remove_undo.push(timed("edit.undo", json!({})));
            remove_redo.push(timed("edit.redo", json!({})));
        }
        ok(&h, "anim.key.add", json!({"nodeIds": ids, "frame": 401}));
        let (mut mv, mut mv_undo, mut mv_redo) = (Vec::new(), Vec::new(), Vec::new());
        for id in ids.iter().take(50) {
            mv.push(timed("anim.key.move", json!({"nodeId": id, "fromFrame": 401, "toFrame": 403})));
            mv_undo.push(timed("edit.undo", json!({})));
            mv_redo.push(timed("edit.redo", json!({})));
        }
        out.insert(
            case.to_owned(),
            json!({
                "add": stats(add), "addUndo": stats(add_undo), "addRedo": stats(add_redo),
                "remove": stats(remove), "removeUndo": stats(remove_undo), "removeRedo": stats(remove_redo),
                "movePerCall": stats(mv), "moveUndo": stats(mv_undo), "moveRedo": stats(mv_redo),
            }),
        );
    }
    println!("MEASURE {}", json!({"what": "keyEditUndoRedo", "pegs": keyed.len(), "cases": out}));
}

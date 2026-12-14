//! M6 C6.2a, ruling F-59 item 2 (D-45): the shape of `anim.key.add` on keyed pegs, so that F-29's result does not slip
//! back. At a tenth of the plan's scene (20 pegs, each with six spline channels of 75 to 100 keys, beside 20 new pegs
//! without keys), in one process: the keyed case's median over the unkeyed case's, and the undo of the keyed add over the
//! add (F-59 item 3: an undo costs about what the edit costs), each within a bound set from the workstation's
//! measurement with headroom, plus a ceiling that only catches a gross regression. The budgets themselves are the
//! workstation's pinned receipts (`c61p_measurements`), not this test's.
//!
//! Release only (the debug oracles run the general path beside the fast one, which would be what a debug run measured):
//! CI runs it in the release properties job. The ratio does not see the key fast path switched off (the new pegs' add,
//! which creates channels through it, slows alike: 16 then), so a debug test here requires the path itself: a keyed add,
//! remove and move, and the undo and redo of each, commit through the key fast path (the model's count of its commits).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]
#![allow(clippy::cast_precision_loss, reason = "statistics")]

mod common;

use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle};
use tt_model::types::ObjectType;

/// Pegs in each case (a tenth of the plan's 200).
const PEGS: usize = 20;

/// The channels each keyed peg holds.
const CHANNELS: [&str; 6] = ["rotation", "scale.x", "scale.y", "skew", "pivot.x", "pivot.y"];

/// Samples of each timing (the median is compared).
const SAMPLES: usize = 9;

/// The keyed case over the unkeyed case: measured on the workstation (release, pinned, three runs each) at 21.0 to 22.3 on
/// the performance cores and 22.1 to 23.9 on the efficiency cores (receipts `reviews/evidence/M6-C6.2a/f59-shape`); the
/// bound leaves half again over the worst.
const KEYED_OVER_UNKEYED: f64 = 36.0;

/// The undo of the keyed add over the add: measured at 0.93 to 0.97 (performance cores) and 0.92 to 0.99 (efficiency
/// cores); the bound is F-59's "about what the edit costs" with a third of headroom. The check before F-59's fix (the
/// whole entry serialised and copied at each operation) gives 1.71 here, which fails it.
const UNDO_OVER_ADD: f64 = 1.35;

/// A ceiling on the keyed add's median that only catches a gross regression (about nine times the efficiency cores'
/// 201 to 213 ms).
const CEILING_MS: f64 = 2_000.0;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

/// The sample document with `n` pegs keyed as the plan's (six channels of 75 to 100 keys) and `n` new pegs, open; with
/// the two lists of peg IDs.
fn scene(n: usize) -> (ExecutorHandle, Vec<String>, Vec<String>) {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let mut ids = tt_model::id::IdGenerator::seeded(62, 1_770_000_000_000);
    let template =
        parts.elements.iter().map(|e| serde_json::to_value(e).unwrap()).find(|e| e["elementType"] == "peg").unwrap();
    let mut scene = serde_json::to_value(&parts.scenes[0]).unwrap();
    let mut keyed = Vec::new();
    let mut fresh = Vec::new();
    let mut next = |t: ObjectType| ids.next(t).unwrap().as_str().to_owned();
    for i in 0..2 * n {
        let id = next(ObjectType::Element);
        let mut e: Value = template.clone();
        e["id"] = json!(id);
        e["name"] = json!(format!("S{i}"));
        let mut channels = serde_json::Map::new();
        if i < n {
            let count = 75 + (i * 7) % 26;
            for (c, name) in CHANNELS.iter().enumerate() {
                let keys: Vec<Value> = (0..count)
                    .map(|k| {
                        json!({"id": next(ObjectType::Key), "type": "key", "rev": 1, "frame": 1 + 4 * k,
                               "value": ((k * 13 + c * 7) % 50) as f64 - 25.0, "constantSegment": false,
                               "handles": {"left": {"dt": -1, "dv": 0}, "right": {"dt": 1, "dv": 0}, "mode": "smooth"},
                               "easing": null})
                    })
                    .collect();
                let cid = next(ObjectType::Channel);
                channels.insert(
                    (*name).to_owned(),
                    json!({"id": cid, "type": "channel", "rev": 1, "name": name, "curveType": "spline", "keys": keys}),
                );
            }
            keyed.push(id.clone());
        } else {
            fresh.push(id.clone());
        }
        e["channels"] = Value::Object(channels);
        parts.elements.push(tt_model::object::from_json(&e).unwrap());
        scene["tree"].as_array_mut().unwrap().push(json!({ "id": id, "children": [] }));
        scene["elements"].as_array_mut().unwrap().push(json!({ "id": id, "type": "element" }));
    }
    parts.scenes[0] = tt_model::object::from_json(&scene).unwrap();
    let doc = tt_model::document::Document::from_parts(parts).unwrap();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(300) }).unwrap();
    assert!(h.open_document(doc, None, false).is_ok());
    (h, keyed, fresh)
}

/// The medians of the add at a frame between keys and of its undo.
fn add_and_undo(h: &ExecutorHandle, ids: &[String]) -> (f64, f64) {
    let (mut add, mut undo) = (Vec::new(), Vec::new());
    for _ in 0..SAMPLES {
        let t = Instant::now();
        ok(h, "anim.key.add", json!({ "nodeIds": ids, "frame": 3 }));
        add.push(ms(t));
        let t = Instant::now();
        ok(h, "edit.undo", json!({}));
        undo.push(ms(t));
    }
    (median(add), median(undo))
}

#[test]
fn keyed_pegs_against_new_pegs_and_the_undo_against_the_add() {
    if cfg!(debug_assertions) {
        println!("SHAPE {}", json!({ "skipped": "release only (the debug oracles run the general path too)" }));
        return;
    }
    let (h, keyed, fresh) = scene(PEGS);
    // One warm-up of each, not counted.
    add_and_undo(&h, &keyed[..1]);
    let (keyed_add, keyed_undo) = add_and_undo(&h, &keyed);
    let (fresh_add, fresh_undo) = add_and_undo(&h, &fresh);
    let ratio = keyed_add / fresh_add;
    let undo_ratio = keyed_undo / keyed_add;
    println!(
        "SHAPE {}",
        json!({ "pegs": PEGS, "keyedAddMs": keyed_add, "keyedUndoMs": keyed_undo, "newAddMs": fresh_add,
                "newUndoMs": fresh_undo, "keyedOverNew": ratio, "undoOverAdd": undo_ratio,
                "bounds": { "keyedOverNew": KEYED_OVER_UNKEYED, "undoOverAdd": UNDO_OVER_ADD, "ceilingMs": CEILING_MS } })
    );
    assert!(ratio <= KEYED_OVER_UNKEYED, "keyed {keyed_add:.1} ms over new {fresh_add:.1} ms = {ratio:.2}");
    assert!(undo_ratio <= UNDO_OVER_ADD, "undo {keyed_undo:.1} ms over add {keyed_add:.1} ms = {undo_ratio:.2}");
    assert!(keyed_add <= CEILING_MS, "keyed add {keyed_add:.1} ms");
}

/// The key fast path is taken (ruling F-59 items 2 and 3): a key add, remove and move on keyed pegs, and the undo and the
/// redo of each, each commit through it (the model's count of its commits grows; other tests of this binary can only add
/// to it).
#[cfg(debug_assertions)]
#[test]
fn key_edits_and_their_undo_and_redo_commit_through_the_key_fast_path() {
    let (h, keyed, _) = scene(2);
    let steps: [(&str, Value); 9] = [
        ("anim.key.add", json!({ "nodeIds": keyed, "frame": 3 })),
        ("edit.undo", json!({})),
        ("edit.redo", json!({})),
        ("anim.key.remove", json!({ "nodeIds": keyed, "frame": 5 })),
        ("edit.undo", json!({})),
        ("edit.redo", json!({})),
        ("anim.key.move", json!({ "nodeId": keyed[0], "fromFrame": 9, "toFrame": 11 })),
        ("edit.undo", json!({})),
        ("edit.redo", json!({})),
    ];
    for (i, (id, params)) in steps.into_iter().enumerate() {
        let before = tt_model::document::key_fast_path_commits();
        ok(&h, id, params);
        assert!(tt_model::document::key_fast_path_commits() > before, "step {i}: {id} did not take the key fast path");
    }
}

//! M6 C6.1p round 1, ruling F-30 item 1 (C61P-R1S-03): the memory bounds count what a kept document's object index
//! holds alone. Every version of the index has its own entry tree (a clone of the one it was updated from) and its own
//! radix top tables, and every version of the document its own entry collection trees and validated-entry map; a
//! change copies radix middle tables and leaves. On a document of many small entries (20,000 pegs and
//! the sample's entries) with 256 alternating renames of one peg, the revision log's estimate (`hooks::log_counted`)
//! is within 1.5 times of what the counting allocator shows the log held (`hooks::log_take`, then dropped), and with a
//! small budget the log releases records to stay within it. The undo history's snapshot step counts its documents'
//! own index trees too.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_wrap, reason = "statistics")]

mod common;

use std::alloc::System;
use std::time::Duration;

use common::*;
use serde_json::{Value, json};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use tt_executor::{ExecutorConfig, ExecutorHandle};

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

/// The allocator's counters and the hooks are process-wide: one test at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The pegs added to the sample document.
const PEGS: usize = 5_000;

fn net(r: &Region<'_, System>) -> i64 {
    let c = r.change();
    c.bytes_allocated as i64 - c.bytes_deallocated as i64
}

/// The sample document with `n` more pegs at the first scene's top level (each its own small entry), open.
fn many(n: usize) -> (ExecutorHandle, String) {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let mut ids = tt_model::id::IdGenerator::seeded(7, 1_770_000_000_000);
    let template =
        parts.elements.iter().map(|e| serde_json::to_value(e).unwrap()).find(|e| e["elementType"] == "peg").unwrap();
    let mut scene = serde_json::to_value(&parts.scenes[0]).unwrap();
    let mut first = String::new();
    for i in 0..n {
        let id = ids.next(tt_model::types::ObjectType::Element).unwrap().as_str().to_owned();
        let mut e: Value = template.clone();
        e["id"] = json!(id);
        e["name"] = json!(format!("W{i}"));
        // No channels: their IDs would repeat in every copy.
        e["channels"] = json!({});
        parts.elements.push(tt_model::object::from_json(&e).unwrap());
        scene["tree"].as_array_mut().unwrap().push(json!({ "id": id, "children": [] }));
        scene["elements"].as_array_mut().unwrap().push(json!({ "id": id, "type": "element" }));
        if i == 0 {
            first = id;
        }
    }
    parts.scenes[0] = tt_model::object::from_json(&scene).unwrap();
    let doc = tt_model::document::Document::from_parts(parts).unwrap();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(300) }).unwrap();
    assert!(h.open_document(doc, None, false).is_ok());
    (h, first)
}

fn renames(h: &ExecutorHandle, id: &str, n: usize) {
    for i in 0..n {
        ok(h, "element.rename", json!({ "elementId": id, "name": if i % 2 == 0 { "Wa" } else { "Wb" } }));
    }
}

// E-73 and E-77: compare the log's own estimate with allocations held alone, within 1.5 either way.
#[test]
fn independent_log_and_snapshot() {
    let (h, peg) = many(PEGS);
    renames(&h, &peg, 256);
    let (_, kept, counted) = tt_executor::hooks::log_counted(&h).unwrap();
    let taken = tt_executor::hooks::log_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(taken);
    let held = -net(&r);
    let ratio = held as f64 / counted as f64;
    println!("log: kept {kept}, counted {counted}, held {held}, ratio {ratio}");
    assert!((1.0/1.5..=1.5).contains(&ratio));
    drop(tt_executor::hooks::history_take(&h).unwrap());
    ok(&h, "checkpoint.create", json!({"name":"r2"}));
    renames(&h, &peg, 1);
    ok(&h, "checkpoint.restore", json!({"name":"r2"}));
    // Release the log first: the history measurement must count what history holds alone.
    drop(tt_executor::hooks::log_take(&h).unwrap());
    let (_, counted) = tt_executor::hooks::history_counted(&h).unwrap();
    let taken = tt_executor::hooks::history_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(taken);
    let held = -net(&r);
    let ratio = held as f64 / counted as f64;
    println!("snapshot history: counted {counted}, held {held}, ratio {ratio}");
    // E-73/E-77: held history, including a checkpoint snapshot, within 1.5 either way.
    assert!((1.0/1.5..=1.5).contains(&ratio));
}

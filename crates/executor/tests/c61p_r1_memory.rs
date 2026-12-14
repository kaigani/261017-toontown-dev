//! M6 C6.1p round 1 review: memory accounting (`test-hooks` only).
#![cfg(feature = "test-hooks")]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    missing_docs,
    reason = "review"
)]
mod common;
use common::*;
use serde_json::json;
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::alloc::System;
#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;
#[test]
fn four_hundred_medium_entry_replacements_account_for_held_memory() {
    let h = fixture();
    let id = first(&h, "element");
    ok(&h, "element.note.set", json!({"elementId":id,"text":"warm"}));
    let (_, _, l0) = tt_executor::hooks::log_counted(&h).unwrap();
    let (_, h0) = tt_executor::hooks::history_counted(&h).unwrap();
    let r = Region::new(GLOBAL);
    for i in 0..400 {
        ok(&h, "element.note.set", json!({"elementId":id,"text":format!("{i:04}{}","x".repeat(5000))}));
    }
    let c = r.change();
    let held = c.bytes_allocated as i64 - c.bytes_deallocated as i64;
    let (records, kept, l1) = tt_executor::hooks::log_counted(&h).unwrap();
    let (_, h1) = tt_executor::hooks::history_counted(&h).unwrap();
    let estimate = l1.saturating_sub(l0) + h1.saturating_sub(h0);
    let ratio = held as f64 / estimate as f64;
    println!(
        "400 replacements: held={held} log={l1} history={h1} estimate_growth={estimate} ratio={ratio} records={records} snapshots={kept}"
    );
    assert!(l1 <= 256 * 1024 * 1024, "E-73 revision log bound: {l1}");
    assert!((1.0 / 1.5..=1.5).contains(&ratio), "E-73/E-77 held/estimated={ratio}");
    let taken = tt_executor::hooks::history_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(taken);
    let c = r.change();
    let freed = c.bytes_deallocated as i64 - c.bytes_allocated as i64;
    let ratio = freed as f64 / h1 as f64;
    println!("history freed={freed} estimate={h1} ratio={ratio}");
    assert!((1.0 / 1.5..=1.5).contains(&ratio), "history held/estimated={ratio}");
}

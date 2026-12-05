//! C6.2a round 1 (reviewer): the typed estimate against what is held (`test-hooks`).
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::alloc::System;
#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;
#[test]
fn typed_key_estimates_after_200_additions() {
    let h = fixture();
    let mut nodes = Vec::new();
    for i in 0..50 {
        let n = ok(&h, "element.create", json!({"type":"peg","name":format!("Memory{i}")}))["elementIds"][0]
            .as_str()
            .unwrap()
            .to_owned();
        ok(
            &h,
            "anim.function.set",
            json!({"nodeId":n,"channel":"rotation","keys":[{"frame":1,"value":0},{"frame":48,"value":90}]}),
        );
        nodes.push(n);
    }
    for i in 0..200 {
        ok(&h, "anim.key.add", json!({"nodeIds":[nodes[i%50]],"frame":2+i/50,"channels":["rotation"]}));
    }
    let (_, _, log_counted) = tt_executor::hooks::log_counted(&h).unwrap();
    let log = tt_executor::hooks::log_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(log);
    let c = r.change();
    let log_held = c.bytes_deallocated as i64 - c.bytes_allocated as i64;
    // Release revision log before measuring history's own held allocations (E-73/E-77).
    let (_, history_counted) = tt_executor::hooks::history_counted(&h).unwrap();
    let history = tt_executor::hooks::history_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(history);
    let c = r.change();
    let history_held = c.bytes_deallocated as i64 - c.bytes_allocated as i64;
    let lr = log_held as f64 / log_counted as f64;
    let hr = history_held as f64 / history_counted as f64;
    println!(
        "log counted={log_counted} held={log_held} ratio={lr}; history counted={history_counted} held={history_held} ratio={hr}"
    );
    // E-73 and E-77: each own estimate within 1.5 times the counting allocator.
    assert!((1.0 / 1.5..=1.5).contains(&lr) && (1.0 / 1.5..=1.5).contains(&hr), "log ratio={lr}, history ratio={hr}");
}

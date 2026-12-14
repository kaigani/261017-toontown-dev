//! Mutation-only probe: F-30 item 3 requires internal inside an atomic batch to remain observable.
#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value,json};
fn internal(v: &Value) -> bool {
    match v {
        Value::Object(m) => m.get("code").and_then(Value::as_str) == Some("internal") || m.values().any(internal),
        Value::Array(a) => a.iter().any(internal),
        _ => false,
    }
}
#[test]
#[ignore = "requires deliberate stale deleted-shard mutation"]
fn deletion_only_inside_atomic_batch_carries_internal() {
    let h = fixture();
    let id = first(&h, "element");
    let e = batch(&h,json!({"label":"R2 delete","atomic":true,"steps":[{"id":"element.delete","params":{"elementIds":[id]}}]}));
    println!("{e:?}");
    // F-30 item 3: the deliberately corrupted candidate must be refused with internal even inside a batch.
    assert!(internal(&json!({"result":e.result,"error":e.error,"steps":e.steps})));
}

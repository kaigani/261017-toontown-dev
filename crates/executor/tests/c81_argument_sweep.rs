//! M8 C8.1a argument sweep (rulings E-21, E-29, E-33, E-38; plan §8): every implemented sound command, called with the
//! boundary arguments of `c72/sweep.rs` on the sample, on the sample with its sound element locked, and with the sound
//! element editor open and holding an edit; each answers with a result or a structured error other than `internal`, and
//! the engine keeps answering. Builder-owned; in `check properties`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    missing_docs,
    dead_code,
    reason = "test"
)]

mod common;

#[path = "c72/support.rs"]
mod support;

#[path = "c72/sweep.rs"]
mod sweep;

use common::*;
use serde_json::{Value, json};
use sweep::sweep;
use tt_executor::ExecutorHandle;

const LIKELY: &str = "scene:\"Intro\"/element:\"Dialogue\"";
const PLACEMENT: &str = "scene:\"Intro\"/element:\"Dialogue\"/placement:#1";
const MISSING: &str = "scene:#99";

/// Every implemented sound command (M8 C8.1a: the placement kernel, then design note 1's decode, assets, reads and
/// one-shot playback).
fn commands() -> Vec<&'static str> {
    let registry = tt_executor::registry().unwrap();
    let ids: Vec<&str> = registry
        .entries()
        .filter(|e| e.spec.id.starts_with("sound."))
        .filter(|e| !matches!(e.status(), tt_registry::Status::NotImplemented { .. }))
        .map(|e| e.spec.id)
        .collect();
    assert_eq!(ids.len(), 40, "{ids:?}");
    ids
}

fn references() -> Vec<String> {
    [MISSING, "scene:#1/element:#99", LIKELY, PLACEMENT, "scene:\"Intro\"/element:\"Bob\"", "asset:\"line1.wav\""]
        .map(str::to_owned)
        .into()
}

fn given(name: &str) -> Option<Vec<Value>> {
    Some(match name {
        "placementId" | "selectedPlacementId" => vec![json!(PLACEMENT)],
        "points" => vec![json!([{ "time": 0.25, "level": 0.5 }]), json!([])],
        "stopFrame" => vec![json!("natural"), json!(4)],
        _ => return None,
    })
}

fn locked() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "element.lock.set", json!({ "elementIds": [LIKELY], "locked": true }));
    h
}

fn editing() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "sound.editor.open", json!({ "elementId": LIKELY }));
    ok(&h, "sound.envelope.clear", json!({ "placementId": PLACEMENT }));
    h
}

#[test]
fn every_c81a_command_answers_every_boundary_call_and_the_engine_stays_alive() {
    sweep(&commands(), &[("sample", fixture()), ("locked", locked()), ("editing", editing())], &|_, _| {});
}

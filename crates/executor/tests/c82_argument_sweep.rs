//! M8 C8.2a argument sweep (rulings E-21, E-29, E-33, E-38; plan §8): every implemented lip-sync command, called with
//! the boundary arguments of `c72/sweep.rs` on the sample, on the sample with its sound element locked, and with the
//! sound element editor open and holding an edit; each answers with a result or a structured error other than
//! `internal`, and the engine keeps answering. Builder-owned; in `check properties`.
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
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const MISSING: &str = "scene:#99";

/// Every implemented lip-sync command (M8 C8.2a; the detector's commands wait for design note 3).
fn commands() -> Vec<&'static str> {
    let registry = tt_executor::registry().unwrap();
    let ids: Vec<&str> = registry
        .entries()
        .filter(|e| e.spec.id.starts_with("lipsync."))
        .filter(|e| !matches!(e.status(), tt_registry::Status::NotImplemented { .. }))
        .map(|e| e.spec.id)
        .collect();
    assert_eq!(ids.len(), 10, "{ids:?}");
    ids
}

fn references() -> Vec<String> {
    [MISSING, "scene:#1/element:#99", LIKELY, PLACEMENT, BOB, "asset:\"line1.wav\""].map(str::to_owned).into()
}

fn given(name: &str) -> Option<Vec<Value>> {
    Some(match name {
        "placementId" => vec![json!(PLACEMENT)],
        "soundElementId" => vec![json!(LIKELY)],
        "drawingElementId" => vec![json!(BOB)],
        "mouths" => vec![json!("ABCD"), json!(["A", "X"]), json!(""), json!("abc")],
        "mapping" => vec![json!({ "A": "1", "B": null }), json!({}), json!({ "X": "nothing" })],
        "drawing" => vec![json!("2"), json!(null), json!("nothing")],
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
    ok(&h, "lipsync.mouth.set", json!({ "elementId": LIKELY, "startFrame": 2, "mouth": "G" }));
    h
}

#[test]
fn every_c82a_command_answers_every_boundary_call_and_the_engine_stays_alive() {
    sweep(&commands(), &[("sample", fixture()), ("locked", locked()), ("editing", editing())], &|_, _| {});
}

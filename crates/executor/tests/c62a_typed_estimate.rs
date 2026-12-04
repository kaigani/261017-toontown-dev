//! M6 C6.2a, ruling F-58: the typed estimate of an entry (`crate::heap::entry`: the typed value walked, nothing
//! serialised) against what the counting allocator shows the entry holds, and against the JSON estimate it replaced
//! (`heap::entry_json`), on the fixtures of the memory tests (`c52a_history_size`'s crowded drawing, `c61p_r1_memory`'s
//! long note, `c61p_r2_memory`'s and `c61p_index_weight`'s many small pegs, the sample document's every entry kind) and,
//! in release with `TT_BUDGETS_SCENE`, on the plan's keyed pegs and the revision log after key edits on them.
//!
//! An entry is held as the document keeps it, in its own `Arc`, beside another version of it as the memory bounds count
//! it (the versions share their object IDs' text): parsed by the input path (as a project opens, and as a general
//! commit stages it) and cloned (as revision stamping commits every entry, and as the key fast path stages an
//! element). E-73 and E-77 ask the estimate within 1.5 times of the held bytes either way; each line prints the
//! held bytes over the typed estimate and the typed estimate over the JSON estimate.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_wrap, clippy::cast_sign_loss, reason = "statistics")]

mod common;

use std::alloc::System;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use serde_json::{Value, json};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use tt_executor::{ExecutorConfig, ExecutorHandle};
use tt_model::document::{Document, EntryKey};
use tt_model::entities::ModelObject;
use tt_model::validate::Check;

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

/// The allocator's counters are process-wide: one test at a time.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

const D: &str = "dr_01K742SG0KKMCAP9X1E6Z5P4SW";

fn net(r: &Region<'_, System>) -> i64 {
    let c = r.change();
    c.bytes_allocated as i64 - c.bytes_deallocated as i64
}

/// What one entry holds alone in its own `Arc` beside another version of it (as the revision log and the history keep
/// an entry's versions: the document's revision stamping clones each committed entry, so versions share their object
/// IDs' text): parsed from its JSON by the input path (freed when dropped beside its clone), and cloned from that
/// (allocated beside the parsed one).
fn held<T: ModelObject + Check>(json: &Value) -> (usize, usize) {
    let parsed: Arc<T> = Arc::new(tt_model::object::from_json::<T>(json).unwrap());
    let r = Region::new(GLOBAL);
    let cloned: Arc<T> = Arc::new(T::clone(&parsed));
    let clone = net(&r);
    let r = Region::new(GLOBAL);
    drop(parsed);
    let loaded = -net(&r);
    drop(cloned);
    (loaded as usize, clone as usize)
}

/// One kind's sums over a document's entries.
#[derive(Default)]
struct Sums {
    entries: usize,
    parsed: usize,
    cloned: usize,
    typed: usize,
    json: usize,
}

fn kind(k: &EntryKey) -> &'static str {
    match k {
        EntryKey::Project => "project",
        EntryKey::Library => "library",
        EntryKey::Palette(_) => "palette",
        EntryKey::Bank(_) => "bank",
        EntryKey::Drawing(_) => "drawing",
        EntryKey::Scene(_) => "scene",
        EntryKey::Element(_) => "element",
    }
}

/// Every entry of `doc` that `keep` selects, weighed four ways, summed by kind. The estimates count the entry's key
/// beside the entry (its place in the document's collection), which the held bytes add here.
fn weigh(doc: &Document, keep: impl Fn(&EntryKey) -> bool) -> BTreeMap<&'static str, Sums> {
    use tt_model::entities::{drawing::Drawing, element::Element, library::Library, palette::Palette};
    use tt_model::entities::{drawing::DrawingBank, project::Project, scene::Scene};
    let mut out: BTreeMap<&'static str, Sums> = BTreeMap::new();
    for k in doc.entry_keys().iter().filter(|k| keep(k)) {
        let json = doc.entry_raw_json(k).unwrap();
        let (parsed, cloned) = match k {
            EntryKey::Project => held::<Project>(&json),
            EntryKey::Library => held::<Library>(&json),
            EntryKey::Palette(_) => held::<Palette>(&json),
            EntryKey::Bank(_) => held::<DrawingBank>(&json),
            EntryKey::Drawing(_) => held::<Drawing>(&json),
            EntryKey::Scene(_) => held::<Scene>(&json),
            EntryKey::Element(_) => held::<Element>(&json),
        };
        let (typed, as_json) = tt_executor::hooks::entry_estimates(doc, k);
        let key = std::mem::size_of::<EntryKey>();
        let s = out.entry(kind(k)).or_default();
        s.entries += 1;
        s.parsed += parsed + key;
        s.cloned += cloned + key;
        s.typed += typed;
        s.json += as_json;
    }
    out
}

/// Prints each kind's line and requires the typed estimate within 1.5 times of the held bytes, parsed and cloned.
fn report(fixture: &str, sums: &BTreeMap<&'static str, Sums>, misses: &mut Vec<String>) {
    for (kind, s) in sums {
        let parsed = s.parsed as f64 / s.typed as f64;
        let cloned = s.cloned as f64 / s.typed as f64;
        let json = s.typed as f64 / s.json as f64;
        println!(
            "F58 {}",
            json!({"fixture": fixture, "kind": kind, "entries": s.entries, "heldParsed": s.parsed,
                "heldCloned": s.cloned, "typed": s.typed, "json": s.json,
                "heldParsedOverTyped": (parsed * 1000.0).round() / 1000.0,
                "heldClonedOverTyped": (cloned * 1000.0).round() / 1000.0,
                "typedOverJson": (json * 1000.0).round() / 1000.0,
                "heldParsedOverJson": ((s.parsed as f64 / s.json as f64) * 1000.0).round() / 1000.0})
        );
        if !(1.0 / 1.5..=1.5).contains(&parsed) || !(1.0 / 1.5..=1.5).contains(&cloned) {
            misses.push(format!(
                "{fixture} {kind}: held {} B parsed, {} B cloned; typed {} B",
                s.parsed, s.cloned, s.typed
            ));
        }
    }
}

/// `c52a_history_size`'s crowded drawing: the sample with `n` simple strokes in drawing `D`.
fn crowded(n: usize) -> Document {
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
    Document::from_parts(parts).unwrap()
}

/// `c61p_r2_memory`'s and `c61p_index_weight`'s document: the sample with `n` channel-less pegs.
fn pegs(n: usize) -> Document {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let mut ids = tt_model::id::IdGenerator::seeded(7, 1_770_000_000_000);
    let template =
        parts.elements.iter().map(|e| serde_json::to_value(e).unwrap()).find(|e| e["elementType"] == "peg").unwrap();
    let mut scene = serde_json::to_value(&parts.scenes[0]).unwrap();
    for i in 0..n {
        let id = ids.next(tt_model::types::ObjectType::Element).unwrap().as_str().to_owned();
        let mut e: Value = template.clone();
        e["id"] = json!(id);
        e["name"] = json!(format!("W{i}"));
        e["channels"] = json!({});
        parts.elements.push(tt_model::object::from_json(&e).unwrap());
        scene["tree"].as_array_mut().unwrap().push(json!({ "id": id, "children": [] }));
        scene["elements"].as_array_mut().unwrap().push(json!({ "id": id, "type": "element" }));
    }
    parts.scenes[0] = tt_model::object::from_json(&scene).unwrap();
    Document::from_parts(parts).unwrap()
}

/// `c61p_r1_memory`'s element: the sample's first element with a note of about 5,000 characters.
fn long_note() -> (Document, EntryKey) {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let mut e = serde_json::to_value(&parts.elements[0]).unwrap();
    e["note"] = json!(format!("0399{}", "x".repeat(5000)));
    parts.elements[0] = tt_model::object::from_json(&e).unwrap();
    let key = EntryKey::Element(parts.elements[0].id().clone());
    (Document::from_parts(parts).unwrap(), key)
}

#[test]
fn the_typed_estimate_holds_within_1_5_times_of_the_allocator_on_the_memory_tests_fixtures() {
    let _serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut misses = Vec::new();
    let sample = Document::from_parts(tt_model::fixture::sample_parts(1).unwrap()).unwrap();
    report("sample (every entry kind)", &weigh(&sample, |_| true), &mut misses);
    let drawing = EntryKey::Drawing(tt_model::id::Id::parse(D).unwrap());
    report("c52a crowded drawing (1,000 strokes)", &weigh(&crowded(1_000), |k| *k == drawing), &mut misses);
    report("c52a crowded drawing (2,000 strokes)", &weigh(&crowded(2_000), |k| *k == drawing), &mut misses);
    let (doc, note) = long_note();
    report("c61p_r1 element with a 5,000-character note", &weigh(&doc, |k| *k == note), &mut misses);
    let sample_keys = sample.entry_keys();
    report(
        "c61p_r2 / index_weight pegs (5,000 channel-less)",
        &weigh(&pegs(5_000), |k| matches!(k, EntryKey::Element(_)) && !sample_keys.contains(k)),
        &mut misses,
    );
    assert!(misses.is_empty(), "outside 1.5 times: {misses:#?}");
}

/// The plan's scene (`TT_BUDGETS_SCENE`): its keyed pegs weighed, then the revision log after eight key adds on the 200
/// pegs (each commit replaces the 200 elements; the log keeps the replaced ones, made by the key fast path) counted
/// against what the allocator shows it held.
#[test]
#[ignore = "release measurement on the plan's scene"]
fn the_typed_estimate_on_the_plans_keyed_pegs_and_the_log_after_key_edits() {
    let _serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Ok(path) = std::env::var("TT_BUDGETS_SCENE") else {
        println!("F58 {}", json!({"skipped": "TT_BUDGETS_SCENE unset"}));
        return;
    };
    let loaded = tt_persist::load(
        std::path::Path::new(&path),
        &tt_persist::LoadOptions { read_only: true, ..Default::default() },
    )
    .unwrap();
    let doc = loaded.doc;
    let keyed = |k: &EntryKey| match k {
        EntryKey::Element(id) => doc.element(id).is_some_and(|e| {
            let v = serde_json::to_value(e).unwrap();
            v["elementType"] == "peg" && v["name"].as_str().is_some_and(|n| n.starts_with('P'))
        }),
        _ => false,
    };
    let mut misses = Vec::new();
    report("plan scene keyed pegs", &weigh(&doc, keyed), &mut misses);
    drop(doc);

    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(600) }).unwrap();
    let opened = ok(&h, "project.open", json!({"path": path, "onUnsaved": "fail"}));
    if let Some(job) = opened.get("jobId").and_then(Value::as_str) {
        ok(&h, "job.wait", json!({"jobId": job, "timeoutMs": 600_000}));
    }
    let list = ok(&h, "element.list", json!({}));
    let ids: Vec<Value> = list["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "peg" && e["name"].as_str().is_some_and(|n| n.starts_with('P')))
        .map(|e| e["id"].clone())
        .collect();
    drop(tt_executor::hooks::log_take(&h).unwrap());
    for i in 0..8 {
        ok(&h, "anim.key.add", json!({"nodeIds": ids, "frame": 401 + i}));
    }
    let (records, kept, counted) = tt_executor::hooks::log_counted(&h).unwrap();
    let taken = tt_executor::hooks::log_take(&h).unwrap();
    let r = Region::new(GLOBAL);
    drop(taken);
    let held = -net(&r);
    let ratio = held as f64 / counted as f64;
    println!(
        "F58 {}",
        json!({"fixture": "plan scene: the revision log after 8 key adds on the 200 keyed pegs", "pegs": ids.len(),
            "records": records, "kept": kept, "counted": counted, "held": held,
            "heldOverCounted": (ratio * 1000.0).round() / 1000.0})
    );
    assert!(misses.is_empty(), "outside 1.5 times: {misses:#?}");
    assert!((1.0 / 1.5..=1.5).contains(&ratio), "the log: counted {counted} B, held {held} B");
}

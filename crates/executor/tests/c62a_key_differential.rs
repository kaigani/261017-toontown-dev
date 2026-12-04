//! M6 C6.2a, design note 5 §4 (ruling F-58): the differential property test of the typed channel edit. Random
//! sequences of key operations (`anim.key.add` on one or two nodes and channel subsets, `anim.key.remove` of a frame or
//! of every key, `anim.key.move`, `anim.function.key.set` with values, handles and constant segments,
//! `anim.function.curveType.set`) on the sample's Bob (rotation, scale and velocity keys with an easing, a motion path)
//! and a new peg. Each command runs the typed edit, the model's key fast path and the keyed-elements diff; the reference
//! is the general path the old JSON edit fed (the old edit itself was replaced in step 3, not kept behind a switch):
//!
//! - every commit is checked by the oracles in the commit oracle's form (test builds, or the `commit-oracle` feature in
//!   release): the general patch path's document and commits, byte for byte, and the general diff's change records; a
//!   difference refuses the commit with `internal`, which fails the case;
//! - undoing the whole sequence gives back both elements byte for byte, and redoing it gives the final ones (the undo
//!   and redo patches);
//! - every node whose element changed has an `anim.changed` naming at least the channels whose content changed.
//!
//! 64 cases, or `PROPTEST_CASES` (256 in the release properties job, with `commit-oracle`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use proptest::prelude::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Status};
use tt_model::document::EntryKey;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

/// The channels the operations name (Bob holds rotation, scale.x, position and velocity; the peg none at first).
const CHANNELS: [&str; 5] = ["rotation", "scale.x", "scale.y", "skew", "velocity"];

#[derive(Debug, Clone)]
enum Op {
    Add { nodes: u8, frame: i64, channels: Option<Vec<usize>> },
    Remove { nodes: u8, frame: i64, all: bool },
    Move { node: u8, from: i64, to: i64 },
    Set { node: u8, channel: usize, frame: i64, value: Option<f64>, right: Option<(f64, f64)>, constant: Option<bool> },
    Curve { node: u8, channel: usize, curve: usize },
}

/// The frames the operations name: a few, so that keys meet (Bob's are at 1, 12 and 24), with a frame between them now
/// and then.
fn frame() -> impl Strategy<Value = i64> + Clone {
    prop_oneof![4 => proptest::sample::select(vec![1i64, 6, 12, 18, 24, 30]), 1 => 1i64..36]
}

fn op() -> impl Strategy<Value = Op> {
    let frame = frame();
    let channels = proptest::option::of(proptest::collection::vec(0usize..CHANNELS.len(), 1..3));
    prop_oneof![
        4 => (1u8..4, frame.clone(), channels).prop_map(|(nodes, frame, channels)| Op::Add { nodes, frame, channels }),
        2 => (1u8..4, frame.clone(), proptest::bool::weighted(0.1))
            .prop_map(|(nodes, frame, all)| Op::Remove { nodes, frame, all }),
        2 => (0u8..2, frame.clone(), frame.clone()).prop_map(|(node, from, to)| Op::Move { node, from, to }),
        3 => (
            0u8..2,
            0usize..CHANNELS.len(),
            frame.clone(),
            proptest::option::of(-90.0f64..90.0),
            proptest::option::of((0.5f64..6.0, -3.0f64..3.0)),
            proptest::option::of(any::<bool>()),
        )
            .prop_map(|(node, channel, frame, value, right, constant)| Op::Set {
                node,
                channel,
                frame,
                value: value.map(|v| (v * 4.0).round() / 4.0),
                right: right.map(|(dt, dv)| ((dt * 4.0).round() / 4.0, (dv * 4.0).round() / 4.0)),
                constant
            }),
        1 => (0u8..2, 0usize..CHANNELS.len(), 0usize..3).prop_map(|(node, channel, curve)| Op::Curve { node, channel, curve }),
    ]
}

/// The nodes a mask names (bit 0: Bob, bit 1: the peg).
fn nodes(ids: &[String; 2], mask: u8) -> Vec<String> {
    ids.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, id)| id.clone()).collect()
}

fn invocation(ids: &[String; 2], op: &Op) -> (&'static str, Value) {
    match op {
        Op::Add { nodes: m, frame, channels } => {
            let mut p = json!({ "nodeIds": nodes(ids, *m), "frame": frame });
            if let Some(c) = channels {
                p["channels"] = json!(c.iter().map(|i| CHANNELS[*i]).collect::<Vec<_>>());
            }
            ("anim.key.add", p)
        }
        Op::Remove { nodes: m, frame, all } => {
            let p = if *all {
                json!({ "nodeIds": nodes(ids, *m), "all": true })
            } else {
                json!({ "nodeIds": nodes(ids, *m), "frame": frame })
            };
            ("anim.key.remove", p)
        }
        Op::Move { node, from, to } => {
            ("anim.key.move", json!({ "nodeId": ids[usize::from(*node)], "fromFrame": from, "toFrame": to }))
        }
        Op::Set { node, channel, frame, value, right, constant } => {
            let mut p = json!({ "nodeId": ids[usize::from(*node)], "channel": CHANNELS[*channel], "frame": frame });
            if let Some(v) = value {
                p["value"] = json!(v);
            }
            if let Some((dt, dv)) = right {
                p["right"] = json!({ "dt": dt, "dv": dv });
            }
            if let Some(c) = constant {
                p["constantSegment"] = json!(c);
            }
            ("anim.function.key.set", p)
        }
        Op::Curve { node, channel, curve } => {
            let curve = ["spline", "interpolation", "velocityBased"][*curve];
            (
                "anim.function.curveType.set",
                json!({ "nodeId": ids[usize::from(*node)], "channel": CHANNELS[*channel], "curveType": curve }),
            )
        }
    }
}

/// A value without its `rev` fields (every commit, an undo and a redo included, stamps new revisions; the content is
/// what the patches restore).
fn without_revs(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.shift_remove("rev");
            m.values_mut().for_each(without_revs);
        }
        Value::Array(a) => a.iter_mut().for_each(without_revs),
        _ => {}
    }
}

/// The two elements' entries as text, byte for byte but for their revisions.
fn entries(h: &ExecutorHandle, keys: &[EntryKey; 2]) -> [String; 2] {
    let doc = h.snapshot().unwrap().unwrap();
    keys.clone().map(|k| {
        let mut v = doc.entry_raw_json(&k).unwrap();
        without_revs(&mut v);
        v.to_string()
    })
}

/// The channels whose content differs between two element entries.
fn changed_channels(before: &str, after: &str) -> BTreeSet<String> {
    let parse = |s: &str| -> BTreeMap<String, Value> {
        let v: Value = serde_json::from_str(s).unwrap();
        v["channels"].as_object().map(|m| m.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default()
    };
    let (b, a) = (parse(before), parse(after));
    b.keys().chain(a.keys()).filter(|k| b.get(*k) != a.get(*k)).cloned().collect()
}

fn case(ops: &[Op]) -> Result<(), TestCaseError> {
    let h = fixture();
    let bob = ok(&h, "element.get", json!({ "elementId": BOB }))["id"].as_str().unwrap().to_owned();
    let peg = ok(&h, "element.create", json!({ "type": "peg", "name": "Differential" }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let ids = [bob.clone(), peg.clone()];
    let keys = [
        EntryKey::Element(tt_model::id::Id::parse(&bob).unwrap()),
        EntryKey::Element(tt_model::id::Id::parse(&peg).unwrap()),
    ];
    let start = entries(&h, &keys);
    let rx = h.subscribe();
    // The steps the sequence made (each a new `documentRev`).
    let mut steps = 0usize;
    let mut now = start.clone();
    for op in ops {
        let (id, params) = invocation(&ids, op);
        let rev_before = rev(&h);
        let env = run(&h, id, params.clone());
        if env.status != Status::Ok {
            let code = env.error.as_ref().map(|e| e.code.clone()).unwrap_or_default();
            // A refusal is the command's own (no key there, a channel the node cannot have, …); `internal` is an
            // oracle's difference or a fault.
            prop_assert_ne!(code.as_str(), "internal", "{} {}: {:?}", id, params, env.error);
            continue;
        }
        if rev(&h) != rev_before {
            steps += 1;
        }
        let next = entries(&h, &keys);
        let events: Vec<Value> =
            rx.try_iter().filter(|e| e.name == "anim.changed").map(|e| e.payload.clone()).collect();
        for (i, node) in ids.iter().enumerate() {
            let changed = changed_channels(&now[i], &next[i]);
            if changed.is_empty() {
                continue;
            }
            let named: BTreeSet<String> = events
                .iter()
                .filter(|p| p["nodeIds"].as_array().is_some_and(|n| n.iter().any(|x| x == node.as_str())))
                .flat_map(|p| p["channels"].as_array().cloned().unwrap_or_default())
                .filter_map(|c| c.as_str().map(str::to_owned))
                .collect();
            prop_assert!(
                changed.is_subset(&named),
                "{} {}: channels {:?} changed on {}, anim.changed named {:?}",
                id,
                params,
                changed,
                node,
                named
            );
        }
        now = next;
    }
    let end = now.clone();
    for _ in 0..steps {
        ok(&h, "edit.undo", json!({}));
    }
    prop_assert_eq!(entries(&h, &keys), start.clone(), "undo of the whole sequence ({} steps)", steps);
    for _ in 0..steps {
        ok(&h, "edit.redo", json!({}));
    }
    prop_assert_eq!(entries(&h, &keys), end, "redo of the whole sequence");
    Ok(())
}

proptest! {
    // 64 cases, or `PROPTEST_CASES` (the release properties job: 256).
    #![proptest_config(ProptestConfig {
        cases: std::env::var_os("PROPTEST_CASES").map_or(64, |_| ProptestConfig::default().cases),
        ..ProptestConfig::default()
    })]

    #[test]
    fn random_key_operations_match_the_general_path_and_undo_exactly(ops in proptest::collection::vec(op(), 2..12)) {
        case(&ops)?;
    }
}

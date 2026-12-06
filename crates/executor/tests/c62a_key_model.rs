//! M6 C6.2a, ruling F-67 item 5 (C62A-R1S-01): the key edits against an independent editor above the model. Random
//! sequences of key operations on four channels of the sample's Bob (`anim.key.add`, `.remove`, `.move`,
//! `anim.function.key.set`, `.duplicate`, and a copy and a paste of channel keys) run on one engine; the test keeps its
//! own key list per channel, applies each accepted operation to it by the operation's documented meaning (05 §10, §15;
//! spec A lines 534-588), and writes it to a second engine by replacing the channel's whole key list with
//! `anim.function.set`. After every operation:
//!
//! - every channel evaluates alike on both engines at every frame of the node's range;
//! - each `anim.changed` the first engine announced names every channel whose values changed, and its frame range covers
//!   every frame whose value changed;
//!
//! and at the end the channels' key lists (frames and values) are the same on both. Every key is linear on an
//! `interpolation` channel, so the test's list has one meaning. 32 cases, or `PROPTEST_CASES`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]
#![allow(clippy::cast_precision_loss, clippy::cast_possible_wrap, reason = "test frames are small integers")]

mod common;

use std::collections::BTreeMap;

use common::*;
use proptest::prelude::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Status};

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const CHANNELS: [&str; 4] = ["rotation", "scale.x", "scale.y", "skew"];
/// Bob's range (the frames sampled).
const LAST: i64 = 48;

#[derive(Debug, Clone)]
enum Op {
    Add { channels: Vec<usize>, frame: i64 },
    Remove { channel: usize, frame: i64 },
    Move { channel: usize, from: i64, to: i64 },
    Set { channel: usize, frame: i64, value: f64 },
    Duplicate { channel: usize, frame: i64, to: i64 },
    CopyPaste { channel: usize, from: i64, to: i64, at: i64 },
}

/// Interior frames (the end keys at 1 and 48 stay, so no channel empties).
fn inner() -> impl Strategy<Value = i64> + Clone {
    prop_oneof![3 => proptest::sample::select(vec![6i64, 12, 18, 24, 30, 36]), 1 => 2i64..LAST]
}

fn op() -> impl Strategy<Value = Op> {
    let f = inner();
    let c = 0usize..CHANNELS.len();
    prop_oneof![
        3 => (proptest::collection::vec(c.clone(), 1..3), f.clone()).prop_map(|(channels, frame)| Op::Add { channels, frame }),
        2 => (c.clone(), f.clone()).prop_map(|(channel, frame)| Op::Remove { channel, frame }),
        2 => (c.clone(), f.clone(), f.clone()).prop_map(|(channel, from, to)| Op::Move { channel, from, to }),
        3 => (c.clone(), f.clone(), -20i32..20).prop_map(|(channel, frame, v)| Op::Set { channel, frame, value: f64::from(v) / 2.0 }),
        1 => (c.clone(), f.clone(), f.clone()).prop_map(|(channel, frame, to)| Op::Duplicate { channel, frame, to }),
        1 => (c, f.clone(), f.clone(), 1i64..30).prop_map(|(channel, a, b, at)| Op::CopyPaste { channel, from: a.min(b), to: a.max(b), at }),
    ]
}

/// A channel's keys as the test keeps them: frame → value, every key linear.
type Keys = BTreeMap<i64, f64>;

/// The value of a linear key list at a frame (held before the first key and after the last).
fn eval(keys: &Keys, f: f64) -> f64 {
    let mut prev: Option<(i64, f64)> = None;
    for (&k, &v) in keys {
        if k as f64 >= f {
            return match prev {
                Some((pk, pv)) if k as f64 > f => pv + (v - pv) * (f - pk as f64) / (k - pk) as f64,
                _ => v,
            };
        }
        prev = Some((k, v));
    }
    prev.map_or(0.0, |p| p.1)
}

fn write(h: &ExecutorHandle, channel: &str, keys: &Keys) {
    let list: Vec<Value> = keys.iter().map(|(f, v)| json!({"frame": f, "value": v, "preset": "linear"})).collect();
    ok(h, "anim.function.set", json!({"nodeId": BOB, "channel": channel, "curveType": "interpolation", "keys": list}));
}

fn samples(h: &ExecutorHandle, channel: &str) -> Vec<f64> {
    ok(h, "anim.function.sample", json!({"nodeId": BOB, "channel": channel, "from": 1, "to": LAST}))["samples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["value"].as_f64().unwrap())
        .collect()
}

fn listed(h: &ExecutorHandle, channel: &str) -> Vec<(f64, f64)> {
    ok(h, "anim.function.get", json!({"nodeId": BOB, "channel": channel}))["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k["frame"].as_f64().unwrap(), k["value"].as_f64().unwrap()))
        .collect()
}

/// The invocations of an operation on the first engine.
fn invocations(op: &Op) -> Vec<(&'static str, Value)> {
    match op {
        Op::Add { channels, frame } => vec![(
            "anim.key.add",
            json!({"nodeIds": [BOB], "frame": frame, "channels": channels.iter().map(|c| CHANNELS[*c]).collect::<Vec<_>>()}),
        )],
        Op::Remove { channel, frame } => {
            vec![("anim.key.remove", json!({"nodeIds": [BOB], "frame": frame, "channels": [CHANNELS[*channel]]}))]
        }
        Op::Move { channel, from, to } => vec![(
            "anim.key.move",
            json!({"nodeId": BOB, "fromFrame": from, "toFrame": to, "channels": [CHANNELS[*channel]]}),
        )],
        Op::Set { channel, frame, value } => vec![(
            "anim.function.key.set",
            json!({"nodeId": BOB, "channel": CHANNELS[*channel], "frame": frame, "value": value}),
        )],
        Op::Duplicate { channel, frame, to } => vec![(
            "anim.function.key.duplicate",
            json!({"nodeId": BOB, "channel": CHANNELS[*channel], "frame": frame, "toFrame": to}),
        )],
        Op::CopyPaste { channel, from, to, at } => vec![
            ("anim.channel.copy", json!({"nodeId": BOB, "channels": [CHANNELS[*channel]], "from": from, "to": to})),
            ("anim.channel.paste", json!({"nodeIds": [BOB], "frame": at, "mode": "merge"})),
        ],
    }
}

/// The operation's documented meaning on the test's lists (applied when the first engine accepted it).
fn apply(op: &Op, lists: &mut [Keys; 4]) {
    match op {
        Op::Add { channels, frame } => {
            for c in channels {
                let v = eval(&lists[*c], *frame as f64);
                lists[*c].entry(*frame).or_insert(v);
            }
        }
        Op::Remove { channel, frame } => {
            lists[*channel].remove(frame);
        }
        Op::Move { channel, from, to } => {
            if let Some(v) = lists[*channel].remove(from) {
                lists[*channel].insert(*to, v);
            }
        }
        Op::Set { channel, frame, value } => {
            if let Some(v) = lists[*channel].get_mut(frame) {
                *v = *value;
            }
        }
        Op::Duplicate { channel, frame, to } => {
            if let Some(v) = lists[*channel].get(frame).copied() {
                lists[*channel].insert(*to, v);
            }
        }
        Op::CopyPaste { channel, from, to, at } => {
            let copied: Vec<(i64, f64)> = lists[*channel].range(*from..=*to).map(|(f, v)| (*f, *v)).collect();
            if let Some(first) = copied.first().map(|c| c.0) {
                for (f, v) in copied {
                    lists[*channel].insert(at + (f - first), v);
                }
            }
        }
    }
}

fn case(ops: &[Op]) -> Result<(), TestCaseError> {
    let (a, b) = (fixture(), fixture());
    let mut lists: [Keys; 4] = std::array::from_fn(|_| BTreeMap::from([(1, 1.0), (24, 4.0), (LAST, 3.0)]));
    for h in [&a, &b] {
        for (c, name) in CHANNELS.iter().enumerate() {
            write(h, name, &lists[c]);
        }
    }
    let rx = a.subscribe();
    for op in ops {
        let before: Vec<Vec<f64>> = CHANNELS.iter().map(|c| samples(&a, c)).collect();
        let _ = rx.try_iter().count();
        let mut accepted = true;
        for (id, params) in invocations(op) {
            let env = run(&a, id, params.clone());
            if env.status != Status::Ok {
                let code = env.error.as_ref().map(|e| e.code.clone()).unwrap_or_default();
                prop_assert_ne!(code.as_str(), "internal", "{} {}: {:?}", id, params, env.error);
                accepted = false;
                break;
            }
        }
        if !accepted {
            // A refused operation changed nothing: the first engine still matches the lists.
            continue;
        }
        apply(op, &mut lists);
        let events: Vec<Value> = rx.try_iter().filter(|e| e.name == "anim.changed").map(|e| e.payload).collect();
        for (c, name) in CHANNELS.iter().enumerate() {
            write(&b, name, &lists[c]);
            let (x, y) = (samples(&a, name), samples(&b, name));
            for (i, (p, q)) in x.iter().zip(&y).enumerate() {
                prop_assert!((p - q).abs() <= 1e-9, "{:?}: {} frame {} engine {} lists {}", op, name, i + 1, p, q);
            }
            // The frames whose value this operation changed lie in an announced range naming the channel.
            let changed: Vec<i64> = x
                .iter()
                .zip(&before[c])
                .enumerate()
                .filter(|(_, (p, q))| (*p - *q).abs() > 1e-9)
                .map(|(i, _)| i as i64 + 1)
                .collect();
            if let (Some(lo), Some(hi)) = (changed.first(), changed.last()) {
                let covered = events.iter().any(|e| {
                    let named = e["channels"].as_array().is_some_and(|cs| cs.iter().any(|x| x == name));
                    let range = match (e["frames"]["from"].as_f64(), e["frames"]["to"].as_f64()) {
                        (Some(f), Some(t)) => f <= *lo as f64 && *hi as f64 <= t,
                        _ => e.get("frames").is_none(),
                    };
                    named && range
                });
                prop_assert!(covered, "{:?}: {} changed on frames {}-{}; anim.changed {:?}", op, name, lo, hi, events);
            }
        }
    }
    // The final key lists: the same frames, and values within 1e-9 (a key `anim.key.add` puts takes the evaluated value,
    // which the engine's arithmetic and the test's may round in the last digit).
    for name in CHANNELS {
        let (x, y) = (listed(&a, name), listed(&b, name));
        prop_assert_eq!(
            x.iter().map(|k| k.0).collect::<Vec<_>>(),
            y.iter().map(|k| k.0).collect::<Vec<_>>(),
            "{}: frames",
            name
        );
        for (p, q) in x.iter().zip(&y) {
            prop_assert!((p.1 - q.1).abs() <= 1e-9, "{}: the key at {} {} against {}", name, p.0, p.1, q.1);
        }
    }
    Ok(())
}

/// The case CI's random sequence found (run 47707954704, macOS): scale.x keyed to -3 at frame 24 passes through 0 at
/// frame 36, and a key added there would hold 0, outside the channel's domain (SI-101: |scale| in 0.001-1e6) that
/// `anim.function.set` refuses. `anim.key.add` refuses it alike (`anim.valueOutOfRange`), so the two engines agree.
#[test]
fn a_key_add_where_the_curve_leaves_the_domain_is_refused_and_the_engines_agree() {
    let ops = [Op::Set { channel: 1, frame: 24, value: -3.0 }, Op::Add { channels: vec![1], frame: 36 }];
    case(&ops).unwrap();
    let h = fixture();
    write(&h, "scale.x", &BTreeMap::from([(1, 1.0), (24, -3.0), (LAST, 3.0)]));
    let e = err(&h, "anim.key.add", json!({"nodeIds": [BOB], "frame": 36, "channels": ["scale.x"]}));
    assert_eq!(e.code, "anim.valueOutOfRange", "{e:?}");
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(32),
        failure_persistence: None,
        .. ProptestConfig::default()
    })]
    #[test]
    fn the_key_edits_agree_with_an_independent_editor(ops in proptest::collection::vec(op(), 1..16)) {
        case(&ops)?;
    }
}

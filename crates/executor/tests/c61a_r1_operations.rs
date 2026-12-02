#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
const P: &str = "scene:\"Intro\"/element:\"Bob-P\"";
fn count(h: &ExecutorHandle) -> usize {
    ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len()
}
fn step(h: &ExecutorHandle, cmd: &str, args: Value) -> Value {
    let n = count(h);
    let r = ok(h, cmd, args); // 05 line 1132: one undo step.
    assert_eq!(count(h), n + 1, "{cmd}");
    r
}
// 05 lines 484-487: static flip adds no keys, keyed flip writes the scale channel.
#[test]
fn static_and_key_flip_then_reset_defaults() {
    let h = fixture();
    for (axis, c) in [("horizontal", "x"), ("vertical", "y")] {
        let keys = ok(&h, "anim.key.list", json!({"nodeId":P}));
        let scale = get(&h, P)["transform"]["scale"][c].as_f64().unwrap();
        step(&h, "anim.flip.apply", json!({"nodeIds":[P],"axis":axis,"target":"static"}));
        assert_eq!(get(&h, P)["transform"]["scale"][c].as_f64().unwrap(), -scale);
        assert_eq!(ok(&h, "anim.key.list", json!({"nodeId":P})), keys);
        step(&h, "anim.flip.apply", json!({"nodeIds":[P],"axis":axis,"target":"key","frame":8}));
        let k = ok(&h, "anim.function.get", json!({"nodeId":P,"channel":format!("scale.{c}")}));
        assert!(k["keys"].as_array().unwrap().iter().any(|k| k["frame"].as_f64() == Some(8.)));
    }
    step(
        &h,
        "anim.transform.set",
        json!({"nodeIds":[P],"target":"static","position":{"x":3,"y":4,"z":2},"rotation":27,"skew":12,"pivot":{"x":2,"y":3}}),
    );
    step(&h, "anim.reset.apply", json!({"nodeIds":[P]}));
    // 05 line 639: all keys removed, static transform defaults restored.
    assert_eq!(ok(&h, "anim.key.list", json!({"nodeId":P}))["keys"], json!([]));
    let t = get(&h, P)["transform"].clone();
    assert_eq!(t["offset"], json!({"x":0.,"y":0.,"z":0.}));
    assert_eq!(t["rotation"], json!(0.));
    assert_eq!(t["skew"], json!(0.));
    assert_eq!(t["scale"], json!({"x":1.,"y":1.}));
    assert_eq!(t["pivot"], json!({"x":0.,"y":0.}));
}
// 05 line 623: proportional mapping, round at halves, later colliding key wins; command table reports counts.
#[test]
fn stretch_collisions_and_counts() {
    let h = fixture();
    ok(&h, "anim.reset.apply", json!({"nodeIds":[P]}));
    ok(&h, "element.timing.set", json!({"elementIds":[P],"duration":5}));
    ok(
        &h,
        "anim.function.set",
        json!({"nodeId":P,"channel":"rotation","keys":[{"frame":1,"value":10},{"frame":2,"value":20},{"frame":3,"value":30},{"frame":4,"value":40},{"frame":5,"value":50}]}),
    );
    let r = step(&h, "anim.stretch.apply", json!({"nodeId":P,"duration":3}));
    assert_eq!(r["mergedKeys"], json!(2));
    assert_eq!(r["movedKeys"], json!(3));
    let k = ok(&h, "anim.function.get", json!({"nodeId":P,"channel":"rotation"}));
    let pairs: Vec<_> = k["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k["frame"].as_f64().unwrap(), k["value"].as_f64().unwrap()))
        .collect();
    assert_eq!(pairs, vec![(1., 10.), (2., 30.), (3., 50.)]);
}

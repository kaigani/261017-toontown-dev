#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review tests")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
const B: &str = "scene:\"Intro\"/element:\"Bob\"";
const P: &str = "scene:\"Intro\"/element:\"Bob-P\"";
fn world(h: &ExecutorHandle) -> Value {
    ok(h,"anim.evaluate",json!({"nodeIds":[B],"frames":[10],"include":["world"]}))["frames"][0]["nodes"][0]["world"]["matrix"].clone()
}
#[test]
fn keyed_child_keeps_world_through_detach_and_attach() {
    let h = fixture();
    ok(&h, "app.frame.set", json!({"frame":10}));
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds":[P],"target":"static","rotation":31,"scale":{"x":1.7,"y":1.7},"position":{"x":2,"y":-3,"z":1}}),
    );
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds":[B],"target":"key","frame":10,"rotation":23,"position":{"x":1,"y":2,"z":0.3}}),
    );
    let q = ok(&h, "anim.peg.create", json!({"name":"Destination"}))["pegId"].clone();
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds":[q],"target":"static","rotation":-17,"scale":{"x":0.8,"y":0.8},"position":{"x":-4,"y":1,"z":-2}}),
    );
    for (cmd, args) in [
        ("anim.hierarchy.detach", json!({"nodeIds":[B],"keepWorld":true})),
        ("anim.hierarchy.attach", json!({"childIds":[B],"parentId":q,"keepWorld":true})),
    ] {
        let before = world(&h);
        ok(&h, cmd, args);
        let after = world(&h);
        // 05 line 531: keepWorld preserves the current world transform.
        for (a, b) in before.as_array().unwrap().iter().zip(after.as_array().unwrap()) {
            assert!((a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= 1e-6, "{cmd}: before={before}, after={after}");
        }
    }
}
// 05 line 1132: one undo step restores the whole document for each operation.
#[test]
fn hierarchy_undo_restores_document() {
    let h = fixture();
    let q = ok(&h, "anim.peg.create", json!({"name":"Undo Destination"}))["pegId"].clone();
    for (cmd, args) in [
        ("anim.hierarchy.detach", json!({"nodeIds":[B],"keepWorld":true})),
        ("anim.hierarchy.attach", json!({"childIds":[B],"parentId":q,"keepWorld":true})),
    ] {
        let before = h.snapshot().unwrap().unwrap();
        let hist = ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
        ok(&h, cmd, args);
        assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(), hist + 1);
        ok(&h, "edit.undo", json!({}));
        let after = h.snapshot().unwrap().unwrap();
        assert_eq!(before.entry_keys(), after.entry_keys());
        fn strip(v: &mut Value) {
            match v {
                Value::Object(o) => {
                    o.remove("rev");
                    for v in o.values_mut() {
                        strip(v)
                    }
                }
                Value::Array(a) => {
                    for v in a {
                        strip(v)
                    }
                }
                _ => (),
            }
        }
        for k in before.entry_keys() {
            let mut a = before.entry_raw_json(&k).unwrap();
            let mut b = after.entry_raw_json(&k).unwrap();
            strip(&mut a);
            strip(&mut b);
            assert_eq!(a, b, "{cmd}: {k:?}");
        }
        ok(&h, "edit.redo", json!({}));
    }
}

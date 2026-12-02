#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
const B: &str = "scene:\"Intro\"/element:\"Background\"";
const P: &str = "scene:\"Intro\"/element:\"Bob-P\"";
fn shape(h: &ExecutorHandle) -> Value {
    let nodes = ok(h, "anim.hierarchy.get", json!({}))["nodes"].as_array().unwrap().clone();
    let names: std::collections::BTreeMap<String, String> =
        nodes.iter().map(|n| (n["id"].as_str().unwrap().to_owned(), n["name"].as_str().unwrap().to_owned())).collect();
    fn clean(v: &mut Value, names: &std::collections::BTreeMap<String, String>) {
        match v {
            Value::String(s) => {
                if let Some(n) = names.get(s) {
                    *s = n.clone()
                }
            }
            Value::Array(a) => {
                for v in a {
                    clean(v, names)
                }
            }
            Value::Object(o) => {
                o.remove("rev");
                o.remove("createdAt");
                for v in o.values_mut() {
                    clean(v, names)
                }
            }
            _ => (),
        }
    }
    let mut out: Vec<Value> = nodes.iter().map(|n| get(h, n["id"].as_str().unwrap())).collect();
    for v in &mut out {
        clean(v, &names)
    }
    out.sort_by_key(|v| v["name"].as_str().unwrap().to_owned());
    let mut tree = json!(nodes);
    clean(&mut tree, &names);
    json!({"nodes":out,"tree":tree})
}
// 05 line 1430: command families produce identical documents apart from ids/revisions.
#[test]
fn three_parent_peg_routes() {
    let a = fixture();
    let b = fixture();
    let c = fixture();
    ok(&a, "anim.peg.create", json!({"wrapIds":[B],"name":"Review Parent"}));
    let p = ok(&b, "element.create", json!({"type":"peg","name":"Review Parent","above":B}))["elementIds"][0].clone();
    ok(&b, "anim.hierarchy.attach", json!({"childIds":[B],"parentId":p}));
    ok(&c, "element.parentPeg.create", json!({"elementIds":[B],"name":"Review Parent"}));
    assert_eq!(shape(&a), shape(&b));
    assert_eq!(shape(&a), shape(&c));
}
// 05 lines 528,530: specific refusal codes.
#[test]
fn cycle_and_missing_next_target() {
    let h = fixture();
    let inner = ok(&h, "anim.peg.create", json!({"name":"Inner","parentId":P}))["pegId"].clone();
    assert_eq!(err(&h, "anim.hierarchy.attach", json!({"childIds":[P],"parentId":inner})).code, "anim.hierarchyCycle");
    assert_eq!(
        err(&h, "anim.hierarchy.attach", json!({"childIds":["scene:\"Intro\"/element:\"Camera\""],"parentId":"next"}))
            .code,
        "anim.noAttachTarget"
    );
}

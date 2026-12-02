#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::Status;
// Handoff 3.7: arguments never stop the engine; refused commands are atomic (05 messages 1141-1169).
#[test]
fn malformed_and_extreme_arguments_leave_engine_answering() {
    let b = "scene:\"Intro\"/element:\"Bob\"";
    let rows = [
        ("anim.stretch.apply", json!({"nodeId":b,"duration":24}), vec!["duration", "nodeId"]),
        (
            "anim.depth.move",
            json!({"nodeIds":[b],"direction":"forward","steps":1}),
            vec!["nodeIds", "direction", "steps"],
        ),
        (
            "anim.flip.apply",
            json!({"nodeIds":[b],"axis":"horizontal","target":"static"}),
            vec!["nodeIds", "axis", "target", "frame"],
        ),
        (
            "anim.node.options.set",
            json!({"nodeIds":[b],"orientToPath":true}),
            vec!["nodeIds", "orientToPath", "role", "pivotAppliesTo"],
        ),
        ("anim.view.slot.select", json!({"viewId":"topView","slot":"other"}), vec!["viewId", "slot"]),
        ("anim.reset.apply", json!({"nodeIds":[b]}), vec!["nodeIds"]),
        ("anim.peg.create", json!({"name":"Review Peg"}), vec!["name", "parentId", "aboveId", "wrapIds"]),
    ];
    let mut failures = Vec::new();
    let mut calls = 0;
    for (cmd, base, fields) in rows {
        for field in fields {
            let mut values = vec![
                json!(0),
                json!(-1),
                json!(u64::MAX),
                json!(i64::MIN),
                json!(1e308),
                Value::Null,
                json!("unknown"),
                json!(""),
                json!([]),
                json!([b, "missing"]),
                json!({}),
                json!(true),
            ];
            if field.ends_with("Ids") {
                values.push(json!(vec![b; 4096]));
                values.push(json!(["scene:\"Intro\""]));
            }
            for value in values {
                let h = fixture();
                let before = h.snapshot().unwrap().unwrap();
                let mut args = base.clone();
                args[field] = value;
                let e = run(&h, cmd, args.clone());
                calls += 1;
                let read = run(&h, "doc.state.get", json!({}));
                if read.status != Status::Ok {
                    failures.push(format!("{cmd}/{field}: engine read failed"));
                }
                if e.status == Status::Error {
                    let after = h.snapshot().unwrap().unwrap();
                    if before.document_rev() != after.document_rev()
                        || before.entry_keys() != after.entry_keys()
                        || before
                            .entry_keys()
                            .iter()
                            .any(|k| before.entry_raw_json(k).unwrap() != after.entry_raw_json(k).unwrap())
                    {
                        failures.push(format!("{cmd}/{field}: error mutated document: {:?}", e.error));
                    }
                }
            }
        }
    }
    eprintln!("argument calls: {calls}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

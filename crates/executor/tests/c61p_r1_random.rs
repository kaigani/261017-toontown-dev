#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
fn wait(h: &ExecutorHandle, v: Value) {
    if let Some(j) = v["jobId"].as_str() {
        ok(h, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
    }
}
fn compare(h: &ExecutorHandle, step: usize) {
    let path =
        std::env::temp_dir().join(format!("c61p-random-{}.animpkg", std::process::id())).to_string_lossy().into_owned();
    wait(h, ok(h, "project.saveAs", json!({"path":path,"onExists":"overwrite"})));
    let fresh = fixture();
    ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
    wait(&fresh, ok(&fresh, "project.open", json!({"path":path})));
    let a = h.snapshot().unwrap().unwrap();
    let b = fresh.snapshot().unwrap().unwrap();
    let keys: Vec<_> = a.locations().map(|l| l.key.clone()).collect();
    let other: Vec<_> = b.locations().map(|l| l.key.clone()).collect();
    assert_eq!(keys, other, "seed 0xc61f step {step}");
    for key in keys {
        assert_eq!(a.locate(&key), b.locate(&key), "seed 0xc61f step {step} {key}");
        assert_eq!(get(h, &key), get(&fresh, &key), "seed 0xc61f step {step} {key}");
    }
    assert_eq!(
        ok(h, "doc.object.find", json!({"limit":1000})),
        ok(&fresh, "doc.object.find", json!({"limit":1000})),
        "seed 0xc61f step {step}"
    );
    ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
    let _ = std::fs::remove_file(path);
}
#[test]
fn seeded_three_hundred_commands_match_saved_fresh_engines() {
    let h = fixture();
    let mut seed = 0xc61fu64;
    for step in 1..=320 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let list = ok(&h, "element.list", json!({}));
        let els = list["elements"].as_array().unwrap();
        let id = els.get((seed >> 32) as usize % els.len().max(1)).map(|v| v["id"].clone()).unwrap_or(json!("missing"));
        let frame = (seed >> 40) % 40 + 1;
        let (cmd, p) = match (seed >> 16) % 19 {
            0 => ("element.create", json!({"type":"peg","name":format!("P{step}")})),
            1 => ("element.create", json!({"type":"drawing","name":format!("D{step}")})),
            2 => ("element.delete", json!({"elementIds":[id]})),
            3 => ("element.rename", json!({"elementId":id,"name":format!("R{step}")})),
            4 => ("element.parent.set", json!({"elementIds":[id],"parentId":els.first().map(|v|v["id"].clone())})),
            5 => ("anim.key.add", json!({"nodeIds":[id],"frame":frame})),
            6 => ("anim.key.remove", json!({"nodeIds":[id],"frame":frame})),
            7 => ("anim.path.point.add", json!({"nodeId":id,"kind":"key","frame":frame})),
            8 => (
                "draw.stroke.add",
                json!({"elementId":id,"frame":1,"createDrawing":true,"points":[{"x":0,"y":0},{"x":12,"y":3}]}),
            ),
            9 => ("edit.undo", json!({"steps":seed%4+1})),
            10 => ("edit.redo", json!({"steps":seed%4+1})),
            11 => ("checkpoint.create", json!({"name":"random"})),
            12 => ("checkpoint.restore", json!({"name":"random"})),
            13 => {
                let e = batch(
                    &h,
                    json!({"label":"Random rollback","atomic":true,"steps":[{"id":"element.rename","params":{"elementId":id,"name":format!("B{step}")}},{"id":"element.rename","params":{"elementId":"missing","name":"Fail"}}]}),
                );
                assert!(e.error.is_some());
                compare(&h, step);
                continue;
            }
            14 => {
                let found = ok(&h, "doc.object.find", json!({"type":"stroke"}));
                (
                    "draw.object.delete",
                    json!({"drawingId":found["items"][0]["id"].as_str().unwrap_or("missing/x").split('/').next(),"ids":[found["items"][0]["id"]]}),
                )
            }
            15 => {
                let found = ok(&h, "doc.object.find", json!({"type":"drawing"}));
                ("element.drawing.delete", json!({"drawingIds":[found["items"][0]["id"]],"ifInUse":"clearCells"}))
            }
            16 => ("element.drawing.create", json!({"elementId":id,"name":format!("New{step}")})),
            18 => {
                let e = batch(
                    &h,
                    json!({"label":"Random success","atomic":true,"steps":[
                        {"id":"element.rename","params":{"elementId":id,"name":format!("Good{step}")}},
                        {"id":"element.note.set","params":{"elementId":id,"text":format!("Note{step}")}}
                    ]}),
                );
                if let Some(e) = e.error {
                    assert_ne!(e.code, "internal");
                }
                if step % 10 == 0 {
                    compare(&h, step);
                }
                continue;
            }
            _ => {
                let found = ok(&h, "doc.object.find", json!({"type":"motionPoint"}));
                ("anim.path.point.remove", json!({"pointIds":[found["items"][0]["id"]]}))
            }
        };
        let e = run(&h, cmd, p);
        if let Some(e) = e.error {
            assert_ne!(e.code, "internal", "seed 0xc61f step {step} {cmd}: {e:?}");
        }
        if step % 10 == 0 {
            compare(&h, step);
        }
    }
}

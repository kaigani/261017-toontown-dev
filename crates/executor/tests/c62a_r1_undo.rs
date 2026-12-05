#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
const NODE: &str = "scene:\"Intro\"/element:\"Bob\"";
#[test]
fn undo_redo_all_entries_seed_6203() {
    let a = fixture();
    let b = fixture();
    let channels = ["rotation", "scale.x", "scale.y", "skew"];
    let mut lists: Vec<Vec<(usize, f64)>> = channels.iter().map(|_| vec![(1, 1.0), (48, 3.0)]).collect();
    for h in [&a, &b] {
        for c in channels {
            ok(
                h,
                "anim.function.set",
                json!({"nodeId":NODE,"channel":c,"curveType":"interpolation","keys":[{"frame":1,"value":1,"preset":"linear"},{"frame":48,"value":3,"preset":"linear"}]}),
            );
        }
    }
    let start = content(&a);
    let mut seed = 6203u64;
    // 05:736-744, 1256-1270: named key operations and whole-channel replacement have the same content semantics.
    for step in 0..128 {
        if step % 4 == 0 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        }
        let ci = (seed >> 32) as usize % 4;
        let c = channels[ci];
        let list = &mut lists[ci];
        match step % 4 {
            0 => {
                let v = 1.0 + 2.0 * 9.0 / 47.0;
                ok(&a, "anim.key.add", json!({"nodeIds":[NODE],"channels":[c],"frame":10}));
                list.insert(1, (10, v));
            }
            1 => {
                let v = 1.0 + (seed % 100) as f64 / 8.0;
                ok(&a, "anim.function.key.set", json!({"nodeId":NODE,"channel":c,"frame":10,"value":v}));
                list[1].1 = v;
            }
            2 => {
                ok(&a, "anim.key.move", json!({"nodeId":NODE,"channels":[c],"fromFrame":10,"toFrame":11}));
                list[1].0 = 11;
            }
            _ => {
                ok(&a, "anim.key.remove", json!({"nodeIds":[NODE],"channels":[c],"frame":11}));
                list.remove(1);
            }
        }
        let keys: Vec<Value> = list.iter().map(|(f, v)| json!({"frame":f,"value":v,"preset":"linear"})).collect();
        ok(&b, "anim.function.set", json!({"nodeId":NODE,"channel":c,"curveType":"interpolation","keys":keys}));
        for channel in channels {
            let params = json!({"nodeId":NODE,"channel":channel,"from":1,"to":48});
            let x = ok(&a, "anim.function.sample", params.clone());
            let y = ok(&b, "anim.function.sample", params);
            for (i, (x, y)) in x["samples"].as_array().unwrap().iter().zip(y["samples"].as_array().unwrap()).enumerate()
            {
                assert!(
                    (x["value"].as_f64().unwrap() - y["value"].as_f64().unwrap()).abs() <= 1e-9,
                    "seed=6203 step={step} {channel} frame={}",
                    i + 1
                );
            }
        }
    }
    for c in channels {
        assert_eq!(
            ok(&a, "anim.function.get", json!({"nodeId":NODE,"channel":c}))["keys"],
            ok(&b, "anim.function.get", json!({"nodeId":NODE,"channel":c}))["keys"]
        );
    }
    // 05:1132: each of these 128 changing commands is exactly one undo step.
    let end = content(&a);
    for _ in 0..128 {
        ok(&a, "edit.undo", json!({}));
    }
    assert_eq!(content(&a), start, "all entries restored after undo");
    for _ in 0..128 {
        ok(&a, "edit.redo", json!({}));
    }
    assert_eq!(content(&a), end, "all entries restored after redo");
}

fn content(h: &tt_executor::ExecutorHandle) -> Vec<Value> {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.shift_remove("rev");
                for x in m.values_mut() {
                    strip(x);
                }
            }
            Value::Array(a) => {
                for x in a {
                    strip(x);
                }
            }
            _ => {}
        }
    }
    let doc = h.snapshot().unwrap().unwrap();
    doc.entry_keys()
        .iter()
        .map(|k| {
            let mut v = doc.entry_raw_json(k).unwrap();
            strip(&mut v);
            v
        })
        .collect()
}

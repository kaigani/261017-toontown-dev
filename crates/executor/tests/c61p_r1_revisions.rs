#![allow(clippy::unwrap_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
fn view(h: &tt_executor::ExecutorHandle, key: &str) -> Value {
    let v = get(h, key);
    let mut own = tt_model::change::own_view_of(&v);
    own["rev"] = v["rev"].clone();
    own
}
#[test]
fn fifty_commits_ten_bases_replay_and_stale_guards() {
    let h = fixture();
    let id = ok(&h, "doc.object.resolve", json!({"refs":[BOB]}))["items"][0]["id"].as_str().unwrap().to_owned();
    let mut bases = Vec::new();
    for i in 0..50 {
        if i % 5 == 0 {
            let path = std::env::temp_dir().join(format!("c61p-revision-{}-{i}.animpkg", std::process::id()));
            let v = ok(&h, "project.saveAs", json!({"path":path,"onExists":"overwrite"}));
            if let Some(j) = v["jobId"].as_str() {
                ok(&h, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
            }
            bases.push((rev(&h), path));
        }
        ok(&h, "element.note.set", json!({"elementId":id,"text":format!("revision {i}")}));
        if i == 25 {
            let stroke = first(&h, "stroke");
            ok(&h, "doc.object.patch", json!({"targets":[stroke],"props":{"meta":{"stamp":25}}}));
        }
        if i == 20 {
            ok(&h, "element.delete", json!({"elementIds":[id]}));
            ok(&h, "edit.undo", json!({}));
        }
    }
    let now = h.snapshot().unwrap().unwrap();
    let current: BTreeMap<_, _> = now.locations().map(|l| (l.key.clone(), view(&h, &l.key))).collect();
    let mut mismatches = Vec::new();
    for (base, path) in bases {
        let mut reconstructed = BTreeMap::new();
        let fresh = fixture();
        ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
        let v = ok(&fresh, "project.open", json!({"path":path}));
        if let Some(j) = v["jobId"].as_str() {
            ok(&fresh, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
        }
        for l in fresh.snapshot().unwrap().unwrap().locations() {
            reconstructed.insert(l.key.clone(), view(&fresh, &l.key));
        }
        let diff = ok(&h, "doc.diff", json!({"sinceRev":base,"limit":1000}));
        assert_eq!(diff["truncated"], false);
        for c in diff["changes"].as_array().unwrap() {
            let key = c["id"].as_str().unwrap();
            assert_eq!(c["op"], "modified", "base {base}: {c}");
            let obj = reconstructed.get_mut(key).unwrap();
            for p in c["patch"].as_array().unwrap_or(&Vec::new()) {
                let field = p["path"].as_str().unwrap().strip_prefix('/').unwrap();
                assert!(!field.contains('/'), "review replay needs nested patch: {p}");
                if p["op"] == "remove" {
                    obj.as_object_mut().unwrap().remove(field);
                } else {
                    obj[field] = p["value"].clone();
                }
            }
            obj["rev"] = c["rev"].clone();
        }
        // Content, not `rev` (ruling F-36): `doc.diff` gives the net changes since a revision (spec 10 line 1134), so
        // an object whose content is net-equal carries no record whatever its revision (M1 C12-R4-01).
        let content = |x: &Value| {
            let mut x = x.clone();
            if let Some(m) = x.as_object_mut() {
                m.remove("rev");
            }
            x
        };
        for (k, v) in &current {
            if reconstructed.get(k).map(content) != Some(content(v)) {
                mismatches.push(format!(
                    "base {base} key {k} replay rev {} actual rev {}",
                    reconstructed[k]["rev"], v["rev"]
                ));
            }
        }
        ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
        let _ = std::fs::remove_file(path);
    }
    assert!(mismatches.is_empty(), "diff replay mismatches: {mismatches:?}");
}
#[test]
fn stale_and_current_revision_guards() {
    let h = fixture();
    let id = first(&h, "element");
    let stale = obj_rev(&h, &id);
    ok(&h, "element.note.set", json!({"elementId":id,"text":"guard change"}));
    let opts =
        tt_executor::InvokeOptions { expect_rev: [(id.clone(), stale)].into_iter().collect(), ..Default::default() };
    assert_eq!(
        with(&h, "element.rename", json!({"elementId":id,"name":"Rejected"}), opts).error.unwrap().code,
        "rev.conflict"
    );
    let opts = tt_executor::InvokeOptions {
        expect_rev: [(id.clone(), obj_rev(&h, &id))].into_iter().collect(),
        ..Default::default()
    };
    assert!(with(&h, "element.rename", json!({"elementId":id,"name":"Accepted"}), opts).is_ok());
    let _: Value = json!(null);
}

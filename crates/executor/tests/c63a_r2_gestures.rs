#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    h
}
fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let e = h.invoke(Invocation::user(c, p));
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "got {a}, expected {b}");
}
fn keys(h: &ExecutorHandle, b: &Value, c: &str) -> Value {
    ok(h, "anim.function.get", json!({"nodeId":b,"channel":c}))["keys"].clone()
}
fn chain() -> (ExecutorHandle, Value, Vec<Value>) {
    let h = fixture();
    ok(&h, "app.context.set", json!({"elementId":"scene:\"Intro\"/element:\"Bob\"","frame":1}));
    let s = ok(&h, "anim.skeleton.create", json!({"name":"Review"}))["skeletonId"].clone();
    let mut bs: Vec<Value> = Vec::new();
    for i in 0..3 {
        let mut p = json!({"skeletonId":s,"tip":{"x":i+1,"y":0}});
        if i == 0 {
            p["root"] = json!({"x":0,"y":0});
        } else {
            p["parentBoneId"] = bs[i - 1].clone();
        }
        bs.push(ok(&h, "anim.bone.create", p)["boneId"].clone());
    }
    (h, s, bs)
}
type P = (f64, f64);
fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}
fn points(h: &ExecutorHandle, b: &Value) -> (P, P) {
    let s = scene(h);
    let m = &s["camera"]["cameraToView"];
    let p = |v: &Value| {
        let x = v[0].as_f64().unwrap();
        let y = v[1].as_f64().unwrap();
        (
            m[0].as_f64().unwrap() * x + m[2].as_f64().unwrap() * y + m[4].as_f64().unwrap(),
            m[1].as_f64().unwrap() * x + m[3].as_f64().unwrap() * y + m[5].as_f64().unwrap(),
        )
    };
    let bone = s["staging"]["bones"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["bones"].as_array().unwrap())
        .find(|v| v["boneId"] == *b)
        .unwrap();
    (p(&bone["root"]), p(&bone["tip"]))
}
fn drag(h: &ExecutorHandle, a: P, b: P) {
    let events:Vec<_>=(0..=8).map(|i|json!({"type":if i==0 {"down"}else if i==8 {"up"}else{"move"},"x":a.0+(b.0-a.0)*f64::from(i)/8.,"y":a.1+(b.1-a.1)*f64::from(i)/8.,"modifiers":[]})).collect();
    let r = h.pointer(tt_executor::Origin::User, json!({"view":"cameraView","events":events}));
    assert!(r.is_ok(), "{r:?}");
}
fn rev(h: &ExecutorHandle) -> u64 {
    h.snapshot().unwrap().unwrap().document_rev()
}
#[test]
fn case8_bone_and_drawing_locks() {
    for handle in 0..3 {
        let (h, _, bs) = chain();
        ok(&h, "anim.bone.delete", json!({"boneIds":[bs[1],bs[2]]}));
        ok(&h, "app.context.set", json!({"frame":1}));
        ok(&h, "anim.tool.set", json!({"tool":"boneSetup"}));
        ok(&h, "edit.selection.set", json!({"context":"staging","ids":[bs[0]]}));
        let (r, t) = points(&h, &bs[0]);
        let a = match handle {
            0 => r,
            1 => t,
            _ => ((r.0 + t.0) / 2., (r.1 + t.1) / 2.),
        };
        let to = (a.0 + 20., a.1 - 25.);
        ok(&h, "element.lock.set", json!({"elementIds":[bs[0]],"locked":true}));
        let n = rev(&h);
        drag(&h, a, to);
        assert_eq!(rev(&h), n, "locked handle {handle}");
        ok(&h, "element.lock.set", json!({"elementIds":[bs[0]],"locked":false}));
        let n = rev(&h);
        drag(&h, a, to);
        assert!(rev(&h) > n);
    }
    let h = fixture();
    let bob = ok(&h, "anim.node.get", json!({"nodeId":"scene:\"Intro\"/element:\"Bob\""}))["id"].clone();
    ok(&h, "anim.tool.set", json!({"tool":"transform"}));
    ok(&h, "edit.selection.set", json!({"context":"staging","ids":[bob]}));
    let s = scene(&h);
    let b = &s["staging"]["furniture"]["box"];
    let a = (
        (b[0].as_f64().unwrap() + b[2].as_f64().unwrap()) / 2.,
        (b[1].as_f64().unwrap() + b[3].as_f64().unwrap()) / 2.,
    );
    for locked in [true, false] {
        ok(&h, "element.lock.set", json!({"elementIds":[bob],"locked":locked}));
        if !locked {
            ok(&h, "edit.selection.set", json!({"context":"staging","ids":[bob]}));
        }
        let n = rev(&h);
        drag(&h, a, (a.0 + 25., a.1 + 20.));
        assert_eq!(rev(&h) == n, locked);
    }
}
#[test]
fn case9_hidden_skeleton_and_ancestor() {
    for ancestor in [false, true] {
        let (h, s, bs) = chain();
        ok(&h, "app.context.set", json!({"frame":1}));
        ok(&h, "anim.tool.set", json!({"tool":"boneForward"}));
        ok(&h, "edit.selection.set", json!({"context":"staging","ids":[]}));
        let target = if ancestor {
            let p = ok(&h, "element.create", json!({"type":"peg","name":"HiddenPeg"}))["elementIds"][0].clone();
            ok(&h, "anim.hierarchy.attach", json!({"childIds":[s],"parentId":p}));
            p
        } else {
            s.clone()
        };
        let (r, t) = points(&h, &bs[0]);
        let a = ((r.0 + t.0) / 2., (r.1 + t.1) / 2.);
        ok(&h, "element.visibility.set", json!({"elementIds":[target],"scope":"scene","visible":false}));
        assert!(!scene(&h)["staging"]["bones"].to_string().contains(bs[0].as_str().unwrap()));
        let n = rev(&h);
        drag(&h, a, (a.0, a.1 - 30.));
        assert_eq!(rev(&h), n);
        ok(&h, "element.visibility.set", json!({"elementIds":[target],"scope":"scene","visible":true}));
        assert!(scene(&h)["staging"]["bones"].to_string().contains(bs[0].as_str().unwrap()));
        let n = rev(&h);
        drag(&h, a, (a.0, a.1 - 30.));
        assert!(rev(&h) > n);
    }
}
#[test]
fn case10_parent_self_empty_descendant() {
    let (h, s, bs) = chain();
    ok(&h, "app.context.set", json!({"frame":1}));
    ok(&h, "anim.tool.set", json!({"tool":"boneParent"}));
    let (r, t) = points(&h, &bs[1]);
    let a = (r.0 + (t.0 - r.0) * 0.3, r.1 + (t.1 - r.1) * 0.3);
    let b = (r.0 + (t.0 - r.0) * 0.7, r.1 + (t.1 - r.1) * 0.7);
    let n = rev(&h);
    drag(&h, a, b);
    assert_eq!(rev(&h), n);
    let before = ok(&h, "anim.skeleton.get", json!({"skeletonId":s}));
    let (cr, ct) = points(&h, &bs[2]);
    let events = json!([{ "type":"down","x":a.0,"y":a.1,"modifiers":[]},{"type":"move","x":(cr.0+ct.0)/2.,"y":(cr.1+ct.1)/2.,"modifiers":[]},{"type":"up","x":(cr.0+ct.0)/2.,"y":(cr.1+ct.1)/2.,"modifiers":[]}]);
    let e = h.pointer(tt_executor::Origin::User, json!({"view":"cameraView","events":events}));
    assert!(e.is_ok() || e.error.unwrap().code == "anim.hierarchyCycle");
    assert_eq!(ok(&h, "anim.skeleton.get", json!({"skeletonId":s})), before);
    drag(&h, a, (a.0 + 1000., a.1 + 1000.));
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId":s}));
    let bone = sk["bones"].as_array().unwrap().iter().find(|b| b["id"] == bs[1]).unwrap();
    assert!(bone["parentBoneId"].is_null());
    near(bone["rest"]["x"].as_f64().unwrap(), 1.);
    near(bone["rest"]["y"].as_f64().unwrap(), 0.);
    near(bone["rest"]["rotation"].as_f64().unwrap(), 0.);
}
#[test]
fn case11_inverse_locked_chain_and_changed_keys() {
    let (h, s, bs) = chain();
    ok(&h, "app.context.set", json!({"frame":1}));
    ok(&h, "anim.tool.set", json!({"tool":"boneInverse"}));
    let (_, tip) = points(&h, &bs[2]);
    let to = (tip.0 - 20., tip.1 - 25.);
    ok(&h, "element.lock.set", json!({"elementIds":[bs[1]],"locked":true}));
    let n = rev(&h);
    drag(&h, tip, to);
    assert_eq!(rev(&h), n);
    for b in &bs {
        assert_eq!(keys(&h, b, "rotation"), json!([]));
    }
    ok(&h, "element.lock.set", json!({"elementIds":[bs[1]],"locked":false}));
    drag(&h, tip, to);
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId":s}));
    let mut changed = 0;
    for b in &bs {
        let bone = sk["bones"].as_array().unwrap().iter().find(|v| v["id"] == *b).unwrap();
        let turned = bone["current"]["rotation"].as_f64().unwrap().abs() > 1e-8;
        assert_eq!(!keys(&h, b, "rotation").as_array().unwrap().is_empty(), turned);
        if turned {
            changed += 1;
        }
    }
    assert!(changed > 0);
}

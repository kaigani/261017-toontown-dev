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
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "got {a}, expected {b}");
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn setup() -> (ExecutorHandle, Value) {
    let h = fixture();
    let s = ok(&h, "anim.skeleton.create", json!({"name":"Review"}))["skeletonId"].clone();
    (h, s)
}
fn make(h: &ExecutorHandle, s: &Value, parent: Option<&Value>, x: f64, y: f64, angle: f64, len: f64) -> Value {
    let mut p = json!({"skeletonId":s,"tip":{"x":x+len*angle.to_radians().cos(),"y":y+len*angle.to_radians().sin()}});
    if let Some(b) = parent {
        p["parentBoneId"] = b.clone();
    } else {
        p["root"] = json!({"x":x,"y":y});
    }
    ok(h, "anim.bone.create", p)["boneId"].clone()
}
fn sk(h: &ExecutorHandle, s: &Value, f: u32) -> Value {
    ok(h, "anim.skeleton.get", json!({"skeletonId":s,"frame":f}))
}
fn b<'a>(v: &'a Value, id: &Value) -> &'a Value {
    v["bones"].as_array().unwrap().iter().find(|b| b["id"] == *id).unwrap()
}

#[test]
fn cases_1_2_chain_matrices() {
    let (h, s) = setup();
    let mut root = (2.0, 1.0);
    let mut angle: f64 = 0.0;
    let mut parent = None;
    for (local, len) in [(30.0, 3.0), (45.0, 2.0), (-60.0, 1.0)] {
        angle += local;
        let id = make(&h, &s, parent.as_ref(), root.0, root.1, angle, len);
        let tip = (root.0 + len * angle.to_radians().cos(), root.1 + len * angle.to_radians().sin());
        let e = ok(&h, "anim.evaluate", json!({"nodeIds":[id],"frames":[1]}));
        let m = &e["frames"][0]["nodes"][0]["world"]["matrix"];
        near(num(&m[3]), root.0);
        near(num(&m[7]), root.1);
        near(num(&m[0]), angle.to_radians().cos());
        near(num(&m[4]), angle.to_radians().sin());
        near(num(&m[3]) + len * num(&m[0]), tip.0);
        near(num(&m[7]) + len * num(&m[4]), tip.1);
        let v = sk(&h, &s, 1);
        let c = &b(&v, &id)["current"];
        near(num(&c["rootWorld"]["x"]), root.0);
        near(num(&c["rootWorld"]["y"]), root.1);
        near(num(&c["tipWorld"]["x"]), tip.0);
        near(num(&c["tipWorld"]["y"]), tip.1);
        root = tip;
        parent = Some(id);
    }
}
#[test]
fn case_3_world_composition() {
    let (h, s) = setup();
    let id = make(&h, &s, None, 2.0, 1.0, 30.0, 3.0);
    let p = ok(&h, "element.create", json!({"type":"peg","name":"ReviewPeg"}))["elementIds"][0].clone();
    ok(&h, "anim.hierarchy.attach", json!({"childIds":[s],"parentId":p}));
    for (node, rotation, scale, pos) in
        [(p, 90, 1, json!({"x":7,"y":-2,"z":0})), (s.clone(), 0, 2, json!({"x":0,"y":0,"z":0}))]
    {
        ok(
            &h,
            "anim.transform.set",
            json!({"nodeIds":[node],"target":"static","rotation":rotation,"scale":{"x":scale,"y":scale},"position":pos}),
        );
    }
    let v = sk(&h, &s, 1);
    let c = &b(&v, &id)["current"];
    near(num(&c["rootWorld"]["x"]), 5.0);
    near(num(&c["rootWorld"]["y"]), 2.0);
    near(num(&c["tipWorld"]["x"]), 7.0 - 2.0 * (1.0 + 3.0 * 0.5));
    near(num(&c["tipWorld"]["y"]), -2.0 + 2.0 * (2.0 + 3.0 * 30f64.to_radians().cos()));
}
#[test]
fn case_5_chained_positions_refused_without_storage() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    for (cmd, p) in [
        ("anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":c,"x":4}]})),
        ("anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":c,"y":4}]})),
        ("anim.bone.rest.set", json!({"boneId":c,"x":4})),
        ("anim.bone.rest.set", json!({"boneId":c,"y":4})),
        ("anim.key.add", json!({"nodeIds":[c],"channels":["bone.x"],"frame":1})),
        ("anim.function.key.set", json!({"nodeId":c,"channel":"bone.y","frame":1,"value":4})),
    ] {
        let before = h.snapshot().unwrap().unwrap().document_rev();
        let e = h.invoke(Invocation::user(cmd, p));
        let code = e.error.unwrap().code;
        assert_eq!(
            code,
            if cmd == "anim.key.add" {
                "anim.notTransformable"
            } else if cmd == "anim.function.key.set" {
                "anim.frameInvalid"
            } else {
                "anim.boneChained"
            },
            "{cmd}"
        );
        assert_eq!(h.snapshot().unwrap().unwrap().document_rev(), before);
    }
}

#[test]
fn case_4_absolute_linear_and_single_length() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 2.0, 1.0, 30.0, 3.0);
    ok(
        &h,
        "anim.function.set",
        json!({"nodeId":a,"channel":"rotation","curveType":"interpolation","keys":[{"frame":1,"value":0,"preset":"linear"},{"frame":11,"value":100,"preset":"linear"}]}),
    );
    let v = sk(&h, &s, 6);
    near(num(&b(&v, &a)["current"]["rotation"]), 0.0 + (100.0 - 0.0) * (6.0 - 1.0) / (11.0 - 1.0));
    near(num(&b(&v, &a)["current"]["length"]), 3.0);
    ok(&h, "anim.function.key.add", json!({"nodeId":a,"channel":"bone.length","frame":7,"value":5}));
    for f in [1, 6, 7, 11, 24] {
        near(num(&b(&sk(&h, &s, f), &a)["current"]["length"]), 5.0);
    }
}

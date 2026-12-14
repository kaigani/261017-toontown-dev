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
fn case_23_bone_under_peg_breaks_group() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let _c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    let peg = ok(&h, "element.create", json!({"type":"peg","name":"GenericPeg"}))["elementIds"][0].clone();
    let r = h.invoke(Invocation::user("anim.hierarchy.attach", json!({"childIds":[a],"parentId":peg})));
    println!("attach result: {:?}, error: {:?}", r.result, r.error);
    assert_eq!(
        sk(&h, &s, 1)["bones"].as_array().unwrap().len(),
        2,
        "05:916-919: bones must remain under the skeleton bone group"
    );
}
#[test]
fn case_23_peg_under_bone_and_generic_delete() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    let peg = ok(&h, "element.create", json!({"type":"peg","name":"GenericPeg"}))["elementIds"][0].clone();
    let r = h.invoke(Invocation::user("anim.hierarchy.attach", json!({"childIds":[peg],"parentId":a})));
    println!("peg attach result: {:?}, error: {:?}", r.result, r.error);
    let v = sk(&h, &s, 1);
    assert_eq!(v["bones"].as_array().unwrap().len(), 2);
    assert!(b(&v, &a)["parentBoneId"].is_null());
    assert_eq!(b(&v, &c)["parentBoneId"], a);
    ok(&h, "edit.selection.set", json!({"context":"staging","ids":[a]}));
    let r = h.invoke(Invocation::user("edit.delete", json!({})));
    println!("delete result: {:?}, error: {:?}", r.result, r.error);
    let v = sk(&h, &s, 1);
    if r.is_ok() {
        assert_eq!(v["bones"].as_array().unwrap().len(), 1);
        assert!(b(&v, &c)["parentBoneId"].is_null());
    } else {
        assert!(r.error.is_some());
        assert_eq!(v["bones"].as_array().unwrap().len(), 2);
    }
}
#[test]
fn case_21_undo_redo_sequence() {
    let h = fixture();
    let nodes = || ok(&h, "doc.object.find", json!({"type":"element","limit":1000}));
    let start = nodes();
    let start_render = ok(&h, "render.frame.run", json!({"frame":1,"scale":0.25}))["data"].clone();
    let s = ok(&h, "anim.skeleton.create", json!({"name":"UndoReview"}))["skeletonId"].clone();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    let d = make(&h, &s, Some(&c), 4.0, 0.0, 0.0, 2.0);
    ok(&h, "anim.bone.influence.set", json!({"boneId":c,"type":"elliptical"}));
    for frame in [3, 8] {
        ok(&h, "anim.bone.pose.set", json!({"frame":frame,"bones":[{"boneId":a,"rotation":frame*5}]}));
    }
    ok(&h, "anim.bone.parent.set", json!({"boneId":d,"parentBoneId":a}));
    ok(&h, "anim.bone.delete", json!({"boneIds":[c]}));
    let end = sk(&h, &s, 8);
    let end_render = ok(&h, "render.frame.run", json!({"frame":1,"scale":0.25}))["data"].clone();
    for _ in 0..9 {
        ok(&h, "edit.undo", json!({}));
    }
    assert_eq!(nodes(), start);
    assert_eq!(ok(&h, "render.frame.run", json!({"frame":1,"scale":0.25}))["data"], start_render);
    for _ in 0..9 {
        ok(&h, "edit.redo", json!({}));
    }
    assert_eq!(sk(&h, &s, 8), end);
    assert_eq!(ok(&h, "render.frame.run", json!({"frame":1,"scale":0.25}))["data"], end_render);
}

#[test]
fn case_20_save_reopen() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    let _d = make(&h, &s, Some(&c), 4.0, 0.0, 0.0, 2.0);
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId":c,"type":"elliptical","regionPath":[{"x":1,"y":-1},{"x":4,"y":-1},{"x":4,"y":1},{"x":1,"y":1}]}),
    );
    ok(&h, "anim.bone.pose.set", json!({"frame":5,"bones":[{"boneId":a,"rotation":60},{"boneId":c,"length":3}]}));
    let image = ok(&h, "element.create", json!({"type":"image","name":"RoundtripImage"}))["elementIds"][0].clone();
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[image,"scene:\"Intro\"/element:\"Bob\""]}));
    let before = sk(&h, &s, 5);
    let points = || {
        ok(
            &h,
            "anim.skeleton.deform.get",
            json!({"skeletonId":s,"frame":5,"points":[{"x":1,"y":0.5},{"x":3,"y":0},{"x":9,"y":2}]}),
        )
    };
    let expected = points();
    let path = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("c63a-r1-{}.tt", tt_persist::fsx::random_token(6)));
    let path = path.to_string_lossy();
    for (cmd, p) in [
        ("project.saveAs", json!({"path":path,"onExists":"overwrite"})),
        ("project.close", json!({"onUnsaved":"discard"})),
        ("project.open", json!({"path":path,"onUnsaved":"fail"})),
    ] {
        let r = ok(&h, cmd, p);
        if let Some(id) = r.get("jobId") {
            let r = ok(&h, "job.wait", json!({"jobId":id,"timeoutMs":60000}));
            println!("{cmd} job: {r}");
        }
    }
    assert_eq!(sk(&h, &s, 5), before);
    assert_eq!(points(), expected);
}

#[test]
fn case_22_stale_and_wrong_kind_commands() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    ok(&h, "anim.bone.delete", json!({"boneIds":[a]}));
    let peg = ok(&h, "element.create", json!({"type":"peg","name":"WrongKind"}))["elementIds"][0].clone();
    let other = fixture();
    let os = ok(&other, "anim.skeleton.create", json!({"name":"Foreign"}))["skeletonId"].clone();
    let foreign = make(&other, &os, None, 0.0, 0.0, 0.0, 2.0);
    for id in [a, peg, foreign] {
        for (cmd, p) in [
            ("anim.skeleton.delete", json!({"skeletonId":id})),
            ("anim.skeleton.get", json!({"skeletonId":id})),
            ("anim.skeleton.set", json!({"skeletonId":id,"showRoot":false})),
            ("anim.skeleton.skin.add", json!({"skeletonId":id,"elementIds":["scene:\"Intro\"/element:\"Bob\""]})),
            ("anim.skeleton.skin.remove", json!({"skeletonId":id,"elementIds":["scene:\"Intro\"/element:\"Bob\""]})),
            ("anim.skeleton.restPose.apply", json!({"skeletonId":id,"frame":1})),
            ("anim.skeleton.root.select", json!({"fromId":id})),
            ("anim.skeleton.deform.get", json!({"skeletonId":id,"points":[{"x":0,"y":0}]})),
            ("anim.bone.create", json!({"skeletonId":id,"root":{"x":0,"y":0},"tip":{"x":1,"y":0}})),
            ("anim.bone.delete", json!({"boneIds":[id]})),
            ("anim.bone.rest.set", json!({"boneId":id,"length":2})),
            ("anim.bone.pose.set", json!({"bones":[{"boneId":id,"rotation":20}],"frame":1})),
            ("anim.bone.reach.apply", json!({"boneId":id,"mode":"fk","rotationDelta":20})),
            ("anim.bone.influence.set", json!({"boneId":id,"type":"elliptical"})),
            ("anim.bone.parent.set", json!({"boneId":id,"parentBoneId":null})),
        ] {
            let before = h.snapshot().unwrap().unwrap().document_rev();
            let r = h.invoke(Invocation::user(cmd, p));
            assert!(!r.is_ok(), "{cmd} {id}: {r:?}");
            let code = r.error.unwrap().code;
            println!("{cmd}: {code}");
            assert!(!code.is_empty());
            assert_eq!(h.snapshot().unwrap().unwrap().document_rev(), before);
        }
    }
}

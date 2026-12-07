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
fn case_7_parent_preserves_direction() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 4.0, 5.0, 90.0, 1.0);
    let t = make(&h, &s, None, 0.0, 0.0, 30.0, 2.0);
    ok(&h, "anim.bone.parent.set", json!({"boneId":a,"parentBoneId":t}));
    let v = sk(&h, &s, 1);
    let c = b(&v, &a);
    near(num(&c["rest"]["rotation"]), 60.0);
    near(num(&c["current"]["rootWorld"]["x"]), 2.0 * 30f64.to_radians().cos());
    near(num(&c["current"]["rootWorld"]["y"]), 1.0);
    ok(&h, "anim.bone.parent.set", json!({"boneId":a,"parentBoneId":null}));
    let v = sk(&h, &s, 1);
    let c = b(&v, &a);
    assert!(c["parentBoneId"].is_null());
    near(num(&c["rest"]["rotation"]), 90.0);
    near(num(&c["rest"]["x"]), 2.0 * 30f64.to_radians().cos());
    near(num(&c["rest"]["y"]), 1.0);
}
#[test]
fn case_8_cycles_atomic() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    let d = make(&h, &s, Some(&c), 4.0, 0.0, 0.0, 2.0);
    let before = sk(&h, &s, 1);
    for target in [a.clone(), c, d] {
        let e = h.invoke(Invocation::user("anim.bone.parent.set", json!({"boneId":a,"parentBoneId":target})));
        assert_eq!(e.error.unwrap().code, "anim.hierarchyCycle");
        assert_eq!(sk(&h, &s, 1), before);
    }
}
#[test]
fn case_10_forward_branch() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    let d = make(&h, &s, Some(&c), 4.0, 0.0, 0.0, 2.0);
    let e = make(&h, &s, Some(&a), 2.0, 0.0, 90.0, 1.0);
    let r = ok(&h, "anim.bone.reach.apply", json!({"boneId":a,"mode":"fk","rotationDelta":40,"frame":7}));
    assert_eq!(r["keyed"].as_array().unwrap().len(), 4);
    let v = sk(&h, &s, 7);
    for (id, expected) in [(a, 40.0), (c, -20.0), (d, -10.0), (e, 70.0)] {
        near(num(&b(&v, &id)["current"]["rotation"]), expected);
    }
}
#[test]
fn case_13_length_boundary_atomic() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let mut accepted = Vec::new();
    for len in [0.01, 0.0099, 0.0, -1.0] {
        for (cmd, p) in [
            ("anim.bone.rest.set", json!({"boneId":a,"length":len})),
            ("anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":a,"length":len}]})),
            ("anim.bone.create", json!({"skeletonId":s,"root":{"x":0,"y":0},"tip":{"x":len,"y":0}})),
        ] {
            if cmd == "anim.bone.create" && len < 0.0 {
                continue;
            }
            let before = sk(&h, &s, 1);
            let r = h.invoke(Invocation::user(cmd, p));
            if r.is_ok() {
                accepted.push(format!("{cmd} length {len}"));
                ok(&h, "edit.undo", json!({}));
            } else {
                assert_eq!(r.error.unwrap().code, "arg.invalid");
                assert_eq!(sk(&h, &s, 1), before);
            }
        }
    }
    assert!(accepted.is_empty(), "05:989 requires >0.01; accepted: {accepted:?}");
}

#[test]
fn case_6_rest_copy_frames_and_undo() {
    for all in [false, true] {
        let (h, s) = setup();
        let a = make(&h, &s, None, 0.0, 0.0, 10.0, 2.0);
        let c = make(&h, &s, Some(&a), 2.0 * 10f64.to_radians().cos(), 2.0 * 10f64.to_radians().sin(), 30.0, 1.0);
        let d = make(&h, &s, None, 5.0, 6.0, -40.0, 3.0);
        ok(&h, "anim.bone.pose.set", json!({"frame":5,"bones":[{"boneId":a,"rotation":80}]}));
        ok(&h, "anim.bone.pose.set", json!({"frame":9,"bones":[{"boneId":d,"length":7}]}));
        let before = sk(&h, &s, 7);
        let n = ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
        let r = ok(
            &h,
            "anim.skeleton.restPose.apply",
            json!({"skeletonId":s,"scope":if all{"allKeyframes"}else{"frame"},"frame":7}),
        );
        let frames = if all { vec![5, 9] } else { vec![7] };
        assert_eq!(r["frames"], json!(frames));
        assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(), n + 1);
        for f in frames {
            let v = sk(&h, &s, f);
            for id in [&a, &c, &d] {
                let bone = b(&v, id);
                for k in ["rotation", "length"] {
                    near(num(&bone["current"][k]), num(&bone["rest"][k]));
                }
            }
        }
        ok(&h, "edit.undo", json!({}));
        assert_eq!(sk(&h, &s, 7), before);
    }
}
#[test]
fn case_9_independent_ccd() {
    for target in [(3f64, 3f64), (10.0, 1.0)] {
        let (h, s) = setup();
        let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
        let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
        let d = make(&h, &s, Some(&c), 4.0, 0.0, 0.0, 2.0);
        let mut angles = [0f64; 3];
        let positions = |angles: &[f64; 3]| {
            let mut p = [(0f64, 0f64); 4];
            let mut angle = 0.0;
            for i in 0..3 {
                angle += angles[i];
                p[i + 1] = (p[i].0 + 2.0 * angle.cos(), p[i].1 + 2.0 * angle.sin());
            }
            p
        };
        'outer: for _ in 0..20 {
            for i in (0..3).rev() {
                let p = positions(&angles);
                if (p[3].0 - target.0).hypot(p[3].1 - target.1) <= 0.001 {
                    break 'outer;
                }
                let u = (p[3].0 - p[i].0, p[3].1 - p[i].1);
                let v = (target.0 - p[i].0, target.1 - p[i].1);
                angles[i] += (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
            }
        }
        ok(&h, "anim.bone.reach.apply", json!({"boneId":d,"mode":"ik","frame":7,"target":{"x":target.0,"y":target.1}}));
        let v = sk(&h, &s, 7);
        for (i, id) in [a, c, d].iter().enumerate() {
            near(num(&b(&v, id)["current"]["rotation"]), angles[i].to_degrees());
            near(num(&b(&v, id)["current"]["length"]), 2.0);
        }
    }
}

#[test]
fn case_11_middle_delete_and_skeleton_undo() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let c = make(&h, &s, Some(&a), 2.0, 0.0, 0.0, 2.0);
    let d = make(&h, &s, Some(&c), 4.0, 0.0, 0.0, 2.0);
    ok(&h, "anim.bone.pose.set", json!({"frame":5,"bones":[{"boneId":c,"rotation":30}]}));
    ok(&h, "anim.bone.delete", json!({"boneIds":[c]}));
    let v = sk(&h, &s, 5);
    assert_eq!(b(&v, &d)["parentBoneId"], a);
    assert_eq!(v["bones"].as_array().unwrap().len(), 2);
    ok(&h, "edit.undo", json!({}));
    let bob = "scene:\"Intro\"/element:\"Bob\"";
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[bob]}));
    let before = sk(&h, &s, 5);
    ok(&h, "anim.skeleton.delete", json!({"skeletonId":s}));
    ok(&h, "anim.node.get", json!({"nodeId":bob}));
    ok(&h, "edit.undo", json!({}));
    assert_eq!(sk(&h, &s, 5), before);
}
#[test]
fn case_12_skin_types_and_transfer() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let bob = "scene:\"Intro\"/element:\"Bob\"";
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[bob]}));
    ok(&h, "anim.skeleton.skin.remove", json!({"skeletonId":s,"elementIds":[bob]}));
    let image = ok(&h, "element.create", json!({"type":"image","name":"SkinImage"}))["elementIds"][0].clone();
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[image]}));
    ok(&h, "anim.skeleton.skin.remove", json!({"skeletonId":s,"elementIds":[image]}));
    for id in [a, s.clone(), json!("scene:\"Intro\"/element:\"Bob-P\""), json!("scene:\"Intro\"/element:\"Camera\"")] {
        let before = sk(&h, &s, 1);
        let r = h.invoke(Invocation::user("anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[id]})));
        assert_eq!(r.error.unwrap().code, "ref.wrongType");
        assert_eq!(sk(&h, &s, 1), before);
    }
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[bob]}));
    let t = ok(&h, "anim.skeleton.create", json!({"name":"OtherSkin"}))["skeletonId"].clone();
    let r = h.invoke(Invocation::user("anim.skeleton.skin.add", json!({"skeletonId":t,"elementIds":[bob]})));
    println!("skin transfer result: {:?}, error: {:?}", r.result, r.error);
    if r.is_ok() {
        assert!(sk(&h, &s, 1)["skinIds"].as_array().unwrap().is_empty());
        assert_eq!(sk(&h, &t, 1)["skinIds"].as_array().unwrap().len(), 1);
    }
}

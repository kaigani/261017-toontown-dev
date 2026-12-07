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
#[test]
fn case1_batch_directions_and_tips() {
    for order in [vec![0, 1, 2], vec![2, 1, 0], vec![0, 2]] {
        let (h, _, bs) = chain();
        let angles = [30., 90., -45.];
        let poses: Vec<_> = order.iter().map(|&i| json!({"boneId":bs[i],"rotation":angles[i]})).collect();
        ok(&h, "anim.bone.pose.set", json!({"frame":6,"rotationSpace":"skeleton","bones":poses}));
        let mut root = (0., 0.);
        for i in 0..3 {
            let angle: f64 = if i == 1 && order.len() == 2 { 30. } else { angles[i] };
            let (co, si) = (angle.to_radians().cos(), angle.to_radians().sin());
            let e = ok(&h, "anim.evaluate", json!({"nodeIds":[bs[i]],"frames":[6]}));
            let m = &e["frames"][0]["nodes"][0]["world"]["matrix"];
            near(m[0].as_f64().unwrap(), co);
            near(m[4].as_f64().unwrap(), si);
            near(m[3].as_f64().unwrap(), root.0);
            near(m[7].as_f64().unwrap(), root.1);
            root = (root.0 + co, root.1 + si);
            near(m[3].as_f64().unwrap() + co, root.0);
            near(m[7].as_f64().unwrap() + si, root.1);
        }
    }
}
#[test]
fn case2_position_writers_and_existing_key() {
    let (h, _, bs) = chain();
    for (c, p) in [
        ("anim.key.add", json!({"nodeIds":[bs[1]],"frame":6,"channels":["bone.x"]})),
        ("anim.function.key.add", json!({"nodeId":bs[1],"channel":"bone.y","frame":6,"value":3})),
        ("anim.bone.pose.set", json!({"frame":6,"bones":[{"boneId":bs[1],"x":3}]})),
    ] {
        let e = h.invoke(Invocation::user(c, p));
        assert_eq!(e.error.unwrap().code, "anim.boneChained");
        assert_eq!(keys(&h, &bs[1], "bone.x"), json!([]));
        assert_eq!(keys(&h, &bs[1], "bone.y"), json!([]));
    }
    ok(&h, "anim.function.key.add", json!({"nodeId":bs[0],"channel":"bone.x","frame":6,"value":2}));
    ok(&h, "anim.channel.copy", json!({"nodeId":bs[0],"channels":["bone.x"]}));
    let e = h.invoke(Invocation::user("anim.channel.paste", json!({"nodeIds":[bs[1]],"frame":6})));
    assert_eq!(e.error.unwrap().code, "anim.boneChained");
    assert_eq!(keys(&h, &bs[1], "bone.x"), json!([]));
    ok(&h, "anim.bone.parent.set", json!({"boneId":bs[0],"parentBoneId":null}));
    ok(&h, "anim.bone.parent.set", json!({"boneId":bs[2],"parentBoneId":null}));
    ok(&h, "anim.bone.parent.set", json!({"boneId":bs[0],"parentBoneId":bs[2]}));
    let before = keys(&h, &bs[0], "bone.x");
    let e = h.invoke(Invocation::user(
        "anim.function.key.set",
        json!({"nodeId":bs[0],"channel":"bone.x","frame":6,"value":9}),
    ));
    assert_eq!(e.error.unwrap().code, "anim.boneChained");
    assert_eq!(keys(&h, &bs[0], "bone.x"), before);
}
#[test]
fn case3_interpolated_add_and_single_undo() {
    let (h, _, bs) = chain();
    ok(&h, "anim.bone.rest.set", json!({"boneId":bs[0],"x":2,"y":3,"rotation":90,"length":2}));
    ok(
        &h,
        "anim.function.set",
        json!({"nodeId":bs[0],"channel":"rotation","curveType":"interpolation","keys":[{"frame":1,"value":0,"preset":"linear"},{"frame":11,"value":100,"preset":"linear"}]}),
    );
    for (i, _) in bs.iter().enumerate().take(2) {
        let before: Vec<_> =
            ["bone.x", "bone.y", "rotation", "bone.length"].iter().map(|c| keys(&h, &bs[i], c)).collect();
        ok(&h, "anim.key.add", json!({"nodeIds":[bs[i]],"frame":6}));
        for (c, v) in if i == 0 {
            vec![("bone.x", 2.), ("bone.y", 3.), ("rotation", 50.), ("bone.length", 2.)]
        } else {
            vec![("rotation", 0.), ("bone.length", 1.)]
        } {
            let ks = keys(&h, &bs[i], c);
            let k = ks.as_array().unwrap().iter().find(|k| k["frame"].as_f64() == Some(6.)).unwrap();
            near(k["value"].as_f64().unwrap(), v);
        }
        if i == 1 {
            assert_eq!(keys(&h, &bs[i], "bone.x"), json!([]));
            assert_eq!(keys(&h, &bs[i], "bone.y"), json!([]));
        }
        ok(&h, "edit.undo", json!({}));
        for (j, c) in ["bone.x", "bone.y", "rotation", "bone.length"].iter().enumerate() {
            assert_eq!(keys(&h, &bs[i], c), before[j]);
        }
    }
}
#[test]
fn case4_length_boundary_atomic() {
    let (h, _, bs) = chain();
    ok(&h, "anim.function.key.add", json!({"nodeId":bs[0],"channel":"bone.length","frame":6,"value":0.5}));
    let before = keys(&h, &bs[0], "bone.length");
    for (cmd, f, v) in [
        ("anim.function.key.add", 7, 0.01),
        ("anim.function.key.add", 8, 0.),
        ("anim.function.key.add", 9, -1.),
        ("anim.function.key.set", 6, 0.),
    ] {
        let e = h.invoke(Invocation::user(cmd, json!({"nodeId":bs[0],"channel":"bone.length","frame":f,"value":v})));
        assert_eq!(e.error.unwrap().code, "anim.valueOutOfRange");
        assert_eq!(keys(&h, &bs[0], "bone.length"), before);
    }
}
#[test]
fn case5_forward_zero_and_forty() {
    let (h, _, bs) = chain();
    let r = ok(&h, "anim.bone.reach.apply", json!({"boneId":bs[0],"frame":6,"mode":"fk","rotationDelta":0}));
    assert_eq!(r["keyed"], json!([]));
    for b in &bs {
        assert_eq!(keys(&h, b, "rotation"), json!([]));
    }
    let r = ok(&h, "anim.bone.reach.apply", json!({"boneId":bs[0],"frame":6,"mode":"fk","rotationDelta":40}));
    assert_eq!(r["keyed"].as_array().unwrap().len(), 3);
    for (b, v) in bs.iter().zip([40., -20., -10.]) {
        near(keys(&h, b, "rotation")[0]["value"].as_f64().unwrap(), v);
    }
}
fn structure(h: &ExecutorHandle) {
    use tt_model::entities::element::{ElementType as T, ParamSlot as S};
    fn walk(
        d: &tt_model::document::Document,
        ns: &[tt_model::entities::scene::TreeNode],
        parent: Option<&tt_model::Id>,
    ) {
        for n in ns {
            let e = d.element(&n.id).unwrap();
            let p = parent.and_then(|id| d.element(id));
            let bone_place = p.is_some_and(|p| *p.element_type() == T::Bone || *p.slot() == Some(S::Bones));
            if *e.element_type() == T::Bone {
                assert!(bone_place, "bone {} outside rig", n.id);
            }
            if bone_place {
                assert_eq!(*e.element_type(), T::Bone);
            }
            if p.is_some_and(|p| *p.slot() == Some(S::Skin)) {
                assert!(matches!(e.element_type(), T::Drawing | T::Image));
            }
            if *e.element_type() == T::Skeleton {
                assert_eq!(n.children.len(), 2);
                let slots: Vec<_> = n.children.iter().map(|c| *d.element(&c.id).unwrap().slot()).collect();
                assert!(slots.contains(&Some(S::Bones)) && slots.contains(&Some(S::Skin)));
            }
            walk(d, &n.children, Some(&n.id));
        }
    }
    let d = h.snapshot().unwrap().unwrap();
    for s in d.scenes() {
        walk(&d, s.tree(), None);
        fn rigs(h: &ExecutorHandle, ns: &[tt_model::entities::scene::TreeNode]) {
            for n in ns {
                let d = h.snapshot().unwrap().unwrap();
                if *d.element(&n.id).unwrap().element_type() == T::Skeleton {
                    let sk = ok(h, "anim.skeleton.get", json!({"skeletonId":n.id}));
                    let bones = sk["bones"].as_array().unwrap();
                    for b in bones {
                        if !b["parentBoneId"].is_null() {
                            assert!(bones.iter().any(|p| p["id"] == b["parentBoneId"]), "foreign parent: {b}");
                        }
                    }
                }
                rigs(h, &n.children);
            }
        }
        rigs(h, s.tree());
    }
}
#[test]
fn case6_moves_cut_paste_delete_and_undo() {
    let mut failures = Vec::new();
    for which in 0..10 {
        let (h, s, bs) = chain();
        if which == 6 {
            ok(&h, "anim.bone.create", json!({"skeletonId":s,"parentBoneId":bs[0],"tip":{"x":1,"y":2}}));
        }
        let other = ok(&h, "anim.skeleton.create", json!({"name":"Other"}))["skeletonId"].clone();
        let ob =
            ok(&h, "anim.bone.create", json!({"skeletonId":other,"root":{"x":0,"y":5},"tip":{"x":1,"y":5}}))["boneId"]
                .clone();
        let peg = ok(&h, "element.create", json!({"type":"peg","name":"Peg"}))["elementIds"][0].clone();
        let el = ok(&h, "element.create", json!({"type":"drawing","name":"Skin"}))["elementIds"][0].clone();
        ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[el]}));
        let (c, p) = match which {
            0 => ("anim.hierarchy.attach", json!({"childIds":[bs[0]],"parentId":peg})),
            1 => ("anim.hierarchy.attach", json!({"childIds":[peg],"parentId":bs[0]})),
            2 => ("anim.hierarchy.attach", json!({"childIds":[bs[0]],"parentId":ob})),
            3 => ("anim.hierarchy.attach", json!({"childIds":[el],"parentId":peg})),
            4 => ("anim.hierarchy.detach", json!({"nodeIds":[bs[1]]})),
            5..=7 => (
                "edit.cut",
                json!({"context":"staging","objectIds":[if which==5 {bs[1].clone()} else if which==6 {bs[0].clone()} else {s.clone()}]}),
            ),
            8 => ("edit.delete", json!({"context":"staging","objectIds":[bs[1]]})),
            _ => ("element.duplicate", json!({"elementIds":[s]})),
        };
        let before = h.snapshot().unwrap().unwrap().document_rev();
        let r = h.invoke(Invocation::user(c, p));
        assert!(!r.error.as_ref().is_some_and(|e| e.code.contains("internal")), "{r:?}");
        structure(&h);
        if h.snapshot().unwrap().unwrap().document_rev() != before {
            ok(&h, "edit.undo", json!({}));
            structure(&h);
            ok(&h, "edit.redo", json!({}));
        }
        if (5..=7).contains(&which) && r.is_ok() {
            for _ in 0..if which == 7 { 2 } else { 1 } {
                let paste = h.invoke(Invocation::user("edit.paste", json!({"context":"staging"})));
                if !paste.is_ok() {
                    failures.push(format!("operation {which}: {:?}", paste.error));
                    break;
                }
                structure(&h);
                ok(&h, "edit.undo", json!({}));
                structure(&h);
                ok(&h, "edit.redo", json!({}));
            }
        }
        println!("structure operation {which}: {:?}", r.error);
    }
    assert!(failures.is_empty(), "valid cut/paste refused: {failures:?}");
}
#[test]
fn case7_seeded_sequences() {
    for seed in [631u64, 632, 633] {
        let (h, s, mut bs) = chain();
        let t = ok(&h, "anim.skeleton.create", json!({"name":"Second"}))["skeletonId"].clone();
        for i in 0..3 {
            bs.push(ok(&h,"anim.bone.create",json!({"skeletonId":t,"root":{"x":i,"y":5},"tip":{"x":i+1,"y":5}}))["boneId"].clone());
        }
        let mut es = Vec::new();
        for i in 0..4 {
            let e =
                ok(&h, "element.create", json!({"type":"drawing","name":format!("Skin{i}")}))["elementIds"][0].clone();
            ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":if i<2 {&s}else{&t},"elementIds":[e]}));
            es.push(e);
        }
        let mut pegs = Vec::new();
        for i in 0..2 {
            pegs.push(
                ok(&h, "element.create", json!({"type":"peg","name":format!("Peg{i}")}))["elementIds"][0].clone(),
            );
        }
        let mut state = seed;
        for step in 0..150 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let a = (state >> 32) as usize;
            let b = (state >> 40) as usize;
            let bone = &bs[a % bs.len()];
            let sk = if b.is_multiple_of(2) { &s } else { &t };
            let (c, p) = match a % 14 {
                0 => ("anim.hierarchy.attach", json!({"childIds":[bone],"parentId":pegs[b%2]})),
                1 => ("anim.hierarchy.attach", json!({"childIds":[pegs[b%2]],"parentId":bone})),
                2 => ("anim.hierarchy.detach", json!({"nodeIds":[bone]})),
                3 => ("anim.bone.parent.set", json!({"boneId":bone,"parentBoneId":bs[b%bs.len()]})),
                4 => ("anim.bone.delete", json!({"boneIds":[bone]})),
                5 => ("anim.bone.create", json!({"skeletonId":sk,"root":{"x":0,"y":0},"tip":{"x":1,"y":0}})),
                6 => ("anim.skeleton.skin.add", json!({"skeletonId":sk,"elementIds":[es[b%4]]})),
                7 => ("anim.skeleton.skin.remove", json!({"skeletonId":sk,"elementIds":[es[b%4]]})),
                8 => ("edit.undo", json!({})),
                9 => ("edit.redo", json!({})),
                11 => ("edit.cut", json!({"context":"staging","objectIds":[bone]})),
                12 => ("edit.paste", json!({"context":"staging"})),
                13 => ("edit.delete", json!({"context":"staging","objectIds":[bone]})),
                _ => ("anim.hierarchy.attach", json!({"childIds":[bone],"parentId":bs[b%bs.len()]})),
            };
            println!("seed {seed} step {step} {c}");
            let r = h.invoke(Invocation::user(c, p));
            assert!(!r.error.as_ref().is_some_and(|e| e.code.contains("internal")), "seed {seed} step {step}: {r:?}");
            if c == "anim.bone.create" && r.is_ok() {
                bs.push(r.result.unwrap()["boneId"].clone());
            }
            structure(&h);
            for sk in [&s, &t] {
                ok(&h, "anim.skeleton.get", json!({"skeletonId":sk}));
            }
        }
    }
}

#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod c63b_r2_support;
use c63b_r2_support::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Invocation, Origin};
fn history(h: &ExecutorHandle) -> usize {
    ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len()
}
fn select(h: &ExecutorHandle, ids: Value) {
    ok(h, "edit.selection.set", json!({"context":"staging","ids":ids}));
}
fn body(h: &ExecutorHandle, b: &Value) -> [f64; 2] {
    let sc = scene(h);
    let m = &sc["camera"]["cameraToView"];
    let bs = sc["staging"]["bones"].as_array().unwrap().iter().flat_map(|s| s["bones"].as_array().unwrap());
    let v = bs.into_iter().find(|v| v["boneId"] == *b).unwrap();
    let x = (v["root"][0].as_f64().unwrap() + v["tip"][0].as_f64().unwrap()) / 2.0;
    let y = (v["root"][1].as_f64().unwrap() + v["tip"][1].as_f64().unwrap()) / 2.0;
    [
        m[0].as_f64().unwrap() * x + m[2].as_f64().unwrap() * y + m[4].as_f64().unwrap(),
        m[1].as_f64().unwrap() * x + m[3].as_f64().unwrap() * y + m[5].as_f64().unwrap(),
    ]
}
fn pointer(h: &ExecutorHandle, a: [f64; 2], b: [f64; 2], mods: Value) {
    let es:Vec<_>=(0..=8).map(|i|{let t=f64::from(i)/8.0;json!({"type":if i==0{"down"}else if i==8{"up"}else{"move"},"x":a[0]+t*(b[0]-a[0]),"y":a[1]+t*(b[1]-a[1]),"modifiers":mods})}).collect();
    let r = h.pointer(Origin::User, json!({"view":"cameraView","events":es}));
    assert!(r.is_ok(), "{r:?}");
}
fn semantic(h: &ExecutorHandle) -> Value {
    let d = h.snapshot().unwrap().unwrap();
    fn clean(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.remove("rev");
                for x in m.values_mut() {
                    clean(x);
                }
            }
            Value::Array(a) => {
                for x in a {
                    clean(x);
                }
            }
            _ => {}
        }
    }
    let mut es: Vec<_> = d.elements().map(|e| serde_json::to_value(e).unwrap()).collect();
    es.sort_by_key(|v| v["id"].as_str().unwrap().to_owned());
    let mut ds: Vec<_> = d.drawings().map(|e| serde_json::to_value(e).unwrap()).collect();
    ds.sort_by_key(|v| v["id"].as_str().unwrap().to_owned());
    let mut out = json!({"tree":tree(h),"elements":es,"drawings":ds});
    clean(&mut out);
    out
}
#[test]
fn case12_generic_deletion_routes_and_exact_undo() {
    for route in ["element.delete", "edit.delete", "edit.cut"] {
        for which in 0..4 {
            let h = fixture();
            let peg = create(&h, "peg", "Container");
            let before_sibling = create(&h, "drawing", "Before");
            let a = create(&h, "drawing", "Skin A");
            let b = create(&h, "drawing", "Skin B");
            let after = create(&h, "drawing", "After");
            ok(&h, "element.parent.set", json!({"elementIds":[before_sibling,a,b,after],"parentId":peg}));
            let s = skeleton(&h, json!([a, b]));
            let mut bs = chain(&h, &s);
            let last = bs.pop().unwrap();
            ok(&h, "anim.bone.delete", json!({"boneIds":[last]}));
            let other = create(&h, "drawing", "Unrelated");
            if which == 3 {
                let outer = skeleton(&h, json!([]));
                let skin = ok(&h, "anim.skeleton.get", json!({"skeletonId":outer}))["skinGroupId"].clone();
                let r = h.invoke(Invocation::user("element.parent.set", json!({"elementIds":[s],"parentId":skin})));
                if !r.is_ok() {
                    println!("nested skeleton refused: {:?}", r.error);
                    continue;
                }
            }
            let ids = match which {
                1 => json!([s, other]),
                2 => json!([s, bs[0]]),
                _ => json!([s]),
            };
            let before = semantic(&h);
            let ns = tree(&h);
            let mut old = place(&ns, &s);
            old.1 -= ns
                .iter()
                .filter(|n| {
                    n["parentId"] == old.0
                        && ids.as_array().unwrap().contains(&n["id"])
                        && n["id"] != s
                        && place(&ns, &n["id"]).1 < old.1
                })
                .count();
            let skin_group = ok(&h, "anim.skeleton.get", json!({"skeletonId":s}))["skinGroupId"].clone();
            let order = ns.iter().find(|n| n["id"] == skin_group).unwrap()["childIds"].as_array().unwrap().clone();
            let n = history(&h);
            ok(
                &h,
                route,
                if route == "element.delete" {
                    json!({"elementIds":ids})
                } else {
                    json!({"context":"timeline","objectIds":ids})
                },
            );
            assert_eq!(history(&h), n + 1);
            let after = tree(&h);
            assert!(!after.iter().any(|n| n["id"] == s || bs.contains(&n["id"])));
            if route == "edit.cut" {
                assert!(order.iter().all(|id| !after.iter().any(|n| n["id"] == *id)));
            } else {
                for (i, id) in order.iter().enumerate() {
                    assert_eq!(place(&after, id), (old.0.clone(), old.1 + i));
                }
            }
            if which == 1 {
                assert!(!after.iter().any(|n| n["id"] == other));
            }
            ok(&h, "edit.undo", json!({}));
            assert_eq!(semantic(&h), before, "{route} variant {which}");
        }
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
fn row_drop(h: &ExecutorHandle, id: &Value, to: &Value) {
    let rows = ok(h, "timeline.rows.list", json!({}))["rows"].as_array().unwrap().clone();
    let mut hidden_under: Option<u64> = None;
    let shown: Vec<_> = rows
        .iter()
        .filter(|r| {
            let depth = r["depth"].as_u64().unwrap();
            if hidden_under.is_some_and(|d| depth > d) {
                return false;
            }
            hidden_under = (r["collapsed"] == true).then_some(depth);
            true
        })
        .collect();
    if let (Some(a), Some(b)) =
        (shown.iter().position(|r| r["elementId"] == *id), shown.iter().position(|r| r["elementId"] == *to))
    {
        ok(h, "element.select", json!({"elementIds":[id],"mode":"replace"}));
        let _ = h.timing_replay(
            Origin::User,
            json!({"surface":"layers","zoomLevel":6,"firstFrame":1,"scrollTop":0,"platform":"windows"}),
            json!([{"x":40,"y":a as f64*22.0+11.0,"modifiers":[]},{"x":40,"y":b as f64*22.0+11.0,"modifiers":[]}]),
            true,
        );
    }
}
#[test]
fn case13_three_generated_sequences() {
    for seed in [631u64, 632, 633] {
        let h = fixture();
        let mut state = seed;
        for step in 0..150 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let a = (state >> 32) as usize;
            let b = (state >> 40) as usize;
            let mut ns = tree(&h);
            if !ns.iter().any(|n| n["kind"] == "skeleton" && n["name"] != "Rig") {
                let s = skeleton(&h, json!([]));
                chain(&h, &s);
                ns = tree(&h);
            }
            let rigs: Vec<_> = ns.iter().filter(|n| n["kind"] == "skeleton").collect();
            let bones: Vec<_> = ns.iter().filter(|n| n["kind"] == "bone").collect();
            let groups: Vec<_> = ns.iter().filter(|n| n["kind"] == "effectParameter").collect();
            let target = if a.is_multiple_of(3) && !groups.is_empty() {
                groups[a % groups.len()]["id"].clone()
            } else if !bones.is_empty() {
                bones[a % bones.len()]["id"].clone()
            } else {
                rigs[0]["id"].clone()
            };
            let rig = rigs[b % rigs.len()]["id"].clone();
            let (c, p) = match a % 10 {
                0 => ("element.delete", json!({"elementIds":[rig]})),
                1 => ("element.delete", json!({"elementIds":[target]})),
                2 => ("edit.delete", json!({"context":"timeline","objectIds":[target]})),
                3 => ("anim.hierarchy.detach", json!({"nodeIds":[target]})),
                4 => ("anim.hierarchy.attach", json!({"childIds":[target],"parentId":ns[b%ns.len()]["id"]})),
                5 => ("anim.bone.create", json!({"skeletonId":rig,"root":{"x":0,"y":2},"tip":{"x":1,"y":2}})),
                6 => ("edit.undo", json!({})),
                7 => ("edit.redo", json!({})),
                8 => {
                    row_drop(&h, &target, &ns[b % ns.len()]["id"]);
                    structure(&h);
                    continue;
                }
                _ => ("edit.cut", json!({"context":"timeline","objectIds":[target]})),
            };
            let r = h.invoke(Invocation::user(c, p));
            assert!(!r.error.as_ref().is_some_and(|e| e.code.contains("internal")), "seed {seed} step {step}: {r:?}");
            structure(&h);
        }
        println!("seed {seed}: 150 steps");
    }
}
#[test]
fn case14_automatic_skeleton_sibling_place() {
    for nested in [false, true] {
        for index in 0..3 {
            let h = fixture();
            let roots: Vec<_> = tree(&h)
                .iter()
                .filter(|n| n["parentId"].is_null() && n["kind"] != "camera")
                .map(|n| n["id"].clone())
                .collect();
            ok(&h, "element.delete", json!({"elementIds":roots}));
            let es: Vec<_> = (0..3).map(|i| create(&h, "drawing", &format!("Sibling {i}"))).collect();
            if nested {
                let p = create(&h, "peg", "Parent");
                ok(&h, "element.parent.set", json!({"elementIds":es,"parentId":p}));
            }
            if !nested {
                let mut order = vec![es[0].clone(), es[1].clone()];
                order.extend(
                    tree(&h)
                        .iter()
                        .filter(|n| n["parentId"].is_null() && !es.contains(&n["id"]))
                        .map(|n| n["id"].clone()),
                );
                order.push(es[2].clone());
                ok(&h, "element.order.set", json!({"order":"timeline","elementIds":order}));
            }
            let ns = tree(&h);
            let old = place(&ns, &es[index]);
            let parent = old.0.clone();
            let siblings: Vec<_> = ns.iter().filter(|n| n["parentId"] == parent).map(|n| n["id"].clone()).collect();
            let s = skeleton(&h, json!([es[index]]));
            let after = tree(&h);
            assert_eq!(place(&after, &s), old);
            let want: Vec<_> = siblings.into_iter().map(|id| if id == es[index] { s.clone() } else { id }).collect();
            let got: Vec<_> = after.iter().filter(|n| n["parentId"] == parent).map(|n| n["id"].clone()).collect();
            assert_eq!(got, want);
        }
    }
    let h = fixture();
    let a = create(&h, "drawing", "First");
    let b = create(&h, "drawing", "Second");
    let ns = tree(&h);
    let old = place(&ns, &a);
    let s = skeleton(&h, json!([b, a]));
    println!("multiple skins input [Second, First], old first {old:?}, skeleton {:?}", place(&tree(&h), &s));
}
#[test]
fn case15_default_names_commands_and_gestures() {
    let h = fixture();
    let s = skeleton(&h, json!([]));
    let a = bone(&h, &s, 0.0, 0.0);
    let b = bone(&h, &s, 0.0, 2.0);
    let name = |b: &Value| ok(&h, "element.get", json!({"elementId":b}))["name"].clone();
    assert_eq!(name(&a), "Bone 1");
    assert_eq!(name(&b), "Bone 2");
    ok(&h, "anim.bone.delete", json!({"boneIds":[a]}));
    let c = bone(&h, &s, 0.0, 3.0);
    println!("after deleting Bone 1: {}", name(&c));
    let t = skeleton(&h, json!([]));
    let d = bone(&h, &t, 0.0, -2.0);
    println!("second skeleton first: {}", name(&d));
    let h = fixture();
    let e = rectangle(&h, 100.0, 80.0, true);
    select(&h, json!([e]));
    ok(&h, "anim.tool.set", json!({"tool":"boneCreate"}));
    pointer(&h, [280.0, 280.0], [360.0, 280.0], json!([]));
    pointer(&h, [390.0, 280.0], [440.0, 280.0], json!([]));
    let names: Vec<_> = tree(&h).iter().filter(|n| n["kind"] == "bone").map(|n| n["name"].clone()).collect();
    assert!(names.contains(&json!("Bone 1")) && names.contains(&json!("Bone 2")), "{names:?}");
}
fn rest_world(h: &ExecutorHandle, s: &Value, b: &Value, tr: [f64; 5]) -> ([f64; 2], [f64; 2]) {
    let sk = ok(h, "anim.skeleton.get", json!({"skeletonId":s}));
    let bs = sk["bones"].as_array().unwrap();
    fn frame(bs: &[Value], id: &Value) -> ([f64; 2], f64) {
        let b = bs.iter().find(|b| b["id"] == *id).unwrap();
        let r = &b["rest"];
        let angle = r["rotation"].as_f64().unwrap().to_radians();
        if b["parentBoneId"].is_null() {
            ([r["x"].as_f64().unwrap(), r["y"].as_f64().unwrap()], angle)
        } else {
            let (p, t) = frame(bs, &b["parentBoneId"]);
            let parent = bs.iter().find(|p| p["id"] == b["parentBoneId"]).unwrap();
            let len = parent["rest"]["length"].as_f64().unwrap();
            ([p[0] + len * t.cos(), p[1] + len * t.sin()], t + angle)
        }
    }
    let (p, t) = frame(bs, b);
    let (si, co) = tr[0].to_radians().sin_cos();
    let map =
        |p: [f64; 2]| [co * tr[1] * p[0] - si * tr[2] * p[1] + tr[3], si * tr[1] * p[0] + co * tr[2] * p[1] + tr[4]];
    let root = map(p);
    let tip = map([p[0] + t.cos(), p[1] + t.sin()]);
    let len = (tip[0] - root[0]).hypot(tip[1] - root[1]);
    (root, [(tip[0] - root[0]) / len, (tip[1] - root[1]) / len])
}
#[test]
fn case16_generic_moves_keep_scene_rest_and_undo() {
    for family in 0..2 {
        for which in 0..3 {
            let h = fixture();
            let s = skeleton(&h, json!([]));
            let t = skeleton(&h, json!([]));
            let trs = [[30.0, 2.0, 1.0, 0.0, 0.0], [-20.0, 0.75, 1.5, 2.0, -1.0]];
            for (sk, tr) in [(&s, trs[0]), (&t, trs[1])] {
                ok(
                    &h,
                    "anim.transform.set",
                    json!({"nodeIds":[sk],"frame":1,"rotation":tr[0],"scale":{"x":tr[1],"y":tr[2]},"position":{"x":tr[3],"y":tr[4],"z":0}}),
                );
            }
            let parent = bone(&h, &s, 1.0, 1.0);
            let b = if which == 1 {
                ok(&h, "anim.bone.create", json!({"skeletonId":s,"parentBoneId":parent,"tip":{"x":3,"y":2}}))["boneId"]
                    .clone()
            } else {
                bone(&h, &s, 2.0, 1.0)
            };
            if which != 1 {
                ok(&h, "anim.bone.rest.set", json!({"boneId":b,"rotation":25}));
            }
            let before = ok(&h, "anim.skeleton.get", json!({"skeletonId":s}));
            let expected = rest_world(&h, &s, &b, trs[0]);
            let destination = if which == 2 {
                {
                    let q = rest_world(&h, &s, &b, trs[0]).0;
                    let (si, co) = trs[1][0].to_radians().sin_cos();
                    let dx = q[0] - trs[1][3];
                    let dy = q[1] - trs[1][4];
                    let x = (co * dx + si * dy) / trs[1][1];
                    let y = (-si * dx + co * dy) / trs[1][2];
                    bone(&h, &t, x - 1.0, y)
                }
            } else {
                parent
            };
            let (cmd, p) = if which == 1 {
                if family == 0 {
                    ("anim.hierarchy.detach", json!({"nodeIds":[b]}))
                } else {
                    ("element.parent.remove", json!({"elementIds":[b]}))
                }
            } else if family == 0 {
                ("anim.hierarchy.attach", json!({"childIds":[b],"parentId":destination}))
            } else {
                ("element.parent.set", json!({"elementIds":[b],"parentId":destination}))
            };
            ok(&h, cmd, p);
            let actual = rest_world(&h, if which == 2 { &t } else { &s }, &b, trs[usize::from(which == 2)]);
            for k in 0..2 {
                near(actual.0[k], expected.0[k], 1e-6);
                near(actual.1[k], expected.1[k], 1e-6);
            }
            ok(&h, "edit.undo", json!({}));
            assert_eq!(ok(&h, "anim.skeleton.get", json!({"skeletonId":s})), before);
        }
    }
}
#[test]
fn case17_click_select_toggle_empty_locked_no_undo() {
    for tool in
        ["boneCreate", "boneSetup", "boneManipulate", "boneInverse", "boneForward", "boneInfluence", "boneParent"]
    {
        let h = fixture();
        let s = skeleton(&h, json!([]));
        let a = bone(&h, &s, -1.0, 0.0);
        let b = bone(&h, &s, -1.0, 2.0);
        ok(&h, "anim.tool.set", json!({"tool":tool}));
        select(&h, json!([b]));
        let p = body(&h, &a);
        let n = history(&h);
        pointer(&h, p, p, json!([]));
        assert_eq!(ok(&h, "edit.selection.get", json!({"context":"staging"}))["ids"], json!([a]));
        pointer(&h, p, p, json!(["shift"]));
        assert_eq!(ok(&h, "edit.selection.get", json!({"context":"staging"}))["ids"], json!([]));
        select(&h, json!([b]));
        pointer(&h, [5.0, 5.0], [5.0, 5.0], json!([]));
        assert_eq!(ok(&h, "edit.selection.get", json!({"context":"staging"}))["ids"], json!([]));
        assert_eq!(history(&h), n);
        ok(&h, "element.lock.set", json!({"elementIds":[a],"locked":true}));
        let n = history(&h);
        pointer(&h, p, p, json!([]));
        assert!(!ok(&h, "edit.selection.get", json!({"context":"staging"}))["ids"].as_array().unwrap().contains(&a));
        assert_eq!(history(&h), n);
    }
}
#[test]
fn case18_selected_influence_zone_and_tight_box() {
    let h = fixture();
    let s = skeleton(&h, json!([]));
    let a = bone(&h, &s, -1.0, 0.0);
    let b = bone(&h, &s, -1.0, 2.0);
    for id in [&a, &b] {
        ok(
            &h,
            "anim.bone.influence.set",
            json!({"boneId":id,"type":"elliptical","lengthRadius":1.5,"widthRadius":0.7}),
        );
    }
    for id in [&a, &b] {
        ok(&h, "anim.bone.rest.set", json!({"boneId":id,"rotation":33}));
    }
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"showInfluence":false}));
    ok(&h, "anim.tool.set", json!({"tool":"boneInfluence"}));
    for selected in [&a, &b] {
        select(&h, json!([selected]));
        let sc = scene(&h);
        let zones: Vec<_> =
            sc["staging"]["bones"].as_array().unwrap().iter().flat_map(|s| s["zones"].as_array().unwrap()).collect();
        assert_eq!(zones.len(), 1);
        assert_eq!(zones[0]["boneId"], *selected);
        assert_eq!(zones[0]["points"].as_array().unwrap().len(), 32);
        let center = body(&h, selected);
        let boxv = &sc["staging"]["furniture"]["box"];
        // Default camera to view: recover fields-to-view scale from two known roots.
        let c0 = body(&h, &a);
        let c1 = body(&h, &b);
        let scale = (c1[1] - c0[1]).abs() / 2.0;
        let (si, co) = 33f64.to_radians().sin_cos();
        let ex = ((1.5 * co).powi(2) + (0.7 * si).powi(2)).sqrt() * scale;
        let ey = ((1.5 * si).powi(2) + (0.7 * co).powi(2)).sqrt() * scale;
        let sampled: Vec<_> = (0..32)
            .map(|i| {
                let (sn, cs) = (f64::from(i) * std::f64::consts::TAU / 32.0).sin_cos();
                [(1.5 * co * cs - 0.7 * si * sn) * scale, (1.5 * si * cs + 0.7 * co * sn) * scale]
            })
            .collect();
        let sx = sampled.iter().map(|p| p[0].abs()).fold(0.0, f64::max);
        let sy = sampled.iter().map(|p| p[1].abs()).fold(0.0, f64::max);
        for (k, want) in [center[0] - sx, center[1] - sy, center[0] + sx, center[1] + sy].iter().enumerate() {
            near(boxv[k].as_f64().unwrap(), *want, 1e-6);
        }
        // Section 19.6 explicitly defines the box from 32 samples, so do not
        // turn their chord error into a stricter analytic-ellipse requirement.
        assert!(sx <= ex + 1e-6 && sy <= ey + 1e-6);
        println!("ellipse analytical minus sampled extent: x {} px, y {} px", ex - sx, ey - sy);
        assert_eq!(sc["staging"]["furniture"]["handles"].as_array().unwrap().len(), 2);
    }
}

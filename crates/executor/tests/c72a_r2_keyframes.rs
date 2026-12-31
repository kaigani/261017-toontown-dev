#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod c13_support;
mod common;
use common::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tt_executor::ExecutorHandle;

fn make(h: &ExecutorHandle, ty: &str) -> String {
    ok(h, "fx.create", json!({"type":ty,"startFrame":1,"duration":40}))["effectIds"][0].as_str().unwrap().into()
}
fn params(ty: &str) -> &[&str] {
    if ty == "blur" {
        &["angle", "radius"]
    } else {
        &["addAlpha", "addBlue", "addGreen", "addRed", "multAlpha", "multBlue", "multGreen", "multRed"]
    }
}
fn stored(h: &ExecutorHandle, id: &str, ty: &str) -> BTreeMap<String, Value> {
    params(ty)
        .iter()
        .map(|p| {
            let r = ok(h, "anim.function.get", json!({"nodeId":id,"channel":p}));
            (p.to_string(), r["keys"].clone())
        })
        .collect()
}
fn together(h: &ExecutorHandle, id: &str, ty: &str) -> Vec<i64> {
    let all = stored(h, id, ty);
    let frames: Vec<Vec<i64>> = all
        .values()
        .map(|ks| ks.as_array().unwrap().iter().map(|k| k["frame"].as_f64().unwrap() as i64).collect())
        .collect();
    for f in &frames {
        assert_eq!(f, &frames[0], "{all:?}");
    }
    frames[0].clone()
}
fn key(h: &ExecutorHandle, id: &str, f: i64) {
    ok(h, "fx.keyframe.add", json!({"effectId":id,"frame":f}));
}
fn keyed(h: &ExecutorHandle, ty: &str) -> String {
    let id = make(h, ty);
    for f in [2, 3, 4, 20] {
        key(h, &id, f);
    }
    id
}
fn key_ref(h: &ExecutorHandle, id: &str, channel: &str, f: u32) -> String {
    let doc = h.snapshot().unwrap().unwrap();
    let e = doc.element(&tt_model::Id::parse(id).unwrap()).unwrap();
    let c = &e.channels().as_ref().unwrap()[channel];
    let k = c.keys().as_ref().unwrap().iter().find(|k| *k.frame() == f).unwrap();
    format!("{}/{}", c.id(), k.id())
}
fn step(h: &ExecutorHandle, id: &str, ty: &str, command: &str, p: Value) -> Value {
    let before = stored(h, id, ty);
    let n = ok(h, "edit.history.get", json!({"limit":1}))["position"].as_u64().unwrap();
    let r = ok(h, command, p);
    let after = stored(h, id, ty);
    together(h, id, ty);
    assert_eq!(ok(h, "edit.history.get", json!({"limit":1}))["position"], n + 1);
    ok(h, "edit.undo", json!({}));
    assert_eq!(stored(h, id, ty), before, "undo {command}");
    ok(h, "edit.redo", json!({}));
    assert_eq!(stored(h, id, ty), after, "redo {command}");
    r
}

#[test]
fn case01_writers_and_case06_undo() {
    for ty in ["blur", "colourTransform"] {
        let channel = if ty == "blur" { "radius" } else { "multRed" };
        for writer in 0..11 {
            let h = fixture();
            let id = keyed(&h, ty);
            let whole = json!([{"frame":7,"value":0.25},{"frame":30,"value":0.75}]);
            let (cmd, p) = match writer {
                0 => ("fx.params.set", json!({"effectId":id,"values":{channel:{"keyframes":whole}}})),
                1 => ("anim.function.set", json!({"nodeId":id,"channel":channel,"keys":whole})),
                2 => ("anim.function.key.add", json!({"nodeId":id,"channel":channel,"frame":8,"value":0.5})),
                3 => ("anim.function.key.set", json!({"nodeId":id,"channel":channel,"frame":3,"value":0.5})),
                4 => ("anim.function.key.duplicate", json!({"nodeId":id,"channel":channel,"frame":3,"toFrame":8})),
                5 | 6 => {
                    ok(&h, "anim.channel.copy", json!({"nodeId":id,"channels":[channel]}));
                    if writer == 5 {
                        ("anim.channel.paste", json!({"nodeIds":[id],"channels":[channel],"frame":8}))
                    } else {
                        ok(&h, "app.context.set", json!({"elementId":id,"frame":8}));
                        ("edit.paste", json!({"context":"functionEditor","destination":{"frame":8}}))
                    }
                }
                7 => ("fx.keyframe.add", json!({"effectId":id,"frame":8})),
                8 => ("fx.params.set", json!({"effectId":id,"frame":8,"values":{channel:0.5}})),
                9 => {
                    let body = json!({"effectType":ty,"dynamic":{channel:{"keyframes":whole}}});
                    let preset = ok(&h, "fx.preset.create", json!({"name":"Animated","body":body}))["presetId"].clone();
                    ("fx.preset.apply", json!({"effectId":id,"presetId":preset}))
                }
                _ => ("doc.object.patch", json!({"targets":[key_ref(&h,&id,channel,4)],"props":{"frame":8}})),
            };
            let r = step(&h, &id, ty, cmd, p);
            if matches!(writer, 2 | 4 | 5) {
                let mut want: Vec<_> = params(ty).iter().filter(|p| **p != channel).copied().collect();
                want.sort_unstable();
                assert_eq!(r["alsoChanged"], json!(want), "{cmd}");
            }
        }
    }
}

#[test]
fn case02_companion_curves() {
    for ty in ["blur", "colourTransform"] {
        for shape in ["held", "linear", "spline"] {
            let h = fixture();
            let id = make(&h, ty);
            let (a, b) = if ty == "blur" { ("radius", "angle") } else { ("multRed", "addRed") };
            for (p, end) in [(a, 1.0), (b, 90.0)] {
                ok(
                    &h,
                    "anim.function.set",
                    json!({"nodeId":id,"channel":p,"keys":[{"frame":2,"value":0,"preset":"linear"},{"frame":30,"value":end,"preset":"linear"}]}),
                );
            }
            if shape == "held" {
                ok(&h, "anim.function.key.set", json!({"nodeId":id,"channel":b,"frame":2,"constantSegment":true}));
            }
            if shape == "spline" {
                ok(&h, "anim.function.curveType.set", json!({"nodeId":id,"channel":b,"curveType":"spline"}));
                ok(&h, "anim.function.key.set", json!({"nodeId":id,"channel":b,"frame":2,"right":{"dt":8,"dv":20}}));
                ok(&h, "anim.function.key.set", json!({"nodeId":id,"channel":b,"frame":30,"left":{"dt":-8,"dv":-30}}));
            }
            let course = || {
                (1..=40)
                    .map(|f| ok(&h, "fx.params.get", json!({"effectId":id,"frame":f}))["values"][b].as_f64().unwrap())
                    .collect::<Vec<_>>()
            };
            let before = course();
            for f in [5, 9, 16, 23, 35] {
                ok(&h, "anim.function.key.add", json!({"nodeId":id,"channel":a,"frame":f,"value":0.5}));
                together(&h, &id, ty);
                for (i, (x, y)) in before.iter().zip(course()).enumerate() {
                    assert!(
                        (x - y).abs() <= if ty == "blur" { 0.001 } else { 0.5 },
                        "{ty} {shape} frame {}: {x} vs {y}",
                        i + 1
                    );
                }
            }
        }
    }
}

#[test]
fn case03_eased_three_doors() {
    for ty in ["blur", "colourTransform"] {
        let channel = if ty == "blur" { "radius" } else { "multRed" };
        let mut answers = Vec::new();
        for cmd in ["fx.keyframe.add", "fx.params.set", "anim.function.key.add"] {
            let h = fixture();
            let id = make(&h, ty);
            for p in params(ty) {
                let (a, b) = if p.starts_with("mult") { (0.1, 0.9) } else { (5.0, 60.0) };
                ok(
                    &h,
                    "anim.function.set",
                    json!({"nodeId":id,"channel":p,"keys":[{"frame":2,"value":a},{"frame":30,"value":b}]}),
                );
                ok(
                    &h,
                    "anim.function.preset.apply",
                    json!({"nodeId":id,"channel":p,"preset":"easeInOut","scope":"all"}),
                );
            }
            let p = match cmd {
                "fx.keyframe.add" => json!({"effectId":id,"frame":11,"values":{channel:0.5}}),
                "fx.params.set" => json!({"effectId":id,"frame":11,"values":{channel:0.5}}),
                _ => json!({"nodeId":id,"channel":channel,"frame":11,"value":0.5}),
            };
            step(&h, &id, ty, cmd, p);
            answers.push(stored(&h, &id, ty));
        }
        assert_eq!(answers[0], answers[1]);
        assert_eq!(answers[0], answers[2]);
    }
}

#[test]
fn case04_remove_and_last_constants() {
    for ty in ["blur", "colourTransform"] {
        for cmd in
            ["anim.function.key.remove", "anim.key.remove", "edit.delete", "anim.channel.cut", "fx.keyframe.remove"]
        {
            let h = fixture();
            let id = make(&h, ty);
            let p = if ty == "blur" { "radius" } else { "addRed" };
            let wanted: serde_json::Map<String, Value> = params(ty)
                .iter()
                .map(|name| (name.to_string(), json!(if name.starts_with("mult") { 0.5 } else { 17.0 })))
                .collect();
            ok(&h, "fx.keyframe.add", json!({"effectId":id,"frame":8,"values":wanted}));
            let q = match cmd {
                "anim.function.key.remove" => json!({"nodeId":id,"channel":p,"frames":[8]}),
                "anim.key.remove" => json!({"nodeIds":[id],"channels":[p],"frame":8}),
                "edit.delete" => json!({"context":"functionEditor","objectIds":[key_ref(&h,&id,p,8)]}),
                "anim.channel.cut" => json!({"nodeIds":[id],"channels":[p]}),
                _ => json!({"effectId":id,"frame":8}),
            };
            step(&h, &id, ty, cmd, q);
            assert!(together(&h, &id, ty).is_empty());
            let got = ok(&h, "fx.params.get", json!({"effectId":id,"frame":8}))["values"].clone();
            for (name, value) in &wanted {
                assert_eq!(got[name].as_f64(), value.as_f64(), "{cmd} {name}");
            }
        }
    }
}

#[test]
fn case05_adjacent_moves() {
    for channels in [json!(["radius"]), json!(["radius", "angle"])] {
        for (from, to) in [(2, 1), (2, 3), (4, 5), (20, 19)] {
            let h = fixture();
            let id = keyed(&h, "blur");
            let before = stored(&h, &id, "blur");
            let p = json!({"nodeId":id,"channels":channels,"fromFrame":from,"toFrame":to});
            if to == 3 {
                assert_eq!(err(&h, "anim.key.move", p).code, "anim.keyExists");
                assert_eq!(stored(&h, &id, "blur"), before);
            } else {
                step(&h, &id, "blur", "anim.key.move", p);
            }
        }
    }
}

#[test]
fn case07_ordinary_keys_are_independent() {
    let h = fixture();
    for id in [
        "scene:\"Intro\"/element:\"Bob-P\"".to_owned(),
        ok(&h, "anim.camera.current.get", json!({}))["cameraId"].as_str().unwrap().to_owned(),
    ] {
        let r = ok(&h, "anim.function.key.add", json!({"nodeId":id,"channel":"rotation","frame":8,"value":12}));
        assert!(r.get("alsoChanged").is_none());
        assert!(
            ok(
                &h,
                "anim.function.get",
                json!({"nodeId":id,"channel":if id.ends_with("Bob-P\"") { "scale.x" } else { "position.x" }})
            )["keys"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    let peg = "scene:\"Intro\"/element:\"Bob-P\"";
    let r = ok(&h, "anim.key.add", json!({"nodeIds":[peg],"channels":["scale"],"frame":9}));
    assert!(r.get("alsoChanged").is_none());
    assert_eq!(
        ok(&h, "anim.function.get", json!({"nodeId":peg,"channel":"rotation"}))["keys"].as_array().unwrap().len(),
        1
    );
    for id in [peg.to_owned(), ok(&h, "anim.camera.current.get", json!({}))["cameraId"].as_str().unwrap().to_owned()] {
        let r = ok(&h, "anim.key.add", json!({"nodeIds":[id],"channels":["position"],"frame":10}));
        assert!(r.get("alsoChanged").is_none());
        assert_eq!(
            ok(&h, "anim.function.get", json!({"nodeId":id,"channel":"rotation"}))["keys"].as_array().unwrap().len(),
            1
        );
    }
}

#[test]
fn case08_fraction_refusals() {
    let h = fixture();
    let id = keyed(&h, "colourTransform");
    let before = stored(&h, &id, "colourTransform");
    for (cmd, p) in [
        ("anim.function.key.add", json!({"nodeId":id,"channel":"addRed","frame":9,"value":0.5})),
        ("anim.function.key.set", json!({"nodeId":id,"channel":"addRed","frame":2,"value":0.5})),
        ("anim.function.set", json!({"nodeId":id,"channel":"addRed","keys":[{"frame":9,"value":0.5}]})),
        ("fx.params.set", json!({"effectId":id,"values":{"addRed":0.5}})),
    ] {
        assert_eq!(err(&h, cmd, p).code, "arg.invalid");
        assert_eq!(stored(&h, &id, "colourTransform"), before);
    }
    // Read an old document with a fractional addRed key, then paste that channel into a clean effect.
    let doc = h.snapshot().unwrap().unwrap();
    let altered = |e: &tt_model::entities::element::Element| {
        let mut v = serde_json::to_value(e).unwrap();
        if v["id"] == json!(id) {
            v["channels"]["addRed"]["keys"][0]["value"] = json!(0.5);
        }
        tt_model::object::from_json(&v).unwrap()
    };
    let parts = tt_model::document::DocumentParts {
        document_rev: doc.document_rev(),
        project: doc.project().clone(),
        palettes: doc.palettes().cloned().collect(),
        banks: doc.banks().cloned().collect(),
        drawings: doc.drawings().cloned().collect(),
        scenes: doc.scenes().cloned().collect(),
        elements: doc.elements().map(altered).collect(),
        library: doc.library().clone(),
    };
    let other = ExecutorHandle::spawn(tt_executor::ExecutorConfig::default()).unwrap();
    assert!(other.open_document(tt_model::document::Document::from_parts(parts).unwrap(), None, false).is_ok());
    let target = keyed(&other, "colourTransform");
    ok(&other, "anim.channel.copy", json!({"nodeId":id,"channels":["addRed"]}));
    let before = stored(&other, &target, "colourTransform");
    assert_eq!(
        err(&other, "anim.channel.paste", json!({"nodeIds":[target],"channels":["addRed"],"frame":8})).code,
        "arg.invalid"
    );
    assert_eq!(stored(&other, &target, "colourTransform"), before);
    ok(&h, "anim.function.key.set", json!({"nodeId":id,"channel":"multRed","frame":2,"value":0.5}));
}

#[test]
fn case09_seeded_walk_300() {
    let dir = c13_support::tmp();
    let mut h = c13_support::spawn(&dir);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let id = make(&h, "colourTransform");
    let mut seed = 0xc72a_u64;
    for i in 0..300 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let f = 1 + ((seed >> 32) % 40) as i64;
        let frames = together(&h, &id, "colourTransform");
        match i % 7 {
            0..=2 => {
                ok(&h, "fx.params.set", json!({"effectId":id,"frame":f,"values":{"multRed":(seed%100) as f64/100.0}}));
            }
            3 => {
                key(&h, &id, f);
            }
            4 => {
                if let Some(f) = frames.first() {
                    ok(&h, "anim.function.key.remove", json!({"nodeId":id,"channel":"addBlue","frames":[f]}));
                }
            }
            5 => {
                if !frames.is_empty() {
                    let before = stored(&h, &id, "colourTransform");
                    ok(&h, "edit.undo", json!({}));
                    together(&h, &id, "colourTransform");
                    ok(&h, "edit.redo", json!({}));
                    assert_eq!(stored(&h, &id, "colourTransform"), before);
                }
            }
            _ => {
                if i % 35 == 34 {
                    let before = stored(&h, &id, "colourTransform");
                    let path = dir.join(format!("Walk{i}.animpkg"));
                    c13_support::job_ok(&h, "project.saveAs", json!({"path":path}));
                    drop(h);
                    h = c13_support::spawn(&dir);
                    c13_support::job_ok(&h, "project.open", json!({"path":path}));
                    assert_eq!(stored(&h, &id, "colourTransform"), before);
                }
            }
        }
        together(&h, &id, "colourTransform");
    }
}

#[test]
fn case06_property_patch_names_changed_functions_in_event() {
    let h = fixture();
    let id = keyed(&h, "blur");
    let rx = h.subscribe();
    ok(&h, "doc.object.patch", json!({"targets":[key_ref(&h,&id,"radius",4)],"props":{"frame":8}}));
    together(&h, &id, "blur");
    let all: Vec<_> = rx.try_iter().filter(|e| e.name == "anim.changed").collect();
    assert_eq!(all.len(), 1, "one animation event naming every changed function: {all:?}");
    assert_eq!(all[0].payload["channels"], json!(["angle", "radius"]));
}

#[test]
fn case05_adjacent_group_moves_in_one_atomic_step() {
    for delta in [-1, 1] {
        for selected in [vec![2, 3], vec![2, 3, 4, 20]] {
            let h = fixture();
            let id = keyed(&h, "blur");
            let before = stored(&h, &id, "blur");
            let mut ordered = selected.clone();
            if delta > 0 {
                ordered.reverse();
            }
            let steps:Vec<_>=ordered.iter().map(|f|json!({"id":"anim.key.move","params":{"nodeId":id,"channels":["radius"],"fromFrame":f,"toFrame":f+delta}})).collect();
            let n = ok(&h, "edit.history.get", json!({}))["position"].as_u64().unwrap();
            let r = batch(&h, json!({"label":"Move adjacent effect keys","atomic":true,"steps":steps}));
            if delta > 0 && selected.len() == 2 {
                assert_eq!(r.error.unwrap().code, "batch.stepFailed");
                assert_eq!(stored(&h, &id, "blur"), before);
                continue;
            }
            assert!(r.is_ok(), "{r:?}");
            let after = stored(&h, &id, "blur");
            let want: Vec<_> =
                [2, 3, 4, 20].into_iter().map(|f| if selected.contains(&f) { f + delta } else { f }).collect();
            assert_eq!(together(&h, &id, "blur"), want);
            assert_eq!(ok(&h, "edit.history.get", json!({}))["position"], n + 1);
            ok(&h, "edit.undo", json!({}));
            assert_eq!(stored(&h, &id, "blur"), before);
            ok(&h, "edit.redo", json!({}));
            assert_eq!(stored(&h, &id, "blur"), after);
        }
    }
}

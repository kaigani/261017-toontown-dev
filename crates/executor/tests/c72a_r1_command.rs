#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

mod c13_support;
mod c33_support;
mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const SCENE: &str = "scene:\"Intro\"";
fn el(n: &str) -> String {
    format!("{SCENE}/element:\"{n}\"")
}
fn make(h: &ExecutorHandle, ty: &str, p: Value) -> String {
    let mut q = json!({"type":ty,"sceneId":SCENE,"startFrame":3,"duration":21});
    q.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
    ok(h, "fx.create", q)["effectIds"][0].as_str().unwrap().to_owned()
}
fn values(h: &ExecutorHandle, id: &str, f: i64) -> Value {
    ok(h, "fx.params.get", json!({"effectId":id,"frame":f}))["values"].clone()
}
fn state(h: &ExecutorHandle, id: &str) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.remove("rev");
                for v in m.values_mut() {
                    strip(v);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut r = ok(h, "fx.get", json!({"effectId":id,"includeCurves":true}));
    strip(&mut r);
    r
}
fn steps(h: &ExecutorHandle) -> u64 {
    ok(h, "edit.history.get", json!({"limit":1}))["position"].as_u64().unwrap()
}

fn tree_state(h: &ExecutorHandle) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.remove("rev");
                for v in m.values_mut() {
                    strip(v);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let d = h.snapshot().unwrap().unwrap();
    let es: Vec<_> = d.elements().map(|e| serde_json::to_value(e).unwrap()).collect();
    let ss: Vec<_> = d.scenes().map(|s| serde_json::to_value(s).unwrap()).collect();
    let mut out = json!({"elements":es,"scenes":ss});
    strip(&mut out);
    out
}
fn keys(h: &ExecutorHandle, id: &str) -> Value {
    ok(h, "fx.keyframe.list", json!({"effectId":id}))["keyframes"].clone()
}
fn key(h: &ExecutorHandle, id: &str, f: i64, v: Value) -> Value {
    ok(h, "fx.keyframe.add", json!({"effectId":id,"frame":f,"values":v}))
}

#[test]
fn case20_creation_defaults_counts_and_atomic_children() {
    let h = fixture();
    let defaults = [
        (
            "colourTransform",
            json!({"multRed":1.0,"multGreen":1.0,"multBlue":1.0,"multAlpha":1.0,"addRed":0,"addGreen":0,"addBlue":0,"addAlpha":0,"flatten":false}),
        ),
        ("clipping", json!({"inverted":false})),
        ("blur", json!({"radius":4.0,"angle":0.0,"radial":true})),
        ("shake", json!({"amplitude":0.5,"waveTime":4,"decayHalfLifeFrames":6,"axis":"xy"})),
    ];
    for (ty, want) in defaults {
        let id = make(&h, ty, json!({}));
        assert_eq!(values(&h, &id, 3), want);
    }
    let id = make(&h, "dropShadow", json!({}));
    let v = values(&h, &id, 3);
    assert_eq!(v["parentColourTransformMode"], "drawingsOnly");
    assert_eq!(v["opacity"], 50);
    assert_eq!(v["hideElements"], false);
    assert_eq!(v["transform"]["origin"], json!({"x":0.2,"y":-0.2}));
    for count in [1, 99] {
        let n = steps(&h);
        let r = ok(&h, "fx.create", json!({"type":"blur","count":count}));
        assert_eq!(r["effectIds"].as_array().unwrap().len(), count);
        assert_eq!(steps(&h), n + 1);
    }
    for count in [0, 100] {
        let n = steps(&h);
        assert_eq!(err(&h, "fx.create", json!({"type":"blur","count":count})).code, "element.countOutOfRange");
        assert_eq!(steps(&h), n);
    }
    for children in
        [json!([el("Bob"), el("Bob")]), json!([el("Bob-P"), el("Bob")]), json!([el("Background"), el("Dialogue")])]
    {
        let before = tree_state(&h);
        let e = run(&h, "fx.create", json!({"type":"blur","childIds":children}));
        assert_ne!(e.error.as_ref().map(|e| e.code.as_str()), Some("internal"));
        if e.is_ok() {
            ok(&h, "edit.undo", json!({}));
        }
        assert_eq!(before, tree_state(&h));
    }
    let before = tree_state(&h);
    assert!(!run(&h, "fx.create", json!({"type":"blur","parentId":el("Bob-P"),"childIds":[el("Bob-P")]})).is_ok());
    assert_eq!(before, tree_state(&h));
}

#[test]
fn case20_names_and_default_timing() {
    let h = fixture();
    let id = ok(&h, "fx.create", json!({"type":"blur","name":"abcdefghijklmnopqrst"}))["effectIds"][0].clone();
    let v = ok(&h, "fx.get", json!({"effectId":id}));
    assert_eq!(v["startFrame"], 1);
    assert_eq!(v["duration"], 48);
    // A name may be normalized before validation; the sentence specifies valid names, not that trimming is refused.
    let trimmed = ok(&h, "fx.create", json!({"type":"blur","name":" leading "}))["effectIds"][0].clone();
    assert_eq!(ok(&h, "fx.get", json!({"effectId":trimmed}))["name"], "leading");
    let mut bad = vec![String::new(), "x".repeat(21), "abcdefghijklmnopqrst".into()];
    for c in ['.', '*', '/', '\\', '<', '>', ':', '?', '"', '|'] {
        bad.push(format!("a{c}b"));
    }
    for name in bad {
        let n = steps(&h);
        let e = err(&h, "fx.create", json!({"type":"blur","name":name}));
        assert!(e.code.starts_with("element.name"), "{name}: {e:?}");
        assert_eq!(steps(&h), n);
    }
    let n = steps(&h);
    let id = make(&h, "blur", json!({"childIds":[el("Background"),el("Bob")]}));
    assert_eq!(steps(&h), n + 1);
    let before = state(&h, &id);
    ok(&h, "edit.undo", json!({}));
    ok(&h, "edit.redo", json!({}));
    assert_eq!(before, state(&h, &id));
}

#[test]
fn case21_numeric_ranges_details_clamp_and_atomicity() {
    let h = fixture();
    let mut ranges = Vec::new();
    for p in ["multRed", "multGreen", "multBlue", "multAlpha"] {
        ranges.push(("colourTransform", p, 0.0, 1.0));
    }
    for p in ["addRed", "addGreen", "addBlue", "addAlpha"] {
        ranges.push(("colourTransform", p, -255.0, 255.0));
    }
    ranges.extend([
        ("blur", "radius", 0.0, 100.0),
        ("blur", "angle", 0.0, 360.0),
        ("shake", "waveTime", 1.0, 999.0),
        ("shake", "decayHalfLifeFrames", 0.1, 999.0),
        ("shake", "amplitude", 0.0, 100.0),
        ("dropShadow", "opacity", 0.0, 100.0),
    ]);
    for (ty, p, min, max) in ranges {
        let id = make(&h, ty, json!({}));
        for (bound, past, code) in [(min, min - 1.0, "fx.valueBelowMinimum"), (max, max + 1.0, "fx.valueAboveMaximum")]
        {
            ok(&h, "fx.params.set", json!({"effectId":id,"frame":3,"values":{p:bound}}));
            let before = state(&h, &id);
            let n = steps(&h);
            let e = err(&h, "fx.params.set", json!({"effectId":id,"frame":3,"values":{p:past}}));
            assert_eq!(e.code, code);
            assert_eq!(e.details["param"], p);
            assert_eq!(e.details["min"].as_f64(), Some(min));
            assert_eq!(e.details["max"].as_f64(), Some(max));
            assert_eq!(before, state(&h, &id));
            assert_eq!(steps(&h), n);
            let r = ok(&h, "fx.params.set", json!({"effectId":id,"frame":3,"values":{p:past},"clamp":true}));
            assert_eq!(r["clamped"], json!([p]));
            assert_eq!(values(&h, &id, 3)[p].as_f64(), Some(bound));
        }
        for bad in [json!({p:"NaN"}), json!({p:"4"}), json!({"bogus":5})] {
            let before = state(&h, &id);
            assert!(!run(&h, "fx.params.set", json!({"effectId":id,"values":bad})).is_ok());
            assert_eq!(before, state(&h, &id));
        }
    }
    let id = make(&h, "blur", json!({}));
    let before = state(&h, &id);
    assert_eq!(
        err(&h, "fx.params.set", json!({"effectId":id,"values":{"radius":50,"angle":361}})).code,
        "fx.valueAboveMaximum"
    );
    assert_eq!(before, state(&h, &id));
    for (ty, p) in [("shake", "waveTime"), ("dropShadow", "opacity"), ("colourTransform", "addRed")] {
        let id = make(&h, ty, json!({}));
        assert!(!run(&h, "fx.params.set", json!({"effectId":id,"values":{p:1.5}})).is_ok());
    }
}

#[test]
fn case22_autokey_static_and_last_key() {
    for (ty, p, q) in
        [("blur", "radius", "angle"), ("colourTransform", "multAlpha", "multRed"), ("shake", "amplitude", "amplitude")]
    {
        let h = fixture();
        let id = make(&h, ty, json!({}));
        let set = |f, v| ok(&h, "fx.params.set", json!({"effectId":id,"frame":f,"values":{p:v}}));
        assert_eq!(set(5, 0.2)["keyframeCreated"], false);
        assert!(keys(&h, &id).as_array().unwrap().is_empty());
        key(&h, &id, 3, json!({p:0.2}));
        key(&h, &id, 23, json!({p:0.8}));
        let interpolated = values(&h, &id, 13)[q].clone();
        assert_eq!(set(13, 0.4)["keyframeCreated"], true);
        if q != p {
            assert_eq!(values(&h, &id, 13)[q], interpolated);
        }
        assert_eq!(set(13, 0.5)["keyframeCreated"], false);
        let n = steps(&h);
        assert_eq!(key(&h, &id, 13, json!({}))["created"], false);
        assert_eq!(steps(&h), n);
        let call = json!({"effectId":id,"frame":13,"keyMode":"static","values":{p:0.6}});
        let before = state(&h, &id);
        assert_eq!(run(&h, "fx.params.set", call.clone()).status, tt_executor::Status::NeedsConfirmation);
        assert_eq!(before, state(&h, &id));
        let mut yes = call;
        yes["confirm"] = json!(true);
        ok(&h, "fx.params.set", yes);
        assert!(keys(&h, &id).as_array().unwrap().is_empty());
        assert_eq!(values(&h, &id, 3)[p], 0.6);
        key(&h, &id, 10, json!({p:0.7}));
        ok(&h, "fx.keyframe.remove", json!({"effectId":id,"frame":10}));
        assert_eq!(values(&h, &id, 3)[p], 0.7);
        for f in [2, 24] {
            assert_eq!(err(&h, "fx.keyframe.add", json!({"effectId":id,"frame":f})).code, "fx.frameOutsideSpan");
        }
    }
}

#[test]
fn case23_timing_scale_crop_collision_and_generic() {
    let h = fixture();
    let id = make(&h, "blur", json!({}));
    key(&h, &id, 3, json!({"radius":10}));
    key(&h, &id, 23, json!({"radius":30}));
    let call = json!({"effectId":id,"duration":11,"scaleKeys":false});
    let before = state(&h, &id);
    let e = run(&h, "fx.timing.set", call.clone());
    assert_eq!(e.status, tt_executor::Status::NeedsConfirmation);
    assert_eq!(e.result.unwrap()["consequences"]["removedKeyframes"], json!([23]));
    assert_eq!(before, state(&h, &id));
    ok(&h, "fx.timing.set", json!({"effectId":id,"duration":11,"scaleKeys":false,"confirm":true}));
    assert!(keys(&h, &id).as_array().unwrap().iter().all(|k| k["frame"].as_i64().unwrap() <= 13));
    ok(&h, "edit.undo", json!({}));
    ok(&h, "fx.timing.set", json!({"effectId":id,"duration":41,"scaleKeys":true}));
    assert_eq!(keys(&h, &id)[1]["frame"], 43);
    ok(&h, "edit.undo", json!({}));
    ok(&h, "fx.timing.set", json!({"effectId":id,"duration":1,"scaleKeys":true}));
    assert_eq!(keys(&h, &id).as_array().unwrap().len(), 1);
    for loops in [1, 999] {
        ok(&h, "fx.timing.set", json!({"effectId":id,"loops":loops}));
        assert_eq!(state(&h, &id)["loops"], loops);
    }
    for loops in [0, 1000] {
        assert!(!run(&h, "fx.timing.set", json!({"effectId":id,"loops":loops})).is_ok());
    }
    ok(&h, "fx.timing.set", json!({"effectId":id,"startFrame":5,"duration":17,"loops":2}));
    let fx = state(&h, &id);
    ok(&h, "edit.undo", json!({}));
    ok(&h, "element.timing.set", json!({"elementIds":[id],"start":5,"duration":34,"loops":2}));
    assert_eq!(state(&h, &id), fx);
}

#[test]
fn case24_function_editor_same_curve() {
    let h = fixture();
    let id = make(&h, "blur", json!({}));
    key(&h, &id, 3, json!({"radius":0}));
    key(&h, &id, 23, json!({"radius":40}));
    ok(&h, "fx.params.set", json!({"effectId":id,"frame":13,"values":{"radius":20}}));
    ok(&h, "anim.function.key.set", json!({"nodeId":id,"channel":"radius","frame":13,"value":27}));
    assert_eq!(values(&h, &id, 13)["radius"], 27.0);
    let before = values(&h, &id, 8)["radius"].clone();
    ok(
        &h,
        "anim.function.preset.apply",
        json!({"nodeId":id,"channel":"radius","preset":"slowAcceleration","scope":"all"}),
    );
    assert_ne!(before, values(&h, &id, 8)["radius"]);
    ok(&h, "anim.function.key.remove", json!({"nodeId":id,"channel":"radius","frames":[13]}));
    let full = state(&h, &id);
    assert!(!full["dynamic"]["radius"]["keyframes"].as_array().unwrap().iter().any(|k| k["frame"] == 13));
    let listed = keys(&h, &id);
    assert!(
        !listed.as_array().unwrap().iter().any(|k| k["frame"] == 13),
        "deleted radius point at 13, but fx.keyframe.list still reports {listed}; curves: {}",
        full["dynamic"]
    );
}

#[test]
fn case25_slots_cycles_delete_and_undo() {
    let h = fixture();
    let c = make(&h, "clipping", json!({}));
    let slots = |h: &ExecutorHandle| ok(h, "fx.paramElement.list", json!({"effectId":c}))["slots"].clone();
    let empty = slots(&h);
    ok(&h, "fx.paramElement.add", json!({"effectId":c,"slot":"mask","elementIds":[el("Bob")]}));
    let added = slots(&h);
    assert_ne!(added, empty);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(slots(&h), empty);
    ok(&h, "edit.redo", json!({}));
    assert_eq!(slots(&h), added);
    for (slot, ids, code) in [
        ("sprites", json!([el("Background")]), "fx.slotNotFound"),
        ("mask", json!([el("Dialogue")]), "fx.invalidAttachment"),
        ("mask", json!([c]), "fx.invalidAttachment"),
    ] {
        assert_eq!(err(&h, "fx.paramElement.add", json!({"effectId":c,"slot":slot,"elementIds":ids})).code, code);
        assert_eq!(slots(&h), added);
    }
    let parameter = added[0]["elementId"].clone();
    assert!(!run(&h, "element.delete", json!({"elementIds":[parameter]})).is_ok());
    ok(&h, "fx.paramElement.remove", json!({"effectId":c,"slot":"mask","elementIds":[el("Bob")]}));
    assert_eq!(slots(&h), empty);
    ok(&h, "edit.undo", json!({}));
    ok(&h, "element.delete", json!({"elementIds":[c]}));
    assert!(!run(&h, "element.get", json!({"elementId":parameter})).is_ok());
    assert!(run(&h, "element.get", json!({"elementId":el("Bob")})).is_ok());
    ok(&h, "edit.undo", json!({}));
    assert_eq!(slots(&h), added);
}

#[test]
fn case27_events_on_action_undo_redo_and_noops() {
    let h = fixture();
    let id = make(&h, "blur", json!({}));
    let actions = [
        ("fx.params.set", json!({"effectId":id,"frame":3,"values":{"radius":12}}), "params"),
        ("fx.keyframe.add", json!({"effectId":id,"frame":7}), "keyframes"),
        ("fx.timing.set", json!({"effectId":id,"startFrame":4}), "timing"),
    ];
    for (command, p, what) in actions {
        for (cmd, p) in [(command, p), ("edit.undo", json!({})), ("edit.redo", json!({}))] {
            let rx = h.subscribe();
            ok(&h, cmd, p);
            let es: Vec<_> = rx.try_iter().filter(|e| e.name == "fx.changed").collect();
            assert_eq!(es.len(), 1, "{cmd}: {es:?}");
            assert_eq!(es[0].payload["what"], what);
            assert_eq!(es[0].payload["effectId"], id);
        }
    }
    for p in [json!({"radius":12}), json!({"radius":101})] {
        let n = steps(&h);
        let rx = h.subscribe();
        run(&h, "fx.params.set", json!({"effectId":id,"frame":8,"values":p}));
        assert_eq!(steps(&h), n);
        assert_eq!(rx.try_iter().filter(|e| e.name == "fx.changed").count(), 0);
    }
}

#[test]
fn case26_duplicate_and_paste_deep_effect_records() {
    let h = fixture();
    c33_support::clear(&h);
    let c = c33_support::solids(&h, 1);
    let ink = c33_support::square(&h, "ReviewInk", 100.0, &c[0].0);
    let matte = c33_support::square(&h, "ReviewMatte", 200.0, &c[0].0);
    let tint = make(&h, "colourTransform", json!({"name":"ReviewTint","childIds":[ink]}));
    key(&h, &tint, 3, json!({"multAlpha":0.5}));
    key(&h, &tint, 23, json!({"multAlpha":0.8}));
    let clip = make(&h, "clipping", json!({"name":"ReviewClip","childIds":[tint]}));
    ok(&h, "fx.paramElement.add", json!({"effectId":clip,"slot":"mask","elementIds":[matte]}));
    // The interim for element compositions requires the mask to be listed, too. Render the whole scene while hiding each copy instead.
    let scene_picture = || {
        c33_support::render(&h, json!({"sceneId":SCENE,"frame":7,"width":320,"height":180,"background":"transparent"}))
            .png
    };
    let original = scene_picture();
    let dup = ok(&h, "element.duplicate", json!({"elementIds":[clip]}))["elementIds"][0].as_str().unwrap().to_owned();
    assert_ne!(dup, clip);
    ok(&h, "element.visibility.set", json!({"elementIds":[clip],"scope":"scene","visible":false}));
    assert_eq!(original, scene_picture());
    let slots = ok(&h, "fx.paramElement.list", json!({"effectId":dup}))["slots"].clone();
    assert_ne!(
        slots[0]["elementId"],
        ok(&h, "fx.paramElement.list", json!({"effectId":clip}))["slots"][0]["elementId"]
    );
    let nested = ok(&h, "fx.list", json!({"underElementId":dup}))["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "colourTransform")
        .unwrap()["id"]
        .clone();
    ok(&h, "fx.params.set", json!({"effectId":nested,"frame":7,"values":{"multAlpha":0}}));
    assert_ne!(original, scene_picture());
    ok(&h, "element.visibility.set", json!({"elementIds":[dup],"scope":"scene","visible":false}));
    ok(&h, "element.visibility.set", json!({"elementIds":[clip],"scope":"scene","visible":true}));
    assert_eq!(original, scene_picture());
    ok(&h, "edit.copy", json!({"context":"staging","objectIds":[clip]}));
    let pasted = ok(&h, "edit.paste", json!({"context":"staging"}));
    let made = pasted["createdIds"].as_array().unwrap();
    let all = ok(&h, "fx.list", json!({"sceneId":SCENE}))["effects"].as_array().unwrap().clone();
    let root = all.iter().find(|e| e["type"] == "clipping" && made.contains(&e["id"])).unwrap()["id"].clone();
    let tint = all.iter().find(|e| e["type"] == "colourTransform" && made.contains(&e["id"])).unwrap()["id"].clone();
    assert_ne!(root, json!(clip));
    ok(&h, "element.visibility.set", json!({"elementIds":[clip],"scope":"scene","visible":false}));
    assert_eq!(original, scene_picture());
    ok(&h, "fx.params.set", json!({"effectId":tint,"frame":7,"values":{"multAlpha":0}}));
    assert_ne!(original, scene_picture());
    ok(&h, "element.visibility.set", json!({"elementIds":[root],"scope":"scene","visible":false}));
    ok(&h, "element.visibility.set", json!({"elementIds":[clip],"scope":"scene","visible":true}));
    assert_eq!(original, scene_picture());
}

#[test]
fn case28_seeded_walk_400_steps_with_reopen() {
    let dir = c13_support::tmp();
    let mut h = c13_support::spawn(&dir);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    c33_support::clear(&h);
    let colour = c33_support::solids(&h, 1);
    c33_support::square(&h, "WalkInk", 80.0, &colour[0].0);
    let peg = ok(&h, "element.create", json!({"type":"peg","name":"WalkPeg"}))["elementIds"][0].clone();
    let list = |h: &ExecutorHandle| ok(h, "fx.list", json!({"sceneId":SCENE}))["effects"].clone();
    let read = |h: &ExecutorHandle| {
        let effects = list(h);
        let own: Vec<_> = effects
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["name"].as_str().unwrap().starts_with("Walk"))
            .map(|e| state(h, e["id"].as_str().unwrap()))
            .collect();
        json!(own)
    };
    let picture = |h: &ExecutorHandle| {
        c33_support::render(h, json!({"sceneId":SCENE,"frame":7,"width":96,"height":54,"background":"transparent"})).png
    };
    let mut seed = 0xc72a_1234_u64;
    for step in 0..400 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let effects = list(&h);
        let own: Vec<_> =
            effects.as_array().unwrap().iter().filter(|e| e["name"].as_str().unwrap().starts_with("Walk")).collect();
        let before = read(&h);
        let n = steps(&h);
        let choice = seed % 9;
        let (command, params) = if own.is_empty() || choice == 0 {
            (
                "fx.create",
                json!({"type":if seed&1==0{"blur"}else{"clipping"},"name":format!("Walk{step}"),"startFrame":3,"duration":21}),
            )
        } else {
            let e = own[(seed as usize >> 8) % own.len()];
            let id = e["id"].clone();
            let blur = e["type"] == "blur";
            match choice {
                1 => ("element.delete", json!({"elementIds":[id]})),
                2 => ("element.parent.set", json!({"elementIds":[id],"parentId":peg})),
                3 => (
                    "fx.params.set",
                    json!({"effectId":id,"frame":7,"values":if blur{json!({"radius":seed%101})}else{json!({"inverted":seed&1==0})}}),
                ),
                4 if blur => {
                    ("fx.keyframe.add", json!({"effectId":id,"frame":3+(seed%21),"values":{"radius":seed%101}}))
                }
                5 => ("fx.timing.set", json!({"effectId":id,"duration":10+seed%12,"scaleKeys":true})),
                6 if !blur => {
                    ("fx.paramElement.add", json!({"effectId":id,"slot":"mask","elementIds":[el("WalkInk")]}))
                }
                7 => ("edit.undo", json!({})),
                8 => ("edit.redo", json!({})),
                _ => (
                    "fx.params.set",
                    json!({"effectId":id,"values":if blur{json!({"radial":seed&1==0})}else{json!({"inverted":seed&1==0})}}),
                ),
            }
        };
        let result = run(&h, command, params.clone());
        assert!(
            !result.error.as_ref().is_some_and(|e| e.code == "internal" || e.code.starts_with("internal.")),
            "step {step} {command} {params}: {result:?}"
        );
        assert_eq!(h.caught_panics().unwrap(), 0);
        if command != "edit.undo" && command != "edit.redo" && steps(&h) > n {
            let after = read(&h);
            ok(&h, "edit.undo", json!({}));
            assert_eq!(read(&h), before, "step {step} undo");
            ok(&h, "edit.redo", json!({}));
            assert_eq!(read(&h), after, "step {step} redo");
        }
        if (step + 1) % 100 == 0 {
            let before = list(&h);
            let png = picture(&h);
            let path = dir.join(format!("Walk{step}.animpkg"));
            c13_support::job_ok(&h, "project.saveAs", json!({"path":path}));
            drop(h);
            h = c13_support::spawn(&dir);
            c13_support::job_ok(&h, "project.open", json!({"path":path}));
            assert_eq!(list(&h), before);
            assert_eq!(picture(&h), png);
        }
    }
}

#[test]
fn case20_child_span_old_order_one_step() {
    let h = fixture();
    let before = tree_state(&h);
    let n = steps(&h);
    let id=ok(&h,"fx.create",json!({"type":"blur","name":"Around","childIds":[el("Bob"),el("Background")]}))["effectIds"][0].as_str().unwrap().to_owned();
    let record = state(&h, &id);
    assert_eq!(record["startFrame"], 1);
    assert_eq!(record["duration"], 48);
    assert_eq!(steps(&h), n + 1);
    let d = h.snapshot().unwrap().unwrap();
    let s = d.scenes().find(|s| s.name() == "Intro").unwrap();
    fn find<'a>(
        nodes: &'a [tt_model::entities::scene::TreeNode],
        id: &str,
    ) -> Option<&'a tt_model::entities::scene::TreeNode> {
        for n in nodes {
            if n.id.as_str() == id {
                return Some(n);
            }
            if let Some(found) = find(&n.children, id) {
                return Some(found);
            }
        }
        None
    }
    let node = find(s.tree(), &id).unwrap();
    let names: Vec<_> = node.children.iter().map(|n| d.element(&n.id).unwrap().name().as_str()).collect();
    // The creation sentence does not specify whether prior order or childIds order wins.
    println!("reversed childIds creation order: {names:?}");
    assert_eq!(names.len(), 2);
    assert!(names.contains(&"Background") && names.contains(&"Bob"));
    ok(&h, "edit.undo", json!({}));
    assert_eq!(tree_state(&h), before);
}

#[test]
fn case21_static_parameter_types_and_enums() {
    let h = fixture();
    for (ty, p) in
        [("clipping", "inverted"), ("colourTransform", "flatten"), ("blur", "radial"), ("dropShadow", "hideElements")]
    {
        let id = make(&h, ty, json!({}));
        for v in [true, false] {
            ok(&h, "fx.params.set", json!({"effectId":id,"values":{p:v}}));
            assert_eq!(values(&h, &id, 3)[p], v);
        }
        for bad in [json!("true"), json!(1)] {
            let before = state(&h, &id);
            assert!(!run(&h, "fx.params.set", json!({"effectId":id,"values":{p:bad}})).is_ok());
            assert_eq!(state(&h, &id), before);
        }
    }
    for (ty, p, allowed) in [
        ("shake", "axis", vec!["x", "y", "xy", "z", "xyz"]),
        ("dropShadow", "parentColourTransformMode", vec!["drawingsOnly", "shadowOnly", "drawingsAndShadow"]),
    ] {
        let id = make(&h, ty, json!({}));
        for v in allowed {
            ok(&h, "fx.params.set", json!({"effectId":id,"values":{p:v}}));
            assert_eq!(values(&h, &id, 3)[p], v);
        }
        let before = state(&h, &id);
        assert!(!run(&h, "fx.params.set", json!({"effectId":id,"values":{p:"invented"}})).is_ok());
        assert_eq!(state(&h, &id), before);
    }
    let id = make(&h, "dropShadow", json!({}));
    assert!(!run(&h, "fx.params.set", json!({"effectId":id,"values":{"colour":"#GGGGGG"}})).is_ok());
}

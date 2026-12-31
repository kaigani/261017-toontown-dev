//! A keyframe holds a value of every animatable parameter together (06 §2.10 lines 218 to 220; rulings G-35 item 2 and
//! G-36), whichever command writes the curves. The tests read the keys as they are stored, not `fx.keyframe.list`.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_model::document::Document;

use crate::common::*;
use crate::support::*;

/// The scene frames of the stored keys of each parameter that has any.
fn stored(h: &ExecutorHandle, id: &str) -> BTreeMap<String, Vec<i64>> {
    let doc = h.snapshot().unwrap().unwrap();
    let e = doc.element(&tt_model::Id::parse(id).unwrap()).unwrap();
    let first = i64::from(e.start().unwrap_or(1)) - 1;
    let frames = |c: &tt_model::entities::channel::Channel| {
        c.keys().iter().flatten().map(|k| i64::from(*k.frame()) + first).collect()
    };
    e.channels().iter().flatten().map(|(n, c)| (n.clone(), frames(c))).collect()
}

/// Both of a Blur's parameters are keyed at `frames`, and nowhere else.
#[track_caller]
fn together(h: &ExecutorHandle, id: &str, frames: &[i64]) {
    let want: BTreeMap<String, Vec<i64>> =
        if frames.is_empty() { BTreeMap::new() } else { ["angle", "radius"].map(|n| (n.into(), frames.into())).into() };
    assert_eq!(stored(h, id), want);
}

fn key(h: &ExecutorHandle, id: &str, frame: i64, values: Value) {
    ok(h, "fx.keyframe.add", json!({ "effectId": id, "frame": frame, "values": values }));
}

/// A Blur over frames 1 to 24 with keyframes at 1, 9 and 21.
fn keyed(h: &ExecutorHandle) -> String {
    let b = blur(h);
    key(h, &b, 1, json!({ "radius": 0, "angle": 0 }));
    key(h, &b, 21, json!({ "radius": 40, "angle": 200 }));
    key(h, &b, 9, json!({ "radius": 30, "angle": 40 }));
    together(h, &b, &[1, 9, 21]);
    b
}

/// A parameter at every frame of the bar.
fn course(h: &ExecutorHandle, id: &str, name: &str) -> Vec<f64> {
    (1..=24).map(|f| values(h, id, f)[name].as_f64().unwrap()).collect()
}

#[track_caller]
fn same_course(a: &[f64], b: &[f64]) {
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!((x - y).abs() < 1e-9, "frame {}: {x} against {y}\n{a:?}\n{b:?}", i + 1);
    }
}

/// What a call does to the functions: one undo step that names each of them, in its answer and its event.
#[track_caller]
fn names_both(h: &ExecutorHandle, id: &str, command: &str, params: Value) -> Value {
    let mut out = Value::Null;
    let e = events(h, || out = one_step(h, &|h| fx(h, id), || ok(h, command, params)));
    let changed = named(&e, "anim.changed");
    assert_eq!(changed[0]["channels"], json!(["angle", "radius"]), "{command}: {changed:?}");
    out
}

/// Every command that adds a key, or gives a parameter its whole animation, completes the keyframes it brings; the other
/// function stays the curve it was.
#[test]
fn a_key_added_to_one_function_is_a_keyframe_of_all() {
    let func = |more: Value| {
        let mut p = json!({ "nodeId": "", "channel": "radius" });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p
    };
    let list = json!([{ "frame": 3, "value": 5 }, { "frame": 21, "value": 8 }]);
    let cases: Vec<(&str, Value, &[i64])> = vec![
        ("anim.function.key.add", func(json!({ "frame": 5, "value": 7 })), &[1, 5, 9, 21]),
        ("anim.function.key.duplicate", func(json!({ "frame": 9, "toFrame": 15 })), &[1, 9, 15, 21]),
        ("anim.function.set", func(json!({ "keys": list })), &[1, 3, 9, 21]),
        ("fx.params.set", json!({ "effectId": "", "values": { "radius": { "keyframes": list } } }), &[1, 3, 9, 21]),
        ("fx.params.set", json!({ "effectId": "", "frame": 6, "values": { "radius": 7 } }), &[1, 6, 9, 21]),
        ("fx.keyframe.add", json!({ "effectId": "", "frame": 24 }), &[1, 9, 21, 24]),
    ];
    for (command, mut p, frames) in cases {
        let h = fixture();
        let b = keyed(&h);
        for k in ["nodeId", "effectId"] {
            if p.get(k).is_some() {
                p[k] = json!(b);
            }
        }
        let angle = course(&h, &b, "angle");
        let r = names_both(&h, &b, command, p);
        together(&h, &b, frames);
        same_course(&angle, &course(&h, &b, "angle"));
        if command.starts_with("anim.") {
            assert_eq!(r["alsoChanged"], json!(["angle"]), "{command}: {r}");
        }
    }
}

/// A preset that animates one parameter brings its keyframes; the others go on as they were, a constant one too.
#[test]
fn a_preset_and_a_new_effect_complete_their_keyframes() {
    let h = fixture();
    let from = effect(
        &h,
        "blur",
        json!({ "startFrame": 1, "duration": 24, "params": { "angle": 70,
        "radius": { "keyframes": [{ "frame": 2, "value": 3 }, { "frame": 14, "value": 60 }] } } }),
    );
    together(&h, &from, &[2, 14]);
    assert_eq!(values(&h, &from, 8)["angle"], 70.0);
    let b = keyed(&h);
    let angle = course(&h, &b, "angle");
    let preset = |name: &str, dynamic: Value| {
        let body = json!({ "effectType": "blur", "static": {}, "dynamic": { "radius": dynamic } });
        ok(&h, "fx.preset.create", json!({ "name": name, "body": body }))["presetId"].clone()
    };
    let id = preset("Rise", json!({ "keyframes": [{ "frame": 2, "value": 3 }, { "frame": 14, "value": 60 }] }));
    names_both(&h, &b, "fx.preset.apply", json!({ "effectId": b, "presetId": id }));
    together(&h, &b, &[1, 2, 9, 14, 21]);
    same_course(&angle, &course(&h, &b, "angle"));
    // A parameter given one value while the others have keyframes has that value in each of them.
    let id = preset("Flat", json!({ "value": 12 }));
    ok(&h, "fx.preset.apply", json!({ "effectId": b, "presetId": id }));
    together(&h, &b, &[1, 2, 9, 14, 21]);
    assert_eq!(course(&h, &b, "radius"), [12.0; 24]);
    same_course(&angle, &course(&h, &b, "angle"));
}

/// A function whose animation gives way to one value is the function it was: its keyframes are keyed again under the
/// channel's own id, whichever of the two parameters it is, and undo brings the old keys back.
#[test]
fn a_value_for_an_animated_parameter_keeps_its_channel() {
    let h = fixture();
    let b = keyed(&h);
    let ids = || {
        let doc = h.snapshot().unwrap().unwrap();
        let e = doc.element(&tt_model::Id::parse(&b).unwrap()).unwrap();
        let all = e.channels().iter().flatten().map(|(n, c)| (n.clone(), c.id().to_string()));
        all.collect::<BTreeMap<_, _>>()
    };
    let before = ids();
    assert_eq!(before.len(), 2);
    for name in ["angle", "radius"] {
        let other = if name == "angle" { "radius" } else { "angle" };
        let (own, kept) = (course(&h, &b, name), course(&h, &b, other));
        let body = json!({ "effectType": "blur", "static": {}, "dynamic": { name: { "value": 12 } } });
        let id = ok(&h, "fx.preset.create", json!({ "name": name, "body": body }))["presetId"].clone();
        one_step(&h, &|h| fx(h, &b), || ok(&h, "fx.preset.apply", json!({ "effectId": b, "presetId": id })));
        assert_eq!(ids(), before, "{name}");
        together(&h, &b, &[1, 9, 21]);
        assert_eq!(course(&h, &b, name), [12.0; 24], "{name}");
        same_course(&kept, &course(&h, &b, other));
        ok(&h, "edit.undo", json!({}));
        same_course(&own, &course(&h, &b, name));
    }
}

/// Ruling G-36: a key taken from one function takes the keyframe, whichever command takes it, and the rest of each curve
/// is what its other keys make it.
#[test]
fn a_key_removed_from_one_function_takes_the_keyframe() {
    let h = fixture();
    let b = keyed(&h);
    let key_of = |h: &ExecutorHandle, channel: &str, frame: u32| {
        let doc = h.snapshot().unwrap().unwrap();
        let e = doc.element(&tt_model::Id::parse(&b).unwrap()).unwrap().clone();
        let c = e.channels().as_ref().unwrap()[channel].clone();
        let k = c.keys().as_ref().unwrap().iter().find(|k| *k.frame() == frame).unwrap().clone();
        format!("{}/{}", c.id(), k.id())
    };
    ok(&h, "app.context.set", json!({ "elementId": b, "frame": 1 }));
    let nine = key_of(&h, "radius", 9);
    let cases = [
        ("anim.function.key.remove", json!({ "nodeId": b, "channel": "radius", "frames": [9] }), true),
        ("anim.key.remove", json!({ "nodeIds": [b], "frame": 9, "channels": ["radius"] }), true),
        ("anim.channel.cut", json!({ "nodeIds": [b], "channels": ["radius"] }), true),
        ("edit.delete", json!({ "context": "functionEditor", "objectIds": [nine] }), false),
        ("edit.cut", json!({ "context": "functionEditor", "objectIds": [nine] }), false),
        ("fx.keyframe.remove", json!({ "effectId": b, "frame": 9 }), false),
    ];
    for (command, p, answers) in cases {
        let r = names_both(&h, &b, command, p);
        if command == "anim.channel.cut" {
            // Every key of the function: the effect is static at its last keyframe's values.
            together(&h, &b, &[]);
            assert_eq!((course(&h, &b, "radius"), course(&h, &b, "angle")), (vec![40.0; 24], vec![200.0; 24]));
        } else {
            together(&h, &b, &[1, 21]);
            near(&values(&h, &b, 11)["radius"], 20.0, 1e-9, "a straight line again");
            near(&values(&h, &b, 11)["angle"], 100.0, 1e-9, "here too");
        }
        if answers {
            assert_eq!(r["alsoChanged"], json!(["angle"]), "{command}: {r}");
        }
        ok(&h, "edit.undo", json!({}));
        together(&h, &b, &[1, 9, 21]);
    }
}

/// Ruling G-36: a key moved in time takes the keyframe along, with the value and the easing each function has there; onto
/// another keyframe it is refused and nothing moves.
#[test]
fn a_key_moved_in_time_moves_the_keyframe() {
    let h = fixture();
    let b = keyed(&h);
    let ease = json!({ "nodeId": b, "channel": "angle", "frame": 9, "preset": "slowAcceleration", "scope": "segment" });
    ok(&h, "anim.function.preset.apply", ease);
    let easing = |frame: u32| {
        let doc = h.snapshot().unwrap().unwrap();
        let e = doc.element(&tt_model::Id::parse(&b).unwrap()).unwrap().clone();
        let keys = e.channels().as_ref().unwrap()["angle"].keys().clone().unwrap();
        keys.iter().find(|k| *k.frame() == frame).map(|k| (*k.value(), *k.easing()))
    };
    let at_nine = easing(9).unwrap();
    for (command, p) in [
        ("anim.function.key.set", json!({ "nodeId": b, "channel": "radius", "frame": 9, "newFrame": 13 })),
        ("anim.key.move", json!({ "nodeId": b, "channels": ["radius"], "fromFrame": 9, "toFrame": 13 })),
        ("anim.key.move", json!({ "nodeId": b, "fromFrame": 9, "toFrame": 13 })),
    ] {
        let one = p.get("channel").or(p.get("channels")).is_some();
        let r = names_both(&h, &b, command, p);
        together(&h, &b, &[1, 13, 21]);
        assert_eq!(easing(13), Some(at_nine), "{command}");
        assert_eq!(r.get("alsoChanged"), one.then_some(&json!(["angle"])), "{command}: {r}");
        ok(&h, "edit.undo", json!({}));
    }
    let before = fx(&h, &b);
    let onto = json!({ "nodeId": b, "channel": "radius", "frame": 9, "newFrame": 21 });
    assert_eq!(err(&h, "anim.function.key.set", onto).code, "anim.keyExists");
    assert_eq!(fx(&h, &b), before);
    // A value and a shape stay the function's own.
    let own = json!({ "nodeId": b, "channel": "radius", "frame": 9, "value": 12, "constantSegment": true });
    let r = ok(&h, "anim.function.key.set", own);
    assert!(r.get("alsoChanged").is_none(), "{r}");
    assert_eq!(easing(9), Some(at_nine));
}

/// Keys pasted into one function are keyframes of the effect, in either mode and through either clipboard command.
#[test]
fn pasted_keys_complete_their_keyframes() {
    for mode in ["merge", "replace", "edit"] {
        let h = fixture();
        let b = keyed(&h);
        let source = effect(
            &h,
            "blur",
            json!({ "startFrame": 1, "duration": 24, "params": {
            "radius": { "keyframes": [{ "frame": 1, "value": 5 }, { "frame": 13, "value": 50 }] } } }),
        );
        ok(&h, "anim.channel.copy", json!({ "nodeId": source, "channels": ["radius"] }));
        let angle = course(&h, &b, "angle");
        if mode == "edit" {
            ok(&h, "app.context.set", json!({ "elementId": b, "frame": 4 }));
            names_both(&h, &b, "edit.paste", json!({ "context": "functionEditor", "destination": { "frame": 4 } }));
        } else {
            let p = json!({ "nodeIds": [b], "channels": ["radius"], "frame": 4, "mode": mode });
            let r = names_both(&h, &b, "anim.channel.paste", p);
            assert_eq!(r["alsoChanged"], json!(["angle"]));
        }
        together(&h, &b, &[1, 4, 9, 16, 21]);
        same_course(&angle, &course(&h, &b, "angle"));
        let nine = values(&h, &b, 9)["radius"].clone();
        near(&nine, if mode == "replace" { 5.0 + 45.0 * 5.0 / 12.0 } else { 30.0 }, 1e-9, mode);
    }
}

/// A completed key leaves the other function the curve it was: on a held segment, on a straight one whatever the easing
/// of new keys is, and on a spline, whose segment it splits. On an eased segment it has the value of the curve there.
#[test]
fn a_completed_key_keeps_the_curve() {
    let shapes: [(&str, Option<Value>); 4] = [
        ("straight", None),
        ("held", Some(json!({ "constantSegment": true }))),
        ("spline", Some(json!({ "left": { "dt": -3, "dv": -20 }, "right": { "dt": 6, "dv": 50 } }))),
        ("eased", None),
    ];
    for (shape, change) in shapes {
        let h = fixture();
        ok(&h, "prefs.set", json!({ "values": { "staging.keyframes.linearVelocity": false } }));
        let b = blur(&h);
        let list = |a: f64, c: f64| {
            json!([{ "frame": 2, "value": a, "preset": "linear" }, { "frame": 10, "value": c, "preset": "linear" },
                   { "frame": 20, "value": a, "preset": "linear" }])
        };
        for (channel, keys) in [("radius", list(5.0, 60.0)), ("angle", list(20.0, 90.0))] {
            ok(&h, "anim.function.set", json!({ "nodeId": b, "channel": channel, "keys": keys }));
        }
        if shape == "spline" {
            ok(&h, "anim.function.curveType.set", json!({ "nodeId": b, "channel": "angle", "curveType": "spline" }));
        }
        if shape == "eased" {
            let p = json!({ "nodeId": b, "channel": "angle", "preset": "easeInOut", "scope": "all" });
            ok(&h, "anim.function.preset.apply", p);
        }
        for frame in [2, 10, 20] {
            if let Some(change) = &change {
                let mut p = change.clone();
                p.as_object_mut().unwrap().extend([
                    ("nodeId".to_owned(), json!(b)),
                    ("channel".to_owned(), json!("angle")),
                    ("frame".to_owned(), json!(frame)),
                ]);
                ok(&h, "anim.function.key.set", p);
            }
        }
        let before = course(&h, &b, "angle");
        let added = [1, 5, 6, 14, 23];
        let more: Vec<Value> = [1, 2, 5, 6, 10, 14, 20, 23].iter().map(|f| json!({ "frame": f, "value": f })).collect();
        ok(&h, "anim.function.set", json!({ "nodeId": b, "channel": "radius", "keys": more }));
        together(&h, &b, &[1, 2, 5, 6, 10, 14, 20, 23]);
        let after = course(&h, &b, "angle");
        if shape == "eased" {
            for f in added {
                assert!((before[f - 1] - after[f - 1]).abs() < 1e-9, "frame {f}");
            }
        } else {
            same_course(&before, &after);
        }
    }
}

/// Ruling G-38: a keyframe made by `fx.keyframe.add`, by setting a value at a frame of an animated effect, and by a key
/// added to one function is the same keyframe, also on an eased segment; the answer names the function that only got the
/// value it had.
#[test]
fn a_keyframe_is_the_same_whichever_way_it_is_made() {
    let made = |command: &str| {
        let h = fixture();
        let b = blur(&h);
        for (channel, a, c) in [("radius", 5.0, 60.0), ("angle", 20.0, 90.0)] {
            let keys = json!([{ "frame": 2, "value": a }, { "frame": 20, "value": c }]);
            ok(&h, "anim.function.set", json!({ "nodeId": b, "channel": channel, "keys": keys }));
            let p = json!({ "nodeId": b, "channel": channel, "preset": "easeInOut", "scope": "all" });
            ok(&h, "anim.function.preset.apply", p);
        }
        let there = values(&h, &b, 7)["angle"].as_f64().unwrap();
        match command {
            "fx.keyframe.add" => key(&h, &b, 7, json!({ "radius": 33 })),
            "fx.params.set" => {
                ok(&h, command, json!({ "effectId": b, "frame": 7, "values": { "radius": 33 } }));
            }
            _ => {
                let p = json!({ "nodeId": b, "channel": "radius", "frame": 7, "value": 33 });
                assert_eq!(names_both(&h, &b, command, p)["alsoChanged"], json!(["angle"]));
            }
        }
        together(&h, &b, &[2, 7, 20]);
        near(&values(&h, &b, 7)["angle"], there, 1e-9, command);
        assert_eq!(values(&h, &b, 7)["radius"], 33.0);
        (course(&h, &b, "radius"), course(&h, &b, "angle"))
    };
    let first = made("fx.keyframe.add");
    for command in ["fx.params.set", "anim.function.key.add"] {
        let other = made(command);
        same_course(&first.0, &other.0);
        same_course(&first.1, &other.1);
    }
}

/// A whole parameter's completed keys are whole, at most half a level from its curve.
#[test]
fn a_completed_key_of_a_whole_parameter_is_whole() {
    let h = fixture();
    let c = effect(&h, "colourTransform", json!({ "startFrame": 1, "duration": 24 }));
    key(&h, &c, 1, json!({ "addRed": 0, "multAlpha": 1 }));
    key(&h, &c, 11, json!({ "addRed": 15, "multAlpha": 0 }));
    let before = values(&h, &c, 6)["addRed"].as_f64().unwrap();
    assert!((before - 7.5).abs() < 1e-9);
    ok(&h, "anim.function.key.add", json!({ "nodeId": c, "channel": "multAlpha", "frame": 6 }));
    let all = stored(&h, &c);
    assert_eq!((all.len(), all.values().all(|f| f == &[1, 6, 11])), (8, true), "{all:?}");
    assert_eq!(values(&h, &c, 6)["addRed"], 8);
    near(&values(&h, &c, 6)["multAlpha"], 0.5, 1e-9, "a number keeps its fraction");
}

/// A document whose functions were keyed apart is brought together by the first change; a keyframe moved onto a key that
/// stands alone is refused.
#[test]
fn functions_keyed_apart_come_together_at_the_next_change() {
    let h = fixture();
    let b = keyed(&h);
    let doc = h.snapshot().unwrap().unwrap();
    let apart = |e: &tt_model::entities::element::Element| {
        let mut v = serde_json::to_value(e).unwrap();
        if v["id"] == json!(b) {
            v["channels"]["angle"]["keys"][1]["frame"] = json!(12);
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
        elements: doc.elements().map(apart).collect(),
        library: doc.library().clone(),
    };
    let h = ExecutorHandle::spawn(tt_executor::ExecutorConfig::default()).unwrap();
    let env = h.open_document(Document::from_parts(parts).unwrap(), None, false);
    assert!(env.is_ok(), "{env:?}");
    assert_eq!(stored(&h, &b)["angle"], [1, 12, 21]);
    let onto = json!({ "nodeId": b, "channel": "angle", "frame": 21, "newFrame": 13 });
    ok(&h, "anim.function.key.set", onto);
    ok(&h, "edit.undo", json!({}));
    let alone = json!({ "nodeId": b, "channel": "radius", "frame": 21, "newFrame": 12 });
    assert_eq!(err(&h, "anim.function.key.set", alone).code, "anim.keyExists");
    ok(&h, "anim.function.key.set", json!({ "nodeId": b, "channel": "radius", "frame": 1, "value": 2 }));
    together(&h, &b, &[1, 9, 12, 21]);
}

/// A property patch of one key moves its keyframe, and is refused onto another, as through the function commands.
#[test]
fn a_patched_key_takes_its_keyframe_with_it() {
    let h = fixture();
    let b = keyed(&h);
    let doc = h.snapshot().unwrap().unwrap();
    let e = doc.element(&tt_model::Id::parse(&b).unwrap()).unwrap();
    let keys = e.channels().as_ref().unwrap()["radius"].keys().clone().unwrap();
    let middle = format!("{}/{}", e.channels().as_ref().unwrap()["radius"].id(), keys[1].id());
    let patch = |frame: i64| json!({ "targets": [middle], "props": { "frame": frame } });
    one_step(&h, &|h| fx(h, &b), || ok(&h, "doc.object.patch", patch(14)));
    together(&h, &b, &[1, 14, 21]);
    assert_eq!((values(&h, &b, 14)["radius"].clone(), values(&h, &b, 14)["angle"].clone()), (json!(30.0), json!(40.0)));
    let whole = json!({ "targets": [b], "ops": [{ "op": "remove", "path": "/channels/radius" }] });
    assert_eq!(err(&h, "doc.object.patch", whole).code, "doc.structuralChange");
}

/// 06 §3.2 (ruling G-35 item 8): a key given to a whole parameter is whole, through every command that gives one, with
/// the refusal of `fx.params.set` and nothing changed; a key made from the curve is rounded; between keys the value has
/// its fraction, and a parameter that takes fractions keeps them.
#[test]
fn a_key_of_a_whole_parameter_is_whole() {
    let h = fixture();
    let c = effect(&h, "colourTransform", json!({ "startFrame": 1, "duration": 24 }));
    key(&h, &c, 1, json!({ "addRed": 0 }));
    key(&h, &c, 12, json!({ "addRed": 15 }));
    let add = |channel: &str, more: Value| {
        let mut p = json!({ "nodeId": c, "channel": channel });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p
    };
    let ch = ok(&h, "anim.function.get", add("addRed", json!({})));
    let key_ref = {
        let doc = h.snapshot().unwrap().unwrap();
        let e = doc.element(&tt_model::Id::parse(&c).unwrap()).unwrap();
        let a = &e.channels().as_ref().unwrap()["addRed"];
        format!("{}/{}", a.id(), a.keys().as_ref().unwrap()[0].id())
    };
    let before = fx(&h, &c);
    let cases = [
        ("fx.params.set", json!({ "effectId": c, "frame": 1, "values": { "addRed": 2.5 } }), "/values/addRed"),
        ("anim.function.key.add", add("addRed", json!({ "frame": 5, "value": 2.5 })), "/value"),
        ("anim.function.key.set", add("addRed", json!({ "frame": 12, "value": 14.5 })), "/value"),
        ("anim.function.set", add("addRed", json!({ "keys": [{ "frame": 3, "value": 0.25 }] })), "/keys"),
        ("doc.object.patch", json!({ "targets": [key_ref], "props": { "value": 0.5 } }), ""),
    ];
    for (command, p, pointer) in cases {
        assert_eq!(refused(&h, command, p), ("arg.invalid".into(), pointer.into()), "{command}");
        assert_eq!(fx(&h, &c), before, "{command}");
    }
    assert!(ch["keys"].as_array().unwrap().len() == 2, "{ch}");
    ok(&h, "anim.function.key.add", add("addRed", json!({ "frame": 4 })));
    assert_eq!(values(&h, &c, 4)["addRed"], 4, "3 of 11 frames to 15 is 4.09");
    let mid = values(&h, &c, 2)["addRed"].as_f64().unwrap();
    near(&json!(mid), 4.0 / 3.0, 1e-9, "between keys");
    ok(&h, "anim.function.key.set", add("multRed", json!({ "frame": 12, "value": 0.5 })));
    assert_eq!(values(&h, &c, 12)["multRed"], 0.5);
}

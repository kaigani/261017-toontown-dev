//! Values, keyframes and timing of effects (06 §2.6, §2.10, §3).

use serde_json::{Value, json};

use crate::common::*;
use crate::support::*;

/// 06 §2.10: without keyframes a value changes the constant; with one, the keyframe at the frame, made when there is
/// none, and a new keyframe holds every parameter.
#[test]
fn a_value_goes_to_the_constant_until_there_is_a_keyframe() {
    let h = fixture();
    let b = blur(&h);
    let r = one_step(&h, &|h| fx(h, &b), || set(&h, &b, 5, json!({ "radius": 8 })));
    assert_eq!((&r["keyframeCreated"], &r["values"]["radius"]), (&json!(false), &json!(8.0)));
    assert!(keyframes(&h, &b).is_empty());
    assert_eq!(values(&h, &b, 20)["radius"], 8.0);

    let r = one_step(&h, &|h| fx(h, &b), || ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 5 })));
    assert_eq!(r, json!({ "frame": 5, "created": true }));
    let r = set(&h, &b, 15, json!({ "radius": 18 }));
    assert_eq!(r["keyframeCreated"], true);
    assert_eq!(keyframes(&h, &b), [5, 15]);
    // The new keyframe holds the angle too, and an existing one is changed in place.
    let curves = fx(&h, &b)["dynamic"].clone();
    assert_eq!(curves["angle"]["keyframes"].as_array().unwrap().len(), 2);
    assert_eq!(set(&h, &b, 15, json!({ "radius": 20 }))["keyframeCreated"], false);
    assert_eq!((&values(&h, &b, 15)["radius"], &values(&h, &b, 24)["radius"]), (&json!(20.0), &json!(20.0)));
    let mid = values(&h, &b, 10)["radius"].as_f64().unwrap();
    assert!(mid > 8.0 && mid < 20.0, "between the two: {mid}");
    // Again: the same keyframe is no new one.
    let again = ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 5 }));
    assert_eq!(again["created"], false);
}

/// Every range of the table at both bounds and one past each, refused with the range; `clamp` holds instead.
#[test]
fn values_are_refused_past_their_range_or_held_to_it() {
    let h = fixture();
    for ty in ["colourTransform", "dropShadow", "blur", "shake"] {
        let id = effect(&h, ty, json!({ "startFrame": 1, "duration": 24 }));
        let t = ok(&h, "fx.types.get", json!({ "effectType": ty }));
        let rows = t["paramsSchema"]["properties"].as_object().unwrap_or_else(|| panic!("{t}")).clone();
        let ranged: Vec<_> = rows.iter().filter(|(_, q)| q["minimum"].is_number()).collect();
        assert!(!ranged.is_empty(), "{ty}: {rows:?}");
        for (name, q) in ranged {
            let name = name.as_str();
            let (min, max) = (q["minimum"].as_f64().unwrap(), q["maximum"].as_f64().unwrap());
            for (inside, past, code) in
                [(min, min - 1.0, "fx.valueBelowMinimum"), (max, max + 1.0, "fx.valueAboveMaximum")]
            {
                let r = set(&h, &id, 1, json!({ name: inside }));
                near(&r["values"][name], inside, 0.0, name);
                let call = json!({ "effectId": id, "frame": 1, "values": { name: past } });
                let e = err(&h, "fx.params.set", call.clone());
                assert_eq!(e.code, code, "{ty} {name} {past}");
                assert_eq!((e.details["min"].as_f64(), e.details["max"].as_f64()), (Some(min), Some(max)), "{name}");
                let mut held = call;
                held["clamp"] = json!(true);
                let r = ok(&h, "fx.params.set", held);
                assert_eq!(r["clamped"], json!([name]));
                near(&r["values"][name], inside, 0.0, name);
            }
        }
    }
}

#[test]
fn wrong_names_kinds_and_effects_are_refused_with_the_place() {
    let h = fixture();
    let b = blur(&h);
    let at = |values: Value| refused(&h, "fx.params.set", json!({ "effectId": b, "values": values }));
    assert_eq!(at(json!({ "size": 3 })), ("fx.unknownParameter".into(), "/values/size".into()));
    assert_eq!(at(json!({ "radius": "wide" })), ("arg.invalid".into(), "/values/radius".into()));
    assert_eq!(at(json!({ "radial": 3 })), ("arg.invalid".into(), "/values/radial".into()));
    let keys = json!({ "keyframes": [{ "frame": 1, "value": 0 }] });
    assert_eq!(at(json!({ "radial": keys })), ("fx.notAnimatable".into(), "/values/radial".into()));
    let one = |id: &str| refused(&h, "fx.params.get", json!({ "effectId": id })).0;
    assert_eq!(one(&el("Bob")), "fx.notFound");
    assert_eq!(one(&el("Nobody")), "fx.notFound");
    assert_eq!(one(&el("Rig")), "fx.wrongType");
    assert_eq!(one(&el("Snow")), "command.notImplemented");
    // A Clipping has nothing to animate.
    assert_eq!(refused(&h, "fx.keyframe.add", json!({ "effectId": el("Clip"), "frame": 1 })).0, "fx.wrongType");
    assert_eq!(
        refused(&h, "fx.params.set", json!({ "effectId": b, "blockId": "b1", "values": {} })),
        ("fx.wrongType".into(), "/blockId".into())
    );
}

/// 06 §8.1 item 2: a whole animation in one value, in scene frames, each with the way to the next.
#[test]
fn a_parameter_takes_its_whole_animation() {
    let h = fixture();
    let b = effect(&h, "blur", json!({ "startFrame": 11, "duration": 10 }));
    let keys = json!({ "keyframes": [
        { "frame": 20, "value": 10 }, { "frame": 11, "value": 0, "interpolation": "linear" },
        { "frame": 16, "value": 6, "interpolation": "constant" }] });
    one_step(&h, &|h| fx(h, &b), || set(&h, &b, 11, json!({ "radius": keys })));
    assert_eq!(keyframes(&h, &b), [11, 16, 20]);
    let radius = |f| values(&h, &b, f)["radius"].as_f64().unwrap();
    near(&json!(radius(13)), 2.4, 1e-9, "linear");
    assert_eq!((radius(19), radius(20)), (6.0, 10.0), "a constant segment holds");
    let shown = fx(&h, &b)["dynamic"]["radius"]["keyframes"].clone();
    assert_eq!(shown[1], json!({ "frame": 16, "value": 6.0, "interpolation": "constant" }));
    // The first keyframe and one past the last frame are the bounds.
    let at = |frame: i64| {
        let keys = json!({ "keyframes": [{ "frame": frame, "value": 1 }] });
        run(&h, "fx.params.set", json!({ "effectId": b, "values": { "radius": keys } }))
    };
    assert!(at(11).is_ok() && at(20).is_ok());
    for outside in [10, 21] {
        assert_eq!(at(outside).error.unwrap().code, "fx.frameOutsideSpan", "{outside}");
    }
    for bad in [json!([]), json!([{ "frame": 12.5, "value": 1 }]), json!([{ "frame": 12 }]), json!("all")] {
        let call = json!({ "effectId": b, "values": { "radius": { "keyframes": bad } } });
        assert_eq!(refused(&h, "fx.params.set", call).0, "arg.invalid");
    }
    let twice = json!([{ "frame": 12, "value": 1 }, { "frame": 12, "value": 2 }]);
    let call = json!({ "effectId": b, "values": { "radius": { "keyframes": twice } } });
    assert_eq!(refused(&h, "fx.params.set", call).0, "arg.invalid");
}

/// Making an animated effect static asks first, with the keyframes it removes; the others keep the frame's value.
#[test]
fn keyframes_go_only_when_the_call_says_so() {
    let h = fixture();
    let b = blur(&h);
    ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 1, "values": { "radius": 0, "angle": 0 } }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 21, "values": { "radius": 40, "angle": 100 } }));
    let before = fx(&h, &b);
    let angle = values(&h, &b, 11)["angle"].clone();
    let call = json!({ "effectId": b, "frame": 11, "keyMode": "static", "values": { "radius": 7 } });
    let r = asks(&h, "fx.params.set", call.clone());
    assert_eq!(r["consequences"]["removedKeyframes"], json!([1, 21]));
    assert_eq!(r["retryWith"], json!({ "confirm": true }));
    assert_eq!(fx(&h, &b), before, "a refused call changes nothing");
    let mut yes = call;
    yes["confirm"] = json!(true);
    let r = one_step(&h, &|h| fx(h, &b), || ok(&h, "fx.params.set", yes));
    assert!(keyframes(&h, &b).is_empty());
    near(&r["values"]["radius"], 7.0, 0.0, "given");
    near(&values(&h, &b, 1)["angle"], angle.as_f64().unwrap(), 1e-9, "the frame's value stays");
}

#[test]
fn the_last_keyframe_leaves_its_values() {
    let h = fixture();
    let b = blur(&h);
    ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 3, "values": { "radius": 11 } }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 9, "values": { "radius": 33 } }));
    let drop = |frame: i64| ok(&h, "fx.keyframe.remove", json!({ "effectId": b, "frame": frame }));
    assert_eq!(drop(4), json!({ "removed": false, "nowStatic": false }));
    assert_eq!(drop(3), json!({ "removed": true, "nowStatic": false }));
    let r = one_step(&h, &|h| fx(h, &b), || drop(9));
    assert_eq!(r, json!({ "removed": true, "nowStatic": true }));
    near(&values(&h, &b, 1)["radius"], 33.0, 0.0, "kept");
    // The function editor's way to remove the last key leaves the same.
    ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 9, "values": { "radius": 44 } }));
    ok(&h, "anim.function.key.remove", json!({ "nodeId": b, "channel": "radius", "frames": [9] }));
    near(&values(&h, &b, 1)["radius"], 44.0, 0.0, "kept by the function editor's command too");
}

/// 06 §2.6: one run repeats; a frame of a later run names the first run's. Outside the bar an edit takes the nearest
/// frame, and a keyframe is never made there.
#[test]
fn frames_of_a_repeated_run_and_outside_the_bar() {
    let h = fixture();
    let b = effect(&h, "blur", json!({ "startFrame": 5, "duration": 10, "loops": 3 }));
    let r = ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 17, "values": { "radius": 9 } }));
    assert_eq!(r["frame"], 7, "frame 17 shows the run's third frame");
    assert_eq!(keyframes(&h, &b), [7]);
    assert_eq!(ok(&h, "fx.params.get", json!({ "effectId": b, "frame": 27 }))["isKeyframe"], true);
    assert_eq!(ok(&h, "fx.params.get", json!({ "effectId": b, "frame": 35 }))["isKeyframe"], false, "past the bar");
    for (frame, inside) in [(4, false), (5, true), (34, true), (35, false)] {
        let call = json!({ "effectId": b, "frame": frame, "values": { "radius": 3 } });
        assert_eq!(run(&h, "fx.params.set", call.clone()).is_ok(), inside, "{frame}");
        assert_eq!(run(&h, "fx.keyframe.add", call).is_ok(), inside, "{frame}");
        assert_eq!(derived(&h, &b, frame)["active"], inside, "{frame}");
    }
    // The playhead outside the bar: the nearest frame for a value, a refusal for a keyframe.
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 40 }));
    let last = ok(&h, "fx.params.set", json!({ "effectId": b, "values": { "radius": 21 } }));
    assert_eq!(last["keyframeCreated"], false, "frame 34 holds a keyframe already");
    near(&values(&h, &b, 34)["radius"], 21.0, 0.0, "the bar's last frame");
    assert_eq!(refused(&h, "fx.keyframe.add", json!({ "effectId": b })).0, "fx.frameOutsideSpan");
}

/// A new length moves the keyframes in proportion, or drops those past the end once confirmed (06 §2.6).
#[test]
fn a_new_length_scales_the_keyframes_or_drops_them_once_confirmed() {
    let h = fixture();
    let b = effect(&h, "blur", json!({ "startFrame": 1, "duration": 21 }));
    for (f, v) in [(1, 0), (11, 10), (21, 20)] {
        ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": f, "values": { "radius": v } }));
    }
    let r = one_step(&h, &|h| fx(h, &b), || ok(&h, "fx.timing.set", json!({ "effectId": b, "duration": 41 })));
    assert_eq!(r, json!({ "startFrame": 1, "duration": 41, "loops": 1, "removedKeyframes": [] }));
    let scaled = keyframes(&h, &b);
    assert_eq!((scaled[0], scaled.len()), (1, 3), "{scaled:?}");
    assert!((20..=22).contains(&scaled[1]) && (40..=41).contains(&scaled[2]), "{scaled:?}");
    ok(&h, "edit.undo", json!({}));
    let call = json!({ "effectId": b, "duration": 12, "scaleKeys": false });
    assert_eq!(asks(&h, "fx.timing.set", call.clone())["consequences"]["removedKeyframes"], json!([21]));
    let mut yes = call;
    yes["confirm"] = json!(true);
    let r = one_step(&h, &|h| fx(h, &b), || ok(&h, "fx.timing.set", yes));
    assert_eq!(r["removedKeyframes"], json!([21]));
    assert!(keyframes(&h, &b).iter().all(|f| *f <= 12));
    near(&values(&h, &b, 12)["radius"], 11.0, 0.5, "the curve is cut, not bent");
    // Loops and their bounds; the bar is duration × loops.
    let r = ok(&h, "fx.timing.set", json!({ "effectId": b, "startFrame": 3, "loops": 999 }));
    assert_eq!((&r["startFrame"], &r["duration"], &r["loops"]), (&json!(3), &json!(12), &json!(999)));
    let past = refused(&h, "fx.timing.set", json!({ "effectId": b, "loops": 1000 }));
    assert_eq!(past, ("fx.valueAboveMaximum".into(), "/loops".into()));
    assert_eq!(refused(&h, "fx.timing.set", json!({ "effectId": b, "loops": 0 })).0, "fx.valueBelowMinimum");
    assert_eq!(refused(&h, "fx.timing.set", json!({ "effectId": el("Snow"), "loops": 2 })).0, "fx.wrongType");
}

/// 06 §3.4: the shadow's transform by parts, whole, or back to the default; one state with `fx.params.get`.
#[test]
fn a_shadow_is_moved_scaled_slanted_and_reset() {
    let h = fixture();
    let s = effect(&h, "dropShadow", json!({ "startFrame": 1, "duration": 24 }));
    let default = values(&h, &s, 1)["transform"].clone();
    let put = |more: Value| {
        let mut p = json!({ "effectId": s });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ok(&h, "fx.dropShadow.transform.set", p)["transform"].clone()
    };
    // Number for number: JSON writes 1 and 1.0 alike.
    let same = |t: &Value, want: &Value| {
        for (a, b) in [("xAxis", "x"), ("xAxis", "y"), ("yAxis", "x"), ("yAxis", "y"), ("origin", "x"), ("origin", "y")]
        {
            near(&t[a][b], want[a][b].as_f64().unwrap(), 0.0, &format!("{a}.{b}"));
        }
    };
    let t = one_step(&h, &|h| values(h, &s, 1), || put(json!({ "offset": { "x": 2, "y": -1 } })));
    assert_eq!(t["origin"], json!({ "x": 2.0, "y": -1.0 }));
    same(&t, &values(&h, &s, 1)["transform"]);
    let m = derived(&h, &s, 1)["matrix"].clone();
    assert_eq!((m[3].as_f64(), m[7].as_f64()), (Some(2.0), Some(-1.0)), "{m}");
    let t = put(json!({ "scale": { "x": 1, "y": 0.5 }, "skew": 45 }));
    near(&t["yAxis"]["x"], 0.5, 1e-9, "a 45° slant");
    near(&t["yAxis"]["y"], 0.5, 1e-9, "half as high");
    assert_eq!(t["origin"], json!({ "x": 2.0, "y": -1.0 }), "its place stays");
    // Only the scale: the slant stays.
    let t = put(json!({ "scale": { "x": 1, "y": 2 } }));
    near(&t["yAxis"]["x"], 2.0, 1e-9, "still 45°");
    let whole =
        json!({ "xAxis": { "x": 0.0, "y": 1.0 }, "yAxis": { "x": -1.0, "y": 0.0 }, "origin": { "x": 0.5, "y": 0.5 } });
    assert_eq!(put(json!({ "matrix": whole })), whole);
    same(&put(json!({ "reset": true })), &default);
    let no = |more: Value| {
        let mut p = json!({ "effectId": s });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        refused(&h, "fx.dropShadow.transform.set", p)
    };
    assert_eq!(no(json!({})).0, "arg.invalid");
    assert_eq!(no(json!({ "reset": true, "skew": 3 })).0, "arg.invalid");
    assert_eq!(no(json!({ "skew": 89.5 })), ("fx.valueAboveMaximum".into(), "/skew".into()));
    assert!(run(&h, "fx.dropShadow.transform.set", json!({ "effectId": s, "skew": 89 })).is_ok());
    assert_eq!(
        refused(&h, "fx.dropShadow.transform.set", json!({ "effectId": el("Fade"), "reset": true })).0,
        "fx.wrongType"
    );
}

/// 06 §3.6 line 401: `A · 0.5^(t / half) · sin(360° · t / wave)` from each jolt, along the axes it moves.
#[test]
fn a_shake_reads_as_its_formula() {
    let h = fixture();
    let params = json!({ "axis": "x", "waveTime": 8, "decayHalfLifeFrames": 5, "amplitude": 2 });
    let s = effect(&h, "shake", json!({ "startFrame": 4, "duration": 20, "params": params }));
    let read = |from: i64, to: i64| {
        let p = json!({ "effectId": s, "startFrame": from, "endFrame": to });
        ok(&h, "fx.shake.displacement.get", p)["samples"].as_array().unwrap().clone()
    };
    let samples = read(1, 30);
    assert_eq!(samples.len(), 30);
    let mut largest: f64 = 0.0;
    for r in &samples {
        let frame = r["frame"].as_i64().unwrap();
        let d = derived(&h, &s, frame);
        for k in ["dx", "dy", "dz"] {
            assert_eq!(d[k], r[k], "fx.params.get agrees at {frame}");
        }
        assert_eq!((&r["dy"], &r["dz"]), (&json!(0.0), &json!(0.0)), "x alone moves");
        let inside = (4..24).contains(&frame);
        let t = (frame - 4) as f64;
        let want = if inside { 2.0 * 0.5f64.powf(t / 5.0) * (std::f64::consts::TAU * t / 8.0).sin() } else { 0.0 };
        near(&r["dx"], want, 1e-9, &format!("frame {frame}"));
        largest = largest.max(want.abs());
    }
    assert!(largest > 1.0, "the shake moves");
    // A keyframe is a new jolt.
    ok(&h, "fx.keyframe.add", json!({ "effectId": s, "frame": 4, "values": { "amplitude": 2 } }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": s, "frame": 14, "values": { "amplitude": 1 } }));
    let samples = read(14, 23);
    near(&samples[0]["dx"], 0.0, 1e-9, "each jolt starts at rest");
    near(&samples[2]["dx"], 0.5f64.powf(0.4), 1e-9, "a quarter wave after the second jolt");
    assert_eq!(
        refused(&h, "fx.shake.displacement.get", json!({ "effectId": s, "startFrame": 0 })).0,
        "fx.valueBelowMinimum"
    );
    let past = json!({ "effectId": s, "endFrame": 100_001 });
    assert_eq!(refused(&h, "fx.shake.displacement.get", past).0, "fx.valueAboveMaximum");
}

/// One state, one answer: a parameter's curve is the channel the function editor's commands read and write.
#[test]
fn the_function_commands_read_the_same_curve() {
    let h = fixture();
    let b = blur(&h);
    let curves = |h: &_| ok(h, "fx.curve.get", json!({ "effectId": b }))["curves"].clone();
    assert_eq!(
        curves(&h),
        json!([{ "param": "radius", "functionId": null }, { "param": "angle", "functionId": null }])
    );
    ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 2, "values": { "radius": 12 } }));
    let id = curves(&h)[0]["functionId"].clone();
    assert!(id.is_string());
    ok(&h, "anim.function.key.add", json!({ "nodeId": b, "channel": "radius", "frame": 10, "value": 30 }));
    near(&values(&h, &b, 10)["radius"], 30.0, 0.0, "written by the function editor");
    assert!(keyframes(&h, &b).contains(&10));
    let over = json!({ "nodeId": b, "channel": "radius", "frame": 10, "value": 101 });
    assert!(!run(&h, "anim.function.key.add", over).is_ok(), "the parameter's range holds there too");
    assert_eq!(refused(&h, "fx.curve.get", json!({ "effectId": b, "param": "radial" })).0, "fx.notAnimatable");
}

/// `fx.changed` says what of which effect changed, whichever command changed it, and again on undo and redo.
#[test]
fn every_way_to_change_an_effect_announces_it() {
    let h = fixture();
    let b = blur(&h);
    let of = |f: &dyn Fn()| -> Vec<String> {
        let e = named(&events(&h, f), "fx.changed");
        e.iter().map(|p| p["what"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(of(&|| drop(set(&h, &b, 1, json!({ "radius": 5 })))), ["params"]);
    assert_eq!(of(&|| drop(ok(&h, "edit.undo", json!({})))), ["params"]);
    assert_eq!(of(&|| drop(ok(&h, "edit.redo", json!({})))), ["params"]);
    assert_eq!(of(&|| drop(ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": 4 })))), ["keyframes"]);
    let key = json!({ "nodeId": b, "channel": "radius", "frame": 8, "value": 3 });
    assert_eq!(of(&|| drop(ok(&h, "anim.function.key.add", key.clone()))), ["keyframes"]);
    let bar = json!({ "elementIds": [b], "start": 3 });
    assert_eq!(of(&|| drop(ok(&h, "element.timing.set", bar.clone()))), ["timing"]);
    let mask = json!({ "effectId": el("Clip"), "slot": "mask", "elementIds": [el("Bob")] });
    assert_eq!(of(&|| drop(ok(&h, "fx.paramElement.add", mask.clone()))), ["slots"]);
    assert!(of(&|| drop(ok(&h, "element.rename", json!({ "elementId": b, "name": "Haze" })))).is_empty());
}

#[test]
fn the_lists_agree_with_the_effects() {
    let h = fixture();
    let all = ok(&h, "fx.list", json!({ "sceneId": INTRO }))["effects"].as_array().unwrap().clone();
    let names: Vec<&str> = all.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Rig", "Clip", "Fade", "Shadow", "Soft", "Quake", "Snow", "Boom"]);
    let under = ok(&h, "fx.list", json!({ "underElementId": el("Fade") }))["effects"].as_array().unwrap().len();
    assert_eq!(under, 3);
    for e in &all {
        let id = e["id"].as_str().unwrap();
        let one = ok(&h, "fx.get", json!({ "effectId": id }));
        for k in ["name", "type", "parentId", "startFrame", "duration", "loops", "animated"] {
            assert_eq!(one[k], e[k], "{} {k}", e["name"]);
        }
        let slots = ok(&h, "fx.paramElement.list", json!({ "effectId": id }))["slots"].clone();
        assert_eq!(slots, one["slots"]);
    }
    let types = ok(&h, "fx.types.list", json!({}))["types"].as_array().unwrap().clone();
    for t in &types {
        let one = ok(&h, "fx.types.get", json!({ "effectType": t["type"] }));
        assert_eq!(one["type"], t["type"]);
    }
    assert_eq!(types.len(), 8);
}

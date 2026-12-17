//! Making effects, presets, parameter elements, switches and renderer options (06 §2.3 to §2.9, §3.7, §6.9).

use serde_json::{Value, json};

use crate::common::*;
use crate::support::*;

// ----- fx.create ----------------------------------------------------------------------------------------------------

fn element(h: &tt_executor::ExecutorHandle, id: &str) -> Value {
    ok(h, "element.get", json!({ "elementId": id }))
}

/// The elements of the scene as a tree of names.
fn tree(h: &tt_executor::ExecutorHandle) -> Value {
    let doc = h.snapshot().unwrap().unwrap();
    let scene = doc.scenes().find(|s| s.name() == "Intro").unwrap();
    fn walk(doc: &tt_model::document::Document, nodes: &[tt_model::entities::scene::TreeNode]) -> Value {
        let one = |n: &tt_model::entities::scene::TreeNode| {
            let name = doc.element(&n.id).unwrap().name().clone();
            if n.children.is_empty() { json!(name) } else { json!([name, walk(doc, &n.children)]) }
        };
        Value::Array(nodes.iter().map(one).collect())
    }
    walk(&doc, scene.tree())
}

/// 06 §2.5: an effect made over elements takes their place and frames; one undo step.
#[test]
fn an_effect_over_elements_takes_their_place() {
    let h = fixture();
    let call = json!({ "type": "colourTransform", "name": "Tint", "childIds": [el("Background"), el("Bob")],
                       "params": { "multAlpha": 0.25, "flatten": false } });
    let r = one_step(&h, &tree, || ok(&h, "fx.create", call));
    let id = r["effectIds"][0].as_str().unwrap();
    let t = tree(&h);
    assert_eq!(t[2], json!(["Tint", ["Background", "Bob"]]), "{t}");
    assert_eq!(values(&h, id, 1)["multAlpha"], 0.25);
    assert_eq!(values(&h, id, 1)["flatten"], false);
    // Its frames: from the first frame of either to the last of either.
    let frames = |name: &str| {
        let v = element(&h, &el(name));
        (v["start"].as_u64().unwrap(), v["start"].as_u64().unwrap() + v["duration"].as_u64().unwrap())
    };
    let (a, b, all) = (frames("Background"), frames("Bob"), frames("Tint"));
    assert_eq!(all, (a.0.min(b.0), a.1.max(b.1)));
    let new = ok(&h, "fx.create", json!({ "type": "blur", "sceneId": INTRO }))["effectIds"][0].clone();
    assert_eq!(ok(&h, "app.state.get", json!({}))["element"]["id"], new, "the new effect is current");
}

#[test]
fn a_preset_and_values_start_an_effect() {
    let h = fixture();
    let s = effect(
        &h,
        "shake",
        json!({ "startFrame": 5, "duration": 20, "presetId": "builtin.shake.medium",
                                       "params": { "axis": "y" } }),
    );
    let preset = ok(&h, "fx.preset.get", json!({ "presetId": "builtin.shake.medium" }));
    let v = values(&h, &s, 5);
    assert_eq!((&v["axis"], &v["waveTime"]), (&json!("y"), &preset["static"]["waveTime"]));
    assert_eq!(v["amplitude"], preset["dynamic"]["amplitude"]["value"]);
    // A plain value stands over the preset's animation.
    let f =
        effect(&h, "colourTransform", json!({ "presetId": "builtin.colour.fadeOut", "params": { "multAlpha": 0.5 } }));
    assert!(keyframes(&h, &f).is_empty());
    assert_eq!(values(&h, &f, 3)["multAlpha"], 0.5);
    let wrong = json!({ "type": "blur", "presetId": "builtin.shake.medium" });
    assert_eq!(refused(&h, "fx.create", wrong), ("fx.presetTypeMismatch".into(), "/presetId".into()));
}

#[test]
fn creation_holds_its_bounds() {
    let h = fixture();
    let before = tree(&h);
    let no = |more: Value| {
        let mut p = json!({ "type": "blur" });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let r = refused(&h, "fx.create", p);
        assert_eq!(tree(&h), before, "a refused call changes nothing");
        r
    };
    assert_eq!(no(json!({ "count": 100 })), ("element.countOutOfRange".into(), "/count".into()));
    assert_eq!(no(json!({ "count": 0 })).0, "element.countOutOfRange");
    assert_eq!(no(json!({ "loops": 1000 })), ("fx.valueAboveMaximum".into(), "/loops".into()));
    assert_eq!(no(json!({ "startFrame": 0 })).0, "fx.valueBelowMinimum");
    assert_eq!(no(json!({ "duration": 100, "loops": 999, "startFrame": 200 })).0, "cell.frameOutOfRange");
    assert_eq!(no(json!({ "name": "Soft" })).0, "element.nameDuplicate");
    assert_eq!(no(json!({ "name": "x".repeat(21) })), ("element.nameTooLong".into(), "/name".into()));
    assert_eq!(no(json!({ "count": 2, "childIds": [el("Bob")] })), ("arg.invalid".into(), "/childIds".into()));
    assert_eq!(no(json!({ "childIds": [el("Arm")] })).0, "fx.invalidAttachment");
    assert_eq!(no(json!({ "parentId": el("Soft"), "childIds": [el("Fade")] })).0, "fx.invalidAttachment");
    assert_eq!(no(json!({ "parentId": el("Bob") })).0, "element.notParentable");
    assert_eq!(no(json!({ "parentId": el("Soft"), "index": 2 })), ("arg.invalid".into(), "/index".into()));
    assert_eq!(no(json!({ "blocks": [] })), ("fx.wrongType".into(), "/blocks".into()));
    let particles = json!({ "type": "natureParticles", "blocks": [] });
    assert_eq!(refused(&h, "fx.create", particles), ("arg.invalid".into(), "/blocks".into()));
    let most = ok(&h, "fx.create", json!({ "type": "blur", "count": 99, "name": "x" }));
    assert_eq!(most["effectIds"].as_array().unwrap().len(), 99);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(tree(&h), before, "99 effects are one step");
    ok(&h, "fx.create", json!({ "type": "blur", "duration": 100, "loops": 999 }));
}

/// Both ways to make an effect give the same effect (E-4: one state, one answer).
#[test]
fn both_commands_make_the_same_effect() {
    for ty in ["colourTransform", "clipping", "dropShadow", "blur", "shake"] {
        let (a, b) = (fixture(), fixture());
        let x = ok(&a, "fx.create", json!({ "type": ty, "sceneId": INTRO }))["effectIds"][0].clone();
        let y = ok(&b, "element.create", json!({ "type": ty, "sceneId": INTRO }))["elementIds"][0].clone();
        assert_eq!(tree(&a), tree(&b), "{ty}");
        let read = |h: &_, id: &Value| {
            let mut v = fx(h, id.as_str().unwrap());
            for k in ["id", "slots"] {
                v[k] = Value::Null;
            }
            v
        };
        assert_eq!(read(&a, &x), read(&b, &y), "{ty}");
    }
}

// ----- presets ------------------------------------------------------------------------------------------------------

fn presets(h: &tt_executor::ExecutorHandle, filter: Value) -> Vec<String> {
    let r = ok(h, "fx.preset.list", filter);
    r["presets"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect()
}

/// 06 §3.7: an effect saved as a preset gives another effect its values and keyframes, from that one's start.
#[test]
fn a_saved_effect_is_put_on_another() {
    let h = fixture();
    let a = effect(
        &h,
        "blur",
        json!({ "startFrame": 3, "duration": 20, "params": { "radial": false, "angle": 70,
        "radius": { "keyframes": [{ "frame": 3, "value": 1, "interpolation": "linear" },
                                  { "frame": 13, "value": 9, "interpolation": "constant" },
                                  { "frame": 20, "value": 4, "interpolation": "slowDeceleration" }] } } }),
    );
    let before = steps(&h);
    let id =
        ok(&h, "fx.preset.create", json!({ "name": " Haze ", "effectId": a, "tags": ["soft"] }))["presetId"].clone();
    assert_eq!((id.as_str(), steps(&h)), (Some("user.0"), before), "no undo step: it is the user's, not the project's");
    assert_eq!(presets(&h, json!({ "source": "user" })), ["Haze"]);
    let b = effect(&h, "blur", json!({ "startFrame": 31, "duration": 20 }));
    let r = one_step(&h, &|h| fx(h, &b), || {
        ok(&h, "fx.preset.apply", json!({ "presetId": id, "effectId": b, "frame": 41 }))
    });
    assert_eq!(r["values"], values(&h, &b, 41));
    assert_eq!(keyframes(&h, &b), [31, 41, 48]);
    for f in 0..20 {
        let (x, y) = (values(&h, &a, 3 + f), values(&h, &b, 31 + f));
        near(&y["radius"], x["radius"].as_f64().unwrap(), 1e-9, &format!("radius {f} frames in"));
        assert_eq!((&y["radial"], &y["angle"]), (&x["radial"], &x["angle"]));
    }
    // On a shorter effect the keyframes past its end go, and the curve keeps its course to the last frame.
    let c = effect(&h, "blur", json!({ "startFrame": 1, "duration": 6 }));
    ok(&h, "fx.preset.apply", json!({ "presetId": id, "effectId": c }));
    near(&values(&h, &c, 6)["radius"], values(&h, &a, 8)["radius"].as_f64().unwrap(), 1e-9, "cropped on the curve");
    assert!(keyframes(&h, &c).iter().all(|f| *f <= 6));
    let mismatch = json!({ "presetId": id, "effectId": el("Fade") });
    assert_eq!(refused(&h, "fx.preset.apply", mismatch).0, "fx.presetTypeMismatch");
}

/// A preset made and put on from a smooth curve with handles follows it at every frame.
#[test]
fn a_curve_with_handles_is_saved_frame_by_frame() {
    let h = fixture();
    let a = effect(&h, "blur", json!({ "startFrame": 1, "duration": 12 }));
    for (f, v) in [(1, 0), (12, 30)] {
        ok(&h, "fx.keyframe.add", json!({ "effectId": a, "frame": f, "values": { "radius": v } }));
    }
    ok(&h, "anim.function.curveType.set", json!({ "nodeId": a, "channel": "radius", "curveType": "spline" }));
    let id = ok(&h, "fx.preset.create", json!({ "name": "Bent", "effectId": a }))["presetId"].clone();
    let b = effect(&h, "blur", json!({ "startFrame": 1, "duration": 12 }));
    ok(&h, "fx.preset.apply", json!({ "presetId": id, "effectId": b }));
    for f in 1..=12 {
        let want = values(&h, &a, f)["radius"].as_f64().unwrap();
        near(&values(&h, &b, f)["radius"], want, 1e-6, &format!("frame {f}"));
    }
}

#[test]
fn a_taken_name_asks_replaces_or_is_numbered() {
    let h = fixture();
    let body = |r: i64| json!({ "effectType": "blur", "dynamic": { "radius": { "value": r } } });
    let make = |more: Value| {
        let mut p = json!({ "name": "Haze", "body": body(3) });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        p
    };
    ok(&h, "fx.preset.create", make(json!({})));
    let r = asks(&h, "fx.preset.create", make(json!({ "body": body(4) })));
    assert_eq!(r["retryWith"], json!({ "onConflict": "replace" }));
    let rename = ok(&h, "fx.preset.create", make(json!({ "onConflict": "rename" })));
    let e = events(&h, || {
        let r = ok(&h, "fx.preset.create", make(json!({ "body": body(5), "onConflict": "replace" })));
        assert_eq!(r["presetId"], "user.0", "the same preset, changed");
    });
    assert_eq!(named(&e, "fx.preset.changed"), [json!({ "presetId": "user.0", "change": "created" })]);
    assert_eq!(presets(&h, json!({ "source": "user" })), ["Haze", "Haze 2"]);
    assert_eq!(ok(&h, "fx.preset.get", json!({ "presetId": "user.0" }))["dynamic"]["radius"]["value"], 5.0);
    // A preset of another type may have the name.
    let other = json!({ "name": "Haze", "body": { "effectType": "shake" } });
    ok(&h, "fx.preset.create", other);
    // Renaming.
    let two = rename["presetId"].clone();
    assert_eq!(refused(&h, "fx.preset.rename", json!({ "presetId": two, "name": "Haze" })).0, "fx.presetNameExists");
    let r = ok(&h, "fx.preset.rename", json!({ "presetId": two, "name": "Haze", "onConflict": "rename" }));
    assert_eq!(r["name"], "Haze 2");
    assert_eq!(ok(&h, "fx.preset.rename", json!({ "presetId": two, "name": "Mist" }))["name"], "Mist");
    for name in ["", "   ", &"x".repeat(61), "a\nb"] {
        assert_eq!(refused(&h, "fx.preset.rename", json!({ "presetId": two, "name": name })).0, "arg.invalid");
    }
    // Deleting asks; a number is never used again.
    let gone = json!({ "presetId": two });
    asks(&h, "fx.preset.delete", gone);
    assert_eq!(ok(&h, "fx.preset.delete", json!({ "presetId": two, "confirm": true })), json!({ "deleted": true }));
    assert_eq!(refused(&h, "fx.preset.get", json!({ "presetId": two })).0, "fx.presetNotFound");
    assert_eq!(ok(&h, "fx.preset.create", make(json!({ "name": "New" })))["presetId"], "user.3");
    for id in ["fx.preset.rename", "fx.preset.delete"] {
        let p = if id.ends_with("rename") {
            json!({ "presetId": "builtin.blur.soft", "name": "Mine" })
        } else {
            json!({ "presetId": "builtin.blur.soft", "confirm": true })
        };
        assert_eq!(refused(&h, id, p).0, "fx.presetReadOnly");
    }
}

/// Ruling G-47 item 8: the menu's references of a preset, as the window asks them (Rename without the name a person will
/// type): a built-in one gives the read-only reason before any dialog, a user's own opens it, a later name is no reason.
#[test]
fn the_menu_of_a_built_in_preset_says_why_before_a_dialog_opens() {
    let h = fixture();
    let blur = json!({ "effectType": "blur", "dynamic": { "radius": { "value": 4 } } });
    let own = ok(&h, "fx.preset.create", json!({ "name": "Haze", "body": blur }))["presetId"].clone();
    let asked = |command: &str, p: Value| {
        let p = p.as_object().unwrap().clone();
        h.availability(vec![(command.to_owned(), p)]).unwrap().remove(0)
    };
    for command in ["fx.preset.rename", "fx.preset.delete"] {
        let built_in = asked(command, json!({ "presetId": "builtin.blur.soft" }));
        assert!(!built_in.enabled, "{command}");
        let reason = built_in.reason.unwrap();
        assert!(reason.contains("is a built-in preset: it cannot be renamed or deleted"), "{command}: {reason}");
        let gone = asked(command, json!({ "presetId": "user.77" }));
        assert!(!gone.enabled, "{command}");
        let mine = asked(command, json!({ "presetId": own }));
        assert_eq!((mine.enabled, mine.reason), (true, None), "{command}");
    }
    // What a dialog collects is no reason yet.
    let open = asked("fx.preset.rename", json!({}));
    assert_eq!((open.enabled, open.dialog), (true, true));
}

#[test]
fn the_list_filters_and_a_thumbnail_is_a_picture() {
    let h = fixture();
    assert_eq!(presets(&h, json!({ "effectType": "shake", "source": "builtin" })), ["Small", "Medium", "Large"]);
    assert_eq!(presets(&h, json!({ "effectType": "blur", "tags": ["motion"] })), ["Horizontal Motion Blur"]);
    assert!(presets(&h, json!({ "effectType": "blur", "tags": ["motion", "focus"] })).is_empty());
    let get =
        |thumb: bool| ok(&h, "fx.preset.get", json!({ "presetId": "builtin.blur.strong", "includeThumbnail": thumb }));
    assert!(get(false).get("thumbnail").is_none());
    let png = tt_persist::b64::decode(get(true)["thumbnail"].as_str().unwrap()).unwrap();
    let (w, height, px) = tt_render::decode_png(&png, 256).unwrap();
    assert_eq!((w, height), (96, 72));
    assert!(px.as_chunks::<4>().0.iter().any(|p| p != &px[..4]), "it shows something");
}

/// A body's keyframes are bounded at 10,000: the bound is taken, one more is refused (F-127).
#[test]
fn a_preset_holds_its_keyframe_bound() {
    let h = fixture();
    let body = |n: i64| {
        let keys: Vec<Value> =
            (1..=n).map(|f| json!({ "frame": f, "value": f % 100, "interpolation": "linear" })).collect();
        json!({ "name": format!("k{n}"), "body": { "effectType": "blur", "dynamic": { "radius": { "keyframes": keys } } } })
    };
    ok(&h, "fx.preset.create", body(10_000));
    assert_eq!(refused(&h, "fx.preset.create", body(10_001)), ("arg.invalid".into(), "/body/dynamic".into()));
    assert_eq!(presets(&h, json!({ "source": "user" })).len(), 1);
}

/// The preset file: written, read back to the same presets, known ones skipped; a faulty file adds nothing.
#[test]
fn a_preset_file_is_written_and_read_back() {
    let dir = crate::c13_support::tmp();
    let path = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let h = fixture();
    let keys = json!([{ "frame": 1, "value": 2 }, { "frame": 9, "value": 7, "interpolation": "slowAcceleration" }]);
    let body =
        json!({ "effectType": "blur", "static": { "radial": false }, "dynamic": { "radius": { "keyframes": keys } } });
    ok(&h, "fx.preset.create", json!({ "name": "Haze", "body": body, "tags": ["soft"] }));
    let out = json!({ "presetIds": ["user.0", "builtin.shake.small"], "path": path("mine") });
    let r = ok(&h, "fx.preset.export", out.clone());
    assert_eq!(r["path"], json!(path("mine.json")), "the extension is added");
    let r = asks(&h, "fx.preset.export", json!({ "presetIds": ["user.0"], "path": path("mine.json") }));
    assert_eq!(r["retryWith"], json!({ "overwrite": true }));
    // The same user has both already or only one; another user gets both.
    let r = ok(&h, "fx.preset.import", json!({ "path": path("mine.json") }));
    assert_eq!((&r["skipped"], r["presetIds"].as_array().unwrap().len()), (&json!(["Haze"]), 1));
    let other = fixture();
    let r = ok(&other, "fx.preset.import", json!({ "path": path("mine.json") }));
    assert_eq!(r, json!({ "presetIds": ["user.0", "user.1"], "skipped": [] }));
    let one = |h: &_| ok(h, "fx.preset.get", json!({ "presetId": "user.0" }));
    assert_eq!(one(&h), one(&other));
    let write = |text: &str| std::fs::write(dir.join("bad.json"), text).unwrap();
    for text in [
        "",
        "{",
        "[]",
        r#"{"format": "toontown-palette", "presets": []}"#,
        r#"{"format": "toontown-effect-presets", "formatVersion": "2.0", "presets": []}"#,
        r#"{"format": "toontown-effect-presets", "formatVersion": "1.0", "presets": []}"#,
        r#"{"format": "toontown-effect-presets", "formatVersion": "1.0", "presets": [{"name": "Good", "effectType": "blur"}, {"name": "Bad", "effectType": "blur", "dynamic": {"radius": {"value": 101}}}]}"#,
    ] {
        write(text);
        assert_eq!(
            refused(&other, "fx.preset.import", json!({ "path": path("bad.json") })).0,
            "fx.presetFileInvalid",
            "{text}"
        );
    }
    assert_eq!(presets(&other, json!({ "source": "user" })).len(), 2, "a faulty file adds nothing");
    assert_eq!(refused(&other, "fx.preset.import", json!({ "path": path("none.json") })).0, "fx.presetFileInvalid");
}

// ----- parameter elements and their rows ----------------------------------------------------------------------------

#[test]
fn elements_go_into_a_mask_and_come_out() {
    let h = fixture();
    let clip = el("Clip");
    let attached =
        |h: &_| ok(h, "fx.paramElement.list", json!({ "effectId": clip }))["slots"][0]["attachedIds"].clone();
    let id = |n: &str| json!(element(&h, &el(n))["id"]);
    let add = json!({ "effectId": clip, "slot": "mask", "elementIds": [el("Background"), el("Soft")] });
    one_step(&h, &attached, || ok(&h, "fx.paramElement.add", add));
    assert_eq!(attached(&h), json!([id("Background"), id("Soft")]));
    let top = json!({ "effectId": clip, "slot": "mask", "elementIds": [el("Bob")], "index": 0 });
    ok(&h, "fx.paramElement.add", top);
    assert_eq!(attached(&h), json!([id("Bob"), id("Background"), id("Soft")]));
    let no = |slot: &str, ids: Value| {
        refused(&h, "fx.paramElement.add", json!({ "effectId": clip, "slot": slot, "elementIds": ids })).0
    };
    assert_eq!(no("sprites", json!([el("Bob")])), "fx.slotNotFound");
    assert_eq!(no("mask", json!([el("Dialogue")])), "fx.invalidAttachment");
    assert_eq!(no("mask", json!([clip])), "fx.invalidAttachment", "not into itself");
    let past = json!({ "effectId": clip, "slot": "mask", "elementIds": [el("Fade")], "index": 4 });
    assert_eq!(refused(&h, "fx.paramElement.add", past), ("arg.invalid".into(), "/index".into()));
    // Out again: directly above the effect, or under a named parent.
    let out = json!({ "effectId": clip, "slot": "mask", "elementIds": [el("Bob")] });
    one_step(&h, &tree, || ok(&h, "fx.paramElement.remove", out.clone()));
    let names: Vec<String> =
        tree(&h).as_array().unwrap().iter().map(|n| n.get(0).unwrap_or(n).as_str().unwrap().to_owned()).collect();
    let at = |n: &str| names.iter().position(|m| m == n).unwrap();
    assert_eq!(at("Bob") + 1, at("Clip"), "{names:?}");
    assert_eq!(refused(&h, "fx.paramElement.remove", out).0, "fx.invalidAttachment", "it is out already");
    let under =
        json!({ "effectId": clip, "slot": "mask", "elementIds": [el("Background")], "newParentId": el("Bob-P") });
    ok(&h, "fx.paramElement.remove", under);
    assert_eq!(tree(&h)[1], json!(["Bob-P", ["Background"]]));
    let skeleton = json!({ "effectId": el("Rig"), "slot": "bones", "elementIds": [el("Arm")] });
    assert_eq!(refused(&h, "fx.paramElement.remove", skeleton).0, "fx.invalidAttachment");
}

/// 06 §2.8: the rows' state is the Timeline's own.
#[test]
fn parameter_rows_are_one_state_with_the_timeline() {
    let h = fixture();
    let shown = || -> Vec<(String, bool)> {
        let r = ok(&h, "fx.paramRows.get", json!({}));
        let one = |e: &Value| (e["effectId"].as_str().unwrap().to_owned(), e["visible"].as_bool().unwrap());
        r["effects"].as_array().unwrap().iter().map(one).collect()
    };
    assert_eq!(shown().len(), 4, "the Rig, the Clip, the Snow and the Boom");
    let rig = element(&h, &el("Rig"))["id"].clone();
    let r = ok(&h, "fx.paramRows.set", json!({ "effectIds": [rig], "visible": false }));
    assert_eq!(r, json!({ "changedEffectIds": [rig] }));
    assert_eq!(shown().iter().filter(|(_, v)| *v).count(), 3);
    ok(&h, "timeline.effectParameterRows.set", json!({ "elementId": rig, "visible": true }));
    assert!(shown().iter().all(|(_, v)| *v), "the Timeline's command writes the same");
    ok(&h, "fx.paramRows.set", json!({ "scope": "all", "visible": false }));
    assert!(shown().iter().all(|(_, v)| !*v));
    let new = ok(&h, "fx.create", json!({ "type": "clipping" }))["effectIds"][0].clone();
    assert!(shown().contains(&(new.as_str().unwrap().to_owned(), false)), "and the ones made later");
    let none = json!({ "effectIds": [el("Fade")], "visible": true });
    assert_eq!(refused(&h, "fx.paramRows.set", none).0, "fx.noParameterElements");
}

// ----- renderer options ---------------------------------------------------------------------------------------------

/// 06 §6.9: seven options are preferences and read and write as such; every path that sets one raises the event.
#[test]
fn renderer_options_are_one_state_with_the_preferences() {
    let h = fixture();
    let get = || ok(&h, "fx.renderer.options.get", json!({}))["values"].clone();
    let pref = |k: &str| ok(&h, "prefs.get", json!({ "keys": [k] }))["values"][k].clone();
    let start = get();
    assert_eq!(start.as_object().unwrap().len(), 11, "{start}");
    assert_eq!((&start["filterTextures"], &start["previewCacheMB"]), (&json!(true), &json!(200)));
    let e = events(&h, || {
        let values = json!({ "filterTextures": false, "bitmapMemoryPercent": 40, "previewCacheMB": 4000 });
        let r = ok(&h, "fx.renderer.options.set", json!({ "values": values }));
        assert_eq!((&r["values"], &r["restartRequired"]), (&get(), &json!(false)));
    });
    assert_eq!((pref("display.smoothBitmaps"), pref("display.cacheMemoryPercent")), (json!(false), json!(40)));
    let raised = named(&e, "fx.renderer.options.changed");
    assert_eq!(raised.len(), 2, "{raised:?}");
    assert_eq!(named(&e, "prefs.changed").len(), 1);
    // The other way round.
    let e = events(&h, || drop(ok(&h, "prefs.set", json!({ "values": { "display.smoothBitmaps": true } }))));
    let want = json!({ "values": { "filterTextures": true }, "restartRequired": false });
    assert_eq!(named(&e, "fx.renderer.options.changed"), [want]);
    assert_eq!(get()["filterTextures"], true);
    // Waits for a restart, and says so.
    let env = run(&h, "fx.renderer.options.set", json!({ "values": { "fastCentrelineStrokes": true } }));
    assert_eq!(env.result.as_ref().unwrap()["restartRequired"], true);
    assert!(env.warnings.iter().any(|w| w.code == "fx.optionRequiresRestart"), "{:?}", env.warnings);
    let env = run(&h, "fx.renderer.options.set", json!({ "values": { "fastCentrelineStrokes": true } }));
    assert!(env.warnings.is_empty(), "set already");
    // Bounds, and a fault in one of several changes none.
    let before = get();
    let no = |values: Value| {
        let r = refused(&h, "fx.renderer.options.set", json!({ "values": values }));
        assert_eq!(get(), before);
        r
    };
    assert_eq!(no(json!({ "previewCacheMB": 4001 })), ("fx.valueAboveMaximum".into(), "/values/previewCacheMB".into()));
    assert_eq!(no(json!({ "previewCacheMB": 49 })).0, "fx.valueBelowMinimum");
    assert_eq!(no(json!({ "overlayBuffering": false, "finalTextureCacheMB": 63 })).0, "fx.valueBelowMinimum");
    assert_eq!(no(json!({ "filterTextures": false, "speed": 3 })), ("arg.invalid".into(), "/values/speed".into()));
    assert_eq!(no(json!({ "bitmapMemoryPercent": 81 })).1, "/values/bitmapMemoryPercent");
    ok(&h, "fx.renderer.options.set", json!({ "values": { "previewCacheMB": 50, "finalTextureCacheMB": 64 } }));
    let caps = ok(&h, "fx.renderer.capabilities.get", json!({}));
    assert_eq!(caps["gpuAccelerated"], false, "no window");
    // No host told the kernel the computer's memory (the headless form): it says so, and the fixed default stands.
    assert_eq!((&caps["systemMemoryMB"], &caps["recommendedTextureCacheMB"]), (&json!(null), &json!(512)), "{caps}");
    // Told once, at a host's start; a second word changes nothing.
    tt_executor::set_machine_memory_mb(0);
    tt_executor::set_machine_memory_mb(8_192);
    tt_executor::set_machine_memory_mb(1);
    let caps = ok(&h, "fx.renderer.capabilities.get", json!({}));
    assert_eq!((&caps["systemMemoryMB"], &caps["recommendedTextureCacheMB"]), (&json!(8_192), &json!(1_024)), "{caps}");
}

/// 06 §2.8 line 204 (ruling G-35 item 5): which effects show their parameter rows is saved with the project and comes
/// back when it is opened, outside undo; a project without it, opened after it, shows them all.
#[test]
fn the_parameter_rows_shown_come_back_with_the_project() {
    use crate::c13_support::{job_ok, spawn, tmp};
    let d = tmp();
    let h = spawn(&d);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let rig = effect(&h, "clipping", json!({ "name": "Cut" }));
    let other = effect(&h, "clipping", json!({ "name": "Other" }));
    let shown = |h: &tt_executor::ExecutorHandle| {
        let rows = ok(h, "fx.paramRows.get", json!({}));
        [&rig, &other].map(|id| {
            let of = rows["effects"].as_array().unwrap().iter().find(|e| e["effectId"] == json!(id));
            of.unwrap()["visible"].as_bool().unwrap()
        })
    };
    let save = |h: &tt_executor::ExecutorHandle, name: &str| {
        let path = d.join(name).to_string_lossy().into_owned();
        job_ok(h, "project.saveAs", json!({ "path": path }));
        path
    };
    let plain = save(&h, "Plain.animpkg");
    assert_eq!(shown(&h), [true, true]);
    let steps = ok(&h, "edit.history.get", json!({}))["position"].clone();
    ok(&h, "fx.paramRows.set", json!({ "scope": "all", "visible": false }));
    ok(&h, "fx.paramRows.set", json!({ "effectIds": [rig], "visible": true }));
    assert_eq!(ok(&h, "edit.history.get", json!({}))["position"], steps, "not an undo step");
    ok(&h, "edit.undo", json!({}));
    ok(&h, "edit.redo", json!({}));
    assert_eq!(shown(&h), [true, false], "undo leaves it");
    let set = save(&h, "Set.animpkg");
    drop(h);
    let again = spawn(&d);
    job_ok(&again, "project.open", json!({ "path": set }));
    assert_eq!(shown(&again), [true, false]);
    job_ok(&again, "project.open", json!({ "path": plain }));
    assert_eq!(shown(&again), [true, true], "nothing of the project before");
    let _ = std::fs::remove_dir_all(d);
}

/// 06 §2.5 line 140 (ruling G-35 item 7): no name made for an effect passes 20 characters: several at once are refused
/// before one exists, by `fx.create` and by `element.create`, and a copy's name is shortened to fit its number.
#[test]
fn no_generated_name_of_an_effect_passes_twenty_characters() {
    let h = fixture();
    let (nineteen, twenty) = ("n".repeat(19), "m".repeat(20));
    let before = tree(&h);
    for command in ["fx.create", "element.create"] {
        let call = |name: &str, count: i64| {
            refused(&h, command, json!({ "type": "blur", "sceneId": INTRO, "name": name, "count": count }))
        };
        for (name, count) in [(nineteen.clone(), 2), ("o".repeat(18), 11)] {
            assert_eq!(call(&name, count), ("element.nameTooLong".into(), "/name".into()), "{command} {name} {count}");
        }
    }
    let long = json!({ "type": "blur", "sceneId": INTRO, "name": "x".repeat(21) });
    assert_eq!(refused(&h, "fx.create", long.clone()).0, "element.nameTooLong");
    assert_eq!(tree(&h), before, "nothing was made");
    // `element.create` has a limit of its own, 64, for a name that is given (10 §1.3).
    ok(&h, "element.create", long);
    // Another element's names keep 64.
    ok(&h, "element.create", json!({ "type": "peg", "sceneId": INTRO, "name": "p".repeat(64) }));
    let of = |r: &Value| -> Vec<String> {
        let ids = r["effectIds"].as_array().or_else(|| r["elementIds"].as_array()).unwrap().clone();
        ids.iter().map(|i| element(&h, i.as_str().unwrap())["name"].as_str().unwrap().to_owned()).collect()
    };
    let r = ok(&h, "fx.create", json!({ "type": "blur", "sceneId": INTRO, "name": "o".repeat(18), "count": 10 }));
    assert_eq!(of(&r).last().unwrap(), &format!("{}_9", "o".repeat(18)));
    let r = ok(&h, "fx.create", json!({ "type": "blur", "sceneId": INTRO, "name": twenty }));
    let id = r["effectIds"][0].clone();
    for k in 1..=10 {
        let r = ok(&h, "element.duplicate", json!({ "elementIds": [id] }));
        let name = of(&r).remove(0);
        let tail = format!("_{k}");
        assert_eq!(name, format!("{}{tail}", "m".repeat(20 - tail.len())));
    }
    ok(&h, "edit.copy", json!({ "context": "staging", "objectIds": [id] }));
    let r = ok(&h, "edit.paste", json!({ "context": "staging" }));
    let name = element(&h, r["createdIds"][0].as_str().unwrap())["name"].clone();
    assert_eq!(name, format!("{}-2", "m".repeat(18)));
}

/// Ruling G-35 item 10: a preset file with entries that do not read is kept aside, whole, before it is written again, and
/// the person is told where; a file that all reads is written in place. Where the file cannot be moved it is left as it
/// is and that is said once.
#[test]
fn a_preset_file_that_does_not_all_read_is_kept_before_it_is_written() {
    use crate::c13_support::{spawn as fresh, tmp};
    let spawn = |d: &std::path::Path| {
        let h = fresh(d);
        assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
        h
    };
    let d = tmp();
    let dir = tt_executor::UserDirs::under(&d).settings;
    let path = dir.join("effectPresets.json");
    let body = |name: &str| json!({ "name": name, "effectType": "blur", "static": {}, "dynamic": {} });
    let names = |h: &tt_executor::ExecutorHandle| -> Vec<String> {
        let r = ok(h, "fx.preset.list", json!({ "effectType": "blur" }));
        let user = r["presets"].as_array().unwrap().iter().filter(|p| p["source"] == "user");
        user.map(|p| p["name"].as_str().unwrap().to_owned()).collect()
    };
    let make = |h: &tt_executor::ExecutorHandle, name: &str| -> Vec<Value> {
        let e = events(h, || {
            ok(h, "fx.preset.create", json!({ "name": name, "body": body(name) }));
            ok(h, "app.state.get", json!({}));
        });
        named(&e, "ui.message.shown").into_iter().filter(|m| m["messageId"] == "prefs.corrupt").collect()
    };
    let aside = || -> Vec<std::path::PathBuf> {
        let all = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path());
        all.filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("effectPresets.corrupt-")).collect()
    };
    let h = spawn(&d);
    assert_eq!((make(&h, "One"), make(&h, "Two")), (vec![], vec![]));
    drop(h);
    // Another version's preset, of an effect this one does not have.
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["data"]["presets"][0]["effectType"] = json!("glimmer");
    let damaged = v.to_string();
    std::fs::write(&path, &damaged).unwrap();
    let h = spawn(&d);
    assert_eq!(names(&h), ["Two"]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged, "reading changes nothing");
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Held by another program that lets it be read, not moved.
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        let told = make(&h, "Three");
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0]["details"]["notKept"].is_string(), "{told:?}");
        assert_eq!(make(&h, "Four").len(), 0, "said once");
        assert_eq!((names(&h).len(), aside().len()), (3, 1), "a copy is made, once");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), damaged, "left as it is");
        drop((held, h));
    }
    #[cfg(not(windows))]
    drop(h);
    let before = aside();
    let h = spawn(&d);
    assert_eq!(names(&h), ["Two"]);
    let told = make(&h, "Five");
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!((&told[0]["details"]["reason"], &told[0]["details"]["unread"]), (&json!("entries"), &json!(1)));
    let kept: Vec<_> = aside().into_iter().filter(|p| !before.contains(p)).collect();
    assert_eq!(told[0]["details"]["keptAt"], json!(kept[0].to_string_lossy()));
    assert_eq!((kept.len(), std::fs::read_to_string(&kept[0]).unwrap()), (1, damaged));
    assert_eq!(make(&h, "Six").len(), 0);
    let all = names(&h);
    drop(h);
    let h = spawn(&d);
    assert_eq!(names(&h), all, "what could be read and what was added");
    assert_eq!((make(&h, "Seven").len(), aside().len()), (0, before.len() + 1));
    drop(h);
    let _ = std::fs::remove_dir_all(d);
}

/// The window's tests draw an effect's page from the kernel's own facts of its type: `effect-types.json` is the answer of
/// `fx.types.list`, whole. `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --test c72_effects facts` records it again.
#[test]
fn the_windows_tests_have_the_kernels_facts_of_each_type() {
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/test-support/effect-types.json");
    let now = serde_json::to_string_pretty(&ok(&fixture(), "fx.types.list", json!({}))).unwrap() + "\n";
    if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
        std::fs::write(&file, &now).unwrap();
    }
    let kept = std::fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n");
    assert!(kept == now, "effect-types.json is not the kernel's answer");
}

//! Ruling G-40 item 2: a step that writes a curve or a constant of an element says so in one `anim.changed` (05 §19.4),
//! whichever command wrote it, with the union of nodes, channels and frames; undo and redo say the same.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{BACKGROUND, BOB};
use crate::common::*;
use crate::support::*;

/// The one `anim.changed` of `f`, which must make one undo step; its undo and its redo raise the same.
fn announced(h: &ExecutorHandle, f: impl FnOnce()) -> Value {
    let n = steps(h);
    let one = |e: Vec<(String, Value)>, what: &str| {
        let all = named(&e, "anim.changed");
        assert_eq!(all.len(), 1, "{what}: one event a step: {all:?}");
        all[0].clone()
    };
    let did = one(events(h, f), "do");
    assert_eq!(steps(h), n + 1, "one undo step");
    for (what, id) in [("undo", "edit.undo"), ("redo", "edit.redo")] {
        let again = one(events(h, || drop(ok(h, id, json!({})))), what);
        assert_eq!(again, did, "{what}");
    }
    did
}

fn id_of(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn patch(h: &ExecutorHandle, target: &str, props: Value) {
    ok(h, "doc.object.patch", json!({ "targets": [target], "props": props }));
}

/// The reference of a key or point of a channel: the `at`-th of them.
fn key_ref(h: &ExecutorHandle, element: &str, channel: &str, at: usize) -> String {
    let doc = h.snapshot().unwrap().unwrap();
    let e = doc.element(&tt_model::Id::parse(&id_of(h, element)).unwrap()).unwrap();
    let c = &e.channels().as_ref().unwrap()[channel];
    let ids: Vec<String> = match (c.keys(), c.points()) {
        (Some(k), _) => k.iter().map(|k| k.id().to_string()).collect(),
        (_, Some(p)) => p.iter().map(|p| p.id().to_string()).collect(),
        _ => Vec::new(),
    };
    format!("{}/{}", c.id(), ids[at])
}

/// 05 §19.4: the frames an event names hold every frame whose value differs, as `anim.evaluate` gives them.
fn covers(h: &ExecutorHandle, element: &str, event: &Value) {
    let read = |h: &ExecutorHandle| -> Vec<Value> {
        let frames: Vec<u32> = (1..=48).collect();
        let p = json!({ "nodeIds": [element], "frames": frames, "include": ["animated"] });
        let r = ok(h, "anim.evaluate", p);
        r["frames"].as_array().unwrap().iter().map(|f| f["nodes"][0]["animated"].clone()).collect()
    };
    let after = read(h);
    ok(h, "edit.undo", json!({}));
    let before = read(h);
    ok(h, "edit.redo", json!({}));
    let (from, to) = match event.get("frames") {
        Some(f) => (f["from"].as_f64().unwrap(), f["to"].as_f64().unwrap()),
        None => (f64::NEG_INFINITY, f64::INFINITY),
    };
    let mut differ = 0;
    for (i, (a, b)) in after.iter().zip(&before).enumerate() {
        let f = (i + 1) as f64;
        if a != b {
            differ += 1;
            assert!((from..=to).contains(&f), "frame {f} changed outside {event}");
        }
    }
    assert!(differ > 0, "the patch changed no value");
}

#[test]
fn a_patched_key_of_any_element_names_its_curve_and_frames() {
    let h = fixture();
    // A peg's, a drawing's and a bone's.
    for (element, channel, at, props) in [
        (el("Bob-P"), "skew", 1, json!({ "value": 9 })),
        (BOB.to_owned(), "rotation", 0, json!({ "value": 20 })),
        (BOB.to_owned(), "scale.x", 0, json!({ "value": 3 })),
        (BOB.to_owned(), "velocity", 0, json!({ "value": 0.25 })),
    ] {
        let key = key_ref(&h, &element, channel, at);
        let e = announced(&h, || patch(&h, &key, props));
        assert_eq!(e["nodeIds"], json!([id_of(&h, &element)]), "{channel}");
        assert_eq!(e["channels"], json!([channel]));
        covers(&h, &element, &e);
    }
    let e = announced(&h, || patch(&h, &key_ref(&h, &el("Arm"), "rotation", 0), json!({ "value": 30 })));
    assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([id_of(&h, &el("Arm"))]), &json!(["rotation"])));
}

#[test]
fn a_patched_motion_point_names_the_position() {
    let h = fixture();
    // A keyframe, and the control point between two, which has no frame of its own.
    for (at, x) in [(2, 6.0), (1, 2.5)] {
        let point = key_ref(&h, BOB, "position", at);
        let e = announced(&h, || patch(&h, &point, json!({ "position": { "x": x, "y": 1, "z": 0 } })));
        assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([id_of(&h, BOB)]), &json!(["position"])), "point {at}");
        covers(&h, BOB, &e);
    }
}

#[test]
fn a_patched_curve_type_names_the_curve() {
    let h = fixture();
    let key = key_ref(&h, &el("Soft"), "radius", 0);
    let channel = key.split('/').next().unwrap();
    let e = announced(&h, || patch(&h, channel, json!({ "curveType": "interpolation" })));
    assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([id_of(&h, &el("Soft"))]), &json!(["radius"])));
}

/// 06 §2.10: a patched key of an effect moves the whole keyframe, so every function of the effect is named.
#[test]
fn a_patched_effect_key_names_every_function_it_moved() {
    let h = fixture();
    let b = blur(&h);
    for (f, r) in [(1, 2), (9, 20)] {
        ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": f, "values": { "radius": r } }));
    }
    let key = key_ref(&h, &b, "radius", 1);
    let e = announced(&h, || patch(&h, &key, json!({ "frame": 12 })));
    assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([b]), &json!(["angle", "radius"])));
    assert_eq!(keyframes(&h, &b), [1, 12]);
}

#[test]
fn a_patched_constant_is_named_as_the_commands_that_set_it_name_it() {
    let h = fixture();
    for (element, props, channels) in [
        (BOB.to_owned(), json!({ "transform": { "rotation": 15 } }), json!(["transform"])),
        (el("Bob-P"), json!({ "transform": { "offset": { "x": 1, "y": 2, "z": 0 } } }), json!(["transform"])),
        (BOB.to_owned(), json!({ "transform": { "orientToPath": true } }), json!(["options"])),
        (el("Soft"), json!({ "params": { "angle": 45 } }), json!(["params"])),
        (el("Fade"), json!({ "loops": 2 }), json!(["loop"])),
        (el("Camera"), json!({ "camera": { "fov": 50 } }), json!(["camera"])),
        (el("Arm"), json!({ "bone": { "rest": { "length": 2 } } }), json!(["bone.rest"])),
        (el("Arm"), json!({ "bone": { "influence": { "widthRadius": 0.75 } } }), json!(["bone.influence"])),
        (el("Rig"), json!({ "skeleton": { "showTrack": true } }), json!(["skeleton"])),
    ] {
        let e = announced(&h, || patch(&h, &element, props.clone()));
        assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([id_of(&h, &element)]), &channels), "{props}");
    }
    // What is neither a curve nor a constant is no change of the animation.
    for props in [json!({ "note": "other" }), json!({ "columnWidth": 90 }), json!({ "markerColour": "#112233FF" })] {
        let e = events(&h, || patch(&h, BOB, props.clone()));
        assert_eq!(named(&e, "anim.changed"), Vec::<Value>::new(), "{props}");
    }
}

/// A bar whose length changes scales its keys or crops them; a bar that only moves keeps its curves.
#[test]
fn a_bar_that_scales_or_crops_its_keys_names_their_curves() {
    let h = fixture();
    let peg = el("Bob-P");
    let bar = |h: &ExecutorHandle, id: &str, more: Value| {
        let mut p = json!({ "elementIds": [id] });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        drop(ok(h, "element.timing.set", p));
    };
    let first = get(&h, &peg);
    let length = first["duration"].as_i64().unwrap();
    let e = announced(&h, || bar(&h, &peg, json!({ "duration": length / 2, "keyframes": "scale" })));
    assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([id_of(&h, &peg)]), &json!(["skew"])));
    ok(&h, "edit.undo", json!({}));
    let e = announced(&h, || bar(&h, &peg, json!({ "duration": length / 2, "keyframes": "keep" })));
    assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([id_of(&h, &peg)]), &json!(["skew"])));
    let e = events(&h, || bar(&h, &peg, json!({ "start": 3 })));
    assert_eq!(named(&e, "anim.changed"), Vec::<Value>::new(), "a moved bar");
    assert_eq!(named(&e, "element.state.changed").len(), 1);
}

#[test]
fn an_effects_bar_that_scales_or_crops_its_keys_names_their_curves() {
    let h = fixture();
    let b = blur(&h);
    for (f, r) in [(1, 0), (11, 10), (21, 20)] {
        ok(&h, "fx.keyframe.add", json!({ "effectId": b, "frame": f, "values": { "radius": r } }));
    }
    let both = json!(["angle", "radius"]);
    let call = json!({ "effectId": b, "duration": 41 });
    let e = announced(&h, || drop(ok(&h, "fx.timing.set", call)));
    assert_eq!((&e["nodeIds"], &e["channels"]), (&json!([b]), &both), "scaled");
    let call = json!({ "effectId": b, "duration": 12, "scaleKeys": false, "confirm": true });
    let e = announced(&h, || drop(ok(&h, "fx.timing.set", call)));
    let got = e["channels"].as_array().unwrap();
    assert!(got.contains(&json!("angle")) && got.contains(&json!("radius")), "cropped: {e}");
}

#[test]
fn pasted_properties_name_the_constants_they_set() {
    let h = fixture();
    let item = json!({ "transform": get(&h, BOB)["transform"] });
    let mut item = item;
    item["transform"]["rotation"] = json!(33);
    let clip = json!({ "content": { "kind": "elementProperties", "itemCount": 1, "items": [item] } });
    ok(&h, "edit.clipboard.set", clip);
    let call = json!({ "context": "staging", "destination": { "objectIds": [BOB, BACKGROUND] } });
    let e = announced(&h, || drop(ok(&h, "edit.paste", call)));
    assert_eq!(e["nodeIds"], json!([id_of(&h, BOB), id_of(&h, BACKGROUND)]));
    assert_eq!(e["channels"], json!(["transform"]));
    assert_eq!(get(&h, BOB)["transform"]["rotation"], 33.0);
}

#[test]
fn a_restored_checkpoint_names_the_curves_and_constants_it_gave_back() {
    let h = fixture();
    ok(&h, "checkpoint.create", json!({ "name": "g40" }));
    let call = json!({ "nodeIds": [el("Bob-P")], "frame": 12, "rotation": 45 });
    ok(&h, "anim.transform.set", call);
    ok(&h, "anim.transform.set", json!({ "nodeIds": [BOB], "target": "static", "rotation": 12 }));
    set(&h, &el("Soft"), 1, json!({ "angle": 80 }));
    let e = announced(&h, || drop(ok(&h, "checkpoint.restore", json!({ "name": "g40" }))));
    let has = |list: &str, v: &str| e[list].as_array().unwrap().contains(&json!(v));
    for id in [el("Bob-P"), BOB.to_owned(), el("Soft")] {
        assert!(has("nodeIds", &id_of(&h, &id)), "{id}: {e}");
    }
    for c in ["rotation", "transform"] {
        assert!(has("channels", c), "{c}: {e}");
    }
    assert_eq!(e["nodeIds"].as_array().unwrap().len(), 3, "only what changed: {e}");
}

/// A batch is one step and one event: the union of its nodes and channels, and the span of its frames.
#[test]
fn a_batch_names_the_union() {
    let h = fixture();
    let (a, b) = (key_ref(&h, &el("Bob-P"), "skew", 1), key_ref(&h, BOB, "velocity", 0));
    let e = announced(&h, || {
        let r = batch(
            &h,
            json!({ "label": "Both", "atomic": true, "steps": [
                { "id": "doc.object.patch", "params": { "targets": [a], "props": { "value": 2 } } },
                { "id": "doc.object.patch", "params": { "targets": [b], "props": { "value": 0.75 } } },
                { "id": "doc.object.patch", "params": { "targets": [el("Soft")], "props": { "params": { "angle": 5 } } } },
            ] }),
        );
        assert!(r.is_ok(), "{r:?}");
    });
    let sorted = |v: &Value| {
        let mut l: Vec<String> = v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_owned()).collect();
        l.sort();
        l
    };
    let mut ids = vec![id_of(&h, &el("Bob-P")), id_of(&h, BOB), id_of(&h, &el("Soft"))];
    ids.sort();
    assert_eq!(sorted(&e["nodeIds"]), ids);
    assert_eq!(sorted(&e["channels"]), ["params", "skew", "velocity"]);
    assert_eq!(e.get("frames"), None, "a constant holds at every frame");
}

/// An element a step makes or takes away is the element events': it has no curve that was and is.
#[test]
fn a_new_or_deleted_element_names_no_curve() {
    let h = fixture();
    let e = events(&h, || drop(ok(&h, "element.duplicate", json!({ "elementIds": [BOB] }))));
    assert_eq!(named(&e, "anim.changed"), Vec::<Value>::new());
    let e = events(&h, || drop(ok(&h, "element.delete", json!({ "elementIds": [el("Soft")] }))));
    assert_eq!(named(&e, "anim.changed"), Vec::<Value>::new());
}

/// Two commands that also write a constant beside their own curve: the event names both.
#[test]
fn a_constant_beside_a_curve_is_named_too() {
    let h = fixture();
    let points = json!([
        { "kind": "key", "frame": 1, "x": -4, "y": 0, "z": 0 },
        { "kind": "key", "frame": 12, "x": 4, "y": 0, "z": 0 }
    ]);
    let call = json!({ "nodeId": BOB, "points": points, "lockDepth": true });
    let names = |e: &Value| e["channels"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_owned()).collect();
    let e: Vec<String> = names(&announced(&h, || drop(ok(&h, "anim.path.set", call))));
    assert!(e.contains(&"position".to_owned()) && e.contains(&"options".to_owned()), "{e:?}");
    let call = json!({ "cameraId": el("Camera"), "position": { "x": 1, "y": 0, "z": 16 }, "fov": 50 });
    let e: Vec<String> = names(&announced(&h, || drop(ok(&h, "anim.camera.set", call))));
    assert!(e.contains(&"transform".to_owned()) && e.contains(&"camera".to_owned()), "{e:?}");
}

/// A shape set on one segment names that segment and no more, whichever command wrote it: the comparison never widens
/// what a command said, and gives a patch the same range.
#[test]
fn a_shape_names_the_segment_it_bends() {
    let h = fixture();
    let peg = el("Bob-P");
    for f in [12, 18, 24] {
        ok(&h, "anim.transform.set", json!({ "nodeIds": [peg], "frame": f, "rotation": f }));
    }
    let key = key_ref(&h, &peg, "rotation", 1);
    patch(&h, key.split('/').next().unwrap(), json!({ "curveType": "spline" }));
    for (props, from, to) in [
        (json!({ "handles": { "right": { "dt": 2, "dv": 9 } } }), 18.0, 24.0),
        (json!({ "handles": { "left": { "dt": -2, "dv": 9 } } }), 12.0, 18.0),
        (json!({ "constantSegment": true }), 18.0, 24.0),
        (json!({ "value": 50 }), 12.0, 24.0),
    ] {
        let e = announced(&h, || patch(&h, &key, props.clone()));
        assert_eq!(e["frames"], json!({ "from": from, "to": to }), "{props}");
        covers(&h, &peg, &e);
    }
}

//! A drag's held value (design note `reviews/M7-design-effects-window.md` §2; ruling G-30 conditions 1 and 2): the
//! Camera view shows what the release commits, every other reader the document, and each cause ends it.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Invocation, InvokeOptions, Origin};

use crate::c33_support::square;
use crate::common::*;
use crate::support::*;

/// The scene answer without the two members a commit moves by itself: the document's revision, and the effect's.
fn picture(h: &ExecutorHandle) -> Value {
    let mut s = scene(h);
    s.as_object_mut().unwrap().remove("documentRev");
    s
}

fn hold(h: &ExecutorHandle, effect: &str, values: &Value) {
    let r = h.fx_preview(json!({ "effectId": effect, "frame": 1, "values": values }));
    assert_eq!(r.unwrap(), json!({ "held": true }), "{values}");
}

/// Two squares under an effect of type `ty`, a clip with its mask.
fn with(ty: &str) -> (ExecutorHandle, String) {
    let h = squares();
    let fx = over(&h, ty, "Fx", &["Low", "Top"], json!({}));
    if ty == "clipping" {
        let c = crate::c33_support::solids(&h, 1);
        square(&h, "Hole", 80.0, &c[0].0);
        mask(&h, &fx, &["Hole"]);
    }
    if ty == "shake" {
        ok(&h, "app.context.set", json!({ "frame": 1 }));
    }
    (h, fx)
}

/// Another value of a parameter than `now`, by its schema.
fn another(schema: &Value, now: &Value) -> Option<Value> {
    if let Some(list) = schema["enum"].as_array() {
        return list.iter().find(|v| *v != now).cloned();
    }
    if let Some(b) = now.as_bool() {
        return Some(json!(!b));
    }
    if now.as_str().is_some_and(|s| s.starts_with('#')) {
        return Some(json!("#3366CCFF"));
    }
    let n = now.as_f64()?;
    let (min, max) = (schema["minimum"].as_f64().unwrap_or(0.0), schema["maximum"].as_f64().unwrap_or(10.0));
    let v = if n + 1.0 <= max {
        n + 1.0
    } else if max - min > 1.0 {
        n - 1.0
    } else {
        (min + max) / 2.0
    };
    Some(if v.fract() == 0.0 { json!(v as i64) } else { json!(v) })
}

#[test]
fn a_held_value_is_the_picture_its_release_commits() {
    let mut seen = Vec::new();
    for ty in ["colourTransform", "clipping", "dropShadow", "blur", "shake"] {
        let (h, _) = with(ty);
        let schema = ok(&h, "fx.types.get", json!({ "effectType": ty }))["paramsSchema"]["properties"].clone();
        for (name, schema) in schema.as_object().unwrap() {
            let (h, fx) = with(ty);
            let now = ok(&h, "fx.params.get", json!({ "effectId": fx }))["values"][name].clone();
            let Some(v) = another(schema, &now) else {
                assert!(now.is_object(), "{ty} {name}: {now} {schema}");
                continue;
            };
            let values = json!({ name: v });
            let (before, rev) = (scene(&h), h.snapshot().unwrap().unwrap().document_rev());
            hold(&h, &fx, &values);
            let held = scene(&h);
            assert_eq!(held["documentRev"], json!(rev), "{ty} {name}");
            assert_eq!(h.snapshot().unwrap().unwrap().document_rev(), rev, "{ty} {name}: nothing is committed");
            let held = picture(&h);
            set(&h, &fx, values);
            assert_eq!(held, picture(&h), "{ty} {name}");
            if held["draws"] != before["draws"] {
                seen.push(format!("{ty}.{name}"));
            }
        }
    }
    // The comparison is of pictures that moved.
    for moved in ["colourTransform.multRed", "colourTransform.flatten", "clipping.inverted", "blur.radius"] {
        assert!(seen.iter().any(|s| s == moved), "{moved}: {seen:?}");
    }
    assert!(seen.iter().filter(|s| s.starts_with("dropShadow")).count() >= 2, "{seen:?}");
}

#[test]
fn a_held_value_on_an_animated_effect_is_its_keyframe() {
    let (h, fx) = with("colourTransform");
    let keys = json!({ "keyframes": [{ "frame": 1, "value": 1 }, { "frame": 12, "value": 0 }] });
    set(&h, &fx, json!({ "multAlpha": keys }));
    ok(&h, "app.context.set", json!({ "frame": 5 }));
    let v = json!({ "multAlpha": 0.9, "multRed": 0.25 });
    h.fx_preview(json!({ "effectId": fx, "frame": 5, "values": v })).unwrap();
    let held = picture(&h);
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": v, "frame": 5 }));
    assert_eq!(held, picture(&h));
}

#[test]
fn a_shadows_dragged_place_is_the_picture_its_release_commits() {
    let (h, fx) = with("dropShadow");
    let before = picture(&h);
    let m =
        json!({ "xAxis": { "x": 1.2, "y": 0.1 }, "yAxis": { "x": 0.5, "y": -0.8 }, "origin": { "x": 0.7, "y": -0.4 } });
    h.fx_preview(json!({ "effectId": fx, "frame": 1, "matrix": m })).unwrap();
    let held = picture(&h);
    assert_ne!(held, before);
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "matrix": m }));
    assert_eq!(held, picture(&h));
}

/// Everything else answers the document, and is the same text with a value held as without.
#[test]
fn no_other_reader_sees_a_held_value() {
    let (h, fx) = with("colourTransform");
    let read = || -> Vec<String> {
        let q = |id: &str, p: Value| {
            let mut v = ok(&h, id, p);
            if let Some(o) = v.as_object_mut() {
                o.retain(|k, _| k != "jobId" && !k.ends_with("Ms"));
            }
            format!("{id} {v}")
        };
        vec![
            q("fx.get", json!({ "effectId": fx })),
            q("fx.params.get", json!({ "effectId": fx, "frame": 1 })),
            q("fx.keyframe.list", json!({ "effectId": fx })),
            q("fx.renderList.get", json!({ "sceneId": INTRO, "frame": 1, "quality": "draft" })),
            q("fx.renderList.get", json!({ "sceneId": INTRO, "frame": 1, "quality": "final" })),
            q("inspect.hitTest", json!({ "space": "view", "view": "cameraView", "point": { "x": 200, "y": 200 } })),
            q("render.frame.run", json!({ "frame": 1, "width": 320 })),
            q("inspect.screenshot", json!({ "target": "cameraView" })),
            q("fx.hitTest.run", json!({ "viewId": "cameraView", "x": 400, "y": 300 })),
            q("inspect.frame.describe", json!({ "sceneId": INTRO, "frame": 1 })),
            q("edit.history.get", json!({})),
            format!("{:?}", h.snapshot().unwrap().unwrap()),
            serde_json::to_string(&h.canvas_scene("topView").unwrap()).unwrap(),
            serde_json::to_string(&h.canvas_scene("drawingView").unwrap()).unwrap(),
        ]
    };
    let before = read();
    let plain = picture(&h);
    hold(&h, &fx, &json!({ "multRed": 0.25, "flatten": true }));
    assert_ne!(picture(&h), plain);
    for (b, a) in before.iter().zip(read()) {
        assert_eq!(*b, a);
    }
    assert_ne!(picture(&h), plain, "the reads left it held");
    // An event would tell an agent of it; and no command takes or gives it.
    assert_eq!(h.fx_preview(Value::Null).unwrap(), json!({ "held": false }));
    assert_eq!(picture(&h), plain);
}

/// A press's value, and whether the view still shows it after `cause`.
fn ends(what: &str, cause: impl FnOnce(&ExecutorHandle, &str)) {
    let (h, fx) = with("colourTransform");
    ok(&h, "app.context.set", json!({ "frame": 1 }));
    set(&h, &fx, json!({ "multGreen": 0.5 }));
    hold(&h, &fx, &json!({ "multRed": 0.25 }));
    let red = |h: &ExecutorHandle| scene(h)["draws"].to_string().contains("0.25");
    assert!(red(&h), "{what}");
    cause(&h, &fx);
    assert!(!red(&h), "{what}");
    // It does not come back with its frame, its scene or its value.
    ok(&h, "app.context.set", json!({ "sceneId": INTRO, "frame": 1 }));
    assert!(!red(&h), "{what}, later");
}

fn agent(h: &ExecutorHandle, command: &str, params: Value) {
    ok(h, command, params);
}

#[test]
fn each_cause_ends_a_held_value() {
    ends("null", |h, _| {
        h.fx_preview(Value::Null).unwrap();
    });
    ends("a change of the effect", |h, fx| {
        agent(h, "fx.params.set", json!({ "effectId": fx, "values": { "multBlue": 0.5 } }))
    });
    ends("a change of its frames", |h, fx| agent(h, "fx.timing.set", json!({ "effectId": fx, "duration": 20 })));
    ends("undo", |h, _| agent(h, "edit.undo", json!({})));
    ends("undo and redo", |h, _| {
        agent(h, "edit.undo", json!({}));
        agent(h, "edit.redo", json!({}));
    });
    ends("another frame", |h, _| agent(h, "app.context.set", json!({ "frame": 2 })));
    ends("its deletion", |h, fx| agent(h, "element.delete", json!({ "elementIds": [fx] })));
    ends("the release", |h, fx| agent(h, "fx.params.set", json!({ "effectId": fx, "values": { "multGreen": 0.5 } })));
    ends("a refused release", |h, fx| {
        let p = json!({ "effectId": fx, "values": { "multRed": 7 } });
        assert!(!h.invoke(Invocation::user("fx.params.set", p)).is_ok());
    });
    ends("a refused value", |h, fx| {
        let e = h.fx_preview(json!({ "effectId": fx, "frame": 1, "values": { "multRed": 7 } })).unwrap_err();
        assert_eq!(e.code, "fx.valueAboveMaximum");
    });
}

/// What changes something else leaves it: the drag goes on while an agent works elsewhere.
#[test]
fn a_held_value_stays_while_something_else_changes() {
    let (h, fx) = with("colourTransform");
    hold(&h, &fx, &json!({ "multRed": 0.25 }));
    place(&h, "Top", 1.0, 0.0, 0.0, 0.0);
    let s = scene(&h);
    assert!(s["draws"].to_string().contains("0.25"));
    assert_eq!(s["documentRev"], json!(h.snapshot().unwrap().unwrap().document_rev()));
    // A dry run changes nothing, so it ends nothing.
    for (command, p) in
        [("edit.undo", json!({})), ("fx.params.set", json!({ "effectId": fx, "values": { "multRed": 1 } }))]
    {
        let options = InvokeOptions { dry_run: true, ..InvokeOptions::default() };
        let env = h.invoke(Invocation { command: command.to_owned(), params: p, origin: Origin::User, options });
        assert!(env.is_ok(), "{env:?}");
        assert!(scene(&h)["draws"].to_string().contains("0.25"), "{command}");
    }
}

#[test]
fn a_preview_request_is_checked() {
    let (h, fx) = with("colourTransform");
    let v = json!({ "multRed": 0.25 });
    let cases: Vec<(Value, &str, &str)> = vec![
        (json!([]), "arg.invalid", ""),
        (json!({ "frame": 1, "values": v }), "arg.invalid", "/effectId"),
        (json!({ "effectId": fx, "values": v }), "arg.invalid", "/frame"),
        (json!({ "effectId": fx, "frame": -1, "values": v }), "arg.invalid", "/frame"),
        (json!({ "effectId": fx, "frame": 4_294_967_296_u64, "values": v }), "arg.invalid", "/frame"),
        (json!({ "effectId": fx, "frame": 1 }), "arg.invalid", "/values"),
        (json!({ "effectId": fx, "frame": 1, "values": v, "matrix": {} }), "arg.invalid", "/values"),
        (json!({ "effectId": fx, "frame": 1, "values": v, "confirm": true }), "arg.invalid", "/confirm"),
        (json!({ "effectId": el("Low"), "frame": 1, "values": v }), "fx.notFound", "/effectId"),
    ];
    for (request, code, pointer) in cases {
        let e = h.fx_preview(request.clone()).unwrap_err();
        assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), (code, Some(pointer)), "{request}");
    }
    let e = h.fx_preview(json!({ "effectId": fx, "frame": 9, "values": v })).unwrap_err();
    assert_eq!((e.code.as_str(), &e.details["reason"]), ("gesture.targetChanged", &json!("frame")));
    let e =
        h.fx_preview(json!({ "effectId": fx, "frame": 1, "matrix": { "origin": { "x": 1, "y": 1 } } })).unwrap_err();
    assert!(!e.code.is_empty());
}

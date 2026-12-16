//! The first stroke on a drawing under effects (design note `reviews/M7-design-effects-window.md` §7.5; ruling G-46 item
//! 2): while the current drawing has nothing to draw, the Camera view's answer keeps its place in the tree, so the ink a
//! tool holds goes through the effects the committed stroke will go through.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::c33_support::{solids, square};
use crate::common::*;
use crate::support::*;

/// Why the current drawing is empty: its cell shows a drawing with nothing in it, or the element has no drawing at the
/// frame and the first stroke makes the cell.
const EMPTY: [&str; 2] = ["a drawing with nothing in it", "no drawing at the frame"];

/// The fixture's square Low and a drawing element `Ink`, the current one, empty as `why` says.
fn blank(why: &str) -> ExecutorHandle {
    let h = squares();
    let id = ok(&h, "element.create", json!({ "type": "drawing", "name": "Ink", "sceneId": INTRO }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    if why == EMPTY[0] {
        ok(&h, "element.drawing.create", json!({ "elementId": id, "name": "first" }));
        let exposed = json!([{ "drawing": "first", "from": 1, "to": 48 }]);
        let column = json!({ "elementId": id, "from": 1, "to": 48, "exposures": exposed });
        ok(&h, "xsheet.exposures.set", json!({ "columns": [column] }));
    }
    ok(&h, "app.context.set", json!({ "elementId": id, "frame": 1 }));
    h
}

/// The scenes of the comparison: what is put over `Ink`, and how often it stands in the tree.
fn scenes() -> Vec<(&'static str, usize, fn(&ExecutorHandle))> {
    vec![
        ("a blur", 1, |h| {
            let fx = over(h, "blur", "Haze", &["Ink"], json!({}));
            set(h, &fx, json!({ "radius": 18 }));
        }),
        ("a blur over more", 1, |h| {
            let fx = over(h, "blur", "Haze", &["Ink", "Low"], json!({}));
            set(h, &fx, json!({ "radius": 18 }));
        }),
        ("a clip", 1, |h| {
            let c = solids(h, 1);
            let fx = over(h, "clipping", "Window", &["Ink"], json!({}));
            square(h, "Hole", 80.0, &c[0].0);
            mask(h, &fx, &["Hole"]);
        }),
        ("a clip with nothing in its mask", 1, |h| {
            over(h, "clipping", "Window", &["Ink"], json!({}));
        }),
        ("a mask", 1, |h| {
            let fx = over(h, "clipping", "Window", &["Low"], json!({}));
            mask(h, &fx, &["Ink"]);
        }),
        ("a colour transform", 1, |h| {
            let fx = over(h, "colourTransform", "Rose", &["Ink"], json!({}));
            set(h, &fx, json!({ "multGreen": 0.25 }));
        }),
        ("a flattened colour transform", 1, |h| {
            let fx = over(h, "colourTransform", "Rose", &["Ink"], json!({}));
            set(h, &fx, json!({ "multAlpha": 0.5, "flatten": true }));
        }),
        ("a shadow", 2, |h| {
            over(h, "dropShadow", "Cast", &["Ink"], json!({}));
        }),
        ("only a shadow", 1, |h| {
            over(h, "dropShadow", "Cast", &["Ink"], json!({ "hideElements": true }));
        }),
        ("a blur over a shadow", 2, |h| {
            over(h, "dropShadow", "Cast", &["Ink", "Low"], json!({}));
            let fx = ok(
                h,
                "fx.create",
                json!({ "type": "blur", "sceneId": INTRO, "name": "Haze",
                "childIds": [el("Cast")], "startFrame": 1, "duration": 48 }),
            )["effectIds"][0]
                .as_str()
                .unwrap()
                .to_owned();
            set(h, &fx, json!({ "radius": 9 }));
        }),
    ]
}

/// The tree with each entry named by its element, and the current drawing's place without its entry.
fn named(s: &Value) -> Value {
    fn walk(v: &mut Value, entries: &Value) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, entries)),
            Value::Object(o) => {
                if let Some(at) = o.remove("entry") {
                    let e = &entries[usize::try_from(at.as_u64().unwrap()).unwrap()];
                    if e["role"] == "current" {
                        o.insert("current".to_owned(), json!(true));
                    } else {
                        o.insert("element".to_owned(), e["elementId"].clone());
                    }
                }
                o.values_mut().for_each(|x| walk(x, entries));
            }
            _ => {}
        }
    }
    let mut draws = s["draws"].clone();
    walk(&mut draws, &s["entries"]);
    draws
}

fn count(v: &Value, key: &str) -> usize {
    match v {
        Value::Array(a) => a.iter().map(|x| count(x, key)).sum(),
        Value::Object(o) => usize::from(o.contains_key(key)) + o.values().map(|x| count(x, key)).sum::<usize>(),
        _ => 0,
    }
}

/// A rectangle drawn in the Camera view around the middle, as a person draws it.
fn draw(h: &ExecutorHandle) {
    ok(h, "tool.active.set", json!({ "toolId": "rectangle" }));
    let m = ok(h, "draw.viewMapping.get", json!({ "view": "cameraView" }))["drawingToView"].clone();
    let at = |d: f64| (m[4].as_f64().unwrap() + d, m[5].as_f64().unwrap() + d);
    let ev: Vec<Value> = [("down", -20.0), ("move", 5.0), ("up", 30.0)]
        .iter()
        .map(|(t, d)| json!({ "type": t, "x": at(*d).0, "y": at(*d).1, "modifiers": [] }))
        .collect();
    let env = h.pointer(Origin::User, json!({ "view": "cameraView", "events": ev }));
    assert!(env.is_ok(), "{env:?}");
    let commands = env.result.unwrap()["commands"].clone();
    assert_eq!(commands[0]["commandId"], "draw.rectangle.add", "{commands}");
}

#[test]
fn an_empty_current_drawing_stands_where_its_first_stroke_will() {
    for why in EMPTY {
        for (what, places, put) in scenes() {
            let h = blank(why);
            put(&h);
            ok(&h, "app.context.set", json!({ "elementId": el("Ink"), "frame": 1 }));
            let empty = scene(&h);
            assert_eq!(count(&empty["draws"], "current"), places, "{what}, {why}: {}", empty["draws"]);
            // It is no entry: there is nothing to load or draw.
            let roles = || empty["entries"].as_array().unwrap().iter().map(|e| &e["role"]);
            assert!(roles().all(|r| r != "current"), "{what}, {why}");
            draw(&h);
            let drawn = scene(&h);
            assert_eq!(count(&drawn["draws"], "current"), 0, "{what}, {why}: it has something to draw now");
            assert_eq!(named(&empty), named(&drawn), "{what}, {why}");
        }
    }
}

/// Only the current drawing keeps a place, only under an effect, and only while it is empty.
#[test]
fn nothing_else_keeps_a_place() {
    for why in EMPTY {
        let h = blank(why);
        assert!(scene(&h).get("draws").is_none_or(Value::is_null), "{why}: no effect acts");
        let fx = over(&h, "blur", "Haze", &["Ink"], json!({}));
        set(&h, &fx, json!({ "radius": 18 }));
        assert_eq!(count(&scene(&h)["draws"], "current"), 0, "{why}: the effect itself is the current one");
        ok(&h, "app.context.set", json!({ "elementId": el("Ink") }));
        assert_eq!(count(&scene(&h)["draws"], "current"), 1, "{why}");
        ok(&h, "app.context.set", json!({ "elementId": el("Low") }));
        assert_eq!(count(&scene(&h)["draws"], "current"), 0, "{why}: another element is the current one");
        ok(&h, "app.context.set", json!({ "elementId": el("Ink") }));
        ok(&h, "element.visibility.set", json!({ "elementIds": [el("Ink")], "scope": "scene", "visible": false }));
        assert_eq!(count(&scene(&h)["draws"], "current"), 0, "{why}: a hidden one is not drawn on");
    }
}

/// The final picture has nothing of it: the same pixels with another current element.
#[test]
fn no_picture_changes_for_a_kept_place() {
    for (what, _, put) in scenes() {
        let h = blank(EMPTY[0]);
        put(&h);
        let render = |h: &ExecutorHandle| {
            let mut r = ok(h, "render.frame.run", json!({ "frame": 1, "width": 96 }));
            r.as_object_mut().unwrap().remove("renderMs");
            r
        };
        ok(&h, "app.context.set", json!({ "elementId": el("Ink"), "frame": 1 }));
        scene(&h);
        let one = render(&h);
        ok(&h, "app.context.set", json!({ "elementId": el("Low") }));
        scene(&h);
        assert_eq!(one, render(&h), "{what}");
    }
}

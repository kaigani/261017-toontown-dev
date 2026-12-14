//! The click's selection and the overlay (one state, one answer), the gesture rule, one step, the locked drawing, the
//! bounds and the preview against the release (design note §3, §5, §6).

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::common::*;
use crate::support::*;

/// The view point of unit point `(u, v)` of an object's mapping.
fn handle(h: &ExecutorHandle, object: &str, u: f64, v: f64) -> (f64, f64) {
    let (x, y) = unit(&matrix(h, object), u, v);
    view(x, y)
}

fn click(h: &ExecutorHandle, at: (f64, f64)) -> Vec<Value> {
    let env = headless(h, &[at, at], &[]);
    assert!(env.is_ok(), "{env:?}");
    commands(&env)
}

fn selected_ids(h: &ExecutorHandle) -> Value {
    ok(h, "draw.selection.get", json!({}))["selectedIds"].clone()
}

/// The index of the layer holding zone `zone` in the current drawing's node list (later is in front).
fn layer_index(h: &ExecutorHandle, zone: &str) -> usize {
    let d = ok(h, "draw.drawing.get", json!({}));
    d["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .position(|n| n["zones"].as_array().is_some_and(|z| z.iter().any(|z| z["id"] == zone)))
        .unwrap()
}

#[test]
fn a_click_selects_the_front_most_mapped_object_and_the_overlay_agrees() {
    let (h, z) = painted();
    ok(&h, "tool.active.set", json!({ "toolId": "editTexture" }));
    assert_eq!(overlay(&h), Value::Null, "nothing selected: no manipulator");
    let drawing_id = ok(&h, "draw.drawing.get", json!({}))["drawingId"].clone();
    // A click inside the linear gradient's zone selects it; the overlay names it with its stored matrix.
    let c = click(&h, view(350.0, 330.0));
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0]["commandId"], "draw.selection.set");
    assert_eq!(c[0]["params"], json!({ "drawingId": drawing_id, "by": "ids", "ids": [z.linear] }));
    assert_eq!(selected_ids(&h), json!([z.linear]));
    let o = overlay(&h);
    assert_eq!(o["objectId"], json!(z.linear), "{o}");
    assert_eq!(o["drawingId"], drawing_id, "{o}");
    assert_eq!(o["kind"], "linearGradient");
    assert_eq!(o["matrix"], json!(matrix(&h, &z.linear)));
    assert_eq!(o["locked"], false);
    // The radial and the texture zones.
    click(&h, view(550.0, 330.0));
    assert_eq!((selected_ids(&h), overlay(&h)["kind"].clone()), (json!([z.radial]), json!("radialGradient")));
    click(&h, view(750.0, 330.0));
    assert_eq!((selected_ids(&h), overlay(&h)["kind"].clone()), (json!([z.texture]), json!("texture")));
    // A solid zone and empty space select nothing: the manipulator goes.
    for at in [view(150.0, 330.0), view(-600.0, -400.0)] {
        let c = click(&h, at);
        assert_eq!(c[0]["params"]["ids"], json!([]), "{at:?}");
        assert_eq!(selected_ids(&h), json!([]));
        assert_eq!(overlay(&h), Value::Null);
    }
    // An agent's selection moves the manipulator (one state, one answer): the front-most mapped object of it.
    ok(&h, "draw.selection.set", json!({ "by": "ids", "ids": [z.solid, z.linear, z.radial] }));
    let front = if layer_index(&h, &z.radial) > layer_index(&h, &z.linear) { &z.radial } else { &z.linear };
    assert_eq!(overlay(&h)["objectId"], json!(front));
    ok(&h, "draw.selection.set", json!({ "by": "ids", "ids": [z.solid] }));
    assert_eq!(overlay(&h), Value::Null, "a solid selection has no manipulator");
    // An agent's mapping moves the handles at the next answer.
    ok(&h, "draw.selection.set", json!({ "by": "ids", "ids": [z.linear] }));
    ok(&h, "colour.fillMapping.set", json!({ "objectIds": [z.linear], "mapping": { "matrix": [10, 0, 0, 10, 0, 0] } }));
    assert_eq!(overlay(&h)["matrix"], json!([10.0, 0.0, 0.0, 10.0, 0.0, 0.0]));
    // Only while the tool is active.
    ok(&h, "tool.active.set", json!({ "toolId": "select" }));
    assert_eq!(overlay(&h), Value::Null);
    // A selection is no undo step.
    let before = history(&h);
    ok(&h, "tool.active.set", json!({ "toolId": "editTexture" }));
    click(&h, view(750.0, 330.0));
    assert_eq!(history(&h), before);
}

#[test]
fn a_changed_target_refuses_the_release_and_sends_nothing() {
    type Change = fn(&ExecutorHandle, &Zones);
    let cases: [(&str, Change); 3] = [
        ("recoloured solid", |h, z| {
            ok(h, "colour.paint.apply", json!({ "objectIds": [z.linear], "colourId": colour(h, "Skin") }));
        }),
        ("remapped by an agent", |h, z| {
            ok(
                h,
                "colour.fillMapping.set",
                json!({ "objectIds": [z.linear], "mapping": { "matrix": [50, 0, 0, 50, 0, 0] } }),
            );
        }),
        ("recoloured with another gradient", |h, z| {
            ok(h, "colour.paint.apply", json!({ "objectIds": [z.linear], "colourId": colour(h, "Glow") }));
        }),
    ];
    for (what, change) in cases {
        let (h, z) = selected(|z| z.linear.clone());
        let end = handle(&h, &z.linear, 1.0, 0.5);
        let points = line(end, (end.0 + 40.0, end.1));
        let rec = h.fill_press(json!({ "view": "drawingView", "x": end.0, "y": end.1 })).unwrap();
        assert_eq!(rec["handle"], json!({ "handle": "end" }), "{what}");
        change(&h, &z);
        let (doc, steps) = (canonical(&h), history(&h));
        // The preview refuses as the release would.
        let e = h.fill_preview(json!({ "grabId": rec["grabId"], "x": end.0 + 20.0, "y": end.1 })).unwrap_err();
        assert_eq!(e.code, "gesture.targetChanged", "{what}: the preview");
        let env = h.pointer_in_window_grab(
            Origin::User,
            json!({ "view": "drawingView", "events": events(&points, &[]) }),
            rec["grabId"].as_u64(),
        );
        let e = env.error.as_ref().unwrap_or_else(|| panic!("{what}: refused: {env:?}"));
        assert_eq!(e.code, "gesture.targetChanged", "{what}");
        assert_eq!(e.details["reason"], "captureLost", "{what}");
        assert_eq!((canonical(&h), history(&h)), (doc, steps), "{what}: nothing sent");
    }
    // A grab that is not known (dropped, or never made) is refused, never taken as a fresh press.
    let (h, z) = selected(|z| z.linear.clone());
    let end = handle(&h, &z.linear, 1.0, 0.5);
    let rec = h.fill_press(json!({ "view": "drawingView", "x": end.0, "y": end.1 })).unwrap();
    let id = rec["grabId"].as_u64().unwrap();
    h.scene_abort(id).unwrap();
    for grab in [id, 9_999] {
        let env = h.pointer_in_window_grab(
            Origin::User,
            json!({ "view": "drawingView", "events": events(&line(end, (end.0 + 40.0, end.1)), &[]) }),
            Some(grab),
        );
        let e = env.error.unwrap();
        assert_eq!((e.code.as_str(), &e.details["reason"]), ("gesture.targetChanged", &json!("unknownGrab")));
    }
    // A press record serves one gesture.
    let rec = h.fill_press(json!({ "view": "drawingView", "x": end.0, "y": end.1 })).unwrap();
    let pts = line(end, (end.0 + 40.0, end.1));
    let go = |h: &ExecutorHandle| {
        h.pointer_in_window_grab(
            Origin::User,
            json!({ "view": "drawingView", "events": events(&pts, &[]) }),
            rec["grabId"].as_u64(),
        )
    };
    assert!(go(&h).is_ok());
    assert_eq!(go(&h).error.unwrap().details["reason"], "unknownGrab");
    // Only the eight newest presses are kept.
    let first = h.fill_press(json!({ "view": "drawingView", "x": end.0, "y": end.1 })).unwrap()["grabId"].clone();
    for _ in 0..8 {
        h.fill_press(json!({ "view": "drawingView", "x": end.0, "y": end.1 })).unwrap();
    }
    assert_eq!(
        h.fill_preview(json!({ "grabId": first, "x": end.0, "y": end.1 })).unwrap_err().code,
        "gesture.targetChanged"
    );
}

#[test]
fn a_drag_is_one_step_and_a_drag_back_sends_nothing() {
    let (h, z) = selected(|z| z.radial.clone());
    let m = matrix(&h, &z.radial);
    let r = handle(&h, &z.radial, 1.0, 0.5);
    // Away and back: a drag (it crossed the click distance) that ends where it began sends nothing.
    let (doc, steps) = (canonical(&h), history(&h));
    let env = headless(&h, &[r, (r.0 + 30.0, r.1), (r.0 + 30.0, r.1 + 30.0), r], &[]);
    assert!(env.is_ok(), "{env:?}");
    assert_eq!(commands(&env), Vec::<Value>::new());
    assert_eq!((canonical(&h), history(&h)), (doc.clone(), steps));
    // Many moves, one step.
    let path: Vec<(f64, f64)> = (0..=20).map(|i| (r.0 + f64::from(i) * 2.0, r.1 - f64::from(i))).collect();
    let env = window(&h, &path, &[]);
    assert!(env.is_ok(), "{env:?}");
    assert_eq!(history(&h).1, steps.1 + 1);
    let label = ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().last().unwrap()["label"].clone();
    assert_eq!(label, "Edit Fill Mapping");
    let after = matrix(&h, &z.radial);
    assert_ne!(after, m);
    ok(&h, "edit.undo", json!({}));
    // Undo makes a new revision: the content is the one before the drag.
    let revless = |d: Vec<String>| -> Vec<String> {
        d.into_iter().map(|e| e.lines().filter(|l| !l.trim_start().starts_with("\"rev\":")).collect()).collect()
    };
    assert_eq!((matrix(&h, &z.radial), revless(canonical(&h))), (m, revless(doc)));
    ok(&h, "edit.redo", json!({}));
    assert_eq!(matrix(&h, &z.radial), after);
}

#[test]
fn a_drag_off_the_handles_sends_nothing() {
    let (h, z) = selected(|z| z.linear.clone());
    let (doc, steps) = (canonical(&h), history(&h));
    for from in [view(-600.0, -400.0), view(350.0, 380.0)] {
        let env = headless(&h, &line(from, (from.0 + 40.0, from.1 + 10.0)), &[]);
        assert!(env.is_ok(), "{env:?}");
        assert_eq!(commands(&env), Vec::<Value>::new(), "{from:?}");
    }
    // Nothing selected: a drag from where a handle was does nothing either.
    let end = handle(&h, &z.linear, 1.0, 0.5);
    ok(&h, "draw.selection.set", json!({ "by": "none" }));
    let env = headless(&h, &line(end, (end.0 + 40.0, end.1)), &[]);
    assert_eq!(commands(&env), Vec::<Value>::new());
    assert_eq!((canonical(&h), history(&h)), (doc, steps));
}

#[test]
fn a_locked_drawing_refuses_a_handle_drag_and_still_selects() {
    let (h, z) = selected(|z| z.texture.clone());
    ok(&h, "element.drawingLock.set", json!({ "locked": true }));
    assert_eq!(overlay(&h)["locked"], true, "the manipulator is drawn locked");
    let (doc, steps) = (canonical(&h), history(&h));
    let corner = handle(&h, &z.texture, 1.0, 1.0);
    for env in [
        headless(&h, &line(corner, (corner.0 + 30.0, corner.1)), &[]),
        window(&h, &line(corner, (corner.0 + 30.0, corner.1)), &[]),
    ] {
        let e = env.error.unwrap();
        assert_eq!(
            (e.code.as_str(), &e.details["gestureCommandId"]),
            ("drawing.locked", &json!("colour.fillMapping.set"))
        );
    }
    assert_eq!((canonical(&h), history(&h)), (doc, steps));
    // A click selects (a selection is no edit; D-69).
    click(&h, view(350.0, 330.0));
    assert_eq!(selected_ids(&h), json!([z.linear]));
}

#[test]
fn coordinates_are_bounded_at_the_press_the_preview_and_the_release() {
    let max = tt_executor::gesture::MAX_COORD;
    let (h, z) = selected(|z| z.linear.clone());
    let end = handle(&h, &z.linear, 1.0, 0.5);
    // At the bound: accepted, a finite matrix.
    let env = headless(&h, &[end, (max, end.1)], &[]);
    assert!(env.is_ok(), "{env:?}");
    assert!(matrix(&h, &z.linear).iter().all(|v| v.is_finite()));
    // One past it: refused at validation, nothing changed.
    let doc = canonical(&h);
    let end = handle(&h, &z.linear, 1.0, 0.5);
    let env = headless(&h, &[end, (max + 1.0, end.1)], &[]);
    assert_eq!(env.error.unwrap().code, "arg.invalid");
    assert_eq!(canonical(&h), doc);
    let e = h.fill_press(json!({ "view": "drawingView", "x": max + 1.0, "y": 0 })).unwrap_err();
    assert_eq!(e.code, "arg.invalid");
    assert!(h.fill_press(json!({ "view": "drawingView", "x": max, "y": 0 })).is_ok());
    let rec = h.fill_press(json!({ "view": "drawingView", "x": end.0, "y": end.1 })).unwrap();
    let e = h.fill_preview(json!({ "grabId": rec["grabId"], "x": max + 1.0, "y": end.1 })).unwrap_err();
    assert_eq!(e.code, "arg.invalid");
    assert!(h.fill_preview(json!({ "grabId": rec["grabId"], "x": max, "y": end.1 })).is_ok());
    // A malformed press or preview names what is wrong; a Top view has no drawing plane.
    for bad in [
        json!({ "x": 1, "y": 1 }),
        json!({ "view": "drawingView", "y": 1 }),
        json!({ "view": "drawingView", "x": 1, "y": 1, "modifiers": ["hyper"] }),
    ] {
        assert_eq!(h.fill_press(bad.clone()).unwrap_err().code, "arg.invalid", "{bad}");
    }
    assert_eq!(h.fill_preview(json!({ "x": 1, "y": 1 })).unwrap_err().code, "arg.invalid");
    assert!(h.fill_press(json!({ "view": "nowhere", "x": 1, "y": 1 })).is_err());
}

#[test]
fn the_preview_is_the_releases_dry_run() {
    let (h, z) = selected(|z| z.radial.clone());
    let m = matrix(&h, &z.radial);
    let r = handle(&h, &z.radial, 1.0, 0.5);
    let mid = (r.0 + 17.0, r.1 - 23.0);
    let rec = h.fill_press(json!({ "view": "drawingView", "x": r.0, "y": r.1 })).unwrap();
    let rev0 = rev(&h);
    let p = h
        .fill_preview(json!({ "grabId": rec["grabId"], "x": mid.0, "y": mid.1, "samples": [[r.0 + 5.0, r.1 - 5.0]] }))
        .unwrap();
    assert_eq!(p["commandId"], "colour.fillMapping.set", "{p}");
    assert_eq!(rev(&h), rev0, "a preview commits nothing");
    assert_eq!(matrix(&h, &z.radial), m);
    // Within the click distance: what a click would send changes no mapping; the matrix shown is the stored one.
    let still = h.fill_preview(json!({ "grabId": rec["grabId"], "x": r.0 + 1.0, "y": r.1 })).unwrap();
    assert_eq!(still, json!({ "commandId": null, "matrix": m }));
    // The release at the previewed point commits the previewed matrix.
    let env = h.pointer_in_window_grab(
        Origin::User,
        json!({ "view": "drawingView", "events": events(&[r, (r.0 + 5.0, r.1 - 5.0), mid], &[]) }),
        rec["grabId"].as_u64(),
    );
    assert!(env.is_ok(), "{env:?}");
    assert_eq!(json!(matrix(&h, &z.radial)), p["matrix"]);
}

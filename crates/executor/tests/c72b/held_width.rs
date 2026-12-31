//! The map of a held line (ruling G-52 item 1): the Camera view draws the ink a tool holds through `draw.viewMapping.get`,
//! its points and its width alike, and the committed line through its entry's matrix and the camera. The two are one map,
//! for an empty drawing and for one with ink, under each effect and none, at three depths, under a peg scaled unevenly.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::common::*;
use crate::support::*;

fn six(v: &Value) -> [f64; 6] {
    let a: Vec<f64> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    a.try_into().unwrap()
}

/// `a`, then `b`.
fn then(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn held(h: &ExecutorHandle) -> [f64; 6] {
    six(&ok(h, "draw.viewMapping.get", json!({ "view": "cameraView" }))["drawingToView"])
}

/// The map its ink is drawn through, from the view's answer.
fn released(h: &ExecutorHandle) -> [f64; 6] {
    let s = scene(h);
    let of = s["entries"].as_array().unwrap().iter().find(|e| e["role"] == "current").unwrap();
    then(six(&of["matrix"]), six(&s["camera"]["cameraToView"]))
}

fn near(a: [f64; 6], b: [f64; 6], what: &str) {
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() <= 1e-3 * (1.0 + y.abs()), "{what}: {a:?} against {b:?}");
    }
}

fn draw(h: &ExecutorHandle) {
    let m = held(h);
    let ev: Vec<Value> = [("down", -20.0), ("move", 5.0), ("up", 30.0)]
        .iter()
        .map(|(t, d)| json!({ "type": t, "x": m[4] + d, "y": m[5] + d, "modifiers": [] }))
        .collect();
    let env = h.pointer(Origin::User, json!({ "view": "cameraView", "events": ev }));
    assert!(env.is_ok(), "{env:?}");
    assert_eq!(env.result.unwrap()["commands"][0]["commandId"], "draw.rectangle.add");
}

#[test]
fn a_held_line_has_the_map_of_the_released_one() {
    let effects: [(&str, Value); 7] = [
        ("", json!({})),
        ("shake", json!({ "amplitude": 0 })),
        ("shake", json!({ "amplitude": 0.5 })),
        ("blur", json!({ "radius": 18 })),
        ("clipping", json!({})),
        ("colourTransform", json!({ "multRed": 0.5 })),
        ("dropShadow", json!({})),
    ];
    let mut scales = Vec::new();
    for (ty, params) in &effects {
        for depth in [-6.0, 0.0, 3.0] {
            let what = format!("{ty} {params} at depth {depth}");
            let h = squares();
            let made = ok(&h, "element.create", json!({ "type": "drawing", "name": "Ink", "sceneId": INTRO }));
            ok(
                &h,
                "element.drawing.create",
                json!({ "elementId": made["elementIds"][0], "name": "first", "exposeFrom": 1, "exposeTo": 48 }),
            );
            place(&h, "Ink", 0.4, -0.3, depth, 12.0);
            lift(&h, "Ink", "Pull");
            let uneven = json!({ "nodeIds": [el("Pull")], "target": "static", "scale": { "x": 1.6, "y": 0.6 } });
            ok(&h, "anim.transform.set", uneven);
            if !ty.is_empty() {
                over(&h, ty, "Effect", &["Pull"], params.clone());
            }
            ok(&h, "app.context.set", json!({ "elementId": el("Ink"), "frame": 4 }));
            ok(&h, "tool.active.set", json!({ "toolId": "rectangle" }));
            let first = held(&h);
            draw(&h);
            near(first, released(&h), &format!("{what}, empty"));
            // And on the ink that is there now.
            let second = held(&h);
            near(second, first, &format!("{what}, after the first"));
            draw(&h);
            near(second, released(&h), &format!("{what}, with ink"));
            let side = |x: f64, y: f64| x.hypot(y);
            let (wide, high) = (side(first[0], first[1]), side(first[2], first[3]));
            assert!(wide > 1.5 * high, "{what}: the peg's scale is uneven: {wide} and {high}");
            scales.push((wide * high).sqrt());
        }
    }
    // The depth is in it: the three differ by as much as the finding's 0.82 and more.
    assert!(scales[0] < 0.8 * scales[1] && scales[1] < 0.87 * scales[2], "{scales:?}");
}

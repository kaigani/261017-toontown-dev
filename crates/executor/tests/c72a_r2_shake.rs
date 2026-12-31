#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod c13_support;
mod c33_support;
mod common;
use c33_support::{Img, clear, render, square};
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
const SCENE: &str = "scene:\"Intro\"";
fn effect(h: &ExecutorHandle, ty: &str, children: Value, p: Value) -> String {
    ok(h, "fx.create", json!({"type":ty,"childIds":children,"startFrame":1,"duration":40,"params":p}))["effectIds"][0]
        .as_str()
        .unwrap()
        .into()
}
fn scene() -> (ExecutorHandle, String, String) {
    let h = fixture();
    clear(&h);
    let c = ok(&h, "colour.swatch.create", json!({"kind":"solid","value":{"rgba":"#FF0000FF"}}))["colourId"]
        .as_str()
        .unwrap()
        .to_owned();
    let art = square(&h, "Chip", 50.0, &c);
    let cam = ok(&h, "anim.camera.current.get", json!({}))["cameraId"].as_str().unwrap().to_owned();
    (h, art, cam)
}
fn peg(h: &ExecutorHandle, cam: &str) -> String {
    let p =
        ok(h, "element.create", json!({"type":"peg","name":"Tripod"}))["elementIds"][0].as_str().unwrap().to_owned();
    ok(h, "element.parent.set", json!({"elementIds":[cam],"parentId":p}));
    p
}
fn shake(h: &ExecutorHandle, children: Value, axis: &str, a: f64) -> String {
    effect(h, "shake", children, json!({"axis":axis,"amplitude":a,"waveTime":8,"decayHalfLifeFrames":6}))
}
fn shot(h: &ExecutorHandle, f: i64, quality: &str) -> Img {
    render(h, json!({"sceneId":SCENE,"frame":f,"width":480,"height":270,"background":"transparent","quality":quality}))
}
fn bounds(i: &Img) -> [f64; 3] {
    let (mut lo, mut hi, mut top, mut bottom) = (i.w, 0, i.h, 0);
    for y in 0..i.h {
        for x in 0..i.w {
            if i.at(x, y)[3] > 127 {
                lo = lo.min(x);
                hi = hi.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    assert!(lo <= hi);
    [(f64::from(lo + hi) + 1.0) / 2.0, (f64::from(top + bottom) + 1.0) / 2.0, f64::from(hi - lo + 1)]
}
fn d(f: i64, axis: usize, a: f64) -> f64 {
    let t = (f - 1) as f64;
    a * 2_f64.powf(-t / 6.0)
        * (std::f64::consts::TAU * t / 8.0 + [0.0, std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_4][axis])
            .sin()
}
fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() <= t, "{a} vs {b}");
}
fn convert(h: &ExecutorHandle, id: &str, f: i64, from: &str, to: &str, p: Value) -> Value {
    ok(h, "inspect.coordinates.convert", json!({"elementId":id,"frame":f,"from":from,"to":to,"points":[p]}))["points"]
        [0]
    .clone()
}

#[test]
fn case10_camera_axes_four_frames_and_case13_queries() {
    for (axis, n) in [("x", 0), ("y", 1), ("z", 2)] {
        let (h, art, cam) = scene();
        let p = peg(&h, &cam);
        let before = ok(&h, "anim.camera.get", json!({"frame":3}));
        let path = ok(&h, "anim.function.get", json!({"nodeId":cam,"channel":"position.x"}));
        shake(&h, json!([p]), axis, 2.0);
        assert_eq!(ok(&h, "anim.camera.get", json!({"frame":3})), before);
        assert_eq!(ok(&h, "anim.function.get", json!({"nodeId":cam,"channel":"position.x"})), path);
        for f in [1, 2, 3, 5] {
            let dis = d(f, n, 2.0);
            let b = bounds(&shot(&h, f, "final"));
            let scale = if n == 2 { 16.0 / (16.0 + dis) } else { 1.0 };
            let (cx, cy) =
                (240.0 - if n == 0 { 40.0 * dis } else { 0.0 }, 135.0 + if n == 1 { 40.0 * dis } else { 0.0 });
            near(b[0], cx, 0.6);
            near(b[1], cy, 0.6);
            near(b[2], 40.0 * scale, 2.1);
            let px = convert(&h, &art, f, "drawing", "image", json!({"x":0,"y":0}));
            near(px["x"].as_f64().unwrap(), cx * 4.0, 0.001);
            near(px["y"].as_f64().unwrap(), cy * 4.0, 0.001);
            let back = convert(&h, &art, f, "image", "drawing", px);
            near(back["x"].as_f64().unwrap(), 0.0, 0.001);
            near(back["y"].as_f64().unwrap(), 0.0, 0.001);
            for (ox, oy, hit) in [(0.0, 0.0, true), (0.2, 0.2, true), (1.0, 0.0, false), (0.0, 1.0, false)] {
                let r = ok(
                    &h,
                    "inspect.hitTest",
                    json!({"sceneId":SCENE,"frame":f,"space":"image","point":{"x":4.0*(cx+40.0*ox),"y":4.0*(cy+40.0*oy)}}),
                );
                assert_eq!(!r["hits"].as_array().unwrap().is_empty(), hit, "{axis} {f} {r}");
            }
            let list = ok(&h, "fx.renderList.get", json!({"sceneId":SCENE,"frame":f}));
            let row = list["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["elementId"] == art && r["drawingId"].is_string())
                .unwrap();
            near(row["worldMatrix"][3].as_f64().unwrap(), 0.0, 0.0);
        }
    }
}

#[test]
fn case11_shared_and_independent_shakes() {
    for axis in ["x", "y"] {
        let (h, art, cam) = scene();
        let p = peg(&h, &cam);
        let baseline = shot(&h, 3, "final").rgba;
        let common = shake(&h, json!([p, art]), axis, 2.0);
        for f in [1, 2, 3, 5] {
            assert!(shot(&h, f, "final").rgba == baseline);
        }
        let inner = shake(&h, json!([art]), axis, 1.0);
        ok(&h, "element.parent.set", json!({"elementIds":[inner],"parentId":common}));
        for f in [1, 2, 3, 5] {
            let b = bounds(&shot(&h, f, "final"));
            let n = usize::from(axis == "y");
            near(b[0], 240.0 + if n == 0 { 40.0 * d(f, n, 1.0) } else { 0.0 }, 0.6);
            near(b[1], 135.0 - if n == 1 { 40.0 * d(f, n, 1.0) } else { 0.0 }, 0.6);
        }
    }
}

#[test]
fn case12_nested_spans_and_rotation() {
    for rotated_above in [false, true] {
        let (h, _, cam) = scene();
        let p = peg(&h, &cam);
        let inner = shake(&h, json!([p]), "y", 1.0);
        if rotated_above {
            let top = ok(&h, "element.create", json!({"type":"peg","name":"Rotator"}))["elementIds"][0].clone();
            ok(&h, "element.parent.set", json!({"elementIds":[inner],"parentId":top}));
            ok(&h, "anim.transform.set", json!({"nodeIds":[top],"target":"static","rotation":90}));
        } else {
            ok(&h, "anim.transform.set", json!({"nodeIds":[p],"target":"static","rotation":90}));
        }
        let outer = shake(
            &h,
            json!([if rotated_above {
                ok(&h, "element.get", json!({"elementId":inner}))["parentId"].clone()
            } else {
                json!(inner)
            }]),
            "y",
            1.0,
        );
        for f in [1, 2, 3, 5] {
            let a = d(f, 1, 1.0);
            let b = bounds(&shot(&h, f, "final"));
            // Camera roll is 90 degrees: scene +y maps to image +x; a rotated inner Shake contributes scene -x.
            near(b[0], 240.0 - 40.0 * (a + if rotated_above { 0.0 } else { a }), 0.6);
            near(b[1], 135.0 + if rotated_above { 40.0 * a } else { 0.0 }, 0.6);
        }
        ok(&h, "fx.timing.set", json!({"effectId":outer,"startFrame":10}));
        let b = bounds(&shot(&h, 3, "final"));
        let a = d(3, 1, 1.0);
        near(b[0], 240.0 - if rotated_above { 0.0 } else { 40.0 * a }, 0.6);
    }
}

#[test]
fn case13_shadow_matrix_and_case14_switch() {
    let (h, art, cam) = scene();
    let p = peg(&h, &cam);
    let shadow = effect(
        &h,
        "dropShadow",
        json!([art]),
        json!({"transform":{"xAxis":{"x":2,"y":0},"yAxis":{"x":0,"y":2},"origin":{"x":0,"y":0}}}),
    );
    shake(&h, json!([p, shadow]), "y", 2.0);
    for f in [1, 2, 3, 5] {
        let r = ok(&h, "fx.params.get", json!({"effectId":shadow,"frame":f}));
        near(r["derived"]["matrix"][7].as_f64().unwrap(), -d(f, 1, 2.0), 0.0001);
    }
    let (h, _, cam) = scene();
    let p = peg(&h, &cam);
    let plain = shot(&h, 2, "final").rgba;
    shake(&h, json!([p]), "y", 2.0);
    let moved = shot(&h, 2, "final").rgba;
    assert!(plain != moved);
    ok(&h, "fx.allEffects.set", json!({"enabled":false}));
    assert!(shot(&h, 2, "draft").rgba == plain);
    assert!(shot(&h, 2, "final").rgba == moved);
}

#[test]
fn case22_projection_readback_matches_picture() {
    let (h, art, cam) = scene();
    let p = peg(&h, &cam);
    shake(&h, json!([p]), "y", 2.0);
    let seen = convert(&h, &art, 2, "drawing", "image", json!({"x":0,"y":0}));
    let projected = ok(&h, "anim.projection.get", json!({"frame":2,"points":[{"x":0,"y":0,"z":0}]}));
    near(projected["points"][0]["y"].as_f64().unwrap(), seen["y"].as_f64().unwrap(), 0.001);
}

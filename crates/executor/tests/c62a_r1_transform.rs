#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
fn eval(h: &ExecutorHandle, n: &str, c: &str, f: usize) -> f64 {
    ok(h, "anim.function.sample", json!({"nodeId":n,"channel":c,"from":f,"to":f}))["samples"][0]["value"]
        .as_f64()
        .unwrap()
}
#[test]
fn full_turn_and_half() {
    let h = fixture();
    let n = ok(&h, "element.create", json!({"type":"peg","name":"Turn"}))["elementIds"][0].as_str().unwrap().to_owned();
    let r = *h.snapshot().unwrap().unwrap().project().frame_rate();
    // 05:1064-1069: samples at each captured time, 18 increments of 30 degrees.
    let s: Vec<Value> = (0..=18)
        .map(|k| {
            let a = (k as f64 * 30.0).to_radians();
            json!({"t":k as f64/r,"x":a.cos()*3.0,"y":a.sin()*3.0})
        })
        .collect();
    ok(
        &h,
        "anim.record.run",
        json!({"nodeId":n,"kind":"rotate","startFrame":5,"samples":s,"smoothness":0,"captureSpeed":1}),
    );
    for k in 0..=18 {
        assert!((eval(&h, &n, "rotation", 5 + k) - k as f64 * 30.0).abs() < 1e-9, "k={k}");
    }
}
#[test]
fn scale_handles_and_overwrite() {
    for handle in ["corner", "horizontal", "vertical"] {
        let h = fixture();
        let n = ok(&h, "element.create", json!({"type":"peg","name":"Scale"}))["elementIds"][0]
            .as_str()
            .unwrap()
            .to_owned();
        let r = *h.snapshot().unwrap().unwrap().project().frame_rate();
        let end = 12.25 / r;
        ok(
            &h,
            "anim.record.run",
            json!({"nodeId":n,"kind":"scale","handle":handle,"startFrame":5,"samples":[{"t":0,"x":2,"y":3},{"t":end,"x":6,"y":12}],"smoothness":0,"captureSpeed":1}),
        );
        // 05:1070-1071: corner Euclidean ratio, side distance ratio.
        for k in 0..=12 {
            let u = k as f64 / 12.25;
            let x = 2.0 + 4.0 * u;
            let y = 3.0 + 9.0 * u;
            let ratio = match handle {
                "corner" => x.hypot(y) / 13.0f64.sqrt(),
                "horizontal" => x / 2.0,
                _ => y / 3.0,
            };
            for (c, expected) in [
                ("scale.x", if handle == "vertical" { 1.0 } else { ratio }),
                ("scale.y", if handle == "horizontal" { 1.0 } else { ratio }),
            ] {
                assert!((eval(&h, &n, c, 5 + k) - expected).abs() < 1e-9, "{handle} {k} {c}");
            }
        }
        let c = if handle == "vertical" { "scale.y" } else { "scale.x" };
        let before = ok(&h, "anim.function.get", json!({"nodeId":n,"channel":c}))["keys"].as_array().unwrap().clone();
        ok(
            &h,
            "anim.record.run",
            json!({"nodeId":n,"kind":"scale","handle":handle,"startFrame":11,"samples":[{"t":0,"x":2,"y":3},{"t":2.25/r,"x":4,"y":6}],"smoothness":0,"captureSpeed":1}),
        );
        let after = ok(&h, "anim.function.get", json!({"nodeId":n,"channel":c}))["keys"].as_array().unwrap().clone();
        // 05:1074-1076: keep earlier keys and replace >= F0.
        assert_eq!(
            before.iter().filter(|k| k["frame"].as_f64().unwrap() < 11.0).collect::<Vec<_>>(),
            after.iter().filter(|k| k["frame"].as_f64().unwrap() < 11.0).collect::<Vec<_>>()
        );
        assert_eq!(after.last().unwrap()["frame"].as_f64(), Some(13.0));
    }
}
#[test]
fn auto_extend_drawing_exposure() {
    let h = fixture();
    let n = "scene:\"Intro\"/element:\"Bob\"";
    ok(
        &h,
        "anim.record.run",
        json!({"nodeId":n,"kind":"translate","startFrame":45,"samples":[{"t":0,"x":0,"y":0},{"t":1,"x":4,"y":3}],"smoothness":0,"captureSpeed":1,"autoExtendExposure":true}),
    );
    // 05:1078: drawing exposures extend to F0+N. Read the exposed drawing at the end.
    let r = *h.snapshot().unwrap().unwrap().project().frame_rate();
    let out = get(&h, n);
    let exposure = out["exposure"].as_array().unwrap();
    let total: u64 = exposure.iter().map(|v| v[1].as_u64().unwrap()).sum();
    assert!(total >= 45 + r.floor() as u64, "{out}");
    assert!(!exposure.last().unwrap()[0].is_null());
}

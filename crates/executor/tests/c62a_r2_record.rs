//! M6 C6.2a (builder), design note 7 (05 14; rulings F-64, F-65): `anim.record.run` against an independent reading of
//! 05 14.4 (the resampling, the unwrapped angle, the scale ratios, the smoothing window): the evaluated value at each
//! recorded frame equals step 3's smoothed value; a later recording replaces the keys from its start frame and keeps the
//! earlier ones (05 14.3 item 6); the current frame, one undo step, the event, the range extension; the refusals; the
//! options in one state.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]
#![allow(dead_code, unused_imports, reason = "review: helpers copied whole from the builder's test (F-71's lint-only rule)")]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test arithmetic"
)]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";

fn rate(h: &ExecutorHandle) -> f64 {
    *h.snapshot().unwrap().unwrap().project().frame_rate()
}
fn resample(samples: &[(f64, f64, f64)], r: f64) -> Vec<(f64, f64)> {
    let n = (samples.last().unwrap().0 * r).floor() as usize;
    (0..=n)
        .map(|k| {
            let t = k as f64 / r;
            let i = samples.iter().rposition(|s| s.0 <= t).unwrap();
            let (a, b) = (samples[i], samples.get(i + 1).copied().unwrap_or(samples[i]));
            let u = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 0.0 };
            (a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u)
        })
        .collect()
}
fn new_peg(h: &ExecutorHandle) -> String {
    ok(h, "element.create", json!({"type": "peg", "name": "Recorded"}))["elementIds"][0].as_str().unwrap().to_owned()
}
fn samples_json(s: &[(f64, f64, f64)]) -> Value {
    json!(s.iter().map(|(t, x, y)| json!({"t": t, "x": x, "y": y})).collect::<Vec<_>>())
}
fn sample_at(h: &ExecutorHandle, node: &str, channel: &str, f: f64) -> f64 {
    ok(h, "anim.function.sample", json!({"nodeId": node, "channel": channel, "from": f, "to": f}))["samples"][0]["value"]
        .as_f64()
        .unwrap()
}
// F-68/F-69 and spec 05:1064-1075.
#[test]
fn a_recording_onto_a_velocity_based_channel() {
    let samples: Vec<(f64, f64, f64)> = (0..=12)
        .map(|i| {
            let a = f64::from(i) / 12.0 * std::f64::consts::FRAC_PI_2;
            (f64::from(i) * 0.05, 2.0 * a.cos(), 2.0 * a.sin())
        })
        .collect();
    for earlier in [false, true] {
        let h = fixture();
        let peg = new_peg(&h);
        for (frame, x) in [(1, -4.0), (40, 4.0)] {
            ok(
                &h,
                "anim.path.point.add",
                json!({"nodeId": peg, "kind": "key", "frame": frame, "position": {"x": x, "y": 0, "z": 0}}),
            );
        }
        let keys = if earlier {
            json!([{"frame": 2, "value": 7.0}, {"frame": 30, "value": 0.0}])
        } else {
            json!([{"frame": 30, "value": 0.0}])
        };
        ok(
            &h,
            "anim.function.set",
            json!({"nodeId": peg, "channel": "rotation", "curveType": "velocityBased", "keys": keys}),
        );
        let before: Vec<f64> = (1..5).map(|f| sample_at(&h,&peg,"rotation",f64::from(f))).collect();
        let start_value=sample_at(&h,&peg,"rotation",5.0);
        let center=sample_at(&h,&peg,"position.x",5.0);
        let expected=resample(&samples,rate(&h));
        let env = run(
            &h,
            "anim.record.run",
            json!({"nodeId": peg, "kind": "rotate", "startFrame": 5, "samples": samples_json(&samples), "smoothness": 0}),
        );
        assert!(env.error.is_none(), "{env:?}");
        for (k,(x,y)) in expected.iter().enumerate() {
            let wanted=start_value+y.atan2(*x-center).to_degrees();
            assert!((sample_at(&h,&peg,"rotation",5.0+k as f64)-wanted).abs()<1e-8,"recorded frame {k}");
        }
        if earlier {
            for (i,v) in before.iter().enumerate() {
                assert!((sample_at(&h,&peg,"rotation",(i+1) as f64)-v).abs()<1e-9,"pre-start frame {}: before {v}, after {}",i+1,sample_at(&h,&peg,"rotation",(i+1) as f64));
            }
        }
        let curve = ok(&h, "anim.function.get", json!({"nodeId": peg, "channel": "rotation"}))["curveType"].clone();
        let warned: Vec<&str> = env.warnings.iter().map(|w| w.code.as_str()).collect();
        // At whole frames, exact in both cases: each recorded frame's key value.
        let recorded = ok(&h, "anim.function.get", json!({"nodeId": peg, "channel": "rotation"}))["keys"].clone();
        for k in recorded.as_array().unwrap().iter().filter(|k| k["frame"].as_f64().unwrap() >= 5.0) {
            let f = k["frame"].as_f64().unwrap();
            assert!((sample_at(&h, &peg, "rotation", f) - k["value"].as_f64().unwrap()).abs() < 1e-9, "frame {f}");
        }
        let (v0, v1) = (sample_at(&h, &peg, "rotation", 6.0), sample_at(&h, &peg, "rotation", 7.0));
        let half = sample_at(&h, &peg, "rotation", 6.5);
        if earlier {
            assert_eq!(curve, "velocityBased");
            assert_eq!(warned, vec!["anim.recordVelocityBased"]);
            assert!((sample_at(&h, &peg, "rotation", 2.0) - 7.0).abs() < 1e-9, "the earlier key unchanged");
            let v = |f: f64| sample_at(&h, &peg, "velocity", f);
            let u = if (v(7.0) - v(6.0)).abs() < 1e-12 { 0.5 } else { (v(6.5) - v(6.0)) / (v(7.0) - v(6.0)) };
            assert!((half - (v0 + (v1 - v0) * u)).abs() < 1e-9, "the velocity's progress: {half}");
        } else {
            assert_eq!(curve, "interpolation");
            assert!(warned.is_empty(), "{warned:?}");
            assert!((half - (v0 + v1) / 2.0).abs() < 1e-9, "linear between recorded frames: {half} against {v0}, {v1}");
        }
    }
}

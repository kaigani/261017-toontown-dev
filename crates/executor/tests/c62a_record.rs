//! M6 C6.2a (builder), design note 7 (05 §14; rulings F-64, F-65): `anim.record.run` against an independent reading of
//! 05 §14.4 (the resampling, the unwrapped angle, the scale ratios, the smoothing window): the evaluated value at each
//! recorded frame equals step 3's smoothed value; a later recording replaces the keys from its start frame and keeps the
//! earlier ones (05 §14.3 item 6); the current frame, one undo step, the event, the range extension; the refusals; the
//! options in one state.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]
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

/// 05 §14.4 step 1, read independently: the samples linearly interpolated at k ÷ r.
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

/// 05 §14.4 step 3, read independently.
fn smooth(v: &[f64], smoothness: u32) -> Vec<f64> {
    let h = (f64::from(smoothness) / 10.0).round() as usize;
    let n = v.len();
    (0..n)
        .map(|k| {
            if k == 0 || k + 1 == n || h == 0 {
                return v[k];
            }
            let (a, b) = (k.saturating_sub(h), (k + h).min(n - 1));
            v[a..=b].iter().sum::<f64>() / (b - a + 1) as f64
        })
        .collect()
}

fn samples_json(s: &[(f64, f64, f64)]) -> Value {
    json!(s.iter().map(|(t, x, y)| json!({"t": t, "x": x, "y": y})).collect::<Vec<_>>())
}

fn evaluated(h: &ExecutorHandle, node: &str, channel: &str, frame: u32) -> f64 {
    ok(h, "anim.function.sample", json!({"nodeId": node, "channel": channel, "from": frame, "to": frame, "step": 1}))["samples"][0]
        ["value"]
        .as_f64()
        .unwrap()
}

fn frame(h: &ExecutorHandle) -> u32 {
    ok(h, "app.state.get", json!({}))["frame"].as_u64().unwrap() as u32
}

/// F-65: the evaluated position at each recorded frame equals step 3's smoothed value (the start plus the pointer's
/// offset, smoothed), at an uneven pointer speed.
#[test]
fn translate_keys_each_frame_at_the_smoothed_value() {
    let h = fixture();
    let r = rate(&h);
    let samples = [(0.0, 0.0, 0.0), (0.2, 1.0, 0.5), (0.25, 3.0, 0.5), (0.6, 4.0, -1.0), (1.0, 4.5, -1.0)];
    let start = (evaluated(&h, BOB, "position.x", 30), evaluated(&h, BOB, "position.y", 30));
    let out = ok(
        &h,
        "anim.record.run",
        json!({"nodeId": BOB, "kind": "translate", "startFrame": 30, "samples": samples_json(&samples), "smoothness": 30}),
    );
    let p = resample(&samples, r);
    let n = p.len() - 1;
    assert_eq!((out["firstFrame"].as_f64(), out["lastFrame"].as_f64()), (Some(30.0), Some(30.0 + n as f64)));
    assert_eq!(out["channels"], json!(["position"]));
    let xs = smooth(&p.iter().map(|q| start.0 + q.0 - p[0].0).collect::<Vec<_>>(), 30);
    let ys = smooth(&p.iter().map(|q| start.1 + q.1 - p[0].1).collect::<Vec<_>>(), 30);
    for k in 0..=n {
        let f = 30 + k as u32;
        let (x, y) = (evaluated(&h, BOB, "position.x", f), evaluated(&h, BOB, "position.y", f));
        assert!(
            (x - xs[k]).abs() < 1e-6 && (y - ys[k]).abs() < 1e-6,
            "frame {f}: ({x}, {y}) against ({}, {})",
            xs[k],
            ys[k]
        );
    }
    assert_eq!(frame(&h), 30 + n as u32, "the current frame at F0 + N (step 6)");
}

/// 05 §14.3 item 6 and F-65: a second recording from a later frame replaces the keys from there and keeps the earlier.
#[test]
fn a_later_recording_replaces_from_its_frame_and_keeps_the_earlier_keys() {
    let h = fixture();
    let first = [(0.0, 0.0, 0.0), (0.5, 4.0, 0.0)];
    ok(
        &h,
        "anim.record.run",
        json!({"nodeId": BOB, "kind": "translate", "startFrame": 30, "samples": samples_json(&first), "smoothness": 0}),
    );
    let kept: Vec<f64> = (30..=34).map(|f| evaluated(&h, BOB, "position.x", f)).collect();
    let second = [(0.0, 0.0, 0.0), (0.5, 0.0, 3.0)];
    ok(
        &h,
        "anim.record.run",
        json!({"nodeId": BOB, "kind": "translate", "startFrame": 35, "samples": samples_json(&second), "smoothness": 0}),
    );
    let after: Vec<f64> = (30..=34).map(|f| evaluated(&h, BOB, "position.x", f)).collect();
    assert_eq!(after, kept, "the frames before 35 keep their keys");
    let x35 = evaluated(&h, BOB, "position.x", 35);
    let x36 = evaluated(&h, BOB, "position.x", 36);
    assert!((x36 - x35).abs() < 1e-9, "from 35 the second recording's vertical motion: x stays");
    let path = ok(&h, "anim.path.get", json!({"nodeId": BOB}));
    let frames: Vec<f64> = path["points"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["kind"] == "key")
        .map(|q| q["frame"].as_f64().unwrap())
        .collect();
    let mut sorted = frames.clone();
    sorted.dedup();
    assert_eq!(frames, sorted, "one keyframe a frame, no duplicates");
}

/// A new peg at the origin (its pivots at the origin too, scale 1).
fn new_peg(h: &ExecutorHandle) -> String {
    ok(h, "element.create", json!({"type": "peg", "name": "Recorded"}))["elementIds"][0].as_str().unwrap().to_owned()
}

/// Step 2's rotation: the angle unwrapped past ±180°; linear 1-D keys (F-65).
#[test]
fn rotate_accumulates_past_half_a_turn() {
    let h = fixture();
    let peg = new_peg(&h);
    let r = rate(&h);
    // Three quarters of a turn around the pivot (the origin) over 0.6 s.
    let samples: Vec<(f64, f64, f64)> = (0..=12)
        .map(|i| {
            let a = f64::from(i) / 12.0 * 1.5 * std::f64::consts::PI;
            (f64::from(i) * 0.05, 2.0 * a.cos(), 2.0 * a.sin())
        })
        .collect();
    let out = ok(
        &h,
        "anim.record.run",
        json!({"nodeId": peg, "kind": "rotate", "startFrame": 5, "samples": samples_json(&samples), "smoothness": 0}),
    );
    let last = out["lastFrame"].as_f64().unwrap() as u32;
    // The pointer's angle at the last recorded time N / r, unwrapped (the samples' angle grows linearly with time
    // between samples only approximately: compare with the resampled pointer's own angle).
    let p = resample(&samples, r);
    let q = p.last().unwrap();
    let mut expected = q.1.atan2(q.0).to_degrees();
    if expected < 90.0 {
        expected += 360.0;
    }
    let end = evaluated(&h, &peg, "rotation", last);
    assert!(end > 180.0, "accumulated past half a turn: {end}");
    assert!((end - expected).abs() < 1e-6, "{end} against {expected}");
    let keys = ok(&h, "anim.function.get", json!({"nodeId": peg, "channel": "rotation"}))["keys"].clone();
    assert!(keys.as_array().unwrap().iter().all(|k| k["preset"] == "linear"), "{keys}");
}

/// Step 2's scale: a corner scales both axes by the distance ratio, a side handle one axis.
#[test]
fn scale_by_the_distance_ratio_corner_and_side() {
    let h = fixture();
    let peg = new_peg(&h);
    let samples = [(0.0, 1.0, 1.0), (0.5, 2.0, 2.0)];
    let out = ok(
        &h,
        "anim.record.run",
        json!({"nodeId": peg, "kind": "scale", "startFrame": 5, "samples": samples_json(&samples), "smoothness": 0}),
    );
    assert_eq!(out["channels"], json!(["scale.x", "scale.y"]));
    let last = out["lastFrame"].as_f64().unwrap() as u32;
    // The pointer at the last recorded time N / r (the scale pivot of a new peg is the origin).
    let p = resample(&samples, rate(&h));
    let (q, q0) = (p[p.len() - 1], p[0]);
    let factor = q.0.hypot(q.1) / q0.0.hypot(q0.1);
    let (sx, sy) = (evaluated(&h, &peg, "scale.x", last), evaluated(&h, &peg, "scale.y", last));
    assert!(
        (sx - factor).abs() < 1e-6 && (sy - factor).abs() < 1e-6,
        "the pivot distance ratio {factor}: ({sx}, {sy})"
    );
    let side = [(0.0, 1.0, 1.0), (0.5, 3.0, 5.0)];
    let out = ok(
        &h,
        "anim.record.run",
        json!({"nodeId": peg, "kind": "scale", "handle": "horizontal", "startFrame": 40, "samples": samples_json(&side), "smoothness": 0}),
    );
    assert_eq!(out["channels"], json!(["scale.x"]));
    let last = out["lastFrame"].as_f64().unwrap() as u32;
    let start_x = evaluated(&h, &peg, "scale.x", 39);
    let p = resample(&side, rate(&h));
    let factor = p[p.len() - 1].0.abs() / p[0].0.abs();
    assert!((evaluated(&h, &peg, "scale.x", last) - start_x * factor).abs() < 1e-6, "the X distance ratio only");
}

/// One undo step for the whole recording; the event; the peg's range extended; the refusals.
#[test]
fn one_step_the_event_the_range_and_the_refusals() {
    let h = fixture();
    let rx = h.subscribe();
    let steps = ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
    let long = [(0.0, 0.0, 0.0), (8.0, 5.0, 0.0)];
    let out = ok(
        &h,
        "anim.record.run",
        json!({"nodeId": PEG, "kind": "translate", "startFrame": 20, "samples": samples_json(&long), "smoothness": 0}),
    );
    let last = out["lastFrame"].as_f64().unwrap();
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(), steps + 1, "one step");
    let ev: Vec<Value> = rx.try_iter().filter(|e| e.name == "anim.record.completed").map(|e| e.payload).collect();
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0]["lastFrame"].as_f64(), Some(last));
    assert!(evaluated(&h, PEG, "position.x", last as u32).is_finite(), "the peg's range covers the last frame");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(), steps + 1);
    for (bad, code) in [
        (json!([]), "anim.samplesInvalid"),
        (json!([{"t": 0.1, "x": 0, "y": 0}]), "anim.samplesInvalid"),
        (
            json!([{"t": 0, "x": 0, "y": 0}, {"t": 0.5, "x": 1, "y": 0}, {"t": 0.4, "x": 2, "y": 0}]),
            "anim.samplesInvalid",
        ),
    ] {
        let e = err(&h, "anim.record.run", json!({"nodeId": BOB, "kind": "translate", "samples": bad}));
        assert_eq!(e.code, code);
    }
}

/// F-64: one state: the options an agent sets are the ones the panel reads, with 05 §14.2's defaults and ranges.
#[test]
fn the_options_are_one_state_with_their_defaults_and_ranges() {
    let h = fixture();
    assert_eq!(
        ok(&h, "anim.record.options.get", json!({})),
        json!({"captureSpeed": 1.0, "smoothness": 50, "autoExtendExposure": true})
    );
    let rx = h.subscribe();
    let set = ok(&h, "anim.record.options.set", json!({"captureSpeed": 2.5, "smoothness": 20}));
    assert_eq!(set["options"], ok(&h, "anim.record.options.get", json!({})));
    assert_eq!(set["options"]["captureSpeed"], 2.5);
    // M6 C6.2b: a change is announced once as a preference of this area (the options panel follows it); the same values
    // again say nothing.
    ok(&h, "anim.record.options.set", json!({"captureSpeed": 2.5}));
    let changed: Vec<Value> = rx.try_iter().filter(|e| e.name == "anim.display.changed").map(|e| e.payload).collect();
    assert_eq!(changed, vec![json!({"option": "recording", "value": set["options"]})]);
    for bad in [
        json!({"captureSpeed": 0.05}),
        json!({"captureSpeed": 11}),
        json!({"smoothness": 101}),
        json!({"smoothness": -1}),
    ] {
        assert_eq!(err(&h, "anim.record.options.set", bad).code, "arg.invalid");
    }
    // The recording uses the stored capture speed: 2.5 times the frame rate.
    let r = rate(&h) * 2.5;
    let samples = [(0.0, 0.0, 0.0), (1.0, 1.0, 0.0)];
    let out = ok(
        &h,
        "anim.record.run",
        json!({"nodeId": BOB, "kind": "translate", "startFrame": 30, "samples": samples_json(&samples)}),
    );
    assert_eq!(out["lastFrame"].as_f64(), Some(30.0 + r.floor()));
}

/// A recording of `seconds` at 60 pointer samples a second, a circle of radius 3 fields (translate).
fn long_samples(seconds: f64) -> Value {
    let n = (seconds * 60.0) as usize;
    json!(
        (0..=n)
            .map(|i| {
                let t = i as f64 / 60.0;
                let a = t * std::f64::consts::TAU / 4.0;
                json!({"t": t, "x": 3.0 * a.cos() - 3.0, "y": 3.0 * a.sin()})
            })
            .collect::<Vec<_>>()
    )
}

/// The times of `n` recordings of `seconds` at capture speed 10 onto `peg`, each undone before the next (ms, sorted).
fn record_times(h: &ExecutorHandle, peg: &str, seconds: f64, n: usize) -> Vec<f64> {
    let samples = long_samples(seconds);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let params =
            json!({"nodeId": peg, "kind": "translate", "startFrame": 1, "samples": samples, "captureSpeed": 10});
        let t = std::time::Instant::now();
        ok(h, "anim.record.run", params);
        out.push(t.elapsed().as_secs_f64() * 1000.0);
        ok(h, "edit.undo", json!({}));
    }
    out.sort_by(f64::total_cmp);
    out
}

fn quantile(v: &[f64], q: f64) -> f64 {
    v[((v.len() as f64 - 1.0) * q).round() as usize]
}

/// The plan's §12 receipt: `anim.record.run` of 60 s at capture speed 10 (about 14,400 keys), 20 runs, p50 and p95
/// (release, pinned both ways; bound 1 s p95).
#[test]
#[ignore = "release measurement"]
fn record_budget_receipt() {
    let h = fixture();
    let peg = new_peg(&h);
    record_times(&h, &peg, 60.0, 2);
    let t = record_times(&h, &peg, 60.0, 20);
    let keys = (60.0 * rate(&h) * 10.0).floor() + 1.0;
    println!(
        "MEASURE {}",
        json!({"what": "recordRun60sSpeed10", "keys": keys, "p50Ms": quantile(&t, 0.5), "p95Ms": quantile(&t, 0.95)})
    );
}

/// The plan's §12 CI shape (D-45): a 6 s recording at capture speed 10 (about 1,440 keys) against a 0.6 s one keeps a
/// linear ratio (at most 20; measured 6.0 to 6.7 in debug), the 6 s one under a ceiling that catches only a gross regression (10 s;
/// the pinned receipt is `record_budget_receipt`).
#[test]
fn the_recording_keeps_its_shape() {
    let h = fixture();
    let peg = new_peg(&h);
    let long = quantile(&record_times(&h, &peg, 6.0, 3), 0.5);
    let short = quantile(&record_times(&h, &peg, 0.6, 3), 0.5);
    println!("SHAPE {}", json!({"sixSecondsMs": long, "sixTenthsMs": short, "ratio": long / short}));
    assert!(long / short <= 20.0, "6 s {long:.1} ms over 0.6 s {short:.1} ms");
    assert!(long <= 10_000.0, "6 s {long:.1} ms");
}

fn sample_at(h: &ExecutorHandle, node: &str, channel: &str, f: f64) -> f64 {
    ok(h, "anim.function.sample", json!({"nodeId": node, "channel": channel, "from": f, "to": f}))["samples"][0]["value"]
        .as_f64()
        .unwrap()
}

/// Ruling F-68 (F-67 item 4, C62A-R1S-05; SI-240): a rotation recorded onto a `velocityBased` channel. Without a key
/// before the start frame the channel becomes `interpolation`: between two recorded frames the value is linear. With
/// an earlier key it stays `velocityBased`: every recorded frame exact, between frames the velocity's progress (05 line
/// 766, computed here from the velocity channel), the earlier key unchanged, and the `anim.recordVelocityBased` warning.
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
        let env = run(
            &h,
            "anim.record.run",
            json!({"nodeId": peg, "kind": "rotate", "startFrame": 5, "samples": samples_json(&samples), "smoothness": 0}),
        );
        assert!(env.error.is_none(), "{env:?}");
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

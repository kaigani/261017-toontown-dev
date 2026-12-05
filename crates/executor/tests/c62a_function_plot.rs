//! M6 C6.2a (builder), design note 6 §5 (ruling F-33): the function editor's plot answer. The curve is the channel's
//! evaluation once a pixel column (it equals `anim.function.sample` at the columns' frames), the key points and their
//! handles come from `anim.function.get`, a path projection shows the control points of `anim.path.get`; a drag
//! previews through the read and the committed curve equals the last preview; the rulers' labels carry the staging
//! units; the read's refusals.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn plot(h: &ExecutorHandle, req: Value) -> Value {
    h.function_plot(req).unwrap()
}

#[test]
fn the_curve_is_the_channels_evaluation_once_a_column() {
    let h = fixture();
    let p = plot(&h, json!({"nodeId": BOB, "channel": "rotation", "width": 200, "height": 100}));
    let (from, to) = (p["frames"][0].as_f64().unwrap(), p["frames"][1].as_f64().unwrap());
    let (lo, hi) = (p["values"][0].as_f64().unwrap(), p["values"][1].as_f64().unwrap());
    let curve = p["curve"].as_array().unwrap();
    assert_eq!(curve.len(), 201, "one sample a column and the right edge");
    let step = (to - from) / 200.0;
    for i in [0usize, 37, 100, 163, 200] {
        let f = from + i as f64 * step;
        if f < 1.0 {
            assert!(curve[i].is_null(), "column {i} before frame 1 is a gap");
            continue;
        }
        let sample = ok(
            &h,
            "anim.function.sample",
            json!({"nodeId": BOB, "channel": "rotation", "from": f, "to": f, "step": 1}),
        );
        let v = sample["samples"][0]["value"].as_f64().unwrap();
        let y = curve[i].as_f64().unwrap();
        let back = lo + (100.0 - y) / 100.0 * (hi - lo);
        assert!((back - v).abs() < 1e-2 * (hi - lo).max(1.0), "column {i}: plotted {back}, evaluated {v}");
    }
    let keys = p["keys"].as_array().unwrap();
    let got = ok(&h, "anim.function.get", json!({"nodeId": BOB, "channel": "rotation"}));
    assert_eq!(keys.len(), got["keys"].as_array().unwrap().len());
    assert_eq!(keys[1]["frame"], got["keys"][1]["frame"]);
    assert!(keys.iter().all(|k| k["at"][0].as_f64().unwrap() >= 0.0 && k["at"][0].as_f64().unwrap() <= 200.0));
    if got["curveType"] == "spline" {
        assert!(keys[1].get("left").is_some(), "a spline's handles: {}", keys[1]);
    }
}

#[test]
fn a_path_projection_shows_its_keyframes_and_control_points() {
    let h = fixture();
    let p = plot(&h, json!({"nodeId": BOB, "channel": "position", "projection": "x", "width": 300, "height": 120}));
    let path = ok(&h, "anim.path.get", json!({"nodeId": BOB}));
    let pts = path["points"].as_array().unwrap();
    let keys = pts.iter().filter(|q| q["kind"] == "key").count();
    assert_eq!(p["keys"].as_array().unwrap().len(), keys);
    let controls: Vec<&Value> = pts.iter().filter(|q| q["kind"] == "control").collect();
    assert_eq!(p["controlPoints"].as_array().unwrap().len(), controls.len());
    assert_eq!(p["controlPoints"][0]["value"], controls[0]["x"]);
    // The value ruler of a path projection reads in direction letters (05 §11.2).
    let labels: Vec<String> =
        p["rulers"]["values"].as_array().unwrap().iter().map(|t| t["label"].as_str().unwrap().to_owned()).collect();
    assert!(labels.iter().any(|l| l.ends_with(" E") || l.ends_with(" W")), "{labels:?}");
}

#[test]
fn rotation_labels_read_in_degrees_or_radians() {
    let h = fixture();
    let p = plot(&h, json!({"nodeId": BOB, "channel": "rotation", "width": 200, "height": 100}));
    assert!(p["rulers"]["values"].as_array().unwrap().iter().all(|t| t["label"].as_str().unwrap().ends_with('°')));
    ok(&h, "prefs.set", json!({"values": {"staging.units.angle": "radians"}}));
    let p = plot(&h, json!({"nodeId": BOB, "channel": "rotation", "width": 200, "height": 100}));
    assert!(p["rulers"]["values"].as_array().unwrap().iter().all(|t| t["label"].as_str().unwrap().ends_with(" rad")));
}

/// F-33: a drag previews through the read (nothing committed), and the committed curve equals the last preview.
#[test]
fn the_committed_curve_equals_the_last_preview() {
    let h = fixture();
    let req = |preview: Option<Value>| {
        let mut r = json!({"nodeId": BOB, "channel": "rotation", "width": 240, "height": 90, "frames": [1, 30]});
        if let Some(p) = preview {
            r["preview"] = p;
        }
        r
    };
    let before = plot(&h, req(None));
    let history = ok(&h, "edit.history.get", json!({}))["entries"].clone();
    let midway = plot(&h, req(Some(json!({"frame": 12, "value": 30}))));
    let last = plot(&h, req(Some(json!({"frame": 12, "value": 20}))));
    assert_ne!(midway["curve"], last["curve"], "the preview follows the drag");
    assert_ne!(before["curve"], last["curve"]);
    assert_eq!(plot(&h, req(None)), before, "previews commit nothing");
    assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"], history);
    ok(&h, "anim.function.key.set", json!({"nodeId": BOB, "channel": "rotation", "frame": 12, "value": 20}));
    let committed = plot(&h, req(None));
    assert_eq!(committed["curve"], last["curve"], "the committed curve is the last preview's");
    assert_eq!(committed["keys"], last["keys"]);
}

#[test]
fn the_editors_channel_by_default_and_the_refusals() {
    let h = fixture();
    ok(&h, "anim.functionEditor.open", json!({"nodeId": BOB, "channel": "rotation"}));
    let p = plot(&h, json!({"width": 100, "height": 50}));
    assert_eq!((p["channel"].as_str(), p["projection"].as_str()), (Some("rotation"), Some("")));
    for bad in [
        json!({"width": 0, "height": 50}),
        json!({"width": 100, "height": 50, "nodeId": BOB}),
        json!({"width": 100, "height": 50, "nodeId": BOB, "channel": "rotation", "frames": [20, 10]}),
        json!({"width": 100, "height": 50, "nodeId": BOB, "channel": "position", "projection": "w"}),
    ] {
        let e = h.function_plot(bad.clone()).unwrap_err();
        assert_eq!(e.code, "arg.invalid", "{bad}");
    }
}

/// A new peg whose rotation holds `n` spline keys at frames 1..n.
fn keyed_peg(h: &ExecutorHandle, n: usize) -> String {
    let peg = ok(h, "element.create", json!({"type": "peg", "name": format!("Keys{n}")}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    ok(h, "element.timing.set", json!({"elementIds": [peg], "start": 1, "duration": n.max(48)}));
    let keys: Vec<Value> = (1..=n).map(|f| json!({"frame": f, "value": ((f * 37) % 90) as f64 - 45.0})).collect();
    ok(h, "anim.function.set", json!({"nodeId": peg, "channel": "rotation", "curveType": "spline", "keys": keys}));
    peg
}

/// The medians and the 95th percentiles (ms) of `samples` plots of a channel of `n` keys at 1,000 columns.
fn plot_times(h: &ExecutorHandle, peg: &str, samples: usize) -> (f64, f64) {
    let mut v: Vec<f64> = (0..samples)
        .map(|_| {
            let t = std::time::Instant::now();
            plot(h, json!({"nodeId": peg, "channel": "rotation", "width": 1000, "height": 300}));
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    v.sort_by(f64::total_cmp);
    (v[v.len() / 2], v[(v.len() * 95).div_ceil(100) - 1])
}

/// The plan's §12 budget's CI shape (D-45): the plot of a 1,000-key channel at 1,000 columns at most 50 times the 10-key
/// channel's, and at most 200 ms; release only (the debug oracles and evaluation are what a debug run would measure).
/// The budget itself (20 ms p95) is the workstation's pinned receipt (`plot_budget_receipt`).
#[test]
fn the_plot_of_a_thousand_keys_keeps_its_shape() {
    if cfg!(debug_assertions) {
        return;
    }
    let h = fixture();
    let (many, few) = (keyed_peg(&h, 1000), keyed_peg(&h, 10));
    plot_times(&h, &many, 3);
    let (m, _) = plot_times(&h, &many, 15);
    let (f, _) = plot_times(&h, &few, 15);
    println!("SHAPE {}", json!({"thousandKeysMs": m, "tenKeysMs": f, "ratio": m / f}));
    assert!(m / f <= 50.0, "1,000 keys {m:.2} ms over 10 keys {f:.2} ms");
    assert!(m <= 200.0, "1,000 keys {m:.2} ms");
}

/// The plan's §12 receipt: 30 plots of the 1,000-key and the 10-key channel at 1,000 columns, p50 and p95 (release,
/// pinned both ways).
#[test]
#[ignore = "release measurement"]
fn plot_budget_receipt() {
    let h = fixture();
    let (many, few) = (keyed_peg(&h, 1000), keyed_peg(&h, 10));
    plot_times(&h, &many, 5);
    let (m50, m95) = plot_times(&h, &many, 30);
    let (f50, f95) = plot_times(&h, &few, 30);
    println!(
        "MEASURE {}",
        json!({"what": "functionPlot1000Columns", "thousandKeys": {"p50Ms": m50, "p95Ms": m95}, "tenKeys": {"p50Ms": f50, "p95Ms": f95}, "ratioP50": m50 / f50})
    );
}

/// Ruling F-70 item 1 (C62A-R1-02): a span that is a whole number of steps keeps its end sample though the division
/// falls just under a whole number: `anim.function.sample` ends at `to` exactly, and the plot's last column is the
/// range's end (127 columns over frames 1 to 24, as the reviewer's case).
#[test]
fn the_last_sample_and_the_last_column_are_the_ranges_end() {
    let h = fixture();
    let step = 23.0 / 127.0;
    let s = ok(
        &h,
        "anim.function.sample",
        json!({"nodeId": BOB, "channel": "rotation", "from": 1, "to": 24, "step": step}),
    );
    let samples = s["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 128, "128 samples, both ends included");
    assert_eq!(samples.last().unwrap()["frame"].as_f64().unwrap(), 24.0);
    let p = plot(&h, json!({"nodeId": BOB, "channel": "rotation", "frames": [1, 24], "width": 127, "height": 193}));
    let curve = p["curve"].as_array().unwrap();
    assert_eq!(curve.len(), 128);
    assert!(curve.iter().all(Value::is_number), "no column missing: {curve:?}");
}

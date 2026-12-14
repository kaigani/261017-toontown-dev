#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;
use std::time::Instant;
const NODE: &str = "scene:\"Intro\"/element:\"Bob\"";
// C62A-R1-01 / C62A-R1-02: plot coordinate quantization exceeds step 7 tolerance.
fn columns(curve: &str) {
    let h = fixture();

    ok(
        &h,
        "anim.function.set",
        json!({"nodeId":NODE,"channel":"rotation","curveType":curve,"keys":[{"frame":1,"value":-17,"preset":"easeInOut"},{"frame":12,"value":33,"preset":"fastInOut"},{"frame":24,"value":-4}]}),
    );
    let p =
        h.function_plot(json!({"nodeId":NODE,"channel":"rotation","frames":[1,24],"width":127,"height":193})).unwrap();
    // 05:765-780 (10.3), 837: function evaluation and value plot; F-33 host plot samples that evaluation once per column.
    let lo = p["values"][0].as_f64().unwrap();
    let hi = p["values"][1].as_f64().unwrap();
    let mut errors = Vec::new();
    let mut gaps = Vec::new();
    for (i, y) in p["curve"].as_array().unwrap().iter().enumerate() {
        let f = 1.0 + 23.0 * i as f64 / 127.0;
        let sample=ok(&h,"anim.function.sample",json!({"nodeId":NODE,"channel":"rotation","from":f,"to":f}))["samples"][0]["value"].as_f64().unwrap();
        let Some(y) = y.as_f64() else {
            gaps.push(i);
            continue;
        };
        let v = lo + (193.0 - y) / 193.0 * (hi - lo);
        // Ruling F-70: the plot is display data rounded to 1/1000 pixel; the tolerance is the value one thousandth of a
        // pixel stands for at this plot's height and value range: 0.001 * (hi - lo) / 193.
        if (v - sample).abs() > 0.001 * (hi - lo) / 193.0 {
            errors.push((i, sample, v));
        }
    }
    assert!(
        errors.is_empty() && gaps.is_empty(),
        "{curve}: {} precision errors; first={:?}; missing columns={gaps:?}",
        errors.len(),
        errors.first()
    );
}
#[test]
fn spline_columns() {
    columns("spline");
}
#[test]
fn interpolation_columns() {
    columns("interpolation");
}
#[test]
fn velocity_columns() {
    columns("velocityBased");
}
#[test]
fn extreme_reads_leave_executor_responsive() {
    let h = fixture();
    for (width, frames) in [(0, [1, 24]), (1_000_000, [1, 24]), (127, [24, 1]), (127, [12, 12])] {
        // Review step 7 responsiveness bound: no read or subsequent state read exceeds five seconds.
        let start = Instant::now();
        let answer =
            h.function_plot(json!({"nodeId":NODE,"channel":"rotation","width":width,"height":193,"frames":frames}));
        let elapsed = start.elapsed();
        println!("width={width} frames={frames:?} elapsed={elapsed:?} accepted={}", answer.is_ok());
        assert!(elapsed.as_secs_f64() < 5.0);
        let start = Instant::now();
        ok(&h, "doc.state.get", json!({}));
        assert!(start.elapsed().as_secs_f64() < 5.0);
    }
}

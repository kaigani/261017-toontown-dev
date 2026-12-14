#![allow(clippy::unwrap_used, missing_docs, reason = "review test")]
mod common;
use common::*;
use serde_json::json;
#[test]
fn uneven_translate_all_frames() {
    for smooth in [0usize, 50, 100] {
        let h = fixture();
        let node = "scene:\"Intro\"/element:\"Bob\"";
        let r = *h.snapshot().unwrap().unwrap().project().frame_rate();
        let samples = [(0.0, 2.0, -3.0), (0.073, 7.0, 1.0), (0.291, -4.0, 9.0), (0.812, 3.0, -7.0)];
        let eval = |c: &str, f: usize| {
            ok(&h, "anim.function.sample", json!({"nodeId":node,"channel":c,"from":f,"to":f}))["samples"][0]["value"]
                .as_f64()
                .unwrap()
        };
        let start = [eval("position.x", 30), eval("position.y", 30)];
        let before = ok(&h, "anim.path.get", json!({"nodeId":node}));
        let history = ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
        ok(
            &h,
            "anim.record.run",
            json!({"nodeId":node,"kind":"translate","startFrame":30,"captureSpeed":1,"smoothness":smooth,"samples":samples.iter().map(|s|json!({"t":s.0,"x":s.1,"y":s.2})).collect::<Vec<_>>()}),
        );
        // 05:1064-1076: resample, offset, then mean of original values.
        let n = (samples[3].0 * r).floor() as usize;
        let raw: Vec<[f64; 2]> = (0..=n)
            .map(|k| {
                let t = k as f64 / r;
                let w = samples.windows(2).find(|w| w[0].0 <= t && t <= w[1].0).unwrap();
                let u = (t - w[0].0) / (w[1].0 - w[0].0);
                [start[0] + w[0].1 * (1.0 - u) + w[1].1 * u - 2.0, start[1] + w[0].2 * (1.0 - u) + w[1].2 * u + 3.0]
            })
            .collect();
        for k in 0..=n {
            for (axis, c) in ["position.x", "position.y"].iter().enumerate() {
                let expected = if k == 0 || k == n {
                    raw[k][axis]
                } else {
                    let a = k.saturating_sub(smooth / 10);
                    let b = (k + smooth / 10).min(n);
                    (a..=b).map(|j| raw[j][axis]).sum::<f64>() / (b - a + 1) as f64
                };
                assert!((eval(c, 30 + k) - expected).abs() <= 1e-9, "smooth={smooth}, frame={}, axis={axis}", 30 + k);
            }
        }
        // 05:1079 current frame; 1056 recording is one undo step.
        assert_eq!(ok(&h, "app.state.get", json!({}))["frame"], json!(30 + n));
        assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(), history + 1);
        ok(&h, "edit.undo", json!({}));
        assert_eq!(ok(&h, "anim.path.get", json!({"nodeId":node})), before);
    }
}

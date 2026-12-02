#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
fn answer(h: &ExecutorHandle, v: &str) -> Value {
    serde_json::to_value(h.canvas_scene(v).unwrap()).unwrap()
}
// 05:375 and brief tick ruling.
#[test]
fn frame_ticks_keep_keys_and_the_current_frame_and_space_the_rest_two_pixels_apart() {
    let h = fixture();
    let long = ok(&h, "element.create", json!({"type": "drawing", "name": "Long"}))["elementIds"][0].clone();
    ok(&h, "element.drawing.create", json!({"elementId": long, "name": "1", "exposeFrom": 1, "exposeTo": 9999}));
    let pegs: Vec<Value> = (0..2)
        .map(|i| {
            let p =
                ok(&h, "element.create", json!({"type": "peg", "name": format!("Long{i}")}))["elementIds"][0].clone();
            let y = 0.5 * f64::from(i);
            for (f, x) in [(1, -2.0), (2, -1.99), (9999, 2.0)] {
                ok(
                    &h,
                    "anim.transform.set",
                    json!({"nodeIds": [p], "target": "key", "frame": f, "position": {"x": x, "y": y, "z": y}}),
                );
            }
            p
        })
        .collect();
    ok(&h, "anim.display.frameMarkers.set", json!({"enabled": true}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": pegs}));
    ok(&h, "app.context.set", json!({"frame": 2}));
    // Brief tick ruling: keys and current frame are always retained on each path.
    for current in [2, 5000] {
        ok(&h, "app.frame.set", json!({"frame":current}));
        let a = answer(&h, "topView");
        for p in &pegs {
            for f in [1, 2, 9999, current] {
                assert!(
                    a["staging"]["markers"].as_array().unwrap().iter().any(|m| m["nodeId"] == *p && m["frame"] == f),
                    "{p} missing {f}"
                );
            }
        }
    }
    ok(&h, "app.frame.set", json!({"frame":2}));
    let a = answer(&h, "topView");
    let size = ok(&h, "anim.view.get", json!({"viewId": "topView"}));
    let (w, ht) = (
        size["size"]["width"].as_f64().unwrap_or(f64::INFINITY),
        size["size"]["height"].as_f64().unwrap_or(f64::INFINITY),
    );
    let markers = a["staging"]["markers"].as_array().unwrap().clone();
    for p in &pegs {
        let mine: Vec<&Value> = markers.iter().filter(|m| m["nodeId"] == *p).collect();
        let frames: Vec<u64> = mine.iter().map(|m| m["frame"].as_u64().unwrap()).collect();
        for must in [1, 2, 9999] {
            assert!(
                frames.contains(&must),
                "{p}: the tick at frame {must} (a key; 2 is also the current frame): {frames:?}"
            );
        }
        assert!(frames.windows(2).all(|f| f[0] < f[1]), "in frame order");
        for pair in mine.windows(2) {
            let (a0, a1) = (&pair[0]["at"], &pair[1]["at"]);
            let d = (a0[0].as_f64().unwrap() - a1[0].as_f64().unwrap())
                .hypot(a0[1].as_f64().unwrap() - a1[1].as_f64().unwrap());
            let f1 = pair[1]["frame"].as_u64().unwrap();
            assert!(
                d > 2.0 || [1, 2, 9999].contains(&f1),
                "{p}: frame {f1} kept within 2 px of the tick before it ({d})"
            );
        }
        for m in &mine {
            let (x, y) = (m["at"][0].as_f64().unwrap(), m["at"][1].as_f64().unwrap());
            assert!((0.0..=w).contains(&x) && (0.0..=ht).contains(&y), "{p}: a tick outside the view: {m}");
        }
        assert!(frames.len() > 3, "{p}: the path's other ticks are drawn too: {}", frames.len());
    }
    assert!(a["staging"]["thinned"] == true, "ticks within 2 px were left out");
    assert_eq!(a["staging"]["capped"], false, "the ceiling did not cut");
    // The press picks a kept tick: frame 9999's (the current frame's is never picked, 05 line 375).
    let t = markers.iter().find(|m| m["nodeId"] == pegs[0] && m["frame"] == 9999).unwrap();
    let at = (t["at"][0].as_f64().unwrap(), t["at"][1].as_f64().unwrap());
    let env = h.pointer(tt_executor::Origin::User, json!({"view": "topView", "events": [{"type": "down", "x": at.0, "y": at.1}, {"type": "up", "x": at.0, "y": at.1}]}));
    let cmds = env.result.unwrap()["commands"].clone();
    assert_eq!(cmds[0]["commandId"], "timeline.currentFrame.set", "{cmds}");
    assert_eq!(cmds[0]["params"]["frame"], 9999);
    assert_eq!(ok(&h, "app.state.get", json!({}))["frame"], 9999);
}

// 05:375: separated ticks at every integer frame in the small scene.
#[test]
fn small_scene_keeps_every_integer_tick() {
    let h = fixture();
    // Keep all 12 fields in view at zoom 1 (off-view ticks are excluded by handoff section 4).
    h.report_shell(tt_executor::host::ShellReport {
        view_sizes: Some(std::collections::BTreeMap::from([(
            "topView".into(),
            tt_executor::shell::Size { width: 2400.0, height: 1080.0 },
        )])),
        ..Default::default()
    });
    ok(&h, "view.zoom.set", json!({"viewId":"topView","zoom":1}));

    let p = ok(&h, "element.create", json!({"type":"peg","name":"Short"}))["elementIds"][0].clone();
    for (f, x) in [(1, -6), (24, 6)] {
        ok(&h, "anim.transform.set", json!({"nodeIds":[p],"target":"key","frame":f,"position":{"x":x}}));
    }
    ok(&h, "edit.selection.set", json!({"context":"staging","ids":[p]}));
    ok(&h, "anim.display.frameMarkers.set", json!({"enabled":true}));
    let a = answer(&h, "topView");
    for f in 1..=24 {
        assert!(
            a["staging"]["markers"].as_array().unwrap().iter().any(|m| m["nodeId"] == p && m["frame"] == f),
            "missing {f}"
        );
    }
}

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
fn map(h: &tt_executor::ExecutorHandle, v: &str, p: Value, from: &str) -> Value {
    ok(h, "anim.view.coords.get", json!({"viewId":v,"points":[p],"from":from}))["points"][0].clone()
}
// 05 lines 332-333,340-341: orthographic axes; 161-164 mathematical tolerance.
#[test]
fn round_trips_and_axis_signs() {
    let h = fixture();
    for v in ["topView", "sideView"] {
        for p in [json!({"x":123.125,"y":-45.75}), json!({"x":0,"y":0}), json!({"x":999,"y":802})] {
            let s = map(&h, v, p.clone(), "view");
            let b = map(&h, v, s, "scene");
            for a in ["x", "y"] {
                assert!((b[a].as_f64().unwrap() - p[a].as_f64().unwrap()).abs() < 1e-9);
            }
            let c = ok(&h, "view.coordinates.convert", json!({"viewId":v,"point":p,"from":"view","to":"scene"}));
            let b =
                ok(&h, "view.coordinates.convert", json!({"viewId":v,"point":c["point"],"from":"scene","to":"view"}));
            for a in ["x", "y"] {
                assert!((b["point"][a].as_f64().unwrap() - p[a].as_f64().unwrap()).abs() < 1e-9);
            }
        }
        let origin = map(&h, v, json!({"x":0,"y":0,"z":0}), "scene");
        let right =
            map(&h, v, if v == "topView" { json!({"x":1,"y":0,"z":0}) } else { json!({"x":0,"y":0,"z":-1}) }, "scene");
        let up =
            map(&h, v, if v == "topView" { json!({"x":0,"y":0,"z":-1}) } else { json!({"x":0,"y":1,"z":0}) }, "scene");
        assert!(right["x"].as_f64().unwrap() > origin["x"].as_f64().unwrap());
        assert_eq!(right["y"], origin["y"]);
        assert!(up["y"].as_f64().unwrap() < origin["y"].as_f64().unwrap());
        assert_eq!(up["x"], origin["x"]);
    }
}
// 05 lines 492,1122: default depth nudge is +0.01 field; Top projects Z vertically.
#[test]
fn depth_nudge_is_vertical_in_top() {
    let h = fixture();
    let b = "scene:\"Intro\"/element:\"Background\"";
    let z = get(&h, b)["transform"]["offset"]["z"].as_f64().unwrap();
    let before = map(&h, "topView", json!({"x":0,"y":0,"z":z}), "scene");
    let r = ok(&h, "anim.depth.move", json!({"nodeIds":[b],"direction":"forward"}));
    let next = r["z"][0].as_f64().unwrap();
    assert!((next - z - 0.01).abs() < 1e-9);
    let after = map(&h, "topView", json!({"x":0,"y":0,"z":next}), "scene");
    assert_eq!(before["x"], after["x"]);
    assert!(after["y"].as_f64().unwrap() > before["y"].as_f64().unwrap());
}

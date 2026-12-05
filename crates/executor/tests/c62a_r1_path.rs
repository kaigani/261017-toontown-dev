#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;
#[test]
fn removed_end_converts_control_then_last_key_removes_position() {
    let h = fixture();
    let n = "scene:\"Intro\"/element:\"Bob\"";
    ok(
        &h,
        "anim.path.set",
        json!({"nodeId":n,"points":[{"kind":"key","frame":1,"x":0,"y":0,"z":0},{"kind":"control","x":4,"y":0,"z":0},{"kind":"key","frame":24,"x":10,"y":0,"z":0}]}),
    );
    let pts = ok(&h, "anim.path.get", json!({"nodeId":n}))["points"].as_array().unwrap().clone();
    let expected = pts[1]["frame"].as_f64().unwrap().round();
    let env = run(&h, "anim.path.point.remove", json!({"pointIds":[pts[2]["id"]]}));
    // 05:719-724: endpoint conversion, derived rounded frame and envelope warning.
    assert_eq!(env.status, tt_executor::Status::Ok);
    assert!(env.warnings.iter().any(|w| w.code == "anim.pathEndConverted"), "{env:?}");
    let after = ok(&h, "anim.path.get", json!({"nodeId":n}))["points"].as_array().unwrap().clone();
    assert_eq!(after.last().unwrap()["kind"], "key");
    assert_eq!(after.last().unwrap()["frame"].as_f64(), Some(expected));
    assert_eq!(after.last().unwrap()["x"], pts[1]["x"]);
    ok(&h, "anim.path.point.remove", json!({"pointIds":[after[1]["id"]]}));
    let last = ok(&h, "anim.path.get", json!({"nodeId":n}))["points"][0]["id"].clone();
    ok(&h, "anim.path.point.remove", json!({"pointIds":[last]}));
    // 05:718-719: deleting the last key removes position animation entirely.
    assert!(get(&h, n)["channels"].get("position").is_none(), "{}", get(&h, n));
}

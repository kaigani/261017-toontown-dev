//! M6 C6.3 fix pass (builder), ruling F-131 item 4 (C63B-R1A-04; 05 line 976: Bone influence "shows its zone with a
//! bounding box and handles"): with the Bone influence tool active, the selected bone's zone is in the overlay whatever
//! *show influence* says, and the furniture's box is the zone's bounding box in view pixels; a custom region likewise
//! (its outline, and a handle on each vertex). Another tool with *show influence* off draws no zone.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";
const ARM: &str = "scene:\"Intro\"/element:\"Arm\"";

fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}

/// The Arm's zone points in view pixels, if the overlay draws its zone.
fn zone_in_view(h: &ExecutorHandle, arm: &str) -> Option<Vec<[f64; 2]>> {
    let sc = scene(h);
    let m: Vec<f64> = sc["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let zone = sc["staging"]["bones"]
        .as_array()?
        .iter()
        .flat_map(|s| s["zones"].as_array().unwrap().clone())
        .find(|z| z["boneId"] == arm)?;
    Some(
        zone["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
                [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
            })
            .collect(),
    )
}

fn bounds(points: &[[f64; 2]]) -> [f64; 4] {
    points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, q| {
        [a[0].min(q[0]), a[1].min(q[1]), a[2].max(q[0]), a[3].max(q[1])]
    })
}

fn bbox(f: &Value) -> [f64; 4] {
    let b: Vec<f64> = f["box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    [b[0], b[1], b[2], b[3]]
}

fn ready() -> (ExecutorHandle, String) {
    let h = fixture();
    ok(&h, "app.context.set", json!({"frame": 1}));
    let arm = get(&h, ARM)["id"].as_str().unwrap().to_owned();
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [arm]}));
    ok(&h, "anim.skeleton.set", json!({"skeletonId": RIG, "showInfluence": false}));
    (h, arm)
}

#[test]
fn bone_influence_draws_the_selected_zone_and_its_box() {
    let (h, arm) = ready();
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": ARM, "type": "elliptical", "lengthRadius": 1.0, "widthRadius": 0.4, "regionPath": []}),
    );
    ok(&h, "anim.tool.set", json!({"tool": "boneSetup"}));
    assert!(zone_in_view(&h, &arm).is_none(), "show influence off and another tool: no zone");
    ok(&h, "anim.tool.set", json!({"tool": "boneInfluence"}));
    let zone = zone_in_view(&h, &arm).expect("the Bone influence tool draws the selected bone's zone");
    assert_eq!(zone.len(), 32, "an elliptical zone sampled at 32 points");
    let f = scene(&h)["staging"]["furniture"].clone();
    assert_eq!(f["tool"], "scene:boneInfluence", "{f}");
    let (want, got) = (bounds(&zone), bbox(&f));
    for k in 0..4 {
        assert!((want[k] - got[k]).abs() < 1e-6, "the box is the zone's: {got:?} against {want:?}");
    }
    // The zone is wider than the bone (width radius 0.4 field across it), so the box is not the segment's.
    assert!(got[2] - got[0] > 1.0 && got[3] - got[1] > 1.0, "{got:?}");
    // The handles sit on the zone's box edges or inside it.
    for x in f["handles"].as_array().unwrap() {
        let (hx, hy) = (x["at"][0].as_f64().unwrap(), x["at"][1].as_f64().unwrap());
        assert!(hx >= got[0] - 1e-6 && hx <= got[2] + 1e-6 && hy >= got[1] - 1e-6 && hy <= got[3] + 1e-6, "{x}");
    }
}

#[test]
fn bone_influence_draws_a_custom_region_and_its_vertices() {
    let (h, arm) = ready();
    let region = json!([{"x": -1, "y": 0}, {"x": 2, "y": 0}, {"x": 2, "y": 3}, {"x": -1, "y": 2}]);
    ok(&h, "anim.bone.influence.set", json!({"boneId": ARM, "type": "elliptical", "regionPath": region}));
    ok(&h, "anim.tool.set", json!({"tool": "boneInfluence"}));
    let zone = zone_in_view(&h, &arm).expect("the region is drawn");
    assert_eq!(zone.len(), 4, "the region's outline is its vertices");
    let f = scene(&h)["staging"]["furniture"].clone();
    let vertices: Vec<[f64; 2]> = f["handles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["kind"] == "regionVertex")
        .map(|x| [x["at"][0].as_f64().unwrap(), x["at"][1].as_f64().unwrap()])
        .collect();
    assert_eq!(vertices.len(), 4, "a handle on each vertex: {f}");
    for (a, b) in vertices.iter().zip(&zone) {
        assert!((a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6, "{a:?} against {b:?}");
    }
    let (want, got) = (bounds(&zone), bbox(&f));
    for k in 0..4 {
        assert!((want[k] - got[k]).abs() < 1e-6, "the box is the region's: {got:?} against {want:?}");
    }
}

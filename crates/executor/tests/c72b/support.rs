//! Shared helpers of the C7.2b kernel tests: effects over squares, and the Camera view's answer.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{clear, solids, square};
use crate::common::*;

pub const INTRO: &str = "scene:\"Intro\"";

/// An element of the Intro scene by name.
pub fn el(name: &str) -> String {
    format!("scene:\"Intro\"/element:\"{name}\"")
}

/// The fixture without its own content, at frame 1, and opaque squares at the origin: Low, 3 fields wide, under Top, 1
/// wide.
pub fn squares() -> ExecutorHandle {
    let h = fixture();
    clear(&h);
    let c = solids(&h, 2);
    square(&h, "Low", 150.0, &c[0].0);
    square(&h, "Top", 50.0, &c[1].0);
    ok(&h, "app.context.set", json!({ "frame": 1 }));
    h
}

/// An effect over elements, all of the scene long.
pub fn over(h: &ExecutorHandle, ty: &str, name: &str, of: &[&str], params: Value) -> String {
    let ids: Vec<String> = of.iter().map(|n| el(n)).collect();
    let p = json!({ "type": ty, "sceneId": INTRO, "name": name, "childIds": ids, "startFrame": 1, "duration": 48,
                    "params": params });
    ok(h, "fx.create", p)["effectIds"][0].as_str().unwrap().to_owned()
}

/// Puts elements in a clip's mask.
pub fn mask(h: &ExecutorHandle, clip: &str, of: &[&str]) {
    let ids: Vec<String> = of.iter().map(|n| el(n)).collect();
    ok(h, "fx.paramElement.add", json!({ "effectId": clip, "slot": "mask", "elementIds": ids }));
}

pub fn set(h: &ExecutorHandle, effect: &str, values: Value) {
    ok(h, "fx.params.set", json!({ "effectId": effect, "values": values }));
}

pub fn place(h: &ExecutorHandle, name: &str, x: f64, y: f64, z: f64, rotation: f64) {
    let position = json!({ "x": x, "y": y, "z": z });
    let p = json!({ "nodeIds": [el(name)], "target": "static", "position": position, "rotation": rotation });
    ok(h, "anim.transform.set", p);
}

/// The Camera view's scene answer.
pub fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}

/// Puts an element, or an effect, under a new peg.
pub fn lift(h: &ExecutorHandle, name: &str, peg: &str) {
    let made = ok(h, "element.create", json!({ "type": "peg", "name": peg, "sceneId": INTRO }));
    ok(h, "element.parent.set", json!({ "elementIds": [el(name)], "parentId": made["elementIds"][0] }));
}

/// Shows or hides an element in the scene.
pub fn visible(h: &ExecutorHandle, element: &str, on: bool) {
    ok(h, "element.visibility.set", json!({ "elementIds": [element], "scope": "scene", "visible": on }));
}

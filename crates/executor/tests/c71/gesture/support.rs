//! Shared helpers of the Edit Texture tests: a fixture whose current drawing holds a linear gradient, a radial
//! gradient, a texture and a solid zone; the headless Drawing view's mapping; handle points; events; states.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::common::*;

/// Bob, whose drawing at frame 1 is current.
pub const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

/// The fixture's colours by swatch (Main: Skin solid, Sky linear, Glow radial, Fabric texture).
pub fn colour(h: &ExecutorHandle, name: &str) -> String {
    let doc = h.snapshot().unwrap().unwrap();
    doc.palettes()
        .flat_map(|p| p.swatches().iter().map(|s| (s.name().to_owned(), s.colour_id().as_str().to_owned())))
        .find(|(n, _)| n == name)
        .map(|(_, c)| c)
        .unwrap()
}

/// The painted zones of [`painted`].
#[derive(Debug, Clone)]
pub struct Zones {
    pub linear: String,
    pub radial: String,
    pub texture: String,
    pub solid: String,
}

/// A 100 x 60 rectangle at drawing `(x, 300)` on a new layer of the current drawing, its zone painted `colour`: the
/// zone's id after painting.
fn rect(h: &ExecutorHandle, x: f64, colour: &str) -> String {
    let r = ok(
        h,
        "draw.rectangle.add",
        json!({ "from": {"x": x, "y": 300}, "to": {"x": x + 100.0, "y": 360}, "layer": "new" }),
    );
    ok(h, "colour.paint.apply", json!({ "objectIds": [r["zoneIds"][0]], "colourId": colour }));
    let lid = r["layerId"].as_str().unwrap();
    let d = ok(h, "draw.drawing.get", json!({}));
    let layer = d["nodes"].as_array().unwrap().iter().find(|n| n["id"] == lid).unwrap().clone();
    layer["zones"][0]["id"].as_str().unwrap().to_owned()
}

/// The fixture with Bob current at frame 1 and four painted zones; the Edit Texture tool is not yet active.
pub fn painted() -> (ExecutorHandle, Zones) {
    let h = fixture();
    ok(&h, "app.context.set", json!({ "elementId": BOB, "frame": 1 }));
    let z = Zones {
        linear: rect(&h, 300.0, &colour(&h, "Sky")),
        radial: rect(&h, 500.0, &colour(&h, "Glow")),
        texture: rect(&h, 700.0, &colour(&h, "Fabric")),
        solid: rect(&h, 100.0, &colour(&h, "Skin")),
    };
    (h, z)
}

/// [`painted`] with the Edit Texture tool active and `object` selected.
pub fn selected(pick: fn(&Zones) -> String) -> (ExecutorHandle, Zones) {
    let (h, z) = painted();
    ok(&h, "tool.active.set", json!({ "toolId": "editTexture" }));
    ok(&h, "draw.selection.set", json!({ "by": "ids", "ids": [pick(&z)] }));
    (h, z)
}

/// The headless Drawing view's mapping (SI-063): drawing unit -> view pixel.
pub fn view(x: f64, y: f64) -> (f64, f64) {
    (x + 960.0, 540.0 - y)
}

/// View pixel -> drawing unit.
pub fn drawing(vx: f64, vy: f64) -> (f64, f64) {
    (vx - 960.0, 540.0 - vy)
}

/// Unit point `(u, v)` through matrix `m`, in drawing units.
pub fn unit(m: &[f64; 6], u: f64, v: f64) -> (f64, f64) {
    (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5])
}

/// An object's stored mapping matrix.
pub fn matrix(h: &ExecutorHandle, object: &str) -> [f64; 6] {
    let r = ok(h, "colour.fillMapping.get", json!({ "objectId": object }));
    serde_json::from_value(r["matrix"].clone()).unwrap()
}

/// A press, moves and a release through view points, with modifiers held.
pub fn events(points: &[(f64, f64)], mods: &[&str]) -> Vec<Value> {
    let n = points.len();
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let ty = if i == 0 {
                "down"
            } else if i + 1 == n {
                "up"
            } else {
                "move"
            };
            json!({ "type": ty, "x": p.0, "y": p.1, "modifiers": mods })
        })
        .collect()
}

/// A straight drag from `a` to `b` in view pixels, through its middle.
pub fn line(a: (f64, f64), b: (f64, f64)) -> Vec<(f64, f64)> {
    vec![a, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), b]
}

/// The window's way: the press recorded with `fill_press`, the gesture committed with the grab.
pub fn window(h: &ExecutorHandle, points: &[(f64, f64)], mods: &[&str]) -> tt_executor::Envelope {
    let press =
        h.fill_press(json!({ "view": "drawingView", "x": points[0].0, "y": points[0].1, "modifiers": mods })).unwrap();
    h.pointer_in_window_grab(
        Origin::User,
        json!({ "view": "drawingView", "events": events(points, mods) }),
        press["grabId"].as_u64(),
    )
}

/// The agent's way: a `pointer` call with the same samples.
pub fn headless(h: &ExecutorHandle, points: &[(f64, f64)], mods: &[&str]) -> tt_executor::Envelope {
    h.pointer(Origin::User, json!({ "view": "drawingView", "events": events(points, mods) }))
}

/// The commands a gesture's answer lists.
pub fn commands(env: &tt_executor::Envelope) -> Vec<Value> {
    env.result.as_ref().unwrap()["commands"].as_array().unwrap().clone()
}

/// Every document entry as canonical JSON, without creation times.
pub fn canonical(h: &ExecutorHandle) -> Vec<String> {
    let d = h.snapshot().unwrap().unwrap();
    d.entry_keys()
        .into_iter()
        .map(|k| {
            let mut v = d.entry_raw_json(&k).unwrap();
            if let Some(o) = v.as_object_mut() {
                o.remove("createdAt");
            }
            tt_model::canonical::to_canonical_string(&v).unwrap()
        })
        .collect()
}

/// The undo history's position and total.
pub fn history(h: &ExecutorHandle) -> (u64, u64) {
    let r = ok(h, "edit.history.get", json!({}));
    (r["position"].as_u64().unwrap(), r["total"].as_u64().unwrap())
}

/// The scene answer's Edit Texture overlay (`null` when absent).
pub fn overlay(h: &ExecutorHandle) -> Value {
    let s = serde_json::to_value(h.canvas_scene("drawingView").unwrap()).unwrap();
    s.get("fillMapping").cloned().unwrap_or(Value::Null)
}

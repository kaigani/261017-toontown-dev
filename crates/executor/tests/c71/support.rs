//! Shared helpers of the C7.1a colour tests: the fixture's palettes, events, history labels and the three readers of
//! the current colour.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;

/// The fixture's first palette (styles Day and Night; swatches Skin, Sky, Glow, Fabric, Ink).
pub const MAIN: &str = "palette:\"Main\"";
/// The fixture's second palette (style Default; swatch White).
pub const EFFECTS: &str = "palette:\"Effects\"";

/// The fixture with its Effects palette hidden (03 §1.2: an internal palette; no command makes one, a loaded document
/// can hold one).
pub fn fixture_with_hidden_effects() -> ExecutorHandle {
    let mut parts = tt_model::fixture::sample_parts(1).unwrap();
    let effects = parts.palettes.iter_mut().find(|p| p.name() == "Effects").unwrap();
    let mut v = tt_model::object::to_json(effects).unwrap();
    v["hidden"] = json!(true);
    *effects = tt_model::object::from_json(&v).unwrap();
    let doc = tt_model::document::Document::from_parts(parts).unwrap();
    let h = ExecutorHandle::spawn(tt_executor::ExecutorConfig { budget: std::time::Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(doc, None, false).is_ok());
    h
}

/// A swatch of Main by name.
pub fn sw(name: &str) -> String {
    format!("palette:\"Main\"/swatch:\"{name}\"")
}

/// A style of Main by name.
pub fn st(name: &str) -> String {
    format!("palette:\"Main\"/style:\"{name}\"")
}

/// The events `f` emits, in order.
pub fn events(h: &ExecutorHandle, f: impl FnOnce()) -> Vec<(String, Value)> {
    let rx = h.subscribe();
    f();
    rx.try_iter().map(|e| (e.name, e.payload)).collect()
}

/// The payloads of one event.
pub fn named<'a>(e: &'a [(String, Value)], name: &str) -> Vec<&'a Value> {
    e.iter().filter(|(n, _)| n == name).map(|(_, p)| p).collect()
}

/// The undo history: `(labels up to the position, total)`.
pub fn history(h: &ExecutorHandle) -> (Vec<String>, u64) {
    let r = ok(h, "edit.history.get", json!({ "limit": 100 }));
    let pos = r["position"].as_u64().unwrap();
    let labels = r["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["index"].as_u64().unwrap() <= pos)
        .map(|e| e["label"].as_str().unwrap().to_owned())
        .collect();
    (labels, r["total"].as_u64().unwrap())
}

/// The label of the last undoable step.
pub fn last_label(h: &ExecutorHandle) -> String {
    history(h).0.last().cloned().unwrap_or_default()
}

/// A palette object.
pub fn palette(h: &ExecutorHandle, r: &str) -> Value {
    ok(h, "colour.palette.get", json!({ "paletteId": r }))
}

/// Visible palette names in list order.
pub fn palette_names(h: &ExecutorHandle) -> Vec<String> {
    ok(h, "colour.palette.list", json!({}))["palettes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

/// A swatch's colour id.
pub fn colour_id(h: &ExecutorHandle, r: &str) -> String {
    ok(h, "colour.swatch.get", json!({ "colourId": r }))["swatch"]["colourId"].as_str().unwrap().to_owned()
}

/// A palette's id.
pub fn palette_id(h: &ExecutorHandle, r: &str) -> String {
    palette(h, r)["id"].as_str().unwrap().to_owned()
}

/// A style's id.
pub fn style_id(h: &ExecutorHandle, palette_ref: &str, name: &str) -> String {
    palette(h, palette_ref)["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap_or_else(|| panic!("no style {name}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Swatch names of a palette in order.
pub fn swatch_names(h: &ExecutorHandle, r: &str) -> Vec<String> {
    palette(h, r)["swatches"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().to_owned()).collect()
}

/// The current `(paletteId, colourId)` as every reader answers it (design note 1 §3, one state, one answer):
/// `colour.current.get`, `colour.palette.list`'s `currentPaletteId` and the Drawing view's `currentColour`. Panics when
/// they disagree.
pub fn current(h: &ExecutorHandle) -> (Option<String>, Option<String>) {
    let c = ok(h, "colour.current.get", json!({}));
    let list = ok(h, "colour.palette.list", json!({}));
    let scene = serde_json::to_value(h.canvas_scene("drawingView").unwrap()).unwrap();
    let pal = c["paletteId"].as_str().map(str::to_owned);
    let col = c["colourId"].as_str().map(str::to_owned);
    assert_eq!(list["currentPaletteId"].as_str().map(str::to_owned), pal, "palette.list against current.get");
    assert_eq!(scene["currentColour"].as_str().map(str::to_owned), col, "the canvas against current.get");
    if let Some(col) = &col {
        assert_eq!(c["swatch"]["colourId"], json!(col), "current.get's swatch is the current colour");
    } else {
        assert!(c["swatch"].is_null());
    }
    (pal, col)
}

/// The scene style map of the current scene.
pub fn scene_styles(h: &ExecutorHandle) -> Value {
    ok(h, "colour.sceneStyles.get", json!({}))["styles"].clone()
}

/// The palette map invariant (design note 1 §4.2): every scene's style map has one entry per palette, naming a style
/// of that palette.
pub fn check_scene_maps(h: &ExecutorHandle) {
    let pals = ok(h, "colour.palette.list", json!({ "includeHidden": true }))["palettes"].clone();
    let scenes = ok(h, "doc.object.find", json!({ "type": "scene", "limit": 100 }))["items"].clone();
    for sc in scenes.as_array().unwrap() {
        let id = sc["id"].as_str().unwrap();
        let styles = ok(h, "colour.sceneStyles.get", json!({ "sceneId": id }))["styles"].clone();
        let map = styles.as_object().unwrap();
        assert_eq!(map.len(), pals.as_array().unwrap().len(), "scene {id}: {styles}");
        for p in pals.as_array().unwrap() {
            let chosen = &map[p["id"].as_str().unwrap()];
            assert!(
                p["styles"].as_array().unwrap().iter().any(|s| s["id"] == *chosen),
                "scene {id}: palette {} maps to {chosen}, not one of its styles",
                p["name"]
            );
        }
    }
}

/// Everything colour-related the document holds, for before/after comparisons.
pub fn colour_state(h: &ExecutorHandle) -> Value {
    let pals = ok(h, "colour.palette.list", json!({ "includeHidden": true }))["palettes"].clone();
    let full: Vec<Value> = pals
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let mut v = palette(h, p["id"].as_str().unwrap());
            strip_revs(&mut v);
            v
        })
        .collect();
    json!({ "palettes": full, "sceneStyles": scene_styles(h) })
}

fn strip_revs(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("rev");
            m.values_mut().for_each(strip_revs);
        }
        Value::Array(a) => a.iter_mut().for_each(strip_revs),
        _ => {}
    }
}

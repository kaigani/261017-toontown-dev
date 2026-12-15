//! Design note 1 §8: a colour no palette defines is drawn from the drawing's recovery copy, else in the fallback grey,
//! by the final renderer and in the canvas table, and the two agree. Each picture is compared with a fixture where the
//! colour is defined with the expected value; a control case shows the colour is in the picture at all.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

/// The drawing that uses Ink.
fn ink_drawing(h: &ExecutorHandle) -> String {
    let ink = colour_id(h, &sw("Ink"));
    ok(h, "colour.usage.list", json!({ "colourId": ink }))["uses"][0]["drawingId"].as_str().unwrap().to_owned()
}

fn render(h: &ExecutorHandle, drawing: &str, style: Option<&str>) -> Value {
    let mut p = json!({ "drawingId": drawing, "width": 128 });
    if let Some(s) = style {
        p["styleId"] = json!(s);
    }
    ok(h, "draw.drawing.render", p)
}

/// Ink defined as `day` and `night` (styleId each).
fn ink_as(h: &ExecutorHandle, day: &str, night: &str) {
    ok(h, "colour.swatch.set", json!({ "colourId": sw("Ink"), "styleId": st("Day"), "rgba": day }));
    ok(h, "colour.swatch.set", json!({ "colourId": sw("Ink"), "styleId": st("Night"), "rgba": night }));
}

/// A recovery entry for Ink with these values; `fake_styles` gives the copy style ids of its own, keeping the names.
fn copy_of_ink(h: &ExecutorHandle, day: &str, night: &str, fake_styles: bool) -> Value {
    let p = palette(h, MAIN);
    let mut swatch = ok(h, "colour.swatch.get", json!({ "colourId": sw("Ink") }))["swatch"].clone();
    let ids: Vec<(String, String)> = p["styles"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let id = if fake_styles { format!("sty_{:0>26}", i + 1) } else { s["id"].as_str().unwrap().to_owned() };
            (id, s["name"].as_str().unwrap().to_owned())
        })
        .collect();
    let mut values = serde_json::Map::new();
    for (id, name) in &ids {
        values.insert(id.clone(), json!({ "rgba": if name == "Day" { day } else { night } }));
    }
    swatch["values"] = Value::Object(values);
    json!({
        "colourId": swatch["colourId"],
        "paletteId": p["id"],
        "paletteName": "Main",
        "styles": ids.iter().map(|(id, name)| json!({ "styleId": id, "styleName": name })).collect::<Vec<_>>(),
        "swatch": swatch,
    })
}

fn sha(r: &Value) -> &Value {
    &r["pixelsSha256"]
}

#[test]
fn without_a_copy_the_renderer_draws_grey_and_warns() {
    let h = fixture();
    let d = ink_drawing(&h);
    let ink = colour_id(&h, &sw("Ink"));
    let original = render(&h, &d, None);
    ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink") }));
    // The deletion leaves the drawing a copy (ruling G-18 item 1): a copy cleared afterwards is the no-copy state.
    ok(&h, "doc.object.patch", json!({ "targets": [d], "props": { "colourRecovery": [] } }));
    let deleted = render(&h, &d, None);
    let warned = deleted["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["code"] == "render.colourMissing" && w["colourId"] == json!(ink));
    assert!(warned, "{}", deleted["warnings"]);
    let grey = fixture();
    ink_as(&grey, "#808080FF", "#808080FF");
    let expected = render(&grey, &d, None);
    assert_eq!(sha(&deleted), sha(&expected), "the deleted colour is drawn in #808080FF");
    assert_ne!(sha(&original), sha(&expected), "control: Ink is in the picture and is not grey");
    // The canvas has no entry for it: the window draws a solid slot it lacks in grey.
    let scene = serde_json::to_value(h.canvas_scene("drawingView").unwrap()).unwrap();
    assert!(scene["colours"].get(&ink).is_none());
}

#[test]
fn with_a_copy_the_renderer_and_the_canvas_draw_its_value_in_the_walks_style() {
    for fake_styles in [false, true] {
        let h = fixture();
        let d = ink_drawing(&h);
        let ink = colour_id(&h, &sw("Ink"));
        let copy = copy_of_ink(&h, "#00FF00FF", "#0000FFFF", fake_styles);
        // The deletion writes Ink's own definition as the copy (ruling G-18 item 1); this copy replaces it after.
        ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink") }));
        ok(&h, "doc.object.patch", json!({ "targets": [d], "props": { "colourRecovery": [copy] } }));
        let expected = fixture();
        ink_as(&expected, "#00FF00FF", "#0000FFFF");
        let night = style_id(&h, MAIN, "Night");
        for style in [None, Some(night.as_str())] {
            let got = render(&h, &d, style);
            let want = render(&expected, &d, style);
            assert_eq!(sha(&got), sha(&want), "copy with its own style ids {fake_styles}, style {style:?}");
        }
        assert_ne!(
            sha(&render(&h, &d, None)),
            sha(&render(&h, &d, Some(&night))),
            "control: the two styles' copies differ in the picture"
        );
        // The Drawing view shows the drawing: its element current at the frame that exposes it.
        let el = ok(&h, "draw.drawing.get", json!({ "drawingId": d }))["elementId"].clone();
        ok(&h, "app.context.set", json!({ "elementId": el, "frame": 1 }));
        let scene = serde_json::to_value(h.canvas_scene("drawingView").unwrap()).unwrap();
        let shown = scene["entries"].as_array().unwrap().iter().any(|e| e["drawingId"] == json!(d));
        assert!(shown, "the fixture's Drawing view shows the drawing that uses Ink: {}", scene["entries"]);
        assert_eq!(scene["colours"][&ink], json!([0, 0, 255, 255]), "the Drawing view takes the scene's style, Night");
    }
}

#[test]
fn a_recovered_texture_whose_image_is_gone_is_grey() {
    let h = fixture();
    let d = ink_drawing(&h);
    let mut copy = copy_of_ink(&h, "#000000FF", "#000000FF", false);
    copy["swatch"]["kind"] = json!("texture");
    let values = copy["swatch"]["values"].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    for k in values {
        copy["swatch"]["values"][&k] = json!({ "image": "textures/gone.png", "tile": true });
    }
    ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink") }));
    // The copy is set after the deletion (which writes Ink's own definition, ruling G-18 item 1). A refused setup
    // fails the test (ruling G-17 item 10).
    ok(&h, "doc.object.patch", json!({ "targets": [d], "props": { "colourRecovery": [copy] } }));
    let got = render(&h, &d, None);
    let grey = fixture();
    ink_as(&grey, "#808080FF", "#808080FF");
    assert_eq!(sha(&got), sha(&render(&grey, &d, None)));
}

/// Finding SB-07 (ruling G-16 item 6): two shown drawings hold different copies of one missing colour; the canvas
/// table gives each drawing its own (`<drawingId>/<colourId>`, docs/canvas-format.md §21) and the final renderer
/// draws each drawing in its own, so the two agree per drawing.
#[test]
fn two_drawings_with_different_copies_each_draw_their_own() {
    // The same steps on each handle give the same ids (the logical clock): a second drawing painted with Ink.
    let setup = |h: &ExecutorHandle| -> (String, String) {
        let a = ink_drawing(h);
        let scene = ok(h, "doc.object.find", json!({ "type": "scene", "limit": 1 }))["items"][0]["id"].clone();
        let made = ok(h, "element.create", json!({ "type": "drawing", "name": "Second", "sceneId": scene }));
        let other = made["elementIds"][0].clone();
        ok(h, "app.context.set", json!({ "elementId": other, "frame": 1 }));
        let r =
            ok(h, "draw.rectangle.add", json!({ "from": {"x": 0, "y": 0}, "to": {"x": 60, "y": 60}, "layer": "new" }));
        ok(h, "colour.paint.apply", json!({ "objectIds": [r["zoneIds"][0]], "colourId": colour_id(h, &sw("Ink")) }));
        let ink = colour_id(h, &sw("Ink"));
        let uses = ok(h, "colour.usage.list", json!({ "colourId": ink }))["uses"].clone();
        let b = uses
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["drawingId"].as_str().unwrap().to_owned())
            .find(|d| *d != a)
            .unwrap();
        assert_ne!(a, b);
        (a, b)
    };
    let h = fixture();
    let (a, b) = setup(&h);
    let ink = colour_id(&h, &sw("Ink"));
    let red = copy_of_ink(&h, "#FF0000FF", "#FF0000FF", true);
    let blue = copy_of_ink(&h, "#0000FFFF", "#0000FFFF", true);
    ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink") }));
    ok(&h, "doc.object.patch", json!({ "targets": [a], "props": { "colourRecovery": [red] } }));
    ok(&h, "doc.object.patch", json!({ "targets": [b], "props": { "colourRecovery": [blue] } }));
    // The final renderer: each drawing in its own copy, as if Ink were defined so.
    for (d, value) in [(&a, "#FF0000FF"), (&b, "#0000FFFF")] {
        let want = fixture();
        assert_eq!(setup(&want), (a.clone(), b.clone()), "the same ids");
        ink_as(&want, value, value);
        assert_eq!(sha(&render(&h, d, None)), sha(&render(&want, d, None)), "{d} in {value}");
    }
    assert_ne!(sha(&render(&h, &a, None)), sha(&render(&h, &b, None)), "control: the two pictures differ");
    // The canvas: the Camera view shows both, each with its own entry.
    let scene = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    for d in [&a, &b] {
        let shown = scene["entries"].as_array().unwrap().iter().any(|e| e["drawingId"] == json!(d));
        assert!(shown, "{d} is shown: {}", scene["entries"]);
    }
    assert_eq!(scene["colours"][format!("{a}/{ink}")], json!([255, 0, 0, 255]), "{}", scene["colours"]);
    assert_eq!(scene["colours"][format!("{b}/{ink}")], json!([0, 0, 255, 255]), "{}", scene["colours"]);
}

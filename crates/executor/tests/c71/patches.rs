//! AG-02 for the colour properties (M7 C7.1a): a patch of a property whose `x-command` is a C7.1 command is applied by
//! that command's handler, with its rules, refusals and events: palette, style and swatch names, a swatch's kind and
//! values, a scene's palette styles. A drawing's recovery list stays plain data.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

fn patch(h: &ExecutorHandle, target: &str, ops: Value) -> tt_executor::Envelope {
    run(h, "doc.object.patch", json!({ "targets": [target], "ops": ops }))
}

#[test]
fn names_follow_their_rename_commands() {
    let h = fixture();
    let pal = palette_id(&h, EFFECTS);
    let ev = events(&h, || {
        assert!(patch(&h, &pal, json!([{ "op": "replace", "path": "/name", "value": "FX" }])).is_ok());
    });
    assert_eq!(palette_names(&h), ["Main", "FX"]);
    assert_eq!(named(&ev, "colour.palette.changed"), [&json!({ "paletteId": pal, "change": "renamed" })]);
    let e = patch(&h, &pal, json!([{ "op": "replace", "path": "/name", "value": "Main" }])).error.unwrap();
    assert_eq!(e.code, "colour.nameExists", "the command's refusal: {e:?}");
    let night = style_id(&h, MAIN, "Night");
    assert!(patch(&h, &night, json!([{ "op": "replace", "path": "/name", "value": "Evening" }])).is_ok());
    assert_eq!(style_id(&h, MAIN, "Evening"), night);
    let e = patch(&h, &night, json!([{ "op": "replace", "path": "/name", "value": "Day" }])).error.unwrap();
    assert_eq!(e.code, "colour.nameExists");
    let skin = colour_id(&h, &sw("Skin"));
    let ev = events(&h, || {
        assert!(run(&h, "doc.object.patch", json!({ "targets": [skin], "props": { "name": "Face" } })).is_ok());
    });
    assert_eq!(swatch_names(&h, MAIN)[0], "Face");
    assert_eq!(named(&ev, "colour.swatch.changed").len(), 1, "{ev:?}");
}

#[test]
fn a_swatch_kind_and_values_follow_swatch_set() {
    let h = fixture();
    let fabric = colour_id(&h, &sw("Fabric"));
    let e = patch(&h, &fabric, json!([{ "op": "replace", "path": "/kind", "value": "solid" }])).error.unwrap();
    assert_eq!(e.code, "colour.kindChangeNotAllowed", "{e:?}");
    let ink = colour_id(&h, &sw("Ink"));
    assert!(patch(&h, &ink, json!([{ "op": "replace", "path": "/kind", "value": "linearGradient" }])).is_ok());
    let s = ok(&h, "colour.swatch.get", json!({ "colourId": ink }))["swatch"].clone();
    assert_eq!(s["kind"], "linearGradient");
    let values = s["values"].as_object().unwrap();
    assert_eq!(values.len(), 2, "both styles: {s}");
    assert!(values.values().all(|v| v["stops"].as_array().unwrap().len() == 2), "{s}");
    let skin = colour_id(&h, &sw("Skin"));
    let (day, night) = (style_id(&h, MAIN, "Day"), style_id(&h, MAIN, "Night"));
    let before = ok(&h, "colour.swatch.get", json!({ "colourId": skin }))["swatch"]["values"][&day].clone();
    let path = format!("/values/{night}");
    assert!(patch(&h, &skin, json!([{ "op": "replace", "path": path, "value": { "rgba": "#123456FF" } }])).is_ok());
    let s = ok(&h, "colour.swatch.get", json!({ "colourId": skin }))["swatch"].clone();
    assert_eq!(s["values"][&night]["rgba"], "#123456FF");
    assert_eq!(s["values"][&day], before);
    let steps = history(&h);
    let e = patch(&h, &skin, json!([{ "op": "replace", "path": path, "value": { "rgba": "red" } }])).error.unwrap();
    assert_ne!(e.code, "internal");
    assert_eq!(history(&h), steps, "the refusal left the history as it was");
}

#[test]
fn a_scenes_palette_styles_follow_style_select() {
    let h = fixture();
    let scene = ok(&h, "colour.sceneStyles.get", json!({}))["sceneId"].as_str().unwrap().to_owned();
    let main = palette_id(&h, MAIN);
    let day = style_id(&h, MAIN, "Day");
    let ev = events(&h, || {
        let path = format!("/paletteStyles/{main}");
        assert!(patch(&h, &scene, json!([{ "op": "replace", "path": path, "value": day }])).is_ok());
    });
    assert_eq!(scene_styles(&h)[&main], json!(day));
    assert_eq!(named(&ev, "colour.sceneStyle.changed").len(), 1, "{ev:?}");
    // A style of another palette is the command's refusal.
    let other = palette(&h, EFFECTS)["styles"][0]["id"].clone();
    let path = format!("/paletteStyles/{main}");
    let e = patch(&h, &scene, json!([{ "op": "replace", "path": path, "value": other }])).error.unwrap();
    assert_ne!(e.code, "internal");
    // The whole map goes entry by entry.
    let mut map = scene_styles(&h);
    map[&main] = json!(style_id(&h, MAIN, "Night"));
    assert!(patch(&h, &scene, json!([{ "op": "replace", "path": "/paletteStyles", "value": map }])).is_ok());
    assert_eq!(scene_styles(&h), map);
    check_scene_maps(&h);
}

#[test]
fn a_drawings_recovery_list_is_plain_data() {
    let h = fixture();
    let ink = colour_id(&h, &sw("Ink"));
    let d =
        ok(&h, "colour.usage.list", json!({ "colourId": ink }))["uses"][0]["drawingId"].as_str().unwrap().to_owned();
    let r = run(&h, "doc.object.patch", json!({ "targets": [d], "props": { "colourRecovery": [] } }));
    assert!(r.is_ok(), "{r:?}");
}

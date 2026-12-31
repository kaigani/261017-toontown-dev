//! Design note 1 §4.4: swatch create (each kind, copyFrom, index, the §5.1 initial values), set (each field, `"all"`,
//! kind conversions, the three labels), delete (with `replaceWith`), move (bounds), list and get.

use serde_json::{Value, json};

use crate::common::*;
use crate::support::*;

fn swatch(h: &tt_executor::ExecutorHandle, r: &str) -> Value {
    ok(h, "colour.swatch.get", json!({ "colourId": r }))["swatch"].clone()
}

#[test]
fn create_places_the_swatch_after_the_current_one_and_makes_it_current() {
    let h = fixture();
    assert_eq!(current(&h).1, Some(colour_id(&h, &sw("Skin"))));
    let mut r = json!(null);
    let ev = events(&h, || {
        r = ok(&h, "colour.swatch.create", json!({ "name": "Orange", "value": { "rgba": "#FF8000FF" } }))
    });
    assert_eq!(r["index"], 1, "after the current swatch: {r}");
    assert_eq!(swatch_names(&h, MAIN), ["Skin", "Orange", "Sky", "Glow", "Fabric", "Ink"]);
    assert_eq!(current(&h).1.as_deref(), r["colourId"].as_str(), "makeCurrent defaults to true");
    assert_eq!(last_label(&h), "Add Colour");
    let ch = named(&ev, "colour.swatch.changed");
    assert_eq!(ch.len(), 1);
    assert_eq!(ch[0]["change"], "created");
    let s = swatch(&h, r["colourId"].as_str().unwrap());
    for v in s["values"].as_object().unwrap().values() {
        assert_eq!(v["rgba"], "#FF8000FF", "`value` sets every style");
    }
    // `index` overrides, `makeCurrent: false` leaves the current colour.
    let cur = current(&h);
    let r = ok(&h, "colour.swatch.create", json!({ "paletteId": MAIN, "index": 0, "makeCurrent": false }));
    assert_eq!(r["index"], 0);
    assert_eq!(current(&h), cur);
}

#[test]
fn create_without_a_value_takes_the_current_colour_and_copy_from_copies() {
    let h = fixture();
    let skin = swatch(&h, &sw("Skin"));
    let night = style_id(&h, MAIN, "Night");
    let r = ok(&h, "colour.swatch.create", json!({ "makeCurrent": false }));
    let s = swatch(&h, r["colourId"].as_str().unwrap());
    assert_eq!(s["kind"], "solid");
    for v in s["values"].as_object().unwrap().values() {
        assert_eq!(*v, skin["values"][&night], "03 §5.1 item 2: the current colour's value in the scene's style");
    }
    let r = ok(&h, "colour.swatch.create", json!({ "copyFrom": sw("Sky"), "makeCurrent": false }));
    let (a, b) = (swatch(&h, &sw("Sky")), swatch(&h, r["colourId"].as_str().unwrap()));
    assert_eq!((&a["kind"], &a["values"]), (&b["kind"], &b["values"]));
    let r = ok(
        &h,
        "colour.swatch.create",
        json!({ "kind": "radialGradient", "value": { "stops": [{ "position": 0, "rgba": "#000000FF" }, { "position": 1, "rgba": "#FFFFFFFF" }] } }),
    );
    assert_eq!(swatch(&h, r["colourId"].as_str().unwrap())["kind"], "radialGradient");
    let e = err(&h, "colour.swatch.create", json!({ "kind": "texture" }));
    assert_ne!(e.code, "internal", "a texture needs an image: {e:?}");
}

#[test]
fn set_changes_one_style_or_all_with_its_label_and_event() {
    let h = fixture();
    let (day, night) = (style_id(&h, MAIN, "Day"), style_id(&h, MAIN, "Night"));
    let before = swatch(&h, &sw("Skin"));
    let mut r = json!(null);
    let ev = events(&h, || r = ok(&h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "rgba": "#FFE0C8FF" })));
    assert_eq!(r["swatch"]["values"][&night]["rgba"], "#FFE0C8FF", "the current scene's style");
    assert_eq!(r["swatch"]["values"][&day], before["values"][&day], "the other style is kept");
    assert_eq!(last_label(&h), "Edit Colour");
    let ch = named(&ev, "colour.swatch.changed");
    assert_eq!(ch.len(), 1);
    assert_eq!((&ch[0]["change"], &ch[0]["styleId"]), (&json!("edited"), &json!(night)));
    let ev = events(&h, || {
        ok(&h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "styleId": "all", "rgba": "#010203FF" }));
    });
    let s = swatch(&h, &sw("Skin"));
    assert_eq!((&s["values"][&day]["rgba"], &s["values"][&night]["rgba"]), (&json!("#010203FF"), &json!("#010203FF")));
    assert!(named(&ev, "colour.swatch.changed")[0].get("styleId").is_none(), "no styleId when every style changed");
    ok(&h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "deformable": true }));
    assert_eq!(last_label(&h), "Change Deformable Attribute");
    ok(&h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "name": "Face" }));
    assert_eq!(swatch(&h, &colour_id(&h, "palette:\"Main\"/swatch:\"Face\""))["name"], "Face");
    let e = err(&h, "colour.swatch.set", json!({ "colourId": sw("Face"), "stops": [] }));
    assert_ne!(e.code, "internal");
}

#[test]
fn kind_conversions_follow_6_4_and_texture_never_converts() {
    let h = fixture();
    let ink = swatch(&h, &sw("Ink"));
    let r = ok(&h, "colour.swatch.set", json!({ "colourId": sw("Ink"), "kind": "radialGradient", "styleId": "all" }));
    for (st, v) in r["swatch"]["values"].as_object().unwrap() {
        let c = &ink["values"][st]["rgba"];
        assert_eq!(*v, json!({ "stops": [{ "position": 0.0, "rgba": c }, { "position": 1.0, "rgba": c }] }), "{st}");
    }
    let r = ok(&h, "colour.swatch.set", json!({ "colourId": sw("Ink"), "kind": "linearGradient", "styleId": "all" }));
    assert_eq!(r["swatch"]["kind"], "linearGradient");
    let sky = swatch(&h, &sw("Sky"));
    let r = ok(&h, "colour.swatch.set", json!({ "colourId": sw("Sky"), "kind": "solid", "styleId": "all" }));
    for (st, v) in r["swatch"]["values"].as_object().unwrap() {
        assert_eq!(v["rgba"], sky["values"][st]["stops"][0]["rgba"], "gradient to solid: the first stop, {st}");
    }
    let before = swatch(&h, &sw("Fabric"));
    assert_eq!(before["kind"], "texture");
    for kind in ["solid", "linearGradient"] {
        let e = err(&h, "colour.swatch.set", json!({ "colourId": sw("Fabric"), "kind": kind, "styleId": "all" }));
        assert_eq!(e.code, "colour.kindChangeNotAllowed", "{e:?}");
    }
    let e = err(&h, "colour.swatch.set", json!({ "colourId": sw("Ink"), "kind": "texture", "styleId": "all" }));
    assert_eq!(e.code, "colour.kindChangeNotAllowed");
    assert_eq!(swatch(&h, &sw("Fabric")), before);
}

#[test]
fn delete_with_and_without_replacement() {
    let h = fixture();
    let ink = colour_id(&h, &sw("Ink"));
    let r = ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink") }));
    assert!(r["orphanedReferences"].as_u64().unwrap() > 0, "Ink is used: {r}");
    assert_eq!(r["replaced"], 0);
    assert_eq!(last_label(&h), "Remove Colour");
    let missing = ok(&h, "colour.missing.list", json!({}));
    assert!(missing.to_string().contains(&ink), "{missing}");
    ok(&h, "edit.undo", json!({}));
    let skin_uses = |h: &tt_executor::ExecutorHandle| {
        let skin = colour_id(h, &sw("Skin"));
        ok(h, "colour.usage.list", json!({ "colourId": skin }))["uses"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| ["zones", "lines", "brushStrokes", "texts"].iter().map(|k| u[k].as_u64().unwrap()).sum::<u64>())
            .sum::<u64>()
    };
    let before = skin_uses(&h);
    let steps = history(&h).0.len();
    let r = ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink"), "replaceWith": sw("Skin") }));
    assert_eq!(r["orphanedReferences"], 0, "{r}");
    let replaced = r["replaced"].as_u64().unwrap();
    assert!(replaced > 0);
    assert_eq!(skin_uses(&h), before + replaced, "the uses moved to Skin");
    assert_eq!(history(&h).0.len(), steps + 1, "one step");
    assert!(!ok(&h, "colour.missing.list", json!({})).to_string().contains(&ink));
    let e = err(&h, "colour.swatch.delete", json!({ "colourId": sw("Skin"), "replaceWith": sw("Skin") }));
    assert_ne!(e.code, "internal");
}

#[test]
fn delete_with_replacement_skips_a_locked_drawing_and_leaves_its_uses_orphaned() {
    let h = fixture();
    let ink = colour_id(&h, &sw("Ink"));
    let uses = ok(&h, "colour.usage.list", json!({ "colourId": ink }))["uses"].clone();
    let drawing = uses[0]["drawingId"].as_str().unwrap().to_owned();
    ok(&h, "draw.lock.set", json!({ "drawingId": drawing, "locked": true }));
    let before = ok(&h, "draw.drawing.get", json!({ "drawingId": drawing }));
    let env = run(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink"), "replaceWith": sw("Skin") }));
    // Ruling G-17 item 5: the skipped drawing is named, in the warning form.
    let skipped: Vec<_> = env.warnings.iter().filter(|w| w.code == "colour.recolourSkipped").collect();
    assert_eq!(skipped.len(), 1, "{:?}", env.warnings);
    assert_eq!(skipped[0].object_ids, vec![drawing.clone()]);
    let r = env.result.clone().unwrap();
    assert_eq!(r["replaced"], 0, "{r}");
    assert!(r["orphanedReferences"].as_u64().unwrap() > 0, "{r}");
    // Its artwork is unchanged; its recovery list (not artwork) gains Ink's copy in the same step, so its revision
    // moves (ruling G-18 item 1).
    let mut after = ok(&h, "draw.drawing.get", json!({ "drawingId": drawing }));
    let mut before = before;
    for v in [&mut after, &mut before] {
        if let Some(m) = v.as_object_mut() {
            m.remove("rev");
        }
    }
    assert_eq!(after, before, "a locked drawing is not recoloured");
    let missing = ok(&h, "colour.missing.list", json!({}))["missing"].clone();
    let entry = missing.as_array().unwrap().iter().find(|m| m["colourId"] == json!(ink)).cloned();
    let entry = entry.unwrap_or_else(|| panic!("its uses are orphaned: {missing}"));
    assert_eq!(entry["recoverable"], json!(true), "the locked drawing keeps Ink's definition: {entry}");
}

#[test]
fn move_is_bounded_not_clamped() {
    let h = fixture();
    let r = ok(&h, "colour.swatch.move", json!({ "colourId": sw("Ink"), "index": 0 }));
    assert_eq!(r["index"], 0);
    assert_eq!(swatch_names(&h, MAIN), ["Ink", "Skin", "Sky", "Glow", "Fabric"]);
    assert_eq!(last_label(&h), "Move Colour");
    ok(&h, "colour.swatch.move", json!({ "colourId": sw("Ink"), "index": 4 }));
    assert_eq!(swatch_names(&h, MAIN), ["Skin", "Sky", "Glow", "Fabric", "Ink"]);
    let before = history(&h);
    let e = err(&h, "colour.swatch.move", json!({ "colourId": sw("Ink"), "index": 5 }));
    assert_eq!(e.code, "arg.invalid", "{e:?}");
    assert_eq!(history(&h), before);
}

#[test]
fn list_and_get_answer_the_style_asked_for() {
    let h = fixture();
    let (day, night) = (style_id(&h, MAIN, "Day"), style_id(&h, MAIN, "Night"));
    let l = ok(&h, "colour.swatch.list", json!({}));
    assert_eq!(l["styleId"], json!(night), "the current scene's style");
    let d = ok(&h, "colour.swatch.list", json!({ "paletteId": MAIN, "styleId": day }));
    let skin = swatch(&h, &sw("Skin"));
    assert_eq!(d["swatches"][0]["value"], skin["values"][&day]);
    assert_eq!(l["swatches"][0]["value"], skin["values"][&night]);
    let g = ok(&h, "colour.swatch.list", json!({ "paletteId": MAIN, "kind": "linearGradient" }));
    // The filter answers exactly the palette's linear gradients (an empty answer would fail).
    let want: Vec<Value> = palette(&h, MAIN)["swatches"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "linearGradient")
        .map(|s| s["colourId"].clone())
        .collect();
    assert!(!want.is_empty(), "the fixture has a linear gradient");
    let got: Vec<Value> = g["swatches"].as_array().unwrap().iter().map(|s| s["colourId"].clone()).collect();
    assert_eq!(got, want, "{g}");
    let one = ok(&h, "colour.swatch.get", json!({ "colourId": sw("Sky"), "thumbnail": true, "thumbnailSize": 16 }));
    assert_eq!(one["resolved"], one["swatch"]["values"][&night]);
    let png = one["thumbnail"].as_str().unwrap();
    assert!(png.starts_with("iVBOR"), "a base64 PNG");
    ok(&h, "colour.swatch.get", json!({ "colourId": sw("Sky"), "thumbnail": true, "thumbnailSize": 512 }));
    let e = err(&h, "colour.swatch.get", json!({ "colourId": sw("Sky"), "thumbnail": true, "thumbnailSize": 513 }));
    assert_ne!(e.code, "internal");
}

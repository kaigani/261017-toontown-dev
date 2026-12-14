//! Design note 1 §3: the index rule over delete, undo, replace and palette deletion; `colour.current.get` against every
//! reader; the event's null colour.

use serde_json::json;

use crate::common::*;
use crate::support::*;

#[test]
fn deleting_the_current_swatch_makes_the_next_current_or_the_previous_when_it_was_last() {
    let h = fixture();
    ok(&h, "colour.current.set", json!({ "colourId": sw("Glow") }));
    let fabric = colour_id(&h, &sw("Fabric"));
    let ev = events(&h, || {
        ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Glow") }));
    });
    assert_eq!(current(&h).1.as_deref(), Some(fabric.as_str()), "the next swatch");
    let ch = named(&ev, "colour.current.changed");
    assert_eq!(ch.len(), 1, "{ev:?}");
    assert_eq!(ch[0]["colourId"], json!(fabric));
    ok(&h, "colour.current.set", json!({ "colourId": sw("Ink") }));
    ok(&h, "colour.swatch.delete", json!({ "colourId": sw("Ink") }));
    assert_eq!(current(&h).1.as_deref(), Some(fabric.as_str()), "the previous, Ink having been last");
    // Undo brings Ink back; the current colour, which exists, stays.
    ok(&h, "edit.undo", json!({}));
    assert_eq!(current(&h).1.as_deref(), Some(fabric.as_str()));
}

#[test]
fn undoing_add_colour_moves_the_current_colour_by_the_same_rule() {
    let h = fixture();
    let r = ok(&h, "colour.swatch.create", json!({ "value": { "rgba": "#123456FF" } }));
    assert_eq!(current(&h).1.as_deref(), r["colourId"].as_str());
    ok(&h, "edit.undo", json!({}));
    assert_eq!(current(&h).1, Some(colour_id(&h, &sw("Sky"))), "the swatch now at the created one's index");
    ok(&h, "edit.redo", json!({}));
    // Redo does not make the swatch current again: the current colour is not document state.
    assert_eq!(current(&h).1, Some(colour_id(&h, &sw("Sky"))));
}

#[test]
fn an_empty_current_palette_has_no_current_colour_and_says_so_with_null() {
    let h = fixture();
    let style = palette(&h, EFFECTS)["styles"][0].clone();
    ok(&h, "colour.palette.select", json!({ "paletteId": EFFECTS }));
    let ev = events(&h, || {
        ok(
            &h,
            "colour.palette.set",
            json!({ "paletteId": EFFECTS, "mode": "replace", "palette": { "styles": [style], "swatches": [] } }),
        );
    });
    let (p, c) = current(&h);
    assert_eq!(p, Some(palette_id(&h, EFFECTS)), "the palette stays current");
    assert_eq!(c, None);
    let ch = named(&ev, "colour.current.changed");
    assert_eq!(ch.len(), 1, "{ev:?}");
    assert!(ch[0]["colourId"].is_null(), "{}", ch[0]);
    // Selecting the empty palette again answers no colour.
    let r = ok(&h, "colour.palette.select", json!({ "paletteId": EFFECTS }));
    assert!(r["currentColourId"].is_null());
    // A new swatch in it becomes current.
    let r = ok(&h, "colour.swatch.create", json!({ "value": { "rgba": "#FFFFFFFF" } }));
    assert_eq!(current(&h).1.as_deref(), r["colourId"].as_str());
}

#[test]
fn current_get_answers_the_scene_style_of_the_current_palette() {
    let h = fixture();
    let c = ok(&h, "colour.current.get", json!({}));
    assert_eq!(c["styleId"], scene_styles(&h)[c["paletteId"].as_str().unwrap()]);
    ok(&h, "colour.current.set", json!({ "colourId": sw("Sky") }));
    let c = ok(&h, "colour.current.get", json!({}));
    assert_eq!(c["swatch"]["name"], "Sky");
    current(&h);
}

#[test]
fn every_reader_agrees_after_each_command_and_its_undo_and_redo() {
    let h = fixture();
    let calls = [
        ("colour.swatch.create", json!({ "value": { "rgba": "#FF0000FF" } })),
        ("colour.swatch.move", json!({ "colourId": sw("Skin"), "index": 4 })),
        ("colour.swatch.delete", json!({ "colourId": sw("Skin") })),
        ("colour.palette.duplicate", json!({ "paletteId": MAIN })),
        ("colour.palette.delete", json!({ "paletteId": MAIN, "confirm": true })),
        ("colour.palette.create", json!({ "name": "New" })),
    ];
    for (id, params) in calls {
        ok(&h, id, params.clone());
        current(&h);
        ok(&h, "edit.undo", json!({}));
        current(&h);
        ok(&h, "edit.redo", json!({}));
        current(&h);
        check_scene_maps(&h);
    }
}

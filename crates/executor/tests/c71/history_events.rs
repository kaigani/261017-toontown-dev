//! Ruling G-17 item 1 (design note 1 §4.9): an undo and a redo announce the colour model they changed, derived from
//! the changed palette and scene style-map entries, so the window's colour views follow history as they follow a
//! command. Each case compares the events of the undo and of the redo with the forward call's: the same kinds and ids,
//! with `created` and `deleted` swapped on undo; a scene style names the style it returns to.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

const COLOUR_EVENTS: [&str; 4] =
    ["colour.palette.changed", "colour.style.changed", "colour.swatch.changed", "colour.sceneStyle.changed"];

/// The colour events of `ev` as sorted comparable keys; `swap` exchanges `created` and `deleted`.
fn keys(ev: &[(String, Value)], swap: bool) -> Vec<String> {
    let mut out: Vec<String> = ev
        .iter()
        .filter(|(n, _)| COLOUR_EVENTS.contains(&n.as_str()))
        .map(|(n, p)| {
            let change = match (p["change"].as_str(), swap) {
                (Some("created"), true) => "deleted",
                (Some("deleted"), true) => "created",
                (Some(c), _) => c,
                (None, _) => "",
            };
            let part = |k: &str| p[k].as_str().unwrap_or("").to_owned();
            // A scene style's styleId is the style chosen, which differs by direction; the other ids identify it.
            let style = if n == "colour.sceneStyle.changed" { String::new() } else { part("styleId") };
            format!("{n} {change} p={} s={style} c={} sc={}", part("paletteId"), part("colourId"), part("sceneId"))
        })
        .collect();
    out.sort();
    out
}

/// Runs `forward`, then an undo and a redo; checks the three sets of colour events agree and returns them.
fn check(h: &ExecutorHandle, what: &str, forward: impl FnOnce()) -> [Vec<(String, Value)>; 3] {
    let fwd = events(h, forward);
    let undo = events(h, || {
        ok(h, "edit.undo", json!({}));
    });
    let redo = events(h, || {
        ok(h, "edit.redo", json!({}));
    });
    let k = keys(&fwd, false);
    assert!(!k.is_empty(), "{what}: the forward call announced no colour event: {fwd:?}");
    assert_eq!(keys(&undo, true), k, "{what}: undo against the forward call (created and deleted swapped)");
    assert_eq!(keys(&redo, false), k, "{what}: redo against the forward call");
    [fwd, undo, redo]
}

#[test]
fn undo_and_redo_of_a_swatch_edit_announce_the_swatch_and_its_style() {
    let h = fixture();
    let skin = colour_id(&h, &sw("Skin"));
    let [_, undo, _] = check(&h, "swatch edit", || {
        ok(&h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "styleId": st("Night"), "rgba": "#102030FF" }));
    });
    let e = named(&undo, "colour.swatch.changed");
    assert_eq!(e.len(), 1, "{undo:?}");
    assert_eq!(e[0]["colourId"], json!(skin));
    assert_eq!(e[0]["styleId"], json!(style_id(&h, MAIN, "Night")), "one style's value changed: it is named");
    assert!(named(&undo, "doc.changed").len() == 1, "doc.changed is kept: {undo:?}");
}

#[test]
fn undo_and_redo_of_a_tint_announce_the_tinted_style() {
    let h = fixture();
    let [_, undo, _] = check(&h, "tint", || {
        ok(&h, "colour.tintBlend.apply", json!({ "paletteId": MAIN, "colour": "#000000FF", "blending": 40 }));
    });
    let e = named(&undo, "colour.style.changed");
    assert_eq!(e.len(), 1, "{undo:?}");
    assert_eq!(e[0]["change"], json!("tinted"));
    assert!(named(&undo, "colour.swatch.changed").is_empty(), "a tint is one style event, not one per swatch");
}

#[test]
fn undo_and_redo_of_a_style_select_announce_the_scene_style() {
    let h = fixture();
    let day = style_id(&h, MAIN, "Day");
    let main = palette_id(&h, MAIN);
    let before = scene_styles(&h)[&main].clone();
    assert_ne!(before, json!(day), "the fixture starts on another style");
    let [fwd, undo, redo] = check(&h, "style select", || {
        ok(&h, "colour.style.select", json!({ "paletteId": MAIN, "styleId": st("Day") }));
    });
    assert_eq!(named(&fwd, "colour.sceneStyle.changed")[0]["styleId"], json!(day));
    assert_eq!(named(&undo, "colour.sceneStyle.changed")[0]["styleId"], before, "undo names the style it returns to");
    assert_eq!(named(&redo, "colour.sceneStyle.changed")[0]["styleId"], json!(day));
}

#[test]
fn undo_and_redo_of_a_palette_rename_and_delete() {
    let h = fixture();
    let effects = palette_id(&h, EFFECTS);
    check(&h, "palette rename", || {
        ok(&h, "colour.palette.rename", json!({ "paletteId": EFFECTS, "name": "FX" }));
    });
    let [_, undo, _] = check(&h, "palette delete", || {
        ok(&h, "colour.palette.delete", json!({ "paletteId": effects, "confirm": true }));
    });
    let e = named(&undo, "colour.palette.changed");
    assert_eq!(e.len(), 1, "{undo:?}");
    assert_eq!(e[0], &json!({ "paletteId": effects, "change": "created" }));
}

#[test]
fn undo_and_redo_of_a_batch_of_three_announce_each_change() {
    let h = fixture();
    let [fwd, ..] = check(&h, "batch of three", || {
        let env = batch(
            &h,
            json!({ "label": "Three", "atomic": true, "steps": [
                { "id": "colour.swatch.set", "params": { "colourId": sw("Skin"), "styleId": st("Day"), "rgba": "#FF0000FF" } },
                { "id": "colour.palette.rename", "params": { "paletteId": EFFECTS, "name": "FX" } },
                { "id": "colour.swatch.delete", "params": { "colourId": sw("Glow") } }
            ] }),
        );
        assert!(env.error.is_none(), "{:?}", env.error);
    });
    assert_eq!(keys(&fwd, false).len(), 3, "{fwd:?}");
}

#[test]
fn a_swatch_reorder_and_a_new_swatch_are_announced_on_undo() {
    let h = fixture();
    check(&h, "swatch move", || {
        ok(&h, "colour.swatch.move", json!({ "colourId": sw("Ink"), "index": 0 }));
    });
    check(&h, "swatch create", || {
        ok(&h, "colour.swatch.create", json!({ "paletteId": MAIN, "value": { "rgba": "#123456FF" } }));
    });
}

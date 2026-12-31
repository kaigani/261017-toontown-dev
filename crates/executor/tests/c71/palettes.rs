//! Design note 1 §4.1-§4.2: each palette command's result, state, label, event and undo/redo; unique names; the
//! last-palette and hidden refusals; a confirmation that changes nothing; the scene maps after undo.

use serde_json::json;
use tt_executor::Status;

use crate::common::*;
use crate::support::*;

#[test]
fn create_adds_a_palette_with_one_step_and_one_event_and_undo_redo_round_trip() {
    let h = fixture();
    let before = colour_state(&h);
    let mut r = json!(null);
    let ev = events(&h, || r = ok(&h, "colour.palette.create", json!({ "name": "Props" })));
    let pid = r["paletteId"].as_str().unwrap().to_owned();
    assert_eq!(r["styleIds"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(r["colourIds"].as_array().unwrap().len(), 1, "the blank preset has one swatch: {r}");
    assert_eq!(palette_names(&h), ["Main", "Effects", "Props"]);
    assert_eq!(last_label(&h), "Add Palette");
    let changed = named(&ev, "colour.palette.changed");
    assert_eq!(changed, [&json!({ "paletteId": pid, "change": "created" })]);
    check_scene_maps(&h);
    let after = colour_state(&h);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(colour_state(&h), before, "undo restores palettes and scene maps");
    check_scene_maps(&h);
    ok(&h, "edit.redo", json!({}));
    assert_eq!(colour_state(&h), after, "redo restores the palette with the same ids");
}

#[test]
fn create_from_swatch_specs_keys_values_by_style_name() {
    let h = fixture();
    let r = ok(
        &h,
        "colour.palette.create",
        json!({ "name": "Sky", "styles": ["Day", "Night"], "swatches": [
            { "name": "Blue", "values": { "Day": { "rgba": "#3080FFFF" }, "Night": { "rgba": "#102040FF" } } },
            { "name": "Cloud", "value": { "rgba": "#FFFFFFFF" } }
        ] }),
    );
    let p = palette(&h, r["paletteId"].as_str().unwrap());
    let styles: Vec<_> = p["styles"].as_array().unwrap().iter().map(|s| s["name"].clone()).collect();
    assert_eq!(styles, [json!("Day"), json!("Night")]);
    let (day, night) = (p["styles"][0]["id"].as_str().unwrap(), p["styles"][1]["id"].as_str().unwrap());
    assert_eq!(p["swatches"][0]["values"][day]["rgba"], "#3080FFFF");
    assert_eq!(p["swatches"][0]["values"][night]["rgba"], "#102040FF");
    assert_eq!(p["swatches"][1]["values"][day], p["swatches"][1]["values"][night], "`value` serves every style");
    let e = err(
        &h,
        "colour.palette.create",
        json!({ "name": "Bad", "styles": ["Day"], "swatches": [{ "values": { "Dusk": { "rgba": "#000000FF" } } }] }),
    );
    assert_eq!(e.code, "colour.invalidValue", "{e:?}");
}

#[test]
fn names_are_unique_among_palettes_and_defaults_are_numbered() {
    let h = fixture();
    let e = err(&h, "colour.palette.create", json!({ "name": "Main" }));
    assert_eq!(e.code, "colour.nameExists", "{e:?}");
    let e = err(&h, "colour.palette.create", json!({ "name": "   " }));
    assert_eq!(e.code, "colour.nameEmpty", "{e:?}");
    ok(&h, "colour.palette.create", json!({}));
    ok(&h, "colour.palette.create", json!({}));
    let names = palette_names(&h);
    assert_eq!(names.len(), 4);
    assert_ne!(names[2], names[3], "default names differ: {names:?}");
    let e = err(&h, "colour.palette.rename", json!({ "paletteId": EFFECTS, "name": "Main" }));
    assert_eq!(e.code, "colour.nameExists");
    let r = ok(&h, "colour.palette.rename", json!({ "paletteId": EFFECTS, "name": "FX" }));
    assert_eq!(r["name"], "FX");
    assert_eq!(last_label(&h), "Rename Palette");
    // Renaming to its own name is not a clash.
    ok(&h, "colour.palette.rename", json!({ "paletteId": "palette:\"FX\"", "name": "FX" }));
}

#[test]
fn delete_asks_first_and_the_question_changes_nothing() {
    let h = fixture();
    let before = (rev(&h), colour_state(&h), history(&h));
    let env = run(&h, "colour.palette.delete", json!({ "paletteId": EFFECTS }));
    assert_eq!(env.status, Status::NeedsConfirmation, "{env:?}");
    assert_eq!((rev(&h), colour_state(&h), history(&h)), before, "the question changes nothing");
    let mut r = json!(null);
    let ev = events(&h, || r = ok(&h, "colour.palette.delete", json!({ "paletteId": EFFECTS, "confirm": true })));
    assert_eq!(r["deleted"], true);
    assert_eq!(palette_names(&h), ["Main"]);
    assert_eq!(last_label(&h), "Remove Palette");
    assert_eq!(named(&ev, "colour.palette.changed").len(), 1);
    check_scene_maps(&h);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(colour_state(&h), before.1, "undo restores the palette and every scene's entry for it");
}

#[test]
fn the_last_visible_palette_cannot_be_deleted() {
    let h = fixture();
    ok(&h, "colour.palette.delete", json!({ "paletteId": EFFECTS, "confirm": true }));
    let before = colour_state(&h);
    let e = err(&h, "colour.palette.delete", json!({ "paletteId": MAIN, "confirm": true }));
    assert_eq!(e.code, "colour.lastPalette", "{e:?}");
    assert_eq!(colour_state(&h), before);
}

#[test]
fn deleting_the_current_palette_moves_the_current_colour_to_the_first_visible_palette() {
    let h = fixture();
    ok(&h, "colour.palette.select", json!({ "paletteId": EFFECTS }));
    let effects = palette_id(&h, EFFECTS);
    assert_eq!(current(&h).0.as_deref(), Some(effects.as_str()));
    let ev = events(&h, || {
        ok(&h, "colour.palette.delete", json!({ "paletteId": EFFECTS, "confirm": true }));
    });
    let main = palette_id(&h, MAIN);
    let (p, c) = current(&h);
    assert_eq!(p.as_deref(), Some(main.as_str()));
    assert_eq!(c, Some(colour_id(&h, &sw("Skin"))), "the first palette's first swatch");
    let ch = named(&ev, "colour.current.changed");
    assert_eq!(ch.len(), 1, "{ev:?}");
    assert_eq!(ch[0]["colourId"], json!(c));
}

#[test]
fn duplicate_copies_every_style_and_swatch_under_new_ids_with_its_id_map() {
    let h = fixture();
    let r = ok(&h, "colour.palette.duplicate", json!({ "paletteId": MAIN }));
    let new = r["paletteId"].as_str().unwrap();
    let map = r["idMap"].as_object().unwrap();
    let (old_p, new_p) = (palette(&h, MAIN), palette(&h, new));
    assert_eq!(map[old_p["id"].as_str().unwrap()], json!(new));
    assert_eq!(map.len(), 1 + 2 + 5, "the palette, two styles and five swatches: {map:?}");
    assert_ne!(old_p["name"], new_p["name"], "the copy's name is made unique");
    for (a, b) in old_p["swatches"].as_array().unwrap().iter().zip(new_p["swatches"].as_array().unwrap()) {
        assert_eq!(map[a["colourId"].as_str().unwrap()], b["colourId"]);
        for (st, v) in a["values"].as_object().unwrap() {
            assert_eq!(b["values"][map[st].as_str().unwrap()], *v, "{} in {st}", a["name"]);
        }
    }
    assert_eq!(last_label(&h), "Duplicate Palette");
    check_scene_maps(&h);
}

#[test]
fn select_sets_the_palette_and_its_first_swatch_without_an_undo_step() {
    let h = fixture();
    let steps = history(&h);
    let r = ok(&h, "colour.palette.select", json!({ "paletteId": EFFECTS }));
    assert_eq!(r["currentColourId"], json!(colour_id(&h, "palette:\"Effects\"/swatch:\"White\"")));
    assert_eq!(current(&h), (Some(palette_id(&h, EFFECTS)), r["currentColourId"].as_str().map(str::to_owned)));
    assert_eq!(history(&h), steps, "selection is not undoable");
}

#[test]
fn a_hidden_palette_is_listed_on_request_and_never_becomes_current() {
    let h = fixture_with_hidden_effects();
    let pid = ok(&h, "colour.palette.list", json!({ "includeHidden": true }))["palettes"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // `hidden` is not the patch's to change.
    let e = err(&h, "doc.object.patch", json!({ "targets": [pid], "props": { "hidden": false } }));
    assert_eq!(e.code, "doc.readOnlyProperty");
    assert_eq!(palette_names(&h), ["Main"]);
    let all = ok(&h, "colour.palette.list", json!({ "includeHidden": true }));
    assert_eq!(all["palettes"][1]["hidden"], true);
    let e = err(&h, "colour.palette.select", json!({ "paletteId": pid }));
    assert_eq!(e.code, "colour.paletteHidden", "{e:?}");
    let white = palette(&h, &pid)["swatches"][0]["colourId"].as_str().unwrap().to_owned();
    let e = err(&h, "colour.current.set", json!({ "colourId": white }));
    assert_eq!(e.code, "colour.paletteHidden", "{e:?}");
    // The last visible palette is guarded even with a hidden one beside it.
    let e = err(&h, "colour.palette.delete", json!({ "paletteId": MAIN, "confirm": true }));
    assert_eq!(e.code, "colour.lastPalette");
}

#[test]
fn set_merges_or_replaces_and_the_current_colour_follows_the_index_rule() {
    let h = fixture();
    let effects = palette(&h, EFFECTS);
    let style = effects["styles"][0]["id"].as_str().unwrap();
    let r = ok(
        &h,
        "colour.palette.set",
        json!({ "paletteId": EFFECTS, "palette": { "styles": [{ "id": style, "name": "Default" }],
            "swatches": [{ "name": "Spark", "kind": "solid", "values": { style: { "rgba": "#FFEE00FF" } } }] } }),
    );
    assert_eq!(r["created"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(swatch_names(&h, EFFECTS), ["White", "Spark"], "merge keeps what it does not name");
    assert_eq!(last_label(&h), "Edit Palette");
    ok(&h, "colour.palette.select", json!({ "paletteId": EFFECTS }));
    let r = ok(
        &h,
        "colour.palette.set",
        json!({ "paletteId": EFFECTS, "mode": "replace", "palette": { "styles": [{ "id": style, "name": "Default" }],
            "swatches": [{ "name": "Only", "kind": "solid", "values": { style: { "rgba": "#000000FF" } } }] } }),
    );
    assert_eq!(r["removed"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(swatch_names(&h, EFFECTS), ["Only"]);
    let (_, c) = current(&h);
    assert_eq!(c, Some(colour_id(&h, "palette:\"Effects\"/swatch:\"Only\"")), "the index rule after a replace");
    check_scene_maps(&h);
}

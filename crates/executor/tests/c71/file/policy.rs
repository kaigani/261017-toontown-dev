//! 03 §3.6 items 2, 4 and 5: names made unique, the id conflict policy (copy, replace, skip), a colour id in use
//! elsewhere given a new id, the name filter, one undo step, the first imported palette current.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::support::*;
use crate::common::*;
use crate::support::*;

/// Every id a palette holds: its own, its styles' and its swatches'.
fn ids_of(p: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    out.insert(p["id"].as_str().unwrap().to_owned());
    for s in p["styles"].as_array().unwrap() {
        out.insert(s["id"].as_str().unwrap().to_owned());
    }
    for s in p["swatches"].as_array().unwrap() {
        out.insert(s["colourId"].as_str().unwrap().to_owned());
    }
    out
}

/// Swatch names, kinds and values with style ids replaced by style names (comparable across ids). A texture value is
/// its tile flag only: the fixture's Fabric images are not in its package, so an import gives the placeholder (the
/// round-trip module compares texture bytes).
fn content(p: &Value) -> Value {
    let names: std::collections::BTreeMap<String, String> = p["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["id"].as_str().unwrap().to_owned(), s["name"].as_str().unwrap().to_owned()))
        .collect();
    let sw: Vec<Value> = p["swatches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let values: serde_json::Map<String, Value> = s["values"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| {
                    let v = if v.get("image").is_some() { json!({ "tile": v["tile"] }) } else { v.clone() };
                    (names[k].clone(), v)
                })
                .collect();
            json!({ "name": s["name"], "kind": s["kind"], "deformable": s["deformable"], "values": values })
        })
        .collect();
    json!({ "styles": names.values().collect::<Vec<_>>(), "swatches": sw })
}

fn main_file(d: &std::path::Path) -> std::path::PathBuf {
    let f = d.join("main.animpal");
    export(&fixture(), &[MAIN], &f);
    f
}

#[test]
fn copy_is_the_default_one_step_with_new_ids_a_unique_name_and_the_copy_current() {
    let d = dir();
    let f = main_file(&d);
    let h = fixture();
    let before = snapshot(&h);
    let (labels, total) = history(&h);
    let main = palette(&h, MAIN);
    let mut env = None;
    let ev = events(&h, || env = Some(import(&h, &f, json!({}))));
    let r = env.unwrap().result.unwrap();
    let new_id = r["paletteIds"][0].as_str().unwrap().to_owned();
    let copy = palette(&h, &new_id);
    assert!(ids_of(&copy).is_disjoint(&ids_of(&main)), "a copy shares no id with Main");
    assert_eq!(content(&copy), content(&main), "the same styles, swatches and values");
    assert_eq!(r["renamed"], json!([{ "from": "Main", "to": copy["name"] }]));
    assert_ne!(copy["name"], "Main");
    // Every id of a copy is new, and listed in file order: the palette's, its styles', its colours' (G-16 item 3).
    let mut file_ids = vec![main["id"].clone()];
    file_ids.extend(main["styles"].as_array().unwrap().iter().map(|s| s["id"].clone()));
    file_ids.extend(main["swatches"].as_array().unwrap().iter().map(|s| s["colourId"].clone()));
    assert_eq!(r["reIdentified"], json!(file_ids), "every id of a copy is new, and listed");
    assert_eq!(history(&h), ([labels, vec!["Import Palette".to_owned()]].concat(), total + 1), "one step");
    let changed = named(&ev, "colour.palette.changed");
    assert_eq!(changed, vec![&json!({ "paletteId": new_id, "change": "imported" })]);
    let first = copy["swatches"][0]["colourId"].as_str().map(str::to_owned);
    assert_eq!(current(&h), (Some(new_id.clone()), first), "the first imported palette is current");
    // Every scene takes the copy's first style.
    check_scene_maps(&h);
    assert_eq!(scene_styles(&h)[&new_id], copy["styles"][0]["id"]);
    // Undo restores everything; redo gives the same palette back.
    ok(&h, "edit.undo", json!({}));
    let mut after_undo = snapshot(&h);
    let mut want = before.clone();
    for v in [&mut after_undo, &mut want] {
        v.as_object_mut().unwrap().remove("rev");
        v.as_object_mut().unwrap().remove("history");
    }
    // The imported texture stays in the store after the undo, for the redo (MED-04); it is the only entry added.
    #[cfg(feature = "test-hooks")]
    {
        let kept = after_undo.as_object_mut().unwrap().remove("blobs").unwrap();
        let had = want.as_object_mut().unwrap().remove("blobs").unwrap();
        assert_eq!(kept.as_array().unwrap().len(), had.as_array().unwrap().len() + 1, "{kept}");
    }
    assert_eq!(after_undo, want, "undo restores the colour state");
    ok(&h, "edit.redo", json!({}));
    let strip = |mut v: Value| {
        for s in v.as_array_mut().unwrap() {
            s.as_object_mut().unwrap().remove("rev");
        }
        v
    };
    assert_eq!(strip(palette(&h, &new_id)["swatches"].clone()), strip(copy["swatches"].clone()));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn replace_puts_the_file_back_in_place_and_scenes_whose_style_is_gone_take_the_first() {
    let d = dir();
    let f = main_file(&d);
    let h = fixture();
    let original = palette(&h, MAIN);
    // Edits the file undoes: a value, a style name, and a new style that a scene uses.
    ok(&h, "colour.swatch.set", json!({ "colourId": sw("Skin"), "styleId": "all", "rgba": "#FF0000FF" }));
    ok(&h, "colour.style.rename", json!({ "paletteId": MAIN, "styleId": st("Night"), "name": "Evening" }));
    ok(&h, "colour.style.duplicate", json!({ "paletteId": MAIN, "name": "Dusk", "selectForScene": true }));
    let main_id = palette_id(&h, MAIN);
    let dusk = style_id(&h, MAIN, "Dusk");
    assert_eq!(scene_styles(&h)[&main_id], json!(dusk));
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f), "onIdConflict": "replace" }));
    assert_eq!(r["paletteIds"], json!([main_id]));
    assert_eq!(r["renamed"], json!([]), "a replaced palette keeps its own name");
    assert_eq!(r["reIdentified"], json!([]), "a replaced palette's ids are its own");
    let now = palette(&h, MAIN);
    assert_eq!(ids_of(&now), ids_of(&original));
    assert_eq!(content(&now), content(&original), "the file's values and names are back");
    assert_eq!(scene_styles(&h)[&main_id], original["styles"][0]["id"], "Dusk is gone: the first style");
    check_scene_maps(&h);
    assert_eq!(last_label(&h), "Import Palette");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn replace_keeps_a_scene_whose_style_survives() {
    let d = dir();
    let f = main_file(&d);
    let h = fixture();
    let main_id = palette_id(&h, MAIN);
    let night = style_id(&h, MAIN, "Night");
    ok(&h, "colour.style.select", json!({ "paletteId": MAIN, "styleId": night }));
    ok(&h, "colour.palette.import", json!({ "path": s(&f), "onIdConflict": "replace" }));
    assert_eq!(scene_styles(&h)[&main_id], json!(night));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn replacing_a_hidden_palette_is_refused_and_imports_nothing() {
    let d = dir();
    let f = d.join("fx.animpal");
    export(&fixture(), &[EFFECTS], &f);
    let h = fixture_with_hidden_effects();
    refused(&h, "colour.paletteHidden", || import(&h, &f, json!({ "onIdConflict": "replace" })));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn skip_leaves_a_conflicting_palette_out_and_imports_the_rest() {
    let d = dir();
    let f = d.join("both.animpal");
    let a = fixture();
    ok(&a, "colour.palette.create", json!({ "name": "Props" }));
    export(&a, &[MAIN, "palette:\"Props\""], &f);
    // Only conflicts: nothing at all changes, and no step is made.
    let only = d.join("main.animpal");
    export(&a, &[MAIN], &only);
    let h = fixture();
    let before = snapshot(&h);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&only), "onIdConflict": "skip" }));
    assert_eq!(r, json!({ "paletteIds": [], "renamed": [], "reIdentified": [], "missingTextures": [] }));
    assert_eq!(snapshot(&h), before);
    // Main is skipped; Props comes in with its ids.
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f), "onIdConflict": "skip" }));
    assert_eq!(r["paletteIds"], json!([palette_id(&a, "palette:\"Props\"")]));
    assert_eq!(palette_names(&h), ["Main", "Effects", "Props"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_colour_id_in_use_in_another_palette_gets_a_new_one() {
    let d = dir();
    let h = fixture();
    let main = palette(&h, MAIN);
    // The file's palette has an id of its own but Main's styles and colour ids.
    let mut m = main_manifest();
    m["palettes"][0].as_object_mut().unwrap().remove("id");
    m["palettes"][0]["name"] = json!("Other");
    let f = d.join("other.animpal");
    archive(&f, &m, &[]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f) }));
    let other = palette(&h, r["paletteIds"][0].as_str().unwrap());
    assert!(ids_of(&other).is_disjoint(&ids_of(&main)), "no id is shared by two palettes");
    // Main's style and colour ids are in use: each is given a new id and listed (the palette's own id was absent).
    let styles: Vec<Value> = main["styles"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect();
    let colours: Vec<Value> = main["swatches"].as_array().unwrap().iter().map(|s| s["colourId"].clone()).collect();
    assert_eq!(r["reIdentified"], json!([styles.clone(), colours.clone()].concat()));
    assert_eq!(r["renamed"], json!([]));
    assert_eq!(content(&other), content(&main));
    // An unused id from the file is kept.
    let mut m2 = main_manifest();
    m2["palettes"][0]["id"] = json!("pal_01K7ZZZZZZZZZZZZZZZZZZZZZ1");
    m2["palettes"][0]["name"] = json!("Third");
    m2["palettes"][0]["swatches"][0]["colourId"] = json!("col_01K7ZZZZZZZZZZZZZZZZZZZZZ2");
    let f2 = d.join("third.animpal");
    archive(&f2, &m2, &[]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f2) }));
    assert_eq!(r["paletteIds"], json!(["pal_01K7ZZZZZZZZZZZZZZZZZZZZZ1"]));
    let third = palette(&h, "pal_01K7ZZZZZZZZZZZZZZZZZZZZZ1");
    assert_eq!(third["swatches"][0]["colourId"], "col_01K7ZZZZZZZZZZZZZZZZZZZZZ2");
    assert_eq!(r["reIdentified"], json!([styles, colours[1..].to_vec()].concat()));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_name_filter_takes_only_the_palettes_named() {
    let d = dir();
    let f = d.join("both.animpal");
    export(&fixture(), &[MAIN, EFFECTS], &f);
    let h = fixture();
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f), "paletteNames": ["Effects"] }));
    assert_eq!(r["paletteIds"].as_array().unwrap().len(), 1);
    assert_eq!(r["renamed"], json!([{ "from": "Effects", "to": "Effects 2" }]));
    assert_eq!(palette_names(&h), ["Main", "Effects", "Effects 2"]);
    let before = snapshot(&h);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f), "paletteNames": ["Nothing"] }));
    assert_eq!(r["paletteIds"], json!([]));
    assert_eq!(snapshot(&h), before, "nothing named: nothing imported, no step");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn several_palettes_are_one_step_and_each_scene_map_gets_each() {
    let d = dir();
    let f = d.join("both.animpal");
    export(&fixture(), &[MAIN, EFFECTS], &f);
    let h = fixture();
    let total = history(&h).1;
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f) }));
    assert_eq!(r["paletteIds"].as_array().unwrap().len(), 2);
    assert_eq!(history(&h).1, total + 1);
    check_scene_maps(&h);
    assert_eq!(current(&h).0.as_deref(), r["paletteIds"][0].as_str(), "the first imported palette is current");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(palette_names(&h), ["Main", "Effects"]);
    check_scene_maps(&h);
    let _ = std::fs::remove_dir_all(&d);
}

/// Finding SB-03 (ruling G-16 item 3): an id valid for the model and unused is kept whatever its text (03: ids are
/// opaque), so a second import with `skip` finds the palette; an id the model cannot hold gets a new one and is listed.
#[test]
fn opaque_ids_are_kept_whatever_their_text() {
    let d = dir();
    let h = fixture();
    let mut m = main_manifest();
    let pal = &mut m["palettes"][0];
    pal["id"] = json!("P");
    pal["name"] = json!("Opaque");
    let old_styles: Vec<String> =
        pal["styles"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_owned()).collect();
    // Style ids renamed to plain text, every value keyed by the new text.
    for (i, st) in pal["styles"].as_array_mut().unwrap().iter_mut().enumerate() {
        st["id"] = json!(format!("S-{i}"));
    }
    for (j, sw) in pal["swatches"].as_array_mut().unwrap().iter_mut().enumerate() {
        sw["colourId"] = json!(if j == 0 { "C".to_owned() } else { format!("colour-{j}") });
        let values = sw["values"].as_object().unwrap().clone();
        let mut renamed = serde_json::Map::new();
        for (k, v) in values {
            let i = old_styles.iter().position(|o| *o == k).unwrap();
            renamed.insert(format!("S-{i}"), v);
        }
        sw["values"] = Value::Object(renamed);
    }
    // One colour id the model cannot hold: a new id, listed.
    pal["swatches"][1]["colourId"] = json!("not/valid");
    let f = d.join("opaque.animpal");
    archive(&f, &m, &[]);
    let r = ok(&h, "colour.palette.import", json!({ "path": s(&f) }));
    assert_eq!(r["paletteIds"], json!(["P"]), "{r}");
    assert_eq!(r["reIdentified"], json!(["not/valid"]), "{r}");
    let got = palette(&h, "P");
    let style_ids: Vec<&str> = got["styles"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(style_ids, ["S-0", "S-1"]);
    assert_eq!(got["swatches"][0]["colourId"], "C");
    assert_ne!(got["swatches"][1]["colourId"], "not/valid");
    assert_eq!(got["swatches"][2]["colourId"], "colour-2");
    // The palette's id is found again: a second import with `skip` imports nothing.
    let again = ok(&h, "colour.palette.import", json!({ "path": s(&f), "onIdConflict": "skip" }));
    assert_eq!(again["paletteIds"], json!([]), "{again}");
    let _ = std::fs::remove_dir_all(&d);
}

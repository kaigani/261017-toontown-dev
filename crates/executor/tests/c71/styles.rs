//! Design note 1 §4.3: style duplicate, rename, delete (with and without a replacement), select, list's `sceneIds`,
//! `colour.sceneStyles.get`; the scene map invariant after each and after undo.

use serde_json::json;

use crate::common::*;
use crate::support::*;

#[test]
fn list_names_the_scenes_using_each_style() {
    let h = fixture();
    let r = ok(&h, "colour.style.list", json!({ "paletteId": MAIN }));
    let styles = r["styles"].as_array().unwrap();
    assert_eq!(styles.len(), 2);
    let map = scene_styles(&h);
    let main = palette_id(&h, MAIN);
    let scene = ok(&h, "colour.sceneStyles.get", json!({}))["sceneId"].clone();
    let using = styles.iter().find(|s| s["id"] == map[&main]).unwrap();
    assert!(using["sceneIds"].as_array().unwrap().contains(&scene), "{r}");
    for (i, s) in styles.iter().enumerate() {
        assert_eq!(s["index"], i);
    }
}

#[test]
fn duplicate_copies_the_values_of_its_source_and_can_select_it() {
    let h = fixture();
    let night = style_id(&h, MAIN, "Night");
    let mut r = json!(null);
    let ev = events(&h, || {
        r = ok(&h, "colour.style.duplicate", json!({ "paletteId": MAIN, "styleId": night, "name": "Dusk" }));
    });
    let dusk = r["styleId"].as_str().unwrap();
    assert_eq!(r["name"], "Dusk");
    let p = palette(&h, MAIN);
    for s in p["swatches"].as_array().unwrap() {
        assert_eq!(s["values"][dusk], s["values"][&night], "{}", s["name"]);
    }
    assert_eq!(last_label(&h), "Duplicate Style");
    assert_eq!(
        named(&ev, "colour.style.changed"),
        [&json!({ "paletteId": palette_id(&h, MAIN), "styleId": dusk, "change": "created" })]
    );
    check_scene_maps(&h);
    let e = err(&h, "colour.style.duplicate", json!({ "paletteId": MAIN, "name": "Day" }));
    assert_eq!(e.code, "colour.nameExists");
    // `selectForScene` shows the current scene in the copy, in the same step.
    let steps = history(&h).1;
    let r = ok(&h, "colour.style.duplicate", json!({ "paletteId": MAIN, "name": "Dawn", "selectForScene": true }));
    assert_eq!(scene_styles(&h)[palette_id(&h, MAIN)], r["styleId"]);
    assert_eq!(history(&h).1, steps + 1, "one step");
}

#[test]
fn rename_keeps_ids_and_refuses_a_clash() {
    let h = fixture();
    let night = style_id(&h, MAIN, "Night");
    let r = ok(&h, "colour.style.rename", json!({ "paletteId": MAIN, "styleId": night, "name": "Evening" }));
    assert_eq!(r, json!({ "styleId": night, "name": "Evening" }));
    assert_eq!(style_id(&h, MAIN, "Evening"), night);
    assert_eq!(last_label(&h), "Rename Style");
    let e = err(&h, "colour.style.rename", json!({ "paletteId": MAIN, "styleId": night, "name": "Day" }));
    assert_eq!(e.code, "colour.nameExists");
}

#[test]
fn delete_reassigns_scenes_to_the_replacement_or_the_first_style_and_undo_restores_everything() {
    for replacement in [false, true] {
        let h = fixture();
        let before = colour_state(&h);
        let main = palette_id(&h, MAIN);
        let night = style_id(&h, MAIN, "Night");
        let day = style_id(&h, MAIN, "Day");
        let target = if replacement {
            ok(
                &h,
                "colour.style.duplicate",
                json!({ "paletteId": MAIN, "styleId": day, "name": "Copy", "selectForScene": false }),
            )["styleId"]
                .as_str()
                .unwrap()
                .to_owned()
        } else {
            day.clone()
        };
        let mid = colour_state(&h);
        let mut params = json!({ "paletteId": MAIN, "styleId": night });
        if replacement {
            params["replacementStyleId"] = json!(target);
        }
        let mut r = json!(null);
        let ev = events(&h, || r = ok(&h, "colour.style.delete", params.clone()));
        assert!(!r["reassignedSceneIds"].as_array().unwrap().is_empty(), "{r}");
        assert_eq!(scene_styles(&h)[&main], json!(target), "replacement {replacement}");
        for s in palette(&h, MAIN)["swatches"].as_array().unwrap() {
            assert!(s["values"].get(&night).is_none(), "no value for a deleted style: {s}");
        }
        assert_eq!(last_label(&h), "Delete Style");
        assert_eq!(named(&ev, "colour.style.changed").len(), 1);
        assert!(!named(&ev, "colour.sceneStyle.changed").is_empty(), "{ev:?}");
        check_scene_maps(&h);
        ok(&h, "edit.undo", json!({}));
        assert_eq!(colour_state(&h), mid);
        check_scene_maps(&h);
        if replacement {
            ok(&h, "edit.undo", json!({}));
            assert_eq!(colour_state(&h), before);
        }
    }
}

#[test]
fn the_last_style_cannot_be_deleted_and_a_replacement_must_be_another_style() {
    let h = fixture();
    let night = style_id(&h, MAIN, "Night");
    let e = err(&h, "colour.style.delete", json!({ "paletteId": MAIN, "styleId": night, "replacementStyleId": night }));
    assert_ne!(e.code, "internal");
    ok(&h, "colour.style.delete", json!({ "paletteId": MAIN, "styleId": night }));
    let before = colour_state(&h);
    let day = style_id(&h, MAIN, "Day");
    let e = err(&h, "colour.style.delete", json!({ "paletteId": MAIN, "styleId": day }));
    assert_eq!(e.code, "colour.lastStyle", "{e:?}");
    assert_eq!(colour_state(&h), before);
}

#[test]
fn select_changes_the_current_scenes_style_with_an_undo_step_and_an_event() {
    let h = fixture();
    let main = palette_id(&h, MAIN);
    let day = style_id(&h, MAIN, "Day");
    let before = scene_styles(&h);
    assert_ne!(before[&main], json!(day));
    let ev = events(&h, || {
        ok(&h, "colour.style.select", json!({ "paletteId": MAIN, "styleId": day }));
    });
    assert_eq!(scene_styles(&h)[&main], json!(day));
    assert_eq!(last_label(&h), "Style Change");
    let ch = named(&ev, "colour.sceneStyle.changed");
    assert_eq!(ch.len(), 1);
    assert_eq!(ch[0]["styleId"], json!(day));
    // The current colour's answer follows the scene's style.
    assert_eq!(ok(&h, "colour.current.get", json!({}))["styleId"], json!(day));
    ok(&h, "edit.undo", json!({}));
    assert_eq!(scene_styles(&h), before);
}

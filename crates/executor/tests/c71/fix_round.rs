//! The C7.1a fix round's builder tests (rulings G-17 and G-18) beside the reviewer's: recovery copies at removal
//! (H-04), `palette.set` order (SA-04), a duplicate's first style (SA-05), the tie tolerance (SA-07), signed zero
//! (SA-08) and the bounds checked before copying (case 25).

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

/// A new element with one drawing exposed at frame 1, made current; returns the drawing id.
fn new_drawing(h: &ExecutorHandle) -> String {
    let e = ok(h, "element.create", json!({ "type": "drawing" }))["elementIds"][0].clone();
    ok(h, "app.context.set", json!({ "elementId": e, "frame": 1 }));
    ok(h, "element.drawing.create", json!({ "elementId": e, "exposeFrom": 1, "exposeTo": 1 }))["drawingId"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A rectangle in `d` with its zone painted `colour`.
fn painted_rect(h: &ExecutorHandle, d: &str, colour: &str) {
    let r = ok(
        h,
        "draw.rectangle.add",
        json!({ "drawingId": d, "from": { "x": 300, "y": 300 }, "to": { "x": 400, "y": 360 }, "layer": "new" }),
    );
    ok(h, "colour.paint.apply", json!({ "drawingId": d, "objectIds": [r["zoneIds"][0]], "colourId": colour }));
}

/// The drawing's pixels (element composition, transparent background).
fn pixels(h: &ExecutorHandle, d: &str) -> Vec<u8> {
    let r = ok(
        h,
        "render.frame.run",
        json!({ "drawingId": d, "composition": "element", "width": 400, "background": "transparent" }),
    );
    let b = tt_persist::b64::decode(r["data"].as_str().unwrap()).unwrap();
    tt_render::decode_png(&b, 4096).unwrap().2
}

/// How many pixels are exactly `rgba`.
fn count(px: &[u8], rgba: [u8; 4]) -> usize {
    px.as_chunks::<4>().0.iter().filter(|p| **p == rgba).count()
}

/// A drawing's recovery copy of a colour, if it holds one.
fn copy_in(h: &ExecutorHandle, d: &str, colour: &str) -> Option<Value> {
    let obj = ok(h, "doc.object.get", json!({ "ref": d }))["object"].clone();
    obj["colourRecovery"].as_array()?.iter().find(|e| e["colourId"] == json!(colour)).cloned()
}

#[test]
fn a_colour_painted_then_edited_then_deleted_keeps_its_edited_value() {
    let h = fixture();
    let c = ok(&h, "colour.swatch.create", json!({ "value": { "rgba": "#3070B0FF" } }))["colourId"]
        .as_str()
        .unwrap()
        .to_owned();
    let d = new_drawing(&h);
    painted_rect(&h, &d, &c);
    ok(&h, "colour.swatch.set", json!({ "colourId": c, "rgba": "#C04010FF", "styleId": st("Day") }));
    ok(&h, "colour.swatch.set", json!({ "colourId": c, "rgba": "#C04010FF", "styleId": st("Night") }));
    let before = pixels(&h, &d);
    assert!(count(&before, [0xC0, 0x40, 0x10, 255]) > 1000, "control: the edited value is in the picture");
    let steps = history(&h).0.len();
    ok(&h, "colour.swatch.delete", json!({ "colourId": c }));
    assert_eq!(history(&h).0.len(), steps + 1, "the copy joins the deletion's one step");
    assert_eq!(pixels(&h, &d), before, "the picture keeps the edited value, not the created one or grey");
    let copy = copy_in(&h, &d, &c).unwrap_or_else(|| panic!("the drawing holds a copy of {c}"));
    assert_eq!(copy["swatch"]["colourId"], json!(c));
    // Undo restores the swatch and the list as it was (no copy before the deletion).
    ok(&h, "edit.undo", json!({}));
    assert!(copy_in(&h, &d, &c).is_none(), "undo restores the list");
    assert_eq!(ok(&h, "colour.swatch.get", json!({ "colourId": c }))["swatch"]["colourId"], json!(c));
    ok(&h, "edit.redo", json!({}));
    assert!(copy_in(&h, &d, &c).is_some(), "redo writes it again");
}

#[test]
fn a_deleted_colour_survives_save_and_reopen_and_recovery_brings_it_back() {
    let dir = crate::c13_support::tmp();
    let h = fixture();
    let c = ok(&h, "colour.swatch.create", json!({ "value": { "rgba": "#3070B0FF" } }))["colourId"]
        .as_str()
        .unwrap()
        .to_owned();
    let d = new_drawing(&h);
    painted_rect(&h, &d, &c);
    ok(&h, "colour.swatch.delete", json!({ "colourId": c }));
    // Recovery recreates it from the copy the deletion left: its id and its value, not a placeholder.
    let recovered = |h: &ExecutorHandle| {
        let back = ok(h, "colour.swatch.get", json!({ "colourId": c }))["swatch"].clone();
        assert_eq!(back["colourId"], json!(c), "recovered with its id");
        assert!(back["values"].to_string().contains("#3070B0FF"), "and its value: {back}");
        assert_ne!(back["name"], json!("Deleted colour"), "from the copy, not a placeholder");
    };
    let r = ok(&h, "colour.recovery.run", json!({}));
    assert!(r.to_string().contains(&c), "{r}");
    recovered(&h);
    ok(&h, "edit.undo", json!({}));
    // Saved without the swatch and reopened: the saved list keeps the value (no placeholder written over it), the
    // picture draws it, and the reopened project's colours hold it with its id.
    let package = dir.join("kept.animpkg");
    crate::c13_support::job_ok(&h, "project.saveAs", json!({ "path": package.to_string_lossy() }));
    ok(&h, "project.close", json!({ "onUnsaved": "fail" }));
    crate::c13_support::job_ok(&h, "project.open", json!({ "path": package.to_string_lossy() }));
    let el = ok(&h, "draw.drawing.get", json!({ "drawingId": d }))["elementId"].clone();
    ok(&h, "app.context.set", json!({ "elementId": el, "frame": 1 }));
    assert!(count(&pixels(&h, &d), [0x30, 0x70, 0xB0, 255]) > 1000, "the reopened picture keeps the value");
    let copy = copy_in(&h, &d, &c).unwrap_or_else(|| panic!("the saved list holds the copy"));
    assert!(copy["swatch"]["values"].to_string().contains("#3070B0FF"), "not a placeholder: {copy}");
    if run(&h, "colour.swatch.get", json!({ "colourId": c })).error.is_some() {
        ok(&h, "colour.recovery.run", json!({}));
    }
    recovered(&h);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_palette_delete_leaves_copies_in_two_drawings_one_locked() {
    let h = fixture();
    let pid =
        ok(&h, "colour.palette.create", json!({ "styles": ["S"], "swatches": [{ "value": { "rgba": "#20A040FF" } }] }))
            ["paletteId"]
            .as_str()
            .unwrap()
            .to_owned();
    let c = palette(&h, &pid)["swatches"][0]["colourId"].as_str().unwrap().to_owned();
    let a = new_drawing(&h);
    painted_rect(&h, &a, &c);
    let b = new_drawing(&h);
    painted_rect(&h, &b, &c);
    ok(&h, "draw.lock.set", json!({ "drawingId": b, "locked": true }));
    let (pa, pb) = (pixels(&h, &a), pixels(&h, &b));
    ok(&h, "colour.palette.delete", json!({ "paletteId": pid, "confirm": true }));
    for (d, before) in [(&a, &pa), (&b, &pb)] {
        assert!(copy_in(&h, d, &c).is_some(), "{d} holds the copy, locked or not");
        assert_eq!(&pixels(&h, d), before, "{d}'s picture is unchanged");
    }
    ok(&h, "edit.undo", json!({}));
    assert!(copy_in(&h, &a, &c).is_none() && copy_in(&h, &b, &c).is_none(), "undo restores both lists");
}

#[test]
fn replace_keeps_the_objects_order_and_an_order_change_alone_is_one_step() {
    let h = fixture();
    let p = palette(&h, MAIN);
    let mut reversed = p.clone();
    reversed["swatches"].as_array_mut().unwrap().reverse();
    reversed["styles"].as_array_mut().unwrap().reverse();
    let steps = history(&h).0.len();
    let ev = events(&h, || {
        let r = ok(&h, "colour.palette.set", json!({ "paletteId": MAIN, "palette": reversed, "mode": "replace" }));
        assert_eq!(r["created"], json!([]));
        assert_eq!(r["updated"], json!([]));
        assert_eq!(r["removed"], json!([]));
    });
    assert_eq!(history(&h).0.len(), steps + 1, "one step");
    assert_eq!(last_label(&h), "Edit Palette");
    let changed = named(&ev, "colour.palette.changed");
    assert_eq!(changed.len(), 1, "{ev:?}");
    assert_eq!(changed[0]["change"], json!("edited"));
    let got = palette(&h, MAIN);
    // Compared without the nested revision stamps (content and order).
    let unstamped = |v: &Value| -> Vec<Value> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|o| {
                let mut o = o.clone();
                o.as_object_mut().unwrap().remove("rev");
                o
            })
            .collect()
    };
    assert_eq!(unstamped(&got["swatches"]), unstamped(&reversed["swatches"]), "the object's order");
    assert_eq!(unstamped(&got["styles"]), unstamped(&reversed["styles"]));
    // get / set / get is equal, and setting what was read is no step.
    let read = palette(&h, MAIN);
    ok(&h, "colour.palette.set", json!({ "paletteId": MAIN, "palette": read, "mode": "replace" }));
    assert_eq!(palette(&h, MAIN), read);
    assert_eq!(history(&h).0.len(), steps + 1, "an unchanged object is no step");
    // Merge keeps the palette's order and appends what is new.
    let mut values = serde_json::Map::new();
    for st in got["styles"].as_array().unwrap() {
        values.insert(st["id"].as_str().unwrap().to_owned(), json!({ "rgba": "#010203FF" }));
    }
    let new = json!({ "kind": "solid", "values": values });
    let mut merge = json!({ "styles": got["styles"], "swatches": [got["swatches"][2].clone(), new] });
    merge["swatches"][0]["name"] = json!("Renamed");
    ok(&h, "colour.palette.set", json!({ "paletteId": MAIN, "palette": merge, "mode": "merge" }));
    let names = swatch_names(&h, MAIN);
    assert_eq!(names.len(), 6);
    assert_eq!(names[2], "Renamed", "updated in place");
}

#[test]
fn a_duplicate_shows_its_first_style_in_every_scene() {
    let h = fixture();
    ok(&h, "colour.style.select", json!({ "paletteId": MAIN, "styleId": st("Night") }));
    let main = palette_id(&h, MAIN);
    assert_eq!(scene_styles(&h)[&main], json!(style_id(&h, MAIN, "Night")), "control: the source shows Night");
    let copy =
        ok(&h, "colour.palette.duplicate", json!({ "paletteId": MAIN }))["paletteId"].as_str().unwrap().to_owned();
    let first = palette(&h, &copy)["styles"][0]["id"].clone();
    assert_eq!(palette(&h, &copy)["styles"][0]["name"], json!("Day"));
    assert_eq!(scene_styles(&h)[&copy], first, "the copy's first style, not the source's selection");
    check_scene_maps(&h);
}

fn one_solid(h: &ExecutorHandle, rgba: &str) -> String {
    ok(h, "colour.palette.create", json!({ "styles": ["S"], "swatches": [{ "value": { "rgba": rgba } }] }))["paletteId"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn first_rgba(h: &ExecutorHandle, pid: &str) -> String {
    palette(h, pid)["swatches"][0]["values"].as_object().unwrap().values().next().unwrap()["rgba"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_value_just_below_a_tie_rounds_down_and_its_mirror_up() {
    let h = fixture();
    // 0 + (1 - 0) x 0.4999999 = 0.4999999: not a tie, so 0.
    let pid = one_solid(&h, "#000000FF");
    ok(&h, "colour.tintBlend.apply", json!({ "paletteId": pid, "colour": "#010000FF", "blending": 49.99999 }));
    assert_eq!(first_rgba(&h, &pid), "#000000FF");
    // 1 + (0 - 1) x 0.4999999 = 0.5000001: 1.
    let pid = one_solid(&h, "#010000FF");
    ok(&h, "colour.tintBlend.apply", json!({ "paletteId": pid, "colour": "#000000FF", "blending": 49.99999 }));
    assert_eq!(first_rgba(&h, &pid), "#010000FF");
    // An exact tie still goes away from zero: 0 + 1 x 0.5 = 0.5 gives 1.
    let pid = one_solid(&h, "#000000FF");
    ok(&h, "colour.tintBlend.apply", json!({ "paletteId": pid, "colour": "#010000FF", "blending": 50 }));
    assert_eq!(first_rgba(&h, &pid), "#010000FF");
}

#[test]
fn negative_zero_positions_are_stored_as_zero_and_keep_their_order() {
    let h = fixture();
    let stops = json!([
        { "position": 0.0, "rgba": "#FF0000FF" },
        { "position": -0.0, "rgba": "#0000FFFF" },
        { "position": 1.0, "rgba": "#FFFFFFFF" }
    ]);
    let r = ok(
        &h,
        "colour.swatch.create",
        json!({ "paletteId": MAIN, "kind": "linearGradient", "value": { "stops": stops } }),
    );
    let sw = ok(&h, "colour.swatch.get", json!({ "colourId": r["colourId"] }))["swatch"].clone();
    for v in sw["values"].as_object().unwrap().values() {
        let s = v["stops"].as_array().unwrap();
        assert_eq!(s[0]["rgba"], json!("#FF0000FF"), "the given order: {v}");
        assert_eq!(s[1]["rgba"], json!("#0000FFFF"));
        let p = s[1]["position"].as_f64().unwrap();
        assert!(p == 0.0 && p.is_sign_positive(), "stored as 0.0: {p}");
    }
    // The same through swatch.set's stops.
    ok(&h, "colour.swatch.set", json!({ "colourId": r["colourId"], "stops": stops }));
    let sw = ok(&h, "colour.swatch.get", json!({ "colourId": r["colourId"] }))["swatch"].clone();
    let v = sw["values"].as_object().unwrap().values().next().unwrap().clone();
    assert!(v["stops"][1]["position"].as_f64().unwrap().is_sign_positive(), "{v}");
}

#[test]
fn stops_and_names_are_bounded_at_the_bound_and_one_past() {
    let h = fixture();
    let grad =
        ok(&h, "colour.swatch.create", json!({ "paletteId": MAIN, "kind": "linearGradient" }))["colourId"].clone();
    let stops = |n: usize| -> Value {
        (0..n).map(|i| json!({ "position": i as f64 / (n - 1) as f64, "rgba": "#000000FF" })).collect()
    };
    ok(&h, "colour.swatch.set", json!({ "colourId": grad, "stops": stops(256) }));
    let e = err(&h, "colour.swatch.set", json!({ "colourId": grad, "stops": stops(257) }));
    assert_eq!(e.code, "colour.invalidValue");
    assert_eq!((e.details["limit"].clone(), e.details["actual"].clone()), (json!("stops"), json!(257)));
    // A swatch name: 128 characters at most, refused one past, and refused far past before it is normalised.
    ok(&h, "colour.swatch.set", json!({ "colourId": grad, "name": "n".repeat(128) }));
    let e = err(&h, "colour.swatch.set", json!({ "colourId": grad, "name": "n".repeat(129) }));
    assert_eq!(e.code, "arg.invalid");
    let e = err(&h, "colour.swatch.set", json!({ "colourId": grad, "name": "e\u{301}".repeat(200_000) }));
    assert_eq!(e.code, "arg.invalid");
    assert_eq!(e.details["rule"], json!("tooLong"), "{e:?}");
}

/// Ruling G-18 (stated): a texture swatch round-trips through `colour.palette.set`. A value that omits `image` keeps
/// the stored one, so an agent changes a texture's tile flag without naming its image; and the object as read sets
/// back unchanged (the `get / set / get` above).
#[test]
fn a_texture_value_without_its_image_keeps_the_stored_one() {
    let h = fixture();
    let read = palette(&h, MAIN);
    let fabric = read["swatches"].as_array().unwrap().iter().position(|s| s["name"] == "Fabric").unwrap();
    let mut object = read.clone();
    let values = object["swatches"][fabric]["values"].as_object_mut().unwrap();
    let styles: Vec<String> = values.keys().cloned().collect();
    for v in values.values_mut() {
        let o = v.as_object_mut().unwrap();
        o.remove("image");
        o.remove("width");
        o.remove("height");
        o.insert("tile".to_owned(), json!(false));
    }
    ok(&h, "colour.palette.set", json!({ "paletteId": MAIN, "palette": object, "mode": "merge" }));
    let got = palette(&h, MAIN);
    for st in &styles {
        let (was, now) = (&read["swatches"][fabric]["values"][st], &got["swatches"][fabric]["values"][st]);
        assert_eq!(now["image"], was["image"], "{st}: the stored image is kept");
        assert_eq!(now["width"], was["width"], "{st}");
        assert_eq!(now["tile"], false, "{st}: the flag is set");
    }
}

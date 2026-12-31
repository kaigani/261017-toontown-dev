//! Ruling G-17 item 2 (findings SA-02 and SA-03; design note 1 §3): the successor of a removed current colour is read
//! from its palette's list as it was before the transaction: the first swatch that followed it and still exists, else
//! the nearest before it, else none; when its palette is gone, the first visible palette with its first swatch.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

/// A new palette of solid swatches named `names`, in order; returns `(paletteId, colourIds)`.
fn palette_named(h: &ExecutorHandle, names: &[&str]) -> (String, Vec<String>) {
    let swatches: Vec<Value> = names.iter().map(|n| json!({ "name": n, "value": { "rgba": "#808080FF" } })).collect();
    let pid = ok(h, "colour.palette.create", json!({ "styles": ["S"], "swatches": swatches }))["paletteId"]
        .as_str()
        .unwrap()
        .to_owned();
    let ids = palette(h, &pid)["swatches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["colourId"].as_str().unwrap().to_owned())
        .collect();
    (pid, ids)
}

fn delete_in_batch(h: &ExecutorHandle, ids: &[&str]) {
    let steps: Vec<Value> =
        ids.iter().map(|c| json!({ "id": "colour.swatch.delete", "params": { "colourId": c } })).collect();
    let env = batch(h, json!({ "label": "Delete", "atomic": true, "steps": steps }));
    assert!(env.error.is_none(), "{:?}", env.error);
}

#[test]
fn a_batch_deleting_an_earlier_swatch_then_the_current_one_selects_the_next_survivor() {
    let h = fixture();
    let (_, id) = palette_named(&h, &["A", "B", "C", "D", "E"]);
    ok(&h, "colour.current.set", json!({ "colourId": id[2] }));
    delete_in_batch(&h, &[&id[0], &id[2]]);
    // Before the batch C was followed by D; the remembered index (2) would give E.
    assert_eq!(current(&h).1.as_deref(), Some(id[3].as_str()), "D followed C and still exists");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(current(&h).1.as_deref(), Some(id[3].as_str()), "undo restores A and C; D, which exists, stays");
    ok(&h, "edit.redo", json!({}));
    assert_eq!(current(&h).1.as_deref(), Some(id[3].as_str()));
}

#[test]
fn a_batch_deleting_the_current_and_its_follower_skips_to_the_next_that_survives() {
    let h = fixture();
    let (_, id) = palette_named(&h, &["A", "B", "C", "D", "E"]);
    ok(&h, "colour.current.set", json!({ "colourId": id[1] }));
    delete_in_batch(&h, &[&id[2], &id[1]]);
    assert_eq!(current(&h).1.as_deref(), Some(id[3].as_str()), "C is gone too: D is the first that followed B");
}

#[test]
fn deleting_the_last_two_in_one_batch_selects_the_nearest_before() {
    let h = fixture();
    let (_, id) = palette_named(&h, &["A", "B", "C", "D", "E"]);
    ok(&h, "colour.current.set", json!({ "colourId": id[3] }));
    delete_in_batch(&h, &[&id[3], &id[4]]);
    assert_eq!(current(&h).1.as_deref(), Some(id[2].as_str()), "nothing after D survives: C, the nearest before");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(current(&h).1.as_deref(), Some(id[2].as_str()));
    // The current one last, with its predecessor deleted too: the nearest survivor before.
    ok(&h, "colour.current.set", json!({ "colourId": id[4] }));
    delete_in_batch(&h, &[&id[3], &id[4]]);
    assert_eq!(current(&h).1.as_deref(), Some(id[2].as_str()));
}

#[test]
fn deleting_every_swatch_leaves_the_palette_current_with_no_colour() {
    let h = fixture();
    let (pid, id) = palette_named(&h, &["A", "B"]);
    ok(&h, "colour.current.set", json!({ "colourId": id[0] }));
    delete_in_batch(&h, &[&id[0], &id[1]]);
    assert_eq!(current(&h), (Some(pid), None));
    ok(&h, "edit.undo", json!({}));
    let (_, c) = current(&h);
    assert_eq!(c.as_deref(), Some(id[0].as_str()), "an empty palette's index rule: its first swatch is back");
}

#[test]
fn deleting_the_current_palette_takes_the_first_visible_palette_and_its_first_swatch() {
    let h = fixture();
    // Main (Skin, Sky, Glow, Fabric, Ink) is first; the new palette's second swatch is current (index 1).
    let (q, id) = palette_named(&h, &["X", "Y"]);
    ok(&h, "colour.current.set", json!({ "colourId": id[1] }));
    ok(&h, "colour.palette.delete", json!({ "paletteId": q, "confirm": true }));
    let skin = colour_id(&h, &sw("Skin"));
    assert_eq!(current(&h), (Some(palette_id(&h, MAIN)), Some(skin.clone())), "Main's first, not its second (Sky)");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(current(&h).1, Some(skin.clone()), "undo restores the palette; Skin, which exists, stays");
    ok(&h, "edit.redo", json!({}));
    assert_eq!(current(&h).1, Some(skin));
}

#[test]
fn undoing_an_addition_selects_the_swatch_that_followed_it() {
    let h = fixture();
    ok(&h, "colour.current.set", json!({ "colourId": sw("Glow") }));
    let r = ok(&h, "colour.swatch.create", json!({ "value": { "rgba": "#123456FF" }, "index": 1 }));
    ok(&h, "colour.current.set", json!({ "colourId": r["colourId"] }));
    ok(&h, "edit.undo", json!({}));
    assert_eq!(current(&h).1, Some(colour_id(&h, &sw("Sky"))), "Sky followed the new swatch");
}

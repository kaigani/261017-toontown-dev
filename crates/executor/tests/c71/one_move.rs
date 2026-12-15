//! Ruling G-22 item 3: an item moved in a list is one `move` in the change record, on the commit, on its undo and on
//! its redo, and the `move` means what patch application means (remove at the source, then insert at the target). On
//! three lists: a palette's swatches, a drawing's layers and a group's layers; earlier, later, to the first and the last
//! place, and between neighbours. These are debug builds, so every commit also passes the commit oracle.

use serde_json::{Value, json};
use tt_executor::{Envelope, ExecutorHandle};

use crate::common::*;
use crate::support::*;

const DRAWING: &str = "dr_01K742SG0KKMCAP9X1E6Z5P4SW";

/// The ids of list `field` of an object, in order.
fn list(h: &ExecutorHandle, owner: &str, field: &str) -> Vec<String> {
    let own = get(h, owner);
    let items = own[field].as_array().unwrap_or_else(|| panic!("{owner} has no list {field}: {own}"));
    items.iter().map(|v| v.get("id").or_else(|| v.get("colourId")).unwrap().as_str().unwrap().to_owned()).collect()
}

/// The one `move` the answer records for `owner`'s list, checked to turn `before` into `after`.
fn one_recorded_move(env: &Envelope, owner: &str, field: &str, before: &[String], after: &[String], what: &str) {
    assert!(env.is_ok(), "{what}: {env:?}");
    let records: Vec<_> = env.changes.iter().filter(|c| c.id == owner).collect();
    let [record] = records.as_slice() else { panic!("{what}: one record of {owner}: {:?}", env.changes) };
    let prefix = format!("/{field}/");
    let ops: Vec<Value> = record
        .patch
        .as_ref()
        .unwrap()
        .iter()
        .filter(|o| o["path"].as_str().unwrap().starts_with(&prefix))
        .cloned()
        .collect();
    assert_eq!(ops.len(), 1, "{what}: one operation on the list: {ops:?}");
    assert_eq!(ops[0]["op"], "move", "{what}: {ops:?}");
    let place = |key: &str| ops[0][key].as_str().unwrap().strip_prefix(&prefix).unwrap().parse::<usize>().unwrap();
    assert_eq!(moved(before, place("from"), place("path")), after, "{what}: the move on the old order: {ops:?}");
}

/// Runs one move and its undo and redo. `expect` is the new order.
fn check(
    h: &ExecutorHandle,
    (owner, field): (&str, &str),
    expect: &[String],
    what: &str,
    forward: impl FnOnce() -> Envelope,
) {
    let before = list(h, owner, field);
    let env = forward();
    assert!(env.is_ok(), "{what}: {env:?}");
    assert_eq!(list(h, owner, field), expect, "{what}: the new order");
    one_recorded_move(&env, owner, field, &before, expect, &format!("{what}, commit"));
    let env = run(h, "edit.undo", json!({}));
    assert_eq!(list(h, owner, field), before, "{what}: the order after the undo");
    one_recorded_move(&env, owner, field, expect, &before, &format!("{what}, undo"));
    let env = run(h, "edit.redo", json!({}));
    assert_eq!(list(h, owner, field), expect, "{what}: the order after the redo");
    one_recorded_move(&env, owner, field, &before, expect, &format!("{what}, redo"));
}

/// `v` with the item at `from` taken out and put in at `to`.
fn moved(v: &[String], from: usize, to: usize) -> Vec<String> {
    let mut v = v.to_vec();
    let item = v.remove(from);
    v.insert(to, item);
    v
}

/// Later, earlier, to the last and the first place, and between neighbours both ways, for a list of `n`.
fn moves(n: usize) -> [(usize, usize); 6] {
    assert!(n >= 5, "a list of five or more: {n}");
    [(1, 3), (3, 1), (0, n - 1), (n - 1, 0), (1, 2), (2, 1)]
}

#[test]
fn a_moved_swatch_is_one_move_on_commit_undo_and_redo() {
    let h = fixture();
    let pal = palette_id(&h, MAIN);
    for (from, to) in moves(list(&h, &pal, "swatches").len()) {
        let before = list(&h, &pal, "swatches");
        let what = format!("swatch {from} to {to}");
        check(&h, (&pal, "swatches"), &moved(&before, from, to), &what, || {
            run(&h, "colour.swatch.move", json!({ "colourId": before[from], "index": to }))
        });
    }
}

/// The patch operations the answer records for one list, as `(from, to)` places; each is a `move`.
fn moves_of(env: &Envelope, owner: &str, field: &str) -> Vec<(usize, usize)> {
    let prefix = format!("/{field}/");
    let record = env.changes.iter().find(|c| c.id == owner).unwrap();
    let ops = record.patch.iter().flatten().filter(|o| o["path"].as_str().unwrap().starts_with(&prefix));
    ops.map(|o| {
        assert_eq!(o["op"], "move", "{o}");
        let place = |key: &str| o[key].as_str().unwrap().strip_prefix(&prefix).unwrap().parse::<usize>().unwrap();
        (place("from"), place("path"))
    })
    .collect()
}

#[test]
fn a_batch_that_moves_two_swatches_comes_back_on_undo_and_again_on_redo() {
    // Ruling G-23 item 6: an order that no single move explains, so the general walk writes the undo and the redo.
    let h = fixture();
    let pal = palette_id(&h, MAIN);
    let before = list(&h, &pal, "swatches");
    let n = before.len();
    let env = batch(
        &h,
        json!({ "label": "Two moves", "atomic": true, "steps": [
            { "id": "colour.swatch.move", "params": { "colourId": before[0], "index": n - 1 } },
            { "id": "colour.swatch.move", "params": { "colourId": before[1], "index": 2 } },
        ] }),
    );
    assert!(env.is_ok(), "{env:?}");
    let after = list(&h, &pal, "swatches");
    assert_eq!(after, moved(&moved(&before, 0, n - 1), 0, 2));
    assert_eq!(history(&h).0.len(), 1, "one step");
    let undo = run(&h, "edit.undo", json!({}));
    assert_eq!(list(&h, &pal, "swatches"), before, "undone");
    let redo = run(&h, "edit.redo", json!({}));
    assert_eq!(list(&h, &pal, "swatches"), after, "redone");
    for (env, was, is) in [(&undo, &after, &before), (&redo, &before, &after)] {
        let steps = moves_of(env, &pal, "swatches");
        assert!(steps.len() > 1, "more than one move: {steps:?}");
        let got = steps.iter().fold(was.clone(), |v, (from, to)| moved(&v, *from, *to));
        assert_eq!(got, *is, "the moves in order: {steps:?}");
    }
}

#[test]
fn a_moved_element_comes_back_on_undo_and_again_on_redo() {
    // An element's place is the scene's `tree` (a plain value, compared entry by entry); its `elements` list keeps its
    // order. So no element reorder reaches the list rule, and its records hold no `move`, as before G-22.
    let h = fixture();
    let scene = get(&h, "scene:\"Intro\"")["id"].as_str().unwrap().to_owned();
    let tree = |h: &ExecutorHandle| get(h, &scene)["tree"].clone();
    let order = |t: &Value| -> Vec<String> {
        t.as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap().to_owned()).collect()
    };
    let elements = list(&h, &scene, "elements");
    for (from, to) in moves(order(&tree(&h)).len()) {
        let before = tree(&h);
        let expect = moved(&order(&before), from, to);
        let env = run(&h, "element.order.set", json!({ "order": "timeline", "elementIds": expect }));
        let after = tree(&h);
        assert_eq!(order(&after), expect, "element {from} to {to}");
        let undo = run(&h, "edit.undo", json!({}));
        assert_eq!(tree(&h), before, "element {from} to {to}: undone");
        let redo = run(&h, "edit.redo", json!({}));
        assert_eq!(tree(&h), after, "element {from} to {to}: redone");
        for env in [env, undo, redo] {
            assert!(env.is_ok(), "{env:?}");
            let mut ops = env.changes.iter().flat_map(|c| c.patch.iter().flatten());
            assert!(ops.all(|o| o["op"] != "move"), "element {from} to {to}: {:?}", env.changes);
        }
    }
    assert_eq!(list(&h, &scene, "elements"), elements);
}

/// Adds `n` rectangles to the fixture's drawing, each on a layer of its own; the new layers.
fn layers(h: &ExecutorHandle, n: u32) -> Vec<String> {
    (0..n)
        .map(|i| {
            let x = 300 + 100 * i;
            let (from, to) = (json!({ "x": x, "y": 300 }), json!({ "x": x + 50, "y": 350 }));
            let p = json!({ "drawingId": DRAWING, "from": from, "to": to, "layer": "new" });
            ok(h, "draw.rectangle.add", p)["layerId"].as_str().unwrap().to_owned()
        })
        .collect()
}

/// Moves the items of a drawing's list to the front, the back and one step each way.
fn arrange(h: &ExecutorHandle, owner: &str, field: &str) {
    let n = list(h, owner, field).len();
    assert!(n >= 5, "a list of five or more: {n}");
    for (from, to, place) in [
        (0, n - 1, "front"),
        (n - 1, 0, "back"),
        (1, 2, "forward"),
        (2, 1, "backward"),
        (2, n - 1, "front"),
        (3, 0, "back"),
    ] {
        let before = list(h, owner, field);
        check(h, (owner, field), &moved(&before, from, to), &format!("{field} {from} {place}"), || {
            run(h, "draw.arrange.apply", json!({ "drawingId": DRAWING, "ids": [before[from]], "to": place }))
        });
    }
}

#[test]
fn a_moved_layer_is_one_move_on_commit_undo_and_redo() {
    let h = fixture();
    layers(&h, 4);
    arrange(&h, DRAWING, "nodes");
}

#[test]
fn a_moved_layer_of_a_group_is_one_move_on_commit_undo_and_redo() {
    let h = fixture();
    let ids = layers(&h, 5);
    let made = ok(&h, "draw.group.create", json!({ "drawingId": DRAWING, "ids": ids }));
    arrange(&h, &format!("{DRAWING}/{}", made["groupId"].as_str().unwrap()), "children");
}

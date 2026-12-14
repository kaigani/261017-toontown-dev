//! M6 C6.3 fix pass (builder), ruling F-130 item 8 (C63B-R1S-08): every generic deletion of a skeleton, alone or with
//! anything else, takes its bone group and bones and moves its skin elements out to the skeleton's place in the
//! hierarchy (its level, its index), keeping their world placement, as a peg's deletion promotes its children; one undo
//! step with whatever else was selected. Through `element.delete`, `edit.delete` (the Timeline's Delete) and
//! `anim.skeleton.delete`, with the reviewer's two inputs: the skeleton with an unrelated drawing, and the skeleton with
//! one of its two bones. A cut takes a skeleton's whole subtree to the clipboard, as it takes a peg's.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

/// A skeleton `Puppet` made from Bob (the sample has a `Rig` already) (so standing where Bob stood) with two chained bones, Bob's frame-1 world matrix
/// moved by a peg-like offset on the skeleton (so keeping the world placement is visible): (rig, bone 1, bone 2).
fn rig(h: &ExecutorHandle) -> (String, String, String) {
    let rig = ok(h, "anim.skeleton.create", json!({"name": "Puppet", "skinIds": [BOB]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let b1 = ok(h, "anim.bone.create", json!({"skeletonId": rig, "root": {"x": 0, "y": 0}, "tip": {"x": 1, "y": 0}}))
        ["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    let b2 =
        ok(h, "anim.bone.create", json!({"skeletonId": rig, "parentBoneId": b1, "tip": {"x": 2, "y": 0}}))["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
    // The skeleton moved and turned, so Bob's world placement depends on it.
    ok(
        h,
        "anim.transform.set",
        json!({"nodeIds": [rig], "frame": 1, "position": {"x": 0.5, "y": 0.25, "z": 0}, "rotation": 20}),
    );
    (rig, b1, b2)
}

fn tree(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "anim.hierarchy.get", json!({}))["nodes"].as_array().unwrap().clone()
}

fn node<'a>(nodes: &'a [Value], id: &str) -> Option<&'a Value> {
    nodes.iter().find(|n| n["id"] == id)
}

/// A node's level (its parent) and index among its siblings.
fn place(nodes: &[Value], id: &str) -> (Value, usize) {
    let n = node(nodes, id).unwrap_or_else(|| panic!("{id} in the tree"));
    let parent = n["parentId"].clone();
    let siblings: Vec<&Value> = match parent.as_str() {
        Some(p) => node(nodes, p).unwrap()["childIds"].as_array().unwrap().iter().collect(),
        None => nodes.iter().filter(|x| x["parentId"].is_null()).map(|x| &x["id"]).collect(),
    };
    (parent, siblings.iter().position(|s| *s == id).unwrap())
}

fn world(h: &ExecutorHandle, id: &str) -> Vec<f64> {
    ok(h, "anim.evaluate", json!({"nodeIds": [id], "frames": [1], "include": ["world"]}))["frames"][0]["nodes"][0]["world"]
        ["matrix"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect()
}

fn steps(h: &ExecutorHandle) -> usize {
    ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len()
}

fn id_of(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

/// Deletes through `route` and checks the outcome: the skeleton, its rows and bones gone; Bob at the skeleton's place
/// with its world placement; `also` gone; one undo step, which brings everything back.
fn deletes(
    route: &str,
    with: &dyn Fn(&str, &str, &str) -> Vec<String>,
    also: &dyn Fn(&str, &str, &str) -> Vec<String>,
) {
    let h = fixture();
    ok(&h, "app.context.set", json!({"frame": 1}));
    let (rig, b1, b2) = rig(&h);
    let bob = id_of(&h, BOB);
    let before_tree = tree(&h);
    let rig_place = place(&before_tree, &rig);
    let rows: Vec<String> = node(&before_tree, &rig).unwrap()["childIds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(rows.len(), 2, "the bone group and the skin group");
    let bob_world = world(&h, &bob);
    let ids = with(&rig, &b1, &b2);
    let steps_before = steps(&h);
    let r = h.invoke(tt_executor::Invocation::user(
        route,
        match route {
            "element.delete" => json!({"elementIds": ids}),
            "anim.skeleton.delete" => json!({"skeletonId": rig}),
            _ => json!({"context": "timeline", "objectIds": ids}),
        },
    ));
    assert!(r.error.is_none(), "{route} {ids:?}: {:?}", r.error);
    assert_eq!(steps(&h), steps_before + 1, "{route}: one undo step");

    let after = tree(&h);
    for gone in [rig.clone(), b1.clone(), b2.clone()].iter().chain(&rows).chain(&also(&rig, &b1, &b2)) {
        assert!(node(&after, gone).is_none(), "{route}: {gone} deleted");
    }
    assert_eq!(place(&after, &bob), rig_place, "{route}: Bob at the skeleton's place");
    let now = world(&h, &bob);
    for (a, b) in now.iter().zip(&bob_world) {
        assert!((a - b).abs() < 1e-9, "{route}: Bob's world placement kept: {now:?} against {bob_world:?}");
    }
    ok(&h, "edit.undo", json!({}));
    assert_eq!(tree(&h), before_tree, "{route}: one undo restores the tree");
}

#[test]
fn deleting_a_skeleton_with_an_unrelated_drawing_promotes_its_skin() {
    let with_bg = |rig: &str, _: &str, _: &str| vec![rig.to_owned(), BACKGROUND.to_owned()];
    deletes("element.delete", &with_bg, &|_, _, _| vec![]);
    deletes("edit.delete", &with_bg, &|_, _, _| vec![]);
    // Background's deletion is checked by id below (its reference is a name path).
    let h = fixture();
    let (rig, _, _) = rig(&h);
    let background = id_of(&h, BACKGROUND);
    ok(&h, "edit.delete", json!({"context": "timeline", "objectIds": [rig, BACKGROUND]}));
    assert!(node(&tree(&h), &background).is_none(), "Background deleted");
}

#[test]
fn deleting_a_skeleton_with_one_of_its_bones_promotes_its_skin() {
    let with_bone = |rig: &str, _: &str, b2: &str| vec![rig.to_owned(), b2.to_owned()];
    deletes("element.delete", &with_bone, &|_, _, _| vec![]);
    deletes("edit.delete", &with_bone, &|_, _, _| vec![]);
    let with_first = |rig: &str, b1: &str, _: &str| vec![rig.to_owned(), b1.to_owned()];
    deletes("edit.delete", &with_first, &|_, _, _| vec![]);
}

#[test]
fn a_skeleton_alone_goes_the_same_way_by_every_route() {
    let alone = |rig: &str, _: &str, _: &str| vec![rig.to_owned()];
    deletes("element.delete", &alone, &|_, _, _| vec![]);
    deletes("edit.delete", &alone, &|_, _, _| vec![]);
    deletes("anim.skeleton.delete", &alone, &|_, _, _| vec![]);
}

/// A cut takes the skeleton's whole subtree (its bones and its skin) to the clipboard, as a cut of a peg takes its
/// children; a paste brings it back as one skeleton.
#[test]
fn a_cut_takes_a_skeleton_with_its_subtree() {
    let h = fixture();
    let (rig, _, _) = rig(&h);
    let bob = id_of(&h, BOB);
    let background = id_of(&h, BACKGROUND);
    ok(&h, "edit.cut", json!({"context": "timeline", "objectIds": [rig, BACKGROUND]}));
    let after = tree(&h);
    for gone in [&rig, &bob, &background] {
        assert!(node(&after, gone).is_none(), "{gone} cut");
    }
    ok(&h, "edit.paste", json!({"context": "timeline"}));
    let pasted = tree(&h);
    let puppets: Vec<&Value> = pasted.iter().filter(|n| n["name"] == "Puppet").collect();
    assert_eq!(puppets.len(), 1, "the skeleton pasted: {pasted:?}");
    assert_eq!(puppets[0]["kind"], "skeleton");
    assert_eq!(puppets[0]["childIds"].as_array().unwrap().len(), 2, "with its two groups");
    assert!(pasted.iter().any(|n| n["name"] == "Bob"), "and its skin");
}

//! M6 C6.3 fix pass (builder), ruling F-131 items 3 and 6.
//!
//! - Item 3 (C63B-R1A-01; 05 line 971: "placed at that element's position in the hierarchy"): a skeleton made from an
//!   element takes that element's own index among its siblings, under its parent, through `anim.skeleton.create
//!   {skinIds}` alone and with the parent the Bone creator names; a call naming another parent keeps it there.
//! - Item 6 (C63B-R1A-02; 05 line 971: default names "Bone 1", "Bone 2"): `anim.bone.create` without a name.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

fn tree(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "anim.hierarchy.get", json!({}))["nodes"].as_array().unwrap().clone()
}

/// A node's parent and its index among its siblings.
fn place(h: &ExecutorHandle, id: &str) -> (Value, usize) {
    let nodes = tree(h);
    let n = nodes.iter().find(|x| x["id"] == id).unwrap_or_else(|| panic!("{id}"));
    let parent = n["parentId"].clone();
    let siblings: Vec<Value> = match parent.as_str() {
        Some(p) => nodes.iter().find(|x| x["id"] == p).unwrap()["childIds"].as_array().unwrap().clone(),
        None => nodes.iter().filter(|x| x["parentId"].is_null()).map(|x| x["id"].clone()).collect(),
    };
    (parent, siblings.iter().position(|s| *s == id).unwrap())
}

fn id_of(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

/// The reviewer's case: an element `Above` first under Bob's parent, Bob second. Returns (Bob, Bob's place).
fn above_bob(h: &ExecutorHandle) -> (String, (Value, usize)) {
    let bob = id_of(h, BOB);
    let above = ok(h, "element.create", json!({"type": "drawing", "name": "Above", "above": bob}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(place(h, &above), (place(h, &bob).0, 0), "Above first, at Bob's level");
    let at = place(h, &bob);
    assert_eq!(at.1, 1, "Bob second");
    (bob, at)
}

#[test]
fn a_skeleton_made_from_an_element_takes_its_place() {
    // anim.skeleton.create {skinIds} alone.
    let h = fixture();
    let (bob, was) = above_bob(&h);
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Puppet", "skinIds": [bob]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(place(&h, &sk), was, "the skeleton at Bob's index under Bob's parent");

    // With the parent the Bone creator names (the skin's own).
    let h = fixture();
    let (bob, was) = above_bob(&h);
    let sk =
        ok(&h, "anim.skeleton.create", json!({"name": "Puppet", "skinIds": [bob], "parentId": was.0}))["skeletonId"]
            .as_str()
            .unwrap()
            .to_owned();
    assert_eq!(place(&h, &sk), was);

    // A call naming another parent (the scene's root level) keeps it there.
    let h = fixture();
    let (bob, was) = above_bob(&h);
    let elsewhere = ok(&h, "element.create", json!({"type": "peg", "name": "Elsewhere"}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Puppet", "skinIds": [bob], "parentId": elsewhere}))
        ["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(place(&h, &sk).0, json!(elsewhere), "under the parent named");
    assert_ne!(place(&h, &sk).0, was.0);
}

#[test]
fn bones_are_named_bone_1_bone_2() {
    let h = fixture();
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Puppet"}))["skeletonId"].as_str().unwrap().to_owned();
    let make = |h: &ExecutorHandle| {
        let b = ok(h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": 0, "y": 0}, "tip": {"x": 1, "y": 0}}))
            ["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
        (b.clone(), get(h, &b)["name"].as_str().unwrap().to_owned())
    };
    let (first, n1) = make(&h);
    let (_, n2) = make(&h);
    assert_eq!((n1.as_str(), n2.as_str()), ("Bone 1", "Bone 2"));
    ok(&h, "anim.bone.delete", json!({"boneIds": [first]}));
    assert_eq!(make(&h).1, "Bone 1", "the first number not taken");
    assert_eq!(make(&h).1, "Bone 3");
}

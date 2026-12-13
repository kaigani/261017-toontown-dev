//! M6 C6.3a step 2 (builder), design note 11 §3 (05 §13.1-§13.5): `anim.skeleton.create`, `anim.skeleton.get`,
//! `anim.bone.create`, `anim.bone.rest.set` and `anim.bone.pose.set`. Each command's effect and refusals, the precheck
//! equal to the handler (a dry run answers what the run answers), and one undo step each. The fixture's skeleton "Rig"
//! has the bone "Arm" (rest x 0, y 1, rotation 90, length 1.5; rotation keyed 0 at frame 1).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, InvokeOptions};

const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";
const ARM: &str = "scene:\"Intro\"/element:\"Arm\"";
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 1e-6, "{what}: {a} against {b}");
}

fn bone<'a>(sk: &'a Value, name: &str) -> &'a Value {
    sk["bones"].as_array().unwrap().iter().find(|b| b["name"] == name).unwrap_or_else(|| panic!("no {name}: {sk}"))
}

/// The dry run's outcome equals the run's (the precheck is the handler's own plan).
fn dry_equals_run(h: &ExecutorHandle, id: &str, params: Value) -> Result<Value, tt_registry::CommandError> {
    let dry = with(h, id, params.clone(), InvokeOptions { dry_run: true, ..InvokeOptions::default() });
    let env = run(h, id, params);
    assert_eq!(dry.error.as_ref().map(|e| e.code.clone()), env.error.as_ref().map(|e| e.code.clone()), "{id}");
    match env.error {
        Some(e) => Err(e),
        None => Ok(env.result.unwrap_or(Value::Null)),
    }
}

fn steps(h: &ExecutorHandle) -> usize {
    ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len()
}

#[test]
fn a_skeleton_is_made_with_its_two_groups_and_its_skin_keeps_its_place() {
    let h = fixture();
    let before = steps(&h);
    let world = |h: &ExecutorHandle| {
        let r = ok(h, "anim.evaluate", json!({"nodeIds": [BOB], "frames": [1]}));
        r["frames"][0]["nodes"][0]["world"]["matrix"].clone()
    };
    let w0 = world(&h);
    let made = dry_equals_run(&h, "anim.skeleton.create", json!({"name": "Rig2", "skinIds": [BOB]})).unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": made["skeletonId"], "frame": 1}));
    assert_eq!(sk["boneGroupId"], made["boneGroupId"]);
    assert_eq!(sk["skinGroupId"], made["skinGroupId"]);
    assert_eq!(sk["bones"], json!([]), "a new skeleton has no bones");
    let bob = get(&h, BOB)["id"].clone();
    assert_eq!(sk["skinIds"], json!([bob]), "Bob is in the skin group");
    let w1 = world(&h);
    for (a, b) in w0.as_array().unwrap().iter().zip(w1.as_array().unwrap()) {
        close(a.as_f64().unwrap(), b.as_f64().unwrap(), "Bob's world placement kept");
    }
    // A skin element is a drawing or image element.
    let e = dry_equals_run(&h, "anim.skeleton.create", json!({"skinIds": [RIG]})).unwrap_err();
    assert_eq!(e.code, "ref.wrongType", "{e:?}");
}

#[test]
fn the_skeleton_read_gives_each_bone_rest_and_current_values() {
    let h = fixture();
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    let arm = bone(&sk, "Arm");
    assert_eq!(arm["parentBoneId"], Value::Null, "a root bone");
    for (k, v) in [("x", 0.0), ("y", 1.0), ("rotation", 90.0), ("length", 1.5)] {
        close(arm["rest"][k].as_f64().unwrap(), v, &format!("rest {k}"));
    }
    // Current: rotation keyed 0 at frame 1 (absolute); x, y and length unkeyed are the rest values.
    for (k, v) in [("x", 0.0), ("y", 1.0), ("rotation", 0.0), ("length", 1.5)] {
        close(arm["current"][k].as_f64().unwrap(), v, &format!("current {k}"));
    }
    // The tip is the length along the bone's direction from its root, in world space (the skeleton's placement).
    let (r, t) = (&arm["current"]["rootWorld"], &arm["current"]["tipWorld"]);
    let d = (t["x"].as_f64().unwrap() - r["x"].as_f64().unwrap())
        .hypot(t["y"].as_f64().unwrap() - r["y"].as_f64().unwrap());
    assert!(d > 0.0, "{arm}");
    // C6.3b (design note 13 §5): a bone reads its skeleton; a node that is neither is refused.
    assert_eq!(ok(&h, "anim.skeleton.get", json!({"skeletonId": ARM}))["skeletonId"], get(&h, RIG)["id"]);
    assert_eq!(err(&h, "anim.skeleton.get", json!({"skeletonId": BOB})).code, "anim.notFound");
}

#[test]
fn a_freestanding_bone_takes_its_rest_from_root_and_tip_and_is_selected() {
    let h = fixture();
    let before = steps(&h);
    let r = dry_equals_run(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "root": {"x": 1, "y": 0}, "tip": {"x": 1, "y": 2}, "name": "Leg"}),
    )
    .unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    let leg = bone(&sk, "Leg");
    assert_eq!(leg["id"], r["boneId"]);
    assert_eq!(leg["parentBoneId"], Value::Null);
    for (k, v) in [("x", 1.0), ("y", 0.0), ("rotation", 90.0), ("length", 2.0)] {
        close(leg["rest"][k].as_f64().unwrap(), v, &format!("rest {k}"));
    }
    // 05 §13.4: the new bone is selected.
    assert_eq!(ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"], json!([r["boneId"]]));
    // Refusals: no root and no parent; a tip on the root.
    let e = dry_equals_run(&h, "anim.bone.create", json!({"skeletonId": RIG, "tip": {"x": 1, "y": 2}})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/root")));
    let e = dry_equals_run(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "root": {"x": 1, "y": 1}, "tip": {"x": 1, "y": 1.005}}),
    )
    .unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/tip")));
}

#[test]
fn a_chained_bone_starts_at_its_parents_tip_with_a_relative_rest_rotation() {
    let h = fixture();
    // The Arm at rest: root (0, 1), direction 90 degrees, length 1.5: its tip at (0, 2.5). A tip at (1.5, 2.5) points
    // along +X: 0 degrees in skeleton space, -90 relative to the Arm.
    let r = dry_equals_run(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 1.5, "y": 2.5}, "name": "Hand"}),
    )
    .unwrap();
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    let hand = bone(&sk, "Hand");
    assert_eq!(hand["id"], r["boneId"]);
    assert_eq!(hand["parentBoneId"], bone(&sk, "Arm")["id"]);
    close(hand["rest"]["rotation"].as_f64().unwrap(), -90.0, "rest rotation relative to the parent");
    close(hand["rest"]["length"].as_f64().unwrap(), 1.5, "rest length");
    // A chained bone takes no root.
    let e = dry_equals_run(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": ARM, "root": {"x": 0, "y": 0}, "tip": {"x": 1, "y": 3}}),
    )
    .unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/root")));
    // A parent bone in another skeleton is refused.
    let other = ok(&h, "anim.skeleton.create", json!({"name": "Other"}))["skeletonId"].clone();
    let e = dry_equals_run(
        &h,
        "anim.bone.create",
        json!({"skeletonId": other, "parentBoneId": ARM, "tip": {"x": 1, "y": 3}}),
    )
    .unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/parentBoneId")));
}

#[test]
fn rest_values_are_set_and_a_chained_bone_has_no_rest_position() {
    let h = fixture();
    let before = steps(&h);
    dry_equals_run(&h, "anim.bone.rest.set", json!({"boneId": ARM, "length": 2, "x": 0.5})).unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    close(bone(&sk, "Arm")["rest"]["length"].as_f64().unwrap(), 2.0, "rest length");
    close(bone(&sk, "Arm")["rest"]["x"].as_f64().unwrap(), 0.5, "rest x");
    let hand =
        ok(&h, "anim.bone.create", json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 2, "y": 3}}))["boneId"]
            .clone();
    let e = dry_equals_run(&h, "anim.bone.rest.set", json!({"boneId": hand, "y": 1})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("anim.boneChained", Some("/y")));
    let e = dry_equals_run(&h, "anim.bone.rest.set", json!({"boneId": ARM, "length": 0.005})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/length")));
    assert_eq!(err(&h, "anim.bone.rest.set", json!({"boneId": RIG, "length": 1})).code, "anim.notFound");
}

#[test]
fn a_pose_keys_the_bones_and_a_skeleton_space_rotation_is_made_local() {
    let h = fixture();
    let hand = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 1.5, "y": 2.5}, "name": "Hand"}),
    )["boneId"]
        .clone();
    // At frame 1 the Arm's rotation is keyed 0: the Hand's skeleton-space 30 degrees is 30 relative to it.
    ok(&h, "anim.function.key.set", json!({"nodeId": ARM, "channel": "rotation", "frame": 1, "value": 20}));
    let before = steps(&h);
    let r = dry_equals_run(
        &h,
        "anim.bone.pose.set",
        json!({"frame": 1, "rotationSpace": "skeleton", "bones": [
        {"boneId": hand, "rotation": 50, "length": 2},
        {"boneId": ARM, "x": 0.25}]}),
    )
    .unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    assert_eq!(r["keyed"][0]["channels"], json!(["rotation", "bone.length"]), "{r}");
    assert_eq!(r["keyed"][1]["channels"], json!(["bone.x"]), "{r}");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    // Local = 50 (skeleton space) - 20 (the Arm's direction at frame 1).
    close(bone(&sk, "Hand")["current"]["rotation"].as_f64().unwrap(), 30.0, "local rotation");
    close(bone(&sk, "Hand")["current"]["length"].as_f64().unwrap(), 2.0, "keyed length");
    close(bone(&sk, "Arm")["current"]["x"].as_f64().unwrap(), 0.25, "keyed x");
    // Refusals: a chained bone's position; a length too short.
    let e =
        dry_equals_run(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": hand, "x": 1}]})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("anim.boneChained", Some("/bones/0/x")));
    let e = dry_equals_run(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": ARM, "length": 0}]}))
        .unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/bones/0/length")));
}

/// Ruling F-116 item 1 (C63A-R1SA-01; design note 11 §3: "`rotationSpace: skeleton` converts to the bone's local
/// angle"): every skeleton-space angle given in one call is true in the pose the call makes, its ancestors given in the
/// same call included. A skeleton-space direction is the sum of the local angles from the chain's root (05 §13.2).
#[test]
fn skeleton_space_angles_given_together_are_all_true_in_the_resulting_pose() {
    let chain = |h: &ExecutorHandle| -> (Value, Value) {
        let hand = ok(
            h,
            "anim.bone.create",
            json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 1.5, "y": 2.5}, "name": "Hand"}),
        )["boneId"]
            .clone();
        let finger = ok(
            h,
            "anim.bone.create",
            json!({"skeletonId": RIG, "parentBoneId": hand, "tip": {"x": 2.0, "y": 3.0}, "name": "Finger"}),
        )["boneId"]
            .clone();
        ok(h, "anim.function.key.set", json!({"nodeId": ARM, "channel": "rotation", "frame": 1, "value": 0}));
        (hand, finger)
    };
    let local = |h: &ExecutorHandle, name: &str| {
        let sk = ok(h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
        bone(&sk, name)["current"]["rotation"].as_f64().unwrap()
    };
    // The pair, in both orders: the Arm to 30 and the Hand to 90 in skeleton space.
    for order in [[0usize, 1], [1, 0]] {
        let h = fixture();
        let (hand, _) = chain(&h);
        let entries = [json!({"boneId": ARM, "rotation": 30}), json!({"boneId": hand, "rotation": 90})];
        let bones: Vec<Value> = order.iter().map(|i| entries[*i].clone()).collect();
        dry_equals_run(&h, "anim.bone.pose.set", json!({"frame": 1, "rotationSpace": "skeleton", "bones": bones}))
            .unwrap();
        close(local(&h, "Arm"), 30.0, &format!("{order:?}: the Arm"));
        close(local(&h, "Arm") + local(&h, "Hand"), 90.0, &format!("{order:?}: the Hand's direction"));
    }
    // Three bones, all given, in every order of the list: 30, 60, 100 in skeleton space.
    for order in [[0usize, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let h = fixture();
        let (hand, finger) = chain(&h);
        let entries = [
            json!({"boneId": ARM, "rotation": 30}),
            json!({"boneId": hand, "rotation": 60}),
            json!({"boneId": finger, "rotation": 100}),
        ];
        let bones: Vec<Value> = order.iter().map(|i| entries[*i].clone()).collect();
        dry_equals_run(&h, "anim.bone.pose.set", json!({"frame": 1, "rotationSpace": "skeleton", "bones": bones}))
            .unwrap();
        let (a, b, c) = (local(&h, "Arm"), local(&h, "Hand"), local(&h, "Finger"));
        close(a, 30.0, &format!("{order:?}: the Arm"));
        close(a + b, 60.0, &format!("{order:?}: the Hand's direction"));
        close(a + b + c, 100.0, &format!("{order:?}: the Finger's direction"));
    }
    // Three bones, the middle one not given: it keeps its local angle under its parent's new direction.
    let h = fixture();
    let (_, finger) = chain(&h);
    let hand_local = local(&h, "Hand");
    dry_equals_run(
        &h,
        "anim.bone.pose.set",
        json!({"frame": 1, "rotationSpace": "skeleton", "bones": [{"boneId": finger, "rotation": 100}, {"boneId": ARM, "rotation": 30}]}),
    )
    .unwrap();
    close(local(&h, "Hand"), hand_local, "the Hand keeps its local angle");
    close(local(&h, "Arm") + local(&h, "Hand") + local(&h, "Finger"), 100.0, "the Finger's direction");
}

fn element_block(h: &ExecutorHandle, r: &str, block: &str) -> Value {
    get(h, r)[block].clone()
}

#[test]
fn skeleton_properties_are_set_one_step_and_a_bad_colour_is_refused() {
    let h = fixture();
    let before = steps(&h);
    dry_equals_run(
        &h,
        "anim.skeleton.set",
        json!({"skeletonId": RIG, "boneColour": "#FF8000", "showInfluence": false, "vectorQuality": "high", "deformationEnabled": false}),
    )
    .unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    let b = element_block(&h, RIG, "skeleton");
    assert_eq!(b["showInfluence"], false, "{b}");
    assert_eq!(b["vectorQuality"], "high", "{b}");
    assert_eq!(b["deformationEnabled"], false, "{b}");
    assert!(b["boneColour"].as_str().unwrap().to_uppercase().starts_with("#FF8000"), "{b}");
    assert_eq!(err(&h, "anim.skeleton.set", json!({"skeletonId": ARM, "showRoot": true})).code, "anim.notFound");
}

#[test]
fn a_zone_of_influence_is_set_and_a_region_needs_three_points() {
    let h = fixture();
    let before = steps(&h);
    dry_equals_run(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": ARM, "type": "elliptical", "lengthRadius": 1, "widthRadius": 0.5,
               "regionPath": [{"x": 0, "y": 0}, {"x": 1, "y": 0}, {"x": 0, "y": 1}]}),
    )
    .unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    let inf = element_block(&h, ARM, "bone")["influence"].clone();
    assert_eq!(inf["type"], "elliptical", "{inf}");
    assert_eq!(inf["lengthRadius"], 1.0, "{inf}");
    assert_eq!(inf["widthRadius"], 0.5, "{inf}");
    assert_eq!(inf["region"].as_array().unwrap().len(), 3, "{inf}");
    // An empty region clears it.
    ok(&h, "anim.bone.influence.set", json!({"boneId": ARM, "regionPath": []}));
    assert_eq!(element_block(&h, ARM, "bone")["influence"]["region"], Value::Null);
    let e = dry_equals_run(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": ARM, "regionPath": [{"x": 0, "y": 0}, {"x": 1, "y": 1}]}),
    )
    .unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/regionPath")));
    let e = dry_equals_run(&h, "anim.bone.influence.set", json!({"boneId": ARM, "widthRadius": -1})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/widthRadius")));
}

#[test]
fn the_skeleton_above_a_bone_or_a_skin_element_is_selected() {
    let h = fixture();
    let rig = get(&h, RIG)["id"].clone();
    let r = dry_equals_run(&h, "anim.skeleton.root.select", json!({"fromId": ARM})).unwrap();
    assert_eq!(r["skeletonId"], rig);
    assert_eq!(ok(&h, "edit.selection.get", json!({"context": "staging"}))["ids"], json!([rig]));
    // A skin element's skeleton.
    let made = ok(&h, "anim.skeleton.create", json!({"name": "Rig2", "skinIds": [BOB]}));
    let r = dry_equals_run(&h, "anim.skeleton.root.select", json!({"fromId": BOB})).unwrap();
    assert_eq!(r["skeletonId"], made["skeletonId"]);
    // The skeleton itself; and a node with no skeleton above it.
    assert_eq!(ok(&h, "anim.skeleton.root.select", json!({"fromId": RIG}))["skeletonId"], rig);
    let peg = ok(&h, "element.create", json!({"type": "peg", "name": "Lone"}))["elementIds"][0].clone();
    let e = dry_equals_run(&h, "anim.skeleton.root.select", json!({"fromId": peg})).unwrap_err();
    assert_eq!(e.code, "anim.notFound", "{e:?}");
}

#[test]
fn the_rest_pose_is_keyed_at_a_frame_or_at_every_keyframe() {
    let h = fixture();
    let hand = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 1.5, "y": 2.5}, "name": "Hand"}),
    )["boneId"]
        .clone();
    ok(
        &h,
        "anim.bone.pose.set",
        json!({"frame": 5, "bones": [{"boneId": hand, "rotation": 10}, {"boneId": ARM, "rotation": 40}]}),
    );
    let before = steps(&h);
    let r = dry_equals_run(&h, "anim.skeleton.restPose.apply", json!({"skeletonId": RIG, "frame": 5})).unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    assert_eq!(r["frames"], json!([5]));
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 5}));
    close(bone(&sk, "Arm")["current"]["rotation"].as_f64().unwrap(), 90.0, "the Arm at rest");
    close(bone(&sk, "Hand")["current"]["rotation"].as_f64().unwrap(), -90.0, "the Hand at rest (relative)");
    // Every keyframe: the Arm's key at 1 and the pose's at 5.
    ok(&h, "anim.bone.pose.set", json!({"frame": 5, "bones": [{"boneId": ARM, "rotation": 40}]}));
    let r = ok(&h, "anim.skeleton.restPose.apply", json!({"skeletonId": RIG, "scope": "allKeyframes"}));
    assert_eq!(r["frames"], json!([1, 5]), "{r}");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    close(bone(&sk, "Arm")["current"]["rotation"].as_f64().unwrap(), 90.0, "rest at frame 1");
}

#[test]
fn skin_elements_go_in_and_out_keeping_their_place() {
    let h = fixture();
    let made = ok(&h, "anim.skeleton.create", json!({"name": "Rig2"}));
    let world = |h: &ExecutorHandle| {
        ok(h, "anim.evaluate", json!({"nodeIds": [BOB], "frames": [1]}))["frames"][0]["nodes"][0]["world"]["matrix"]
            .clone()
    };
    let w0 = world(&h);
    let before = steps(&h);
    dry_equals_run(&h, "anim.skeleton.skin.add", json!({"skeletonId": made["skeletonId"], "elementIds": [BOB]}))
        .unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": made["skeletonId"]}));
    assert_eq!(sk["skinIds"], json!([get(&h, BOB)["id"]]));
    dry_equals_run(&h, "anim.skeleton.skin.remove", json!({"skeletonId": made["skeletonId"], "elementIds": [BOB]}))
        .unwrap();
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": made["skeletonId"]}));
    assert_eq!(sk["skinIds"], json!([]));
    for (a, b) in w0.as_array().unwrap().iter().zip(world(&h).as_array().unwrap()) {
        close(a.as_f64().unwrap(), b.as_f64().unwrap(), "Bob's world placement kept");
    }
    // Removing an element that is not in the skin group; adding one that is no drawing or image.
    let e =
        dry_equals_run(&h, "anim.skeleton.skin.remove", json!({"skeletonId": made["skeletonId"], "elementIds": [BOB]}))
            .unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/elementIds/0")));
    let e =
        dry_equals_run(&h, "anim.skeleton.skin.add", json!({"skeletonId": made["skeletonId"], "elementIds": [RIG]}))
            .unwrap_err();
    assert_eq!(e.code, "ref.wrongType", "{e:?}");
}

#[test]
fn a_skeleton_is_deleted_with_its_bones_and_its_skin_kept_or_deleted() {
    for keep in [true, false] {
        let h = fixture();
        let made = ok(&h, "anim.skeleton.create", json!({"name": "Rig2", "skinIds": [BOB]}));
        ok(
            &h,
            "anim.bone.create",
            json!({"skeletonId": made["skeletonId"], "root": {"x": 0, "y": 0}, "tip": {"x": 1, "y": 0}, "name": "B1"}),
        );
        let before = steps(&h);
        dry_equals_run(&h, "anim.skeleton.delete", json!({"skeletonId": made["skeletonId"], "keepSkin": keep}))
            .unwrap();
        assert_eq!(steps(&h), before + 1, "keepSkin {keep}: one step");
        assert_eq!(err(&h, "anim.skeleton.get", json!({"skeletonId": made["skeletonId"]})).code, "anim.notFound");
        let found = ok(&h, "doc.object.find", json!({"type": "element", "name": "B1"}));
        assert_eq!(found["items"].as_array().map(Vec::len).unwrap_or(0), 0, "the bone is gone");
        let bob = run(&h, "doc.object.get", json!({"ref": BOB}));
        assert_eq!(bob.error.is_none(), keep, "keepSkin {keep}: Bob kept or deleted");
    }
    let h = fixture();
    let e = dry_equals_run(&h, "anim.skeleton.delete", json!({"skeletonId": ARM})).unwrap_err();
    assert_eq!(e.code, "anim.notFound");
}

/// A bone's rest direction in skeleton space (the parent bones' rest rotations added up).
fn rest_direction(sk: &Value, name: &str) -> f64 {
    let b = bone(sk, name);
    let own = b["rest"]["rotation"].as_f64().unwrap();
    match b["parentBoneId"].as_str() {
        Some(pid) => {
            let parent = sk["bones"].as_array().unwrap().iter().find(|x| x["id"] == pid).unwrap();
            own + rest_direction(sk, parent["name"].as_str().unwrap())
        }
        None => own,
    }
}

#[test]
fn a_bone_is_reparented_keeping_its_rest_direction() {
    let h = fixture();
    let leg = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "root": {"x": 2, "y": 0}, "tip": {"x": 3, "y": 1}, "name": "Leg"}),
    )["boneId"]
        .clone();
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    let dir = rest_direction(&sk, "Leg");
    let before = steps(&h);
    dry_equals_run(&h, "anim.bone.parent.set", json!({"boneId": leg, "parentBoneId": ARM})).unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    assert_eq!(bone(&sk, "Leg")["parentBoneId"], bone(&sk, "Arm")["id"]);
    close(rest_direction(&sk, "Leg"), dir, "the direction kept, chained");
    // Back to a root bone: its root is the Arm's tip (0, 2.5) and its direction kept.
    dry_equals_run(&h, "anim.bone.parent.set", json!({"boneId": leg, "parentBoneId": null})).unwrap();
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    assert_eq!(bone(&sk, "Leg")["parentBoneId"], Value::Null);
    close(rest_direction(&sk, "Leg"), dir, "the direction kept, root");
    close(bone(&sk, "Leg")["rest"]["x"].as_f64().unwrap(), 0.0, "root x at the Arm's tip");
    close(bone(&sk, "Leg")["rest"]["y"].as_f64().unwrap(), 2.5, "root y at the Arm's tip");
    // A cycle: the Arm chained to a bone of its own chain.
    let hand =
        ok(&h, "anim.bone.create", json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 1, "y": 3}}))["boneId"]
            .clone();
    let e = dry_equals_run(&h, "anim.bone.parent.set", json!({"boneId": ARM, "parentBoneId": hand})).unwrap_err();
    assert_eq!(e.code, "anim.hierarchyCycle", "{e:?}");
}

#[test]
fn deleted_bones_hand_their_chains_up_or_take_them_along() {
    let h = fixture();
    let hand = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 1.5, "y": 2.5}, "name": "Hand"}),
    )["boneId"]
        .clone();
    ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": hand, "tip": {"x": 1.5, "y": 3.5}, "name": "Finger"}),
    );
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    let dir = rest_direction(&sk, "Hand");
    let before = steps(&h);
    let r = dry_equals_run(&h, "anim.bone.delete", json!({"boneIds": [ARM]})).unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    assert_eq!(r["removed"].as_array().unwrap().len(), 1, "{r}");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    let names: Vec<&str> = sk["bones"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Hand", "Finger"], "{names:?}");
    assert_eq!(bone(&sk, "Hand")["parentBoneId"], Value::Null, "the Hand is a root bone now");
    close(rest_direction(&sk, "Hand"), dir, "its direction kept");
    // `children: delete` takes the chain along.
    let r = ok(&h, "anim.bone.delete", json!({"boneIds": [hand], "children": "delete"}));
    assert_eq!(r["removed"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}))["bones"], json!([]));
    assert_eq!(err(&h, "anim.bone.delete", json!({"boneIds": [RIG]})).code, "anim.notFound");
}

/// 05 line 974: "cyclic-coordinate-descent IK over the bones from the dragged bone up to its chain root, at most 20
/// iterations, processing bones from the dragged bone toward the root, stopping when the tip is within 0.001 field of
/// the target; lengths unchanged". Computed here from that sentence: the tip from the root position, each bone's local
/// rotation (added up along the chain) and its length (05 §13.2).
fn ccd(root: (f64, f64), mut rot: Vec<f64>, len: &[f64], target: (f64, f64)) -> (Vec<f64>, f64) {
    let fk = |rot: &[f64]| {
        let (mut x, mut y, mut d) = (root.0, root.1, 0.0_f64);
        let mut roots = Vec::new();
        for (r, l) in rot.iter().zip(len) {
            roots.push((x, y));
            d += r;
            x += l * d.to_radians().cos();
            y += l * d.to_radians().sin();
        }
        ((x, y), roots)
    };
    let dist = |rot: &[f64]| {
        let ((x, y), _) = fk(rot);
        (x - target.0).hypot(y - target.1)
    };
    'outer: for _ in 0..20 {
        for j in (0..rot.len()).rev() {
            if dist(&rot) <= 0.001 {
                break 'outer;
            }
            let ((tx, ty), roots) = fk(&rot);
            let (px, py) = roots[j];
            rot[j] += ((target.1 - py).atan2(target.0 - px) - (ty - py).atan2(tx - px)).to_degrees();
        }
    }
    let e = dist(&rot);
    (rot, e)
}

fn wrapped(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

#[test]
fn inverse_natural_movement_is_the_ccd_of_05() {
    let h = fixture();
    // The Arm: root (0, 1), rotation 0 at frame 1, length 1.5; the Hand chained, rotation 0 by its key below, 1.
    let hand = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 2.5, "y": 1}, "name": "Hand"}),
    )["boneId"]
        .clone();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": hand, "rotation": 0, "length": 1}]}));
    let target = (1.2, 2.3);
    let (want, want_err) = ccd((0.0, 1.0), vec![0.0, 0.0], &[1.5, 1.0], target);
    let before = steps(&h);
    let r = dry_equals_run(
        &h,
        "anim.bone.reach.apply",
        json!({"boneId": hand, "frame": 1, "mode": "ik", "target": {"x": target.0, "y": target.1}}),
    )
    .unwrap();
    assert_eq!(steps(&h), before + 1, "one step");
    assert_eq!(r["reached"], want_err <= 0.001, "{r}");
    close(r["error"].as_f64().unwrap(), want_err, "the final distance");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    assert!(wrapped(bone(&sk, "Arm")["current"]["rotation"].as_f64().unwrap(), want[0]) < 1e-6, "the Arm: {sk}");
    assert!(wrapped(bone(&sk, "Hand")["current"]["rotation"].as_f64().unwrap(), want[1]) < 1e-6, "the Hand: {sk}");
    close(bone(&sk, "Hand")["current"]["length"].as_f64().unwrap(), 1.0, "lengths unchanged");
    // Out of reach: the chain points at it, not reached, the distance reported.
    let r =
        ok(&h, "anim.bone.reach.apply", json!({"boneId": hand, "frame": 1, "mode": "ik", "target": {"x": 10, "y": 1}}));
    assert_eq!(r["reached"], false, "{r}");
    close(r["error"].as_f64().unwrap(), 10.0 - 2.5, "the distance left");
    // `ik` needs its target.
    let e = dry_equals_run(&h, "anim.bone.reach.apply", json!({"boneId": hand, "frame": 1, "mode": "ik"})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/target")));
}

/// 05 line 975: "a rotation change Δ of the dragged bone adds −Δ · 0.5ᵏ to the local rotation of each descendant at
/// depth k (k = 1 for direct children), so the chain lags behind; keys `rotation` of all changed bones".
#[test]
fn forward_natural_movement_lags_the_chain_by_halves() {
    let h = fixture();
    let hand = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 2.5, "y": 1}, "name": "Hand"}),
    )["boneId"]
        .clone();
    let finger = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": hand, "tip": {"x": 3.5, "y": 1}, "name": "Finger"}),
    )["boneId"]
        .clone();
    ok(
        &h,
        "anim.bone.pose.set",
        json!({"frame": 1, "bones": [{"boneId": hand, "rotation": 10}, {"boneId": finger, "rotation": 5}]}),
    );
    let d = 20.0;
    let r = dry_equals_run(
        &h,
        "anim.bone.reach.apply",
        json!({"boneId": ARM, "frame": 1, "mode": "fk", "rotationDelta": d}),
    )
    .unwrap();
    assert_eq!(r["keyed"].as_array().unwrap().len(), 3, "{r}");
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 1}));
    close(bone(&sk, "Arm")["current"]["rotation"].as_f64().unwrap(), 0.0 + d, "the dragged bone turns by Δ");
    close(bone(&sk, "Hand")["current"]["rotation"].as_f64().unwrap(), 10.0 - d * 0.5, "depth 1: −Δ/2");
    close(bone(&sk, "Finger")["current"]["rotation"].as_f64().unwrap(), 5.0 - d * 0.25, "depth 2: −Δ/4");
    let e = dry_equals_run(&h, "anim.bone.reach.apply", json!({"boneId": ARM, "frame": 1, "mode": "fk"})).unwrap_err();
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/rotationDelta")));
}

/// The Rig's world matrix at a frame (row-major, 05 §2.1), applied to a skeleton-space point.
fn rig_world(h: &ExecutorHandle, frame: u32, p: [f64; 2]) -> [f64; 2] {
    let r = ok(h, "anim.evaluate", json!({"nodeIds": [RIG], "frames": [frame]}));
    let m: Vec<f64> =
        r["frames"][0]["nodes"][0]["world"]["matrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    [m[0] * p[0] + m[1] * p[1] + m[3], m[4] * p[0] + m[5] * p[1] + m[7]]
}

fn deformed(h: &ExecutorHandle, frame: u32, p: [f64; 2]) -> Value {
    let r = ok(
        h,
        "anim.skeleton.deform.get",
        json!({"skeletonId": RIG, "frame": frame, "points": [{"x": p[0], "y": p[1]}]}),
    );
    r["points"][0].clone()
}

/// Step 3 (05 §13.3, design note 11 §4): `anim.skeleton.deform.get` deforms rest-space points by the frame's pose and
/// answers their weights. The Arm rests at (0, 1) pointing up (90°) with length 1.5, and its rotation is keyed 0 at
/// frame 1: "D_i = B_i,current · S(L_current ÷ L_rest, 1) · B_i,rest⁻¹" turns its points −90° about its root, then "the
/// skeleton's world transform applies". (The fixture's Arm has an elliptical zone with a region; the test sets the zone
/// it reads.)
#[test]
fn deform_get_carries_points_by_the_pose_and_answers_their_weights() {
    let h = fixture();
    let arm = get(&h, ARM)["id"].clone();
    ok(&h, "anim.bone.influence.set", json!({"boneId": ARM, "type": "infinite"}));
    // The point 0.75 along the Arm and 0.25 to its left: (−0.25, 1.75) at rest. At frame 1 the Arm points along +X from
    // (0, 1): 0.75 along +X and 0.25 to the left of +X, (0.75, 1.25).
    let p = deformed(&h, 1, [-0.25, 1.75]);
    let want = rig_world(&h, 1, [0.75, 1.25]);
    close(p["x"].as_f64().unwrap(), want[0], "x");
    close(p["y"].as_f64().unwrap(), want[1], "y");
    // One bone of infinite influence: weight 1 ("Weights are normalised to sum 1").
    assert_eq!(p["weights"], json!([{"boneId": arm, "w": 1.0}]));
    // "Deformation can be disabled per skeleton": the point moves rigidly with the skeleton, its weight unchanged.
    ok(&h, "anim.skeleton.set", json!({"skeletonId": RIG, "deformationEnabled": false}));
    let p = deformed(&h, 1, [-0.25, 1.75]);
    let want = rig_world(&h, 1, [-0.25, 1.75]);
    close(p["x"].as_f64().unwrap(), want[0], "rigid x");
    close(p["y"].as_f64().unwrap(), want[1], "rigid y");
    assert_eq!(p["weights"], json!([{"boneId": arm, "w": 1.0}]));
    ok(&h, "anim.skeleton.set", json!({"skeletonId": RIG, "deformationEnabled": true}));
    // An elliptical zone that does not reach the point: "A point with total weight 0 is not deformed".
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": ARM, "type": "elliptical", "lengthRadius": 0.2, "widthRadius": 0.1, "regionPath": []}),
    );
    let p = deformed(&h, 1, [-0.25, 1.75]);
    let want = rig_world(&h, 1, [-0.25, 1.75]);
    close(p["x"].as_f64().unwrap(), want[0], "unreached x");
    assert_eq!(p["weights"], json!([]), "no bone reaches it");
    // The midpoint (0, 1.75) is inside: q = 0, its weight 1 after normalising, and it is carried to (0.75, 1).
    let p = deformed(&h, 1, [0.0, 1.75]);
    let want = rig_world(&h, 1, [0.75, 1.0]);
    close(p["x"].as_f64().unwrap(), want[0], "midpoint x");
    close(p["y"].as_f64().unwrap(), want[1], "midpoint y");
    assert_eq!(p["weights"], json!([{"boneId": arm, "w": 1.0}]));
}

#[test]
fn deform_get_answers_not_found_for_what_is_not_a_skeleton() {
    let h = fixture();
    let e = err(&h, "anim.skeleton.deform.get", json!({"skeletonId": BOB, "points": []}));
    assert_eq!(e.code, "anim.notFound", "{e:?}");
    let e =
        err(&h, "anim.skeleton.deform.get", json!({"skeletonId": "scene:\"Intro\"/element:\"Nobody\"", "points": []}));
    assert_eq!(e.code, "anim.notFound", "{e:?}");
    assert_eq!(ok(&h, "anim.skeleton.deform.get", json!({"skeletonId": RIG, "points": []}))["points"], json!([]));
}

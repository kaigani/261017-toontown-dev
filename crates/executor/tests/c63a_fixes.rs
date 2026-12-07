//! M6 C6.3a fix round (builder): rulings F-116 items 2 to 5. Every expected value is the one the test set or computed
//! from 05's sentence, quoted beside it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const RIG: &str = "scene:\"Intro\"/element:\"Rig\"";
const ARM: &str = "scene:\"Intro\"/element:\"Arm\"";

/// The fixture's Arm (a root bone) at known rest values, and a Hand chained to it: the Hand's id.
fn arm_and_hand(h: &ExecutorHandle) -> String {
    ok(h, "anim.bone.rest.set", json!({"boneId": ARM, "x": 0.5, "y": -0.25, "rotation": 15, "length": 1.5}));
    ok(h, "anim.bone.create", json!({"skeletonId": RIG, "parentBoneId": ARM, "tip": {"x": 3, "y": 1}, "name": "Hand"}))
        ["boneId"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A channel's keys as (frame, value).
fn keys(h: &ExecutorHandle, node: &str, channel: &str) -> Vec<(f64, f64)> {
    let r = run(h, "anim.function.get", json!({"nodeId": node, "channel": channel}));
    let Some(v) = r.result else { return Vec::new() };
    v["keys"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|k| (k["frame"].as_f64().unwrap(), k["value"].as_f64().unwrap()))
        .collect()
}

/// F-116 item 2 (05 line 933: a chained bone's "position channels are not used (`anim.boneChained` if set)"): every
/// key writer refuses a key on a chained bone's `bone.x` or `bone.y`, and the function editor does not list them (05
/// line 829: "bones → position X, position Y (root bones), rotation, length").
#[test]
fn no_writer_keys_a_chained_bones_position() {
    let h = fixture();
    let hand = arm_and_hand(&h);
    for (id, params) in [
        ("anim.function.key.add", json!({"nodeId": hand, "channel": "bone.x", "frame": 3, "value": 1})),
        ("anim.key.add", json!({"nodeIds": [hand], "frame": 3, "channels": ["bone.x"]})),
        (
            "anim.function.set",
            json!({"nodeId": hand, "channel": "bone.x", "curveType": "interpolation",
                   "keys": [{"frame": 1, "value": 0, "preset": "linear"}]}),
        ),
    ] {
        let e = err(&h, id, params.clone());
        assert_eq!(e.code, "anim.boneChained", "{id} {params}: {e:?}");
    }
    assert!(keys(&h, &hand, "bone.x").is_empty() && keys(&h, &hand, "bone.y").is_empty());
    // A root bone's position key, kept (and ignored) when the bone is chained (SI-248's interim): editing it is refused.
    let tail = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "root": {"x": 4, "y": 0}, "tip": {"x": 5, "y": 0}, "name": "Tail"}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "anim.function.key.add", json!({"nodeId": tail, "channel": "bone.y", "frame": 3, "value": 0.5}));
    ok(&h, "anim.bone.parent.set", json!({"boneId": tail, "parentBoneId": hand}));
    assert_eq!(keys(&h, &tail, "bone.y"), [(3.0, 0.5)], "kept when chained");
    let e = err(&h, "anim.function.key.set", json!({"nodeId": tail, "channel": "bone.y", "frame": 3, "value": 1}));
    assert_eq!(e.code, "anim.boneChained", "{e:?}");
    let listed = |node: &str| -> Vec<String> {
        ok(&h, "anim.function.list", json!({"nodeId": node}))["channels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["channel"].as_str().unwrap().to_owned())
            .collect()
    };
    let hand_listed = listed(&hand);
    assert!(!hand_listed.iter().any(|c| c == "bone.x" || c == "bone.y"), "{hand_listed:?}");
    let arm_listed = listed(ARM);
    assert!(arm_listed.iter().any(|c| c == "bone.x") && arm_listed.iter().any(|c| c == "bone.y"), "{arm_listed:?}");
    // A root bone's position still takes keys.
    ok(&h, "anim.function.key.add", json!({"nodeId": ARM, "channel": "bone.x", "frame": 3, "value": 1}));
}

/// F-116 item 3 (05 line 736: Add keyframe "storing the current evaluated values (… for bones position, rotation and
/// length)"; 05 line 936: "A channel with no keys uses the rest value"): `anim.key.add` on a root bone keys its four
/// channels with the rest values where it has no keys, on a chained bone its rotation and length; `remove`, `list` and
/// `move` act on a bone's keys.
#[test]
fn add_keyframe_keys_a_bones_pose_with_its_evaluated_values() {
    let h = fixture();
    let hand = arm_and_hand(&h);
    ok(&h, "anim.function.key.set", json!({"nodeId": ARM, "channel": "rotation", "frame": 1, "value": 40}));
    let r = ok(&h, "anim.key.add", json!({"nodeIds": [ARM, hand], "frame": 6}));
    let chans = |i: usize| {
        r["keys"][i]["channels"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(chans(0), ["bone.x", "bone.y", "rotation", "bone.length"], "{r}");
    assert_eq!(chans(1), ["rotation", "bone.length"], "{r}");
    let at6 = |node: &str, ch: &str| keys(&h, node, ch).into_iter().find(|k| k.0 == 6.0).map(|k| k.1);
    assert_eq!(at6(ARM, "bone.x"), Some(0.5), "the rest x");
    assert_eq!(at6(ARM, "bone.y"), Some(-0.25), "the rest y");
    assert_eq!(at6(ARM, "rotation"), Some(40.0), "the keyed rotation held after its only key");
    assert_eq!(at6(ARM, "bone.length"), Some(1.5), "the rest length");
    assert!(at6(&hand, "bone.length").is_some_and(|l| l > 0.01));
    assert!(at6(&hand, "bone.x").is_none(), "a chained bone's position is not keyed");
    // list, move and remove on a bone.
    let listed = ok(&h, "anim.key.list", json!({"nodeId": ARM}));
    assert!(listed.to_string().contains("bone.length"), "{listed}");
    ok(&h, "anim.key.move", json!({"nodeId": ARM, "fromFrame": 6, "toFrame": 8}));
    assert_eq!(keys(&h, ARM, "bone.length").iter().map(|k| k.0).collect::<Vec<_>>(), [8.0]);
    ok(&h, "anim.key.remove", json!({"nodeIds": [ARM], "frame": 8}));
    assert!(keys(&h, ARM, "bone.length").is_empty());
}

/// F-116 item 4 (05 line 989: "Length | distance > 0.01"): no writer stores a bone length of 0.01 or less, a new key
/// or an edit of an existing one.
#[test]
fn no_writer_stores_a_bone_length_of_a_hundredth_or_less() {
    let h = fixture();
    for v in [0.0, -1.0, 0.01] {
        let e =
            err(&h, "anim.function.key.add", json!({"nodeId": ARM, "channel": "bone.length", "frame": 3, "value": v}));
        assert_eq!(e.code, "anim.valueOutOfRange", "{v}: {e:?}");
    }
    ok(&h, "anim.function.key.add", json!({"nodeId": ARM, "channel": "bone.length", "frame": 3, "value": 2}));
    let e = err(&h, "anim.function.key.set", json!({"nodeId": ARM, "channel": "bone.length", "frame": 3, "value": -1}));
    assert_eq!(e.code, "anim.valueOutOfRange", "{e:?}");
    let e = err(
        &h,
        "anim.function.set",
        json!({"nodeId": ARM, "channel": "bone.length", "curveType": "interpolation",
               "keys": [{"frame": 1, "value": 1, "preset": "linear"}, {"frame": 5, "value": 0, "preset": "linear"}]}),
    );
    assert_eq!(e.code, "anim.valueOutOfRange", "{e:?}");
    assert_eq!(keys(&h, ARM, "bone.length"), [(3.0, 2.0)], "nothing stored by the refusals");
}

/// F-116 item 5 (05 line 975: forward natural movement "keys `rotation` of all changed bones"): a rotation change of 0
/// keys nothing.
#[test]
fn forward_natural_movement_with_no_change_keys_nothing() {
    let h = fixture();
    let hand = arm_and_hand(&h);
    let before: Vec<Value> = [ARM, hand.as_str()].iter().map(|b| json!(keys(&h, b, "rotation"))).collect();
    let r = run(&h, "anim.bone.reach.apply", json!({"boneId": ARM, "frame": 4, "mode": "fk", "rotationDelta": 0}));
    assert!(r.error.is_none(), "{:?}", r.error);
    let after: Vec<Value> = [ARM, hand.as_str()].iter().map(|b| json!(keys(&h, b, "rotation"))).collect();
    assert_eq!(before, after, "no bone keyed");
}

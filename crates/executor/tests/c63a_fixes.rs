//! M6 C6.3a fix round (builder): rulings F-116 items 2 to 5. Every expected value is the one the test set or computed
//! from 05's sentence, quoted beside it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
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

/// The skin payload of skin element `el`, decoded (after its preparation job, when one runs: `canvas.pending`).
fn payload(h: &ExecutorHandle, el: &str) -> tt_render::skin::SkinPayload {
    let e = h.canvas_skin("cameraView", el, "0000000000000000", 0).unwrap_err();
    let st = e.details["stamp"].as_str().unwrap().to_owned();
    let bytes = match h.canvas_skin("cameraView", el, &st, 0) {
        Ok(b) => b,
        Err(err) => {
            assert_eq!(err.code, "canvas.pending", "{err:?}");
            let r =
                h.jobs().wait(err.details["jobId"].as_str().unwrap(), std::time::Duration::from_secs(110)).unwrap().0;
            assert_eq!(r.state, tt_executor::JobState::Succeeded, "{r:?}");
            h.canvas_skin("cameraView", el, &st, 0).unwrap()
        }
    };
    tt_render::skin::decode_skin(&bytes).unwrap()
}

/// F-118 item 2: `anim.skeleton.skin.add` of an element in another skeleton's skin moves it there; one undo step
/// restores both skeletons.
#[test]
fn a_skin_element_added_to_another_skeleton_moves_and_one_undo_restores_both() {
    let h = fixture();
    let bob = get(&h, "scene:\"Intro\"/element:\"Bob\"")["id"].as_str().unwrap().to_owned();
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId": RIG, "elementIds": [bob]}));
    let other = ok(&h, "anim.skeleton.create", json!({"name": "Other"}))["skeletonId"].as_str().unwrap().to_owned();
    let skins = |h: &ExecutorHandle, sk: &str| ok(h, "anim.skeleton.get", json!({"skeletonId": sk}))["skinIds"].clone();
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId": other, "elementIds": [bob]}));
    assert_eq!(skins(&h, &other), json!([bob]), "moved into the other skeleton's skin");
    assert_eq!(skins(&h, RIG), json!([]), "out of the Rig's");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(skins(&h, RIG), json!([bob]), "one undo: back in the Rig's skin");
    assert_eq!(skins(&h, &other), json!([]), "and out of the other's");
}

/// F-118 item 2: `edit.delete` of a root bone does what `anim.bone.delete` does (its child becomes a root bone, its root
/// where it was: the deleted bone's rest tip, its direction kept, 05 §13.2's rest frame).
#[test]
fn edit_delete_of_a_root_bone_is_anim_bone_delete() {
    let rest = |h: &ExecutorHandle| -> Value {
        let sk = ok(h, "anim.skeleton.get", json!({"skeletonId": RIG}));
        let b = sk["bones"].as_array().unwrap().iter().find(|b| b["name"] == "Hand").unwrap().clone();
        json!({"parent": b["parentBoneId"], "rest": b["rest"]})
    };
    let a = fixture();
    arm_and_hand(&a);
    ok(&a, "anim.bone.delete", json!({"boneIds": [ARM]}));
    let b = fixture();
    arm_and_hand(&b);
    let arm = get(&b, ARM)["id"].as_str().unwrap().to_owned();
    ok(&b, "edit.delete", json!({"context": "timeline", "objectIds": [arm]}));
    assert_eq!(rest(&a), rest(&b), "edit.delete is anim.bone.delete");
    let r = rest(&b);
    assert_eq!(r["parent"], Value::Null, "a root bone now");
    // The Arm's rest tip: (0.5, -0.25) + 1.5 (cos 15°, sin 15°).
    let (x, y) = (0.5 + 1.5 * 15f64.to_radians().cos(), -0.25 + 1.5 * 15f64.to_radians().sin());
    assert!(
        (r["rest"]["x"].as_f64().unwrap() - x).abs() < 1e-9 && (r["rest"]["y"].as_f64().unwrap() - y).abs() < 1e-9,
        "{r}"
    );
}

/// F-118 item 3 (05 lines 956-957: "samples per Bézier segment by the skeleton's vector quality: low 4, medium 8
/// (default), high 16, highest 32"): the payload of a skinned square (four segments) holds its 4 × n samples as fill
/// vertices. The fill is also cut by the skin's fill grid (F-138 item 1, design note 12 §13: lines at the multiples of
/// the bounds' side over the grid divisions, 2 n here), which adds vertices where a side crosses a grid line. The square
/// is placed off the grid, (−97, −97) to (103, 103), so its samples and the crossings differ: the fill's vertices on the
/// square's sides away from the grid lines are exactly the 4 × n samples.
#[test]
fn the_vector_quality_sets_the_samples_per_segment_in_the_payload() {
    for (quality, n) in [("low", 4usize), ("medium", 8), ("high", 16), ("highest", 32)] {
        let h = fixture();
        clear(&h);
        let (c, _) = solids(&h, 1)[0].clone();
        let sq =
            ok(&h, "element.create", json!({ "type": "drawing", "name": "Square", "sceneId": INTRO }))["elementIds"][0]
                .as_str()
                .unwrap()
                .to_owned();
        let (lo, hi) = (-97.0, 103.0);
        ok(
            &h,
            "draw.rectangle.add",
            json!({ "elementId": sq, "frame": 1, "from": {"x": lo, "y": lo}, "to": {"x": hi, "y": hi}, "layer": "new" }),
        );
        let d = drawing_at(&h, &sq, 1);
        ok(&h, "colour.paint.apply", json!({ "drawingId": d, "points": [{"x": 3, "y": 3}], "colourId": c }));
        let name = get(&h, &d)["name"].as_str().unwrap().to_owned();
        ok(
            &h,
            "xsheet.exposures.set",
            json!({ "columns": [{ "elementId": sq, "from": 1, "to": 48, "exposures": [{ "drawing": name, "from": 1, "to": 48 }] }] }),
        );
        let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}))["skeletonId"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(&h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": -1, "y": 0}, "tip": {"x": 1, "y": 0}}));
        ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "vectorQuality": quality}));
        let p = payload(&h, &sq);
        let fill: Vec<[f64; 2]> = p
            .records
            .iter()
            .filter_map(|r| match r {
                tt_render::canvas::Record::Solid { vertices, .. }
                | tt_render::canvas::Record::Gradient { vertices, .. }
                    if vertices.iter().all(|v| v.flags & tt_render::canvas::VERTEX_STROKE == 0) =>
                {
                    Some(vertices.iter().map(|v| [f64::from(v.x), f64::from(v.y)]).collect::<Vec<_>>())
                }
                _ => None,
            })
            .flatten()
            .collect();
        let cell = (hi - lo) / (2 * n) as f64;
        let on_grid = |v: f64| ((v / cell) - (v / cell).round()).abs() < 1e-4;
        let side = |v: f64| (v - lo).abs() < 1e-3 || (v - hi).abs() < 1e-3;
        // The fill's distinct vertices on a side, away from the grid lines crossing it.
        let mut found: Vec<[f64; 2]> = Vec::new();
        for q in &fill {
            let along = if side(q[0]) {
                Some(q[1])
            } else if side(q[1]) {
                Some(q[0])
            } else {
                None
            };
            if along.is_some_and(|a| !on_grid(a)) && !found.iter().any(|f| (f[0] - q[0]).hypot(f[1] - q[1]) < 1e-3) {
                found.push(*q);
            }
        }
        // The samples: each side from corner to corner at t = k / n (corners included).
        let corners = [[lo, lo], [hi, lo], [hi, hi], [lo, hi]];
        let mut samples: Vec<[f64; 2]> = Vec::new();
        for (i, a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % 4];
            for k in 0..n {
                let t = k as f64 / n as f64;
                samples.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
        assert_eq!(samples.len(), 4 * n);
        for s_ in &samples {
            assert!(
                found.iter().any(|f| (f[0] - s_[0]).hypot(f[1] - s_[1]) < 1e-3),
                "{quality}: the sample {s_:?} is a fill vertex"
            );
        }
        assert_eq!(found.len(), 4 * n, "{quality}: 4 segments of {n} samples, and no other vertex off the grid lines");
        assert!(
            fill.iter().all(|q| q[0] >= lo - 1e-3 && q[0] <= hi + 1e-3 && q[1] >= lo - 1e-3 && q[1] <= hi + 1e-3),
            "{quality}: every fill vertex in the square"
        );
    }
}

/// F-118 item 3: a skin element showing drawing 1 on frames 1-5 and drawing 2 on frames 6-10 is deformed from the drawing
/// it shows at the frame. A vertical line at x = −0.5 field in drawing 1 and x = +0.5 field in drawing 2; the bone moved
/// 0.5 field along X (its weight 1): at frame 3 the line is drawn at x = 0 (pixel 240), at frame 8 at x = 1 (pixel 280)
/// (40 pixels a field, the origin at pixel 240, as `c63a_skin_render`).
#[test]
fn the_deformation_uses_the_drawing_exposed_at_the_frame() {
    let h = fixture();
    clear(&h);
    let el = ok(&h, "element.create", json!({"type": "drawing", "name": "Two", "sceneId": INTRO}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    for (name, from, to, x) in [("1", 1, 5, -50.0), ("2", 6, 10, 50.0)] {
        ok(&h, "element.drawing.create", json!({"elementId": el, "name": name, "exposeFrom": from, "exposeTo": to}));
        let line = json!([{"x": x, "y": -60}, {"x": x, "y": 60}]);
        ok(
            &h,
            "draw.stroke.add",
            json!({"elementId": el, "frame": from, "kind": "pencil", "points": line, "thickness": 12}),
        );
    }
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [el]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let bone = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": sk, "root": {"x": -1, "y": 0}, "tip": {"x": 1, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "anim.bone.influence.set", json!({"boneId": bone, "type": "infinite"}));
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "x": -0.5}]}));
    let paper = [255u8, 255, 255, 255];
    let at = |f: u32| render(&h, json!({"frame": f, "scale": 0.25}));
    let f3 = at(3);
    assert_ne!(f3.at(240, 135), paper, "frame 3: drawing 1's line moved to x = 0");
    assert_eq!(f3.at(280, 135), paper, "frame 3: nothing at x = 1");
    let f8 = at(8);
    assert_ne!(f8.at(280, 135), paper, "frame 8: drawing 2's line moved to x = 1");
    assert_eq!(f8.at(240, 135), paper, "frame 8: nothing at x = 0");
}

/// F-118 item 3 (05 line 936: "Copy rest pose to current frame keys every bone's channels with its rest values"; 05
/// line 933: a chained bone's position channels are not used): a root bone gets its four channels keyed with its rest
/// values, a chained bone its rotation and length only.
#[test]
fn copy_rest_pose_keys_a_chained_bone_without_its_position() {
    let h = fixture();
    let hand = arm_and_hand(&h);
    ok(&h, "anim.skeleton.restPose.apply", json!({"skeletonId": RIG, "frame": 2}));
    let at2 = |node: &str, ch: &str| keys(&h, node, ch).into_iter().find(|k| k.0 == 2.0).map(|k| k.1);
    assert_eq!(at2(ARM, "bone.x"), Some(0.5));
    assert_eq!(at2(ARM, "bone.y"), Some(-0.25));
    assert_eq!(at2(ARM, "rotation"), Some(15.0));
    assert_eq!(at2(ARM, "bone.length"), Some(1.5));
    assert!(at2(&hand, "rotation").is_some() && at2(&hand, "bone.length").is_some(), "the Hand's rotation and length");
    assert_eq!((at2(&hand, "bone.x"), at2(&hand, "bone.y")), (None, None), "no position key on a chained bone");
}

/// F-118 item 3 (05 line 974: the inverse tool "keys `rotation` of every changed bone"): a target the Hand reaches by
/// turning alone (on the circle of its length about its root, 30 degrees round) leaves the Arm unturned and unkeyed.
#[test]
fn the_inverse_tool_keys_no_bone_it_leaves_unturned() {
    let h = fixture();
    let hand = arm_and_hand(&h);
    // The pose at frame 4 before the gesture (the fixture keys the Arm's rotation), by 05 §13.2: the Hand's root at the
    // Arm's tip, its direction the Arm's plus its own local angle.
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG, "frame": 4}));
    let cur = |name: &str, k: &str| {
        sk["bones"].as_array().unwrap().iter().find(|b| b["name"] == name).unwrap()["current"][k].as_f64().unwrap()
    };
    let (ax, ay, aa, al) = (cur("Arm", "x"), cur("Arm", "y"), cur("Arm", "rotation"), cur("Arm", "length"));
    let root = (ax + al * aa.to_radians().cos(), ay + al * aa.to_radians().sin());
    let (len, dir) = (cur("Hand", "length"), (aa + cur("Hand", "rotation") + 30.0).to_radians());
    let target = json!({"x": root.0 + len * dir.cos(), "y": root.1 + len * dir.sin()});
    let r = ok(&h, "anim.bone.reach.apply", json!({"boneId": hand, "frame": 4, "mode": "ik", "target": target}));
    assert!(keys(&h, ARM, "rotation").iter().all(|k| k.0 != 4.0), "the Arm unkeyed at frame 4: {r}");
    assert!(keys(&h, &hand, "rotation").iter().any(|k| k.0 == 4.0), "the Hand keyed: {r}");
}

/// Ruling F-118 item 1 (05 §13.1): a bone copied and pasted alone (a root of the copy) joins the bone group of the
/// skeleton it was copied from, as a freestanding bone at its rest place (a chained source's rest made absolute, 05
/// §13.2: root at its parent's tip, direction the sum of the angles); the structure holds and one undo removes it.
#[test]
fn a_pasted_bone_joins_its_skeletons_bone_group_at_its_rest_place() {
    let h = fixture();
    let hand = arm_and_hand(&h);
    ok(&h, "edit.copy", json!({"context": "staging", "objectIds": [hand]}));
    let made = ok(&h, "edit.paste", json!({"context": "staging"}))["createdIds"][0].as_str().unwrap().to_owned();
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    let b = sk["bones"].as_array().unwrap().iter().find(|b| b["id"] == made).unwrap().clone();
    assert_eq!(b["parentBoneId"], Value::Null, "freestanding: {b}");
    // The Hand's rest frame: its root at the Arm's rest tip, its direction the direction to its rest tip (3, 1).
    let a = 15f64.to_radians();
    let root = (0.5 + 1.5 * a.cos(), -0.25 + 1.5 * a.sin());
    let dir = (1.0 - root.1).atan2(3.0 - root.0).to_degrees();
    let r = &b["rest"];
    assert!(
        (r["x"].as_f64().unwrap() - root.0).abs() < 1e-9 && (r["y"].as_f64().unwrap() - root.1).abs() < 1e-9,
        "{b}"
    );
    assert!((r["rotation"].as_f64().unwrap() - dir).abs() < 1e-9, "{b}");
    ok(&h, "edit.undo", json!({}));
    let sk = ok(&h, "anim.skeleton.get", json!({"skeletonId": RIG}));
    assert!(sk["bones"].as_array().unwrap().iter().all(|b| b["id"] != made), "one undo removes it");
}

/// The bones of the Rig by name: (id, parent bone, rest).
fn bones_of(h: &ExecutorHandle, skeleton: &str) -> Vec<Value> {
    ok(h, "anim.skeleton.get", json!({"skeletonId": skeleton}))["bones"].as_array().unwrap().clone()
}

/// Ruling F-121 item 1 (01 line 519: "Cut removes the selection and places it on the clipboard with all its
/// properties"): a cut chain (the Hand with a Finger under it, a key on the Finger) pasted with a bone of another
/// skeleton selected lands, freestanding, in that skeleton's bone group: the Hand at its rest place and direction in
/// skeleton space (05 §13.2: its root at the Arm's rest tip), the Finger still its child with its key and influence.
/// With nothing of a skeleton selected it returns to its source skeleton.
#[test]
fn a_cut_chain_is_pasted_into_the_selected_skeleton_or_back_into_its_own() {
    for into_other in [true, false] {
        let h = fixture();
        let hand = arm_and_hand(&h);
        let finger = ok(
            &h,
            "anim.bone.create",
            json!({"skeletonId": RIG, "parentBoneId": hand, "tip": {"x": 3.5, "y": 2}, "name": "Finger"}),
        )["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(&h, "anim.function.key.add", json!({"nodeId": finger, "channel": "rotation", "frame": 3, "value": 12}));
        ok(&h, "anim.bone.influence.set", json!({"boneId": finger, "type": "elliptical", "lengthRadius": 0.4}));
        let other = ok(&h, "anim.skeleton.create", json!({"name": "Other"}))["skeletonId"].as_str().unwrap().to_owned();
        let anchor =
            ok(&h, "anim.bone.create", json!({"skeletonId": other, "root": {"x": 0, "y": 0}, "tip": {"x": 1, "y": 0}}))
                ["boneId"]
                .as_str()
                .unwrap()
                .to_owned();
        ok(&h, "edit.cut", json!({"context": "staging", "objectIds": [hand]}));
        let selection = if into_other { json!([anchor]) } else { json!([]) };
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": selection}));
        ok(&h, "edit.selection.set", json!({"context": "timeline", "ids": []}));
        let made = ok(&h, "edit.paste", json!({"context": "staging"}))["createdIds"].as_array().unwrap().clone();
        assert_eq!(made.len(), 2, "the chain pasted whole");
        let home = if into_other { other.as_str() } else { RIG };
        let bones = bones_of(&h, home);
        let new_hand = bones.iter().find(|b| b["id"] == made[0]).unwrap_or_else(|| panic!("in {home}: {bones:?}"));
        let new_finger = bones.iter().find(|b| b["id"] == made[1]).unwrap();
        assert_eq!(new_hand["parentBoneId"], Value::Null, "freestanding");
        assert_eq!(new_finger["parentBoneId"], made[0], "the Finger still its child");
        let a = 15f64.to_radians();
        let (rx, ry) = (0.5 + 1.5 * a.cos(), -0.25 + 1.5 * a.sin());
        let r = &new_hand["rest"];
        assert!((r["x"].as_f64().unwrap() - rx).abs() < 1e-9 && (r["y"].as_f64().unwrap() - ry).abs() < 1e-9, "{r}");
        assert!((r["rotation"].as_f64().unwrap() - (1.0 - ry).atan2(3.0 - rx).to_degrees()).abs() < 1e-9, "{r}");
        let f = made[1].as_str().unwrap();
        assert_eq!(keys(&h, f, "rotation"), [(3.0, 12.0)], "the Finger's key carried");
        let infl = bones.iter().find(|b| b["id"] == made[1]).unwrap()["influence"].clone();
        assert_eq!(infl["type"], "elliptical", "{infl}");
    }
}

/// Ruling F-121 item 1: a copied chain pasted twice makes two chains; the undo of each paste removes exactly its chain.
#[test]
fn a_copied_chain_pasted_twice_makes_two_and_each_undo_removes_one() {
    let h = fixture();
    let hand = arm_and_hand(&h);
    ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "parentBoneId": hand, "tip": {"x": 3.5, "y": 2}, "name": "Finger"}),
    );
    ok(&h, "edit.copy", json!({"context": "staging", "objectIds": [hand]}));
    let count = |h: &ExecutorHandle| bones_of(h, RIG).len();
    let before = count(&h);
    let first = ok(&h, "edit.paste", json!({"context": "staging"}))["createdIds"].clone();
    let second = ok(&h, "edit.paste", json!({"context": "staging"}))["createdIds"].clone();
    assert_eq!(count(&h), before + 4, "two chains of two");
    ok(&h, "edit.undo", json!({}));
    let ids: Vec<Value> = bones_of(&h, RIG).iter().map(|b| b["id"].clone()).collect();
    assert!(second.as_array().unwrap().iter().all(|i| !ids.contains(i)), "the second chain gone");
    assert!(first.as_array().unwrap().iter().all(|i| ids.contains(i)), "the first kept");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(count(&h), before, "both gone");
}

/// A move: its command and its parameters from (the Hand, the Tail).
type Move = (&'static str, fn(&str, &str) -> Value);

/// A bone's rest and parent, read by name.
fn rest_of(h: &ExecutorHandle, skeleton: &str, name: &str) -> (Value, Value) {
    let b = bones_of(h, skeleton).into_iter().find(|b| b["name"] == name).unwrap_or_else(|| panic!("{name}"));
    (b["parentBoneId"].clone(), b["rest"].clone())
}

/// The fixture's rig with a Hand chained to the Arm and a freestanding Tail; their rests are unkeyed.
fn rig_with_tail(h: &ExecutorHandle) -> (String, String) {
    let hand = arm_and_hand(h);
    let tail = ok(
        h,
        "anim.bone.create",
        json!({"skeletonId": RIG, "root": {"x": -1, "y": -1}, "tip": {"x": -2, "y": -1.5}, "name": "Tail"}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    (hand, tail)
}

fn close_rest(a: &Value, b: &Value, what: &str) {
    for k in ["rotation", "length"] {
        let (x, y) = (a[k].as_f64().unwrap(), b[k].as_f64().unwrap());
        assert!((x - y).abs() < 1e-9, "{what}: {k} {x} against {y} ({a} / {b})");
    }
}

/// Ruling F-123: each generic move of a bone converts its rest as `anim.bone.parent.set` does (05 line 977: "its rest
/// rotation is converted to relative so its direction is kept"; unparented, "keeping its rest position and
/// direction"). Each move on a fresh rig against `anim.bone.parent.set` on another fresh rig.
#[test]
fn generic_moves_of_a_bone_convert_its_rest_as_bone_parent_set_does() {
    let reference = |child: &str, parent: Option<&str>| {
        let h = fixture();
        let (hand, tail) = rig_with_tail(&h);
        let id = |n: &str| if n == "Hand" { hand.clone() } else { tail.clone() };
        ok(&h, "anim.bone.parent.set", json!({"boneId": id(child), "parentBoneId": parent.map(id)}));
        rest_of(&h, RIG, child)
    };
    // Detach the chained Hand: a root bone at its rest place and direction.
    let want = reference("Hand", None);
    let detaches: [Move; 2] = [
        ("anim.hierarchy.detach", |hand, _| json!({"nodeIds": [hand]})),
        ("element.parent.remove", |hand, _| json!({"elementIds": [hand]})),
    ];
    for (cmd, params) in detaches {
        let h = fixture();
        let (hand, tail) = rig_with_tail(&h);
        ok(&h, cmd, params(&hand, &tail));
        let got = rest_of(&h, RIG, "Hand");
        assert_eq!(got.0, Value::Null, "{cmd}: a root bone");
        close_rest(&got.1, &want.1, cmd);
        for k in ["x", "y"] {
            assert!((got.1[k].as_f64().unwrap() - want.1[k].as_f64().unwrap()).abs() < 1e-9, "{cmd}: {k}");
        }
    }
    // Attach the Tail under the Hand: chained, its direction kept.
    let want = reference("Tail", Some("Hand"));
    let attaches: [Move; 2] = [
        ("anim.hierarchy.attach", |hand, tail| json!({"childIds": [tail], "parentId": hand})),
        ("element.parent.set", |hand, tail| json!({"elementIds": [tail], "parentId": hand})),
    ];
    for (cmd, params) in attaches {
        let h = fixture();
        let (hand, tail) = rig_with_tail(&h);
        ok(&h, cmd, params(&hand, &tail));
        let got = rest_of(&h, RIG, "Tail");
        assert_eq!(got.0, json!(hand), "{cmd}: chained to the Hand");
        close_rest(&got.1, &want.1, cmd);
    }
}

/// Ruling F-123 across skeletons: the Tail attached under a bone of another skeleton placed elsewhere (its skeleton
/// moved by 2 fields and turned 90 degrees) keeps its direction and length in the scene at rest, and its root snaps to
/// the new parent's tip (05 line 977: "its root snaps to the target's tip").
#[test]
fn a_bone_moved_into_another_skeleton_keeps_its_place_in_the_scene() {
    let h = fixture();
    let (_, tail) = rig_with_tail(&h);
    let other = ok(&h, "anim.skeleton.create", json!({"name": "Other"}))["skeletonId"].as_str().unwrap().to_owned();
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds": [other], "target": "static", "position": {"x": 2, "y": 1}, "rotation": 90}),
    );
    let anchor = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": other, "root": {"x": 0, "y": 0}, "tip": {"x": 1, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    let world = |h: &ExecutorHandle, sk: &str| {
        let b = ok(h, "anim.skeleton.get", json!({"skeletonId": sk, "frame": 1}))["bones"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["name"] == "Tail")
            .unwrap()
            .clone();
        let c = &b["current"];
        [
            c["rootWorld"]["x"].as_f64().unwrap(),
            c["rootWorld"]["y"].as_f64().unwrap(),
            c["tipWorld"]["x"].as_f64().unwrap(),
            c["tipWorld"]["y"].as_f64().unwrap(),
        ]
    };
    let before = world(&h, RIG);
    ok(&h, "app.context.set", json!({"frame": 1}));
    ok(&h, "anim.hierarchy.attach", json!({"childIds": [tail], "parentId": anchor}));
    let after = world(&h, &other);
    let vec = |w: [f64; 4]| (w[2] - w[0], w[3] - w[1]);
    let (b, a) = (vec(before), vec(after));
    assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9, "direction and length kept: {b:?} -> {a:?}");
    // The anchor's tip in world space: the Other skeleton at (2, 1) turned 90 degrees maps (1, 0) to (2, 2).
    assert!((after[0] - 2.0).abs() < 1e-9 && (after[1] - 2.0).abs() < 1e-9, "the root at the anchor's tip: {after:?}");
}

//! M6 C6.3a step 3 (builder), design note 11 §4.3: renders deform skin elements (05 §13.3). A painted square of half-side
//! 100 du (±1 field) at the origin, skinned to one bone from (−1, 0) to (1, 0), rendered at scale 0.25 (40 pixels a
//! field, the origin at pixel (240, 135), as `c33_render` measures). Each expected pixel is computed from 05 §13.3's
//! step 1, D = B_current · S(L_current ÷ L_rest, 1) · B_rest⁻¹, with one bone of weight 1.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::json;
use tt_executor::ExecutorHandle;

const PAPER: [u8; 4] = [255, 255, 255, 255];

/// The square in a new skeleton's skin with one bone, rest from (−1, 0) to (1, 0): (handle, skeleton, bone, colour).
fn skinned_square() -> (ExecutorHandle, String, String, String, [u8; 4]) {
    let h = fixture();
    clear(&h);
    let (c, rgba) = solids(&h, 1)[0].clone();
    let sq = square(&h, "Square", 100.0, &c);
    let made = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}));
    let sk = made["skeletonId"].as_str().unwrap().to_owned();
    let bone = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": sk, "root": {"x": -1, "y": 0}, "tip": {"x": 1, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(&h, "anim.bone.influence.set", json!({"boneId": bone, "type": "infinite"}));
    (h, sq, sk, bone, rgba)
}

fn frame1(h: &ExecutorHandle) -> Img {
    render(h, json!({ "frame": 1, "scale": 0.25 }))
}

/// 05 line 583: "Deformable | bool | on for skin-group members": a skin element is made deformable on joining.
#[test]
fn a_skin_element_is_deformable() {
    let (h, sq, ..) = skinned_square();
    let node = ok(&h, "anim.node.get", json!({"nodeId": sq}));
    assert_eq!(node["options"]["deformable"], true, "{node}");
}

/// At rest D is the identity: the square is where it was (pixels 200..280 × 95..175).
#[test]
fn at_rest_the_skin_is_undeformed() {
    let (h, _, _, _, rgba) = skinned_square();
    let img = frame1(&h);
    assert_eq!(img.at(240, 135), rgba);
    assert_eq!(img.at(205, 135), rgba);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(195, 135), PAPER);
    assert_eq!(img.at(285, 135), PAPER);
}

/// "the bone's own stretch acts along its length only": the bone's length 2 → 4 at frame 1 gives x′ = −1 + 2 (x + 1),
/// y′ = y. The square's x from −1..1 becomes −1..3 fields (pixels 200..360); its y stays ±1 field (pixels 95..175).
#[test]
fn a_stretched_bone_stretches_the_skin_along_its_length_only() {
    let (h, _, _, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    let img = frame1(&h);
    assert_eq!(img.at(205, 135), rgba, "the left edge stays");
    assert_eq!(img.at(195, 135), PAPER);
    assert_eq!(img.at(350, 135), rgba, "the right edge at x = 3 fields");
    assert_eq!(img.at(370, 135), PAPER);
    assert_eq!(img.at(300, 100), rgba, "the height is unchanged");
    assert_eq!(img.at(300, 90), PAPER);
    assert_eq!(img.at(300, 170), rgba);
    assert_eq!(img.at(300, 180), PAPER);
}

/// A root bone moved from (−1, 0) to (0, 0): D = T(1, 0), the square at x 0..2 fields (pixels 240..320).
#[test]
fn a_moved_bone_carries_the_skin() {
    let (h, _, _, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "x": 0}]}));
    let img = frame1(&h);
    assert_eq!(img.at(245, 135), rgba);
    assert_eq!(img.at(315, 135), rgba);
    assert_eq!(img.at(235, 135), PAPER);
    assert_eq!(img.at(325, 135), PAPER);
}

/// 05 §13.3 step 6: "Elements with deformable off inside the skin group are transformed rigidly with the skeleton.
/// Deformation can be disabled per skeleton." Either way the stretched bone leaves the square as it was.
#[test]
fn deformable_off_or_deformation_off_draws_the_skin_rigidly() {
    let (h, sq, sk, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    ok(&h, "element.properties.set", json!({"elementId": sq, "deformable": false}));
    let img = frame1(&h);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(300, 135), PAPER, "not stretched");
    ok(&h, "element.properties.set", json!({"elementId": sq, "deformable": true}));
    assert_eq!(frame1(&h).at(350, 135), rgba, "deformable again: stretched");
    ok(&h, "anim.skeleton.set", json!({"skeletonId": sk, "deformationEnabled": false}));
    let img = frame1(&h);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(300, 135), PAPER, "deformation off: not stretched");
}

/// Step 3: "A point with total weight 0 is not deformed": an elliptical zone far from the square leaves it in place.
#[test]
fn a_skin_no_bone_reaches_is_not_deformed() {
    let (h, _, _, bone, rgba) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 4}]}));
    ok(&h, "anim.bone.rest.set", json!({"boneId": bone, "x": 20, "y": 20}));
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": bone, "type": "elliptical", "lengthRadius": 0.5, "widthRadius": 0.2}),
    );
    let img = frame1(&h);
    assert_eq!(img.at(275, 135), rgba);
    assert_eq!(img.at(300, 135), PAPER);
}

/// A render of a deformed skin is deterministic (the raster determinism rule, 09).
#[test]
fn a_deformed_render_repeats_exactly() {
    let (h, _, _, bone, _) = skinned_square();
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": bone, "length": 3, "rotation": 30}]}));
    let a = frame1(&h);
    let b = frame1(&h);
    assert_eq!(a.png, b.png);
}

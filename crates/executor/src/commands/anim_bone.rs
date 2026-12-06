//! Bones and skeletons (05 §13; M6 C6.3a, design note 11): `anim.skeleton.create`, `anim.skeleton.get`,
//! `anim.bone.create`, `anim.bone.rest.set` and `anim.bone.pose.set` (design note 11 §3). A skeleton is an element of
//! type `skeleton` with two parameter rows, its bone group (`bones`) and its skin group (`skin`); bones are elements of
//! type `bone` under the bone group, a chain nested child under parent; all bone values are in skeleton space (05 §13.2).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_anim::hierarchy as h;
use tt_anim::num::tidy;
use tt_model::Id;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::element::{BoneRest, Element, ElementType, ParamSlot};
use tt_registry::{CommandError, codes, command};

use super::anim_common::{
    ChannelEdit, data_of, emit_changed, emit_static, eval_error, evaluator, key_frame, node_id, not_found, scene_frame,
};
use super::anim_function::put_key;
use super::common::Point;
use super::timing::{Budget, Changes, err, op};
use crate::cx::Cx;

// ----- shared -------------------------------------------------------------------------------------------------------

fn element<'d>(doc: &'d Document, id: &Id) -> Result<&'d Element, CommandError> {
    doc.element(id).ok_or_else(|| not_found("node", id.as_str()))
}

/// A skeleton reference.
fn skeleton_id(cx: &Cx, r: &str) -> Result<Id, CommandError> {
    let id = node_id(cx, r).map_err(|_| not_found("skeleton", r))?;
    if *element(cx.document()?, &id)?.element_type() != ElementType::Skeleton {
        return Err(not_found("skeleton", r));
    }
    Ok(id)
}

/// A bone reference.
fn bone_id(cx: &Cx, r: &str) -> Result<Id, CommandError> {
    let id = node_id(cx, r).map_err(|_| not_found("bone", r))?;
    if *element(cx.document()?, &id)?.element_type() != ElementType::Bone {
        return Err(not_found("bone", r));
    }
    Ok(id)
}

/// A node's parent in its scene's tree.
fn parent_of(doc: &Document, id: &Id) -> Option<Id> {
    let scene = doc.scene_of(id).and_then(|s| doc.scene(s))?;
    h::parents(scene.tree()).get(id).cloned().flatten()
}

/// A skeleton's bone group and skin group (its parameter rows with the slots `bones` and `skin`, 05 §13.1).
fn groups(doc: &Document, skeleton: &Id) -> Result<(Id, Id), CommandError> {
    let scene =
        doc.scene_of(skeleton).and_then(|s| doc.scene(s)).ok_or_else(|| not_found("skeleton", skeleton.as_str()))?;
    let node = h::find(scene.tree(), skeleton).ok_or_else(|| not_found("skeleton", skeleton.as_str()))?;
    let slot = |want: ParamSlot| {
        node.children
            .iter()
            .find(|c| doc.element(&c.id).is_some_and(|e| *e.slot() == Some(want)))
            .map(|c| c.id.clone())
            .ok_or_else(|| super::timing::internal("a skeleton without its parameter rows"))
    };
    Ok((slot(ParamSlot::Bones)?, slot(ParamSlot::Skin)?))
}

/// The parent bone of a bone (`None` for a root bone, whose parent is the bone group).
fn parent_bone(doc: &Document, bone: &Id) -> Option<Id> {
    parent_of(doc, bone).filter(|p| doc.element(p).is_some_and(|e| *e.element_type() == ElementType::Bone))
}

/// The skeleton a bone belongs to: up through its parent bones to the bone group, then the group's skeleton.
fn skeleton_of_bone(doc: &Document, bone: &Id) -> Option<Id> {
    let mut at = parent_of(doc, bone)?;
    while doc.element(&at).is_some_and(|e| *e.element_type() == ElementType::Bone) {
        at = parent_of(doc, &at)?;
    }
    parent_of(doc, &at).filter(|s| doc.element(s).is_some_and(|e| *e.element_type() == ElementType::Skeleton))
}

fn rest_of(doc: &Document, bone: &Id) -> Result<BoneRest, CommandError> {
    element(doc, bone)?.bone().as_ref().map(|b| b.rest).ok_or_else(|| not_found("bone", bone.as_str()))
}

/// An angle in (−180, 180].
fn wrap(deg: f64) -> f64 {
    let mut a = deg % 360.0;
    if a <= -180.0 {
        a += 360.0;
    } else if a > 180.0 {
        a -= 360.0;
    }
    a
}

/// A bone's rest frame in skeleton space (05 §13.2 over the rest values): its root, its direction (degrees from the
/// skeleton's +X) and its length. A root bone's root is its rest x / y; a chained bone starts at its parent's tip and
/// its rest rotation is relative to the parent's direction.
pub(crate) fn rest_frame(doc: &Document, bone: &Id) -> Result<([f64; 2], f64, f64), CommandError> {
    let rest = rest_of(doc, bone)?;
    match parent_bone(doc, bone) {
        Some(p) => {
            let (pr, pa, pl) = rest_frame(doc, &p)?;
            let (s, c) = pa.to_radians().sin_cos();
            Ok(([pr[0] + pl * c, pr[1] + pl * s], pa + rest.rotation, rest.length))
        }
        None => Ok(([rest.x, rest.y], rest.rotation, rest.length)),
    }
}

/// A bone's current frame in skeleton space at a scene frame (the same rule over its values at that frame).
fn current_frame(
    doc: &Document,
    ev: &mut tt_anim::eval::Evaluator<'_, CommandError>,
    bone: &Id,
    frame: f64,
) -> Result<([f64; 2], f64, f64), CommandError> {
    let v = ev.node(bone).map_err(eval_error)?.bone_values(frame).ok_or_else(|| not_found("bone", bone.as_str()))?;
    match parent_bone(doc, bone) {
        Some(p) => {
            let (pr, pa, pl) = current_frame(doc, ev, &p, frame)?;
            let (s, c) = pa.to_radians().sin_cos();
            Ok(([pr[0] + pl * c, pr[1] + pl * s], pa + v[2], v[3]))
        }
        None => Ok(([v[0], v[1]], v[2], v[3])),
    }
}

fn chained(doc: &Document, bone: &Id) -> bool {
    parent_bone(doc, bone).is_some()
}

fn bone_chained(bone: &Id, pointer: &str) -> CommandError {
    err(
        "anim.boneChained",
        "a chained bone starts at its parent's tip: its position channels and rest position are not used (05 §13.2)",
        json!({ "boneId": bone.as_str(), "pointer": pointer }),
    )
}

/// The channel values a call writes, by channel (or rest member) name.
type Values = Vec<(&'static str, f64)>;

fn bad(pointer: &str, message: impl Into<String>) -> CommandError {
    err(codes::ARG_INVALID, message.into(), json!({ "pointer": pointer }))
}

/// A length 05 §13.5 accepts (> 0.01 field).
fn check_length(v: f64, pointer: &str) -> Result<(), CommandError> {
    if v.is_finite() && v > 0.01 {
        Ok(())
    } else {
        Err(bad(pointer, format!("a bone's length is more than 0.01 field (was {v})")))
    }
}

fn check_finite(v: f64, pointer: &str) -> Result<(), CommandError> {
    if v.is_finite() { Ok(()) } else { Err(bad(pointer, "not a finite number")) }
}

// ----- anim.skeleton.create ------------------------------------------------------------------------------------------

/// `anim.skeleton.create` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SkeletonCreateParams {
    /// Name (default: "Skeleton N").
    #[serde(default)]
    name: Option<String>,
    /// The parent node (default: the scene's top level).
    #[serde(default)]
    parent_id: Option<String>,
    /// Drawing or image elements moved into the skin group, keeping their world placement.
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    skin_ids: Option<Vec<String>>,
}

/// `{skeletonId, boneGroupId, skinGroupId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkeletonCreated {
    skeleton_id: String,
    bone_group_id: String,
    skin_group_id: String,
}

/// The skin elements a call names: drawing or image elements (05 §13.1: "the drawing and image elements deformed by
/// the bones").
fn skin_elements(cx: &Cx, given: &[String], pointer: &str) -> Result<Vec<Id>, CommandError> {
    let doc = cx.document()?;
    given
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let id = node_id(cx, r)?;
            let t = *element(doc, &id)?.element_type();
            if matches!(t, ElementType::Drawing | ElementType::Image) {
                Ok(id)
            } else {
                Err(err(
                    tt_model::codes::REF_WRONG_TYPE,
                    format!("a skin element is a drawing or image element, not a {}", t.as_str()),
                    json!({ "pointer": format!("{pointer}/{i}"), "elementType": t.as_str() }),
                ))
            }
        })
        .collect()
}

/// `anim.skeleton.create`'s precheck: the skin elements' kinds (the creation's own checks are `element.create`'s).
pub(crate) fn precheck_skeleton_create(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SkeletonCreateParams>(v.clone()) else { return Ok(()) };
    skin_elements(cx, p.skin_ids.as_deref().unwrap_or(&[]), "/skinIds").map(|_| ())
}

#[command(
    id = "anim.skeleton.create",
    precheck = precheck_skeleton_create,
    kind = action,
    label = "Add a skeleton, optionally moving elements into its skin group",
    scopes = [edit],
    undo = "Add Skeleton",
    needs_project,
    example(title = "A skeleton with Bob as its skin", params = r#"{"name": "Rig2", "skinIds": ["scene:\"Intro\"/element:\"Bob\""]}"#),
    gui = "Element › Add › Skeleton; the Bone creator's first bone with an element selected (05 §13.4; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_create(cx: &mut Cx, p: SkeletonCreateParams) -> Result<SkeletonCreated, CommandError> {
    let skins = skin_elements(cx, p.skin_ids.as_deref().unwrap_or(&[]), "/skinIds")?;
    let mut params = json!({ "type": "skeleton" });
    if let Some(n) = &p.name {
        params["name"] = json!(n);
    }
    if let Some(r) = &p.parent_id {
        params["parentId"] = json!(r);
    }
    let made = super::element::element_create(cx, serde_json::from_value(params).map_err(super::timing::internal)?)?;
    let created = made.element_ids.first().cloned().ok_or_else(|| super::timing::internal("no skeleton created"))?;
    let skeleton = Id::parse(&created)?;
    let doc = cx.document()?.clone();
    let (bones, skin) = groups(&doc, &skeleton)?;
    if !skins.is_empty() {
        let frame = scene_frame(cx, None)?;
        let before = super::anim_hierarchy::worlds(&doc, &skins, frame)?;
        super::element::tree_move(cx, &skins, &skin, None)?;
        super::anim_hierarchy::keep_world(cx, &before, frame)?;
    }
    Ok(SkeletonCreated {
        skeleton_id: skeleton.as_str().to_owned(),
        bone_group_id: bones.as_str().to_owned(),
        skin_group_id: skin.as_str().to_owned(),
    })
}

// ----- anim.skeleton.get ---------------------------------------------------------------------------------------------

/// `anim.skeleton.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SkeletonGetParams {
    /// The skeleton.
    skeleton_id: String,
    /// The scene frame of the current values (default: the current frame).
    #[serde(default)]
    frame: Option<f64>,
}

#[command(
    id = "anim.skeleton.get",
    kind = query,
    label = "Bone tree with rest and current values",
    scopes = [read],
    needs_project,
    example(title = "The Rig's bones at frame 1", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "frame": 1}"#),
    gui = "read by the Properties panel's bone and skeleton pages (05 §13.5, §13.6; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_get(cx: &mut Cx, p: SkeletonGetParams) -> Result<Value, CommandError> {
    let skeleton = skeleton_id(cx, &p.skeleton_id)?;
    let frame = scene_frame(cx, p.frame)?;
    let doc = cx.document()?.clone();
    let (bones, skin) = groups(&doc, &skeleton)?;
    let scene = doc.scene_of(&skeleton).and_then(|s| doc.scene(s)).ok_or_else(|| super::timing::internal("scene"))?;
    let skin_ids: Vec<String> = h::level_ids(scene.tree(), Some(&skin)).iter().map(|i| i.as_str().to_owned()).collect();
    let quality = element(&doc, &skeleton)?.skeleton().as_ref().map(|s| s.vector_quality).unwrap_or_default();
    // The bones depth first, a chain's parent before its children, in the bone group's order.
    let mut order = Vec::new();
    let mut stack: Vec<Id> = h::level_ids(scene.tree(), Some(&bones)).into_iter().rev().collect();
    while let Some(b) = stack.pop() {
        stack.extend(h::level_ids(scene.tree(), Some(&b)).into_iter().rev());
        order.push(b);
    }
    let mut ev = evaluator(&doc, "reading a skeleton");
    let mut out = Vec::new();
    for b in &order {
        let e = element(&doc, b)?;
        let Some(block) = e.bone().as_ref() else { continue };
        let v = ev.node(b).map_err(eval_error)?.bone_values(frame).ok_or_else(|| not_found("bone", b.as_str()))?;
        let world = ev.world(b, frame).map_err(eval_error)?;
        let root = world.apply([0.0, 0.0, 0.0]);
        let tip = world.apply([v[3], 0.0, 0.0]);
        out.push(json!({
            "id": b.as_str(),
            "name": e.name(),
            "parentBoneId": parent_bone(&doc, b).map(|i| i.as_str().to_owned()),
            "rest": block.rest,
            "current": {
                "x": tidy(v[0]), "y": tidy(v[1]), "rotation": tidy(v[2]), "length": tidy(v[3]),
                "rootWorld": { "x": tidy(root[0]), "y": tidy(root[1]) },
                "tipWorld": { "x": tidy(tip[0]), "y": tidy(tip[1]) },
            },
            "influence": block.influence,
        }));
    }
    Ok(json!({
        "skeletonId": skeleton.as_str(),
        "boneGroupId": bones.as_str(),
        "skinGroupId": skin.as_str(),
        "skinIds": skin_ids,
        "vectorQuality": quality,
        "bones": out,
    }))
}

// ----- anim.bone.create ----------------------------------------------------------------------------------------------

/// `anim.bone.create` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct BoneCreateParams {
    /// The skeleton.
    skeleton_id: String,
    /// The parent bone: the new bone is chained to it, its root at the parent's tip.
    #[serde(default)]
    parent_bone_id: Option<String>,
    /// A freestanding bone's root (skeleton space; refused for a chained bone).
    #[serde(default)]
    root: Option<Point>,
    /// The tip (skeleton space).
    tip: Point,
    /// Name (default: "Bone N").
    #[serde(default)]
    name: Option<String>,
}

/// `{boneId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BoneResult {
    bone_id: String,
}

/// The new bone's parent element and rest values (05 §13.4's Bone creator: "New bones get the rest values from the
/// gesture"): a chained bone's rest rotation is relative to its parent's rest direction and its rest x / y unused.
fn plan_bone_create(cx: &Cx, p: &BoneCreateParams) -> Result<(Id, BoneRest), CommandError> {
    let skeleton = skeleton_id(cx, &p.skeleton_id)?;
    let doc = cx.document()?;
    let (bones, _) = groups(doc, &skeleton)?;
    check_finite(p.tip.x, "/tip/x")?;
    check_finite(p.tip.y, "/tip/y")?;
    let (parent, root, base_angle) = match &p.parent_bone_id {
        Some(r) => {
            let pb = bone_id(cx, r)?;
            if skeleton_of_bone(doc, &pb).as_ref() != Some(&skeleton) {
                return Err(bad("/parentBoneId", "the parent bone is in another skeleton"));
            }
            if p.root.is_some() {
                return Err(bad("/root", "a chained bone starts at its parent's tip: give no root"));
            }
            let (pr, pa, pl) = rest_frame(doc, &pb)?;
            let (s, c) = pa.to_radians().sin_cos();
            (pb, [pr[0] + pl * c, pr[1] + pl * s], Some(pa))
        }
        None => {
            let root = p.root.ok_or_else(|| bad("/root", "a freestanding bone needs its root (or a parent bone)"))?;
            check_finite(root.x, "/root/x")?;
            check_finite(root.y, "/root/y")?;
            (bones, [root.x, root.y], None)
        }
    };
    let (dx, dy) = (p.tip.x - root[0], p.tip.y - root[1]);
    let length = dx.hypot(dy);
    // `length` is finite here (finite root and tip): a plain comparison refuses 0.01 and less.
    if length.is_nan() || length <= 0.01 {
        return Err(bad("/tip", "the tip must be more than 0.01 field from the root"));
    }
    let angle = dy.atan2(dx).to_degrees();
    let rest = match base_angle {
        Some(pa) => BoneRest { x: 0.0, y: 0.0, rotation: tidy(wrap(angle - pa)), length: tidy(length) },
        None => BoneRest { x: tidy(root[0]), y: tidy(root[1]), rotation: tidy(wrap(angle)), length: tidy(length) },
    };
    Ok((parent, rest))
}

/// `anim.bone.create`'s precheck: the handler's own plan.
pub(crate) fn precheck_bone_create(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<BoneCreateParams>(v.clone()) else { return Ok(()) };
    plan_bone_create(cx, &p).map(|_| ())
}

#[command(
    id = "anim.bone.create",
    precheck = precheck_bone_create,
    kind = action,
    label = "Create a bone (chained to a parent bone, or freestanding)",
    scopes = [edit],
    undo = "Create Bone",
    needs_project,
    example(title = "A freestanding bone in the Rig", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "root": {"x": 1, "y": 0}, "tip": {"x": 1, "y": 2}}"#),
    example(title = "A bone chained to the Arm", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "parentBoneId": "scene:\"Intro\"/element:\"Arm\"", "tip": {"x": 1, "y": 3}}"#),
    gui = "the Bone creator's press-drag-release in the Camera view (05 §13.4; window M6 C6.3b)",
)]
pub(crate) fn anim_bone_create(cx: &mut Cx, p: BoneCreateParams) -> Result<BoneResult, CommandError> {
    let (parent, rest) = plan_bone_create(cx, &p)?;
    let doc = cx.document()?.clone();
    let scene = doc.scene_of(&parent).cloned().ok_or_else(|| super::timing::internal("scene"))?;
    let mut changes = Changes::default();
    let id = super::element::create_bone(cx, &mut changes, &scene, &parent, p.name.as_deref(), rest)?;
    changes.stage(cx)?;
    // The new bone is selected (05 §13.4: "The new bone is selected and the next bone created is chained to it").
    cx.app_mut().set_selection("staging", vec![id.as_str().to_owned()]);
    cx.emit("anim.hierarchy.changed", json!({ "nodeIds": [id.as_str()] }));
    Ok(BoneResult { bone_id: id.as_str().to_owned() })
}

// ----- anim.bone.rest.set --------------------------------------------------------------------------------------------

/// `anim.bone.rest.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RestSetParams {
    /// The bone.
    bone_id: String,
    /// Rest X (fields; root bones only).
    #[serde(default)]
    x: Option<f64>,
    /// Rest Y (fields; root bones only).
    #[serde(default)]
    y: Option<f64>,
    /// Rest rotation (degrees; relative to the parent bone's direction for a chained bone).
    #[serde(default)]
    rotation: Option<f64>,
    /// Rest length (fields, more than 0.01).
    #[serde(default)]
    length: Option<f64>,
}

fn plan_rest_set(cx: &Cx, p: &RestSetParams) -> Result<(Id, Values), CommandError> {
    let bone = bone_id(cx, &p.bone_id)?;
    let doc = cx.document()?;
    let mut set = Vec::new();
    for (k, v, ptr) in
        [("x", p.x, "/x"), ("y", p.y, "/y"), ("rotation", p.rotation, "/rotation"), ("length", p.length, "/length")]
    {
        let Some(v) = v else { continue };
        check_finite(v, ptr)?;
        if matches!(k, "x" | "y") && chained(doc, &bone) {
            return Err(bone_chained(&bone, ptr));
        }
        if k == "length" {
            check_length(v, ptr)?;
        }
        set.push((k, v));
    }
    Ok((bone, set))
}

/// `anim.bone.rest.set`'s precheck: the handler's own plan.
pub(crate) fn precheck_rest_set(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<RestSetParams>(v.clone()) else { return Ok(()) };
    plan_rest_set(cx, &p).map(|_| ())
}

#[command(
    id = "anim.bone.rest.set",
    precheck = precheck_rest_set,
    kind = action,
    label = "Set rest (setup) values",
    scopes = [edit],
    undo = "Set Bone Rest",
    needs_project,
    example(title = "Lengthen the Arm at rest", params = r#"{"boneId": "scene:\"Intro\"/element:\"Arm\"", "length": 2}"#),
    gui = "the Bone setup tool's handles; the bone page while Bone setup is active (05 §13.4, §13.5; window M6 C6.3b)",
)]
pub(crate) fn anim_bone_rest_set(cx: &mut Cx, p: RestSetParams) -> Result<BoneResult, CommandError> {
    let (bone, set) = plan_rest_set(cx, &p)?;
    let ops = set.iter().map(|(k, v)| op("replace", &format!("/bone/rest/{k}"), Some(json!(v)))).collect::<Vec<_>>();
    if !ops.is_empty() {
        let mut changes = Changes::default();
        changes.push(EntryKey::Element(bone.clone()), ops);
        changes.stage(cx)?;
        emit_static(cx, &bone, &["bone.rest"]);
    }
    Ok(BoneResult { bone_id: bone.as_str().to_owned() })
}

// ----- anim.bone.pose.set --------------------------------------------------------------------------------------------

/// One bone of `anim.bone.pose.set`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct BonePose {
    /// The bone.
    bone_id: String,
    /// Rotation (degrees; see `rotationSpace`).
    #[serde(default)]
    rotation: Option<f64>,
    /// Length (fields, more than 0.01).
    #[serde(default)]
    length: Option<f64>,
    /// X (fields; root bones only).
    #[serde(default)]
    x: Option<f64>,
    /// Y (fields; root bones only).
    #[serde(default)]
    y: Option<f64>,
}

/// The space a pose's rotation is given in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RotationSpace {
    /// Relative to the parent bone's direction (a root bone: the skeleton's +X), as stored.
    #[default]
    Local,
    /// From the skeleton's +X axis; converted to the bone's local angle at the frame.
    Skeleton,
}

/// `anim.bone.pose.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PoseSetParams {
    /// The scene frame of the keys (default: the current frame).
    #[serde(default)]
    frame: Option<f64>,
    /// The bones and their values.
    #[schemars(length(min = 1, max = 10_000))]
    bones: Vec<BonePose>,
    /// The space of the rotations.
    #[serde(default)]
    rotation_space: RotationSpace,
}

/// `{keyed: [{boneId, channels}]}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PoseResult {
    keyed: Vec<Value>,
}

/// The keys a pose writes, per bone: (bone, [(channel, value)]); a skeleton-space rotation converted with the parent's
/// direction at the frame (the document before the call).
fn plan_pose(cx: &Cx, p: &PoseSetParams) -> Result<(f64, Vec<(Id, Values)>), CommandError> {
    let frame = scene_frame(cx, p.frame)?;
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "posing bones");
    let mut out = Vec::new();
    for (i, b) in p.bones.iter().enumerate() {
        let bone = bone_id(cx, &b.bone_id)?;
        let at = |k: &str| format!("/bones/{i}/{k}");
        let mut keys = Vec::new();
        if let Some(r) = b.rotation {
            check_finite(r, &at("rotation"))?;
            let local = match (p.rotation_space, parent_bone(doc, &bone)) {
                (RotationSpace::Skeleton, Some(pb)) => wrap(r - current_frame(doc, &mut ev, &pb, frame)?.1),
                _ => r,
            };
            keys.push(("rotation", local));
        }
        if let Some(l) = b.length {
            check_length(l, &at("length"))?;
            keys.push(("bone.length", l));
        }
        for (k, v, ch) in [("x", b.x, "bone.x"), ("y", b.y, "bone.y")] {
            let Some(v) = v else { continue };
            check_finite(v, &at(k))?;
            if chained(doc, &bone) {
                return Err(bone_chained(&bone, &at(k)));
            }
            keys.push((ch, v));
        }
        let data = data_of(doc, &bone, &mut Budget::new("posing bones"))?;
        key_frame(&data, frame)?;
        out.push((bone, keys));
    }
    Ok((frame, out))
}

/// `anim.bone.pose.set`'s precheck: the handler's own plan.
pub(crate) fn precheck_pose_set(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<PoseSetParams>(v.clone()) else { return Ok(()) };
    plan_pose(cx, &p).map(|_| ())
}

#[command(
    id = "anim.bone.pose.set",
    precheck = precheck_pose_set,
    kind = action,
    label = "Pose bones by angles/lengths at a frame (keys)",
    scopes = [edit],
    undo = "Pose Bones",
    needs_project,
    example(title = "Turn the Arm to 45 degrees at frame 1", params = r#"{"frame": 1, "bones": [{"boneId": "scene:\"Intro\"/element:\"Arm\"", "rotation": 45}]}"#),
    gui = "the Bone manipulator's handles; the bone page; the Scale tool on a bone (05 §13.4, §13.5, line 440; window M6 C6.3b)",
)]
pub(crate) fn anim_bone_pose_set(cx: &mut Cx, p: PoseSetParams) -> Result<PoseResult, CommandError> {
    let (frame, plan) = plan_pose(cx, &p)?;
    let doc = cx.document()?.clone();
    let mut changes = Changes::default();
    let mut keyed = Vec::new();
    let mut edits = Vec::new();
    for (bone, keys) in plan {
        let data = data_of(&doc, &bone, &mut Budget::new("posing bones"))?;
        let local = key_frame(&data, frame)?;
        let e = element(&doc, &bone)?.clone();
        let mut edit = ChannelEdit::read(&doc, &bone)?;
        for (ch, v) in &keys {
            put_key(cx, &mut edit, &e, ch, local, *v)?;
        }
        edit.stage(&mut changes)?;
        keyed.push(json!({ "boneId": bone.as_str(), "channels": keys.iter().map(|(c, _)| *c).collect::<Vec<_>>() }));
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    Ok(PoseResult { keyed })
}

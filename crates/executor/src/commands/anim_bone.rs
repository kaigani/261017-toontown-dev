//! Bones and skeletons (05 §13; M6 C6.3a, design note 11): `anim.skeleton.create`, `anim.skeleton.get`,
//! `anim.bone.create`, `anim.bone.rest.set` and `anim.bone.pose.set` (design note 11 §3). A skeleton is an element of
//! type `skeleton` with two parameter rows, its bone group (`bones`) and its skin group (`skin`); bones are elements of
//! type `bone` under the bone group, a chain nested child under parent; all bone values are in skeleton space (05 §13.2).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_anim::hierarchy as h;
use tt_anim::num::{self, tidy};
use tt_model::Id;
use tt_model::change::PatchOp;
use tt_model::document::{Document, EntryKey};
use tt_model::entities::element::{BoneRest, Element, ElementType, InfluenceType, ParamSlot, VectorQuality};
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
pub(crate) fn parent_of(doc: &Document, id: &Id) -> Option<Id> {
    ancestors(doc, id)?.into_iter().next()
}

/// A node's ancestors in its scene's tree, nearest first (`None` when the node is in no scene). One walk to the node,
/// no map of the scene built: the Animation menu's prechecks climb from the current element every availability pass,
/// and a map per step scaled with the scene (c41's large project, run 49093170603).
pub(crate) fn ancestors(doc: &Document, id: &Id) -> Option<Vec<Id>> {
    let scene = doc.scene_of(id).and_then(|s| doc.scene(s))?;
    let path = h::path(scene.tree(), id)?;
    let above = path.len().saturating_sub(1);
    Some(path.iter().take(above).rev().filter_map(|(level, index)| level.get(*index).map(|n| n.id.clone())).collect())
}

/// A skeleton's bone group and skin group (its parameter rows with the slots `bones` and `skin`, 05 §13.1).
pub(crate) fn groups(doc: &Document, skeleton: &Id) -> Result<(Id, Id), CommandError> {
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
pub(crate) fn parent_bone(doc: &Document, bone: &Id) -> Option<Id> {
    parent_of(doc, bone).filter(|p| doc.element(p).is_some_and(|e| *e.element_type() == ElementType::Bone))
}

/// The skeleton a bone belongs to: up through its parent bones to the bone group, then the group's skeleton.
pub(crate) fn skeleton_of_bone(doc: &Document, bone: &Id) -> Option<Id> {
    let up = ancestors(doc, bone)?;
    // Past the chain's bones to the bone group, then its parent.
    let group = up.iter().position(|a| doc.element(a).is_none_or(|e| *e.element_type() != ElementType::Bone))?;
    up.get(group + 1).filter(|s| doc.element(s).is_some_and(|e| *e.element_type() == ElementType::Skeleton)).cloned()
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
            let (s, c) = (num::sin_deg(pa), num::cos_deg(pa));
            Ok(([pr[0] + pl * c, pr[1] + pl * s], pa + rest.rotation, rest.length))
        }
        None => Ok(([rest.x, rest.y], rest.rotation, rest.length)),
    }
}

/// A bone's current frame in skeleton space at a scene frame (the same rule over its values at that frame).
pub(crate) fn current_frame(
    doc: &Document,
    ev: &mut tt_anim::eval::Evaluator<'_, CommandError>,
    bone: &Id,
    frame: f64,
) -> Result<([f64; 2], f64, f64), CommandError> {
    let v = ev.node(bone).map_err(eval_error)?.bone_values(frame).ok_or_else(|| not_found("bone", bone.as_str()))?;
    match parent_bone(doc, bone) {
        Some(p) => {
            let (pr, pa, pl) = current_frame(doc, ev, &p, frame)?;
            let (s, c) = (num::sin_deg(pa), num::cos_deg(pa));
            Ok(([pr[0] + pl * c, pr[1] + pl * s], pa + v[2], v[3]))
        }
        None => Ok(([v[0], v[1]], v[2], v[3])),
    }
}

pub(crate) fn chained(doc: &Document, bone: &Id) -> bool {
    parent_bone(doc, bone).is_some()
}

pub(crate) fn bone_chained(bone: &Id, pointer: &str) -> CommandError {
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
    // 05 line 971 (C63B-R1A-01, ruling F-131 item 3): made from elements, the skeleton is "placed at that element's
    // position in the hierarchy": the first skin element's own index among its siblings, under its parent. A call that
    // names another parent keeps it there (the Bone creator names the skin's own parent).
    if let Some(first) = skins.first() {
        let doc = cx.document()?.clone();
        let level = parent_of(&doc, first);
        if p.parent_id.is_none() || parent_of(&doc, &skeleton) == level {
            let scene =
                doc.scene_of(first).and_then(|s| doc.scene(s)).ok_or_else(|| super::timing::internal("scene"))?;
            let at = h::level_ids(scene.tree(), level.as_ref())
                .into_iter()
                .filter(|x| *x != skeleton)
                .position(|x| x == *first);
            super::element::tree_move(cx, std::slice::from_ref(&skeleton), level.as_ref(), at)?;
        }
    }
    let doc = cx.document()?.clone();
    let (bones, skin) = groups(&doc, &skeleton)?;
    if !skins.is_empty() {
        let frame = scene_frame(cx, None)?;
        let before = super::anim_hierarchy::worlds(&doc, &skins, frame)?;
        super::element::tree_move(cx, &skins, Some(&skin), None)?;
        super::anim_hierarchy::keep_world(cx, &before, frame)?;
        make_deformable(cx, &skins)?;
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
    /// The skeleton, or one of its bones (the bone page reads its skeleton by the bone; M6 C6.3b).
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
    let skeleton = match node_id(cx, &p.skeleton_id) {
        Ok(id) if cx.document()?.element(&id).is_some_and(|e| *e.element_type() == ElementType::Bone) => {
            skeleton_of_bone(cx.document()?, &id).ok_or_else(|| not_found("skeleton", &p.skeleton_id))?
        }
        _ => skeleton_id(cx, &p.skeleton_id)?,
    };
    let frame = scene_frame(cx, p.frame)?;
    let doc = cx.document()?.clone();
    let (bones, skin) = groups(&doc, &skeleton)?;
    let scene = doc.scene_of(&skeleton).and_then(|s| doc.scene(s)).ok_or_else(|| super::timing::internal("scene"))?;
    let skin_ids: Vec<String> = h::level_ids(scene.tree(), Some(&skin)).iter().map(|i| i.as_str().to_owned()).collect();
    let block = element(&doc, &skeleton)?.skeleton().unwrap_or_default();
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
        // The skeleton's own fields (05 §13.6), read by the skeleton page (C6.3b): `boneColour` null for the
        // preference.
        "boneColour": block.bone_colour,
        "showTrack": block.show_track,
        "showRoot": block.show_root,
        "showBones": block.show_bones,
        "showInfluence": block.show_influence,
        "vectorQuality": block.vector_quality,
        "deformationEnabled": block.deformation_enabled,
        "bones": out,
    }))
}

// ----- anim.skeleton.deform.get --------------------------------------------------------------------------------------

/// A skeleton's bones depth first, a chain's parent before its children, in the bone group's order (05 §13.1).
pub(crate) fn bone_order(doc: &Document, bone_group: &Id) -> Result<Vec<Id>, CommandError> {
    let scene = doc.scene_of(bone_group).and_then(|s| doc.scene(s)).ok_or_else(|| super::timing::internal("scene"))?;
    let mut order = Vec::new();
    let mut stack: Vec<Id> = h::level_ids(scene.tree(), Some(bone_group)).into_iter().rev().collect();
    while let Some(b) = stack.pop() {
        stack.extend(h::level_ids(scene.tree(), Some(&b)).into_iter().rev());
        if doc.element(&b).is_some_and(|e| e.bone().is_some()) {
            order.push(b);
        }
    }
    Ok(order)
}

/// A bone's zone of influence as skinning reads it (05 §13.3 step 2): a custom region replaces the ellipse; an
/// `infinite` bone ignores both.
fn influence_of(i: &tt_model::entities::element::BoneInfluence) -> tt_anim::skin::Influence {
    use tt_anim::skin::Influence;
    match i.influence_type {
        InfluenceType::Infinite => Influence::Infinite,
        InfluenceType::Elliptical => match &i.region {
            Some(r) if r.len() >= 3 => Influence::Region(r.iter().map(|q| [q.x, q.y]).collect()),
            _ => Influence::Elliptical { length_radius: i.length_radius, width_radius: i.width_radius },
        },
    }
}

/// A skeleton's bones as skinning reads them at a scene frame: each bone's ID with its rest frame, its frame at `frame`
/// and its influence, in [`bone_order`].
pub(crate) fn skin_bones(
    doc: &Document,
    ev: &mut tt_anim::eval::Evaluator<'_, CommandError>,
    skeleton: &Id,
    frame: f64,
) -> Result<Vec<(Id, tt_anim::skin::SkinBone)>, CommandError> {
    use tt_anim::skin::{BoneFrame, SkinBone};
    let (bone_group, _) = groups(doc, skeleton)?;
    let mut out = Vec::new();
    for b in bone_order(doc, &bone_group)? {
        let Some(block) = element(doc, &b)?.bone().as_ref() else { continue };
        let (rr, ra, rl) = rest_frame(doc, &b)?;
        let (cr, ca, cl) = current_frame(doc, ev, &b, frame)?;
        out.push((
            b,
            SkinBone {
                rest: BoneFrame { root: rr, direction: ra, length: rl },
                current: BoneFrame { root: cr, direction: ca, length: cl },
                influence: influence_of(&block.influence),
            },
        ));
    }
    Ok(out)
}

/// `anim.skeleton.deform.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeformGetParams {
    /// The skeleton.
    skeleton_id: String,
    /// The scene frame of the pose (default: the current frame).
    #[serde(default)]
    frame: Option<f64>,
    /// Skin points in their rest positions, in skeleton space (fields).
    points: Vec<Point>,
}

/// One bone's normalised weight at a point.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BoneWeight {
    bone_id: String,
    w: f64,
}

/// One deformed point: its position in world space (fields) and the bones that move it.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeformedPoint {
    x: f64,
    y: f64,
    /// The bones of non-zero weight, in the skeleton's bone order; empty for a point no bone reaches (it moves
    /// rigidly with the skeleton).
    weights: Vec<BoneWeight>,
}

/// `{points: [{x, y, weights: [{boneId, w}]}]}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeformResult {
    points: Vec<DeformedPoint>,
}

/// Work units of one point against one bone (the distance, the weight, the matrix product).
const DEFORM_POINT_BONE_COST: u64 = 4;

/// 05 §13.3: each point's normalised weights from the rest pose (steps 2 and 3), its deformation Σ w_i · D_i · p at the
/// frame's pose (steps 1 and 4), then the skeleton's world transform. With deformation off for the skeleton (05 §13.6)
/// the points move rigidly with it; their weights are still the rest pose's. A query computes the weights it needs, so
/// it never answers `anim.busyDeforming`.
#[command(
    id = "anim.skeleton.deform.get",
    kind = query,
    label = "Deformed positions and weights of given rest-space points",
    scopes = [read],
    needs_project,
    example(
        title = "Two rest-space points of the Rig's skin at frame 1",
        params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "frame": 1, "points": [{"x": 0.5, "y": 0.1}, {"x": 3, "y": 3}]}"#
    ),
    agent_only = "the window draws the deformed skin from the scene answer (the weights once, the bone matrices per frame, design note 12); one implementation of the weights and of D_i, applied by this query and the renderer",
)]
pub(crate) fn anim_skeleton_deform_get(cx: &mut Cx, p: DeformGetParams) -> Result<DeformResult, CommandError> {
    let skeleton = skeleton_id(cx, &p.skeleton_id)?;
    let frame = scene_frame(cx, p.frame)?;
    for (i, q) in p.points.iter().enumerate() {
        check_finite(q.x, &format!("/points/{i}/x"))?;
        check_finite(q.y, &format!("/points/{i}/y"))?;
    }
    let doc = cx.document()?.clone();
    let enabled = element(&doc, &skeleton)?.skeleton().as_ref().is_none_or(|s| s.deformation_enabled);
    let mut ev = evaluator(&doc, "deforming skin points");
    let bones = skin_bones(&doc, &mut ev, &skeleton, frame)?;
    let world = ev.world(&skeleton, frame).map_err(eval_error)?;
    let n = u64::try_from(p.points.len().saturating_mul(bones.len().max(1))).unwrap_or(u64::MAX);
    ev.charge(n.saturating_mul(DEFORM_POINT_BONE_COST))?;
    let skin: Vec<tt_anim::skin::SkinBone> = bones.iter().map(|(_, b)| b.clone()).collect();
    let d: Vec<tt_anim::matrix::Mat4> = skin.iter().map(|b| tt_anim::skin::deformation(&b.rest, &b.current)).collect();
    let prepared = tt_anim::skin::Prepared::new(&skin);
    let points = p
        .points
        .iter()
        .map(|q| {
            let w = prepared.weights([q.x, q.y]);
            let moved = if enabled { tt_anim::skin::deform([q.x, q.y], &w, &d) } else { [q.x, q.y] };
            let at = world.apply([moved[0], moved[1], 0.0]);
            DeformedPoint {
                x: tidy(at[0]),
                y: tidy(at[1]),
                weights: bones
                    .iter()
                    .zip(&w)
                    .filter(|(_, w)| **w > 0.0)
                    .map(|((id, _), w)| BoneWeight { bone_id: id.as_str().to_owned(), w: *w })
                    .collect(),
            }
        })
        .collect();
    Ok(DeformResult { points })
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
            let (s, c) = (num::sin_deg(pa), num::cos_deg(pa));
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
    let length = (dx * dx + dy * dy).sqrt();
    // `length` is finite here (finite root and tip): a plain comparison refuses 0.01 and less.
    if length.is_nan() || length <= 0.01 {
        return Err(bad("/tip", "the tip must be more than 0.01 field from the root"));
    }
    let angle = num::atan2_deg(dy, dx);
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
    // The rotations this call gives, by bone (the last one given wins): a skeleton-space angle is true in the pose the
    // call makes, so a parent's direction is the one after the call, its own angle given here included (C63A-R1SA-01).
    let given: BTreeMap<Id, f64> =
        p.bones.iter().filter_map(|b| Some((bone_id(cx, &b.bone_id).ok()?, b.rotation?))).collect();
    let mut after: BTreeMap<Id, f64> = BTreeMap::new();
    let mut out = Vec::new();
    for (i, b) in p.bones.iter().enumerate() {
        let bone = bone_id(cx, &b.bone_id)?;
        let at = |k: &str| format!("/bones/{i}/{k}");
        let mut keys = Vec::new();
        if let Some(r) = b.rotation {
            check_finite(r, &at("rotation"))?;
            let local = match (p.rotation_space, parent_bone(doc, &bone)) {
                (RotationSpace::Skeleton, Some(pb)) => {
                    wrap(r - direction_after(doc, &mut ev, frame, p.rotation_space, &given, &mut after, &pb)?)
                }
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

/// A bone's skeleton-space direction in the pose `anim.bone.pose.set` makes (05 §13.2: a chained bone's angle is relative
/// to its parent's direction): its angle as `given` in skeleton space, else its given or current local angle added to
/// its parent's direction after the call, resolved from the root down (memoised in `after`).
fn direction_after(
    doc: &Document,
    ev: &mut tt_anim::eval::Evaluator<'_, CommandError>,
    frame: f64,
    space: RotationSpace,
    given: &BTreeMap<Id, f64>,
    after: &mut BTreeMap<Id, f64>,
    bone: &Id,
) -> Result<f64, CommandError> {
    if let Some(d) = after.get(bone) {
        return Ok(*d);
    }
    let parent = parent_bone(doc, bone);
    let parent_after = match &parent {
        Some(pb) => Some(direction_after(doc, ev, frame, space, given, after, pb)?),
        None => None,
    };
    let d = match (given.get(bone), space) {
        (Some(r), RotationSpace::Skeleton) => *r,
        (Some(r), _) => r + parent_after.unwrap_or(0.0),
        (None, _) => {
            let own = current_frame(doc, ev, bone, frame)?.1;
            let local = match &parent {
                Some(pb) => own - current_frame(doc, ev, pb, frame)?.1,
                None => own,
            };
            local + parent_after.unwrap_or(0.0)
        }
    };
    after.insert(bone.clone(), d);
    Ok(d)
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
        edit.stage(cx, &mut changes)?;
        keyed.push(json!({ "boneId": bone.as_str(), "channels": keys.iter().map(|(c, _)| *c).collect::<Vec<_>>() }));
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    Ok(PoseResult { keyed })
}

// ----- anim.skeleton.set ---------------------------------------------------------------------------------------------

/// `anim.skeleton.set` parameters (the `SkeletonBlock` members given; 05 §13.6).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SkeletonSetParams {
    /// The skeleton.
    skeleton_id: String,
    /// The bone colour.
    #[serde(default)]
    #[schemars(regex(pattern = r"^#[0-9A-Fa-f]{6}([0-9A-Fa-f]{2})?$"))]
    bone_colour: Option<String>,
    /// Show the track.
    #[serde(default)]
    show_track: Option<bool>,
    /// Show the root.
    #[serde(default)]
    show_root: Option<bool>,
    /// Show the bones.
    #[serde(default)]
    show_bones: Option<bool>,
    /// Show the zones of influence.
    #[serde(default)]
    show_influence: Option<bool>,
    /// The deformation quality.
    #[serde(default)]
    vector_quality: Option<VectorQuality>,
    /// Deformation on.
    #[serde(default)]
    deformation_enabled: Option<bool>,
}

/// `{skeletonId}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkeletonResult {
    skeleton_id: String,
}

fn plan_skeleton_set(cx: &Cx, p: &SkeletonSetParams) -> Result<(Id, Vec<PatchOp>), CommandError> {
    let skeleton = skeleton_id(cx, &p.skeleton_id)?;
    let mut ops = Vec::new();
    if let Some(c) = &p.bone_colour {
        let c = tt_model::value::Colour::parse(c).map_err(|e| bad("/boneColour", e.message().to_owned()))?;
        ops.push(op("replace", "/skeleton/boneColour", Some(json!(c.to_string()))));
    }
    for (k, v) in [
        ("showTrack", p.show_track),
        ("showRoot", p.show_root),
        ("showBones", p.show_bones),
        ("showInfluence", p.show_influence),
        ("deformationEnabled", p.deformation_enabled),
    ] {
        if let Some(v) = v {
            ops.push(op("replace", &format!("/skeleton/{k}"), Some(json!(v))));
        }
    }
    if let Some(q) = p.vector_quality {
        ops.push(op(
            "replace",
            "/skeleton/vectorQuality",
            Some(serde_json::to_value(q).map_err(super::timing::internal)?),
        ));
    }
    Ok((skeleton, ops))
}

/// `anim.skeleton.set`'s precheck: the handler's own plan.
pub(crate) fn precheck_skeleton_set(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SkeletonSetParams>(v.clone()) else { return Ok(()) };
    plan_skeleton_set(cx, &p).map(|_| ())
}

#[command(
    id = "anim.skeleton.set",
    precheck = precheck_skeleton_set,
    kind = action,
    label = "Set skeleton properties",
    scopes = [edit],
    undo = "Set Skeleton",
    needs_project,
    example(title = "Hide the Rig's zones of influence", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "showInfluence": false}"#),
    gui = "the Properties panel's skeleton page (05 §13.6; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_set(cx: &mut Cx, p: SkeletonSetParams) -> Result<SkeletonResult, CommandError> {
    let (skeleton, ops) = plan_skeleton_set(cx, &p)?;
    if !ops.is_empty() {
        let mut changes = Changes::default();
        changes.push(EntryKey::Element(skeleton.clone()), ops);
        changes.stage(cx)?;
        emit_static(cx, &skeleton, &["skeleton"]);
    }
    Ok(SkeletonResult { skeleton_id: skeleton.as_str().to_owned() })
}

// ----- anim.bone.influence.set ---------------------------------------------------------------------------------------

/// `anim.bone.influence.set` parameters (05 §13.3: the zone of influence).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct InfluenceSetParams {
    /// The bone.
    bone_id: String,
    /// Infinite or elliptical.
    #[serde(default, rename = "type")]
    influence_type: Option<InfluenceType>,
    /// The zone's radius along the bone (fields, 0 or more).
    #[serde(default)]
    length_radius: Option<f64>,
    /// The zone's radius across the bone (fields, 0 or more).
    #[serde(default)]
    width_radius: Option<f64>,
    /// An explicit region in rest space (a polygon of at least three points); empty clears it.
    #[serde(default)]
    #[schemars(length(max = 100_000))]
    region_path: Option<Vec<Point>>,
}

fn plan_influence(cx: &Cx, p: &InfluenceSetParams) -> Result<(Id, Vec<PatchOp>), CommandError> {
    let bone = bone_id(cx, &p.bone_id)?;
    let mut ops = Vec::new();
    if let Some(t) = p.influence_type {
        ops.push(op(
            "replace",
            "/bone/influence/type",
            Some(serde_json::to_value(t).map_err(super::timing::internal)?),
        ));
    }
    for (k, v, ptr) in
        [("lengthRadius", p.length_radius, "/lengthRadius"), ("widthRadius", p.width_radius, "/widthRadius")]
    {
        let Some(v) = v else { continue };
        if !v.is_finite() || v < 0.0 {
            return Err(bad(ptr, format!("a radius is a finite number of fields, 0 or more (was {v})")));
        }
        ops.push(op("replace", &format!("/bone/influence/{k}"), Some(json!(v))));
    }
    if let Some(path) = &p.region_path {
        if !path.is_empty() && path.len() < 3 {
            return Err(bad("/regionPath", "a region is a polygon of at least three points (or empty, to clear it)"));
        }
        for (i, q) in path.iter().enumerate() {
            check_finite(q.x, &format!("/regionPath/{i}/x"))?;
            check_finite(q.y, &format!("/regionPath/{i}/y"))?;
        }
        let region = if path.is_empty() {
            Value::Null
        } else {
            json!(path.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect::<Vec<_>>())
        };
        ops.push(op("replace", "/bone/influence/region", Some(region)));
    }
    Ok((bone, ops))
}

/// `anim.bone.influence.set`'s precheck: the handler's own plan.
pub(crate) fn precheck_influence(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<InfluenceSetParams>(v.clone()) else { return Ok(()) };
    plan_influence(cx, &p).map(|_| ())
}

#[command(
    id = "anim.bone.influence.set",
    precheck = precheck_influence,
    kind = action,
    label = "Set zone of influence",
    scopes = [edit],
    undo = "Set Bone Influence",
    needs_project,
    example(title = "An elliptical zone around the Arm", params = r#"{"boneId": "scene:\"Intro\"/element:\"Arm\"", "type": "elliptical", "lengthRadius": 1, "widthRadius": 0.5}"#),
    gui = "the bone page's zone of influence; the Bone setup tool's zone handles (05 §13.3, §13.5; window M6 C6.3b)",
)]
pub(crate) fn anim_bone_influence_set(cx: &mut Cx, p: InfluenceSetParams) -> Result<BoneResult, CommandError> {
    let (bone, ops) = plan_influence(cx, &p)?;
    if !ops.is_empty() {
        let mut changes = Changes::default();
        changes.push(EntryKey::Element(bone.clone()), ops);
        changes.stage(cx)?;
        emit_static(cx, &bone, &["bone.influence"]);
    }
    Ok(BoneResult { bone_id: bone.as_str().to_owned() })
}

// ----- anim.skeleton.root.select -------------------------------------------------------------------------------------

/// `anim.skeleton.root.select` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RootSelectParams {
    /// A bone, a skin element or the skeleton itself (default: the current element).
    #[serde(default)]
    from_id: Option<String>,
}

/// The skeleton above a node: itself, the skeleton of a bone, or the skeleton whose skin group holds it.
pub(crate) fn skeleton_above(doc: &Document, id: &Id) -> Option<Id> {
    let kind = |x: &Id| doc.element(x).map(|e| *e.element_type());
    match kind(id)? {
        ElementType::Skeleton => Some(id.clone()),
        ElementType::Bone => skeleton_of_bone(doc, id),
        _ => {
            // Up the tree to a skin group (a parameter row of slot `skin`), then its skeleton.
            let up = ancestors(doc, id)?;
            let skin = up.iter().position(|a| doc.element(a).is_some_and(|e| *e.slot() == Some(ParamSlot::Skin)))?;
            up.get(skin + 1).filter(|s| kind(s) == Some(ElementType::Skeleton)).cloned()
        }
    }
}

fn plan_root_select(cx: &Cx, p: &RootSelectParams) -> Result<Id, CommandError> {
    let from = match &p.from_id {
        Some(r) => node_id(cx, r)?,
        None => cx.app().element.clone().ok_or_else(|| not_found("node", "the current element"))?,
    };
    skeleton_above(cx.document()?, &from).ok_or_else(|| {
        err(
            "anim.notFound",
            "no skeleton above this node: it is not a bone, a skin element or a skeleton",
            json!({ "pointer": "/fromId", "nodeId": from.as_str() }),
        )
    })
}

/// `anim.skeleton.root.select`'s precheck: the handler's own plan.
pub(crate) fn precheck_root_select(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<RootSelectParams>(v.clone()) else { return Ok(()) };
    plan_root_select(cx, &p).map(|_| ())
}

#[command(
    id = "anim.skeleton.root.select",
    precheck = precheck_root_select,
    kind = ui,
    label = "Select the skeleton of the current bone / skin",
    scopes = [ui],
    needs_project,
    example(title = "Select the Arm's skeleton", params = r#"{"fromId": "scene:\"Intro\"/element:\"Arm\""}"#),
    gui = "the Animation menu, the scene views' menu and the Timeline row menu: Select Skeleton Root (05 §13.1; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_root_select(cx: &mut Cx, p: RootSelectParams) -> Result<SkeletonResult, CommandError> {
    let skeleton = plan_root_select(cx, &p)?;
    cx.app_mut().set_selection(super::common::EditContext::Staging.as_str(), vec![skeleton.as_str().to_owned()]);
    Ok(SkeletonResult { skeleton_id: skeleton.as_str().to_owned() })
}

// ----- shared by the skeleton's structure commands -------------------------------------------------------------------

/// Every node under `root` in its scene's tree (depth first, `root` excluded).
fn descendants(doc: &Document, root: &Id) -> Vec<Id> {
    let Some(scene) = doc.scene_of(root).and_then(|s| doc.scene(s)) else { return Vec::new() };
    let mut out = Vec::new();
    let mut stack: Vec<Id> = h::level_ids(scene.tree(), Some(root)).into_iter().rev().collect();
    while let Some(n) = stack.pop() {
        stack.extend(h::level_ids(scene.tree(), Some(&n)).into_iter().rev());
        out.push(n);
    }
    out
}

/// The bones of a skeleton (every node under its bone group).
fn bones_of(doc: &Document, skeleton: &Id) -> Result<Vec<Id>, CommandError> {
    let (bones, _) = groups(doc, skeleton)?;
    Ok(descendants(doc, &bones)
        .into_iter()
        .filter(|b| doc.element(b).is_some_and(|e| *e.element_type() == ElementType::Bone))
        .collect())
}

/// Moves nodes under `parent` (`None`: the scene's top level), keeping their world placement at the current frame.
/// 05 line 583 ("Deformable | bool | on for skin-group members"): an element entering a skin group is made deformable,
/// in the same step (design note 11 §4.3).
fn make_deformable(cx: &mut Cx, ids: &[Id]) -> Result<(), CommandError> {
    let doc = cx.document()?.clone();
    let mut changes = Changes::default();
    let mut changed = Vec::new();
    for id in ids {
        if !*element(&doc, id)?.deformable() {
            changes.push(EntryKey::Element(id.clone()), vec![op("replace", "/deformable", Some(json!(true)))]);
            changed.push(id.clone());
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    changes.stage(cx)?;
    for id in &changed {
        emit_static(cx, id, &["options"]);
    }
    Ok(())
}

fn move_keeping_world(cx: &mut Cx, ids: &[Id], parent: Option<&Id>) -> Result<(), CommandError> {
    move_keeping_world_at(cx, ids, parent, None)
}

/// [`move_keeping_world`] to position `index` of the level (`None`: its end).
fn move_keeping_world_at(
    cx: &mut Cx,
    ids: &[Id],
    parent: Option<&Id>,
    index: Option<usize>,
) -> Result<(), CommandError> {
    if ids.is_empty() {
        return Ok(());
    }
    let frame = scene_frame(cx, None)?;
    let doc = cx.document()?.clone();
    let before = super::anim_hierarchy::worlds(&doc, ids, frame)?;
    super::element::tree_move(cx, ids, parent, index)?;
    super::anim_hierarchy::keep_world(cx, &before, frame)?;
    Ok(())
}

/// Ruling F-130 item 8 (C63B-R1S-08): a generic deletion (`element.delete`, `edit.delete`) of skeletons, alone or with
/// anything else. Each deleted skeleton takes its bone group, its bones and its skin group; its skin elements that are
/// not deleted themselves move out to the skeleton's place (its level, where it stood), keeping their world placement,
/// as a peg's deletion promotes its children. Stages the moves (the deletion that follows is the same transaction, one
/// undo step) and answers the elements to delete: `ids`, then each skeleton's bones not already among them, and with
/// `rows` its two groups (`element.delete` takes a deleted element's parameter rows itself).
pub(crate) fn with_skeleton_rows(cx: &mut Cx, ids: &[Id], rows: bool) -> Result<Vec<Id>, CommandError> {
    let doc = cx.document()?.clone();
    let skeletons: Vec<Id> = ids
        .iter()
        .filter(|i| doc.element(i).is_some_and(|e| *e.element_type() == ElementType::Skeleton))
        .cloned()
        .collect();
    let mut out = ids.to_vec();
    for s in &skeletons {
        let doc = cx.document()?.clone();
        let (bones, skin) = groups(&doc, s)?;
        let scene = doc.scene_of(s).and_then(|x| doc.scene(x)).ok_or_else(|| super::timing::internal("scene"))?;
        let level = parent_of(&doc, s);
        let at = h::level_ids(scene.tree(), level.as_ref()).iter().position(|x| x == s);
        let keep: Vec<Id> = h::level_ids(scene.tree(), Some(&skin)).into_iter().filter(|e| !ids.contains(e)).collect();
        move_keeping_world_at(cx, &keep, level.as_ref(), at)?;
        let doc = cx.document()?.clone();
        let groups = if rows { vec![bones.clone(), skin] } else { Vec::new() };
        for row in descendants(&doc, &bones).into_iter().chain(groups) {
            if !out.contains(&row) {
                out.push(row);
            }
        }
    }
    Ok(out)
}

// ----- anim.skeleton.restPose.apply ----------------------------------------------------------------------------------

/// Where `anim.skeleton.restPose.apply` keys the rest pose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RestScope {
    /// At one frame.
    #[default]
    Frame,
    /// At every frame where any bone of the skeleton has a key (05 line 936).
    AllKeyframes,
}

/// `anim.skeleton.restPose.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RestPoseParams {
    /// The skeleton; default: the skeleton above the current element (itself, a bone's, or the one whose skin it is),
    /// as the Animation menu's items send it (M6 C6.3b).
    #[serde(default)]
    skeleton_id: Option<String>,
    /// One frame or every keyframe.
    #[serde(default)]
    scope: RestScope,
    /// The frame (`scope: frame`; default: the current frame).
    #[serde(default)]
    #[schemars(range(min = 1, max = 100_000))]
    frame: Option<i64>,
}

/// `{frames}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RestPoseResult {
    /// The scene frames keyed.
    frames: Vec<i64>,
}

/// The bones and the scene frames the rest pose is keyed at (each frame a whole frame of every bone).
fn plan_rest_pose(cx: &Cx, p: &RestPoseParams) -> Result<(Vec<Id>, Vec<f64>), CommandError> {
    let skeleton = match &p.skeleton_id {
        Some(r) => skeleton_id(cx, r)?,
        None => plan_root_select(cx, &RootSelectParams { from_id: None })?,
    };
    let doc = cx.document()?;
    let bones = bones_of(doc, &skeleton)?;
    let mut budget = Budget::new("applying the rest pose");
    let frames: Vec<f64> = match p.scope {
        RestScope::Frame => vec![scene_frame(cx, p.frame.map(|f| f as f64))?],
        RestScope::AllKeyframes => {
            let mut all = std::collections::BTreeSet::new();
            for b in &bones {
                let data = data_of(doc, b, &mut budget)?;
                let e = element(doc, b)?;
                for c in e.channels().iter().flat_map(|cs| cs.values()) {
                    for k in c.keys().iter().flatten() {
                        budget.spend(1)?;
                        all.insert(data.bar.scene(f64::from(*k.frame())).round() as i64);
                    }
                }
            }
            all.into_iter().map(|f| f as f64).collect()
        }
    };
    for b in &bones {
        let data = data_of(doc, b, &mut budget)?;
        for f in &frames {
            key_frame(&data, *f)?;
        }
    }
    Ok((bones, frames))
}

/// `anim.skeleton.restPose.apply`'s precheck: the handler's own plan.
pub(crate) fn precheck_rest_pose(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<RestPoseParams>(v.clone()) else { return Ok(()) };
    plan_rest_pose(cx, &p).map(|_| ())
}

#[command(
    id = "anim.skeleton.restPose.apply",
    precheck = precheck_rest_pose,
    kind = action,
    label = "Key rest pose at the current frame or all keyframes",
    scopes = [edit],
    undo = "Apply Rest Pose",
    needs_project,
    example(title = "The Rig's rest pose at frame 1", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "frame": 1}"#),
    gui = "the skeleton page, the Animation menu's Copy Rest Pose items and the Bone manipulator's menu: Rest Pose (05 line 936; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_rest_pose_apply(cx: &mut Cx, p: RestPoseParams) -> Result<RestPoseResult, CommandError> {
    let (bones, frames) = plan_rest_pose(cx, &p)?;
    let doc = cx.document()?.clone();
    let mut changes = Changes::default();
    let mut edits = Vec::new();
    for b in &bones {
        let data = data_of(&doc, b, &mut Budget::new("applying the rest pose"))?;
        let e = element(&doc, b)?.clone();
        let rest = rest_of(&doc, b)?;
        let mut keys = vec![("rotation", rest.rotation), ("bone.length", rest.length)];
        if !chained(&doc, b) {
            keys.extend([("bone.x", rest.x), ("bone.y", rest.y)]);
        }
        let mut edit = ChannelEdit::read(&doc, b)?;
        for f in &frames {
            let local = key_frame(&data, *f)?;
            for (ch, v) in &keys {
                put_key(cx, &mut edit, &e, ch, local, *v)?;
            }
        }
        edit.stage(cx, &mut changes)?;
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    Ok(RestPoseResult { frames: frames.iter().map(|f| *f as i64).collect() })
}

// ----- anim.skeleton.skin.add / .remove ------------------------------------------------------------------------------

/// `anim.skeleton.skin.add` and `.remove` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SkinParams {
    /// The skeleton.
    skeleton_id: String,
    /// The drawing or image elements. Adding one that is in another skeleton's skin group moves it from there to this
    /// one, keeping its place on screen; one undo step restores both skeletons (ruling F-118 item 2). Removing one
    /// requires it to be in this skeleton's skin group.
    #[schemars(length(min = 1, max = 100_000))]
    element_ids: Vec<String>,
}

/// `{elementIds}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkinResult {
    element_ids: Vec<String>,
}

fn plan_skin(cx: &Cx, p: &SkinParams, adding: bool) -> Result<(Id, Id, Vec<Id>), CommandError> {
    let skeleton = skeleton_id(cx, &p.skeleton_id)?;
    // F-93 (05 §13.3): the skin cannot change while its deformation is being computed.
    if let Some(job) = cx.session().skin_jobs.busy_skeleton(skeleton.as_str()) {
        return Err(crate::skin_jobs::busy(&job, "this skeleton's skin"));
    }
    let doc = cx.document()?;
    let (_, skin) = groups(doc, &skeleton)?;
    let ids = skin_elements(cx, &p.element_ids, "/elementIds")?;
    let scene = doc.scene_of(&skeleton);
    for (i, id) in ids.iter().enumerate() {
        if doc.scene_of(id) != scene {
            return Err(bad(&format!("/elementIds/{i}"), "a skin element is in its skeleton's scene"));
        }
        let inside = parent_of(doc, id).as_ref() == Some(&skin);
        if !adding && !inside {
            return Err(bad(&format!("/elementIds/{i}"), "the element is not in this skeleton's skin group"));
        }
    }
    Ok((skeleton, skin, ids))
}

/// `anim.skeleton.skin.add`'s precheck: the handler's own plan.
pub(crate) fn precheck_skin_add(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SkinParams>(v.clone()) else { return Ok(()) };
    plan_skin(cx, &p, true).map(|_| ())
}

/// `anim.skeleton.skin.remove`'s precheck: the handler's own plan.
pub(crate) fn precheck_skin_remove(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SkinParams>(v.clone()) else { return Ok(()) };
    plan_skin(cx, &p, false).map(|_| ())
}

/// Puts elements into a skeleton's skin group through `anim.skeleton.skin.add` (one rule for every way in).
pub(crate) fn skin_add(cx: &mut Cx, skeleton: &Id, ids: &[Id]) -> Result<(), CommandError> {
    let element_ids = ids.iter().map(|i| i.as_str().to_owned()).collect();
    anim_skeleton_skin_add(cx, SkinParams { skeleton_id: skeleton.as_str().to_owned(), element_ids }).map(|_| ())
}

/// Takes elements out of a skeleton's skin group through `anim.skeleton.skin.remove`.
pub(crate) fn skin_remove(cx: &mut Cx, skeleton: &Id, ids: &[Id]) -> Result<(), CommandError> {
    let element_ids = ids.iter().map(|i| i.as_str().to_owned()).collect();
    anim_skeleton_skin_remove(cx, SkinParams { skeleton_id: skeleton.as_str().to_owned(), element_ids }).map(|_| ())
}

#[command(
    id = "anim.skeleton.skin.add",
    precheck = precheck_skin_add,
    kind = action,
    label = "Move elements into the skin group",
    scopes = [edit],
    undo = "Add to Skin",
    needs_project,
    example(title = "Bob into the Rig's skin", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "elementIds": ["scene:\"Intro\"/element:\"Bob\""]}"#),
    gui = "the Timeline: drag an element onto the skin group (05 §13.1; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_skin_add(cx: &mut Cx, p: SkinParams) -> Result<SkinResult, CommandError> {
    let (_, skin, ids) = plan_skin(cx, &p, true)?;
    move_keeping_world(cx, &ids, Some(&skin))?;
    make_deformable(cx, &ids)?;
    Ok(SkinResult { element_ids: ids.iter().map(|i| i.as_str().to_owned()).collect() })
}

#[command(
    id = "anim.skeleton.skin.remove",
    precheck = precheck_skin_remove,
    kind = action,
    label = "Move elements out of the skin group",
    scopes = [edit],
    undo = "Remove from Skin",
    needs_project,
    example(title = "Bob out of the Rig's skin", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\"", "elementIds": ["scene:\"Intro\"/element:\"Bob\""]}"#),
    gui = "the Timeline: drag an element out of the skin group (05 §13.1; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_skin_remove(cx: &mut Cx, p: SkinParams) -> Result<SkinResult, CommandError> {
    let (skeleton, _, ids) = plan_skin(cx, &p, false)?;
    // Out to the skeleton's level, world placement kept.
    let level = parent_of(cx.document()?, &skeleton);
    move_keeping_world(cx, &ids, level.as_ref())?;
    Ok(SkinResult { element_ids: ids.iter().map(|i| i.as_str().to_owned()).collect() })
}

// ----- anim.skeleton.delete ------------------------------------------------------------------------------------------

/// `anim.skeleton.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SkeletonDeleteParams {
    /// The skeleton.
    skeleton_id: String,
    /// Move the skin elements out to the skeleton's level (keeping their world placement) instead of deleting them.
    #[serde(default = "yes")]
    keep_skin: bool,
}

fn yes() -> bool {
    true
}

/// `anim.skeleton.delete`'s precheck: the skeleton reference.
pub(crate) fn precheck_skeleton_delete(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<SkeletonDeleteParams>(v.clone()) else { return Ok(()) };
    skeleton_id(cx, &p.skeleton_id).map(|_| ())
}

#[command(
    id = "anim.skeleton.delete",
    precheck = precheck_skeleton_delete,
    kind = action,
    label = "Delete skeleton (optionally keep skin elements)",
    scopes = [edit],
    undo = "Delete Skeleton",
    needs_project,
    example(title = "Delete the Rig, keeping its skin", params = r#"{"skeletonId": "scene:\"Intro\"/element:\"Rig\""}"#),
    gui = "the Timeline row menu and Element › Delete on a skeleton (05 §13.1; window M6 C6.3b)",
)]
pub(crate) fn anim_skeleton_delete(cx: &mut Cx, p: SkeletonDeleteParams) -> Result<SkeletonResult, CommandError> {
    let skeleton = skeleton_id(cx, &p.skeleton_id)?;
    let doc = cx.document()?.clone();
    let (_, skin) = groups(&doc, &skeleton)?;
    // The generic deletion takes the bones and moves the skin out to the skeleton's place (`with_skeleton_rows`); not
    // keeping the skin deletes it with the skeleton.
    let mut gone: Vec<Id> = vec![skeleton.clone()];
    if !p.keep_skin {
        gone.extend(descendants(&doc, &skin));
    }
    let ids: Vec<String> = gone.iter().map(|i| i.as_str().to_owned()).collect();
    super::element::element_delete(
        cx,
        serde_json::from_value(json!({ "elementIds": ids })).map_err(super::timing::internal)?,
    )?;
    Ok(SkeletonResult { skeleton_id: skeleton.as_str().to_owned() })
}

// ----- anim.bone.parent.set ------------------------------------------------------------------------------------------

/// The rest values a bone takes under a new parent so that its rest direction is kept (design note 11 §3): chained to
/// a bone, its root snaps to that bone's tip and its rotation becomes relative to that bone's direction; a root bone
/// (under the bone group) keeps its rest root and its direction as its own rotation. Its length is kept.
fn rest_under(doc: &Document, bone: &Id, parent_bone: Option<&Id>) -> Result<BoneRest, CommandError> {
    let (root, angle, length) = rest_frame(doc, bone)?;
    let old = rest_of(doc, bone)?;
    Ok(match parent_bone {
        Some(p) => {
            let (_, pa, _) = rest_frame(doc, p)?;
            BoneRest { x: old.x, y: old.y, rotation: tidy(wrap(angle - pa)), length }
        }
        None => BoneRest { x: tidy(root[0]), y: tidy(root[1]), rotation: tidy(wrap(angle)), length },
    })
}

/// Ruling F-123: every bone whose parent the transaction changed since `before` (the document as last settled), and
/// whose rest it did not set itself, keeps its rest place and direction in skeleton space, as `anim.bone.parent.set`
/// converts it (`rest_under`): under a bone its rest rotation becomes relative to that bone's rest direction; as a
/// root bone its rest position and rotation become absolute. A bone moved into another skeleton has its rest frame
/// carried through the two skeletons' world transforms at the current frame, so it keeps its place in the scene at
/// rest. Its keyed rotation (relative to its parent) is left as it is, as `anim.bone.parent.set` leaves it. Bones are
/// taken parents first, so a moved parent's new rest is the one its child is measured against.
pub(crate) fn settle_moved_bones(cx: &mut Cx, before: &Document) -> Result<(), CommandError> {
    let after = cx.document()?.clone();
    let mut moved: Vec<(usize, Id)> = Vec::new();
    for e in after.elements().filter(|e| *e.element_type() == ElementType::Bone) {
        let id = e.id();
        let (Some(was), Some(now)) = (before.element(id), Some(e)) else { continue };
        if parent_of(before, id) == parent_of(&after, id) || was.bone() != now.bone() {
            continue;
        }
        let depth = std::iter::successors(parent_of(&after, id), |p| parent_of(&after, p)).count();
        moved.push((depth, id.clone()));
    }
    if moved.is_empty() {
        return Ok(());
    }
    moved.sort();
    let frame = f64::from(cx.app().frame.max(1));
    for (_, bone) in moved {
        let doc = cx.document()?.clone();
        // Only bones both documents hold are taken, so these reads find them; a bone they could not read keeps its
        // rest as it is (no refusal of the command that moved it).
        let Some((root, angle, length)) = rest_frame_of(before, &bone) else { continue };
        // Across skeletons: the rest frame through the old skeleton's world into the new one's.
        let (old_sk, new_sk) = (skeleton_of_bone(before, &bone), skeleton_of_bone(&doc, &bone));
        let (root, angle, length) = match (old_sk, new_sk) {
            (Some(a), Some(b)) if a != b => {
                let tip = [root[0] + length * num::cos_deg(angle), root[1] + length * num::sin_deg(angle)];
                let (Ok(wa), Ok(wb)) = (
                    evaluator(before, "moving a bone").world(&a, frame),
                    evaluator(&doc, "moving a bone").world(&b, frame),
                ) else {
                    continue;
                };
                let Some(inv) = wb.inverse() else { continue };
                let carry = |p: [f64; 2]| {
                    let w = wa.apply([p[0], p[1], 0.0]);
                    let q = inv.apply(w);
                    [q[0], q[1]]
                };
                let (r, t) = (carry(root), carry(tip));
                let (dx, dy) = (t[0] - r[0], t[1] - r[1]);
                (r, num::atan2_deg(dy, dx), (dx * dx + dy * dy).sqrt().max(0.011))
            }
            _ => (root, angle, length),
        };
        let Some(old) = doc.element(&bone).and_then(|e| e.bone().as_ref().map(|b| b.rest)) else { continue };
        let rest = match parent_bone(&doc, &bone) {
            Some(p) => {
                let Some((_, pa, _)) = rest_frame_of(&doc, &p) else { continue };
                BoneRest { x: old.x, y: old.y, rotation: tidy(wrap(angle - pa)), length: tidy(length) }
            }
            None => BoneRest { x: tidy(root[0]), y: tidy(root[1]), rotation: tidy(wrap(angle)), length: tidy(length) },
        };
        let mut changes = Changes::default();
        changes.push(
            EntryKey::Element(bone.clone()),
            vec![op("replace", "/bone/rest", Some(serde_json::to_value(rest).map_err(super::timing::internal)?))],
        );
        changes.stage(cx)?;
        emit_static(cx, &bone, &["bone.rest"]);
    }
    Ok(())
}

/// [`rest_frame`] without a refusal: `None` for a bone the document does not hold (the settle pass's reads).
fn rest_frame_of(doc: &Document, bone: &Id) -> Option<([f64; 2], f64, f64)> {
    let rest = doc.element(bone)?.bone().as_ref()?.rest;
    match parent_bone(doc, bone) {
        Some(p) => {
            let (pr, pa, pl) = rest_frame_of(doc, &p)?;
            let (s, c) = (num::sin_deg(pa), num::cos_deg(pa));
            Some(([pr[0] + pl * c, pr[1] + pl * s], pa + rest.rotation, rest.length))
        }
        None => Some(([rest.x, rest.y], rest.rotation, rest.length)),
    }
}

/// Re-parents bones in one skeleton: each under `parent` (a bone, or `None` for the bone group), its rest converted
/// first (`rest_under`, on the document before the move).
/// The surviving child chains of the bones among `deleted` handed up to the nearest surviving ancestor bone (or the
/// bone group), each keeping its rest place and direction (05 §13.2; `anim.bone.delete`'s rule, which every deletion
/// of a bone follows: `element.delete`, `edit.delete`, a cut; ruling F-118 item 2). Not bones: nothing.
pub(crate) fn hand_up_chains(cx: &mut Cx, deleted: &[Id]) -> Result<(), CommandError> {
    for b in deleted {
        let doc = cx.document()?.clone();
        if doc.element(b).is_none_or(|e| *e.element_type() != ElementType::Bone) {
            continue;
        }
        let Some(skeleton) = skeleton_of_bone(&doc, b) else { continue };
        let Some(scene) = doc.scene_of(b).and_then(|s| doc.scene(s)) else { continue };
        let children: Vec<Id> =
            h::level_ids(scene.tree(), Some(b)).into_iter().filter(|c| !deleted.contains(c)).collect();
        let mut up = parent_bone(&doc, b);
        while let Some(u) = up.clone() {
            if !deleted.contains(&u) {
                break;
            }
            up = parent_bone(&doc, &u);
        }
        reparent_bones(cx, &skeleton, &children, up.as_ref())?;
    }
    Ok(())
}

/// Makes bones of a skeleton root bones, where they are, as `anim.bone.parent.set` does for one.
///
/// # Errors
/// As [`reparent_bones`].
pub(crate) fn make_roots(cx: &mut Cx, skeleton: &Id, bones: &[Id]) -> Result<(), CommandError> {
    reparent_bones(cx, skeleton, bones, None)?;
    let ids: Vec<&str> = bones.iter().map(Id::as_str).collect();
    if !ids.is_empty() {
        cx.emit("anim.hierarchy.changed", json!({ "nodeIds": ids }));
    }
    Ok(())
}

fn reparent_bones(cx: &mut Cx, skeleton: &Id, bones: &[Id], parent: Option<&Id>) -> Result<(), CommandError> {
    if bones.is_empty() {
        return Ok(());
    }
    let doc = cx.document()?.clone();
    let (group, _) = groups(&doc, skeleton)?;
    let mut changes = Changes::default();
    for b in bones {
        let rest = rest_under(&doc, b, parent)?;
        changes.push(
            EntryKey::Element(b.clone()),
            vec![op("replace", "/bone/rest", Some(serde_json::to_value(rest).map_err(super::timing::internal)?))],
        );
    }
    changes.stage(cx)?;
    super::element::tree_move(cx, bones, Some(parent.unwrap_or(&group)), None)?;
    for b in bones {
        emit_static(cx, b, &["bone.rest"]);
    }
    Ok(())
}

/// `anim.bone.parent.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ParentSetParams {
    /// The bone (its chain moves with it).
    bone_id: String,
    /// The new parent bone; `null` makes it a root bone.
    #[schemars(required, schema_with = "nullable_id")]
    parent_bone_id: Option<String>,
}

/// A required member that is an object reference or `null` (A's `id | null`).
fn nullable_id(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({ "type": ["string", "null"], "minLength": 1, "maxLength": 4096 })
}

fn plan_parent_set(cx: &Cx, p: &ParentSetParams) -> Result<(Id, Id, Option<Id>), CommandError> {
    let bone = bone_id(cx, &p.bone_id)?;
    let doc = cx.document()?;
    let skeleton = skeleton_of_bone(doc, &bone).ok_or_else(|| not_found("bone", bone.as_str()))?;
    let parent = match &p.parent_bone_id {
        Some(r) => {
            let pb = bone_id(cx, r)?;
            if skeleton_of_bone(doc, &pb).as_ref() != Some(&skeleton) {
                return Err(bad("/parentBoneId", "the parent bone is in another skeleton"));
            }
            let scene =
                doc.scene_of(&bone).and_then(|s| doc.scene(s)).ok_or_else(|| super::timing::internal("scene"))?;
            if h::is_within(scene.tree(), &pb, &bone) {
                return Err(err(
                    "anim.hierarchyCycle",
                    "a bone cannot be chained to itself or to a bone of its own chain",
                    json!({ "pointer": "/parentBoneId", "boneId": bone.as_str() }),
                ));
            }
            Some(pb)
        }
        None => None,
    };
    Ok((bone, skeleton, parent))
}

/// `anim.bone.parent.set`'s precheck: the handler's own plan.
pub(crate) fn precheck_parent_set(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<ParentSetParams>(v.clone()) else { return Ok(()) };
    plan_parent_set(cx, &p).map(|_| ())
}

#[command(
    id = "anim.bone.parent.set",
    precheck = precheck_parent_set,
    kind = action,
    label = "Re-parent a bone (chain) or make it freestanding",
    scopes = [edit],
    undo = "Re-parent Bone",
    needs_project,
    example(title = "Make the Arm a root bone", params = r#"{"boneId": "scene:\"Intro\"/element:\"Arm\"", "parentBoneId": null}"#),
    gui = "the Timeline: drag a bone row onto another bone or onto the bone group (05 §13.1; window M6 C6.3b)",
)]
pub(crate) fn anim_bone_parent_set(cx: &mut Cx, p: ParentSetParams) -> Result<BoneResult, CommandError> {
    let (bone, skeleton, parent) = plan_parent_set(cx, &p)?;
    reparent_bones(cx, &skeleton, std::slice::from_ref(&bone), parent.as_ref())?;
    cx.emit("anim.hierarchy.changed", json!({ "nodeIds": [bone.as_str()] }));
    Ok(BoneResult { bone_id: bone.as_str().to_owned() })
}

// ----- anim.bone.delete ----------------------------------------------------------------------------------------------

/// What happens to a deleted bone's child chains.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ChildrenMode {
    /// Each child chain goes to the deleted bone's parent, its rest direction kept.
    #[default]
    Reparent,
    /// The child chains are deleted with it.
    Delete,
}

/// `anim.bone.delete` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct BoneDeleteParams {
    /// The bones.
    #[schemars(length(min = 1, max = 10_000))]
    bone_ids: Vec<String>,
    /// The child chains: re-parented (default) or deleted.
    #[serde(default)]
    children: ChildrenMode,
}

/// `{removed}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BoneDeleteResult {
    /// The bones removed.
    removed: Vec<String>,
}

fn plan_bone_delete(cx: &Cx, p: &BoneDeleteParams) -> Result<Vec<Id>, CommandError> {
    let mut out: Vec<Id> = Vec::new();
    for r in &p.bone_ids {
        let b = bone_id(cx, r)?;
        if !out.contains(&b) {
            out.push(b);
        }
    }
    Ok(out)
}

/// `anim.bone.delete`'s precheck: the bones named.
pub(crate) fn precheck_bone_delete(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<BoneDeleteParams>(v.clone()) else { return Ok(()) };
    plan_bone_delete(cx, &p).map(|_| ())
}

#[command(
    id = "anim.bone.delete",
    precheck = precheck_bone_delete,
    kind = action,
    label = "Delete bones",
    scopes = [edit],
    undo = "Delete Bones",
    needs_project,
    example(title = "Delete the Arm", params = r#"{"boneIds": ["scene:\"Intro\"/element:\"Arm\""]}"#),
    gui = "Delete on a selected bone in the views or the Timeline (05 §13.1; window M6 C6.3b)",
)]
pub(crate) fn anim_bone_delete(cx: &mut Cx, p: BoneDeleteParams) -> Result<BoneDeleteResult, CommandError> {
    let named = plan_bone_delete(cx, &p)?;
    let doc = cx.document()?.clone();
    let mut gone: Vec<Id> = Vec::new();
    match p.children {
        ChildrenMode::Delete => {
            for b in &named {
                for x in std::iter::once(b.clone()).chain(descendants(&doc, b)) {
                    if !gone.contains(&x) {
                        gone.push(x);
                    }
                }
            }
        }
        ChildrenMode::Reparent => {
            // Each surviving child chain goes to the nearest surviving ancestor bone (or the bone group).
            for b in &named {
                let Some(skeleton) = skeleton_of_bone(&doc, b) else { continue };
                let scene =
                    doc.scene_of(b).and_then(|s| doc.scene(s)).ok_or_else(|| super::timing::internal("scene"))?;
                let children: Vec<Id> =
                    h::level_ids(scene.tree(), Some(b)).into_iter().filter(|c| !named.contains(c)).collect();
                let mut up = parent_bone(&doc, b);
                while let Some(u) = up.clone() {
                    if !named.contains(&u) {
                        break;
                    }
                    up = parent_bone(&doc, &u);
                }
                reparent_bones(cx, &skeleton, &children, up.as_ref())?;
            }
            gone.clone_from(&named);
        }
    }
    let ids: Vec<String> = gone.iter().map(|i| i.as_str().to_owned()).collect();
    super::element::element_delete(
        cx,
        serde_json::from_value(json!({ "elementIds": ids.clone() })).map_err(super::timing::internal)?,
    )?;
    Ok(BoneDeleteResult { removed: ids })
}

// ----- anim.bone.reach.apply -----------------------------------------------------------------------------------------

/// Inverse (`ik`) or forward (`fk`) natural movement (05 lines 974-975).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ReachMode {
    /// Cyclic coordinate descent toward `target`.
    Ik,
    /// `rotationDelta` with follow-through.
    Fk,
}

/// `anim.bone.reach.apply` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReachParams {
    /// The dragged bone.
    bone_id: String,
    /// The scene frame of the keys (default: the current frame).
    #[serde(default)]
    #[schemars(range(min = 1, max = 100_000))]
    frame: Option<i64>,
    /// Inverse or forward.
    mode: ReachMode,
    /// `ik`: where the dragged bone's tip goes (skeleton space).
    #[serde(default)]
    target: Option<Point>,
    /// `fk`: the dragged bone's rotation change (degrees).
    #[serde(default)]
    rotation_delta: Option<f64>,
}

/// `{keyed: [{boneId, rotation}], reached, error}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReachResult {
    keyed: Vec<Value>,
    reached: bool,
    error: f64,
}

/// 05 line 974's CCD bounds.
const IK_ITERATIONS: usize = 20;
const IK_TOLERANCE: f64 = 0.001;

/// The chain from its root bone down to `bone` (root first).
fn chain_to(doc: &Document, bone: &Id) -> Vec<Id> {
    let mut chain = vec![bone.clone()];
    while let Some(p) = parent_bone(doc, chain.last().unwrap_or(bone)) {
        chain.push(p);
    }
    chain.reverse();
    chain
}

/// The tip of the last bone of a chain in skeleton space, from the root's position and each bone's local rotation and
/// length (05 §13.2).
fn chain_tip(root: [f64; 2], rotations: &[f64], lengths: &[f64]) -> ([f64; 2], Vec<[f64; 2]>) {
    let mut at = root;
    let mut dir = 0.0;
    let mut roots = Vec::with_capacity(rotations.len());
    for (r, l) in rotations.iter().zip(lengths) {
        roots.push(at);
        dir += r;
        let (s, c) = (num::sin_deg(dir), num::cos_deg(dir));
        at = [at[0] + l * c, at[1] + l * s];
    }
    (at, roots)
}

/// A reach's plan: the frame, each changed bone's new local rotation, whether the target was met, the final distance.
type ReachPlan = (f64, Vec<(Id, f64)>, bool, f64);

/// The new local rotations a reach gives, per bone, and whether the target was met and the final distance.
fn plan_reach(cx: &Cx, p: &ReachParams) -> Result<ReachPlan, CommandError> {
    let bone = bone_id(cx, &p.bone_id)?;
    let frame = scene_frame(cx, p.frame.map(|f| f as f64))?;
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "reaching");
    let values = |ev: &mut tt_anim::eval::Evaluator<'_, CommandError>, b: &Id| -> Result<[f64; 4], CommandError> {
        ev.node(b).map_err(eval_error)?.bone_values(frame).ok_or_else(|| not_found("bone", b.as_str()))
    };
    let mut budget = Budget::new("reaching");
    let (changed, reached, error) = match p.mode {
        ReachMode::Ik => {
            let t = p.target.ok_or_else(|| bad("/target", "`ik` moves the tip to a target: give `target`"))?;
            check_finite(t.x, "/target/x")?;
            check_finite(t.y, "/target/y")?;
            let chain = chain_to(doc, &bone);
            let mut rot = Vec::new();
            let mut len = Vec::new();
            for b in &chain {
                let v = values(&mut ev, b)?;
                rot.push(v[2]);
                len.push(v[3]);
            }
            let first = values(&mut ev, chain.first().unwrap_or(&bone))?;
            let root = [first[0], first[1]];
            let start = rot.clone();
            let dist = |rot: &[f64]| {
                let (tip, _) = chain_tip(root, rot, &len);
                ((tip[0] - t.x).powi(2) + (tip[1] - t.y).powi(2)).sqrt()
            };
            // From the dragged bone toward the root, at most 20 passes, stopping within 0.001 field (05 line 974).
            'passes: for _ in 0..IK_ITERATIONS {
                for j in (0..chain.len()).rev() {
                    budget.spend(chain.len())?;
                    if dist(&rot) <= IK_TOLERANCE {
                        break 'passes;
                    }
                    let (tip, roots) = chain_tip(root, &rot, &len);
                    let pv = roots[j];
                    let to_tip = num::atan2_deg(tip[1] - pv[1], tip[0] - pv[0]);
                    let to_target = num::atan2_deg(t.y - pv[1], t.x - pv[0]);
                    rot[j] = wrap(rot[j] + (to_target - to_tip));
                }
            }
            let error = dist(&rot);
            let changed: Vec<(Id, f64)> = chain
                .iter()
                .zip(rot.iter().zip(&start))
                .filter(|(_, (r, s))| (*r - *s).abs() > 1e-9)
                .map(|(b, (r, _))| (b.clone(), tidy(*r)))
                .collect();
            (changed, error <= IK_TOLERANCE, tidy(error))
        }
        ReachMode::Fk => {
            let d = p.rotation_delta.ok_or_else(|| {
                bad("/rotationDelta", "`fk` turns the bone by a rotation change: give `rotationDelta`")
            })?;
            check_finite(d, "/rotationDelta")?;
            // The dragged bone turns by Δ; each descendant at depth k adds −Δ · 0.5^k (05 line 975). Only a bone whose
            // rotation changes is keyed ("keys `rotation` of all changed bones"; ruling F-116 item 5).
            let mut changed = Vec::new();
            if d != 0.0 {
                changed.push((bone.clone(), tidy(values(&mut ev, &bone)?[2] + d)));
            }
            let scene =
                doc.scene_of(&bone).and_then(|s| doc.scene(s)).ok_or_else(|| super::timing::internal("scene"))?;
            let mut level: Vec<Id> = h::level_ids(scene.tree(), Some(&bone));
            let mut k = 1;
            while !level.is_empty() {
                let mut next = Vec::new();
                for c in &level {
                    budget.spend(1)?;
                    if doc.element(c).is_some_and(|e| *e.element_type() == ElementType::Bone) {
                        let lag = d * 0.5_f64.powi(k);
                        if lag != 0.0 {
                            changed.push((c.clone(), tidy(values(&mut ev, c)?[2] - lag)));
                        }
                        next.extend(h::level_ids(scene.tree(), Some(c)));
                    }
                }
                level = next;
                k += 1;
            }
            (changed, true, 0.0)
        }
    };
    for (b, _) in &changed {
        key_frame(&data_of(doc, b, &mut budget)?, frame)?;
    }
    Ok((frame, changed, reached, error))
}

/// `anim.bone.reach.apply`'s precheck: the handler's own plan.
pub(crate) fn precheck_reach(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<ReachParams>(v.clone()) else { return Ok(()) };
    plan_reach(cx, &p).map(|_| ())
}

#[command(
    id = "anim.bone.reach.apply",
    precheck = precheck_reach,
    kind = action,
    label = "Inverse/forward natural movement",
    scopes = [edit],
    undo = "Move Bones",
    needs_project,
    example(title = "The Arm's tip toward (1, 2) at frame 1", params = r#"{"boneId": "scene:\"Intro\"/element:\"Arm\"", "frame": 1, "mode": "ik", "target": {"x": 1, "y": 2}}"#),
    gui = "the Bone manipulator's drags with natural movement (05 §13.4; window M6 C6.3b)",
)]
pub(crate) fn anim_bone_reach_apply(cx: &mut Cx, p: ReachParams) -> Result<ReachResult, CommandError> {
    let (frame, changed, reached, error) = plan_reach(cx, &p)?;
    let doc = cx.document()?.clone();
    let mut changes = Changes::default();
    let mut edits = Vec::new();
    let mut keyed = Vec::new();
    for (b, r) in &changed {
        let data = data_of(&doc, b, &mut Budget::new("reaching"))?;
        let local = key_frame(&data, frame)?;
        let e = element(&doc, b)?.clone();
        let mut edit = ChannelEdit::read(&doc, b)?;
        put_key(cx, &mut edit, &e, "rotation", local, *r)?;
        edit.stage(cx, &mut changes)?;
        keyed.push(json!({ "boneId": b.as_str(), "rotation": r }));
        edits.push((data, edit));
    }
    changes.stage(cx)?;
    for (data, edit) in &edits {
        emit_changed(cx, data, edit);
    }
    Ok(ReachResult { keyed, reached, error })
}

//! The bone tools in the gesture kernel (05 §13.4: "All bone tools act in the Camera view"; design note M6-design-bones
//! §6; M6 C6.3a step 4). One press with a recorded grab and one release command (or batch) each, as the scene tools.
//!
//! - **Bone creator:** press-drag-release makes a bone from the press (root) to the release (tip); chained to the
//!   selected bone (its root at that bone's tip) unless the new-chain modifier is held (interim: the alternate modifier,
//!   as SI-237). With no skeleton active and a drawing or image element selected, a skeleton is made first, placed at
//!   that element's level, the element in its skin group, in one batch (one undo step).
//! - **Bone setup** edits rest values (`anim.bone.rest.set`); **Bone manipulator** keys the pose at the current frame
//!   (`anim.bone.pose.set`, skeleton-space rotation). Their handles: the body rotates the bone about its root; the round
//!   tip handle sets length and rotation; the square root handle (root bones only) moves it.
//! - **Natural movement:** inverse drags a tip with CCD (`anim.bone.reach.apply {mode: "ik"}`); forward rotates a bone
//!   with follow-through (`{mode: "fk", rotationDelta}`).
//! - **Bone influence:** an elliptical zone's radii, or a custom region's vertices (`anim.bone.influence.set`).
//! - **Bone parent:** a drag from a bone onto another makes its chain the target's child; onto empty space, a root bone
//!   (`anim.bone.parent.set`).
//!
//! Every pick uses the bones' points the scene answer's `staging.bones` carries (`docs/canvas-format.md` §19.6): each
//! bone's root and tip at the frame, through the skeleton's plane.

use serde_json::{Value, json};
use tt_anim::num;
use tt_model::Id;
use tt_model::entities::element::{ElementType, InfluenceType};
use tt_registry::CommandError;

use crate::camera_view::{self, Chain, Matrix};
use crate::commands::anim_bone;
use crate::commands::anim_common::evaluator;
use crate::cx::Cx;
use crate::gesture::{HANDLE_PX, Mods};
use crate::shell::Point;

/// The pick distance of a bone's body and tip, view pixels (05 §3.5).
const PICK_PX: f64 = 4.0;
/// Drawing units per field.
const DU: f64 = 100.0;

/// What a bone tool's press grabbed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BoneGrab {
    /// The Bone creator's press point.
    Create,
    /// A root bone's square root handle.
    Root { bone: Id },
    /// A bone's round tip handle (or its tip).
    Tip { bone: Id },
    /// A bone's body.
    Body { bone: Id },
    /// An elliptical zone's length radius handle.
    ZoneLength { bone: Id },
    /// An elliptical zone's width radius handle.
    ZoneWidth { bone: Id },
    /// A custom region's vertex.
    RegionVertex { bone: Id, index: usize },
    /// Nothing.
    Empty,
}

impl BoneGrab {
    /// The press's answer for the window.
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::Create => json!({ "kind": "bone", "part": "create" }),
            Self::Root { bone } => json!({ "kind": "bone", "part": "root", "boneId": bone.as_str() }),
            Self::Tip { bone } => json!({ "kind": "bone", "part": "tip", "boneId": bone.as_str() }),
            Self::Body { bone } => json!({ "kind": "bone", "part": "body", "boneId": bone.as_str() }),
            Self::ZoneLength { bone } => json!({ "kind": "bone", "part": "zoneLength", "boneId": bone.as_str() }),
            Self::ZoneWidth { bone } => json!({ "kind": "bone", "part": "zoneWidth", "boneId": bone.as_str() }),
            Self::RegionVertex { bone, index } => {
                json!({ "kind": "bone", "part": "regionVertex", "boneId": bone.as_str(), "index": index })
            }
            Self::Empty => json!({ "kind": "empty" }),
        }
    }
}

/// One bone as the Camera view shows it at the frame.
#[derive(Debug, Clone)]
pub(crate) struct BoneView {
    pub bone: Id,
    pub parent: Option<Id>,
    /// Root and tip, view pixels.
    pub root: Point,
    pub tip: Point,
    /// Skeleton space (fields) → view pixels.
    pub to_view: Matrix,
    /// Whether a press may grab it (ruling F-117 items 1 and 2): not locked, itself or above it (04 line 72: "A locked
    /// element cannot be selected or edited in the scene-planning views"), and inside its own range at the frame (a key
    /// can be set there, 05 §19.1.4). A bone outside its range is still drawn: its held values act on the skin.
    pub pickable: bool,
}

/// Whether `id` or any node above it in its scene tree passes `test` (a lock, a hidden flag, inherited down).
fn up_the_tree(
    doc: &tt_model::document::Document,
    id: &Id,
    test: impl Fn(&tt_model::entities::element::Element) -> bool,
) -> bool {
    let Some(tree) = doc.scene_of(id).and_then(|s| doc.scene(s)).map(|s| s.tree()) else { return false };
    let parents = tt_anim::hierarchy::parents(tree);
    let mut at = Some(id.clone());
    while let Some(n) = at {
        if doc.element(&n).is_some_and(&test) {
            return true;
        }
        at = parents.get(&n).cloned().flatten();
    }
    false
}

/// A bone that cannot be edited in the scene views: locked itself, or its skeleton locked (04 line 72; ruling F-117 item
/// 1: "a bone under a locked skeleton"). 04 §10.4 makes the lock per element and does not pass it to children, so a
/// peg above the skeleton, or a parent bone, locks nothing else (ruling F-120 item 1).
fn locked_here(doc: &tt_model::document::Document, id: &Id) -> bool {
    let locked = |x: &Id| doc.element(x).is_some_and(|e| *e.locked());
    locked(id) || anim_bone::skeleton_above(doc, id).is_some_and(|s| locked(&s))
}

/// Whether a natural-movement gesture from `bone` would rotate a locked bone (F-120 item 1: no gesture edits a locked
/// node): the inverse tool turns the chain from the bone toward its root, the forward tool the bone's descendants.
fn moves_a_locked_bone(doc: &tt_model::document::Document, tool: &str, bone: &Id) -> bool {
    match tool {
        "boneInverse" => {
            let mut at = anim_bone::parent_bone(doc, bone);
            while let Some(b) = at {
                if locked_here(doc, &b) {
                    return true;
                }
                at = anim_bone::parent_bone(doc, &b);
            }
            false
        }
        "boneForward" => {
            let Some(tree) = doc.scene_of(bone).and_then(|s| doc.scene(s)).map(|s| s.tree()) else { return false };
            tt_anim::hierarchy::descendants(tree, bone).iter().any(|d| locked_here(doc, d))
        }
        _ => false,
    }
}

/// A skeleton's plane: its drawing units → view pixels (`None` behind the camera).
fn skeleton_to_view(cx: &Cx, chain: &Chain, skeleton: &Id) -> Result<Option<Matrix>, CommandError> {
    camera_view::element_to_view(cx, chain, skeleton)
}

/// Skeleton-space fields → view pixels, through the plane `m` (drawing units → view pixels).
fn sk_to_view(m: &Matrix, p: [f64; 2]) -> Point {
    camera_view::apply(m, Point { x: p[0] * DU, y: p[1] * DU })
}

/// View pixels → skeleton-space fields, through the inverse of the plane `m`.
fn view_to_sk(m: &Matrix, v: Point) -> Option<[f64; 2]> {
    let inv = camera_view::invert(m)?;
    let q = camera_view::apply(&inv, v);
    Some([q.x / DU, q.y / DU])
}

/// Whether node `id` is shown in the scene views (ruling F-117 item 2; 04 line 71: "A hidden element is not drawn in
/// the scene-planning views"): visible in the scene itself and every node above it, or kept visible by its selection
/// with *selection always visible* on, as the Camera view's entries are (02 §10.7; ruling D-85 item 1).
fn shown_in_scene(cx: &Cx, doc: &tt_model::document::Document, id: &Id) -> bool {
    if !up_the_tree(doc, id, |e| !*e.visible_in_scene()) {
        return true;
    }
    let keep = crate::commands::anim_display::selection_display(cx).keep_selection_visible;
    keep && ["timeline", "xsheet", "staging"]
        .iter()
        .flat_map(|c| cx.app().selection_list(c).iter())
        .any(|k| k == id.as_str())
}

/// The scene's skeletons whose bones are shown (05 §13.6 *show bones*; shown in the scene, F-117 item 2), in the
/// scene's element order.
pub(crate) fn shown_skeletons(cx: &Cx, chain: &Chain) -> Result<Vec<Id>, CommandError> {
    let doc = cx.document()?;
    Ok(doc
        .elements()
        .filter(|e| *e.element_type() == ElementType::Skeleton)
        .filter(|e| e.skeleton().as_ref().is_none_or(|s| s.show_bones))
        .filter(|e| doc.scene_of(e.id()) == Some(&chain.scene))
        .filter(|e| shown_in_scene(cx, doc, e.id()))
        .map(|e| e.id().clone())
        .collect())
}

/// Every shown bone at the chain's frame, in view pixels, skeleton by skeleton, depth first.
pub(crate) fn bones_in_view(cx: &Cx, chain: &Chain) -> Result<Vec<BoneView>, CommandError> {
    let doc = cx.document()?.clone();
    let mut ev = evaluator(&doc, "reading the bones");
    let f = f64::from(chain.frame);
    let mut out = Vec::new();
    for skeleton in shown_skeletons(cx, chain)? {
        let Some(m) = skeleton_to_view(cx, chain, &skeleton)? else { continue };
        let (group, _) = anim_bone::groups(&doc, &skeleton)?;
        for bone in anim_bone::bone_order(&doc, &group)? {
            if !shown_in_scene(cx, &doc, &bone) {
                continue;
            }
            let in_range =
                crate::commands::anim_common::data_of(&doc, &bone, &mut crate::commands::timing::Budget::new("bones"))
                    .is_ok_and(|d| crate::commands::anim_common::key_frame(&d, f).is_ok());
            let (r, a, l) = anim_bone::current_frame(&doc, &mut ev, &bone, f)?;
            let tip = [r[0] + l * num::cos_deg(a), r[1] + l * num::sin_deg(a)];
            out.push(BoneView {
                parent: anim_bone::parent_bone(&doc, &bone),
                root: sk_to_view(&m, r),
                tip: sk_to_view(&m, tip),
                to_view: m,
                pickable: in_range && !locked_here(&doc, &bone),
                bone,
            });
        }
    }
    Ok(out)
}

fn dist(a: Point, b: Point) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

fn segment_dist(p: Point, a: Point, b: Point) -> f64 {
    tt_anim::skin::segment_distance([p.x, p.y], [a.x, a.y], [b.x, b.y])
}

/// The first selected bone (the staging selection).
fn selected_bone(cx: &Cx) -> Option<Id> {
    let doc = cx.document().ok()?;
    crate::scene_gesture::selected(cx)
        .into_iter()
        .find(|id| doc.element(id).is_some_and(|e| *e.element_type() == ElementType::Bone))
}

/// An elliptical zone's handles in view pixels: the length radius on the bone's axis, the width radius across it, from
/// the rest midpoint (the zone is in rest space, 05 §13.3), or a custom region's vertices.
/// A bone's zone outline in its skeleton's space (fields): an elliptical zone sampled at [`ZONE_SAMPLES`] points about
/// the rest segment's middle, or a custom region's vertices; `None` for an infinite zone.
///
/// # Errors
/// The rest frame's refusals.
fn zone_outline(doc: &tt_model::document::Document, bone: &Id) -> Result<Option<Vec<[f64; 2]>>, CommandError> {
    let Some(influence) = doc.element(bone).and_then(|e| e.bone().clone()).map(|b| b.influence) else {
        return Ok(None);
    };
    if influence.influence_type != InfluenceType::Elliptical {
        return Ok(None);
    }
    if let Some(region) = influence.region.as_ref().filter(|r| r.len() >= 3) {
        return Ok(Some(region.iter().map(|q| [q.x, q.y]).collect()));
    }
    let (rr, ra, rl) = anim_bone::rest_frame(doc, bone)?;
    let (c, s) = (num::cos_deg(ra), num::sin_deg(ra));
    let mid = [rr[0] + rl / 2.0 * c, rr[1] + rl / 2.0 * s];
    Ok(Some(
        (0..ZONE_SAMPLES)
            .map(|k| {
                let t = 360.0 * f64::from(k) / f64::from(ZONE_SAMPLES);
                let (x, y) = (influence.length_radius * num::cos_deg(t), influence.width_radius * num::sin_deg(t));
                [mid[0] + x * c - y * s, mid[1] + x * s + y * c]
            })
            .collect(),
    ))
}

fn zone_handles(cx: &Cx, bone: &Id, m: &Matrix) -> Result<Vec<(BoneGrab, Point)>, CommandError> {
    let doc = cx.document()?;
    let Some(block) = doc.element(bone).and_then(|e| e.bone().clone()) else { return Ok(Vec::new()) };
    if block.influence.influence_type != InfluenceType::Elliptical {
        return Ok(Vec::new());
    }
    if let Some(region) = block.influence.region.as_ref().filter(|r| r.len() >= 3) {
        return Ok(region
            .iter()
            .enumerate()
            .map(|(i, q)| (BoneGrab::RegionVertex { bone: bone.clone(), index: i }, sk_to_view(m, [q.x, q.y])))
            .collect());
    }
    let (r, a, l) = anim_bone::rest_frame(doc, bone)?;
    let (c, s) = (num::cos_deg(a), num::sin_deg(a));
    let mid = [r[0] + l / 2.0 * c, r[1] + l / 2.0 * s];
    let (lr, wr) = (block.influence.length_radius, block.influence.width_radius);
    Ok(vec![
        (BoneGrab::ZoneLength { bone: bone.clone() }, sk_to_view(m, [mid[0] + lr * c, mid[1] + lr * s])),
        (BoneGrab::ZoneWidth { bone: bone.clone() }, sk_to_view(m, [mid[0] - wr * s, mid[1] + wr * c])),
    ])
}

/// The bone tool `tool`'s grab at view point `v` of the Camera view `chain`: the active tool's handles of the selected
/// bone, then any bone's tip, then its body; the Bone creator always grabs its press point.
pub(crate) fn press(cx: &Cx, chain: &Chain, tool: &str, v: Point) -> Result<BoneGrab, CommandError> {
    if tool == "boneCreate" {
        return Ok(BoneGrab::Create);
    }
    let bones = bones_in_view(cx, chain)?;
    if let Some(sel) = selected_bone(cx)
        && let Some(b) = bones.iter().find(|b| b.bone == sel && b.pickable)
    {
        match tool {
            "boneSetup" | "boneManipulate" => {
                if b.parent.is_none() && dist(b.root, v) <= HANDLE_PX {
                    return Ok(BoneGrab::Root { bone: sel });
                }
                if dist(b.tip, v) <= HANDLE_PX {
                    return Ok(BoneGrab::Tip { bone: sel });
                }
            }
            "boneInfluence" => {
                if let Some((g, _)) =
                    zone_handles(cx, &sel, &b.to_view)?.into_iter().find(|(_, at)| dist(*at, v) <= HANDLE_PX)
                {
                    return Ok(g);
                }
            }
            _ => {}
        }
    }
    let doc = cx.document()?;
    let grabbable = |b: &BoneView| b.pickable && !moves_a_locked_bone(doc, tool, &b.bone);
    if let Some(b) = bones.iter().find(|b| grabbable(b) && dist(b.tip, v) <= PICK_PX) {
        return Ok(BoneGrab::Tip { bone: b.bone.clone() });
    }
    if let Some(b) = bones.iter().find(|b| grabbable(b) && segment_dist(v, b.root, b.tip) <= PICK_PX) {
        return Ok(BoneGrab::Body { bone: b.bone.clone() });
    }
    Ok(BoneGrab::Empty)
}

/// The bone tools' furniture (form 1.9, `docs/canvas-format.md` §19.6; design note 13 §1.3): with a bone tool active
/// and a pickable bone selected, the handles a press grabs, at the points it grabs them (the furniture rule):
/// `boneRoot` (a root bone's square handle) and `boneTip` (the round tip handle) for Bone setup and the manipulator;
/// `zoneLength`, `zoneWidth` or each `regionVertex` (`index` its place) for Bone influence. The box is the bone's
/// segment box, view pixels; for Bone influence the zone's bounding box (05 line 976: "shows its zone with a bounding
/// box and handles"; ruling F-131 item 4), the segment's for an infinite zone. `None` for another tool or without such
/// a bone.
///
/// # Errors
/// The evaluator's refusals.
pub(crate) fn furniture(cx: &Cx, chain: &Chain) -> Result<Option<crate::scene_gesture::Furniture>, CommandError> {
    use crate::scene_gesture::{Furniture, HandleAt};
    let tool = cx.ui().shell().scene_tool.clone();
    if !matches!(tool.as_str(), "boneSetup" | "boneManipulate" | "boneInfluence" | "scale") {
        return Ok(None);
    }
    let Some(sel) = selected_bone(cx) else { return Ok(None) };
    let bones = bones_in_view(cx, chain)?;
    let Some(b) = bones.iter().find(|b| b.bone == sel && b.pickable) else { return Ok(None) };
    let handle = |kind: &str, index: usize, at: Point| HandleAt { kind: kind.to_owned(), index, at: [at.x, at.y] };
    let mut handles = Vec::new();
    if tool == "boneInfluence" {
        for (g, at) in zone_handles(cx, &sel, &b.to_view)? {
            match g {
                BoneGrab::ZoneLength { .. } => handles.push(handle("zoneLength", 0, at)),
                BoneGrab::ZoneWidth { .. } => handles.push(handle("zoneWidth", 0, at)),
                BoneGrab::RegionVertex { index, .. } => handles.push(handle("regionVertex", index, at)),
                _ => {}
            }
        }
    } else if tool == "scale" {
        // 05 line 440: the Scale tool on a bone grabs its tip only.
        handles.push(handle("boneTip", 0, b.tip));
    } else {
        if b.parent.is_none() {
            handles.push(handle("boneRoot", 0, b.root));
        }
        handles.push(handle("boneTip", 0, b.tip));
    }
    let mut bbox = [b.root.x.min(b.tip.x), b.root.y.min(b.tip.y), b.root.x.max(b.tip.x), b.root.y.max(b.tip.y)];
    if tool == "boneInfluence"
        && let Some(outline) = zone_outline(cx.document()?, &sel)?
    {
        let pts: Vec<Point> = outline.into_iter().map(|q| sk_to_view(&b.to_view, q)).collect();
        bbox = pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, q| {
            [a[0].min(q.x), a[1].min(q.y), a[2].max(q.x), a[3].max(q.y)]
        });
    }
    Ok(Some(Furniture { tool: format!("scene:{tool}"), bbox, handles, pivot: None, circle: None }))
}

/// The Scale tool's press on a selected bone (05 line 440; F-114): its tip handle, when the press is on it; `None`
/// otherwise (the Scale tool's own furniture, or nothing).
///
/// # Errors
/// The evaluator's refusals.
pub(crate) fn scale_press(cx: &Cx, chain: &Chain, v: Point) -> Result<Option<BoneGrab>, CommandError> {
    let Some(sel) = selected_bone(cx) else { return Ok(None) };
    let bones = bones_in_view(cx, chain)?;
    Ok(bones
        .iter()
        .find(|b| b.bone == sel && b.pickable && dist(b.tip, v) <= HANDLE_PX)
        .map(|b| BoneGrab::Tip { bone: b.bone.clone() }))
}

/// The angle of `p` seen from `c`, degrees from +X (skeleton space).
fn angle(c: [f64; 2], p: [f64; 2]) -> f64 {
    num::atan2_deg(p[1] - c[1], p[0] - c[0])
}

/// A skeleton and two points in its space (fields).
type SkeletonPoints = (Id, [f64; 2], [f64; 2]);

/// A bone's skeleton plane and its point at view points `p0` and `pn`.
fn points(cx: &Cx, chain: &Chain, bone: &Id, p0: Point, pn: Point) -> Result<Option<SkeletonPoints>, CommandError> {
    let doc = cx.document()?;
    let Some(skeleton) = anim_bone::skeleton_above(doc, bone) else { return Ok(None) };
    let Some(m) = skeleton_to_view(cx, chain, &skeleton)? else { return Ok(None) };
    let (Some(a), Some(b)) = (view_to_sk(&m, p0), view_to_sk(&m, pn)) else { return Ok(None) };
    Ok(Some((skeleton, a, b)))
}

/// A bone tool's drag: from `p0` to `pn` (view pixels), the modifiers held, and whether it was a click.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoneDrag {
    pub p0: Point,
    pub pn: Point,
    pub mods: Mods,
    pub is_click: bool,
}

/// A bone tool's click (ruling F-131 item 2): selects the bone under the press as the scene tools' click selects
/// content (05 line 397): the staging selection replaced by it, or with the extend modifier the bone toggled in it. The
/// bone is the one the press grabbed, else the pickable bone whose tip, then body, is under the press (the Bone
/// creator's click, or a natural-movement press a locked bone refused: selecting edits nothing). A click in empty space
/// clears the staging selection, or with the extend modifier changes nothing. A selection is no undo step. Through
/// [`crate::scene_gesture::view_selection`]: the Timeline's rows follow, and a selected bone is made current (its
/// properties shown; F-138 item 2).
///
/// # Errors
/// The overlay's refusals.
fn click(cx: &Cx, chain: &Chain, grab: &BoneGrab, p0: Point, mods: Mods) -> Result<Vec<(String, Value)>, CommandError> {
    let bone = match grab {
        BoneGrab::Root { bone }
        | BoneGrab::Tip { bone }
        | BoneGrab::Body { bone }
        | BoneGrab::ZoneLength { bone }
        | BoneGrab::ZoneWidth { bone }
        | BoneGrab::RegionVertex { bone, .. } => Some(bone.clone()),
        BoneGrab::Create | BoneGrab::Empty => {
            let bones = bones_in_view(cx, chain)?;
            bones
                .iter()
                .find(|b| b.pickable && dist(b.tip, p0) <= PICK_PX)
                .or_else(|| bones.iter().find(|b| b.pickable && segment_dist(p0, b.root, b.tip) <= PICK_PX))
                .map(|b| b.bone.clone())
        }
    };
    let ids: Vec<String> = bone.map(|b| b.as_str().to_owned()).into_iter().collect();
    if mods.constrain && ids.is_empty() {
        return Ok(Vec::new());
    }
    let mode = if mods.constrain { "toggle" } else { "replace" };
    // F-138 item 2 (05 line 396): selected in the Timeline too and made current, as the scene tools' click.
    let clicked = ids.first().cloned();
    Ok(crate::scene_gesture::view_selection(cx, ids, mode, clicked.as_deref()))
}

/// The release command(s) of a bone tool's drag; a click selects ([`click`]).
pub(crate) fn commands(
    cx: &Cx,
    chain: &Chain,
    tool: &str,
    grab: &BoneGrab,
    drag: BoneDrag,
) -> Result<Vec<(String, Value)>, CommandError> {
    let BoneDrag { p0, pn, mods, is_click } = drag;
    if is_click {
        return click(cx, chain, grab, p0, mods);
    }
    let doc = cx.document()?.clone();
    let frame = chain.frame;
    let one = |c: &str, v: Value| Ok(vec![(c.to_owned(), v)]);
    match (tool, grab) {
        ("boneCreate", BoneGrab::Create) => create(cx, chain, p0, pn, mods),
        ("boneSetup", BoneGrab::Root { bone } | BoneGrab::Tip { bone } | BoneGrab::Body { bone }) => {
            let Some((_, a, b)) = points(cx, chain, bone, p0, pn)? else { return Ok(Vec::new()) };
            let (r, dir, _) = anim_bone::rest_frame(&doc, bone)?;
            let parent_dir = anim_bone::parent_bone(&doc, bone)
                .map(|p| anim_bone::rest_frame(&doc, &p).map(|(_, d, _)| d))
                .transpose()?
                .unwrap_or(0.0);
            match grab {
                BoneGrab::Root { .. } => one(
                    "anim.bone.rest.set",
                    json!({ "boneId": bone.as_str(), "x": r[0] + b[0] - a[0], "y": r[1] + b[1] - a[1] }),
                ),
                BoneGrab::Tip { .. } => {
                    let length = ((b[0] - r[0]).powi(2) + (b[1] - r[1]).powi(2)).sqrt();
                    one(
                        "anim.bone.rest.set",
                        json!({ "boneId": bone.as_str(), "rotation": angle(r, b) - parent_dir, "length": length }),
                    )
                }
                _ => one(
                    "anim.bone.rest.set",
                    json!({ "boneId": bone.as_str(), "rotation": dir + angle(r, b) - angle(r, a) - parent_dir }),
                ),
            }
        }
        ("boneManipulate", BoneGrab::Root { bone } | BoneGrab::Tip { bone } | BoneGrab::Body { bone }) => {
            let Some((_, a, b)) = points(cx, chain, bone, p0, pn)? else { return Ok(Vec::new()) };
            let mut ev = evaluator(&doc, "posing a bone");
            let (r, dir, _) = anim_bone::current_frame(&doc, &mut ev, bone, f64::from(frame))?;
            let pose = match grab {
                BoneGrab::Root { .. } => {
                    json!({ "boneId": bone.as_str(), "x": r[0] + b[0] - a[0], "y": r[1] + b[1] - a[1] })
                }
                BoneGrab::Tip { .. } => json!({
                    "boneId": bone.as_str(),
                    "rotation": angle(r, b),
                    "length": ((b[0] - r[0]).powi(2) + (b[1] - r[1]).powi(2)).sqrt(),
                }),
                _ => json!({ "boneId": bone.as_str(), "rotation": dir + angle(r, b) - angle(r, a) }),
            };
            one("anim.bone.pose.set", json!({ "frame": frame, "bones": [pose], "rotationSpace": "skeleton" }))
        }
        // 05 line 440: Scale on a bone "changes only that bone's length (`bone.length`); children keep their length and
        // follow the moved tip": the drag's reach along the bone's direction at the frame.
        ("scale", BoneGrab::Tip { bone }) => {
            let Some((_, _, b)) = points(cx, chain, bone, p0, pn)? else { return Ok(Vec::new()) };
            let mut ev = evaluator(&doc, "scaling a bone");
            let (r, dir, _) = anim_bone::current_frame(&doc, &mut ev, bone, f64::from(frame))?;
            let along = (b[0] - r[0]) * num::cos_deg(dir) + (b[1] - r[1]) * num::sin_deg(dir);
            one(
                "anim.bone.pose.set",
                json!({ "frame": frame, "bones": [{ "boneId": bone.as_str(), "length": along.max(0.011) }] }),
            )
        }
        ("boneInverse", BoneGrab::Tip { bone } | BoneGrab::Body { bone }) => {
            let Some((_, _, b)) = points(cx, chain, bone, p0, pn)? else { return Ok(Vec::new()) };
            one(
                "anim.bone.reach.apply",
                json!({ "boneId": bone.as_str(), "frame": frame, "mode": "ik", "target": { "x": b[0], "y": b[1] } }),
            )
        }
        ("boneForward", BoneGrab::Tip { bone } | BoneGrab::Body { bone }) => {
            let Some((_, a, b)) = points(cx, chain, bone, p0, pn)? else { return Ok(Vec::new()) };
            let mut ev = evaluator(&doc, "rotating a bone");
            let (r, _, _) = anim_bone::current_frame(&doc, &mut ev, bone, f64::from(frame))?;
            let mut delta = angle(r, b) - angle(r, a);
            if delta > 180.0 {
                delta -= 360.0;
            } else if delta <= -180.0 {
                delta += 360.0;
            }
            one(
                "anim.bone.reach.apply",
                json!({ "boneId": bone.as_str(), "frame": frame, "mode": "fk", "rotationDelta": delta }),
            )
        }
        ("boneInfluence", BoneGrab::ZoneLength { bone } | BoneGrab::ZoneWidth { bone }) => {
            let Some((_, _, b)) = points(cx, chain, bone, p0, pn)? else { return Ok(Vec::new()) };
            let (r, dir, l) = anim_bone::rest_frame(&doc, bone)?;
            let (c, s) = (num::cos_deg(dir), num::sin_deg(dir));
            let (dx, dy) = (b[0] - (r[0] + l / 2.0 * c), b[1] - (r[1] + l / 2.0 * s));
            let (along, across) = ((dx * c + dy * s).abs(), (-dx * s + dy * c).abs());
            match grab {
                BoneGrab::ZoneLength { .. } => {
                    one("anim.bone.influence.set", json!({ "boneId": bone.as_str(), "lengthRadius": along }))
                }
                _ => one("anim.bone.influence.set", json!({ "boneId": bone.as_str(), "widthRadius": across })),
            }
        }
        ("boneInfluence", BoneGrab::RegionVertex { bone, index }) => {
            let Some((_, _, b)) = points(cx, chain, bone, p0, pn)? else { return Ok(Vec::new()) };
            let Some(region) = doc.element(bone).and_then(|e| e.bone().clone()).and_then(|bl| bl.influence.region)
            else {
                return Ok(Vec::new());
            };
            let path: Vec<Value> = region
                .iter()
                .enumerate()
                .map(|(i, q)| if i == *index { json!({ "x": b[0], "y": b[1] }) } else { json!({ "x": q.x, "y": q.y }) })
                .collect();
            one("anim.bone.influence.set", json!({ "boneId": bone.as_str(), "regionPath": path }))
        }
        ("boneParent", BoneGrab::Tip { bone } | BoneGrab::Body { bone }) => {
            // Dropped onto another bone of the same skeleton: its chain becomes that bone's child; onto empty space, a root
            // (05 line 977). A release on the dragged bone itself is not empty space and sends nothing; on one of its
            // descendants the command's `anim.hierarchyCycle` is what the person sees; on a locked bone (or one under a
            // locked node) nothing is sent: it cannot be edited (ruling F-117 items 1 and 3).
            let hit = bones_in_view(cx, chain)?
                .into_iter()
                .find(|b| dist(b.tip, pn) <= PICK_PX || segment_dist(pn, b.root, b.tip) <= PICK_PX);
            if let Some(b) = &hit
                && (&b.bone == bone || locked_here(cx.document()?, &b.bone))
            {
                return Ok(Vec::new());
            }
            let target = hit.map(|b| b.bone);
            one(
                "anim.bone.parent.set",
                json!({ "boneId": bone.as_str(), "parentBoneId": target.map(|t| t.as_str().to_owned()) }),
            )
        }
        _ => Ok(Vec::new()),
    }
}

/// The Bone creator's release (05 §13.4).
fn create(cx: &Cx, chain: &Chain, p0: Point, pn: Point, mods: Mods) -> Result<Vec<(String, Value)>, CommandError> {
    let doc = cx.document()?.clone();
    let selection = crate::scene_gesture::selected(cx);
    let current = cx.app().element.clone();
    // The active skeleton: that of the selected (or current) bone or skin element (design note 11 §6).
    let active = selection
        .iter()
        .chain(current.iter())
        .find_map(|id| anim_bone::skeleton_above(&doc, id).map(|s| (s, id.clone())));
    if let Some((skeleton, from)) = active {
        let Some(m) = skeleton_to_view(cx, chain, &skeleton)? else { return Ok(Vec::new()) };
        let (Some(a), Some(b)) = (view_to_sk(&m, p0), view_to_sk(&m, pn)) else { return Ok(Vec::new()) };
        let chained = !mods.alternate && doc.element(&from).is_some_and(|e| *e.element_type() == ElementType::Bone);
        let params = if chained {
            // The gesture is drawn at the frame's pose, the bone made in rest space (its rest relative to its parent's
            // rest direction): the release point is taken relative to the parent's frame now and put in its rest frame,
            // so the new (unkeyed) bone shows its tip at the release point.
            let mut ev = evaluator(&doc, "making a bone");
            let (pr, pa, pl) = anim_bone::current_frame(&doc, &mut ev, &from, f64::from(chain.frame))?;
            let ptip = [pr[0] + pl * num::cos_deg(pa), pr[1] + pl * num::sin_deg(pa)];
            let rel = angle(ptip, b) - pa;
            let length = ((b[0] - ptip[0]).powi(2) + (b[1] - ptip[1]).powi(2)).sqrt();
            let (rr, ra, rl) = anim_bone::rest_frame(&doc, &from)?;
            let rtip = [rr[0] + rl * num::cos_deg(ra), rr[1] + rl * num::sin_deg(ra)];
            let tip = [rtip[0] + length * num::cos_deg(ra + rel), rtip[1] + length * num::sin_deg(ra + rel)];
            json!({ "skeletonId": skeleton.as_str(), "parentBoneId": from.as_str(), "tip": { "x": tip[0], "y": tip[1] } })
        } else {
            json!({ "skeletonId": skeleton.as_str(), "root": { "x": a[0], "y": a[1] }, "tip": { "x": b[0], "y": b[1] } })
        };
        return Ok(vec![("anim.bone.create".to_owned(), params)]);
    }
    // No skeleton active: a selected drawing or image element gets one, placed at its level, the element in the skin,
    // then the bone, in one batch (05 §13.4).
    let Some(skin) = selection.iter().find(|id| {
        doc.element(id).is_some_and(|e| matches!(e.element_type(), ElementType::Drawing | ElementType::Image))
    }) else {
        return Ok(Vec::new());
    };
    let parent = doc
        .scene_of(skin)
        .and_then(|s| doc.scene(s))
        .and_then(|sc| tt_anim::hierarchy::parents(sc.tree()).get(skin).cloned().flatten());
    let plane = match &parent {
        Some(p) => camera_view::element_to_view(cx, chain, p)?,
        None => crate::commands::render_list::plane_to_pixel(&chain.view, &tt_anim::matrix::Mat4::IDENTITY)
            .map(|a| camera_view::compose(&chain.output_to_view, &a.0)),
    };
    let Some(m) = plane else { return Ok(Vec::new()) };
    let (Some(a), Some(b)) = (view_to_sk(&m, p0), view_to_sk(&m, pn)) else { return Ok(Vec::new()) };
    let scene = doc.scene(&chain.scene).map(|s| s.name().clone()).unwrap_or_default();
    let taken = |n: &str| doc.elements().any(|e| doc.scene_of(e.id()) == Some(&chain.scene) && e.name() == n);
    let name = (1..).map(|i| format!("Skeleton {i}")).find(|n| !taken(n)).unwrap_or_else(|| "Skeleton".to_owned());
    let mut create = json!({ "name": name, "skinIds": [skin.as_str()] });
    if let Some(p) = &parent {
        create["parentId"] = json!(p.as_str());
    }
    let reference = format!("scene:{}/element:{}", json!(scene), json!(name));
    Ok(vec![
        ("anim.skeleton.create".to_owned(), create),
        (
            "anim.bone.create".to_owned(),
            json!({ "skeletonId": reference, "root": { "x": a[0], "y": a[1] }, "tip": { "x": b[0], "y": b[1] } }),
        ),
    ])
}

/// One bone of the overlay (`docs/canvas-format.md` §19.6), camera output pixels.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BoneAt {
    pub bone_id: String,
    pub parent_bone_id: Option<String>,
    pub root: [f64; 2],
    pub tip: [f64; 2],
    pub selected: bool,
}

/// An elliptical bone's zone of influence (the ellipse sampled, or the custom region), camera output pixels.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ZoneAt {
    pub bone_id: String,
    pub points: Vec<[f64; 2]>,
}

/// One shown skeleton's bones, root marker and zones (§19.6).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkeletonBones {
    pub skeleton_id: String,
    /// The skeleton's bone colour (05 §13.6), else the interface preference `interface.elementColours.bone`, RGBA8.
    pub colour: [u8; 4],
    pub root_marker: Option<[f64; 2]>,
    pub bones: Vec<BoneAt>,
    pub zones: Vec<ZoneAt>,
}

/// Points of an ellipse's outline.
const ZONE_SAMPLES: u32 = 32;

/// The Camera view's bone overlay (§19.6): each shown skeleton's bones at the chain's frame, its root marker when *show
/// root* is on, and its elliptical zones (rest space) when *show influence* or the envelope display option is on; with
/// the Bone influence tool active, the selected bone's zone whatever they say (05 line 976; ruling F-131 item 4). The
/// same points the bone tools pick from ([`bones_in_view`] maps them to view pixels).
pub(crate) fn overlay(cx: &Cx, chain: &Chain, envelopes: bool) -> Result<Vec<SkeletonBones>, CommandError> {
    let doc = cx.document()?.clone();
    let mut ev = evaluator(&doc, "drawing the bones");
    let f = f64::from(chain.frame);
    let selected: Vec<Id> = crate::scene_gesture::selected(cx);
    let influence_tool = cx.ui().shell().scene_tool == "boneInfluence";
    let tool_bone = if influence_tool { selected_bone(cx) } else { None };
    let out_pt = |m: &Matrix, p: [f64; 2]| {
        let q = sk_to_view(m, p);
        [q.x, q.y]
    };
    let mut out = Vec::new();
    for skeleton in shown_skeletons(cx, chain)? {
        let Some(m) = camera_view::element_to_output(cx, chain, &skeleton)? else { continue };
        let block = doc.element(&skeleton).and_then(|e| *e.skeleton());
        let (group, _) = anim_bone::groups(&doc, &skeleton)?;
        let mut bones = Vec::new();
        let mut zones = Vec::new();
        for bone in anim_bone::bone_order(&doc, &group)? {
            if !shown_in_scene(cx, &doc, &bone) {
                continue;
            }
            let (r, a, l) = anim_bone::current_frame(&doc, &mut ev, &bone, f)?;
            let tip = [r[0] + l * num::cos_deg(a), r[1] + l * num::sin_deg(a)];
            bones.push(BoneAt {
                bone_id: bone.as_str().to_owned(),
                parent_bone_id: anim_bone::parent_bone(&doc, &bone).map(|p| p.as_str().to_owned()),
                root: out_pt(&m, r),
                tip: out_pt(&m, tip),
                selected: selected.contains(&bone),
            });
            let show_zone = envelopes || block.is_some_and(|b| b.show_influence) || tool_bone.as_ref() == Some(&bone);
            if !show_zone {
                continue;
            }
            let Some(outline) = zone_outline(&doc, &bone)? else { continue };
            let points = outline.into_iter().map(|q| out_pt(&m, q)).collect();
            zones.push(ZoneAt { bone_id: bone.as_str().to_owned(), points });
        }
        let colour = block.and_then(|b| b.bone_colour).map(|c| c.channels()).unwrap_or_else(|| {
            cx.pref("interface.elementColours.bone")
                .and_then(|v| v.as_str().and_then(|t| tt_model::value::Colour::parse(t).ok()))
                .map_or([0x7F, 0xA3, 0xC8, 0xFF], |c| c.channels())
        });
        out.push(SkeletonBones {
            skeleton_id: skeleton.as_str().to_owned(),
            colour,
            root_marker: block.filter(|b| b.show_root).map(|_| out_pt(&m, [0.0, 0.0])),
            bones,
            zones,
        });
    }
    Ok(out)
}

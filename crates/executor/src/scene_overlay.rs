//! What the scene views draw beyond the composition (05 §4, §5.6 line 446; M6 C6.1; design note 2 §5): motion paths
//! with their motion points and current-frame indicator, frame markers, pivot paths, peg ghosts, element arms, and the
//! arrow keys' nudge vectors. Built in the kernel for each view in that view's overlay space (camera output pixels in
//! the Camera view, view pixels in the Top and Side views), so the window computes no projection (CV3).
//!
//! **One sampling function** (ruling F-4): every position here is `anim.path.sample`'s
//! ([`crate::commands::anim_eval::sample_point`]): paths, motion points, markers and pivot paths in the parent's space
//! mapped by the parent's world matrix at the frame shown (the path as the Motion tool edits it); ghosts in world space
//! frame by frame (the path the element's origin actually follows, 05 line 373).

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::Serialize;
use tt_anim::eval::Evaluator;
use tt_anim::matrix::Mat4;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::ElementType;
use tt_registry::CommandError;

use crate::commands::anim_common::{eval_error, evaluator};
use crate::commands::anim_eval::{SampleSpace, SampleWhat, sample_point};
use crate::cx::Cx;
use crate::scene_mapping::SceneMapping;
use crate::shell::Point;

/// The most points one list carries per view (design note 2 §5); a longer list is thinned by a stride.
pub(crate) const MAX_POINTS: usize = 10_000;
/// The most samples one path's polyline takes (05 §20 item 8 asks for 64 per segment; capped per path).
const MAX_PATH_SAMPLES: usize = 2_000;

/// A point in the view's overlay space.
pub type At = [f64; 2];

/// A motion point as drawn.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MotionPointAt {
    /// `<channelId>/<pointId>` (as `anim.path.get`).
    pub id: String,
    /// `key` (a filled square) or `control` (a hollow smaller square), 05 line 446.
    pub kind: String,
    /// Its scene frame (a control point's derived passage frame).
    pub frame: f64,
    pub at: At,
}

/// One displayed node's motion path.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PathAt {
    pub node_id: String,
    /// The polyline (the path sampled over the node's range).
    pub points: Vec<At>,
    pub motion_points: Vec<MotionPointAt>,
    /// The node's position at the frame shown (the current-frame indicator, 05 line 447), when in its range.
    pub current: Option<At>,
}

/// A frame marker (05 line 375): pickable, sets the current frame.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MarkerAt {
    pub node_id: String,
    pub frame: u32,
    pub at: At,
}

/// A pivot path (05 line 372).
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PivotPathAt {
    pub node_id: String,
    pub points: Vec<At>,
}

/// A peg ghost (05 line 373): pickable, its drag moves the child's static offset.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GhostAt {
    pub element_id: String,
    pub peg_id: String,
    pub points: Vec<At>,
}

/// Element arms of a peg being rotated (05 line 374).
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArmsAt {
    pub peg_id: String,
    /// The rotation pivot.
    pub from: At,
    /// Each attached element's origin (a handle at each end).
    pub to: Vec<At>,
    /// The attached elements, in the order of `to`.
    pub element_ids: Vec<String>,
}

/// A parent-space delta (fields).
#[derive(Debug, Clone, Copy, Serialize, JsonSchema, PartialEq)]
pub struct Delta {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// The arrow keys' nudge (05 line 350): the selection's first node's parent-space delta for one view pixel right and up.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Nudge {
    pub node_id: String,
    pub right: Delta,
    pub up: Delta,
}

/// Everything of this module for one view.
#[derive(Debug, Clone, Default, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StagingOverlay {
    pub paths: Vec<PathAt>,
    pub markers: Vec<MarkerAt>,
    pub pivot_paths: Vec<PivotPathAt>,
    pub ghosts: Vec<GhostAt>,
    pub arms: Vec<ArmsAt>,
    pub nudge: Option<Nudge>,
    /// The scene tool's furniture over the selection, in view pixels (design note 2 §4).
    pub furniture: Option<crate::scene_gesture::Furniture>,
    /// A list was cut to [`MAX_POINTS`] by a stride (the window knows the picture is thinned).
    pub thinned: bool,
}

/// Places a world point in the view's overlay space: camera output pixels (Camera view), view pixels (Top / Side).
fn place(m: &SceneMapping, p: [f64; 3]) -> Option<At> {
    match m {
        SceneMapping::Camera(c) => crate::camera_view::scene_to_output(c, p).map(|q| [q.x, q.y]),
        SceneMapping::Ortho(o) => {
            let q = o.scene_to_view(p);
            Some([q.x, q.y])
        }
    }
}

fn kind_of(doc: &Document, id: &Id) -> Option<ElementType> {
    doc.element(id).map(|e| *e.element_type())
}

/// An element with visible content (05 §1.4's first row): the "attached elements" of ghosts and arms.
fn content_kind(k: ElementType) -> bool {
    matches!(k, ElementType::Drawing | ElementType::Image | ElementType::Media | ElementType::Annotation)
}

fn has_path(doc: &Document, id: &Id) -> bool {
    doc.element(id).and_then(|e| e.channels().as_ref()).is_some_and(|c| c.contains_key("position"))
}

/// The nodes whose paths are shown (05 line 371): selected nodes, nodes whose path display is on, and with Show all
/// pegs every peg.
pub(crate) fn displayed(cx: &Cx, scene: &Id) -> Vec<Id> {
    let Ok(doc) = cx.document() else { return Vec::new() };
    let mut out: BTreeSet<Id> = cx.app().selection_list("staging").iter().filter_map(|k| Id::parse(k).ok()).collect();
    if let Some(set) = cx.session().timeline.path_display.get(scene.as_str()) {
        out.extend(set.iter().filter_map(|k| Id::parse(k).ok()));
    }
    let display = crate::commands::anim_display::display(cx);
    if display.all_pegs
        && let Some(sc) = doc.scene(scene)
    {
        out.extend(doc.tree_order(sc).into_iter().filter(|e| kind_of(doc, e) == Some(ElementType::Peg)));
    }
    out.into_iter()
        .filter(|id| doc.scene_of(id) == Some(scene))
        .filter(|id| kind_of(doc, id).is_some_and(|k| !matches!(k, ElementType::Bone | ElementType::Sound)))
        .collect()
}

/// The node's range of scene frames (its bar).
fn range(ev: &mut Evaluator<'_, CommandError>, id: &Id) -> Result<(f64, f64), CommandError> {
    let bar = ev.node(id).map_err(eval_error)?.bar;
    Ok((bar.start, bar.scene(bar.duration)))
}

fn thin<T: Clone>(v: Vec<T>, thinned: &mut bool) -> Vec<T> {
    if v.len() <= MAX_POINTS {
        return v;
    }
    *thinned = true;
    let stride = v.len().div_ceil(MAX_POINTS);
    v.into_iter().step_by(stride).collect()
}

/// The overlay of one scene view at the frame its mapping shows.
///
/// # Errors
/// The evaluator's refusals and its work budget.
pub(crate) fn build(cx: &Cx, m: &SceneMapping) -> Result<StagingOverlay, CommandError> {
    let doc = cx.document()?;
    let display = crate::commands::anim_display::display(cx);
    let scene = m.scene().clone();
    let frame = f64::from(m.frame());
    let mut ev = evaluator(doc, "drawing the scene views' paths");
    let mut out = StagingOverlay::default();
    let nodes = displayed(cx, &scene);
    for id in nodes.iter().filter(|id| has_path(doc, id)) {
        let (from, to) = range(&mut ev, id)?;
        let parent = ev.parent_world(id, frame).map_err(eval_error)?;
        let to_overlay = |p: [f64; 3]| place(m, parent.apply(p));
        // The polyline: four samples a frame, at most MAX_PATH_SAMPLES.
        let span = (to - from).max(0.0);
        let step = (span / MAX_PATH_SAMPLES as f64).max(0.25);
        let count = (span / step).floor() as usize + 1;
        let mut points = Vec::with_capacity(count);
        for k in 0..count {
            let f = (from + k as f64 * step).min(to);
            ev.charge(16)?;
            let q = sample_point(&mut ev, id, f, SampleWhat::Origin, SampleSpace::Parent)?;
            points.extend(to_overlay(q));
        }
        let path = crate::commands::anim_path::path_result(doc, id)?;
        let mut motion_points = Vec::new();
        for q in &path.points {
            let p = sample_point(&mut ev, id, q.frame.clamp(from, to), SampleWhat::Origin, SampleSpace::Parent)?;
            if let Some(at) = to_overlay(p) {
                motion_points.push(MotionPointAt { id: q.id.clone(), kind: q.kind.clone(), frame: q.frame, at });
            }
        }
        let current = if (from..=to).contains(&frame) {
            to_overlay(sample_point(&mut ev, id, frame, SampleWhat::Origin, SampleSpace::Parent)?)
        } else {
            None
        };
        if display.frame_markers {
            let mut f = from.ceil();
            while f <= to {
                ev.charge(16)?;
                let q = sample_point(&mut ev, id, f, SampleWhat::Origin, SampleSpace::Parent)?;
                if let Some(at) = to_overlay(q) {
                    out.markers.push(MarkerAt { node_id: id.as_str().to_owned(), frame: f as u32, at });
                }
                f += 1.0;
            }
        }
        if display.pivot_path {
            let mut pts = Vec::new();
            let mut f = from.ceil();
            while f <= to {
                ev.charge(16)?;
                pts.extend(to_overlay(sample_point(&mut ev, id, f, SampleWhat::Pivot, SampleSpace::Parent)?));
                f += 1.0;
            }
            out.pivot_paths.push(PivotPathAt { node_id: id.as_str().to_owned(), points: thin(pts, &mut out.thinned) });
        }
        out.paths.push(PathAt {
            node_id: id.as_str().to_owned(),
            points: thin(points, &mut out.thinned),
            motion_points,
            current,
        });
    }
    out.markers = thin(std::mem::take(&mut out.markers), &mut out.thinned);
    // Peg ghosts (05 line 373): each element attached to a displayed peg, its origin per frame in world space.
    if display.peg_ghosts {
        for peg in nodes.iter().filter(|id| kind_of(doc, id) == Some(ElementType::Peg)) {
            let (_, children) = crate::commands::anim_node::relations(doc, peg);
            for child in children.iter().filter(|c| kind_of(doc, c).is_some_and(content_kind)) {
                let (from, to) = range(&mut ev, child)?;
                let mut pts = Vec::new();
                let mut f = from.ceil();
                while f <= to {
                    ev.charge(16)?;
                    pts.extend(place(m, sample_point(&mut ev, child, f, SampleWhat::Origin, SampleSpace::World)?));
                    f += 1.0;
                }
                out.ghosts.push(GhostAt {
                    element_id: child.as_str().to_owned(),
                    peg_id: peg.as_str().to_owned(),
                    points: thin(pts, &mut out.thinned),
                });
            }
        }
    }
    // Element arms (05 line 374): with the Rotate tool, each selected peg with two or more attached elements.
    if display.arms && cx.ui().shell().scene_tool == "rotate" {
        let selected: Vec<Id> = cx.app().selection_list("staging").iter().filter_map(|k| Id::parse(k).ok()).collect();
        for peg in selected.iter().filter(|id| kind_of(doc, id) == Some(ElementType::Peg)) {
            let (_, children) = crate::commands::anim_node::relations(doc, peg);
            let kids: Vec<Id> = children.into_iter().filter(|c| kind_of(doc, c).is_some_and(content_kind)).collect();
            if kids.len() < 2 {
                continue;
            }
            let world = ev.world(peg, frame).map_err(eval_error)?;
            let l = ev.local(peg, frame).map_err(eval_error)?;
            let Some(from) = place(m, world.apply([l.rotation_pivot[0], l.rotation_pivot[1], 0.0])) else { continue };
            let mut to = Vec::new();
            let mut ids = Vec::new();
            for c in &kids {
                let w: Mat4 = ev.world(c, frame).map_err(eval_error)?;
                if let Some(at) = place(m, w.translation()) {
                    to.push(at);
                    ids.push(c.as_str().to_owned());
                }
            }
            out.arms.push(ArmsAt { peg_id: peg.as_str().to_owned(), from, to, element_ids: ids });
        }
    }
    // The arrow keys' nudge for the selection's first node.
    let first = cx.app().selection_list("staging").iter().find_map(|k| Id::parse(k).ok());
    if let Some(id) = first.filter(|id| doc.element(id).is_some_and(|e| e.transform().is_some())) {
        let o = Point { x: 0.0, y: 0.0 };
        let r = m.delta_to_parent(cx, &id, o, Point { x: 1.0, y: 0.0 });
        let u = m.delta_to_parent(cx, &id, o, Point { x: 0.0, y: -1.0 });
        if let (Ok(r), Ok(u)) = (r, u) {
            out.nudge = Some(Nudge {
                node_id: id.as_str().to_owned(),
                right: Delta { x: r[0], y: r[1], z: r[2] },
                up: Delta { x: u[0], y: u[1], z: u[2] },
            });
        }
    }
    Ok(out)
}

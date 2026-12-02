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

/// The scene frames of node `id`'s first and last key over every channel, `None` without a key.
fn keyed_span(
    ev: &mut Evaluator<'_, CommandError>,
    doc: &Document,
    id: &Id,
) -> Result<Option<(f64, f64)>, CommandError> {
    let bar = ev.node(id).map_err(eval_error)?.bar;
    let edit = crate::commands::anim_common::ChannelEdit::read(doc, id)?;
    let mut span: Option<(f64, f64)> = None;
    for c in edit.channels.values() {
        for list in ["keys", "points"] {
            for k in c.get(list).and_then(serde_json::Value::as_array).into_iter().flatten() {
                if let Some(f) = k.get("frame").and_then(serde_json::Value::as_f64) {
                    let f = bar.scene(f);
                    span = Some(span.map_or((f, f), |(a, b)| (a.min(f), b.max(f))));
                }
            }
        }
    }
    Ok(span)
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

/// One displayed node's samples, independent of the frame shown and of the view: the path, its motion points, the
/// markers and the pivot path in the parent's space (mapped at answer time by the parent's world matrix at the frame
/// shown, so they are the same samples whatever that frame).
struct NodeSamples {
    id: Id,
    path: Vec<[f64; 3]>,
    motion_points: Vec<(String, String, f64, [f64; 3])>,
    markers: Vec<(u32, [f64; 3])>,
    pivot: Option<Vec<[f64; 3]>>,
}

/// The frame- and view-independent part of the overlays of one scene: what costs the sampling.
struct Samples {
    nodes: Vec<NodeSamples>,
    /// Peg ghosts (element, peg, world-space origins).
    ghosts: Vec<(Id, Id, Vec<[f64; 3]>)>,
    thinned: bool,
}

/// What [`Samples`] depend on besides the document: its project and revision, the scene, the displayed nodes and the
/// display options that add samples.
#[derive(PartialEq)]
struct SamplesKey {
    project: String,
    rev: u64,
    scene: Id,
    nodes: Vec<Id>,
    markers: bool,
    pivot: bool,
    ghosts: bool,
}

/// The samples kept per thread (the document thread answers the views): the three scene views of one state share an
/// entry, so a pan, a zoom, a new frame or a press after an answer samples nothing.
const CACHED: usize = 4;

thread_local! {
    static CACHE: std::cell::RefCell<Vec<(SamplesKey, std::rc::Rc<Samples>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The samples of `nodes`, from the cache when the committed document and the key are unchanged.
fn samples(
    cx: &Cx,
    ev: &mut Evaluator<'_, CommandError>,
    scene: &Id,
    nodes: &[Id],
    display: &crate::commands::anim_display::Display,
) -> Result<std::rc::Rc<Samples>, CommandError> {
    let doc = cx.document()?;
    let key = SamplesKey {
        project: doc.project().id().as_str().to_owned(),
        rev: doc.document_rev(),
        scene: scene.clone(),
        nodes: nodes.to_vec(),
        markers: display.frame_markers,
        pivot: display.pivot_path,
        ghosts: display.peg_ghosts,
    };
    let cacheable = cx.reads_committed();
    if cacheable && let Some(hit) = CACHE.with(|c| c.borrow().iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())) {
        return Ok(hit);
    }
    let made = std::rc::Rc::new(sample(doc, ev, nodes, display)?);
    if cacheable {
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() >= CACHED {
                c.remove(0);
            }
            c.push((key, made.clone()));
        });
    }
    Ok(made)
}

/// Samples the displayed nodes (design note 2 §5, windowing): each path over the node's bar cut to its first and last
/// motion keyframes, since before the first and after the last the node holds still (05 §2.10: the ends hold) and
/// every marker there lies on the end point. The markers' stride is fixed before sampling, so the work is bounded by
/// MAX_POINTS whatever the scene (a 200-peg scene over 9,999 frames included).
fn sample(
    doc: &Document,
    ev: &mut Evaluator<'_, CommandError>,
    nodes: &[Id],
    display: &crate::commands::anim_display::Display,
) -> Result<Samples, CommandError> {
    let mut thinned = false;
    let mut spans: Vec<(Id, f64, f64, crate::commands::anim_path::PathResult)> = Vec::new();
    for id in nodes.iter().filter(|id| has_path(doc, id)) {
        let (from, to) = range(ev, id)?;
        let path = crate::commands::anim_path::path_result(doc, id)?;
        let keys: Vec<f64> = path.points.iter().filter(|q| q.kind == "key").map(|q| q.frame).collect();
        let (Some(first), Some(last)) = (keys.iter().copied().reduce(f64::min), keys.iter().copied().reduce(f64::max))
        else {
            continue;
        };
        spans.push((id.clone(), from.max(first), to.min(last).max(from.max(first)), path));
    }
    let total: f64 = spans.iter().map(|(_, a, b, _)| (b - a).max(0.0) + 1.0).sum();
    let stride = (total / MAX_POINTS as f64).ceil().max(1.0);
    if stride > 1.0 {
        thinned = true;
    }
    let per_path = (4.0 * MAX_POINTS as f64 / spans.len().max(1) as f64).clamp(16.0, MAX_PATH_SAMPLES as f64);
    let mut out = Vec::with_capacity(spans.len());
    let mut marker_count = 0usize;
    for (id, from, to, path) in &spans {
        let (from, to) = (*from, *to);
        // The polyline: four samples a frame, within the path's share of the view's budget.
        let span = (to - from).max(0.0);
        let step = (span / per_path).max(0.25);
        let count = (span / step).floor() as usize + 1;
        let mut points = Vec::with_capacity(count);
        for k in 0..count {
            let f = (from + k as f64 * step).min(to);
            ev.charge(16)?;
            points.push(sample_point(ev, id, f, SampleWhat::Origin, SampleSpace::Parent)?);
        }
        let mut motion_points = Vec::new();
        for q in &path.points {
            let p = sample_point(ev, id, q.frame.clamp(from, to), SampleWhat::Origin, SampleSpace::Parent)?;
            motion_points.push((q.id.clone(), q.kind.clone(), q.frame, p));
        }
        let mut markers = Vec::new();
        if display.frame_markers {
            let mut f = from.ceil();
            while f <= to {
                ev.charge(16)?;
                markers.push((f as u32, sample_point(ev, id, f, SampleWhat::Origin, SampleSpace::Parent)?));
                f += stride;
            }
        }
        marker_count += markers.len();
        let pivot = if display.pivot_path {
            let mut pts = Vec::new();
            let mut f = from.ceil();
            while f <= to {
                ev.charge(16)?;
                pts.push(sample_point(ev, id, f, SampleWhat::Pivot, SampleSpace::Parent)?);
                f += stride;
            }
            Some(thin(pts, &mut thinned))
        } else {
            None
        };
        out.push(NodeSamples { id: id.clone(), path: thin(points, &mut thinned), motion_points, markers, pivot });
    }
    // The markers of all nodes together within MAX_POINTS (the stride already bounds them; this is the guard).
    if marker_count > MAX_POINTS {
        thinned = true;
        let keep = marker_count.div_ceil(MAX_POINTS);
        for n in &mut out {
            n.markers = std::mem::take(&mut n.markers).into_iter().step_by(keep).collect();
        }
    }
    // Peg ghosts (05 line 373): each element attached to a displayed peg, its origin per frame in world space.
    let mut ghosts = Vec::new();
    if display.peg_ghosts {
        for peg in nodes.iter().filter(|id| kind_of(doc, id) == Some(ElementType::Peg)) {
            let (_, children) = crate::commands::anim_node::relations(doc, peg);
            for child in children.iter().filter(|c| kind_of(doc, c).is_some_and(content_kind)) {
                // The child's origin moves where the peg or the child is keyed (any channel), at the markers' stride.
                let (bar_from, bar_to) = range(ev, child)?;
                let keyed = [keyed_span(ev, doc, peg)?, keyed_span(ev, doc, child)?]
                    .into_iter()
                    .flatten()
                    .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                let (from, to) =
                    keyed.map_or((bar_from, bar_from), |(a, b)| (a.max(bar_from), b.min(bar_to).max(a.max(bar_from))));
                let mut pts = Vec::new();
                let mut f = from.ceil();
                while f <= to {
                    ev.charge(16)?;
                    pts.push(sample_point(ev, child, f, SampleWhat::Origin, SampleSpace::World)?);
                    f += stride;
                }
                ghosts.push((child.clone(), peg.clone(), thin(pts, &mut thinned)));
            }
        }
    }
    Ok(Samples { nodes: out, ghosts, thinned })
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
    let s = samples(cx, &mut ev, &scene, &nodes, &display)?;
    out.thinned = s.thinned;
    for n in &s.nodes {
        let id = &n.id;
        let parent = ev.parent_world(id, frame).map_err(eval_error)?;
        let to_overlay = |p: [f64; 3]| place(m, parent.apply(p));
        let motion_points = n
            .motion_points
            .iter()
            .filter_map(|(pid, kind, f, p)| {
                to_overlay(*p).map(|at| MotionPointAt { id: pid.clone(), kind: kind.clone(), frame: *f, at })
            })
            .collect();
        let (bar_from, bar_to) = range(&mut ev, id)?;
        let current = if (bar_from..=bar_to).contains(&frame) {
            to_overlay(sample_point(&mut ev, id, frame, SampleWhat::Origin, SampleSpace::Parent)?)
        } else {
            None
        };
        out.markers.extend(
            n.markers.iter().filter_map(|(f, p)| {
                to_overlay(*p).map(|at| MarkerAt { node_id: id.as_str().to_owned(), frame: *f, at })
            }),
        );
        if let Some(pts) = &n.pivot {
            out.pivot_paths.push(PivotPathAt {
                node_id: id.as_str().to_owned(),
                points: pts.iter().filter_map(|p| to_overlay(*p)).collect(),
            });
        }
        out.paths.push(PathAt {
            node_id: id.as_str().to_owned(),
            points: n.path.iter().filter_map(|p| to_overlay(*p)).collect(),
            motion_points,
            current,
        });
    }
    for (child, peg, pts) in &s.ghosts {
        out.ghosts.push(GhostAt {
            element_id: child.as_str().to_owned(),
            peg_id: peg.as_str().to_owned(),
            points: pts.iter().filter_map(|p| place(m, *p)).collect(),
        });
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

//! What the scene views draw beyond the composition (05 §4, §5.6 line 446; M6 C6.1; design note 2 §5): motion paths
//! with their motion points and current-frame indicator, frame markers, pivot paths, peg ghosts, element arms, and the
//! arrow keys' nudge vectors. Built in the kernel for each view in that view's overlay space (camera output pixels in
//! the Camera view, view pixels in the Top and Side views), so the window computes no projection (CV3).
//!
//! **One sampling function** (ruling F-4): every position here is `anim.path.sample`'s
//! ([`crate::commands::anim_eval::sample_point`]): paths, motion points, markers and pivot paths in the parent's space
//! mapped by the parent's world matrix at the frame shown (the path as the Motion tool edits it); ghosts in world space
//! frame by frame (the path the element's origin actually follows, 05 line 373).

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::{Arc, Weak};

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
/// The most elements an answer says the selection carries: the window's ceiling of a list by element (R15).
const MAX_CARRIED: usize = 100_000;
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

/// What a selected node carries along, as a held move of that node shows it (form 1.12).
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CarriedAt {
    /// The selected node.
    pub node_id: String,
    /// Its pivot, in view pixels.
    pub pivot: At,
    pub elements: Vec<CarriedElement>,
}

/// An element under a selected node.
#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CarriedElement {
    pub element_id: String,
    /// The depth of the node's origin over that of the element's own.
    pub nearer: f64,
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
    /// Form 1.6 (`docs/canvas-format.md` §15): the ids of the selected motion points (the `functionEditor` context's
    /// selection) that `paths` draws, in the paths' order; drawn in the selection accent (05 line 446).
    pub point_selection: Vec<String>,
    pub markers: Vec<MarkerAt>,
    pub pivot_paths: Vec<PivotPathAt>,
    pub ghosts: Vec<GhostAt>,
    pub arms: Vec<ArmsAt>,
    pub nudge: Option<Nudge>,
    /// Form 1.12 (`docs/canvas-format.md` §25.8): what the selected nodes carry with them, in the Camera view.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub carried: Vec<CarriedAt>,
    /// The scene tool's furniture over the selection, in view pixels (design note 2 §4).
    pub furniture: Option<crate::scene_gesture::Furniture>,
    /// Form 1.11 (`docs/canvas-format.md` §24.7): the current Drop Shadow's box and handles with the Transform tool, in
    /// the Camera view; `furniture` is then null.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<crate::shadow_gesture::ShadowHandles>,
    /// Something was left out: a frame tick within 2 view pixels of a kept one on its path, or a list cut to
    /// [`MAX_POINTS`] (the window knows the picture is thinned).
    pub thinned: bool,
    /// The [`MAX_POINTS`] safety ceiling cut frame ticks the 2-pixel rule would have kept (ruling F-19 item 5: the
    /// answer says so). Keys' and the current frame's ticks are never cut.
    pub capped: bool,
    /// The display options this overlay was built with (ruling F-44: one state with `anim.display.get` and the display
    /// items' check marks); the window draws the paths and the furniture smoothed or not by them (F-45 item 4).
    pub display: Option<OverlayDisplay>,
    /// Form 1.9 (`docs/canvas-format.md` §19.6): the Camera view's bone overlay, each shown skeleton's bones, root
    /// marker and zones; absent without one, and in the Top and Side views.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bones: Option<Vec<crate::bone_gesture::SkeletonBones>>,
    /// For a press only ([`build_for_pick`]): the kept ticks shared with the answer that kept them, not copied into
    /// `markers` (the pick bound, F-14). Never serialized.
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) kept_ticks: Option<Arc<(Vec<MarkerAt>, bool, bool)>>,
}

/// The display options of 05 §4 an overlay was built with (`anim.display.get`'s value, the scene answer's copy).
#[derive(Debug, Clone, Copy, Default, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayDisplay {
    /// Show all pegs' paths.
    pub all_pegs: bool,
    /// Pivot paths.
    pub pivot_path: bool,
    /// Peg ghosts.
    pub peg_ghosts: bool,
    /// Element arms while rotating pegs.
    pub arms: bool,
    /// Frame markers on paths.
    pub frame_markers: bool,
    /// Effects in the views (true until M7, SI-226).
    pub effects: bool,
    /// Bone influence envelopes.
    pub envelopes: bool,
    /// The motion paths anti-aliased (`display.smoothMotionPaths`, 05 line 378).
    pub smooth_paths: bool,
    /// The tool furniture anti-aliased (`display.smoothToolOverlays`, 05 line 379).
    pub antialias_tool_overlays: bool,
}

impl From<crate::commands::anim_display::Display> for OverlayDisplay {
    fn from(d: crate::commands::anim_display::Display) -> Self {
        Self {
            all_pegs: d.all_pegs,
            pivot_path: d.pivot_path,
            peg_ghosts: d.peg_ghosts,
            arms: d.arms,
            frame_markers: d.frame_markers,
            effects: d.effects,
            envelopes: d.envelopes,
            smooth_paths: d.smooth_paths,
            antialias_tool_overlays: d.antialias_tool_overlays,
        }
    }
}

/// Places a world point in the view's overlay space: camera output pixels (Camera view), view pixels (Top / Side).
/// The factor that turns a view-pixel distance into the distance the 2-pixel thinning measures (docs/canvas-format.md
/// §14.2): in a Top or Side view the zoom's power-of-two bucket over the zoom, so the parts a pan or a zoom within the
/// bucket leaves unchanged are thinned the same and keep their stamps; 1 in the Camera view.
fn thin_scale(m: &SceneMapping) -> f64 {
    match m {
        SceneMapping::Camera(_) => 1.0,
        SceneMapping::Ortho(o) => {
            let at = o.ppf * o.zoom();
            if at > 0.0 && at.is_finite() { o.thinned_at() / at } else { 1.0 }
        }
    }
}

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

/// What the selected nodes carry with them (form 1.12, `docs/canvas-format.md` §25.8): the elements under them that
/// `drawn` names, and the particle effects and shadows, each with how much nearer than its node it stands. None for a
/// node that carries the camera.
///
/// # Errors
/// The evaluator's refusals.
pub(crate) fn carried(cx: &Cx, m: &SceneMapping, drawn: &BTreeSet<&str>) -> Result<Vec<CarriedAt>, CommandError> {
    let SceneMapping::Camera(chain) = m else { return Ok(Vec::new()) };
    let doc = cx.document()?;
    let mut out = Vec::new();
    let mut left = MAX_CARRIED;
    let nodes = crate::scene_gesture::editable_selected(cx);
    let Some(scene) = nodes.first().and_then(|n| doc.scene_of(n)).and_then(|s| doc.scene(s)) else { return Ok(out) };
    let mut ev = crate::commands::anim_common::evaluator(doc, "what the selection carries");
    let frame = f64::from(chain.frame);
    let effects = crate::commands::anim_display::effects_shown(cx);
    let mut depth = |id: &Id| -> Result<f64, CommandError> {
        let world = ev.world(id, frame).map_err(eval_error)?;
        let shift =
            if effects { crate::commands::render_tree::shift_above(doc, &mut ev, id, frame)? } else { [0.0; 3] };
        Ok(chain.view.project(crate::commands::render_list::moved_by(&world, shift).translation()).depth)
    };
    for node in &nodes {
        let Some(found) = tt_anim::hierarchy::find(scene.tree(), node) else { continue };
        let mut under = Vec::new();
        let mut open: Vec<_> = found.children.iter().collect();
        while let Some(n) = open.pop() {
            under.push(&n.id);
            open.extend(n.children.iter());
        }
        if under.is_empty() || under.contains(&&chain.camera) {
            continue;
        }
        let own = depth(node)?;
        let mut elements = Vec::new();
        for id in under {
            let shown = drawn.contains(id.as_str())
                || matches!(
                    kind_of(doc, id),
                    Some(ElementType::ParticleNature | ElementType::ParticleImpact | ElementType::DropShadow)
                );
            if !shown {
                continue;
            }
            let at = depth(id)?;
            if own > tt_anim::camera::NEAR_PLANE && at > tt_anim::camera::NEAR_PLANE {
                elements.push(CarriedElement { element_id: id.as_str().to_owned(), nearer: own / at });
            }
        }
        elements.truncate(left);
        left -= elements.len();
        let pivot = crate::scene_gesture::pivot_marker(cx, m, node, crate::scene_gesture::PivotKind::Static)?;
        if let Some(p) = pivot.filter(|_| !elements.is_empty()) {
            out.push(CarriedAt { node_id: node.as_str().to_owned(), pivot: [p.x, p.y], elements });
        }
    }
    Ok(out)
}

/// The scene frames of node `id`'s first and last key over every channel, `None` without a key.
fn keyed_span(
    ev: &mut Evaluator<'_, CommandError>,
    doc: &Document,
    id: &Id,
) -> Result<Option<(f64, f64)>, CommandError> {
    let bar = ev.node(id).map_err(eval_error)?.bar;
    // The keys' and keyframes' frames, read typed (F-29: no element serialised for a read).
    let mut span: Option<(f64, f64)> = None;
    let channels = doc.element(id).and_then(|e| e.channels().as_ref());
    for c in channels.into_iter().flat_map(|m| m.values()) {
        let keys = c.keys().iter().flatten().map(|k| f64::from(*k.frame()));
        let points = c.points().iter().flatten().filter_map(|p| p.frame().map(f64::from));
        for f in keys.chain(points) {
            let f = bar.scene(f);
            span = Some(span.map_or((f, f), |(a, b)| (a.min(f), b.max(f))));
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

/// [`thin`] for a path whose `keys` flag its keys' samples: past the ceiling every key's sample is kept with the
/// strided ones (ruling F-53 item 4); the flags follow the kept points.
fn thin_path(points: Vec<[f64; 3]>, keys: Vec<bool>, thinned: &mut bool) -> (Vec<[f64; 3]>, Vec<bool>) {
    if points.len() <= MAX_POINTS {
        return (points, keys);
    }
    *thinned = true;
    let stride = points.len().div_ceil(MAX_POINTS);
    points.into_iter().zip(keys).enumerate().filter(|(i, (_, k))| *k || i % stride == 0).map(|(_, pk)| pk).unzip()
}

/// The frames a path is sampled at: `count` frames from `from` every `step` (to `to` at most), with the keys' frames
/// merged in, in order, each flagged (ruling F-53 item 4: a sampling coarser than a frame would otherwise pass beside an
/// interior key's square). A key's frame that equals a sampled frame flags it rather than adding a second point.
fn path_frames(from: f64, to: f64, step: f64, count: usize, keys: &[f64]) -> (Vec<f64>, Vec<bool>) {
    let mut keys: Vec<f64> = keys.iter().map(|k| k.clamp(from, to)).filter(|k| k.is_finite()).collect();
    keys.sort_by(f64::total_cmp);
    keys.dedup();
    let mut frames = Vec::with_capacity(count + keys.len());
    let mut flags = Vec::with_capacity(count + keys.len());
    let mut next_key = keys.iter().copied().peekable();
    for k in 0..count {
        let f = (from + k as f64 * step).min(to);
        while let Some(&kf) = next_key.peek()
            && kf < f - 1e-9
        {
            frames.push(kf);
            flags.push(true);
            next_key.next();
        }
        let is_key = next_key.peek().is_some_and(|kf| (kf - f).abs() <= 1e-9);
        if is_key {
            next_key.next();
        }
        frames.push(f);
        flags.push(is_key);
    }
    for kf in next_key {
        frames.push(kf);
        flags.push(true);
    }
    (frames, flags)
}

/// The turn past which a polyline's point is kept however near its neighbour (ruling F-40 step 1: a sharp ease or a
/// cusp stays sharp at any zoom): 30 degrees, as the cosine of the angle between the incoming and the outgoing step.
const KEEP_TURN_COS: f64 = 0.866_025_403_784_438_6;

/// A placed polyline thinned by the 2-pixel rule in view pixels (ruling F-40 step 1; design note 4 §8.1), as the ticks
/// are: a point is kept when it lies more than [`TICK_PX`] view pixels from the last kept one, or where the polyline
/// turns by more than 30 degrees there; the first and the last point are always kept, and so is every point `keep`
/// flags (a path's keys: the line passes through each key's square, ruling F-53 item 4; `keep` may be empty). `thinned`
/// is set when a point was dropped.
fn thin_placed(m: &SceneMapping, pts: Vec<At>, keep: &[bool], thinned: &mut bool) -> Vec<At> {
    let n = pts.len();
    if n <= 2 {
        return pts;
    }
    let k = thin_scale(m);
    let view: Vec<crate::shell::Point> = pts.iter().map(|a| crate::scene_gesture::overlay_to_view(m, *a)).collect();
    let mut out = Vec::with_capacity(n);
    out.push(pts[0]);
    let mut last = 0usize;
    for i in 1..n - 1 {
        let (a, b, c) = (view[last], view[i], view[i + 1]);
        let near = (b.x - a.x).hypot(b.y - a.y) * k <= TICK_PX;
        if near && !keep.get(i).copied().unwrap_or(false) {
            let (ix, iy, ox, oy) = (b.x - a.x, b.y - a.y, c.x - b.x, c.y - b.y);
            let (li, lo) = (ix.hypot(iy), ox.hypot(oy));
            let turns = li > 1e-9 && lo > 1e-9 && (ix * ox + iy * oy) / (li * lo) < KEEP_TURN_COS;
            if !turns {
                *thinned = true;
                continue;
            }
        }
        out.push(pts[i]);
        last = i;
    }
    out.push(pts[n - 1]);
    out
}

/// One displayed node's samples, independent of the frame shown and of the view: the path, its motion points, the
/// markers and the pivot path in the parent's space (mapped at answer time by the parent's world matrix at the frame
/// shown, so they are the same samples whatever that frame).
struct NodeSamples {
    id: Id,
    /// The node's bar in scene frames (where its current-frame indicator is drawn).
    bar: (f64, f64),
    path: Vec<[f64; 3]>,
    /// Which of `path`'s samples are keys (kept by the thinning, ruling F-53 item 4).
    path_keys: Vec<bool>,
    motion_points: Vec<(String, String, f64, [f64; 3])>,
    /// The keyed span (scene frames): the frame ticks lie over it (05 line 375; before the first and after the last
    /// key the node holds still, so every tick there lies on the end tick).
    span: (f64, f64),
    pivot: Option<Vec<[f64; 3]>>,
    /// A list here was cut by [`thin`].
    thinned: bool,
}

/// A peg ghost's samples (element, peg, world-space origins).
struct GhostSamples {
    element: Id,
    peg: Id,
    points: Vec<[f64; 3]>,
    thinned: bool,
}

/// The frame- and view-independent part of the overlays of one scene: what costs the sampling.
struct Samples {
    nodes: Vec<Rc<NodeSamples>>,
    ghosts: Vec<Rc<GhostSamples>>,
    thinned: bool,
}

/// What [`Samples`] depend on besides the document: its project and revision, the scene, the displayed nodes and the
/// display options that add samples.
#[derive(PartialEq)]
struct SamplesKey {
    project: String,
    /// The project's opening (`OpenProject::generation`): revisions repeat across a reopen (C61A-R1S-04).
    generation: u64,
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
/// Per-node entries kept per thread before the table is emptied (a bound on memory, not a working-set guess).
const NODE_ENTRIES: usize = 50_000;

/// What a node's derived data is computed from, besides the scene's length (design note 2 §5, ruling F-14): its own
/// element, and where its pivot comes from a child's drawing ("use child drawing pivot", 05 §8.2) or its samples are
/// world-space (a ghost), the elements it reads and the scene's tree. The document shares an untouched element's
/// allocation across revisions and gives a changed one a new allocation; an entry holds weak references, so an address
/// it compares cannot be reused while the entry lives.
struct Deps {
    scene_length: u64,
    elements: Vec<Weak<tt_model::entities::element::Element>>,
    tree: Option<Weak<tt_model::entities::scene::Scene>>,
}

impl Deps {
    fn same(&self, now: &Deps) -> bool {
        let alive_eq = |a: &Weak<_>, b: &Weak<_>| a.strong_count() > 0 && Weak::ptr_eq(a, b);
        self.scene_length == now.scene_length
            && self.elements.len() == now.elements.len()
            && self.elements.iter().zip(&now.elements).all(|(a, b)| alive_eq(a, b))
            && match (&self.tree, &now.tree) {
                (None, None) => true,
                (Some(a), Some(b)) => a.strong_count() > 0 && Weak::ptr_eq(a, b),
                _ => false,
            }
    }
}

/// The dependencies of node `id` (its parent-space samples), or of its world-space origin with `world`.
/// Where the samples are taken: the project, the scene and its length, and whether the caches may be used.
#[derive(Clone, Copy)]
struct Site<'a> {
    project: &'a str,
    scene: &'a Id,
    scene_length: u64,
    cacheable: bool,
}

fn deps_of(doc: &Document, site: Site<'_>, id: &Id, world: bool) -> Deps {
    let (scene, scene_length) = (site.scene, site.scene_length);
    let shared = |e: &Id| doc.element_shared(e).map(Arc::downgrade);
    let mut ids = vec![id.clone()];
    let mut tree = false;
    if world {
        // The chain of ancestors (each one's own pivot child, when it has one, is on the chain).
        let (mut parent, _) = crate::commands::anim_node::relations(doc, id);
        while let Some(p) = parent {
            ids.push(p.clone());
            parent = crate::commands::anim_node::relations(doc, &p).0;
        }
        tree = true;
    } else if doc
        .element(id)
        .and_then(|e| e.transform().as_ref())
        .is_some_and(|t| t.use_child_drawing_pivot == Some(true))
    {
        ids.extend(crate::commands::anim_node::relations(doc, id).1);
        tree = true;
    }
    Deps {
        scene_length,
        elements: ids.iter().filter_map(shared).collect(),
        tree: if tree { doc.scene_shared(scene).map(Arc::downgrade) } else { None },
    }
}

/// A node's bar, the span of its keys over every channel, and its motion points (id, kind, frame).
struct NodeInfo {
    bar: (f64, f64),
    keyed: Option<(f64, f64)>,
    points: Vec<(String, String, f64)>,
}

/// How a node's samples were taken: they are reused only under the same.
#[derive(PartialEq, Clone, Copy)]
struct SampleParams {
    stride: u64,
    per_path: u64,
    pivot: bool,
}

struct NodeEntry {
    deps: Deps,
    info: Rc<NodeInfo>,
    samples: Option<(SampleParams, Rc<NodeSamples>)>,
    /// The parent-space origin at one scene frame (the current-frame indicator), `None` outside the bar.
    current: Option<(u64, Option<[f64; 3]>)>,
    /// The parent-space origin at integer scene frames, as the frame ticks have needed them.
    frames: HashMap<u32, [f64; 3]>,
}

struct GhostEntry {
    deps: Deps,
    span: (u64, u64, u64),
    samples: Rc<GhostSamples>,
}

/// What one answer's frame ticks depend on: the samples (by identity: the same document state, displayed nodes and
/// options), the mapping (its `Debug` form: the frame, the view's transform, the camera at the frame) and the view's size.
/// A press after the answer that drew the view picks from the ticks that answer kept (F-19 item 5), without computing
/// them again (the pick bound, F-14).
struct TickKey {
    samples: Rc<Samples>,
    mapping: String,
    view: [u64; 2],
}

/// The ticks an answer kept, with its `thinned` and `capped`.
type KeptTicks = Arc<(Vec<MarkerAt>, bool, bool)>;

/// Tick sets kept per thread.
const TICK_SETS: usize = 4;

/// A node's evaluator data kept with the dependencies it was read under.
type KeptNode = (Deps, Rc<tt_anim::node::NodeData>);

thread_local! {
    static CACHE: RefCell<Vec<(SamplesKey, Rc<Samples>)>> = const { RefCell::new(Vec::new()) };
    static NODES: RefCell<HashMap<(String, Id), NodeEntry>> = RefCell::new(HashMap::new());
    static GHOSTS: RefCell<HashMap<(String, Id, Id), GhostEntry>> = RefCell::new(HashMap::new());
    /// The evaluator's data of each node an answer evaluated (its curves read), under the node's dependencies.
    static NODE_DATA: RefCell<HashMap<(String, Id), KeptNode>> = RefCell::new(HashMap::new());
    static TICKS: RefCell<Vec<(TickKey, KeptTicks)>> = const { RefCell::new(Vec::new()) };
}

/// Hands `ev` the kept data of `ids` whose dependencies hold; returns the ids it had to leave to `ev` to read.
fn prime(doc: &Document, ev: &mut Evaluator<'_, CommandError>, site: Site<'_>, ids: &[Id]) -> Vec<(Id, Deps)> {
    let mut missing = Vec::new();
    for id in ids {
        let deps = deps_of(doc, site, id, false);
        let k = (site.project.to_owned(), id.clone());
        let hit = NODE_DATA.with(|t| t.borrow().get(&k).filter(|(d, _)| d.same(&deps)).map(|(_, n)| n.clone()));
        match hit {
            Some(data) => ev.prime(id.clone(), data),
            None => missing.push((id.clone(), deps)),
        }
    }
    missing
}

/// Keeps the data `ev` read for `missing` (see [`prime`]).
fn keep(ev: &Evaluator<'_, CommandError>, project: &str, missing: Vec<(Id, Deps)>) {
    NODE_DATA.with(|t| {
        let mut t = t.borrow_mut();
        if t.len() >= NODE_ENTRIES {
            t.clear();
        }
        for (id, deps) in missing {
            if let Some(data) = ev.node_data(&id) {
                t.insert((project.to_owned(), id), (deps, data.clone()));
            }
        }
    });
}

/// The samples of `nodes`: from the whole-state cache when the committed document, the displayed nodes and the options
/// are unchanged; else node by node, reusing every node whose dependencies a commit did not touch (ruling F-14: the
/// first answer after a commit re-samples only what the commit changed).
fn samples(
    cx: &Cx,
    ev: &mut Evaluator<'_, CommandError>,
    scene: &Id,
    nodes: &[Id],
    display: &crate::commands::anim_display::Display,
) -> Result<Rc<Samples>, CommandError> {
    let doc = cx.document()?;
    let project = doc.project().id().as_str().to_owned();
    let key = SamplesKey {
        project: project.clone(),
        generation: cx.project().map_or(0, |p| p.generation),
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
    let scene_length = doc.scene(scene).map_or(0, |s| doc.scene_length(s));
    let site = Site { project: &project, scene, scene_length, cacheable };
    let made = Rc::new(sample(doc, ev, site, nodes, display)?);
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

/// Node `id`'s [`NodeInfo`], reused while its dependencies hold.
fn info(
    doc: &Document,
    ev: &mut Evaluator<'_, CommandError>,
    site: Site<'_>,
    id: &Id,
) -> Result<Rc<NodeInfo>, CommandError> {
    let cacheable = site.cacheable;
    let deps = deps_of(doc, site, id, false);
    let k = (site.project.to_owned(), id.clone());
    if cacheable
        && let Some(hit) = NODES.with(|n| n.borrow().get(&k).filter(|e| e.deps.same(&deps)).map(|e| e.info.clone()))
    {
        return Ok(hit);
    }
    let bar = range(ev, id)?;
    let points = if has_path(doc, id) {
        crate::commands::anim_path::path_result(doc, id)?.points.into_iter().map(|q| (q.id, q.kind, q.frame)).collect()
    } else {
        Vec::new()
    };
    let made = Rc::new(NodeInfo { bar, keyed: keyed_span(ev, doc, id)?, points });
    if cacheable {
        NODES.with(|n| {
            let mut n = n.borrow_mut();
            if n.len() >= NODE_ENTRIES {
                n.clear();
            }
            n.insert(k, NodeEntry { deps, info: made.clone(), samples: None, current: None, frames: HashMap::new() });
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
    site: Site<'_>,
    nodes: &[Id],
    display: &crate::commands::anim_display::Display,
) -> Result<Samples, CommandError> {
    let (project, cacheable) = (site.project, site.cacheable);
    let mut spans: Vec<(Id, f64, f64, Rc<NodeInfo>)> = Vec::new();
    for id in nodes.iter().filter(|id| has_path(doc, id)) {
        let i = info(doc, ev, site, id)?;
        let keys = i.points.iter().filter(|q| q.1 == "key").map(|q| q.2);
        let (Some(first), Some(last)) = (keys.clone().reduce(f64::min), keys.reduce(f64::max)) else { continue };
        let (from, to) = i.bar;
        spans.push((id.clone(), from.max(first), to.min(last).max(from.max(first)), i));
    }
    let total: f64 = spans.iter().map(|(_, a, b, _)| (b - a).max(0.0) + 1.0).sum();
    let stride = (total / MAX_POINTS as f64).ceil().max(1.0);
    let per_path = (4.0 * MAX_POINTS as f64 / spans.len().max(1) as f64).clamp(16.0, MAX_PATH_SAMPLES as f64);
    let params = SampleParams { stride: stride.to_bits(), per_path: per_path.to_bits(), pivot: display.pivot_path };
    let mut thinned = stride > 1.0;
    let mut out = Vec::with_capacity(spans.len());
    for (id, from, to, i) in &spans {
        let k = (project.to_owned(), id.clone());
        let hit = cacheable
            .then(|| {
                NODES.with(|n| {
                    n.borrow()
                        .get(&k)
                        .and_then(|e| e.samples.as_ref().filter(|(p, _)| *p == params).map(|(_, s)| s.clone()))
                })
            })
            .flatten();
        let s = match hit {
            Some(s) => s,
            None => {
                let s = Rc::new(sample_node(ev, id, i, Window { from: *from, to: *to, stride, per_path }, display)?);
                if cacheable {
                    NODES.with(|n| {
                        if let Some(e) = n.borrow_mut().get_mut(&k) {
                            e.samples = Some((params, s.clone()));
                        }
                    });
                }
                s
            }
        };
        thinned |= s.thinned;
        out.push(s);
    }
    // Peg ghosts (05 line 373): each element attached to a displayed peg, its origin per frame in world space.
    let mut ghosts = Vec::new();
    if display.peg_ghosts {
        for peg in nodes.iter().filter(|id| kind_of(doc, id) == Some(ElementType::Peg)) {
            let (_, children) = crate::commands::anim_node::relations(doc, peg);
            for child in children.iter().filter(|c| kind_of(doc, c).is_some_and(content_kind)) {
                // The child's origin moves where the peg or the child is keyed (any channel), at the markers' stride.
                let ci = info(doc, ev, site, child)?;
                let pi = info(doc, ev, site, peg)?;
                let (bar_from, bar_to) = ci.bar;
                let keyed = [pi.keyed, ci.keyed].into_iter().flatten().reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                let (from, to) =
                    keyed.map_or((bar_from, bar_from), |(a, b)| (a.max(bar_from), b.min(bar_to).max(a.max(bar_from))));
                let span = (from.to_bits(), to.to_bits(), stride.to_bits());
                let deps = deps_of(doc, site, child, true);
                let k = (project.to_owned(), child.clone(), peg.clone());
                let hit = cacheable
                    .then(|| {
                        GHOSTS.with(|g| {
                            g.borrow()
                                .get(&k)
                                .filter(|e| e.span == span && e.deps.same(&deps))
                                .map(|e| e.samples.clone())
                        })
                    })
                    .flatten();
                let s = match hit {
                    Some(s) => s,
                    None => {
                        let mut pts = Vec::new();
                        let mut f = from.ceil();
                        while f <= to {
                            ev.charge(16)?;
                            pts.push(sample_point(ev, child, f, SampleWhat::Origin, SampleSpace::World)?);
                            f += stride;
                        }
                        let mut cut = false;
                        let points = thin(pts, &mut cut);
                        let s =
                            Rc::new(GhostSamples { element: child.clone(), peg: peg.clone(), points, thinned: cut });
                        if cacheable {
                            GHOSTS.with(|g| {
                                let mut g = g.borrow_mut();
                                if g.len() >= NODE_ENTRIES {
                                    g.clear();
                                }
                                g.insert(k, GhostEntry { deps, span, samples: s.clone() });
                            });
                        }
                        s
                    }
                };
                thinned |= s.thinned;
                ghosts.push(s);
            }
        }
    }
    Ok(Samples { nodes: out, ghosts, thinned })
}

/// Where and how densely a node is sampled: its keyed span, the markers' stride, the polyline's budget.
#[derive(Clone, Copy)]
struct Window {
    from: f64,
    to: f64,
    stride: f64,
    per_path: f64,
}

/// One node's samples over its window.
fn sample_node(
    ev: &mut Evaluator<'_, CommandError>,
    id: &Id,
    i: &NodeInfo,
    w: Window,
    display: &crate::commands::anim_display::Display,
) -> Result<NodeSamples, CommandError> {
    let Window { from, to, stride, per_path } = w;
    let mut thinned = false;
    // The polyline: four samples a frame, within the path's share of the view's budget.
    let span = (to - from).max(0.0);
    let step = (span / per_path).max(0.25);
    let count = crate::commands::anim_eval::step_count(span, step) as usize;
    let key_frames: Vec<f64> = i.points.iter().filter(|(_, kind, _)| kind == "key").map(|(_, _, f)| *f).collect();
    let (frames, path_keys) = path_frames(from, to, step, count, &key_frames);
    let mut points = Vec::with_capacity(frames.len());
    for f in &frames {
        ev.charge(16)?;
        points.push(sample_point(ev, id, *f, SampleWhat::Origin, SampleSpace::Parent)?);
    }
    // 05 §9.3 (F-67 item 1): a constant segment is drawn though not travelled: its samples over time all sit at its first
    // keyframe, so its stretch of the polyline is drawn from the curve's geometry instead.
    let (points, path_keys) = with_constant_segments(ev, id, &frames, points, path_keys)?;
    let mut motion_points = Vec::new();
    for (pid, kind, frame) in &i.points {
        let p = sample_point(ev, id, frame.clamp(from, to), SampleWhat::Origin, SampleSpace::Parent)?;
        motion_points.push((pid.clone(), kind.clone(), *frame, p));
    }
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
    let (path, path_keys) = thin_path(points, path_keys, &mut thinned);
    Ok(NodeSamples { id: id.clone(), bar: i.bar, path, path_keys, motion_points, span: (from, to), pivot, thinned })
}

/// The polyline with each constant keyframe segment's samples (strictly between its two keyframes' frames) replaced by
/// points of the curve's geometry, 16 per curve segment (05 §9.3; F-67 item 1).
fn with_constant_segments(
    ev: &mut Evaluator<'_, CommandError>,
    id: &Id,
    frames: &[f64],
    points: Vec<[f64; 3]>,
    flags: Vec<bool>,
) -> Result<(Vec<[f64; 3]>, Vec<bool>), CommandError> {
    let has_constant = {
        let data = ev.node(id).map_err(eval_error)?;
        data.path.as_ref().is_some_and(|p| p.key_indices().iter().any(|k| p.points[*k].constant))
    };
    if !has_constant {
        return Ok((points, flags));
    }
    let Some(geo) = PathGeometry::of(ev, id)? else { return Ok((points, flags)) };
    let timing = ev.node(id).map_err(eval_error)?.bar;
    let constant = geo.constant(&timing);
    let mut out = Vec::with_capacity(points.len());
    let mut out_flags = Vec::with_capacity(points.len());
    for (k, (p, f)) in points.into_iter().zip(flags).enumerate() {
        let frame = frames.get(k).copied().unwrap_or(0.0);
        if constant.iter().any(|(_, _, a, b)| frame > *a + 1e-9 && frame < *b - 1e-9) {
            continue;
        }
        out.push(p);
        out_flags.push(f);
        for (a_idx, b_idx, a, _) in &constant {
            if (frame - a).abs() <= 1e-9 {
                for seg in *a_idx..*b_idx {
                    ev.charge(16 * 16)?;
                    for i in 1..16 {
                        out.push(geo.at(seg, f64::from(i) / 16.0));
                        out_flags.push(false);
                    }
                    if seg + 1 < *b_idx {
                        out.push(geo.at(seg, 1.0));
                        out_flags.push(false);
                    }
                }
            }
        }
    }
    Ok((out, out_flags))
}

/// The frame ticks' rule (05 line 375; ruling F-19 item 5): a tick at every integer frame of the node's keyed span, left
/// out only where it would lie within [`TICK_PX`] view pixels of the tick kept before it on the same path, or outside
/// the view; the ticks at its keys and at the current frame are always kept. The rule examines every integer frame of
/// the displayed paths up to [`MAX_TICK_FRAMES`] per answer (each node its share); past that, and past the
/// [`MAX_POINTS`] ceiling on the ticks kept, the answer says `capped`.
const TICK_PX: f64 = 2.0;

/// The integer frames the tick rule examines per answer, over every displayed path (each node its share): the
/// examination's work bound, beside the [`MAX_POINTS`] ceiling on the ticks kept.
const MAX_TICK_FRAMES: usize = 100_000;

/// What the frame ticks of one answer share.
struct Ticks<'a> {
    cacheable: bool,
    project: &'a str,
    /// The current scene frame.
    now: f64,
    /// The frames one node may visit before a stride is taken.
    share: usize,
    /// The view's size in view pixels.
    view: [f64; 2],
}

/// The ticks of node `n` (each with whether it is always kept), in frame order.
fn node_ticks(
    ev: &mut Evaluator<'_, CommandError>,
    t: &Ticks<'_>,
    n: &NodeSamples,
    m: &SceneMapping,
    parent: &Mat4,
    out: &mut StagingOverlay,
) -> Result<Vec<(MarkerAt, bool)>, CommandError> {
    let (bar_from, bar_to) = n.bar;
    let in_bar = |f: f64| (bar_from..=bar_to).contains(&f);
    let (from, to) = (n.span.0.ceil().max(1.0) as u32, n.span.1.floor().max(0.0) as u32);
    let keys: BTreeSet<u32> = n
        .motion_points
        .iter()
        .filter(|q| q.1 == "key" && in_bar(q.2.round()))
        .map(|q| q.2.round().max(1.0) as u32)
        .collect();
    let now = (in_bar(t.now) && t.now >= 1.0).then_some(t.now as u32);
    let count = if to >= from { (to - from) as usize + 1 } else { 0 };
    let stride = if count <= t.share { 1 } else { count.div_ceil(t.share.max(1)) };
    if stride > 1 {
        out.capped = true;
        out.thinned = true;
    }
    let mut frames: BTreeSet<u32> = (from..=to).step_by(stride.max(1)).collect();
    frames.extend(keys.iter().copied());
    frames.extend(now);
    let frames: Vec<u32> = frames.into_iter().collect();
    // Parent-space positions: kept per node, under its dependencies (the table is valid for this answer's samples).
    let k = (t.project.to_owned(), n.id.clone());
    let mut known: Vec<Option<[f64; 3]>> = if t.cacheable {
        NODES.with(|tab| {
            let tab = tab.borrow();
            let e = tab.get(&k);
            frames.iter().map(|f| e.and_then(|e| e.frames.get(f).copied())).collect()
        })
    } else {
        vec![None; frames.len()]
    };
    let mut fresh = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        if known[i].is_none() {
            ev.charge(16)?;
            let p = sample_point(ev, &n.id, f64::from(*f), SampleWhat::Origin, SampleSpace::Parent)?;
            known[i] = Some(p);
            fresh.push((*f, p));
        }
    }
    if t.cacheable && !fresh.is_empty() {
        NODES.with(|tab| {
            if let Some(e) = tab.borrow_mut().get_mut(&k) {
                e.frames.extend(fresh);
            }
        });
    }
    let mut kept = Vec::new();
    let mut last: Option<Point> = None;
    for (f, p) in frames.iter().zip(known) {
        let Some(at) = p.and_then(|p| place(m, parent.apply(p))) else { continue };
        let v = crate::scene_gesture::overlay_to_view(m, at);
        let must = keys.contains(f) || now == Some(*f);
        if !must && last.is_some_and(|l| (l.x - v.x).hypot(l.y - v.y) * thin_scale(m) <= TICK_PX) {
            out.thinned = true;
            continue;
        }
        if !(0.0..=t.view[0]).contains(&v.x) || !(0.0..=t.view[1]).contains(&v.y) {
            continue;
        }
        last = Some(v);
        kept.push((MarkerAt { node_id: n.id.as_str().to_owned(), frame: *f, at }, must));
    }
    Ok(kept)
}

/// Node `id`'s cached current-frame origin at `frame` (its entry was validated by the sampling of this answer).
fn current_of(cacheable: bool, project: &str, id: &Id, frame: f64) -> Option<Option<[f64; 3]>> {
    if !cacheable {
        return None;
    }
    NODES.with(|t| {
        t.borrow()
            .get(&(project.to_owned(), id.clone()))
            .and_then(|e| e.current.filter(|(f, _)| *f == frame.to_bits()).map(|(_, p)| p))
    })
}

/// The overlay of one scene view at the frame its mapping shows.
///
/// # Errors
/// The evaluator's refusals and its work budget.
pub(crate) fn build(cx: &Cx, m: &SceneMapping, view: [f64; 2]) -> Result<StagingOverlay, CommandError> {
    build_with(cx, m, view, true)
}

/// What a press picks in (design note 2 §7): the markers, the ghosts and the arms, without the paths, motion points,
/// pivot paths, current-frame indicators and nudge, which nothing picks (ruling F-14: the pick bound).
///
/// # Errors
/// As [`build`].
pub(crate) fn build_for_pick(cx: &Cx, m: &SceneMapping, view: [f64; 2]) -> Result<StagingOverlay, CommandError> {
    build_with(cx, m, view, false)
}

/// The overlay a Motion tool press picks from (05 §5.6; design note 6 §2): the paths with their motion points and
/// current-frame indicators as drawn, besides what [`build_for_pick`] gives.
pub(crate) fn build_for_motion_pick(cx: &Cx, m: &SceneMapping, view: [f64; 2]) -> Result<StagingOverlay, CommandError> {
    build_with(cx, m, view, true)
}

/// Node `id`'s path as the scene answer draws it from the document `cx` reads (its staged document during a dry run:
/// ruling F-62's preview, so the committed path equals the last preview).
///
/// # Errors
/// As [`build_for_motion_pick`].
pub(crate) fn path_of_node(cx: &Cx, m: &SceneMapping, view: [f64; 2], id: &Id) -> Result<Option<PathAt>, CommandError> {
    Ok(build_with(cx, m, view, true)?.paths.into_iter().find(|p| p.node_id == id.as_str()))
}

/// A node's motion path as drawn (05 §9.1, §9.3), in its parent's space: the curve's own geometry, segment by segment,
/// carried to where the node's origin is sampled by the offset between the two at each keyframe, interpolated along
/// the keyframe segment. A constant segment, drawn though not travelled, is drawn from it (F-67 item 1).
pub(crate) struct PathGeometry {
    path: tt_anim::tcb::Path,
    /// For each keyframe (by its index among the points): the sampled origin minus the curve's point.
    deltas: Vec<(usize, [f64; 3])>,
}

impl PathGeometry {
    /// The geometry of node `id`'s path, `None` without two keyframes.
    pub(crate) fn of(ev: &mut Evaluator<'_, CommandError>, id: &Id) -> Result<Option<Self>, CommandError> {
        let data = ev.node(id).map_err(eval_error)?;
        let (Some(path), bar) = (data.path.clone(), data.bar) else { return Ok(None) };
        if path.key_indices().len() < 2 {
            return Ok(None);
        }
        let mut deltas = Vec::with_capacity(path.key_indices().len());
        for (j, &k) in path.key_indices().iter().enumerate() {
            let at = sample_point(ev, id, bar.scene(path.key_frame(j)), SampleWhat::Origin, SampleSpace::Parent)?;
            let q = path.points[k].pos;
            deltas.push((k, [at[0] - q[0], at[1] - q[1], at[2] - q[2]]));
        }
        Ok(Some(Self { path, deltas }))
    }

    /// The curve's segments (between consecutive points).
    pub(crate) fn segments(&self) -> usize {
        self.path.segments()
    }

    /// The parent-space point of segment `seg` at parameter `s`.
    pub(crate) fn at(&self, seg: usize, s: f64) -> [f64; 3] {
        let q = self.path.curve(seg, s);
        let i = self.deltas.partition_point(|(k, _)| *k <= seg).saturating_sub(1);
        let (a, da) = self.deltas[i.min(self.deltas.len() - 1)];
        let (b, db) = self.deltas.get(i + 1).copied().unwrap_or((a, da));
        let u = if b > a { ((seg - a) as f64 + s) / (b - a) as f64 } else { 0.0 };
        [0, 1, 2].map(|c| q[c] + da[c] + (db[c] - da[c]) * u)
    }

    /// The constant keyframe segments: (the first point's index, the next keyframe's index, their scene frames).
    fn constant(&self, bar: &tt_anim::timing::Bar) -> Vec<(usize, usize, f64, f64)> {
        let keys = self.path.key_indices();
        keys.windows(2)
            .enumerate()
            .filter(|(_, w)| self.path.points[w[0]].constant)
            .map(|(j, w)| (w[0], w[1], bar.scene(self.path.key_frame(j)), bar.scene(self.path.key_frame(j + 1))))
            .collect()
    }
}

/// The place on node `id`'s drawn path nearest view point `v` within `tolerance` view pixels, as `anim.path.point.add`'s
/// `at` takes it: the curve segment and its parameter (05 lines 450-451, 709-711; F-67 item 1: on the drawn geometry,
/// not by time, so a constant segment and a segment travelled within one frame are found like any other).
///
/// # Errors
/// The evaluator's refusals.
pub(crate) fn path_place_near(
    cx: &Cx,
    m: &SceneMapping,
    id: &Id,
    v: Point,
    tolerance: f64,
) -> Result<Option<(u32, f64)>, CommandError> {
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "picking a motion path");
    let Some(geo) = PathGeometry::of(&mut ev, id)? else { return Ok(None) };
    let parent = ev.parent_world(id, f64::from(m.frame())).map_err(eval_error)?;
    let dist = |seg: usize, s: f64| -> Option<f64> {
        place(m, parent.apply(geo.at(seg, s))).map(|a| {
            let q = crate::scene_gesture::overlay_to_view(m, a);
            (q.x - v.x).hypot(q.y - v.y)
        })
    };
    const N: usize = 32;
    let mut best: Option<(f64, usize, f64)> = None;
    for seg in 0..geo.segments() {
        ev.charge(16 * N as u64)?;
        for i in 0..=N {
            let s = i as f64 / N as f64;
            if let Some(d) = dist(seg, s)
                && best.is_none_or(|(bd, _, _)| d < bd)
            {
                best = Some((d, seg, s));
            }
        }
    }
    let Some((_, seg, s0)) = best else { return Ok(None) };
    // Refined by a golden-section search within one sample step either side.
    let (mut lo, mut hi) = ((s0 - 1.0 / N as f64).max(0.0), (s0 + 1.0 / N as f64).min(1.0));
    let g = (5f64.sqrt() - 1.0) / 2.0;
    for _ in 0..24 {
        let (a, b) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if dist(seg, a).unwrap_or(f64::INFINITY) < dist(seg, b).unwrap_or(f64::INFINITY) {
            hi = b;
        } else {
            lo = a;
        }
    }
    let s = (lo + hi) / 2.0;
    Ok(dist(seg, s)
        .filter(|d| *d <= tolerance)
        .map(|_| (u32::try_from(seg).unwrap_or(u32::MAX), (s * 1e6).round() / 1e6)))
}

fn build_with(cx: &Cx, m: &SceneMapping, view: [f64; 2], full: bool) -> Result<StagingOverlay, CommandError> {
    let doc = cx.document()?;
    let display = crate::commands::anim_display::display(cx);
    let scene = m.scene().clone();
    let frame = f64::from(m.frame());
    let mut ev = evaluator(doc, "drawing the scene views' paths");
    let mut out = StagingOverlay { display: Some(display.into()), ..StagingOverlay::default() };
    if full && let SceneMapping::Camera(chain) = m {
        let bones = crate::bone_gesture::overlay(cx, chain, display.envelopes)?;
        if !bones.is_empty() {
            out.bones = Some(bones);
        }
    }
    let nodes = displayed(cx, &scene);
    let cacheable = cx.reads_committed();
    let project = doc.project().id().as_str().to_owned();
    // The displayed nodes and their ancestors (the parents' world matrices) get their kept curves: an answer at a new
    // frame (playback) evaluates without reading any node again (ruling F-14).
    let mut chain: Vec<Id> = Vec::new();
    if cacheable && let Some(sc) = doc.scene(&scene) {
        let parents = tt_anim::hierarchy::parents(sc.tree());
        let mut seen = BTreeSet::new();
        for id in &nodes {
            let mut at = Some(id.clone());
            while let Some(n) = at {
                if !seen.insert(n.clone()) {
                    break;
                }
                at = parents.get(&n).cloned().flatten();
                chain.push(n);
            }
        }
    }
    let scene_length = doc.scene(&scene).map_or(0, |sc| doc.scene_length(sc));
    let site = Site { project: &project, scene: &scene, scene_length, cacheable };
    let missing = prime(doc, &mut ev, site, &chain);
    let s = samples(cx, &mut ev, &scene, &nodes, &display)?;
    out.thinned = s.thinned;
    let share = (MAX_TICK_FRAMES / s.nodes.len().max(1)).max(16);
    let ticks = Ticks { cacheable, project: &project, now: frame, share, view };
    let mut all_ticks: Vec<(MarkerAt, bool)> = Vec::new();
    let tick_key =
        TickKey { samples: s.clone(), mapping: format!("{m:?}"), view: [view[0].to_bits(), view[1].to_bits()] };
    let same = |k: &TickKey| {
        Rc::ptr_eq(&k.samples, &tick_key.samples) && k.mapping == tick_key.mapping && k.view == tick_key.view
    };
    let kept_ticks: Option<KeptTicks> = (cacheable && display.frame_markers)
        .then(|| TICKS.with(|t| t.borrow().iter().find(|(k, _)| same(k)).map(|(_, v)| v.clone())))
        .flatten();
    for n in &s.nodes {
        let id = &n.id;
        let parent = ev.parent_world(id, frame).map_err(eval_error)?;
        let to_overlay = |p: [f64; 3]| place(m, parent.apply(p));
        if display.frame_markers && kept_ticks.is_none() {
            let mut flags = StagingOverlay::default();
            all_ticks.extend(node_ticks(&mut ev, &ticks, n, m, &parent, &mut flags)?);
            out.thinned |= flags.thinned;
            out.capped |= flags.capped;
        }
        if !full {
            continue;
        }
        let motion_points = n
            .motion_points
            .iter()
            .filter_map(|(pid, kind, f, p)| {
                to_overlay(*p).map(|at| MotionPointAt { id: pid.clone(), kind: kind.clone(), frame: *f, at })
            })
            .collect();
        let (bar_from, bar_to) = n.bar;
        let current = match current_of(cacheable, &project, id, frame) {
            Some(p) => p,
            None => {
                let p = if (bar_from..=bar_to).contains(&frame) {
                    Some(sample_point(&mut ev, id, frame, SampleWhat::Origin, SampleSpace::Parent)?)
                } else {
                    None
                };
                if cacheable {
                    NODES.with(|t| {
                        if let Some(e) = t.borrow_mut().get_mut(&(project.clone(), id.clone())) {
                            e.current = Some((frame.to_bits(), p));
                        }
                    });
                }
                p
            }
        }
        .and_then(to_overlay);
        if let Some(pts) = &n.pivot {
            let placed = pts.iter().filter_map(|p| to_overlay(*p)).collect();
            out.pivot_paths.push(PivotPathAt {
                node_id: id.as_str().to_owned(),
                points: thin_placed(m, placed, &[], &mut out.thinned),
            });
        }
        let (placed, keys): (Vec<At>, Vec<bool>) =
            n.path.iter().zip(&n.path_keys).filter_map(|(p, k)| to_overlay(*p).map(|a| (a, *k))).unzip();
        out.paths.push(PathAt {
            node_id: id.as_str().to_owned(),
            points: thin_placed(m, placed, &keys, &mut out.thinned),
            motion_points,
            current,
        });
    }
    for g in &s.ghosts {
        let placed: Vec<At> = g.points.iter().filter_map(|p| place(m, *p)).collect();
        // A press picks ghosts from these points (4 view pixels): only the drawn answer is thinned.
        let points = if full { thin_placed(m, placed, &[], &mut out.thinned) } else { placed };
        out.ghosts.push(GhostAt {
            element_id: g.element.as_str().to_owned(),
            peg_id: g.peg.as_str().to_owned(),
            points,
        });
    }
    // The ceiling over all nodes together: the ticks always kept stay, the others are cut evenly to fit (and the answer
    // says `capped`).
    let musts = all_ticks.iter().filter(|(_, must)| *must).count();
    if all_ticks.len() > MAX_POINTS {
        out.capped = true;
        out.thinned = true;
        let room = MAX_POINTS.saturating_sub(musts);
        let others = all_ticks.len() - musts;
        let step = if room == 0 { usize::MAX } else { others.div_ceil(room) };
        let mut k = 0usize;
        all_ticks.retain(|(_, must)| {
            if *must {
                return true;
            }
            k += 1;
            (k - 1).is_multiple_of(step)
        });
    }
    out.markers = all_ticks.into_iter().map(|(t, _)| t).collect();
    match &kept_ticks {
        Some(k) => {
            if full {
                out.markers.clone_from(&k.0);
            } else {
                out.kept_ticks = Some(k.clone());
            }
            out.thinned |= k.1;
            out.capped |= k.2;
        }
        None if cacheable && display.frame_markers => {
            let kept: KeptTicks = Arc::new((out.markers.clone(), out.thinned, out.capped));
            TICKS.with(|t| {
                let mut t = t.borrow_mut();
                if t.len() >= TICK_SETS {
                    t.remove(0);
                }
                t.push((tick_key, kept));
            });
        }
        None => {}
    }
    // Element arms (05 line 374): with the Rotate tool, each selected peg with two or more attached elements.
    if display.arms && cx.ui().shell().scene_tool == "rotate" {
        // The selection as a press resolves it (peg-only mode: the parent pegs), as the furniture's (design note 2 §3).
        let selected: Vec<Id> = crate::scene_gesture::editable_selected(cx);
        for peg in selected.iter().filter(|id| kind_of(doc, id) == Some(ElementType::Peg)) {
            let (_, children) = crate::commands::anim_node::relations(doc, peg);
            let kids: Vec<Id> = children.into_iter().filter(|c| kind_of(doc, c).is_some_and(content_kind)).collect();
            if kids.len() < 2 {
                continue;
            }
            // From the peg's rotation centre (C61A-R1S-06: the same point as the Rotate tool's circle and drag).
            let centre = crate::commands::anim_eval::rotation_centre(&mut ev, peg, frame)?;
            let Some(from) = place(m, centre) else { continue };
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
    // The arrow keys' nudge for the first node the nudge moves: the staging selection as the press and the nudge's
    // completion resolve it (peg-only mode: the parent peg), its delta in that node's own parent space, by the function
    // a drag uses (ruling F-53 item 1, C61B-R2S-01: the child's vector applied to the peg moved it wrongly).
    let first = crate::scene_gesture::editable_selected(cx).into_iter().next().filter(|_| full);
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
    if cacheable {
        keep(&ev, &project, missing);
    }
    // Form 1.6: the selected motion points among the drawn ones (05 line 446).
    let selected: BTreeSet<String> =
        cx.app().selection_of(crate::commands::common::EditContext::FunctionEditor.as_str()).into_iter().collect();
    if !selected.is_empty() {
        out.point_selection = out
            .paths
            .iter()
            .flat_map(|p| p.motion_points.iter())
            .filter(|q| selected.contains(&q.id))
            .map(|q| q.id.clone())
            .collect();
    }
    Ok(out)
}

#[cfg(test)]
mod thinning {
    //! Ruling F-40 step 1 (design note 4 §8.1): a placed polyline thinned by the 2-pixel rule.
    use super::*;
    use crate::ortho_view::Ortho;
    use crate::shell::ViewType;

    /// A Top view whose overlay space is its view pixels (the rule measures there).
    fn top() -> SceneMapping {
        SceneMapping::Ortho(Ortho {
            view_id: "topView".into(),
            scene: Id::parse("sc_01K7JJN800AM1NQXW65MW2X5R5").unwrap(),
            frame: 1,
            ty: ViewType::Top,
            ppf: 1.0,
            plane_to_view: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            view_to_plane: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        })
    }

    /// The distance from `p` to the segment `a`-`b`.
    fn to_segment(p: At, a: At, b: At) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = dx * dx + dy * dy;
        let t = if len2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) };
        (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
    }

    fn to_polyline(p: At, line: &[At]) -> f64 {
        line.windows(2).map(|w| to_segment(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn a_dense_gentle_curve_keeps_few_points_each_dropped_one_within_two_pixels() {
        // 2,000 samples a tenth of a view pixel apart along a gentle arc (a path at a low zoom).
        let pts: Vec<At> = (0..2000)
            .map(|i| {
                let t = f64::from(i) * 0.1;
                [t, 20.0 * (t / 200.0).sin()]
            })
            .collect();
        let mut thinned = false;
        let kept = thin_placed(&top(), pts.clone(), &[], &mut thinned);
        assert!(thinned);
        assert!(kept.len() < 150, "{} kept of 2,000", kept.len());
        assert_eq!((kept[0], kept[kept.len() - 1]), (pts[0], pts[1999]), "the ends are kept");
        let worst = pts.iter().map(|p| to_polyline(*p, &kept)).fold(0.0, f64::max);
        assert!(worst <= TICK_PX, "a dropped point {worst} view pixels from the kept polyline");
    }

    #[test]
    fn points_farther_apart_than_two_pixels_are_all_kept() {
        // A path at a high zoom: samples 3 view pixels apart.
        let pts: Vec<At> = (0..500).map(|i| [f64::from(i) * 3.0, (f64::from(i) * 0.2).sin() * 40.0]).collect();
        let mut thinned = false;
        let kept = thin_placed(&top(), pts.clone(), &[], &mut thinned);
        assert!(!thinned);
        assert_eq!(kept, pts);
    }

    #[test]
    fn a_cusp_is_kept_however_near() {
        // Out and back along x with the turn 0.5 view pixels from the previous sample: the turn point stays.
        let mut pts: Vec<At> = (0..=20).map(|i| [f64::from(i) * 0.5, 0.0]).collect();
        pts.extend((0..20).rev().map(|i| [f64::from(i) * 0.5, 0.3]));
        let mut thinned = false;
        let kept = thin_placed(&top(), pts, &[], &mut thinned);
        assert!(thinned);
        assert!(kept.iter().any(|p| (p[0] - 10.0).abs() < 1e-9 && p[1] == 0.0), "the cusp at x = 10: {kept:?}");
    }

    #[test]
    fn every_key_point_stays_in_the_thinned_polyline() {
        // Ruling F-53 item 4: a straight dense line whose interior points the 2-pixel rule drops; the flagged ones (the
        // keys' samples) stay, so the line passes through each key's square.
        let pts: Vec<At> = (0..200).map(|i| [f64::from(i) * 0.1, 0.0]).collect();
        let keys: Vec<bool> = (0..200).map(|i| i == 37 || i == 101 || i == 150).collect();
        let mut thinned = false;
        let kept = thin_placed(&top(), pts.clone(), &keys, &mut thinned);
        assert!(thinned);
        for i in [37, 101, 150] {
            assert!(kept.contains(&pts[i]), "key sample {i} dropped: {kept:?}");
        }
        let unflagged = thin_placed(&top(), pts.clone(), &[], &mut thinned);
        assert!(!unflagged.contains(&pts[37]), "without the flags the rule drops it (the test is not vacuous)");
    }

    #[test]
    fn the_keys_frames_are_merged_into_a_coarse_sampling() {
        // Sampled every 2.5 frames from 1 (1, 3.5, 6, 8.5, 11): the keys at 3 and 7.5 (neither sampled) are merged in;
        // the one past the span is clamped to its end, which is sampled, and flags it.
        let (frames, flags) = path_frames(1.0, 11.0, 2.5, 5, &[3.0, 7.5, 40.0]);
        assert_eq!(frames, vec![1.0, 3.0, 3.5, 6.0, 7.5, 8.5, 11.0]);
        assert_eq!(flags, vec![false, true, false, false, true, false, true]);
        // A key at the last frame flags it rather than adding a point.
        let (frames, flags) = path_frames(0.0, 2.0, 1.0, 3, &[2.0]);
        assert_eq!((frames, flags), (vec![0.0, 1.0, 2.0], vec![false, false, true]));
    }

    #[test]
    fn the_ceiling_keeps_every_key() {
        let n = MAX_POINTS * 3 + 7;
        let points: Vec<[f64; 3]> = (0..n).map(|i| [i as f64, 0.0, 0.0]).collect();
        let keys: Vec<bool> = (0..n).map(|i| i % 1000 == 1).collect();
        let mut thinned = false;
        let (kept, flags) = thin_path(points, keys, &mut thinned);
        assert!(thinned && kept.len() <= MAX_POINTS + n / 1000 + 1);
        assert_eq!(flags.iter().filter(|k| **k).count(), (0..n).filter(|i| i % 1000 == 1).count());
        assert!(kept.iter().zip(&flags).all(|(p, k)| !*k || (p[0] as usize) % 1000 == 1));
    }

    #[test]
    fn short_polylines_are_left_as_they_are() {
        let mut thinned = false;
        assert_eq!(thin_placed(&top(), vec![[0.0, 0.0], [0.1, 0.0]], &[], &mut thinned), vec![[0.0, 0.0], [0.1, 0.0]]);
        assert!(!thinned);
    }
}

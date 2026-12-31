//! The compositor (06 §6.1–§6.2; ADR-0020; M3 C3.3): a frame's render list, built from the evaluated scene, and the
//! rasteriser items drawn from it. Renders, `describe_frame`, `hit_test` and the contact sheet all read this list, so
//! they agree on what is visible, in which order and where.
//!
//! - **Content**: drawing, image and annotation elements (cell-based elements with drawings). The exposed drawing at the
//!   scene frame (a cell-based element's local frame is its scene frame); a background element extends its last
//!   exposure to the scene length (04 §6.1; SI-106).
//! - **Visibility** as `anim.evaluate` reports it (SI-100): a hidden element or one under a hidden ancestor, and
//!   annotation elements (view-only, 04), are not drawn; nor are elements with no drawing at the frame, an empty
//!   drawing, or a plane at or behind the near plane. Each entry keeps its verdict.
//! - **Effects** (06 §6.2; M7 C7.2a, `render_tree`): the scopes of Clipping, Blur, Drop Shadow and a flattening Colour
//!   Transform, the colour transform of each drawable, and Shake. [`RenderList::draws`] is the tree the renderer draws;
//!   [`RenderList::entries`] lists each element once, in the same order.
//! - **Order** (SI-106): role tier (background, normal, foreground; 04 §6.1), then the world Z of the origin rounded to
//!   1e-6 field (05 §2.8; smaller Z first), then the Timeline order (index 0 of a level is the front, a parent's row
//!   above its children; back-to-front is the displayed rows bottom to top).
//! - **Projection**: an element's plane is parallel to the table plane (rotation is about Z only), so the camera's
//!   perspective takes it to output pixels by an affine map, fixed exactly by three projected points; drawing units are
//!   1/100 field (02).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tt_anim::camera::CameraView;
use tt_anim::eval::Evaluator;
use tt_anim::matrix::Mat4;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::effect::{AxesTransform, ParticleBackground};
use tt_model::entities::element::{Element, ElementType, ParamSlot, Role};
use tt_model::entities::scene::TreeNode;
use tt_registry::CommandError;
use tt_render::Item;
use tt_render::scope::{Batch, ColourTransform, Node, Scope, ScopeKind, Stamp};
use tt_vector::geom::{Affine, P, Rect};

use super::anim_common::eval_error;
use super::draw_render::Builder;
use super::render_tree::{self, Draw, Key, Kind, Look, Placed};
use super::timing::err;
use crate::app::AppContext;
use crate::effect_scene::Shown;
use crate::particles::{self, Swarm};

/// Drawing units per field (02).
pub(crate) const DU_PER_FIELD: f64 = 100.0;

/// Why an element is or is not drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Drawn (at least partly inside the frame).
    Drawn,
    /// Hidden, or under a hidden ancestor (04 §5).
    Hidden,
    /// An annotation element: view-only (04).
    Annotation,
    /// No drawing exposed at the frame.
    NoDrawing,
    /// The exposed drawing has no visible geometry.
    Empty,
    /// The element's plane is at or behind the camera's near plane (05 §2.6).
    BehindCamera,
    /// Entirely outside the camera frame.
    OutOfFrame,
    /// Left out by the request's `exclude` override (itself or an ancestor; 11 §7.5).
    Excluded,
    /// Under a Clipping's mask: it shapes the clip and is not drawn (06 §3.3).
    Mask,
    /// Under an effect's parameter element that shapes nothing at the frame: never content (06 §2.6).
    Parameter,
    /// Its Drop Shadow draws only the shadow (06 §3.4 *hide elements*).
    ShadowOnly,
}

impl Verdict {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Verdict::Drawn => "drawn",
            Verdict::Hidden => "hidden",
            Verdict::Annotation => "annotation",
            Verdict::NoDrawing => "noDrawing",
            Verdict::Empty => "empty",
            Verdict::BehindCamera => "behindCamera",
            Verdict::OutOfFrame => "outOfFrame",
            Verdict::Excluded => "excluded",
            Verdict::Mask => "mask",
            Verdict::Parameter => "effectParameter",
            Verdict::ShadowOnly => "shadowOnly",
        }
    }
}

/// One content element of a frame.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub id: Id,
    pub name: String,
    pub kind: ElementType,
    pub role: Role,
    /// The drawing shown.
    pub drawing: Option<Id>,
    /// World matrix (fields).
    pub world: Mat4,
    /// World Z of the origin (fields).
    pub z: f64,
    /// Drawing units → output pixels (when the plane is in front of the camera).
    pub to_pixel: Option<Affine>,
    /// Drawing bounds (du).
    pub bounds: Option<Rect>,
    /// Everything a hit test can reach in the drawing (du): its bounds counting invisible strokes, which bound fill
    /// zones. A point outside it hits nothing, so a pick skips the drawing.
    pub extent: Option<Rect>,
    /// Bounds in output pixels.
    pub pixel_box: Option<Rect>,
    pub verdict: Verdict,
    /// Drawn deformed by a skeleton (05 §13.3; `render_skin`): where, and with which pose.
    pub skin: Option<super::render_skin::SkinPlacement>,
    /// The opacity an opaque part of it keeps under the colour transforms above it, 0 to 1.
    pub opacity: f64,
    /// The colour transforms of its own paints.
    pub colour: ColourTransform,
    /// The flattened pictures it is in whose colour transform can make a part of them clear, innermost first
    /// ([`RenderList::fades`]).
    pub fades: Vec<usize>,
    /// The clips above it, innermost first ([`RenderList::clips`]).
    pub clips: Vec<usize>,
}

/// A flattened picture a colour transform can make a part of clear.
#[derive(Debug, Clone)]
pub(crate) struct Fade {
    pub by: ColourTransform,
    pub draws: Vec<Draw>,
}

/// A particle block as `describe_frame` and the hit tests read it, with the scopes above it as an [`Entry`] has them.
#[derive(Debug, Clone)]
pub(crate) struct Crowd {
    pub swarm: Swarm,
    /// How many entries are behind it.
    pub behind: usize,
    pub opacity: f64,
    pub fades: Vec<usize>,
    pub clips: Vec<usize>,
}

/// One thing of a render list, in the order things are drawn in.
pub(crate) enum Thing<'a> {
    Entry(&'a Entry),
    Crowd(&'a Crowd),
}

impl Thing<'_> {
    pub(crate) const fn id(&self) -> &Id {
        match self {
            Self::Entry(en) => &en.id,
            Self::Crowd(c) => &c.swarm.effect,
        }
    }
}

/// A clip of a render list.
#[derive(Debug, Clone)]
pub(crate) struct Clip {
    pub mask: Vec<Draw>,
    pub inverted: bool,
}

/// A frame's render list, back to front.
#[derive(Debug, Clone)]
pub(crate) struct RenderList {
    pub scene: Id,
    pub frame: u32,
    pub camera: Id,
    /// The camera at the frame, at the output size.
    pub view: CameraView,
    pub width: u32,
    pub height: u32,
    /// Every content element of the composition, back to front; `verdict` says whether it is drawn.
    pub entries: Vec<Entry>,
    /// The particle blocks drawn, back to front.
    pub crowds: Vec<Crowd>,
    /// What is drawn, back to front: the drawn entries in the scopes of the effects above them.
    pub draws: Vec<Draw>,
    /// The clips, for a hit test: an element outside the frame has its own too.
    pub clips: Vec<Clip>,
    /// The flattened pictures that fade, for a hit test alike.
    pub fades: Vec<Fade>,
    /// Output pixels of this list for each pixel of the scene's output size: a blur's radius follows it (06 §3.5).
    pub scale: f64,
    /// The effects that act at the frame.
    pub effects: BTreeSet<Id>,
    /// What an effect could not do (`fx.shadowDegenerate`).
    pub warnings: Vec<serde_json::Value>,
    /// For a view's own list (`never_wait`) with effects in its picture: the tree before anything outside the frame
    /// left it, for the view also shows the table around the frame.
    pub shown: Option<crate::effect_scene::Shown>,
}

/// What to build.
pub(crate) struct Request<'a> {
    pub scene: &'a Id,
    pub frame: u32,
    pub camera: Option<&'a Id>,
    pub width: u32,
    pub height: u32,
    /// Only these elements (composition `element`); `None`: every element.
    pub only: Option<&'a BTreeSet<Id>>,
    /// Render-time visibility overrides (11 §7.5 `include`/`exclude`); never written to the document.
    pub overrides: &'a Overrides,
    /// Never wait for the system font list (the window's state reads; ruling E-43): while it is not read, a drawing with
    /// text that would be drawn has unknown bounds (verdict `empty`) until the window reads again.
    pub never_wait: bool,
    /// Whether effects are drawn: always, but in a draft with the all-effects switch off (06 §2.9). Off, every element
    /// is drawn as if no effect existed, a mask's drawings included.
    pub effects: bool,
    /// A view's current element (ruling G-46 item 2): with nothing to draw at the frame it keeps its place in the view's
    /// own tree ([`RenderList::shown`]), for the ink a tool holds on it. No picture is another for it.
    pub stand: Option<&'a Id>,
}

/// Render-time visibility overrides (11 §7.5; C33-R1-05): `exclude` leaves out the listed elements and their
/// descendants, as hiding them would; `include` shows the listed elements even when they are hidden, under a hidden
/// ancestor, or annotations (view-only). An element in both lists is excluded. The document is never changed.
#[derive(Debug, Clone, Default)]
pub(crate) struct Overrides {
    pub include: BTreeSet<Id>,
    pub exclude: BTreeSet<Id>,
}

impl Overrides {
    /// No override.
    pub(crate) const NONE: Overrides = Overrides { include: BTreeSet::new(), exclude: BTreeSet::new() };
}

/// The excluded elements with their descendants.
fn excluded_subtrees(nodes: &[TreeNode], exclude: &BTreeSet<Id>, inherited: bool, out: &mut BTreeSet<Id>) {
    for n in nodes {
        let x = inherited || exclude.contains(&n.id);
        if x {
            out.insert(n.id.clone());
        }
        excluded_subtrees(&n.children, exclude, x, out);
    }
}

/// The elements hidden in their scene, themselves or through an ancestor (as `anim.evaluate`, SI-100), in one walk
/// of the tree (a search per element is quadratic in the scene's size).
fn hidden_subtrees(doc: &Document, nodes: &[TreeNode], inherited: bool, out: &mut BTreeSet<Id>) {
    for n in nodes {
        let x = inherited || doc.element(&n.id).is_some_and(|e| !*e.visible_in_scene());
        if x {
            out.insert(n.id.clone());
        }
        hidden_subtrees(doc, &n.children, x, out);
    }
}

/// The drawing an element shows at a scene frame, with a background element's last exposure extended to the scene
/// length (04 §6.1).
pub(crate) fn shown_drawing(doc: &Document, e: &Element, frame: u32, scene_length: u64) -> Option<Id> {
    if let Some(d) = AppContext::exposed_drawing(doc, e.id(), frame) {
        return Some(d);
    }
    if *e.role() != Role::Background || u64::from(frame) > scene_length {
        return None;
    }
    let runs = e.exposure().as_ref()?;
    let total: u64 = runs.iter().map(|(_, n)| u64::from(*n)).sum();
    if u64::from(frame) <= total {
        return None;
    }
    runs.iter().rev().find_map(|(d, _)| d.clone())
}

fn tier(role: Role) -> u8 {
    match role {
        Role::Background => 0,
        Role::Normal | Role::Envelope => 1,
        Role::Foreground => 2,
    }
}

/// Depths closer than this to a group's anchor are ties, ordered by the Timeline (05 §2.8).
pub(crate) const DEPTH_TIE: f64 = 1e-6;

/// The affine map drawing units → output pixels of a plane with world matrix `world`, or `None` when it is at or behind
/// the near plane.
pub(crate) fn plane_to_pixel(view: &CameraView, world: &Mat4) -> Option<Affine> {
    let at = |x: f64, y: f64| view.project(world.apply([x, y, 0.0])).pixel;
    let (o, a, b) = (at(0.0, 0.0)?, at(1.0, 0.0)?, at(0.0, 1.0)?);
    Some(Affine([
        (a[0] - o[0]) / DU_PER_FIELD,
        (a[1] - o[1]) / DU_PER_FIELD,
        (b[0] - o[0]) / DU_PER_FIELD,
        (b[1] - o[1]) / DU_PER_FIELD,
        o[0],
        o[1],
    ]))
}

/// The box of `r` through `m`.
pub(crate) fn map_rect(m: &Affine, r: &Rect) -> Rect {
    let c = [P::new(r.min_x, r.min_y), P::new(r.max_x, r.min_y), P::new(r.max_x, r.max_y), P::new(r.min_x, r.max_y)];
    c.iter().skip(1).fold(Rect::of(m.apply(c[0])), |acc, p| acc.with(m.apply(*p)))
}

/// An entry's bounds and extent (see [`build`]).
fn entry_bounds(
    d: Option<&tt_model::entities::drawing::Drawing>,
    may_draw: bool,
    never_wait: bool,
) -> Result<(Option<Rect>, Option<Rect>), CommandError> {
    let Some(d) = d else { return Ok((None, None)) };
    // The pre-(b) render list, for the before-and-after test (dev-only; always off in a product).
    if tt_vector::fonts::eager_text_bounds() {
        return Ok((crate::fonts_gate::drawing_bounds(d, false)?, crate::fonts_gate::drawing_bounds(d, true)?));
    }
    if let (Some(b), Some(e)) =
        (crate::fonts_gate::drawing_bounds_now(d, false), crate::fonts_gate::drawing_bounds_now(d, true))
    {
        return Ok((b, e));
    }
    if !may_draw || never_wait {
        return Ok((None, None));
    }
    Ok((crate::fonts_gate::drawing_bounds(d, false)?, crate::fonts_gate::drawing_bounds(d, true)?))
}

/// What a shared render list depends on besides the document: the project and revision, the request, and whether the
/// system font list is read (before it is, a text's bounds are unknown under `never_wait`).
#[derive(PartialEq)]
struct SharedKey {
    project: String,
    /// The project's opening (`OpenProject::generation`): revisions repeat across a reopen (C61A-R1S-04).
    generation: u64,
    rev: u64,
    scene: Id,
    frame: u32,
    width: u32,
    height: u32,
    never_wait: bool,
    effects: bool,
    stand: Option<Id>,
    fonts_read: bool,
}

/// Render lists kept per thread (the document thread answers the views and their presses).
const SHARED: usize = 4;

thread_local! {
    static LISTS: std::cell::RefCell<Vec<(SharedKey, std::rc::Rc<RenderList>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// [`build`] for the scene views' answers and presses (M6 C6.1, ruling F-14): the list of a plain request (the scene's
/// current camera, every element, no override) on the committed document is kept by revision, so a press after the
/// answer that drew the view, and the other views of the same frame, build none.
///
/// # Errors
/// As [`build`].
pub(crate) fn shared(
    cx: &crate::cx::Cx,
    req: &Request<'_>,
    ev: &mut Evaluator<'_, CommandError>,
) -> Result<std::rc::Rc<RenderList>, CommandError> {
    let doc = cx.document()?;
    let plain = req.camera.is_none()
        && req.only.is_none()
        && req.overrides.include.is_empty()
        && req.overrides.exclude.is_empty()
        && cx.reads_committed();
    if !plain {
        return build(doc, req, ev).map(std::rc::Rc::new);
    }
    let key = SharedKey {
        project: doc.project().id().as_str().to_owned(),
        generation: cx.project().map_or(0, |p| p.generation),
        rev: doc.document_rev(),
        scene: req.scene.clone(),
        frame: req.frame,
        width: req.width,
        height: req.height,
        never_wait: req.never_wait,
        effects: req.effects,
        stand: req.stand.cloned(),
        fonts_read: crate::fonts_gate::now().is_some(),
    };
    if let Some(hit) = LISTS.with(|l| l.borrow().iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())) {
        return Ok(hit);
    }
    let made = std::rc::Rc::new(build(doc, req, ev)?);
    LISTS.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() >= SHARED {
            l.remove(0);
        }
        l.push((key, made.clone()));
    });
    Ok(made)
}

/// Builds the render list of a frame.
///
/// # Errors
/// `render.noCamera` when the scene has no camera to render through; `anim.notFound` for an unknown camera; the
/// evaluator's typed refusals (`anim.valueOutOfRange`, `limit.exceeded`, `command.timeout`).
pub(crate) fn build(
    doc: &Document,
    req: &Request<'_>,
    ev: &mut Evaluator<'_, CommandError>,
) -> Result<RenderList, CommandError> {
    let scene = doc
        .scene(req.scene)
        .ok_or_else(|| err("ref.notFound", format!("no scene `{}`", req.scene), serde_json::json!({})))?;
    let camera = match req.camera {
        Some(c) => c.clone(),
        None => scene.current_camera_id().clone().ok_or_else(|| {
            err(
                "render.noCamera",
                format!("scene `{}` has no camera to render through", scene.name()),
                serde_json::json!({ "sceneId": scene.id().as_str() }),
            )
        })?,
    };
    let f = f64::from(req.frame);
    let view = render_tree::picture_camera(doc, ev, &camera, f, req.effects, (req.width, req.height))?;
    let mut excluded = BTreeSet::new();
    if !req.overrides.exclude.is_empty() {
        excluded_subtrees(scene.tree(), &req.overrides.exclude, false, &mut excluded);
    }
    let mut hidden = BTreeSet::new();
    hidden_subtrees(doc, scene.tree(), false, &mut hidden);
    let mut walk = Walk {
        doc,
        req,
        ev,
        view,
        length: doc.scene_length(scene),
        excluded,
        hidden,
        skins: super::render_skin::Skins::new(doc, scene),
        rank: tt_anim::hierarchy::count(scene.tree()),
        entries: Vec::new(),
        effects: BTreeSet::new(),
        shadows: BTreeMap::new(),
        warnings: Vec::new(),
    };
    let mut draws = walk.nodes(scene.tree(), [0.0; 3])?;
    render_tree::back_to_front(&mut draws);
    let Walk { mut entries, effects, shadows, warnings, view, .. } = walk;
    let scale = f64::from(req.width) / f64::from((*doc.project().camera_width()).max(1));
    let (Marks { clips, fades, crowds, .. }, shown) = settle(&mut entries, &mut draws, shadows, &view, req, scale);
    Ok(RenderList {
        scene: req.scene.clone(),
        frame: req.frame,
        camera,
        view,
        width: req.width,
        height: req.height,
        entries,
        crowds,
        draws,
        clips,
        fades,
        scale,
        effects,
        warnings,
        shown,
    })
}

/// Puts the entries in the order they are drawn in, drops from `draws` what cannot be seen, and completes the verdicts:
/// an element outside the frame whose blur comes into it is drawn.
fn settle(
    entries: &mut Vec<Entry>,
    draws: &mut Vec<Draw>,
    shadows: BTreeMap<Id, (Mat4, AxesTransform)>,
    view: &CameraView,
    req: &Request<'_>,
    scale: f64,
) -> (Marks, Option<Shown>) {
    let mut order = Vec::with_capacity(entries.len());
    listed(draws, &mut order);
    let mut place = vec![0; entries.len()];
    for (new, old) in order.iter().enumerate() {
        if let Some(p) = place.get_mut(*old) {
            *p = new;
        }
    }
    let mut sorted: Vec<(usize, Entry)> = place.iter().copied().zip(std::mem::take(entries)).collect();
    sorted.sort_by_key(|(at, _)| *at);
    *entries = sorted.into_iter().map(|(_, e)| e).collect();
    render_tree::each(draws, &mut |p| p.entry = place.get(p.entry).copied().unwrap_or(p.entry));
    let shown = if req.never_wait { Shown::of(draws, shadows) } else { None };
    render_tree::prune(draws);
    // A shadow's copies are placed now that every map above them is known.
    render_tree::each(draws, &mut |p| {
        let (Some(map), Some(en)) = (p.moved, entries.get(p.entry)) else { return };
        p.skin = en.skin.as_ref().and_then(|s| s.moved(view, &map));
        p.to_pixel = plane_to_pixel(view, &map.mul(&en.world));
    });
    let mut marks = Marks::default();
    marks.annotate(draws, entries);
    let frame = Rect { min_x: 0.0, min_y: 0.0, max_x: f64::from(req.width), max_y: f64::from(req.height) };
    render_tree::cull(draws, frame, scale, &mut |p| {
        let en = entries.get(p.entry)?;
        if p.moved.is_none() { en.pixel_box } else { box_of(p.skin.as_ref(), p.to_pixel.as_ref(), en.bounds.as_ref()) }
    });
    render_tree::each(draws, &mut |p| {
        if let Some(en) = entries.get_mut(p.entry)
            && p.moved.is_none()
            && en.verdict == Verdict::OutOfFrame
        {
            en.verdict = Verdict::Drawn;
        }
    });
    (marks, shown)
}

/// What is noted on each entry of the scopes above it, for `describe_frame` and the hit tests.
#[derive(Default)]
struct Marks {
    clips: Vec<Clip>,
    fades: Vec<Fade>,
    /// The transforms of the flatten scopes around, outermost first.
    above: Vec<ColourTransform>,
    /// The clips around.
    cut: Vec<usize>,
    /// The flattened pictures around that fade.
    faded: Vec<usize>,
    crowds: Vec<Crowd>,
    /// The entries passed, in the order they are drawn in.
    passed: usize,
}

impl Marks {
    fn annotate(&mut self, draws: &[Draw], entries: &mut [Entry]) {
        for d in draws {
            let g = match d {
                Draw::One(p) => {
                    if let Some(en) = entries.get_mut(p.entry) {
                        let opaque = p.colour.alpha(255.0);
                        en.opacity = self.above.iter().rev().fold(opaque, |a, t| t.alpha(a)) / 255.0;
                        en.colour = p.colour;
                        en.clips = self.cut.iter().rev().copied().collect();
                        en.fades = self.faded.iter().rev().copied().collect();
                    }
                    self.passed = self.passed.max(p.entry.saturating_add(1));
                    continue;
                }
                Draw::Particles(s) => {
                    self.crowds.push(Crowd {
                        swarm: (**s).clone(),
                        behind: self.passed,
                        opacity: self.above.iter().rev().fold(s.colour.alpha(255.0), |a, t| t.alpha(a)) / 255.0,
                        clips: self.cut.iter().rev().copied().collect(),
                        fades: self.faded.iter().rev().copied().collect(),
                    });
                    continue;
                }
                Draw::Scope(g) => g,
            };
            match &g.kind {
                Kind::Shadow { .. } => {}
                Kind::Blur { .. } => self.annotate(&g.draws, entries),
                Kind::Flatten(t) => {
                    self.above.push(*t);
                    if t.fades() {
                        self.faded.push(self.fades.len());
                        self.fades.push(Fade { by: *t, draws: g.draws.clone() });
                    }
                    self.annotate(&g.draws, entries);
                    if t.fades() {
                        self.faded.pop();
                    }
                    self.above.pop();
                }
                Kind::Clip { mask, inverted } => {
                    self.cut.push(self.clips.len());
                    self.clips.push(Clip { mask: mask.clone(), inverted: *inverted });
                    self.annotate(&g.draws, entries);
                    self.cut.pop();
                }
            }
        }
    }
}

/// The entries of `draws` in order, a mask's before what it clips, each once (a shadow's copies are not listed).
fn listed(draws: &[Draw], out: &mut Vec<usize>) {
    for d in draws {
        match d {
            Draw::One(p) => out.push(p.entry),
            Draw::Particles(_) => {}
            Draw::Scope(g) => match &g.kind {
                Kind::Shadow { .. } => {}
                Kind::Clip { mask, .. } => {
                    listed(mask, out);
                    listed(&g.draws, out);
                }
                Kind::Flatten(_) | Kind::Blur { .. } => listed(&g.draws, out),
            },
        }
    }
}

/// The pixel box of drawing bounds `bounds` where they are drawn.
fn box_of(
    skin: Option<&super::render_skin::SkinPlacement>,
    to_pixel: Option<&Affine>,
    bounds: Option<&Rect>,
) -> Option<Rect> {
    match (skin, to_pixel, bounds) {
        (Some(s), Some(_), Some(b)) => Some(s.pixel_box(b)),
        (None, Some(m), Some(b)) => Some(map_rect(m, b)),
        _ => None,
    }
}

/// One walk of a scene's elements, in displayed Timeline order (front first, a parent before its children).
struct Walk<'w, 'a, 'd> {
    doc: &'w Document,
    req: &'w Request<'a>,
    ev: &'w mut Evaluator<'d, CommandError>,
    view: CameraView,
    length: u64,
    excluded: BTreeSet<Id>,
    hidden: BTreeSet<Id>,
    skins: super::render_skin::Skins<'w>,
    /// Elements not yet reached: the next one's back-to-front rank, plus one.
    rank: usize,
    entries: Vec<Entry>,
    effects: BTreeSet<Id>,
    /// Each Drop Shadow that acts: its world matrix and its transform.
    shadows: BTreeMap<Id, (Mat4, AxesTransform)>,
    warnings: Vec<serde_json::Value>,
}

impl Walk<'_, '_, '_> {
    /// What the elements of `nodes` and everything under them draw. `shift` is the displacement (scene fields) of the
    /// Shakes above them.
    fn nodes(&mut self, nodes: &[TreeNode], shift: [f64; 3]) -> Result<Vec<Draw>, CommandError> {
        let mut out = Vec::new();
        for n in nodes {
            out.extend(self.node(n, shift)?);
        }
        Ok(out)
    }

    fn node(&mut self, n: &TreeNode, shift: [f64; 3]) -> Result<Vec<Draw>, CommandError> {
        self.rank = self.rank.saturating_sub(1);
        let rank = self.rank;
        let doc = self.doc;
        let Some(e) = doc.element(&n.id) else { return self.nodes(&n.children, shift) };
        let kind = *e.element_type();
        if kind.is_effect() {
            return self.effect(n, e, rank, shift);
        }
        if kind == ElementType::Skeleton {
            self.skins.shift(&n.id, shift);
        }
        let mut out = Vec::new();
        if matches!(kind, ElementType::Drawing | ElementType::Image | ElementType::Annotation)
            && self.req.only.is_none_or(|only| only.contains(&n.id))
        {
            out.push(self.content(e, rank, shift)?);
        }
        out.extend(self.nodes(&n.children, shift)?);
        Ok(out)
    }

    /// What an effect makes of its sub-tree (06 §2.4, §6.2).
    fn effect(&mut self, n: &TreeNode, e: &Element, rank: usize, shift: [f64; 3]) -> Result<Vec<Draw>, CommandError> {
        let (doc, f) = (self.doc, f64::from(self.req.frame));
        let acts = self.req.effects && render_tree::in_span(e, f);
        let look = if acts { render_tree::look(self.ev, e, f)? } else { Look::Plain };
        let world = if acts { self.ev.world(&n.id, f).map_err(eval_error)? } else { Mat4::IDENTITY };
        let world = moved_by(&world, shift);
        let below = match &look {
            Look::Shake(d) => {
                let d = render_tree::turned(&world, *d);
                [shift[0] + d[0], shift[1] + d[1], shift[2] + d[2]]
            }
            _ => shift,
        };
        // What stands under a parameter element (a mask, sprites) is kept apart from the content.
        let (mut inside, mut mask, mut sprites) = (Vec::new(), Vec::new(), Vec::new());
        for c in &n.children {
            let slot = doc.element(&c.id).and_then(|p| *p.slot());
            match slot {
                Some(ParamSlot::Mask) => mask.extend(self.node(c, shift)?),
                Some(ParamSlot::Sprites) => sprites.extend(self.node(c, shift)?),
                _ => inside.extend(self.node(c, below)?),
            }
        }
        if acts {
            self.effects.insert(n.id.clone());
        }
        let swarm = if acts { self.swarm(n, e, rank, &world, &inside)? } else { None };
        let entries = &mut self.entries;
        let mut name = |at: usize, why: Verdict| {
            if let Some(en) = entries.get_mut(at)
                && matches!(en.verdict, Verdict::Drawn | Verdict::OutOfFrame)
            {
                en.verdict = why;
            }
        };
        render_tree::leave_out(&mut sprites, |at| name(at, Verdict::Parameter));
        inside.extend(swarm);
        inside.extend(sprites);
        let key = Key { tier: tier(*e.role()), z: world.translation()[2], rank: rank_key(rank) };
        let scope =
            |kind, draws| Draw::Scope(render_tree::Group { effect: n.id.clone(), kind, draws, key, fixed: false });
        // Nothing to composite: an effect without content stands nowhere in the order.
        if inside.is_empty() && mask.is_empty() {
            return Ok(inside);
        }
        match look {
            Look::Clip { inverted } => {
                // The mask's elements shape the clip: they are drawn into the mask only.
                render_tree::each(&mut mask, &mut |p| {
                    if p.moved.is_none() {
                        name(p.entry, Verdict::Mask);
                    }
                });
                return Ok(vec![scope(Kind::Clip { mask, inverted }, inside)]);
            }
            _ if self.req.effects => {
                render_tree::leave_out(&mut mask, |at| name(at, Verdict::Parameter));
                inside.extend(mask);
            }
            _ => inside.extend(mask),
        }
        Ok(match look {
            Look::Colour { transform, flatten: true } => vec![scope(Kind::Flatten(transform), inside)],
            Look::Colour { transform, flatten: false } => {
                render_tree::tint(&mut inside, &n.id, &transform);
                inside
            }
            Look::Blur { radius, angle } => vec![scope(Kind::Blur { radius, angle }, inside)],
            Look::Shadow(p) => {
                // Shadows under shadows double: the copies are charged before they are made.
                self.ev.charge(render_tree::count(&inside).saturating_mul(tt_anim::eval::NODE_FRAME_COST))?;
                let map = render_tree::shadow_map(&world, &p.transform);
                self.shadows.insert(n.id.clone(), (world, p.transform));
                if map.is_none() {
                    self.warnings.push(serde_json::json!({ "code": "fx.shadowDegenerate", "effectId": n.id.as_str() }));
                }
                render_tree::shadow(inside, &n.id, &p, map, |at| name(at, Verdict::ShadowOnly))
            }
            Look::Shake(_) | Look::Plain | Look::Clip { .. } => inside,
        })
    }

    /// The block a particle effect shows, in front of its own children (SI-269). `None` for another effect, and between
    /// blocks.
    fn swarm(
        &self,
        n: &TreeNode,
        e: &Element,
        rank: usize,
        world: &Mat4,
        inside: &[Draw],
    ) -> Result<Option<Draw>, CommandError> {
        if !matches!(e.element_type(), ElementType::ParticleNature | ElementType::ParticleImpact) {
            return Ok(None);
        }
        let Some((block, input, sprites)) = particles::shown(self.doc, e, Some(n), self.req.frame)? else {
            return Ok(None);
        };
        // One that may hold no particle draws nothing, as a drawing element without a drawing.
        if block.fixed.max_particles == 0 && block.fixed.background == ParticleBackground::Transparent {
            return Ok(None);
        }
        let included = self.req.overrides.include.contains(&n.id);
        let live = !self.excluded.contains(&n.id)
            && (included || !self.hidden.contains(&n.id))
            && self.req.only.is_none_or(|only| only.contains(&n.id));
        let own = Key { tier: tier(*e.role()), z: world.translation()[2], rank: rank_key(rank) };
        Ok(Some(Draw::Particles(Box::new(Swarm {
            effect: n.id.clone(),
            block: block.id,
            input,
            frame: i32::try_from(self.req.frame).unwrap_or(i32::MAX),
            background: block.fixed.background,
            sprites,
            world: *world,
            moved: None,
            colour: ColourTransform::IDENTITY,
            live,
            fixed: false,
            key: render_tree::before(inside).unwrap_or(own),
        }))))
    }

    /// A content element's entry, and its drawing.
    fn content(&mut self, e: &Element, rank: usize, shift: [f64; 3]) -> Result<Draw, CommandError> {
        let (doc, req, id) = (self.doc, self.req, e.id());
        let f = f64::from(req.frame);
        let kind = *e.element_type();
        let still = self.ev.world(id, f).map_err(eval_error)?;
        let world = moved_by(&still, shift);
        let drawing = shown_drawing(doc, e, req.frame, self.length);
        let shown = drawing.as_ref().and_then(|d| doc.drawing(d));
        let included = req.overrides.include.contains(id);
        let (excluded, hidden) = (self.excluded.contains(id), self.hidden.contains(id));
        // Ruling E-43 (b): a text node's bounds need the font list. They are computed for every entry once it is read
        // (the list is then what it always was); before that only for an entry that may be drawn, waiting for the list
        // within the bound, and never for one that cannot be drawn, whose bounds no reader uses.
        let may_draw =
            !excluded && (included || !hidden) && (included || kind != ElementType::Annotation) && drawing.is_some();
        let (bounds, extent) = entry_bounds(shown, may_draw, req.never_wait)?;
        let to_pixel = plane_to_pixel(&self.view, &world);
        // A skin element drawn deformed has its deformed box (05 §13.3; design note 11 §4.3).
        let skin = if may_draw { self.skins.placement(self.ev, &self.view, id, &world, f)? } else { None };
        let pixel_box = box_of(skin.as_ref(), to_pixel.as_ref(), bounds.as_ref());
        let verdict = if excluded {
            Verdict::Excluded
        } else if !included && hidden {
            Verdict::Hidden
        } else if !included && kind == ElementType::Annotation {
            Verdict::Annotation
        } else if drawing.is_none() {
            Verdict::NoDrawing
        } else if bounds.is_none() {
            Verdict::Empty
        } else if to_pixel.is_none() {
            Verdict::BehindCamera
        } else if pixel_box.is_some_and(|b| {
            b.max_x <= 0.0 || b.min_x >= f64::from(req.width) || b.max_y <= 0.0 || b.min_y >= f64::from(req.height)
        }) {
            Verdict::OutOfFrame
        } else {
            Verdict::Drawn
        };
        let z = world.translation()[2];
        let vacant =
            req.stand == Some(id) && matches!(verdict, Verdict::Empty | Verdict::NoDrawing) && to_pixel.is_some();
        let placed = Placed {
            entry: self.entries.len(),
            moved: None,
            colour: ColourTransform::IDENTITY,
            live: vacant || matches!(verdict, Verdict::Drawn | Verdict::OutOfFrame),
            vacant,
            fixed: false,
            key: Key { tier: tier(*e.role()), z, rank: rank_key(rank) },
            to_pixel: None,
            skin: None,
        };
        self.entries.push(Entry {
            id: id.clone(),
            name: e.name().clone(),
            kind,
            role: *e.role(),
            drawing,
            z,
            world,
            to_pixel,
            bounds,
            extent,
            pixel_box,
            verdict,
            skin,
            opacity: 1.0,
            colour: ColourTransform::IDENTITY,
            fades: Vec::new(),
            clips: Vec::new(),
        });
        Ok(Draw::One(Box::new(placed)))
    }
}

/// A Timeline rank as a [`Key`] holds it.
fn rank_key(rank: usize) -> i64 {
    i64::try_from(rank).unwrap_or(i64::MAX / 2).saturating_mul(2)
}

/// `world` moved by `d` scene fields; without a move its bits are kept.
pub(crate) fn moved_by(world: &Mat4, d: [f64; 3]) -> Mat4 {
    if d == [0.0; 3] { *world } else { Mat4::translate(d[0], d[1], d[2]).mul(world) }
}

/// Warns that skin element `element` is drawn undeformed, its weights past `docs/canvas-format.md` §18.6's bound
/// (`reached` the pairs its geometry would have held): `render.skinTooLarge`, never silently (design note 12 §5, §9).
fn undeformed(b: &mut Builder, element: &str, reached: Option<usize>) {
    b.warnings.push(serde_json::json!({
        "code": "render.skinTooLarge",
        "objectId": element,
        "colourId": null,
        "weights": reached,
        "limit": tt_render::skin::MAX_WEIGHTS,
    }));
}

/// A frame ready for the renderer.
#[derive(Debug, Clone)]
pub(crate) struct Picture {
    /// What to draw, back to front, in output pixels; the scopes' boxes are set when it is rendered.
    pub nodes: Vec<Node>,
    /// The effect of each scope, by its tag.
    pub effects: Vec<Id>,
    /// Objects not drawn and why, and what an effect could not do.
    pub warnings: Vec<serde_json::Value>,
    /// The work used.
    pub work: u64,
    /// Images and textures are sampled filtered.
    pub smooth: bool,
}

impl Picture {
    /// The picture through `m` (a view's output pixels → its own): a blur's radius and direction follow the view.
    pub(crate) fn through(mut self, m: &Affine) -> Self {
        fn nodes(list: &mut [Node], m: &Affine, scale: f64, turn: f64) {
            for n in list {
                match n {
                    Node::Items(items) => {
                        *items = vec![Item::Layer { transform: m.0, items: std::mem::take(items) }];
                    }
                    Node::Batch(b) => {
                        for p in &mut b.places {
                            p.transform = m.then_after(&Affine(p.transform)).0;
                        }
                    }
                    Node::Scope(s) => {
                        match &mut s.kind {
                            ScopeKind::Clip { mask, .. } => nodes(mask, m, scale, turn),
                            ScopeKind::Blur { radius, angle } => {
                                *radius *= scale;
                                *angle = angle.map(|a| a - turn);
                            }
                            ScopeKind::Flatten(_) | ScopeKind::Silhouette { .. } => {}
                        }
                        nodes(&mut s.nodes, m, scale, turn);
                    }
                }
            }
        }
        // Pixels run down, so a view turned clockwise turns a direction the other way.
        nodes(&mut self.nodes, m, m.det().abs().sqrt(), tt_anim::num::atan2_deg(m.0[1], m.0[0]));
        self
    }
}

/// The picture of a render list: each drawing built in drawing units, its paints under its colour transform, in a layer
/// that takes it to output pixels, in the scopes of the effects above it.
///
/// # Errors
/// `limit.exceeded` past the render work budget or the memory textures may hold; the planar map's errors.
pub(crate) fn picture(
    doc: &Document,
    blobs: Option<&tt_persist::container::Blobs>,
    cache: &crate::planar::SharedCache,
    list: &RenderList,
    work: u64,
) -> Result<Picture, CommandError> {
    let (nodes, mut painter) = nodes_of(doc, blobs, cache, list, &list.draws, work)?;
    let mut warnings = list.warnings.clone();
    warnings.append(&mut painter.b.warnings);
    Ok(Picture { nodes, work: painter.b.work(), effects: painter.effects, warnings, smooth: true })
}

impl RenderList {
    /// Everything that is listed, back to front.
    pub(crate) fn things(&self) -> Vec<Thing<'_>> {
        let mut crowds = self.crowds.iter().peekable();
        let mut out = Vec::with_capacity(self.entries.len() + self.crowds.len());
        for (i, en) in self.entries.iter().enumerate() {
            while let Some(c) = crowds.next_if(|c| c.behind <= i) {
                out.push(Thing::Crowd(c));
            }
            out.push(Thing::Entry(en));
        }
        out.extend(crowds.map(Thing::Crowd));
        out
    }

    /// How many particles a block has at the frame, and the output pixels they are in, whole ones; `None` where none of
    /// them is in front of the camera.
    ///
    /// # Errors
    /// As [`picture`].
    pub(crate) fn extent(
        &self,
        doc: &Document,
        blobs: Option<&tt_persist::container::Blobs>,
        cache: &crate::planar::SharedCache,
        c: &Crowd,
    ) -> Result<(usize, Option<Rect>), CommandError> {
        const FAR: i32 = 1 << 24;
        let mut swarm = c.swarm.clone();
        swarm.background = ParticleBackground::Transparent;
        let count =
            particles::stepped(doc, cache, &swarm.sprites, (&swarm.block, &swarm.input), swarm.frame)?.places.len();
        let (mut nodes, _) = nodes_of(doc, blobs, cache, self, &[Draw::Particles(Box::new(swarm))], 0)?;
        let [x0, y0, x1, y1] = tt_render::scope::fit(&mut nodes, [-FAR, -FAR, FAR, FAR]).map(f64::from);
        Ok((count, (x0 < x1 && y0 < y1).then_some(Rect { min_x: x0, min_y: y0, max_x: x1, max_y: y1 })))
    }
}

/// The nodes of `draws`, and the painter that made them.
fn nodes_of<'p>(
    doc: &'p Document,
    blobs: Option<&'p tt_persist::container::Blobs>,
    cache: &'p crate::planar::SharedCache,
    list: &'p RenderList,
    draws: &[Draw],
    work: u64,
) -> Result<(Vec<Node>, Painter<'p>), CommandError> {
    let styles = super::colour_model::styles_in(doc, Some(&list.scene));
    let mut uses = BTreeMap::new();
    used(draws, &mut uses);
    let mut painter = Painter {
        doc,
        cache,
        list,
        b: Builder::in_drawing_units(doc, blobs, styles, work),
        uses,
        kept: BTreeMap::new(),
        stepped: Vec::new(),
        effects: Vec::new(),
    };
    let nodes = painter.nodes(draws)?;
    Ok((nodes, painter))
}

/// What a hit test asks of a render list at one output pixel (06 §6.8: a hit matches the visible picture). What it finds
/// out about a scope is kept, since what is under the point shares it.
pub(crate) struct Sight<'a> {
    pub doc: &'a Document,
    pub blobs: Option<&'a tt_persist::container::Blobs>,
    pub cache: &'a crate::planar::SharedCache,
    pub list: &'a RenderList,
    pub at: P,
    clips: BTreeMap<usize, bool>,
    fades: BTreeMap<usize, bool>,
}

impl<'a> Sight<'a> {
    pub(crate) fn new(
        doc: &'a Document,
        blobs: Option<&'a tt_persist::container::Blobs>,
        cache: &'a crate::planar::SharedCache,
        list: &'a RenderList,
        at: P,
    ) -> Self {
        Self { doc, blobs, cache, list, at, clips: BTreeMap::new(), fades: BTreeMap::new() }
    }

    /// The alpha of `draws` at the pixel, `None` far outside the picture.
    ///
    /// # Errors
    /// As [`picture`].
    fn alpha(&self, draws: &[Draw]) -> Result<Option<u8>, CommandError> {
        if !(self.at.x.abs() < 1e6 && self.at.y.abs() < 1e6) {
            return Ok(None);
        }
        let (x, y) = (self.at.x.floor() as i32, self.at.y.floor() as i32);
        let mut nodes = nodes_of(self.doc, self.blobs, self.cache, self.list, draws, 0)?.0;
        let bounds = [x, y, x + 1, y + 1];
        tt_render::scope::fit(&mut nodes, bounds);
        let one = Scope { kind: ScopeKind::Flatten(ColourTransform::IDENTITY), bounds, nodes, tag: 0 };
        let pixel =
            tt_render::scope_image(&one).map_err(|e| err("render.failed", e.to_string(), serde_json::json!({})))?;
        Ok(Some(pixel.get(3).copied().unwrap_or(0)))
    }

    /// Whether a particle of `c` or its background is at the pixel.
    ///
    /// # Errors
    /// As [`picture`].
    pub(crate) fn covered(&self, c: &Crowd) -> Result<bool, CommandError> {
        Ok(self.alpha(&[Draw::Particles(Box::new(c.swarm.clone()))])?.is_some_and(|a| a > 0))
    }

    /// Whether the scopes above something, as an [`Entry`] has them, leave the pixel to be seen: each clip where its mask covers the pixel at all, or
    /// (inverted) does not cover it whole; each flattened picture where its colour transform does not make it clear.
    ///
    /// # Errors
    /// As [`picture`].
    pub(crate) fn through(&mut self, clips: &[usize], fades: &[usize]) -> Result<bool, CommandError> {
        for at in clips {
            let Some(clip) = self.list.clips.get(*at) else { continue };
            let open = match self.clips.get(at) {
                Some(o) => *o,
                None => match self.alpha(&clip.mask)? {
                    Some(covered) if clip.inverted => covered < u8::MAX,
                    Some(covered) => covered > 0,
                    None => clip.inverted,
                },
            };
            self.clips.insert(*at, open);
            if !open {
                return Ok(false);
            }
        }
        for at in fades {
            let Some(fade) = self.list.fades.get(*at) else { continue };
            let gone = match self.fades.get(at) {
                Some(g) => *g,
                None => self.alpha(&fade.draws)?.is_some_and(|a| fade.by.fades_out(f64::from(a))),
            };
            self.fades.insert(*at, gone);
            if gone {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether the colour transform of `en`'s own paints makes object `object` of its drawing clear at the pixel, whose
    /// place in the drawing is `q`. A text is clear where all its colours are: it is hit by its box.
    ///
    /// # Errors
    /// As [`picture`].
    pub(crate) fn faded(
        &self,
        en: &Entry,
        d: &tt_model::entities::drawing::Drawing,
        zones: &[crate::planar::LayerZones],
        object: &str,
        q: P,
    ) -> Result<bool, CommandError> {
        if !en.colour.fades() {
            return Ok(false);
        }
        let styles = super::colour_model::styles_in(self.doc, Some(&self.list.scene));
        let mut b = Builder::in_drawing_units(self.doc, self.blobs, styles, 0);
        b.only = Some((BTreeSet::from([object.to_owned()]), true));
        b.tags = Some(Vec::new());
        b.drawing(d, &zones.iter().map(|lz| (lz.layer.id.clone(), lz.clone())).collect())?;
        let tags = b.tags.take().unwrap_or_default();
        let mut alpha: Option<f64> = None;
        for (i, item) in b.take_items().iter().enumerate() {
            let (paint, fill) = match item {
                Item::Fill { paint, .. } => (paint, true),
                Item::Stroke { paint, .. } => (paint, false),
                Item::Layer { .. } | Item::Mosaic { .. } => continue,
            };
            // On a skin a fill whose swatch follows the bones is read where the drawing is, any other paint where the
            // undeformed drawing would be (03 §7.5).
            let follows = fill
                && match tags.get(i) {
                    Some(super::draw_render::Tag::Colour(c)) => super::render_skin::swatch_deformable(self.doc, c),
                    _ => true,
                };
            let p = match &en.skin {
                Some(s) if !follows => s.fixed_of_pixel(self.at),
                _ => q,
            };
            alpha = Some(alpha.unwrap_or(0.0).max(paint.alpha_at(p.x, p.y)));
        }
        Ok(alpha.is_some_and(|a| en.colour.fades_out(a)))
    }
}

/// The path elements of `items`.
fn elements(items: &[Item]) -> usize {
    items
        .iter()
        .map(|i| match i {
            Item::Fill { path, .. } | Item::Stroke { path, .. } => path.len(),
            Item::Layer { items, .. } => elements(items),
            Item::Mosaic { tiles, .. } => elements(tiles),
        })
        .fold(0, usize::saturating_add)
}

/// How often each entry is drawn: once, and once for each shadow of it.
fn used(draws: &[Draw], out: &mut BTreeMap<usize, usize>) {
    for d in draws {
        match d {
            Draw::One(p) => *out.entry(p.entry).or_default() += 1,
            Draw::Particles(_) => {}
            Draw::Scope(g) => {
                if let Kind::Clip { mask, .. } = &g.kind {
                    used(mask, out);
                }
                used(&g.draws, out);
            }
        }
    }
}

/// How many paints `items` lay over each other: a mosaic's tiles meet and count as one.
fn paints(items: &[Item]) -> usize {
    items
        .iter()
        .map(|i| match i {
            Item::Fill { .. } | Item::Stroke { .. } | Item::Mosaic { .. } => 1,
            Item::Layer { items, .. } => paints(items),
        })
        .fold(0, usize::saturating_add)
}

/// A colour transform over particles as two: for a picture's paints, and how much of a place's opacity it leaves. A
/// particle is one picture, so what the transform multiplies its opacity by counts once, however its fills overlap
/// (ruling G-58, Q19). One that adds opacity stays with the paints whole: what it adds to a fill is no part of the fill's
/// own. So does a picture of one paint, where nothing overlaps: it has the same colours as a drawing has.
fn over_particle(t: &ColourTransform, picture: &[Item]) -> (ColourTransform, f32) {
    if t.add[3] != 0.0 || paints(picture) < 2 {
        return (*t, 1.0);
    }
    let mut rest = *t;
    rest.mult[3] = 1.0;
    (rest, t.mult[3] as f32)
}

/// Makes the nodes of a render list.
struct Painter<'p> {
    doc: &'p Document,
    cache: &'p crate::planar::SharedCache,
    list: &'p RenderList,
    b: Builder<'p>,
    /// Drawings of each entry still to come.
    uses: BTreeMap<usize, usize>,
    /// What [`Self::content`] answered for entries drawn again later.
    kept: BTreeMap<usize, (Vec<Item>, bool)>,
    /// The particles of each block drawn so far: a shadow's copy draws the same ones.
    stepped: Vec<(Arc<tt_fx::engine::Block>, Arc<particles::Stepped>)>,
    effects: Vec<Id>,
}

impl Painter<'_> {
    fn nodes(&mut self, draws: &[Draw]) -> Result<Vec<Node>, CommandError> {
        let mut out: Vec<Node> = Vec::new();
        for d in draws {
            match d {
                Draw::One(p) => {
                    let Some(item) = self.placed(p)? else { continue };
                    match out.last_mut() {
                        Some(Node::Items(items)) => items.push(item),
                        _ => out.push(Node::Items(vec![item])),
                    }
                }
                Draw::Particles(s) => self.swarm(s, &mut out)?,
                Draw::Scope(g) => {
                    let kind = match &g.kind {
                        Kind::Clip { mask, inverted } => {
                            ScopeKind::Clip { mask: self.nodes(mask)?, inverted: *inverted }
                        }
                        Kind::Flatten(t) => ScopeKind::Flatten(*t),
                        Kind::Blur { radius, angle } => {
                            ScopeKind::Blur { radius: radius * self.list.scale, angle: *angle }
                        }
                        Kind::Shadow { colour, opacity } => {
                            ScopeKind::Silhouette { colour: *colour, opacity: *opacity }
                        }
                    };
                    let tag = self.effects.len();
                    self.effects.push(g.effect.clone());
                    out.push(Node::Scope(Scope { kind, bounds: [0; 4], nodes: self.nodes(&g.draws)?, tag }));
                }
            }
        }
        Ok(out)
    }

    /// A particle block: its background, and its sprites at each particle's place.
    fn swarm(&mut self, s: &Swarm, out: &mut Vec<Node>) -> Result<(), CommandError> {
        // A shadow falls from the particles, not from the sky behind them.
        if s.moved.is_none()
            && let Some(sky) = particles::background(s.background, (self.list.width, self.list.height))
        {
            let mut sky = vec![sky];
            self.b.transform(&mut sky, &s.colour)?;
            out.push(Node::Items(sky));
        }
        let known = self.stepped.iter().find(|(of, _)| Arc::ptr_eq(of, &s.input)).map(|(_, p)| Arc::clone(p));
        let of = match known {
            Some(p) => p,
            None => {
                let made =
                    Arc::new(particles::stepped(self.doc, self.cache, &s.sprites, (&s.block, &s.input), s.frame)?);
                self.stepped.push((Arc::clone(&s.input), Arc::clone(&made)));
                made
            }
        };
        let mut places = particles::stamps(&of, &s.to_scene(), &self.list.view);
        if places.is_empty() {
            return Ok(());
        }
        let mut pictures = particles::pictures(&mut self.b, self.doc, self.cache, &s.sprites)?;
        let mut left = Vec::with_capacity(pictures.len());
        for p in &mut pictures {
            let (colour, part) = over_particle(&s.colour, p);
            self.b.transform(p, &colour)?;
            left.push(part);
        }
        for p in &mut places {
            let picture = of.broken.as_ref().map_or(p.variant, |b| b.picture);
            p.alpha *= usize::try_from(picture).ok().and_then(|i| left.get(i)).copied().unwrap_or(1.0);
        }
        places.retain(|p| p.alpha > 0.0);
        let variants = particles::variants(pictures, of.broken.as_ref());
        // Each place draws its sprite whole (`reviews/M7-design-particles.md` §8).
        let sizes: Vec<usize> = variants.iter().map(|v| elements(&v.items)).collect();
        let size = |p: &Stamp| usize::try_from(p.variant).ok().and_then(|v| sizes.get(v)).copied();
        self.b.charge(places.iter().filter_map(size).fold(0, usize::saturating_add))?;
        out.push(Node::Batch(Batch { variants, places }));
        Ok(())
    }

    /// One drawing of an element, in its layer.
    fn placed(&mut self, p: &Placed) -> Result<Option<Item>, CommandError> {
        let Some(en) = self.list.entries.get(p.entry) else { return Ok(None) };
        let left = self.uses.get_mut(&p.entry).map_or(0, |n| {
            *n = n.saturating_sub(1);
            *n
        });
        let made = match self.kept.remove(&p.entry) {
            Some(made) => made,
            None => self.content(en)?,
        };
        if left > 0 {
            self.kept.insert(p.entry, made.clone());
        }
        let (mut items, deformed) = made;
        if items.is_empty() {
            return Ok(None);
        }
        self.b.transform(&mut items, &p.colour)?;
        let (plane, skin) =
            if p.moved.is_some() { (p.to_pixel, p.skin.as_ref()) } else { (en.to_pixel, en.skin.as_ref()) };
        let to_pixel = if deformed { skin.map(|s| s.to_pixel) } else { plane };
        let Some(to_pixel) = to_pixel else { return Ok(None) };
        Ok(Some(Item::Layer { transform: to_pixel.0, items }))
    }

    /// An entry's drawing and whether it is deformed: in its own drawing units, or in its skeleton's.
    fn content(&mut self, en: &Entry) -> Result<(Vec<Item>, bool), CommandError> {
        let (doc, b) = (self.doc, &mut self.b);
        let none = (Vec::new(), false);
        let Some(d) = en.drawing.as_ref().and_then(|d| doc.drawing_shared(d)) else { return Ok(none) };
        // A skin drawn deformed (05 §13.3; `render_skin`): its geometry and weights kept per key (design note 11 §4.2),
        // so a frame at a new pose only sums each point's deformation.
        let kept =
            en.skin.as_ref().and_then(|s| super::render_skin::cached_geometry(&s.stamp(&en.id, d.id(), *d.rev()), d));
        let geometry = match (&en.skin, kept) {
            (Some(_), Some(g)) if g.too_large().is_none() => g,
            (skin, kept) => {
                // A kept geometry past the bound (`docs/canvas-format.md` §18.6): drawn undeformed again.
                let over = kept.and_then(|g| g.too_large());
                let zones: BTreeMap<String, crate::planar::LayerZones> = crate::planar::drawing_zones(self.cache, d)?
                    .into_iter()
                    .map(|lz| (lz.layer.id.clone(), lz))
                    .collect();
                if skin.is_some() {
                    b.tags = Some(Vec::new());
                }
                b.drawing(d, &zones)?;
                let items = b.take_items();
                let tags = b.tags.take().unwrap_or_default();
                let Some(s) = skin.as_ref().filter(|_| !items.is_empty()) else { return Ok((items, false)) };
                if over.is_some() {
                    undeformed(b, en.id.as_str(), over);
                    return Ok((items, false));
                }
                // 03 §7.5: whether each item's swatch follows the deformation (a gradient or texture asks).
                let follows: Vec<bool> = tags
                    .iter()
                    .map(|t| match t {
                        super::draw_render::Tag::Colour(c) => super::render_skin::swatch_deformable(doc, c),
                        super::draw_render::Tag::Bitmap(_) => false,
                    })
                    .collect();
                let g = std::sync::Arc::new(s.geometry(items, &follows));
                super::render_skin::keep_geometry(s.stamp(&en.id, d.id(), *d.rev()), d, g.clone());
                if g.too_large().is_some() {
                    // Past the bound: its items went into the geometry, so walk the drawing again (once; the kept
                    // geometry says so from now on), and draw it undeformed with the warning.
                    b.drawing(d, &zones)?;
                    let items = b.take_items();
                    undeformed(b, en.id.as_str(), g.too_large());
                    return Ok((items, false));
                }
                g
            }
        };
        let Some(s) = &en.skin else { return Ok(none) };
        let deformed = s.instantiate(&geometry);
        // The deformation's work: each deformed point against each bone, at an eighth of a unit (a builder unit is an
        // anchor's whole drawing work).
        b.charge(s.work(&deformed))?;
        Ok((deformed, true))
    }
}

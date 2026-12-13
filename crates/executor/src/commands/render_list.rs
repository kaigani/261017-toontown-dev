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
//! - **Order** (SI-106): role tier (background, normal, foreground; 04 §6.1), then the world Z of the origin rounded to
//!   1e-6 field (05 §2.8; smaller Z first), then the Timeline order (index 0 of a level is the front, a parent's row
//!   above its children; back-to-front is the displayed rows bottom to top).
//! - **Projection**: an element's plane is parallel to the table plane (rotation is about Z only), so the camera's
//!   perspective takes it to output pixels by an affine map, fixed exactly by three projected points; drawing units are
//!   1/100 field (02).

use std::collections::{BTreeMap, BTreeSet};

use tt_anim::camera::CameraView;
use tt_anim::eval::Evaluator;
use tt_anim::matrix::Mat4;
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::{Element, ElementType, Role};
use tt_model::entities::scene::TreeNode;
use tt_registry::CommandError;
use tt_render::Item;
use tt_vector::geom::{Affine, P, Rect};

use super::anim_common::eval_error;
use super::draw_render::Builder;
use super::timing::err;
use crate::app::AppContext;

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
    /// Back-to-front Timeline rank.
    pub rank: usize,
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

/// The scene's elements in displayed Timeline order (front first, a parent before its children).
fn displayed(nodes: &[TreeNode], out: &mut Vec<Id>) {
    for n in nodes {
        out.push(n.id.clone());
        displayed(&n.children, out);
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

/// Sorts entries back to front (SI-106, C33-R1-01): by role tier, then by world Z, where a group starts at its smallest
/// Z (the anchor) and takes every following entry whose Z is less than [`DEPTH_TIE`] above the anchor; a group is drawn
/// in Timeline order. Grouping from the anchor, not between neighbours, keeps the rule transitive: a long chain of
/// near-equal depths splits where the distance from the group's anchor reaches 1e-6 field. Equal inputs give one order
/// on every platform (a total order on `(tier, z, rank)` first, then a deterministic grouping pass).
pub(crate) fn composite_order(entries: &mut [Entry]) {
    entries.sort_by(|a, b| tier(a.role).cmp(&tier(b.role)).then(a.z.total_cmp(&b.z)).then(a.rank.cmp(&b.rank)));
    let mut start = 0;
    while start < entries.len() {
        let (t, anchor) = (tier(entries[start].role), entries[start].z);
        let mut end = start + 1;
        while end < entries.len() && tier(entries[end].role) == t && entries[end].z - anchor < DEPTH_TIE {
            end += 1;
        }
        entries[start..end].sort_by_key(|en| en.rank);
        start = end;
    }
}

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
    let mut view = ev.camera(&camera, f).map_err(eval_error)?;
    view.width = f64::from(req.width);
    view.height = f64::from(req.height);
    let length = doc.scene_length(scene);
    let mut order = Vec::new();
    displayed(scene.tree(), &mut order);
    let n = order.len();
    let frame_rect = Rect { min_x: 0.0, min_y: 0.0, max_x: f64::from(req.width), max_y: f64::from(req.height) };
    let mut excluded = BTreeSet::new();
    if !req.overrides.exclude.is_empty() {
        excluded_subtrees(scene.tree(), &req.overrides.exclude, false, &mut excluded);
    }
    let mut hidden = BTreeSet::new();
    hidden_subtrees(doc, scene.tree(), false, &mut hidden);
    let mut skins = super::render_skin::Skins::new(doc, scene);
    let mut entries = Vec::new();
    for (i, id) in order.iter().enumerate() {
        if req.only.is_some_and(|only| !only.contains(id)) {
            continue;
        }
        let Some(e) = doc.element(id) else { continue };
        let kind = *e.element_type();
        if !matches!(kind, ElementType::Drawing | ElementType::Image | ElementType::Annotation) {
            continue;
        }
        let world = ev.world(id, f).map_err(eval_error)?;
        let drawing = shown_drawing(doc, e, req.frame, length);
        let shown = drawing.as_ref().and_then(|d| doc.drawing(d));
        let included = req.overrides.include.contains(id);
        // Ruling E-43 (b): a text node's bounds need the font list. They are computed for every entry once it is read
        // (the list is then what it always was); before that only for an entry that may be drawn, waiting for the list
        // within the bound, and never for one that cannot be drawn, whose bounds no reader uses.
        let may_draw = !excluded.contains(id)
            && (included || !hidden.contains(id))
            && (included || kind != ElementType::Annotation)
            && drawing.is_some();
        let (bounds, extent) = entry_bounds(shown, may_draw, req.never_wait)?;
        let to_pixel = plane_to_pixel(&view, &world);
        // A skin element drawn deformed has its deformed box (05 §13.3; design note 11 §4.3).
        let skin = if may_draw { skins.placement(ev, &view, id, &world, f)? } else { None };
        let pixel_box = match (&skin, &to_pixel, &bounds) {
            (Some(s), Some(_), Some(b)) => Some(s.pixel_box(b)),
            (None, Some(m), Some(b)) => Some(map_rect(m, b)),
            _ => None,
        };
        let verdict = if excluded.contains(id) {
            Verdict::Excluded
        } else if !included && hidden.contains(id) {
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
            b.max_x <= frame_rect.min_x
                || b.min_x >= frame_rect.max_x
                || b.max_y <= frame_rect.min_y
                || b.min_y >= frame_rect.max_y
        }) {
            Verdict::OutOfFrame
        } else {
            Verdict::Drawn
        };
        entries.push(Entry {
            id: id.clone(),
            name: e.name().clone(),
            kind,
            role: *e.role(),
            drawing,
            z: world.translation()[2],
            world,
            rank: n - 1 - i,
            to_pixel,
            bounds,
            extent,
            pixel_box,
            verdict,
            skin,
        });
    }
    composite_order(&mut entries);
    Ok(RenderList {
        scene: req.scene.clone(),
        frame: req.frame,
        camera,
        view,
        width: req.width,
        height: req.height,
        entries,
    })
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

/// The rasteriser items of a render list: each drawn element's drawing, built in drawing units and wrapped in a layer
/// that takes them to output pixels. Returns the items, the warnings (objects not drawn and why) and the work used.
///
/// # Errors
/// `limit.exceeded` past the render work budget; the planar map's errors.
pub(crate) fn items(
    doc: &Document,
    blobs: Option<&tt_persist::container::Blobs>,
    cache: &crate::planar::SharedCache,
    list: &RenderList,
    work: u64,
) -> Result<(Vec<Item>, Vec<serde_json::Value>, u64), CommandError> {
    let styles: Option<BTreeMap<Id, Id>> =
        doc.scene(&list.scene).map(|s| s.palette_styles().iter().map(|(p, st)| (p.clone(), st.clone())).collect());
    let mut b = Builder::in_drawing_units(doc, blobs, styles, work);
    let mut out = Vec::new();
    for en in list.entries.iter().filter(|en| en.verdict == Verdict::Drawn) {
        let (Some(d), Some(m)) = (en.drawing.as_ref().and_then(|d| doc.drawing_shared(d)), en.to_pixel) else {
            continue;
        };
        // A skin drawn deformed (05 §13.3; `render_skin`): its geometry and weights kept per key (design note 11 §4.2),
        // so a frame at a new pose only sums each point's deformation.
        let kept = en.skin.as_ref().and_then(|s| {
            let key = s.stamp(&en.id, d.id(), *d.rev());
            super::render_skin::cached_geometry(&key, d).map(|g| (key, g))
        });
        let geometry = match (&en.skin, kept) {
            (Some(_), Some((_, g))) if g.too_large().is_none() => Some(g),
            (_, kept) => {
                // A kept geometry past the bound (`docs/canvas-format.md` §18.6): drawn undeformed again.
                let over = kept.and_then(|(_, g)| g.too_large());
                let zones: BTreeMap<String, crate::planar::LayerZones> =
                    crate::planar::drawing_zones(cache, d)?.into_iter().map(|lz| (lz.layer.id.clone(), lz)).collect();
                if en.skin.is_some() {
                    b.tags = Some(Vec::new());
                }
                b.nodes(d.nodes(), &zones)?;
                let items = b.take_items();
                let tags = b.tags.take().unwrap_or_default();
                if items.is_empty() {
                    continue;
                }
                match &en.skin {
                    Some(_) if over.is_some() => {
                        undeformed(&mut b, en.id.as_str(), over);
                        out.push(Item::Layer { transform: m.0, items });
                        None
                    }
                    Some(s) => {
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
                            // Past the bound: its items went into the geometry, so walk the drawing again (once; the
                            // kept geometry says so from now on), and draw it undeformed with the warning.
                            b.nodes(d.nodes(), &zones)?;
                            let items = b.take_items();
                            undeformed(&mut b, en.id.as_str(), g.too_large());
                            out.push(Item::Layer { transform: m.0, items });
                            None
                        } else {
                            Some(g)
                        }
                    }
                    None => {
                        out.push(Item::Layer { transform: m.0, items });
                        None
                    }
                }
            }
        };
        if let (Some(s), Some(g)) = (&en.skin, geometry) {
            let deformed = s.instantiate(&g);
            // The deformation's work: each deformed point against each bone, at an eighth of a unit (a builder unit is
            // an anchor's whole drawing work).
            b.charge(s.work(&deformed))?;
            out.push(Item::Layer { transform: s.to_pixel.0, items: deformed });
        }
    }
    let used = b.work();
    Ok((out, std::mem::take(&mut b.warnings), used))
}

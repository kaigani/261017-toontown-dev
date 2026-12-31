//! M7 C7.1a, the Edit Texture tool's gestures (03 §8.7 lines 659-676, §7.2 lines 532-545; 02 §7.3.7; design note
//! M7-design-edit-texture). A click selects the front-most object under it whose fill is a gradient or a texture
//! (`draw.selection.set`); a drag that starts on a handle of the manipulator sends `colour.fillMapping.set {mapping:
//! {matrix}}` at the release, the matrix of [`fill_drag`]. The manipulated object is the front-most mapped object of
//! the drawing selection: the kernel holds it, and the scene answer carries it ([`scene_fill_mapping`]).
//!
//! The gesture rule (E-23, E-28, E-32, E-82 item 4): the press records the object, its colour, kind and matrix, and
//! the handle; at the release the object is read again and a change refuses `gesture.targetChanged` with nothing
//! sent. The window records its press with `ExecutorHandle::fill_press` and sends the gesture with the grab id; a
//! headless `pointer` call takes the press at its first sample.

use serde_json::{Value, json};
use tt_anim::num;
use tt_model::Id;
use tt_model::entities::drawing::{Drawing, DrawingNode, NodeKind, StrokeKind};
use tt_model::entities::palette::SwatchKind;
use tt_registry::CommandError;
use tt_vector::geom::P;

use crate::cx::Cx;
use crate::gesture::{Gesture, HANDLE_PX, MIN_SCALE, Mods, ROTATE_PX};
use crate::planar::LayerZones;
use crate::shell::Point;

/// The tool id.
pub const TOOL: &str = "editTexture";

/// The most Edit Texture presses kept at once (a window has one gesture in progress; older ones are abandoned).
pub(crate) const MAX_GRABS: usize = 8;

/// The rotation step of a constrained texture rotation, in degrees (design note §4).
pub const ROTATE_STEP_DEG: f64 = 15.0;

/// The unit corners of a texture frame, in handle order: `(0,0)`, `(1,0)`, `(1,1)`, `(0,1)`.
const CORNERS: [(f64, f64); 4] = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
/// The unit side midpoints of a texture frame, in handle order: `v = 0`, `u = 1`, `v = 1`, `u = 0`.
const SIDES: [(f64, f64); 4] = [(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)];

/// A handle of the manipulator (design note §4's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillHandle {
    /// Linear: the start `M(0, 0.5)`.
    Start,
    /// Linear: the end `M(1, 0.5)`.
    End,
    /// Linear: the axis between them (a move).
    Axis,
    /// Radial: the centre `M(0.5, 0.5)` (a move).
    Centre,
    /// Radial: the radius handle `M(1, 0.5)`.
    Radius,
    /// Radial: the second axis `M(0.5, 1)`.
    SecondAxis,
    /// Texture: a corner, by index into `(0,0)`, `(1,0)`, `(1,1)`, `(0,1)`.
    Corner(u8),
    /// Texture: a side midpoint, by index into `v = 0`, `u = 1`, `v = 1`, `u = 0`.
    Side(u8),
    /// Texture: the rotation zone outside a corner.
    Rotate,
    /// Texture: inside the frame (a move).
    Move,
}

impl FillHandle {
    /// `{handle, index?}` as the host answers it.
    #[must_use]
    pub fn to_json(self) -> Value {
        let name = match self {
            Self::Start => "start",
            Self::End => "end",
            Self::Axis => "axis",
            Self::Centre => "centre",
            Self::Radius => "radius",
            Self::SecondAxis => "secondAxis",
            Self::Corner(i) => return json!({ "handle": "corner", "index": i }),
            Self::Side(i) => return json!({ "handle": "side", "index": i }),
            Self::Rotate => "rotate",
            Self::Move => "move",
        };
        json!({ "handle": name })
    }
}

/// A mapped object as the press found it: what the gesture rule compares at the release.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mapped {
    pub drawing: Id,
    pub object: String,
    pub colour: String,
    pub kind: SwatchKind,
    pub matrix: [f64; 6],
    pub locked: bool,
}

/// The record of a press (design note §3).
#[derive(Debug, Clone)]
pub(crate) struct FillPress {
    /// The press point, view pixels.
    pub at: Point,
    /// View pixel -> drawing unit, taken at the press.
    pub mapping: [f64; 6],
    /// The modifiers held at the press.
    pub mods: Mods,
    /// The manipulator shown at the press.
    pub shown: Option<Mapped>,
    /// The handle the press is on.
    pub handle: Option<FillHandle>,
    /// What a click at the press selects: the current drawing and the front-most mapped object under the press (none:
    /// an empty list).
    pub pick: Option<(Id, Vec<String>)>,
}

fn current(cx: &Cx) -> Option<Drawing> {
    let doc = cx.document().ok()?;
    let id = cx.app().current_drawing(doc)?;
    doc.drawing(&id).cloned()
}

/// Object `id` of drawing `d` with its fill mapping, when its colour is a gradient or a texture.
fn mapped(cx: &Cx, d: &Drawing, id: &str) -> Option<Mapped> {
    let (object, colour, kind, matrix) = crate::commands::colour_edit::mapped_object(cx, d, id)?;
    Some(Mapped { drawing: d.id().clone(), object, colour, kind, matrix, locked: *d.locked() })
}

/// The paintable objects of `d` front to back, as the hit test orders them (03 §8.1): the layers front first; in a
/// layer its lines, then its brush strokes, then its zones.
fn front_to_back(d: &Drawing, zones: &[LayerZones]) -> Vec<String> {
    fn walk(nodes: &[DrawingNode], zones: &[LayerZones], out: &mut Vec<String>) {
        for n in nodes {
            if *n.kind() == NodeKind::Layer {
                let lid = n.id().as_str();
                if let Some(lz) = zones.iter().find(|z| z.layer.id == lid) {
                    out.extend(lz.map.zones.iter().map(|z| z.id.clone()));
                }
                let strokes = n.strokes().as_deref().unwrap_or(&[]);
                out.extend(
                    strokes.iter().filter(|s| *s.kind() == StrokeKind::Brush).map(|s| s.id().as_str().to_owned()),
                );
                out.extend(
                    strokes.iter().filter(|s| *s.kind() == StrokeKind::Pencil).map(|s| s.id().as_str().to_owned()),
                );
            }
            if let Some(children) = n.children() {
                walk(children, zones, out);
            }
        }
    }
    let mut back = Vec::new();
    walk(d.nodes(), zones, &mut back);
    back.reverse();
    back
}

/// The manipulated object (design note §2): the front-most object of the drawing selection whose fill is a gradient
/// or a texture.
pub(crate) fn manipulated(cx: &Cx, d: &Drawing) -> Option<Mapped> {
    let selected = crate::commands::draw::selection_ids(cx, d);
    if selected.is_empty() {
        return None;
    }
    let zones = crate::planar::drawing_zones(&cx.planar_cache(), d).ok()?;
    front_to_back(d, &zones).iter().filter(|id| selected.contains(id)).find_map(|id| mapped(cx, d, id))
}

/// The front-most object under drawing point `at` whose fill is a gradient or a texture, with the point selection's
/// tolerance in view `view_id` (02 §13.2).
fn pick_at(cx: &Cx, d: &Drawing, view_id: &str, at: Point) -> Vec<String> {
    use crate::commands::colour::HitKind;
    let Ok(zones) = crate::planar::drawing_zones(&cx.planar_cache(), d) else { return Vec::new() };
    let px = crate::commands::draw_select::HIT_TOLERANCE_PX;
    let tol = crate::addressing::tolerance_du(cx, Some(view_id), px).unwrap_or(px);
    let Ok(hits) = crate::commands::colour::hits(d, &zones, P::new(at.x, at.y), tol, false) else { return Vec::new() };
    hits.into_iter()
        .filter(|h| matches!(h.kind, HitKind::Zone(..) | HitKind::Brush | HitKind::Pencil))
        .find(|h| mapped(cx, d, &h.id).is_some())
        .map(|h| vec![h.id])
        .unwrap_or_default()
}

// ----- matrix arithmetic -----------------------------------------------------------------------------------------------

type V = (f64, f64);

fn add(a: V, b: V) -> V {
    (a.0 + b.0, a.1 + b.1)
}

fn sub(a: V, b: V) -> V {
    (a.0 - b.0, a.1 - b.1)
}

fn scale(a: V, k: f64) -> V {
    (a.0 * k, a.1 * k)
}

fn dot(a: V, b: V) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn cross(a: V, b: V) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}

/// `a` turned a quarter counter-clockwise (the turn of `colour::drag_matrix`'s linear axis).
fn perp(a: V) -> V {
    (-a.1, a.0)
}

/// Unit point `(u, v)` through matrix `m`.
fn at(m: &[f64; 6], u: f64, v: f64) -> V {
    (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5])
}

fn axes(m: &[f64; 6]) -> (V, V, V) {
    ((m[0], m[1]), (m[2], m[3]), (m[4], m[5]))
}

/// An axis at least [`MIN_SCALE`] long (design note §3, bounds): a shorter one keeps its direction, or `fallback`'s
/// when it has none. A non-finite axis is returned as it is, for the caller's refusal.
fn held(a: V, fallback: V) -> V {
    let l = len(a);
    if !l.is_finite() || l >= MIN_SCALE {
        return a;
    }
    let dir = if l > 0.0 {
        scale(a, 1.0 / l)
    } else {
        let f = len(fallback);
        if f > 0.0 && f.is_finite() { scale(fallback, 1.0 / f) } else { (1.0, 0.0) }
    };
    scale(dir, MIN_SCALE)
}

fn matrix(x: V, y: V, o: V) -> [f64; 6] {
    [x.0, x.1, y.0, y.1, o.0, o.1].map(|v| v + 0.0)
}

/// The matrix after a drag of `handle` from drawing point `q` to `p` (design note §4's table): the one formula the
/// release and the preview's dry run share. A handle moves by the drag `p - q` (a press within the hit radius of a
/// handle does not make it jump to the pointer), and a drag that ends where it began gives `m` itself. `None` when the
/// drag has no meaning (a degenerate matrix, a rotation about the point itself). The result may be non-finite: the
/// caller refuses it.
#[must_use]
pub fn fill_drag(
    kind: SwatchKind,
    m: [f64; 6],
    handle: FillHandle,
    q: Point,
    p: Point,
    mods: Mods,
) -> Option<[f64; 6]> {
    let (x, y, o) = axes(&m);
    let (q, p) = ((q.x, q.y), (p.x, p.y));
    let d = sub(p, q);
    if d == (0.0, 0.0) {
        return Some(m);
    }
    let moved = || Some(matrix(x, y, add(o, d)));
    match (kind, handle) {
        (SwatchKind::LinearGradient, FillHandle::Start | FillHandle::End) => {
            let (s, e) = (at(&m, 0.0, 0.5), at(&m, 1.0, 0.5));
            let (s2, e2) = if handle == FillHandle::Start { (add(s, d), e) } else { (s, add(e, d)) };
            let lx = len(x);
            let ratio = if lx > 0.0 { len(y) / lx } else { 1.0 };
            let side = if cross(x, y) < 0.0 { -1.0 } else { 1.0 };
            let x2 = held(sub(e2, s2), x);
            let y2 = held(scale(perp(x2), side * ratio), y);
            // The fixed end stays where it is, also when the axis is held at its least length.
            let o2 =
                if handle == FillHandle::Start { sub(sub(e2, x2), scale(y2, 0.5)) } else { sub(s2, scale(y2, 0.5)) };
            Some(matrix(x2, y2, o2))
        }
        (SwatchKind::LinearGradient, FillHandle::Axis)
        | (SwatchKind::RadialGradient, FillHandle::Centre)
        | (SwatchKind::Texture, FillHandle::Move) => moved(),
        (SwatchKind::RadialGradient, FillHandle::Radius) => {
            let c = at(&m, 0.5, 0.5);
            let r = at(&m, 1.0, 0.5);
            let (a, b) = (sub(r, c), sub(add(r, d), c));
            let aa = dot(a, a);
            if aa <= 0.0 {
                return None;
            }
            // The rotation and scale taking `a` to `b`: the complex quotient b / a.
            let (zr, zi) = (dot(a, b) / aa, cross(a, b) / aa);
            let turn = |v: V| (zr * v.0 - zi * v.1, zi * v.0 + zr * v.1);
            let (x2, y2) = (held(turn(x), x), held(turn(y), y));
            Some(matrix(x2, y2, sub(sub(c, scale(x2, 0.5)), scale(y2, 0.5))))
        }
        (SwatchKind::RadialGradient, FillHandle::SecondAxis) => {
            let c = at(&m, 0.5, 0.5);
            let ly = len(y);
            if ly <= 0.0 {
                return None;
            }
            let f = dot(sub(add(at(&m, 0.5, 1.0), d), c), scale(y, 1.0 / ly)) / (ly / 2.0);
            let f = if f < 0.0 { 0.0 } else { f };
            let y2 = held(scale(y, f), y);
            Some(matrix(x, y2, sub(sub(c, scale(x, 0.5)), scale(y2, 0.5))))
        }
        (SwatchKind::Texture, FillHandle::Corner(i)) => {
            let det = cross(x, y);
            let (cu, cv) = *CORNERS.get(usize::from(i))?;
            if det == 0.0 {
                return None;
            }
            let (ou, ov) = (1.0 - cu, 1.0 - cv);
            let (su, sv) = (cu - ou, cv - ov);
            let anchor = at(&m, ou, ov);
            let w = sub(add(at(&m, cu, cv), d), anchor);
            let (mut fx, mut fy) = ((cross(w, y) / det) / su, (cross(x, w) / det) / sv);
            if mods.constrain {
                // One factor for both axes, also at the least length (finding SB-11, ruling G-16 item 10): a factor
                // that would make the shorter axis shorter than MIN_SCALE becomes the least one that does not, with
                // its sign (a zero factor keeps the axes' directions), so the proportions hold.
                let f = if fx.abs() >= fy.abs() { fx } else { fy };
                let least = MIN_SCALE / len(x).min(len(y));
                let f = if least.is_finite() && f.abs() < least { if f < 0.0 { -least } else { least } } else { f };
                (fx, fy) = (f, f);
            }
            let (x2, y2) = (held(scale(x, fx), x), held(scale(y, fy), y));
            Some(matrix(x2, y2, sub(sub(anchor, scale(x2, ou)), scale(y2, ov))))
        }
        (SwatchKind::Texture, FillHandle::Side(i)) => {
            let det = cross(x, y);
            let (su, sv) = *SIDES.get(usize::from(i))?;
            if det == 0.0 {
                return None;
            }
            let (du, dv) = (cross(d, y) / det, cross(x, d) / det);
            // A side `v = s` stretches (or with alternate skews) Y; a side `u = s` X; the opposite side stays.
            let y_side = su == 0.5;
            let s = if y_side { sv } else { su };
            let sign = if s == 1.0 { 1.0 } else { -1.0 };
            let (axis, other, along, across) = if y_side { (y, x, du, dv) } else { (x, y, dv, du) };
            let axis2 = if mods.alternate {
                held(add(axis, scale(other, along * sign)), axis)
            } else {
                held(scale(axis, 1.0 + across * sign), axis)
            };
            let o2 = add(o, scale(sub(axis, axis2), 1.0 - s));
            Some(if y_side { matrix(x, axis2, o2) } else { matrix(axis2, y, o2) })
        }
        (SwatchKind::Texture, FillHandle::Rotate) => {
            let c = at(&m, 0.5, 0.5);
            let (a, b) = (sub(q, c), sub(p, c));
            if dot(a, a) <= 0.0 || dot(b, b) <= 0.0 {
                return None;
            }
            let mut deg = num::atan2_deg(cross(a, b), dot(a, b));
            if mods.constrain {
                deg = (deg / ROTATE_STEP_DEG).round() * ROTATE_STEP_DEG;
            }
            let (cs, sn) = (num::cos_deg(deg), num::sin_deg(deg));
            let turn = |v: V| (cs * v.0 - sn * v.1, sn * v.0 + cs * v.1);
            let (x2, y2) = (turn(x), turn(y));
            Some(matrix(x2, y2, sub(sub(c, scale(x2, 0.5)), scale(y2, 0.5))))
        }
        _ => None,
    }
}

// ----- the press -------------------------------------------------------------------------------------------------------

fn dist(a: Point, b: Point) -> f64 {
    len((a.x - b.x, a.y - b.y))
}

/// Distance from `p` to segment `a`-`b`.
fn to_segment(p: Point, a: Point, b: Point) -> f64 {
    let ab = (b.x - a.x, b.y - a.y);
    let ap = (p.x - a.x, p.y - a.y);
    let l2 = dot(ab, ab);
    let t = if l2 > 0.0 { (dot(ap, ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, Point { x: a.x + ab.0 * t, y: a.y + ab.1 * t })
}

/// The handle under view point `v` (drawing point `vd`) of a manipulator of `kind` with matrix `m`; `view` maps a
/// drawing point to view pixels. Point handles first, then the rotation zone, then the moves (design note §3).
fn handle_at(kind: SwatchKind, m: &[f64; 6], view: &dyn Fn(Point) -> Point, v: Point, vd: Point) -> Option<FillHandle> {
    let unit = |u: f64, w: f64| {
        let (x, y) = at(m, u, w);
        view(Point { x, y })
    };
    let near = |u: f64, w: f64, r: f64| dist(unit(u, w), v) <= r;
    match kind {
        SwatchKind::LinearGradient => {
            if near(1.0, 0.5, HANDLE_PX) {
                Some(FillHandle::End)
            } else if near(0.0, 0.5, HANDLE_PX) {
                Some(FillHandle::Start)
            } else {
                (to_segment(v, unit(0.0, 0.5), unit(1.0, 0.5)) <= HANDLE_PX).then_some(FillHandle::Axis)
            }
        }
        SwatchKind::RadialGradient => {
            [(FillHandle::Radius, (1.0, 0.5)), (FillHandle::SecondAxis, (0.5, 1.0)), (FillHandle::Centre, (0.5, 0.5))]
                .into_iter()
                .find(|(_, (u, w))| near(*u, *w, HANDLE_PX))
                .map(|(h, _)| h)
        }
        SwatchKind::Texture => {
            let index = |i: usize| u8::try_from(i).unwrap_or(0);
            if let Some(i) = CORNERS.iter().position(|(u, w)| near(*u, *w, HANDLE_PX)) {
                return Some(FillHandle::Corner(index(i)));
            }
            if let Some(i) = SIDES.iter().position(|(u, w)| near(*u, *w, HANDLE_PX)) {
                return Some(FillHandle::Side(index(i)));
            }
            let inv = crate::camera_view::invert(m)?;
            let uv = crate::shell::apply(&inv, vd);
            let inside = (0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y);
            if !inside && CORNERS.iter().any(|(u, w)| near(*u, *w, ROTATE_PX)) {
                return Some(FillHandle::Rotate);
            }
            inside.then_some(FillHandle::Move)
        }
        SwatchKind::Solid => None,
    }
}

/// The press record at view point `at` with mapping `mapping` (view pixel -> drawing unit) in view `view_id`.
pub(crate) fn press(cx: &Cx, view_id: &str, at: Point, mapping: [f64; 6], mods: Mods) -> FillPress {
    let d = current(cx);
    let at_d = crate::shell::apply(&mapping, at);
    let shown = d.as_ref().and_then(|d| manipulated(cx, d));
    let inv = crate::camera_view::invert(&mapping);
    let handle = match (&shown, inv) {
        (Some(s), Some(inv)) => handle_at(s.kind, &s.matrix, &|p| crate::shell::apply(&inv, p), at, at_d),
        _ => None,
    };
    let pick = d.as_ref().map(|d| (d.id().clone(), pick_at(cx, d, view_id, at_d)));
    FillPress { at, mapping, mods, shown, handle, pick }
}

/// A press in view `view_id` (the window's, `ExecutorHandle::fill_press`): its mapping is the view's at the press (a
/// Camera view's, the current element's plane through the camera; a Top or Side view has no drawing plane).
///
/// # Errors
/// The view's refusal.
pub(crate) fn press_in_view(cx: &Cx, view_id: &str, at: Point, mods: Mods) -> Result<FillPress, CommandError> {
    let w = cx.ui().shell().view(view_id)?.clone();
    let mapping = match w.ty {
        crate::shell::ViewType::Drawing => crate::commands::view::view_to_drawing(&w),
        crate::shell::ViewType::Camera => crate::scene_gesture::press_matrix(cx, &w)?,
        crate::shell::ViewType::Top | crate::shell::ViewType::Side => {
            return Err(crate::ortho_view::no_drawing_plane(&w, "/view"));
        }
    };
    Ok(press(cx, view_id, at, mapping, mods))
}

fn unknown_grab(id: u64) -> CommandError {
    CommandError::with_details(
        "gesture.targetChanged",
        "the gesture's press is no longer known (it was cancelled, newer presses replaced it, or the engine restarted)",
        json!({ "reason": "unknownGrab", "grabId": id }),
    )
}

/// The press of gesture `g`: the window's grab, else one taken now at its first sample (a headless call).
fn press_of(cx: &Cx, g: &Gesture, first: Point, mods: Mods) -> Result<FillPress, CommandError> {
    match g.scene_grab {
        Some(id) => cx.session().timeline.fill_grabs.get(&id).cloned().ok_or_else(|| unknown_grab(id)),
        None => Ok(press(cx, &g.view_id, first, g.press, mods)),
    }
}

/// The grab `id`'s press.
///
/// # Errors
/// `gesture.targetChanged` (`reason: "unknownGrab"`) when it is not known.
pub(crate) fn grab(cx: &Cx, id: u64) -> Result<FillPress, CommandError> {
    cx.session().timeline.fill_grabs.get(&id).cloned().ok_or_else(|| unknown_grab(id))
}

/// Whether the press's manipulated object is as the press found it (the gesture rule).
///
/// # Errors
/// `gesture.targetChanged` when it is gone or its colour, kind or matrix changed.
pub(crate) fn still_current(cx: &Cx, pr: &FillPress) -> Result<(), CommandError> {
    let Some(s) = &pr.shown else { return Ok(()) };
    let doc = cx.document()?;
    let present = doc.drawing(&s.drawing).and_then(|d| mapped(cx, d, &s.object));
    if present.as_ref() == Some(s) {
        return Ok(());
    }
    let state = |m: Option<&Mapped>| {
        m.map_or(Value::Null, |m| {
            json!({ "objectId": m.object, "colourId": m.colour,
                    "kind": crate::commands::colour_edit::kind_name(m.kind), "matrix": m.matrix })
        })
    };
    Err(CommandError::with_details(
        "gesture.targetChanged",
        "the object whose fill mapping the gesture edits changed while it was in progress; nothing was done",
        json!({ "previewed": state(Some(s)), "present": state(present.as_ref()), "reason": "captureLost" }),
    ))
}

/// The command a release at view point `to` sends after press `pr` (design note §3): a click's selection, a handle
/// drag's mapping, or nothing.
///
/// # Errors
/// `gesture.targetChanged` (the gesture rule); `arg.invalid` for a non-finite result.
pub(crate) fn release(
    cx: &Cx,
    pr: &FillPress,
    to: Point,
    click: bool,
) -> Result<Option<(String, Value)>, CommandError> {
    if click {
        return Ok(pr.pick.as_ref().map(|(drawing, ids)| {
            ("draw.selection.set".to_owned(), json!({ "drawingId": drawing.as_str(), "by": "ids", "ids": ids }))
        }));
    }
    let (Some(s), Some(h)) = (&pr.shown, pr.handle) else { return Ok(None) };
    still_current(cx, pr)?;
    let q = crate::shell::apply(&pr.mapping, pr.at);
    let p = crate::shell::apply(&pr.mapping, to);
    let Some(m) = fill_drag(s.kind, s.matrix, h, q, p, pr.mods) else { return Ok(None) };
    if !m.iter().all(|v| v.is_finite()) {
        return Err(CommandError::with_details(
            tt_registry::codes::ARG_INVALID,
            "the drag gives a fill mapping that is not finite; nothing was done",
            json!({ "pointer": "/events" }),
        ));
    }
    if m == s.matrix {
        return Ok(None);
    }
    Ok(Some((
        "colour.fillMapping.set".to_owned(),
        json!({ "drawingId": s.drawing.as_str(), "objectIds": [s.object], "mapping": { "matrix": m } }),
    )))
}

/// The commands of an Edit Texture gesture.
///
/// # Errors
/// `arg.invalid` for a gesture without samples; [`release`]'s.
pub(crate) fn commands(cx: &Cx, g: &Gesture) -> Result<Vec<(String, Value)>, CommandError> {
    let Some(st) = g.strokes.first() else { return Err(crate::gesture::empty()) };
    let (Some(p0), Some(pn)) = (st.samples.first(), st.samples.last()) else { return Err(crate::gesture::empty()) };
    let pr = press_of(cx, g, p0.v, st.mods)?;
    let click = st.is_click();
    Ok(release(cx, &pr, pn.v, click)?.into_iter().collect())
}

/// The Edit Texture tool's overlay for the scene answer (`docs/canvas-format.md` §20; design note §5): `None` unless
/// the tool is active with a current drawing whose selection holds a gradient- or texture-filled object.
pub(crate) fn scene_fill_mapping(cx: &Cx) -> Option<crate::canvas::SceneFillMapping> {
    if cx.ui().drawing().active_tool != TOOL {
        return None;
    }
    let d = current(cx)?;
    let m = manipulated(cx, &d)?;
    Some(crate::canvas::SceneFillMapping {
        drawing_id: m.drawing.as_str().to_owned(),
        object_id: m.object,
        kind: crate::commands::colour_edit::kind_name(m.kind).to_owned(),
        matrix: m.matrix,
        locked: m.locked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods { constrain: false, alternate: false, temp_select: false };

    fn pt(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn a_move_adds_the_drag_to_the_origin() {
        let m = [100.0, 0.0, 0.0, 50.0, 10.0, 20.0];
        let got = fill_drag(SwatchKind::Texture, m, FillHandle::Move, pt(0.0, 0.0), pt(5.0, -3.0), NONE);
        assert_eq!(got, Some([100.0, 0.0, 0.0, 50.0, 15.0, 17.0]));
    }

    #[test]
    fn a_degenerate_frame_gives_nothing() {
        let m = [1.0, 0.0, 2.0, 0.0, 0.0, 0.0];
        assert_eq!(fill_drag(SwatchKind::Texture, m, FillHandle::Corner(2), pt(0.0, 0.0), pt(1.0, 1.0), NONE), None);
    }
}

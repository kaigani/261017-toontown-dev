//! The scene tools' gestures in the Camera, Top and Side views (05 §3.5, §4, §5.0-§5.5, §6.1; gestures note §7;
//! SI-150, SI-151; M4 C4.3a; M6 C6.1, design note 2): each ends in exactly one command or none. Select (05 §5.1) writes
//! static values and never keys; the keyframing tools (Transform, Rotate, Skew, Scale; 05 §5.2-§5.5) key the changed
//! channels at the current frame.
//!
//! **The press record** (design note 2 §7; rulings E-23, E-28): what a gesture acts on is fixed at the press: the view's
//! mapping, the acting tool, what was grabbed (a furniture handle, a frame marker, a ghost, an arm, content, empty
//! space) and the targets by id with their outcome state. The command is computed from the record at the release, and
//! the release is refused (`gesture.targetChanged`, nothing sent) when a target's state changed meanwhile.

use serde_json::{Value, json};
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::{ElementType, PivotSet};
use tt_registry::CommandError;
use tt_vector::geom::P;

use crate::camera_view::{self, Chain, Matrix};
use crate::commands::anim_common::{eval_error, evaluator};
use crate::commands::render_list::{self, Entry, Overrides, RenderList, Request, Verdict};
use crate::cx::Cx;
use crate::gesture::{Gesture, HANDLE_PX, InputSpace, Mods, ROTATE_PX};
use crate::scene_mapping::SceneMapping;
use crate::shell::{Point, ViewType};

/// The gesture tool names of the scene tools (distinct from the drawing tools': `select` is both, SI-148).
pub(crate) const SCENE_SELECT: &str = "scene:select";
pub(crate) const SCENE_TRANSFORM: &str = "scene:transform";
/// The Skew tool, and the Transform tool's temporary Skew (05 §5.0 line 394; SI-151).
pub(crate) const SCENE_SKEW: &str = "scene:skew";
/// The Rotate tool (05 §5.3; M6 C6.1).
pub(crate) const SCENE_ROTATE: &str = "scene:rotate";
/// The Scale tool (05 §5.5; M6 C6.1).
pub(crate) const SCENE_SCALE: &str = "scene:scale";
/// The Motion tool (05 §5.6; M6 C6.2a, design note 6 §2).
pub(crate) const SCENE_MOTION: &str = "scene:motion";
/// The Motion recording tool (05 §14.3; M6 C6.2a, design note 7 §3).
pub(crate) const SCENE_RECORD: &str = "scene:record";
/// Every scene gesture tool.
/// The bone tools (05 §13.4; M6 C6.3a, `bone_gesture`): Camera view only.
pub(crate) const SCENE_BONE_TOOLS: &[&str] = &[
    "scene:boneCreate",
    "scene:boneSetup",
    "scene:boneManipulate",
    "scene:boneInverse",
    "scene:boneForward",
    "scene:boneInfluence",
    "scene:boneParent",
];

pub(crate) const SCENE_GESTURE_TOOLS: &[&str] = &[
    SCENE_SELECT,
    SCENE_TRANSFORM,
    SCENE_SKEW,
    SCENE_ROTATE,
    SCENE_SCALE,
    SCENE_MOTION,
    SCENE_RECORD,
    "scene:boneCreate",
    "scene:boneSetup",
    "scene:boneManipulate",
    "scene:boneInverse",
    "scene:boneForward",
    "scene:boneInfluence",
    "scene:boneParent",
];

/// The pick tolerance in view pixels (05 §3.5).
pub(crate) const PICK_PX: f64 = 4.0;

/// Skew handles sit this far outside each side's midpoint (SI-150).
pub(crate) const SKEW_OUT_PX: f64 = 12.0;

/// The Rotate tool's rotation circle: half the box's diagonal plus this, at least [`CIRCLE_MIN_PX`] (design note 2 §4).
pub(crate) const CIRCLE_OUT_PX: f64 = 12.0;
/// See [`CIRCLE_OUT_PX`].
pub(crate) const CIRCLE_MIN_PX: f64 = 24.0;

/// The Record tool's rotation handle sits this far above the box's top side midpoint (05 §14.3 item 1: "a bounding box
/// with scale handles and a rotation handle"; ruling F-102 item 2).
pub(crate) const RECORD_ROTATE_OUT_PX: f64 = 24.0;

/// Whether `tool` is a scene gesture tool.
#[must_use]
pub(crate) fn is_scene(tool: &str) -> bool {
    SCENE_GESTURE_TOOLS.contains(&tool)
}

/// The acting gesture tool of stored scene tool `stored` with the modifiers held at the press (05 §5.0 lines 393-394):
/// the temporary-select modifier makes Transform, Rotate, Skew and Scale act as Select; the alternate modifier makes
/// Transform act as Skew (SI-151). The stored tool never changes.
#[must_use]
pub(crate) fn acting_tool(stored: &str, mods: Mods) -> &'static str {
    match stored {
        "transform" | "rotate" | "skew" | "scale" | "motion" if mods.temp_select => SCENE_SELECT,
        "transform" if mods.alternate => SCENE_SKEW,
        "transform" => SCENE_TRANSFORM,
        "rotate" => SCENE_ROTATE,
        "skew" => SCENE_SKEW,
        "scale" => SCENE_SCALE,
        "motion" => SCENE_MOTION,
        "record" => SCENE_RECORD,
        "boneCreate" => "scene:boneCreate",
        "boneSetup" => "scene:boneSetup",
        "boneManipulate" => "scene:boneManipulate",
        "boneInverse" => "scene:boneInverse",
        "boneForward" => "scene:boneForward",
        "boneInfluence" => "scene:boneInfluence",
        "boneParent" => "scene:boneParent",
        _ => SCENE_SELECT,
    }
}

/// Whether `tool` keys at the current frame (05 §5.0 line 398: every scene tool but Select).
fn keys(tool: &str) -> bool {
    tool != SCENE_SELECT
}

/// The furniture handle a drag starts on (SI-150; design note 2 §4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Handle {
    /// Corner `i`: 0 top-left, 1 top-right, 2 bottom-right, 3 bottom-left (view pixels, y down).
    Corner(usize),
    /// Side `i`: 0 top, 1 right, 2 bottom, 3 left.
    Side(usize),
    /// The skew handle outside side `i`.
    Skew(usize),
    /// The rotation zone outside a corner (Select, Transform).
    Rotate,
    /// Around the rotation circle (the Rotate tool).
    Circle,
    Pivot,
}

/// What a press grabbed (05 line 354's priority), resolved at the press.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Grab {
    /// A furniture handle of the selection's box.
    Handle(Handle),
    /// Inside the selection's box: a move.
    Inside,
    /// An element arm of a peg being rotated (05 line 374).
    Arm { peg: Id },
    /// A peg ghost (05 line 373): its child.
    Ghost { child: Id },
    /// A camera's field-of-view handle in a Top or Side view (05 §12.4; design note 9).
    Wedge { camera: Id },
    /// The Motion tool: a motion point (`<channelId>/<pointId>`) of `node` (05 §5.6).
    MotionPoint { node: Id, point: String },
    /// The Motion tool: a selected node's current-frame indicator on its path.
    Indicator { node: Id },
    /// The Motion tool: a selected node's path between its points, at the curve location picked (segment, parameter).
    PathAt { node: Id, segment: u32, s: f64 },
    /// A Drop Shadow's handle, or inside its box (06 §3.4; `shadow_gesture`).
    Shadow(Box<crate::shadow_gesture::Shadow>, crate::shadow_gesture::Part),
    /// A bone tool's grab (05 §13.4; `bone_gesture`).
    Bone(crate::bone_gesture::BoneGrab),
    /// Nothing a drag acts on (a rubber band).
    Empty,
}

impl Grab {
    /// What the press answers the window (design note 4 §3.2: its cursor and preview): `{kind}` with `handle` and
    /// `index` for a furniture handle, `pegId` for an arm, `childId` for a ghost.
    pub(crate) fn to_json(&self) -> Value {
        match self {
            Self::Handle(h) => {
                let (name, index) = match *h {
                    Handle::Corner(i) => ("corner", Some(i)),
                    Handle::Side(i) => ("side", Some(i)),
                    Handle::Skew(i) => ("skew", Some(i)),
                    Handle::Rotate => ("rotate", None),
                    Handle::Circle => ("circle", None),
                    Handle::Pivot => ("pivot", None),
                };
                match index {
                    Some(i) => json!({ "kind": "handle", "handle": name, "index": i }),
                    None => json!({ "kind": "handle", "handle": name }),
                }
            }
            Self::Inside => json!({ "kind": "inside" }),
            Self::Shadow(s, part) => part.to_json(&s.effect),
            Self::Bone(b) => b.to_json(),
            Self::Arm { peg } => json!({ "kind": "arm", "pegId": peg.as_str() }),
            Self::Ghost { child } => json!({ "kind": "ghost", "childId": child.as_str() }),
            Self::Wedge { camera } => json!({ "kind": "wedge", "cameraId": camera.as_str() }),
            Self::MotionPoint { node, point } => {
                json!({ "kind": "motionPoint", "nodeId": node.as_str(), "pointId": point })
            }
            Self::Indicator { node } => json!({ "kind": "indicator", "nodeId": node.as_str() }),
            Self::PathAt { node, segment, s } => {
                json!({ "kind": "path", "nodeId": node.as_str(), "segment": segment, "s": s })
            }
            Self::Empty => json!({ "kind": "empty" }),
        }
    }
}

/// A handle as drawn (view pixels; design note 2 §4).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HandleAt {
    /// `corner`, `side`, `skew`.
    pub kind: String,
    /// Corner 0 top-left … 3 bottom-left; side 0 top, 1 right, 2 bottom, 3 left.
    pub index: usize,
    pub at: [f64; 2],
}

/// The rotation circle of the Rotate tool (05 line 424).
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct CircleAt {
    pub centre: [f64; 2],
    pub radius: f64,
}

/// The scene tool's furniture as the view draws it and the press hits it (design note 2 §4), in **view pixels** (its
/// handles have fixed sizes on screen), in every scene view.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Furniture {
    /// The acting tool without modifiers (`scene:select`, …).
    pub tool: String,
    /// The selection's box.
    #[serde(rename = "box")]
    pub bbox: [f64; 4],
    pub handles: Vec<HandleAt>,
    /// The tool's pivot marker.
    pub pivot: Option<[f64; 2]>,
    /// The Rotate tool's circle.
    pub circle: Option<CircleAt>,
}

/// The furniture of the current scene tool over the selection, from the boxes the view shows (design note 2 §4);
/// `None` without a selection or when the Camera view runs a drawing tool.
///
/// # Errors
/// The evaluator's refusals.
pub(crate) fn furniture(
    cx: &Cx,
    m: &SceneMapping,
    boxes: &[(Id, [f64; 4])],
) -> Result<Option<Furniture>, CommandError> {
    let ortho = matches!(m, SceneMapping::Ortho(_));
    let shell = cx.ui().shell();
    if !ortho && !shell.scene_family {
        return Ok(None);
    }
    let tool = acting_tool(&shell.scene_tool, Mods::default());
    let doc = cx.document()?;
    let sel = editable_selected(cx);
    let Some(b) = union(sel.iter().filter_map(|id| node_box(doc, id, boxes))) else { return Ok(None) };
    let pivot = match pivot_kind(tool) {
        Some(k) if !ortho => pivot_marker(cx, m, &sel[0], k)?,
        _ => None,
    };
    let mut handles = Vec::new();
    // The Motion tool shows the path, not handles (05 §5.6); the Record tool scale handles and the rotation zone, no
    // skew handles (05 §14.3 item 1).
    if !ortho && tool != SCENE_MOTION {
        if !matches!(tool, SCENE_SKEW | SCENE_ROTATE) {
            for (i, c) in corners(&b).iter().enumerate() {
                handles.push(HandleAt { kind: "corner".into(), index: i, at: [c.x, c.y] });
            }
        }
        if tool != SCENE_ROTATE {
            for (i, c) in midpoints(&b).iter().enumerate() {
                handles.push(HandleAt { kind: "side".into(), index: i, at: [c.x, c.y] });
            }
        }
        if !matches!(tool, SCENE_SCALE | SCENE_ROTATE | SCENE_RECORD) {
            for (i, c) in skew_handles(&b).iter().enumerate() {
                handles.push(HandleAt { kind: "skew".into(), index: i, at: [c.x, c.y] });
            }
        }
        // The Record tool's rotation handle (05 §14.3 item 1; F-102 item 2): a drag on it records rotation, as the
        // rotation zone outside a corner does.
        if tool == SCENE_RECORD {
            let r = record_rotate_handle(&b);
            handles.push(HandleAt { kind: "rotate".into(), index: 0, at: [r.x, r.y] });
        }
    }
    let circle = (tool == SCENE_ROTATE && !ortho).then(|| {
        let c = pivot.unwrap_or(Point { x: (b[0] + b[2]) / 2.0, y: (b[1] + b[3]) / 2.0 });
        CircleAt { centre: [c.x, c.y], radius: circle_radius(&b) }
    });
    Ok(Some(Furniture { tool: tool.to_owned(), bbox: b, handles, pivot: pivot.map(|p| [p.x, p.y]), circle }))
}

/// The record of a press (design note 2 §7).
#[derive(Debug, Clone)]
pub(crate) struct Press {
    /// The acting gesture tool.
    pub tool: String,
    pub mapping: SceneMapping,
    /// The press point, view pixels.
    pub at: Point,
    /// What a drag from the press acts on (05 line 354 among the drag targets: a handle, an arm, a wedge handle, the
    /// box's inside, a ghost).
    pub grab: Grab,
    /// What a click at the press acts on: a frame marker (05 line 375) first, else content (peg-only resolved).
    pub marker: Option<u32>,
    pub content: Option<Id>,
    /// Peg-only mode refused the content under the press (05 §6.1), reported if the gesture is a click.
    pub content_refusal: Option<CommandError>,
    /// The selection at the press, the targets of a drag on the furniture.
    pub selection: Vec<Id>,
    /// The selection's box in view pixels.
    pub bbox: Option<[f64; 4]>,
    /// The tool's pivot marker in view pixels.
    pub pivot: Option<Point>,
    /// The targets' outcome state (E-23).
    pub state: Value,
    /// The Motion tool: the first selected node's current-frame indicator, view pixels (where a click with the add-key
    /// modifier moves it from).
    pub indicator: Option<Point>,
}

impl Press {
    /// The targets the record fixes: the selection, or what the press grabbed.
    fn targets(&self) -> Vec<Id> {
        let mut t = self.selection.clone();
        match &self.grab {
            Grab::Arm { peg } => t.push(peg.clone()),
            Grab::Ghost { child } | Grab::Wedge { camera: child } => t.push(child.clone()),
            Grab::MotionPoint { node, .. } | Grab::Indicator { node } | Grab::PathAt { node, .. } => {
                t.push(node.clone())
            }
            _ => {}
        }
        if let Some(c) = &self.content {
            t.push(c.clone());
        }
        t
    }
}

fn dist(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn rect_of(m: &Matrix, r: &tt_vector::geom::Rect) -> [f64; 4] {
    let c = [(r.min_x, r.min_y), (r.max_x, r.min_y), (r.max_x, r.max_y), (r.min_x, r.max_y)];
    let (mut b0, mut b1) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for &(x, y) in &c {
        let q = camera_view::apply(m, Point { x, y });
        b0 = [b0[0].min(q.x), b0[1].min(q.y)];
        b1 = [b1[0].max(q.x), b1[1].max(q.y)];
    }
    [b0[0], b0[1], b1[0], b1[1]]
}

/// The frame's render list through the view's camera, shared by the furniture and the pick: the one the view's answer
/// built (ruling F-14: a press builds none after an answer), so it is the answer's request, `never_wait` included (the
/// press picks in what the view shows).
fn render_list(cx: &Cx, chain: &Chain) -> Result<std::rc::Rc<RenderList>, CommandError> {
    let doc = cx.document()?;
    let overrides = Overrides::default();
    let req = Request {
        scene: &chain.scene,
        frame: chain.frame,
        camera: None,
        width: chain.width,
        height: chain.height,
        only: None,
        overrides: &overrides,
        never_wait: true,
        effects: crate::commands::anim_display::effects_shown(cx),
        stand: None,
    };
    let mut ev = evaluator(doc, "picking in the scene view");
    render_list::shared(cx, &req, &mut ev)
}

/// The Camera view's shown elements and their boxes in view pixels (drawn or around the frame), front-most last: one
/// function for the furniture drawn and the furniture hit.
pub(crate) fn camera_boxes(chain: &Chain, list: &RenderList) -> Vec<(Id, [f64; 4])> {
    boxes_where(chain, list, |en| matches!(en.verdict, Verdict::Drawn | Verdict::OutOfFrame))
}

/// The boxes the furniture stands on and a press on it finds: the shown ones, and a selected element's that shapes a
/// clip or only casts a shadow (M7 design note 5 §7.5). It is moved by its handles as any element is, though neither a
/// click nor a rubber band finds what the picture does not show (06 §6.8).
pub(crate) fn furniture_boxes(cx: &Cx, chain: &Chain, list: &RenderList) -> Vec<(Id, [f64; 4])> {
    let selected = editable_selected(cx);
    boxes_where(chain, list, |en| match en.verdict {
        Verdict::Drawn | Verdict::OutOfFrame => true,
        Verdict::Mask | Verdict::ShadowOnly => selected.contains(&en.id),
        _ => false,
    })
}

fn boxes_where(chain: &Chain, list: &RenderList, shown: impl Fn(&Entry) -> bool) -> Vec<(Id, [f64; 4])> {
    list.entries
        .iter()
        .filter(|en| shown(en))
        .filter_map(|en| {
            let (t, b) = (en.to_pixel?, en.bounds?);
            Some((en.id.clone(), rect_of(&camera_view::compose(&chain.output_to_view, &t.0), &b)))
        })
        .collect()
}

/// What a scene view shows with a box: element id and box (view pixels), front-most last; and the Camera view's render
/// list for its pick.
/// What a press picks in: the boxes the view shows, the Camera view's render list, the Top / Side composition.
type Shown = (Vec<(Id, [f64; 4])>, Option<std::rc::Rc<RenderList>>, Option<crate::canvas::Scene>);

fn shown_boxes(cx: &Cx, m: &SceneMapping) -> Result<Shown, CommandError> {
    match m {
        SceneMapping::Camera(chain) => {
            let list = render_list(cx, chain)?;
            Ok((camera_boxes(chain, &list), Some(list), None))
        }
        SceneMapping::Ortho(o) => {
            let (scene, _) = crate::canvas::ortho_composition(cx, &o.view_id)?;
            Ok((crate::canvas::ortho_boxes(&scene), None, Some(scene)))
        }
    }
}

/// The targets of a drag on the furniture: the staging selection, resolved in peg-only mode by the pick's resolution
/// (design note 2 §7: "the staging selection after the peg-only resolution"; 05 §6.1), each target once, the elements
/// without a parent peg left out. The arrow and depth nudges resolve the same selection the same way (host
/// `nudge_targets`, ruling F-45 item 2); found by the F-47 real-input check: a drag after the mode was turned on moved
/// the child while a nudge moved its peg.
pub(crate) fn selected(cx: &Cx) -> Vec<Id> {
    let raw = cx.app().selection_list("staging").iter().filter_map(|k| Id::parse(k).ok());
    let doc = match cx.document() {
        Ok(d) if crate::commands::anim_display::peg_only(cx) => d,
        _ => return raw.collect(),
    };
    let mut resolver = PegOnly::new(doc);
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Id> = Vec::new();
    for id in raw {
        if let Ok(t) = resolver.resolve(&id)
            && seen.insert(t.clone())
        {
            out.push(t);
        }
    }
    out
}

/// The staging selection a view interaction acts on (the furniture, a press, the Rotate tool's arms, the nudges): as
/// [`selected`] resolves it, without locked nodes. 04 line 72: "A locked element cannot be selected or edited in the
/// scene-planning views" (ruling F-120; D-80: the element lock is a scene-planning aid, an agent addressing the element
/// by id still acts). 04 §10.4 makes the lock per element; it does not pass to children. A locked node stays selected,
/// its selection highlight drawn, but it has no furniture and no press grabs it.
pub(crate) fn editable_selected(cx: &Cx) -> Vec<Id> {
    let Ok(doc) = cx.document() else { return selected(cx) };
    selected(cx).into_iter().filter(|id| !locked(doc, id)).collect()
}

fn locked(doc: &Document, id: &Id) -> bool {
    doc.element(id).is_some_and(|e| *e.locked())
}

fn union(boxes: impl Iterator<Item = [f64; 4]>) -> Option<[f64; 4]> {
    boxes.reduce(|u, b| [u[0].min(b[0]), u[1].min(b[1]), u[2].max(b[2]), u[3].max(b[3])])
}

/// The box of node `id`: its own when shown, else (a peg, a skeleton) the union of its shown descendants' boxes
/// (design note 2 §3).
fn node_box(doc: &Document, id: &Id, boxes: &[(Id, [f64; 4])]) -> Option<[f64; 4]> {
    if let Some((_, b)) = boxes.iter().find(|(e, _)| e == id) {
        return Some(*b);
    }
    let sc = doc.scene_of(id).and_then(|s| doc.scene(s))?;
    let below = tt_anim::hierarchy::descendants(sc.tree(), id);
    union(boxes.iter().filter(|(e, _)| below.contains(e)).map(|(_, b)| *b))
}

/// Which pivot a tool's marker shows (design note 2 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PivotKind {
    /// The Transform tool's: the static pivot it moves (05 line 418; M4's marker, as `overlays.pivots` shows it).
    Static,
    /// The Rotate tool's: the rotation pivot as evaluated (static plus animated, 05 line 425).
    Rotation,
    /// The Scale tool's: the scale pivot as evaluated (05 line 439).
    Scale,
}

/// The tool's pivot marker of node `id` in view pixels: the pivot, a point of the node's own space, through its world
/// matrix (M4's rule, SI-150). A peg's or skeleton's static pivot is its `pivot`; an element's its rotation pivot.
pub(crate) fn pivot_marker(cx: &Cx, m: &SceneMapping, id: &Id, kind: PivotKind) -> Result<Option<Point>, CommandError> {
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "picking in the scene view");
    let f = f64::from(m.frame());
    let p = match kind {
        PivotKind::Static => doc
            .element(id)
            .and_then(|e| e.transform().as_ref().and_then(|t| t.rotation_pivot.as_ref().or(t.pivot.as_ref())))
            .map_or([0.0, 0.0], |q| [q.x, q.y]),
        // The rotation centre is the position plus the pivot in the parent's space (C61A-R1S-06).
        PivotKind::Rotation => {
            let c = crate::commands::anim_eval::rotation_centre(&mut ev, id, f)?;
            return Ok(m.scene_to_view(c));
        }
        // The scale pivot is a fixed point of the scale: the node's world matrix carries it to the scale centre.
        PivotKind::Scale => ev.local(id, f).map_err(eval_error)?.scale_pivot,
    };
    let world = ev.world(id, f).map_err(eval_error)?;
    Ok(m.scene_to_view(world.apply([p[0], p[1], 0.0])))
}

/// The pivot kind of acting tool `tool` (none for Select and Skew).
fn pivot_kind(tool: &str) -> Option<PivotKind> {
    match tool {
        SCENE_TRANSFORM => Some(PivotKind::Static),
        SCENE_ROTATE => Some(PivotKind::Rotation),
        SCENE_SCALE => Some(PivotKind::Scale),
        _ => None,
    }
}

fn corners(b: &[f64; 4]) -> [Point; 4] {
    [Point { x: b[0], y: b[1] }, Point { x: b[2], y: b[1] }, Point { x: b[2], y: b[3] }, Point { x: b[0], y: b[3] }]
}

fn midpoints(b: &[f64; 4]) -> [Point; 4] {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    [Point { x: cx, y: b[1] }, Point { x: b[2], y: cy }, Point { x: cx, y: b[3] }, Point { x: b[0], y: cy }]
}

/// The Record tool's rotation handle (view pixels, y down): above the top side's midpoint.
fn record_rotate_handle(b: &[f64; 4]) -> Point {
    let top = midpoints(b)[0];
    Point { x: top.x, y: top.y - RECORD_ROTATE_OUT_PX }
}

fn skew_handles(b: &[f64; 4]) -> [Point; 4] {
    let m = midpoints(b);
    [
        Point { x: m[0].x, y: m[0].y - SKEW_OUT_PX },
        Point { x: m[1].x + SKEW_OUT_PX, y: m[1].y },
        Point { x: m[2].x, y: m[2].y + SKEW_OUT_PX },
        Point { x: m[3].x - SKEW_OUT_PX, y: m[3].y },
    ]
}

/// The Rotate tool's circle radius for box `b` (design note 2 §4).
#[must_use]
pub(crate) fn circle_radius(b: &[f64; 4]) -> f64 {
    ((b[2] - b[0]).hypot(b[3] - b[1]) / 2.0 + CIRCLE_OUT_PX).max(CIRCLE_MIN_PX)
}

fn inside(b: &[f64; 4], p: Point) -> bool {
    inside_by(b, p, 0.0)
}

/// Inside `b` grown by `tol` view pixels on every side.
fn inside_by(b: &[f64; 4], p: Point, tol: f64) -> bool {
    p.x >= b[0] - tol && p.x <= b[2] + tol && p.y >= b[1] - tol && p.y <= b[3] + tol
}

/// The handle of `tool`'s furniture under `p` (SI-150; design note 2 §4), tested in order: the pivot marker, corners,
/// sides, skew handles, the rotation zone. The Top and Side views draw the box only (05 §3.5 line 347).
pub(crate) fn handle_at(tool: &str, ortho: bool, b: &[f64; 4], pivot: Option<Point>, p: Point) -> Option<Handle> {
    if ortho {
        return None;
    }
    if tool != SCENE_SELECT && tool != SCENE_SKEW && pivot.is_some_and(|q| dist(q, p) <= HANDLE_PX) {
        return Some(Handle::Pivot);
    }
    if tool == SCENE_ROTATE {
        return None;
    }
    let c = corners(b);
    if tool != SCENE_SKEW
        && let Some(i) = (0..4).find(|&i| dist(c[i], p) <= HANDLE_PX)
    {
        return Some(Handle::Corner(i));
    }
    let m = midpoints(b);
    if let Some(i) = (0..4).find(|&i| dist(m[i], p) <= HANDLE_PX) {
        return Some(Handle::Side(i));
    }
    if tool == SCENE_SCALE {
        return None;
    }
    // The Record tool's rotation handle (F-102 item 2), drawn from this furniture.
    if tool == SCENE_RECORD && dist(record_rotate_handle(b), p) <= HANDLE_PX {
        return Some(Handle::Rotate);
    }
    // The Record tool's box has scale handles and the rotation zone, no skew handles (05 §14.3 item 1).
    let k = skew_handles(b);
    if tool != SCENE_RECORD
        && let Some(i) = (0..4).find(|&i| dist(k[i], p) <= HANDLE_PX)
    {
        return Some(Handle::Skew(i));
    }
    if tool == SCENE_SKEW {
        return None;
    }
    (!inside(b, p) && c.iter().any(|&q| dist(q, p) <= ROTATE_PX)).then_some(Handle::Rotate)
}

/// The outcome state of targets (E-23): what a gesture's command depends on beyond its samples.
pub(crate) fn target_state(doc: &Document, ids: &[Id]) -> Value {
    Value::Array(
        ids.iter()
            .map(|id| match doc.element(id) {
                None => json!({ "id": id.as_str(), "exists": false }),
                Some(e) => {
                    let raw =
                        doc.entry_raw_json(&tt_model::document::EntryKey::Element(id.clone())).unwrap_or_default();
                    let parent = doc
                        .scene_of(id)
                        .and_then(|s| doc.scene(s))
                        .and_then(|sc| tt_anim::hierarchy::parents(sc.tree()).get(id).cloned().flatten());
                    json!({
                        "id": id.as_str(),
                        "exists": true,
                        "locked": *e.locked(),
                        "visible": *e.visible_in_scene(),
                        "parent": parent.map(|p| p.as_str().to_owned()),
                        "transform": raw.get("transform"),
                        "channels": raw.get("channels"),
                        // An effect's own values (a shadow's transform).
                        "params": crate::commands::fx_params::FxType::of(*e.element_type())
                            .map(|ty| crate::commands::fx_params::constants(e, ty)),
                    })
                }
            })
            .collect(),
    )
}

/// The node a scene action acts on in peg-only mode (05 §6.1 lines 472-476): an element's parent peg; a peg or a camera
/// itself (a peg-only pick leaves the peg selected: resolving it again would climb to its parent); an element with no
/// parent peg is refused. One resolution for a press, a rubber band, a drag of the selection and the arrow and depth
/// nudges (ruling F-45 item 2, C61B-R1S-02).
pub(crate) fn peg_only_resolve(doc: &Document, id: &Id) -> Result<Id, CommandError> {
    PegOnly::new(doc).resolve(id)
}

/// [`peg_only_resolve`] over many nodes: each scene's parents are read once (a selection of every element of a large
/// scene is resolved in one walk of its tree, not one walk per node).
pub(crate) struct PegOnly<'a> {
    doc: &'a Document,
    parents: std::collections::HashMap<Id, std::collections::BTreeMap<Id, Option<Id>>>,
}

impl<'a> PegOnly<'a> {
    pub(crate) fn new(doc: &'a Document) -> Self {
        Self { doc, parents: std::collections::HashMap::new() }
    }

    /// The node `id` resolves to, or the refusal.
    pub(crate) fn resolve(&mut self, id: &Id) -> Result<Id, CommandError> {
        let doc = self.doc;
        if matches!(doc.element(id).map(|e| *e.element_type()), Some(ElementType::Camera | ElementType::Peg)) {
            return Ok(id.clone());
        }
        let parent = doc.scene_of(id).and_then(|s| {
            let map = match self.parents.entry(s.clone()) {
                std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert(doc.scene(s).map(|sc| tt_anim::hierarchy::parents(sc.tree())).unwrap_or_default())
                }
            };
            map.get(id).cloned().flatten()
        });
        parent
            .filter(|p| doc.element(p).map(|e| *e.element_type()) == Some(ElementType::Peg))
            .ok_or_else(|| peg_only_refusal(id))
    }
}

fn peg_only_refusal(id: &Id) -> CommandError {
    CommandError::with_details(
        "anim.pegOnlyNoPeg",
        // 05 line 1161's wording first (ruling F-46 item 1), then what to do.
        "Peg-only mode: the picked element has no parent peg; add a parent peg, or turn the mode off",
        json!({ "elementId": id.as_str(), "kind": "info" }),
    )
}

/// The front-most unlocked content under view point `v` within [`PICK_PX`] (05 §3.5; SI-150).
fn pick_content(
    cx: &Cx,
    m: &SceneMapping,
    list: Option<&RenderList>,
    composition: Option<&crate::canvas::Scene>,
    v: Point,
) -> Result<Option<Id>, CommandError> {
    use crate::commands::inspect::{Steps, hits_in};
    let doc = cx.document()?;
    match (m, list) {
        (SceneMapping::Camera(chain), Some(list)) => {
            let inv = camera_view::invert(&chain.output_to_view)
                .ok_or_else(|| crate::commands::common::invalid("/view", "the Camera view's transform is singular"))?;
            let ring = (0..8).map(|k| {
                let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
                Point { x: v.x + PICK_PX * a.cos(), y: v.y + PICK_PX * a.sin() }
            });
            for q in std::iter::once(v).chain(ring) {
                let o = camera_view::apply(&inv, q);
                for h in hits_in(cx, doc, list, P::new(o.x, o.y), true, Steps::Kept)? {
                    if let Ok(id) = Id::parse(h.element_id())
                        && !locked(doc, &id)
                    {
                        return Ok(Some(id));
                    }
                }
            }
            Ok(None)
        }
        (SceneMapping::Ortho(o), _) => {
            let hits = match composition {
                Some(scene) => crate::commands::inspect::ortho_hits_in(cx, scene, v, PICK_PX)?,
                None => {
                    let win = cx.ui().shell().view(&o.view_id)?.clone();
                    crate::commands::inspect::ortho_hits(cx, &win, v)?
                }
            };
            for h in hits {
                if let Ok(id) = Id::parse(h.element_id())
                    && !locked(doc, &id)
                {
                    return Ok(Some(id));
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// An overlay point (camera output pixels in the Camera view, view pixels in Top / Side) → view pixels.
pub(crate) fn overlay_to_view(m: &SceneMapping, a: [f64; 2]) -> Point {
    match m {
        SceneMapping::Camera(c) => camera_view::apply(&c.output_to_view, Point { x: a[0], y: a[1] }),
        SceneMapping::Ortho(_) => Point { x: a[0], y: a[1] },
    }
}

/// The record of a press at view point `v` with acting tool `tool` (design note 2 §3, §7).
///
/// # Errors
/// The mapping's and the evaluator's refusals.
pub(crate) fn press(cx: &Cx, view_id: &str, v: Point, tool: &str) -> Result<Press, CommandError> {
    let w = cx.ui().shell().view(view_id)?.clone();
    let m = crate::scene_mapping::of(cx, &w)?;
    let doc = cx.document()?;
    let ortho = matches!(m, SceneMapping::Ortho(_));
    let peg_only = crate::commands::anim_display::peg_only(cx);
    let (boxes, list, composition) = shown_boxes(cx, &m)?;
    // A Drop Shadow's handles are shown in the selection's place (`shadow_gesture`), so they are grabbed in its place.
    let shadow = match (&m, &list) {
        (SceneMapping::Camera(chain), Some(list)) => crate::shadow_gesture::shown(cx, chain, list, tool)?,
        _ => None,
    };
    let sel = match &shadow {
        Some(s) => vec![s.effect.clone()],
        None => editable_selected(cx),
    };
    let boxes = match (&m, &list) {
        (SceneMapping::Camera(chain), Some(list)) => furniture_boxes(cx, chain, list),
        _ => boxes,
    };
    let bbox = match &shadow {
        Some(_) => None,
        None => union(sel.iter().filter_map(|id| node_box(doc, id, &boxes))),
    };
    let pivot = match pivot_kind(tool) {
        Some(k) if !ortho && !sel.is_empty() && shadow.is_none() => pivot_marker(cx, &m, &sel[0], k)?,
        _ => None,
    };
    // 05 line 354: handle of the current tool > motion point of the selected node (C6.2) > frame marker > motion point
    // of another node (C6.2) > path (C6.2; a peg ghost is an element's path) > bone (C6.3) > content > camera. A drag
    // takes the furniture (its handles, the arms, the box's inside: the current tool's handle) or a ghost; a click takes
    // a frame marker, else content (design note 2 §3).
    let mut grab = match shadow {
        Some(s) => s.part_at(v).map_or(Grab::Empty, |part| Grab::Shadow(Box::new(s), part)),
        None => Grab::Empty,
    };
    // The bone tools act in the Camera view only (05 §13.4): their own pick (`bone_gesture`); none in Top or Side.
    if SCENE_BONE_TOOLS.contains(&tool) {
        if !ortho {
            let chain = camera_view::chain(cx, &w)?;
            grab = Grab::Bone(crate::bone_gesture::press(cx, &chain, tool.trim_start_matches("scene:"), v)?);
        }
    } else if tool == SCENE_SCALE
        && !ortho
        && let Some(g) = crate::bone_gesture::scale_press(cx, &camera_view::chain(cx, &w)?, v)?
    {
        // 05 line 440: "On a bone, Scale grabs the bone tip and changes only that bone's length" (F-114).
        grab = Grab::Bone(g);
    } else if tool != SCENE_MOTION
        && let Some(b) = bbox
        && let Some(h) = handle_at(tool, ortho, &b, pivot, v)
    {
        grab = Grab::Handle(h);
    }
    let ov = crate::scene_overlay::build_for_pick(cx, &m, [w.size.width, w.size.height])?;
    // The current frame's marker lies under the current-frame indicator: picking it would change nothing (05 line 375),
    // so a click there reaches the content.
    let now = m.frame();
    // The nearest kept tick within the pick distance (ticks may lie 2 view pixels apart, F-19 item 5).
    let ticks: &[crate::scene_overlay::MarkerAt] = ov.kept_ticks.as_ref().map_or(&ov.markers, |k| &k.0);
    let mut marker = ticks
        .iter()
        .filter(|mk| mk.frame != now)
        .map(|mk| (dist(overlay_to_view(&m, mk.at), v), mk.frame))
        .filter(|(d, _)| *d <= PICK_PX)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, f)| f);
    let mut indicator = None;
    if tool == SCENE_MOTION {
        let (g, at, outranks) = motion_pick(cx, &m, [w.size.width, w.size.height], &sel, marker.is_some(), v)?;
        indicator = at;
        if outranks {
            marker = None;
        }
        grab = g;
    }
    if grab == Grab::Empty {
        // Arms are the Rotate tool's handles (05 line 426).
        if tool == SCENE_ROTATE {
            for arm in &ov.arms {
                if arm.to.iter().any(|t| dist(overlay_to_view(&m, *t), v) <= HANDLE_PX)
                    && let Ok(peg) = Id::parse(&arm.peg_id)
                {
                    grab = Grab::Arm { peg };
                    break;
                }
            }
        }
        // The cameras' wedge handles (Top / Side; 05 §12.4, design note 9): a drag sets the field of view.
        if grab == Grab::Empty && ortho {
            let on_handle = composition
                .iter()
                .flat_map(|s| s.cameras.iter().flatten())
                .find(|c| c.handles.iter().any(|h| dist(Point { x: h[0], y: h[1] }, v) <= HANDLE_PX));
            if let Some(camera) = on_handle.and_then(|c| Id::parse(&c.element_id).ok()) {
                grab = Grab::Wedge { camera };
            }
        }
        // In the Top and Side views a flat element is a line edge-on: its box has no height (or no width), so a
        // person's press, on a whole pixel, is inside within the pick tolerance (C6.1c fix round, found by the real
        // input receipts: the drag otherwise picked and never moved).
        if grab == Grab::Empty
            && let Some(b) = bbox
            && inside_by(&b, v, if ortho { PICK_PX } else { 0.0 })
        {
            grab = Grab::Inside;
        }
        if grab == Grab::Empty && tool != SCENE_MOTION {
            for g in &ov.ghosts {
                let pts: Vec<[f64; 2]> = g.points.iter().map(|a| overlay_to_view(&m, *a)).map(|q| [q.x, q.y]).collect();
                if crate::scene_pick::near_polyline(&pts, [v.x, v.y], PICK_PX)
                    && let Ok(child) = Id::parse(&g.element_id)
                    && !locked(doc, &child)
                {
                    grab = Grab::Ghost { child };
                    break;
                }
            }
        }
    }
    // A click picks content (M4's rule: also inside the selection's box), peg-only resolved (05 §6.1).
    let mut content = None;
    let mut content_refusal = None;
    if let Some(id) = pick_content(cx, &m, list.as_deref(), composition.as_ref(), v)? {
        if peg_only {
            match peg_only_resolve(doc, &id) {
                Ok(t) => content = Some(t),
                Err(e) => content_refusal = Some(e),
            }
        } else {
            content = Some(id);
        }
    }
    let mut p = Press {
        tool: tool.to_owned(),
        mapping: m,
        at: v,
        grab,
        marker,
        content,
        content_refusal,
        selection: sel,
        bbox,
        pivot,
        state: Value::Null,
        indicator,
    };
    p.state = target_state(doc, &p.targets());
    Ok(p)
}

/// The Motion tool's pick at view point `v` (05 §5.6, line 354's order; design note 6 §2): a motion point of a selected
/// node, then a selected node's current-frame indicator (both above a frame marker); below a marker, a motion point of
/// another displayed node, then a selected node's path between its points (at the frame of the place picked). Locked
/// nodes are not picked. Answers the grab, the first selected node's indicator in view pixels, and whether the grab
/// outranks a frame marker.
fn motion_pick(
    cx: &Cx,
    m: &SceneMapping,
    view: [f64; 2],
    sel: &[Id],
    marker: bool,
    v: Point,
) -> Result<(Grab, Option<Point>, bool), CommandError> {
    use crate::scene_overlay::PathAt;
    let doc = cx.document()?;
    let ov = crate::scene_overlay::build_for_motion_pick(cx, m, view)?;
    let is_selected = |p: &PathAt| sel.iter().any(|s| s.as_str() == p.node_id);
    let node_of = |p: &PathAt| Id::parse(&p.node_id).ok().filter(|id| !locked(doc, id));
    let indicator = sel
        .first()
        .and_then(|s| ov.paths.iter().find(|p| p.node_id == s.as_str()))
        .and_then(|p| p.current)
        .map(|a| overlay_to_view(m, a));
    let point_near = |p: &PathAt| {
        p.motion_points
            .iter()
            .map(|q| (dist(overlay_to_view(m, q.at), v), q))
            .filter(|(d, _)| *d <= HANDLE_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, q)| q.id.clone())
    };
    for p in ov.paths.iter().filter(|p| is_selected(p)) {
        if let (Some(node), Some(point)) = (node_of(p), point_near(p)) {
            return Ok((Grab::MotionPoint { node, point }, indicator, true));
        }
    }
    for p in ov.paths.iter().filter(|p| is_selected(p)) {
        if let (Some(node), Some(c)) = (node_of(p), p.current)
            && dist(overlay_to_view(m, c), v) <= HANDLE_PX
        {
            return Ok((Grab::Indicator { node }, indicator, true));
        }
    }
    if marker {
        return Ok((Grab::Empty, indicator, false));
    }
    for p in ov.paths.iter().filter(|p| !is_selected(p)) {
        if let (Some(node), Some(point)) = (node_of(p), point_near(p)) {
            return Ok((Grab::MotionPoint { node, point }, indicator, false));
        }
    }
    for p in ov.paths.iter().filter(|p| is_selected(p)) {
        let Some(node) = node_of(p) else { continue };
        let pts: Vec<[f64; 2]> = p.points.iter().map(|a| overlay_to_view(m, *a)).map(|q| [q.x, q.y]).collect();
        if crate::scene_pick::near_polyline(&pts, [v.x, v.y], PICK_PX)
            && let Some((segment, s)) = crate::scene_overlay::path_place_near(cx, m, &node, v, PICK_PX)?
        {
            return Ok((Grab::PathAt { node, segment, s }, indicator, false));
        }
    }
    Ok((Grab::Empty, indicator, false))
}

/// The press record of gesture `g`: the one its press stored (the window's grab, or the `pointer` request's down), else
/// one taken now at its first sample (a replay, which names no grab). A grab that is no longer known (aborted, dropped
/// as the oldest of eight, or from before an engine restart) refuses `gesture.targetChanged` with `reason:
/// "unknownGrab"` (design note 2 §7; finding C61A-R1S-03): the release is never taken as a fresh press.
fn press_of(cx: &Cx, g: &Gesture) -> Result<Option<Press>, CommandError> {
    if let Some(id) = g.scene_grab {
        return match cx.session().timeline.scene_grabs.get(&id) {
            Some(p) => Ok(Some(p.clone())),
            None => Err(CommandError::with_details(
                "gesture.targetChanged",
                "the gesture's press is no longer known (it was cancelled, newer presses replaced it, or the engine restarted)",
                json!({ "reason": "unknownGrab", "grabId": id }),
            )),
        };
    }
    let Some(st) = g.strokes.first() else { return Ok(None) };
    let Some(p0) = st.samples.first() else { return Ok(None) };
    Ok(Some(press(cx, &g.view_id, p0.v, &g.tool)?))
}

/// Whether a press's targets are as it found them (the gesture rule, E-23 / E-28): a lost pointer capture asks what a
/// release would (ruling F-45 item 1, C61B-R1S-01; plan lines 225-228, E-86 item 1) and nothing is sent either way.
///
/// # Errors
/// `gesture.targetChanged` (`reason: "captureLost"`) when a target changed since the press.
pub(crate) fn still_current(cx: &Cx, pr: &Press) -> Result<(), CommandError> {
    let present = target_state(cx.document()?, &pr.targets());
    if present == pr.state {
        return Ok(());
    }
    Err(CommandError::with_details(
        "gesture.targetChanged",
        "what the gesture acted on changed while it was in progress; nothing was done",
        json!({ "previewed": pr.state, "present": present, "reason": "captureLost" }),
    ))
}

/// The command `anim.transform.set` with the tool's target (Select: static; the keyframing tools: keyed at the
/// current frame, 05 §5.0 line 398) over `nodes`, plus `fields`.
fn transform(keyed: bool, frame: u32, nodes: &[Id], fields: Value) -> (String, Value) {
    let mut v = json!({
        "nodeIds": nodes.iter().map(|n| n.as_str()).collect::<Vec<_>>(),
        "target": if keyed { "key" } else { "static" },
    });
    if keyed {
        v["frame"] = json!(frame);
    }
    if let (Some(o), Some(f)) = (v.as_object_mut(), fields.as_object()) {
        o.extend(f.clone());
    }
    ("anim.transform.set".to_owned(), v)
}

/// A parent-space delta as `anim.transform.set`'s `position` (05 §3.5: only the axes the view moves): the Camera view's
/// `{x, y}` (M4's form); a Top or Side view's non-zero axes (`{x: 0}` when nothing moves).
fn position(d: [f64; 3], ortho: bool) -> Value {
    if !ortho {
        return json!({ "x": d[0], "y": d[1] });
    }
    let mut m = serde_json::Map::new();
    for (k, v) in ["x", "y", "z"].iter().zip(d) {
        if v != 0.0 {
            m.insert((*k).into(), json!(v));
        }
    }
    if m.is_empty() {
        m.insert("x".into(), json!(0.0));
    }
    Value::Object(m)
}

/// The command of a scene-tool gesture (design note 2 §6's table), or none.
///
/// # Errors
/// The field of view a wedge handle dragged to view point `v` gives (design note 9 §2): the angle between the camera's
/// viewing direction and the line from the camera to the pointer in the view's plane (Top: the horizontal field of
/// view; Side: the vertical one, converted back through the output aspect), clamped to 1…179; the command is
/// `anim.camera.set`, whose handler writes the static value or keys `fov` at the frame shown (05 §12.4).
fn wedge_command(cx: &Cx, m: &SceneMapping, camera: &Id, v: Point) -> Result<Command, CommandError> {
    let SceneMapping::Ortho(o) = m else { return Err(not_here()) };
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "dragging a camera's field of view");
    let at = ev.camera(camera, f64::from(o.frame)).map_err(eval_error)?;
    let c = o.to_plane(at.position);
    let q = crate::camera_view::apply(&o.view_to_plane, v);
    let side = o.ty == ViewType::Side;
    let (along, lateral) = if side { (q.x - c.x, q.y - c.y) } else { (q.y - c.y, q.x - c.x) };
    let half = lateral.abs().atan2(along);
    // At or past 90° (an edge dragged level with or behind the camera) the field of view is the widest.
    let half_h = if half >= std::f64::consts::FRAC_PI_2 {
        std::f64::consts::FRAC_PI_2
    } else if side {
        let (w, h) = crate::commands::render::output_size(doc, None, None, 1.0)?;
        (half.tan() * f64::from(w) / f64::from(h.max(1))).atan()
    } else {
        half
    };
    let fov = tt_anim::num::tidy((2.0 * half_h).to_degrees().clamp(1.0, 179.0));
    Ok(("anim.camera.set".to_owned(), json!({ "cameraId": camera.as_str(), "fov": fov, "frame": o.frame })))
}

/// `gesture.targetChanged`; the mapping's and the evaluator's refusals.
pub(crate) fn all_commands(cx: &Cx, g: &Gesture) -> Result<Vec<(String, Value)>, CommandError> {
    let Some(st) = g.strokes.first() else { return Ok(Vec::new()) };
    let Some(pn) = st.samples.last().copied() else { return Ok(Vec::new()) };
    let Some(pr) = press_of(cx, g)? else { return Ok(Vec::new()) };
    let doc = cx.document()?;
    // E-23 / E-28: the targets as the press found them, or nothing.
    let present = target_state(doc, &pr.targets());
    if present != pr.state {
        return Err(CommandError::with_details(
            "gesture.targetChanged",
            "what the gesture acted on changed while it was in progress; nothing was done",
            json!({ "previewed": pr.state, "present": present }),
        ));
    }
    let p0 = pr.at;
    let tool = pr.tool.as_str();
    let keyed = keys(tool);
    let frame = pr.mapping.frame();
    let is_click = st.is_click();
    let ortho = matches!(pr.mapping, SceneMapping::Ortho(_));
    let sel = &pr.selection;
    let drag = |b: [f64; 4]| Drag { cx, m: &pr.mapping, keyed, sel, b, p0, pn: pn.v, constrain: st.mods.constrain };
    if is_click && let Some(frame) = pr.marker {
        return Ok(vec![("timeline.currentFrame.set".to_owned(), json!({ "frame": frame }))]);
    }
    if tool == SCENE_MOTION
        && let Some(c) = motion_commands(cx, &pr, is_click, st.mods, pn.v, frame, ortho)?
    {
        return Ok(c);
    }
    if tool == SCENE_RECORD && !is_click {
        return record_commands(cx, &pr, &st.samples);
    }
    if let Grab::Bone(b) = &pr.grab {
        let SceneMapping::Camera(chain) = &pr.mapping else { return Ok(Vec::new()) };
        let drag = crate::bone_gesture::BoneDrag { p0, pn: pn.v, mods: st.mods, is_click };
        return crate::bone_gesture::commands(cx, chain, tool.trim_start_matches("scene:"), b, drag);
    }
    if SCENE_BONE_TOOLS.contains(&tool) {
        return Ok(Vec::new());
    }
    match pr.grab.clone() {
        Grab::Shadow(s, part) if !is_click => {
            return Ok(s.command(part, p0, pn.v, st.mods.constrain).into_iter().collect());
        }
        Grab::Ghost { child } if !is_click => {
            let d = pr.mapping.delta_to_parent(cx, &child, p0, pn.v)?;
            let fields = json!({ "position": position(d, ortho), "relative": true });
            return Ok(vec![transform(false, frame, &[child], fields)]);
        }
        Grab::Wedge { camera } if !is_click => {
            return Ok(vec![wedge_command(cx, &pr.mapping, &camera, pn.v)?]);
        }
        Grab::Arm { peg } if !is_click => {
            let about = pivot_marker(cx, &pr.mapping, &peg, PivotKind::Rotation)?.unwrap_or(p0);
            let deg = turn(about, p0, pn.v, st.mods.constrain) * mirror(cx, &pr.mapping, &peg)?;
            return Ok(vec![transform(keyed, frame, &[peg], json!({ "rotation": deg, "relative": true }))]);
        }
        Grab::Handle(h) if !is_click => {
            let Some(b) = pr.bbox else { return Ok(Vec::new()) };
            return handle_drag(&drag(b), h, pr.pivot, tool).map(|c| c.into_iter().collect());
        }
        Grab::Inside if !is_click && !sel.is_empty() => {
            // In the Top and Side views every tool's furniture is the box, a move inside it (design note 2 §4).
            if !ortho {
                if tool == SCENE_ROTATE {
                    let Some(b) = pr.bbox else { return Ok(Vec::new()) };
                    return handle_drag(&drag(b), Handle::Circle, pr.pivot, tool).map(|c| c.into_iter().collect());
                }
                if matches!(tool, SCENE_SKEW | SCENE_SCALE) {
                    return Ok(Vec::new());
                }
            }
            // Each moved node follows the pointer along the view's visible axes: the drag's delta in its own parent's
            // space (05 lines 347-351; in the Camera view at its own depth). Nodes whose deltas agree share one command;
            // several commands commit as one undo step (finding C61A-R1S-02; `gesture::finish`).
            let mut groups: Vec<(Value, Vec<Id>)> = Vec::new();
            for id in sel {
                let d = position(pr.mapping.delta_to_parent(cx, id, p0, pn.v)?, ortho);
                match groups.iter_mut().find(|(g, _)| *g == d) {
                    Some((_, ids)) => ids.push(id.clone()),
                    None => groups.push((d, vec![id.clone()])),
                }
            }
            return Ok(groups
                .into_iter()
                .map(|(d, ids)| transform(keyed, frame, &ids, json!({ "position": d, "relative": true })))
                .collect());
        }
        _ => {}
    }
    // The Rotate tool: a drag anywhere around the rotation circle rotates (05 line 424).
    if tool == SCENE_ROTATE && !is_click && !sel.is_empty() {
        if ortho {
            return Err(not_here());
        }
        if let Some(b) = pr.bbox {
            return handle_drag(&drag(b), Handle::Circle, pr.pivot, tool).map(|c| c.into_iter().collect());
        }
    }
    if !is_click && matches!(tool, SCENE_SKEW | SCENE_SCALE | SCENE_ROTATE) {
        return if ortho { Err(not_here()) } else { Ok(Vec::new()) };
    }
    let extend = st.mods.constrain;
    let peg_only = crate::commands::anim_display::peg_only(cx);
    let ids: Vec<String> = if is_click {
        if let Some(e) = &pr.content_refusal {
            return Err(e.clone());
        }
        pr.content.iter().map(|id| id.as_str().to_owned()).collect()
    } else {
        // A rubber band (Select and Transform; 05 line 397): every unlocked element whose box touches the rectangle.
        let r = [p0.x.min(pn.v.x), p0.y.min(pn.v.y), p0.x.max(pn.v.x), p0.y.max(pn.v.y)];
        let (boxes, _, _) = shown_boxes(cx, &pr.mapping)?;
        let mut out: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut resolver = PegOnly::new(doc);
        let mut refused = None;
        for (id, b) in &boxes {
            if !(b[0] <= r[2] && b[2] >= r[0] && b[1] <= r[3] && b[3] >= r[1]) || locked(doc, id) {
                continue;
            }
            let t = if peg_only { resolver.resolve(id) } else { Ok(id.clone()) };
            match t {
                Ok(t) => {
                    let k = t.as_str().to_owned();
                    if seen.insert(k.clone()) {
                        out.push(k);
                    }
                }
                Err(e) => refused = Some(e),
            }
        }
        if out.is_empty()
            && let Some(e) = refused
        {
            return Err(e);
        }
        out
    };
    let mode = if extend { if is_click { "toggle" } else { "add" } } else { "replace" };
    if extend && ids.is_empty() {
        return Ok(Vec::new());
    }
    let clicked = if is_click { ids.first().cloned() } else { None };
    Ok(view_selection(cx, ids, mode, clicked.as_deref()))
}

/// A person's selection in a view (05 line 396: "Selecting a node in a view selects it in the Timeline and shows its
/// properties"; ruling F-138 item 2, C63B-R2L-01): the selection `ids` combined by `mode` (`replace`, `add` or
/// `toggle`) with the staging selection leaves, selected in the Timeline as the Timeline's own row click selects them
/// (`element.select`, replacing), then, for a click that leaves its node selected, that node made current
/// (`element.current.set`), whose fields the Properties panel's Element page shows, and last that selection as the
/// staging selection (`edit.selection.set`, replacing). The scene tools' click and rubber
/// band and the bone tools' click select through it; an agent's `edit.selection.set` stays the staging selection alone.
pub(crate) fn view_selection(cx: &Cx, ids: Vec<String>, mode: &str, clicked: Option<&str>) -> Vec<(String, Value)> {
    let mut after = cx.app().selection_of(crate::commands::common::EditContext::Staging.as_str());
    match mode {
        "add" => {
            for i in &ids {
                if !after.contains(i) {
                    after.push(i.clone());
                }
            }
        }
        "toggle" => {
            for i in &ids {
                match after.iter().position(|s| s == i) {
                    Some(k) => {
                        after.remove(k);
                    }
                    None => after.push(i.clone()),
                }
            }
        }
        _ => after.clone_from(&ids),
    }
    let mut out = vec![("element.select".to_owned(), json!({ "elementIds": after, "mode": "replace" }))];
    if let Some(c) = clicked.filter(|c| after.iter().any(|a| a == c)) {
        out.push(("element.current.set".to_owned(), json!({ "elementId": c })));
    }
    // Last, as before the sync: the staging selection the click leaves. `element.select` mirrors the Timeline's rows
    // into it, so the click's own `add` or `toggle` would apply twice; the resolved selection replaces instead.
    out.push(("edit.selection.set".to_owned(), json!({ "context": "staging", "ids": after, "mode": "replace" })));
    out
}

/// A command and its parameters, as a gesture sends it.
pub(crate) type Command = (String, Value);

/// What a Record tool press records (05 §14.3 item 2): `(kind, handle, the pivot it turns or scales about)`, or `None`
/// for a press that records nothing (no box, nothing under it).
pub(crate) fn record_kind(pr: &Press) -> Option<(&'static str, &'static str, Option<PivotKind>)> {
    match &pr.grab {
        Grab::Inside => Some(("translate", "corner", None)),
        Grab::Handle(Handle::Corner(_)) => Some(("scale", "corner", Some(PivotKind::Scale))),
        // Sides 1 and 3 (right, left) scale X; 0 and 2 (top, bottom) Y.
        Grab::Handle(Handle::Side(i)) => {
            Some(("scale", if i % 2 == 1 { "horizontal" } else { "vertical" }, Some(PivotKind::Scale)))
        }
        Grab::Handle(Handle::Rotate) => Some(("rotate", "corner", Some(PivotKind::Rotation))),
        _ => None,
    }
}

/// The Record tool's release (05 §14.3; design note 7 §3): the drag's samples as `anim.record.run` takes them, each
/// sample's time from the press in seconds and its point in the node's parent space (for translate the drag's offset
/// from the press; for rotate and scale the pivot's parent-space point plus the offset from the pivot's view point), the
/// start frame the current frame. The Camera view only: a Top or Side view shows the depth axis the recording does not
/// take (`arg.invalid`, reason `orthographicView`).
///
/// # Errors
/// The mapping's and the evaluator's refusals.
fn record_commands(cx: &Cx, pr: &Press, samples: &[crate::gesture::Sample]) -> Result<Vec<Command>, CommandError> {
    let Some((kind, handle, pivot)) = record_kind(pr) else { return Ok(Vec::new()) };
    let Some(node) = pr.selection.first() else { return Ok(Vec::new()) };
    if matches!(pr.mapping, SceneMapping::Ortho(_)) {
        return Err(CommandError::with_details(
            tt_registry::codes::ARG_INVALID,
            "motion recording acts in the Camera view: a Top or Side view shows the depth axis, and a recording takes X and \
             Y in the parent space (05 §14.4)",
            json!({ "reason": "orthographicView" }),
        ));
    }
    let frame = pr.mapping.frame();
    let (from_view, from_parent) = match pivot {
        None => (pr.at, [0.0, 0.0]),
        Some(k) => {
            let at = pivot_marker(cx, &pr.mapping, node, k)?.unwrap_or(pr.at);
            let doc = cx.document()?;
            let mut ev = crate::commands::anim_common::evaluator(doc, "recording motion");
            let l = ev.local(node, f64::from(frame)).map_err(crate::commands::anim_common::eval_error)?;
            let off = if k == PivotKind::Scale { l.scale_pivot } else { l.rotation_pivot };
            (at, [l.position[0] + off[0], l.position[1] + off[1]])
        }
    };
    let t0 = samples.first().map_or(0.0, |s| s.t_ms);
    let mut out = Vec::with_capacity(samples.len());
    for s in samples {
        let d = pr.mapping.delta_to_parent(cx, node, from_view, s.v)?;
        out.push(json!({
            "t": ((s.t_ms - t0) / 1000.0).max(0.0),
            "x": tt_anim::num::tidy(from_parent[0] + d[0]),
            "y": tt_anim::num::tidy(from_parent[1] + d[1]),
        }));
    }
    Ok(vec![(
        "anim.record.run".to_owned(),
        json!({ "nodeId": node.as_str(), "kind": kind, "handle": handle, "startFrame": frame, "samples": out }),
    )])
}

/// The commands a bone tool's drag released at `to` with `mods` would send (design note 13 §11; ruling F-131 item 1:
/// the bone preview runs them as a dry run); `None` for a press that grabbed no bone or outside the Camera view.
/// `is_click` is the release's own rule over the stroke so far ([`crate::gesture::is_click_path`]; ruling F-137 item 4):
/// a click sends nothing to preview (its selection is the release's), so the preview answers the scene as it is.
///
/// # Errors
/// The bone gesture's refusals.
pub(crate) fn bone_drag(
    cx: &Cx,
    pr: &Press,
    to: Point,
    mods: Mods,
    is_click: bool,
) -> Result<Option<Vec<Command>>, CommandError> {
    let (Grab::Bone(grab), SceneMapping::Camera(chain)) = (&pr.grab, &pr.mapping) else { return Ok(None) };
    if is_click {
        return Ok(Some(Vec::new()));
    }
    let drag = crate::bone_gesture::BoneDrag { p0: pr.at, pn: to, mods, is_click: false };
    crate::bone_gesture::commands(cx, chain, pr.tool.trim_start_matches("scene:"), grab, drag).map(Some)
}

/// The command a Motion tool point drag released at `to` would send, with the dragged point's node (ruling F-62: the
/// preview runs it as a dry run); `None` for any other press.
///
/// # Errors
/// The mapping's and the path's refusals.
pub(crate) fn motion_point_drag(cx: &Cx, pr: &Press, to: Point) -> Result<Option<(Id, Command)>, CommandError> {
    let Grab::MotionPoint { node, .. } = &pr.grab else { return Ok(None) };
    let ortho = matches!(pr.mapping, SceneMapping::Ortho(_));
    let built = motion_commands(cx, pr, false, Mods::default(), to, pr.mapping.frame(), ortho)?;
    Ok(built.and_then(|v| v.into_iter().next()).map(|c| (node.clone(), c)))
}

/// The Motion tool's commands at the release (05 §5.6; design note 6 §2; rulings F-60, F-62), or `None` for a click
/// that selects content as Select does:
///
/// - a click on a motion point selects it (`anim.path.point.select`, its declared default: a keyframe moves the current
///   frame, F-60); a drag moves it in the view's two axes (`anim.path.point.set`, absolute values: Top X/Z, Side Z/Y,
///   the Camera view at the node's depth);
/// - a click on the current-frame indicator adds a keyframe there (`anim.path.point.add {kind: "key"}`: the current
///   frame, the node's position); a click on the path between points inserts a control point at that place's frame;
/// - a click with the add-key modifier (the alternate modifier, interim: SI-237) adds a keyframe at the current frame at
///   the clicked position: the first selected node moved from its indicator to the click, keyed (`anim.keyExists` when
///   a keyframe is there already, as `anim.path.point.add`);
/// - a drag of the node itself (its content, its indicator, the selection's box) moves the motion keyframe at the
///   current frame, or creates one there at the new position: the keyframing tools' move (`anim.transform.set {target:
///   "key", position, relative}`), one undo step.
fn motion_commands(
    cx: &Cx,
    pr: &Press,
    is_click: bool,
    mods: Mods,
    to: Point,
    frame: u32,
    ortho: bool,
) -> Result<Option<Vec<(String, Value)>>, CommandError> {
    // The add-key modifier is the alternate one; the extend modifier the constrain one (05 line 397).
    let (add_key, extend) = (mods.alternate, mods.constrain);
    let p0 = pr.at;
    let doc = cx.document()?;
    match &pr.grab {
        // Ruling F-107 item 1 (SI-245; by analogy with 05 line 397): with the extend modifier a click adds the point to
        // the selected points of its path, or removes it; a point of another path starts a new selection there (one
        // path's points at a time, as `anim.path.point.select` takes them). Without it, the point alone.
        Grab::MotionPoint { node, point } if is_click && !add_key && extend => {
            let channel = point.split('/').next().unwrap_or_default();
            let same_path = |id: &String| id.split('/').next() == Some(channel);
            let mut ids: Vec<String> = cx
                .app()
                .selection_of(crate::commands::common::EditContext::FunctionEditor.as_str())
                .into_iter()
                .filter(|id| same_path(id) && cx.resolve_as(id, tt_model::ObjectType::MotionPoint).is_ok())
                .collect();
            match ids.iter().position(|id| id == point) {
                Some(i) => {
                    ids.remove(i);
                }
                None => ids.push(point.clone()),
            }
            if ids.is_empty() {
                return Ok(Some(vec![(
                    "edit.selection.set".to_owned(),
                    json!({ "context": "functionEditor", "ids": [] }),
                )]));
            }
            return Ok(Some(vec![(
                "anim.path.point.select".to_owned(),
                json!({ "pointIds": ids, "nodeId": node.as_str(), "moveCurrentFrame": false }),
            )]));
        }
        Grab::MotionPoint { point, .. } if is_click && !add_key => {
            return Ok(Some(vec![("anim.path.point.select".to_owned(), json!({ "pointIds": [point] }))]));
        }
        Grab::MotionPoint { node, point } if !is_click => {
            let d = pr.mapping.delta_to_parent(cx, node, p0, to)?;
            let path = crate::commands::anim_path::path_result(doc, node)?;
            let Some(q) = path.points.iter().find(|q| q.id == *point) else { return Ok(Some(Vec::new())) };
            let at = [q.x, q.y, q.z];
            let mut params = json!({ "pointIds": [point] });
            // Only the axes the view moves (05 §3.5).
            let axes: Vec<usize> = if ortho { (0..3).filter(|i| d[*i] != 0.0).collect() } else { vec![0, 1] };
            if axes.is_empty() {
                return Ok(Some(Vec::new()));
            }
            for i in axes {
                params[["x", "y", "z"][i]] = json!(tt_anim::num::tidy(at[i] + d[i]));
            }
            return Ok(Some(vec![("anim.path.point.set".to_owned(), params)]));
        }
        Grab::Indicator { node } if is_click && !add_key => {
            return Ok(Some(vec![(
                "anim.path.point.add".to_owned(),
                json!({ "nodeId": node.as_str(), "kind": "key" }),
            )]));
        }
        Grab::PathAt { node, segment, s } if is_click && !add_key => {
            // At the curve location clicked (05 lines 709-711: `at: {segment, s}`; F-67 item 1).
            return Ok(Some(vec![(
                "anim.path.point.add".to_owned(),
                json!({ "nodeId": node.as_str(), "kind": "control", "at": { "segment": segment, "s": s } }),
            )]));
        }
        Grab::PathAt { .. } if !is_click => return Ok(Some(Vec::new())),
        _ => {}
    }
    if is_click && add_key {
        let Some(node) = pr.selection.first().cloned() else { return Ok(Some(Vec::new())) };
        let path = crate::commands::anim_path::path_result(doc, &node)?;
        if path.points.iter().any(|q| q.kind == "key" && q.frame == f64::from(frame)) {
            return Err(crate::commands::anim_path::key_exists(f64::from(frame)));
        }
        // Out of the node's range there is no indicator: the add refuses as `anim.path.point.add` does.
        let Some(from) = pr.indicator else {
            return Ok(Some(vec![(
                "anim.path.point.add".to_owned(),
                json!({ "nodeId": node.as_str(), "kind": "key" }),
            )]));
        };
        let d = pr.mapping.delta_to_parent(cx, &node, from, p0)?;
        return Ok(Some(vec![transform(
            true,
            frame,
            &[node],
            json!({ "position": position(d, ortho), "relative": true }),
        )]));
    }
    if is_click {
        return Ok(None);
    }
    let nodes: Vec<Id> = match &pr.grab {
        Grab::Indicator { node } => vec![node.clone()],
        Grab::Inside => pr.selection.clone(),
        _ => pr.content.iter().cloned().collect(),
    };
    let mut groups: Vec<(Value, Vec<Id>)> = Vec::new();
    for id in &nodes {
        let d = position(pr.mapping.delta_to_parent(cx, id, p0, to)?, ortho);
        match groups.iter_mut().find(|(g, _)| *g == d) {
            Some((_, ids)) => ids.push(id.clone()),
            None => groups.push((d, vec![id.clone()])),
        }
    }
    Ok(Some(
        groups
            .into_iter()
            .map(|(d, ids)| transform(true, frame, &ids, json!({ "position": d, "relative": true })))
            .collect(),
    ))
}

/// The undo label of a scene gesture's several `anim.transform.set` commands committed as one step: the label of one
/// command over all their nodes (`Move Elements`, `Move Nodes`).
pub(crate) fn batch_label(cx: &Cx, commands: &[(String, Value)]) -> Option<String> {
    let doc = cx.document().ok()?;
    let mut ids: Vec<String> = Vec::new();
    for (_, p) in commands {
        ids.extend(p.get("nodeIds")?.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_owned)));
    }
    let first = commands.first()?.1.clone();
    let mut params = first;
    params["nodeIds"] = json!(ids);
    crate::commands::anim_transform::label_of(doc, &params)
}

/// The first of [`all_commands`] (the single equivalent command most scene gestures have).
///
/// # Errors
/// As [`all_commands`].
pub(crate) fn commands(cx: &Cx, g: &Gesture) -> Result<Option<(String, Value)>, CommandError> {
    Ok(all_commands(cx, g)?.into_iter().next())
}

/// A rotation, skew or scale drag in a Top or Side view: those channels are the Camera view's (05 §3.5 line 347).
fn not_here() -> CommandError {
    CommandError::with_details(
        tt_registry::codes::ARG_INVALID,
        "rotate, skew and scale act in the Camera view; the Top and Side views move along their two axes (05 §3.5)",
        json!({ "reason": "orthographicView" }),
    )
}

/// The on-screen turn from `a` to `b` about `centre` in degrees, anticlockwise positive (view y down; 11 line 148), in
/// (−180, 180]; constrain snaps to 15°.
fn turn(centre: Point, a: Point, b: Point, constrain: bool) -> f64 {
    let a0 = (a.y - centre.y).atan2(a.x - centre.x);
    let a1 = (b.y - centre.y).atan2(b.x - centre.x);
    let mut deg = -(a1 - a0).to_degrees();
    if deg > 180.0 {
        deg -= 360.0;
    } else if deg <= -180.0 {
        deg += 360.0;
    }
    if constrain { (deg / 15.0).round() * 15.0 } else { deg }
}

/// −1 when node `id` is mirrored on screen (an odd number of negative scale factors on its chain, design note 2 §6): the
/// content then turns with the pointer only if the angle is negated; else 1.
fn mirror(cx: &Cx, m: &SceneMapping, id: &Id) -> Result<f64, CommandError> {
    let SceneMapping::Camera(chain) = m else { return Ok(1.0) };
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "rotating in the Camera view");
    let world = ev.world(id, f64::from(chain.frame)).map_err(eval_error)?;
    let l = &world.0;
    Ok(if l[0] * l[5] - l[1] * l[4] < 0.0 { -1.0 } else { 1.0 })
}

/// One handle drag's inputs.
struct Drag<'a> {
    cx: &'a Cx,
    m: &'a SceneMapping,
    keyed: bool,
    sel: &'a [Id],
    b: [f64; 4],
    p0: Point,
    pn: Point,
    constrain: bool,
}

/// The factor along one axis about `pivot`: 1 when the press is on the pivot's line.
fn factor(press: f64, release: f64, pivot: f64) -> f64 {
    let den = press - pivot;
    if den.abs() < 1e-9 { 1.0 } else { (release - pivot) / den }
}

fn has_pivot_keys(doc: &Document, id: &Id) -> bool {
    doc.element(id)
        .and_then(|e| e.channels().as_ref())
        .is_some_and(|c| c.contains_key("pivot.x") || c.contains_key("pivot.y"))
}

fn handle_drag(
    d: &Drag<'_>,
    h: Handle,
    pivot: Option<Point>,
    tool: &str,
) -> Result<Option<(String, Value)>, CommandError> {
    let Drag { cx, m, keyed, sel, p0, pn, constrain, .. } = *d;
    let frame = m.frame();
    let b = &d.b;
    let centre = Point { x: (b[0] + b[2]) / 2.0, y: (b[1] + b[3]) / 2.0 };
    Ok(Some(match h {
        Handle::Pivot => {
            let SceneMapping::Camera(chain) = m else { return Ok(None) };
            let doc = cx.document()?;
            let e = &sel[0];
            let set = doc.element(e).and_then(|x| PivotSet::of(*x.element_type())).unwrap_or(PivotSet::Camera);
            if set == PivotSet::Camera {
                return Ok(None);
            }
            // The pivot moves with the pointer, in the node's own fields (05 lines 418, 425, 439).
            let to_view = camera_view::element_to_view(cx, chain, e)?.ok_or_else(|| camera_view::behind(e))?;
            let from_view = camera_view::invert(&to_view).ok_or_else(|| camera_view::behind(e))?;
            let (a, z) = (camera_view::apply(&from_view, p0), camera_view::apply(&from_view, pn));
            let du = render_list::DU_PER_FIELD;
            let (dx, dy) = ((z.x - a.x) / du, (z.y - a.y) / du);
            // Transform: the static pivot, never keyed (05 line 418). Rotate and Scale: static, or keyed `pivot` when
            // the node already has pivot keys (05 lines 425, 439).
            if tool != SCENE_TRANSFORM && has_pivot_keys(doc, e) {
                let fields = json!({ "pivot": { "x": dx, "y": dy }, "relative": true });
                return Ok(Some(transform(true, frame, &sel[..1], fields)));
            }
            let fields = match (set, tool) {
                (PivotSet::Element, t) if t == SCENE_ROTATE => {
                    json!({ "rotationPivot": { "x": dx, "y": dy }, "relative": true })
                }
                (PivotSet::Element, t) if t == SCENE_SCALE => {
                    json!({ "scalePivot": { "x": dx, "y": dy }, "relative": true })
                }
                (PivotSet::Element, _) => {
                    // M4's form (SI-150): the old static pivot plus the delta, both pivots.
                    let old = doc
                        .element(e)
                        .and_then(|el| {
                            el.transform().as_ref().and_then(|t| t.rotation_pivot.as_ref()).map(|q| (q.x, q.y))
                        })
                        .unwrap_or((0.0, 0.0));
                    let p = json!({ "x": old.0 + dx, "y": old.1 + dy });
                    return Ok(Some(transform(
                        false,
                        frame,
                        &sel[..1],
                        json!({ "rotationPivot": p, "scalePivot": p }),
                    )));
                }
                _ => json!({ "pivot": { "x": dx, "y": dy }, "relative": true }),
            };
            transform(false, frame, &sel[..1], fields)
        }
        Handle::Rotate => {
            let deg = turn(centre, p0, pn, constrain) * mirror(cx, m, &sel[0])?;
            transform(keyed, frame, sel, json!({ "rotation": deg, "relative": true }))
        }
        Handle::Circle => {
            let deg = turn(pivot.unwrap_or(centre), p0, pn, constrain) * mirror(cx, m, &sel[0])?;
            transform(keyed, frame, sel, json!({ "rotation": deg, "relative": true }))
        }
        Handle::Corner(i) => {
            let o = corners(b)[(i + 2) % 4];
            let (mut sx, mut sy) = (factor(p0.x, pn.x, o.x), factor(p0.y, pn.y, o.y));
            if constrain {
                let s = if sx.abs() >= sy.abs() { sx } else { sy };
                (sx, sy) = (s, s);
            }
            transform(keyed, frame, sel, json!({ "scale": { "x": sx, "y": sy }, "relative": true }))
        }
        // The Skew tool (05 §5.4): top and bottom sides shear horizontally, left and right vertically (SI-151).
        Handle::Side(i) | Handle::Skew(i) if tool == SCENE_SKEW && i % 2 == 1 => return vertical_shear(d, i),
        Handle::Side(i) if tool == SCENE_SKEW => return handle_drag(d, Handle::Skew(i), pivot, tool),
        Handle::Side(i) => {
            // A side changes one axis, and only that axis is sent (05 line 398; C43A-R1-22).
            let scale = match i {
                0 => json!({ "y": factor(p0.y, pn.y, b[3]) }),
                2 => json!({ "y": factor(p0.y, pn.y, b[1]) }),
                1 => json!({ "x": factor(p0.x, pn.x, b[0]) }),
                _ => json!({ "x": factor(p0.x, pn.x, b[2]) }),
            };
            transform(keyed, frame, sel, json!({ "scale": scale, "relative": true }))
        }
        Handle::Skew(i) => {
            let (half, dd) = if i % 2 == 0 {
                ((b[3] - b[1]) / 2.0, if i == 0 { pn.x - p0.x } else { p0.x - pn.x })
            } else {
                ((b[2] - b[0]) / 2.0, if i == 1 { p0.y - pn.y } else { pn.y - p0.y })
            };
            let deg = if half > 1e-9 { (dd / half).atan().to_degrees().clamp(-89.0, 89.0) } else { 0.0 };
            transform(keyed, frame, sel, json!({ "skew": deg, "relative": true }))
        }
    }))
}

/// The Skew tool's vertical shear from the left (`i` = 3) or right (`i` = 1) side (05 §5.4; SI-151): y' = y + k·x in
/// the parent's axes, k the vertical drag over half the box's width (up on the right side, down on the left, is
/// positive). The first selected node's R(θ)·K(κ)·S(sx, sy) premultiplied by the shear is decomposed by 05 §2.5 and the
/// change applied relatively to the selection, keying only the channels whose value changes; `None` when nothing
/// changes.
fn vertical_shear(d: &Drag<'_>, i: usize) -> Result<Option<(String, Value)>, CommandError> {
    let Drag { cx, m, keyed, sel, p0, pn, .. } = *d;
    let b = &d.b;
    let half = (b[2] - b[0]) / 2.0;
    let dy = if i == 1 { p0.y - pn.y } else { pn.y - p0.y };
    let k = if half > 1e-9 { dy / half } else { 0.0 };
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "skewing in the Camera view");
    let l = ev.local(&sel[0], f64::from(m.frame())).map_err(eval_error)?;
    let (cos, sin) = (l.rotation.to_radians().cos(), l.rotation.to_radians().sin());
    let tan = l.skew.to_radians().tan();
    let (sx, sy) = (l.scale[0], l.scale[1]);
    // A = R(θ)·K(κ)·S(sx, sy) = [[a, c], [b, d]].
    let (a, bb) = (cos * sx, sin * sx);
    let (c, dd) = (cos * tan * sy - sin * sy, sin * tan * sy + cos * sy);
    let before = decompose(a, bb, c, dd);
    let after = decompose(a, bb + k * a, c, dd + k * c);
    let mut turn = after.0 - before.0;
    if turn > 180.0 {
        turn -= 360.0;
    } else if turn <= -180.0 {
        turn += 360.0;
    }
    let mut fields = serde_json::Map::new();
    if turn.abs() > 1e-9 {
        fields.insert("rotation".into(), json!(turn));
    }
    if (after.1 - before.1).abs() > 1e-9 {
        fields.insert("skew".into(), json!(after.1 - before.1));
    }
    let mut scale = serde_json::Map::new();
    for (axis, ratio) in [("x", after.2 / before.2), ("y", after.3 / before.3)] {
        if ratio.is_finite() && (ratio - 1.0).abs() > 1e-12 {
            scale.insert(axis.into(), json!(ratio));
        }
    }
    if !scale.is_empty() {
        fields.insert("scale".into(), Value::Object(scale));
    }
    if fields.is_empty() {
        return Ok(None);
    }
    fields.insert("relative".into(), json!(true));
    Ok(Some(transform(keyed, m.frame(), sel, Value::Object(fields))))
}

/// 05 §2.5: [[a, c], [b, d]] = R(θ)·K(κ)·S(sx, sy) → (θ°, κ°, sx, sy).
fn decompose(a: f64, b: f64, c: f64, d: f64) -> (f64, f64, f64, f64) {
    let sx = a.hypot(b);
    let theta = b.atan2(a);
    let (cos, sin) = (theta.cos(), theta.sin());
    let (c2, d2) = (cos * c + sin * d, -sin * c + cos * d);
    let kappa = if d2 == 0.0 { 0.0 } else { (c2 / d2).atan().to_degrees() };
    (theta.to_degrees(), kappa, sx, d2)
}

/// A view-pixel delta at a node's depth → a parent-space delta (fields) of that node in the Camera view (05 §3.5;
/// SI-150).
///
/// # Errors
/// The evaluator's refusals; `inspect.behindCamera`; `anim.valueOutOfRange` for a singular parent.
pub(crate) fn parent_delta(cx: &Cx, chain: &Chain, node: &Id, a: Point, b: Point) -> Result<(f64, f64), CommandError> {
    let doc = cx.document()?;
    let mut ev = evaluator(doc, "moving in the Camera view");
    let f = f64::from(chain.frame);
    let world = ev.world(node, f).map_err(eval_error)?;
    let effects = crate::commands::anim_display::effects_shown(cx);
    let shift = if effects { crate::commands::render_tree::shift_above(doc, &mut ev, node, f)? } else { [0.0; 3] };
    let depth = chain.view.project(crate::commands::render_list::moved_by(&world, shift).translation()).depth;
    if depth <= tt_anim::camera::NEAR_PLANE {
        return Err(camera_view::behind(node));
    }
    let inv = camera_view::invert(&chain.output_to_view)
        .ok_or_else(|| crate::commands::common::invalid("/view", "the Camera view's transform is singular"))?;
    // The delta is a vector: it goes through the linear parts only (view -> output pixels -> camera space at the
    // node's depth, 05 §2.6 -> world -> parent), never as the difference of two converted points, so a round drag
    // gives a round delta (ruling D-28's note).
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let out = (inv[0] * dx + inv[2] * dy, inv[1] * dx + inv[3] * dy);
    let k = 2.0 * depth * tt_anim::num::tan_deg(chain.view.fov / 2.0) / chain.view.width;
    let camera_delta = [out.0 * k, -out.1 * k, 0.0];
    let to_world = chain.view.view.inverse().ok_or_else(|| camera_view::behind(node))?;
    let parent = ev.parent_world(node, f).map_err(eval_error)?.inverse().ok_or_else(|| {
        CommandError::with_details(
            "anim.valueOutOfRange",
            "the parent's world matrix is singular",
            json!({ "nodeId": node.as_str() }),
        )
    })?;
    let p = linear(&parent, linear(&to_world, camera_delta));
    Ok((p[0], p[1]))
}

/// A 4 x 4 matrix's linear part applied to a vector (row-major, as `Mat4::apply` without the translation).
fn linear(m: &tt_anim::matrix::Mat4, v: [f64; 3]) -> [f64; 3] {
    let m = &m.0;
    [
        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
        m[4] * v[0] + m[5] * v[1] + m[6] * v[2],
        m[8] * v[0] + m[9] * v[1] + m[10] * v[2],
    ]
}

/// A `pointer` event's point in a scene view, in view pixels (11 line 354; SI-125, SI-227): `view` as given; in a Camera
/// view `drawing` through the current element's plane, `camera` through the camera's output pixels, `scene` the
/// table-plane point (Z = 0) through the camera; in a Top or Side view `scene` names the visible axes' scene values (Top
/// X and Z, Side Z and Y), and `drawing` and `camera` refuse (no drawing plane, no camera image).
///
/// # Errors
/// The chain's refusals; `arg.invalid`; `inspect.behindCamera`.
pub(crate) fn view_point(
    cx: &Cx,
    w: &crate::shell::ViewWindow,
    space: InputSpace,
    p: Point,
) -> Result<Point, CommandError> {
    if space == InputSpace::View {
        return Ok(p);
    }
    if matches!(w.ty, ViewType::Top | ViewType::Side) {
        if space != InputSpace::Scene {
            return Err(crate::ortho_view::no_drawing_plane(w, "/space"));
        }
        let o = crate::ortho_view::ortho(cx, w)?;
        return Ok(camera_view::apply(&o.plane_to_view, o.scene2_to_plane(p)));
    }
    let chain = camera_view::chain(cx, w)?;
    match space {
        InputSpace::Drawing => {
            let e = camera_view::current_element(cx)?;
            let m = camera_view::element_to_view(cx, &chain, &e)?.ok_or_else(|| camera_view::behind(&e))?;
            Ok(camera_view::apply(&m, p))
        }
        InputSpace::Camera => {
            let inv = camera_view::invert(&chain.image_to_camera)
                .ok_or_else(|| crate::commands::common::invalid("/space", "the camera's scale is degenerate"))?;
            Ok(camera_view::apply(&chain.output_to_view, camera_view::apply(&inv, p)))
        }
        _ => {
            let o = camera_view::scene_to_output(&chain, [p.x, p.y, 0.0]).ok_or_else(|| {
                CommandError::with_details(
                    "inspect.behindCamera",
                    "the scene point is at or behind the camera's near plane",
                    json!({ "pointer": "/events" }),
                )
            })?;
            Ok(camera_view::apply(&chain.output_to_view, o))
        }
    }
}

/// A Camera view's pixels → the current drawing's units at the press (02 line 61: through the current element's full
/// scene transform); the identity without a current element in front of the camera (scene tools read view pixels).
pub(crate) fn press_matrix(cx: &Cx, w: &crate::shell::ViewWindow) -> Result<Matrix, CommandError> {
    let chain = camera_view::chain(cx, w)?;
    let e = camera_view::current_element(cx)?;
    let to_view = camera_view::element_to_view(cx, &chain, &e)?.ok_or_else(|| camera_view::behind(&e))?;
    camera_view::invert(&to_view).ok_or_else(|| camera_view::behind(&e))
}

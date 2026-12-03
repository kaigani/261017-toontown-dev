//! `anim.view.coords.get` (05 §19.3 line 1234; M4 C4.3a, C4.3 plan answer 2): scene points and a Camera view's pixels,
//! for pointer simulation. `anim.view.type.set`, `anim.view.slot.select` and `anim.view.get` stay with M6 (SI-143).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tt_registry::{CommandError, codes, command};

use crate::cx::Cx;
use crate::shell::{Point, ViewType};

/// The space of `points`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum From {
    /// Scene points (fields).
    Scene,
    /// View pixels.
    View,
}

/// A point of `anim.view.coords.get`.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pt {
    /// X.
    x: f64,
    /// Y.
    y: f64,
    /// Scene Z (scene points; a view point's answer carries it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    z: Option<f64>,
}

/// `anim.view.coords.get` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CoordsParams {
    /// A Camera view window.
    view_id: String,
    /// The points.
    #[schemars(length(min = 1, max = 100_000))]
    points: Vec<Pt>,
    /// Their space.
    from: From,
    /// The scene Z of the plane view points are unprojected onto, and of scene points given without `z` (SI-149).
    #[serde(default)]
    depth: f64,
}

/// `{points}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct CoordsResult {
    /// The converted points.
    points: Vec<Pt>,
}

fn behind(i: usize) -> CommandError {
    CommandError::with_details(
        "inspect.behindCamera",
        "the point is at or behind the camera's near plane",
        json!({ "pointer": format!("/points/{i}") }),
    )
}

/// `anim.view.coords.get`: the view window's type (O(1); the precheck and the handler give the same refusal).
pub(crate) fn precheck_coords(cx: &Cx, v: &serde_json::Value) -> Result<(), CommandError> {
    let Some(id) = v.get("viewId").and_then(serde_json::Value::as_str) else { return Ok(()) };
    let Ok(w) = cx.ui().shell().view(id) else { return Ok(()) };
    view_type_refusal(w)
}

fn view_type_refusal(w: &crate::shell::ViewWindow) -> Result<(), CommandError> {
    match w.ty {
        ViewType::Camera | ViewType::Top | ViewType::Side => Ok(()),
        ViewType::Drawing => Err(CommandError::with_details(
            codes::ARG_INVALID,
            "anim.view.coords.get maps scene points in a scene view; the Drawing view converts with view.coordinates.convert",
            json!({ "pointer": "/viewId", "viewId": w.view_id, "viewType": w.ty }),
        )),
    }
}

#[command(
    id = "anim.view.coords.get",
    precheck = precheck_coords,
    kind = query,
    label = "Map scene and view coordinates",
    scopes = [read],
    needs_project,
    example(title = "The table-plane origin in the Camera view", params = r#"{"viewId": "cameraView", "points": [{"x": 0, "y": 0}], "from": "scene"}"#),
    agent_only = "agents map scene points to view pixels for pointer simulation (05 §19.3)",
)]
pub(crate) fn anim_view_coords_get(cx: &mut Cx, p: CoordsParams) -> Result<CoordsResult, CommandError> {
    let w = cx.ui().shell().view(&p.view_id)?.clone();
    view_type_refusal(&w)?;
    if !p.depth.is_finite() {
        return Err(super::common::invalid("/depth", "depth must be finite"));
    }
    if matches!(w.ty, ViewType::Top | ViewType::Side) {
        return ortho_coords(cx, &w, &p);
    }
    let chain = crate::camera_view::chain(cx, &w)?;
    let view_from_output = chain.output_to_view;
    let output_from_view = crate::camera_view::invert(&view_from_output)
        .ok_or_else(|| super::common::invalid("/viewId", "the Camera view's transform is singular"))?;
    let mut out = Vec::with_capacity(p.points.len());
    for (i, q) in p.points.iter().enumerate() {
        if !(q.x.is_finite() && q.y.is_finite() && q.z.is_none_or(f64::is_finite)) {
            return Err(super::common::invalid(&format!("/points/{i}"), "points must be finite"));
        }
        match p.from {
            From::Scene => {
                let z = q.z.unwrap_or(p.depth);
                let o = crate::camera_view::scene_to_output(&chain, [q.x, q.y, z]).ok_or_else(|| behind(i))?;
                let v = crate::camera_view::apply(&view_from_output, o);
                out.push(Pt { x: v.x, y: v.y, z: None });
            }
            From::View => {
                // The camera is rigid and looks along −Z (05 line 236): the plane Z = depth is at distance
                // (camera Z − depth) in front of it.
                let distance = chain.view.position[2] - p.depth;
                if distance <= tt_anim::camera::NEAR_PLANE {
                    return Err(behind(i));
                }
                let o = crate::camera_view::apply(&output_from_view, Point { x: q.x, y: q.y });
                let s = crate::camera_view::output_to_scene(&chain, o, distance).ok_or_else(|| behind(i))?;
                out.push(Pt { x: s[0], y: s[1], z: Some(s[2]) });
            }
        }
    }
    Ok(CoordsResult { points: out })
}

/// `anim.view.coords.get` in a Top or Side view (design note 1 §5; SI-227): scene points drop the depth axis (Top: Y;
/// Side: X); view points answer it as `depth`.
fn ortho_coords(cx: &Cx, w: &crate::shell::ViewWindow, p: &CoordsParams) -> Result<CoordsResult, CommandError> {
    let o = crate::ortho_view::ortho(cx, w)?;
    let mut out = Vec::with_capacity(p.points.len());
    for (i, q) in p.points.iter().enumerate() {
        if !(q.x.is_finite() && q.y.is_finite() && q.z.is_none_or(f64::is_finite)) {
            return Err(super::common::invalid(&format!("/points/{i}"), "points must be finite"));
        }
        match p.from {
            From::Scene => {
                let z = q.z.unwrap_or(p.depth);
                let v = o.scene_to_view([q.x, q.y, z]);
                out.push(Pt { x: v.x, y: v.y, z: None });
            }
            From::View => {
                let s = o.view_to_scene(Point { x: q.x, y: q.y }, p.depth);
                out.push(Pt { x: s[0], y: s[1], z: Some(s[2]) });
            }
        }
    }
    Ok(CoordsResult { points: out })
}

// ----- anim.view.get, anim.view.slot.select, anim.view.type.set (05 §3.1, §19.3; M6 C6.1; SI-143, SI-228) ----------

/// `{viewId}`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ViewIdParams {
    /// A view window.
    view_id: String,
}

/// A point `{x, y}`.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
pub(crate) struct Xy {
    x: f64,
    y: f64,
}

/// An axis-aligned rectangle.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisibleRect {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

/// `anim.view.get` result (A line 615).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ViewState {
    /// `drawing`, `camera`, `top` or `side`.
    #[serde(rename = "type")]
    ty: ViewType,
    /// Zoom factor.
    zoom: f64,
    /// The document point at the view's centre: drawing units (Drawing), camera space in fields (Camera), plane
    /// coordinates in fields (Top: X and −Z; Side: −Z and Y; design note 1 §2).
    pan: Xy,
    /// View rotation, degrees.
    rotation: f64,
    /// The box of the view's corners in the same document space.
    visible_rect: VisibleRect,
    /// The active slot, `A` or `B`.
    slot: String,
}

fn slot_name(i: usize) -> String {
    if i == 0 { "A" } else { "B" }.to_owned()
}

fn state_of(cx: &Cx, w: &crate::shell::ViewWindow) -> ViewState {
    let t = w.transform();
    let ppu = crate::camera_view::pixels_per_unit(cx, w);
    let inv = crate::shell::view_to_doc_matrix(&t, w.size, ppu);
    let corners = [(0.0, 0.0), (w.size.width, 0.0), (w.size.width, w.size.height), (0.0, w.size.height)]
        .map(|(x, y)| crate::shell::apply(&inv, Point { x, y }));
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for c in corners {
        lo = [lo[0].min(c.x), lo[1].min(c.y)];
        hi = [hi[0].max(c.x), hi[1].max(c.y)];
    }
    ViewState {
        ty: w.ty,
        zoom: t.zoom,
        pan: Xy { x: t.centre.x, y: t.centre.y },
        rotation: t.rotation_degrees,
        visible_rect: VisibleRect { min_x: lo[0], min_y: lo[1], max_x: hi[0], max_y: hi[1] },
        slot: slot_name(w.active_slot),
    }
}

#[command(
    id = "anim.view.get",
    kind = query,
    label = "Get a view's state",
    scopes = [read],
    needs_project,
    example(title = "The Top view's state", params = r#"{"viewId": "topView"}"#),
    gui = "read by the view chrome: zoom readout and slot (M6 C6.1)",
)]
pub(crate) fn anim_view_get(cx: &mut Cx, p: ViewIdParams) -> Result<ViewState, CommandError> {
    let w = cx.ui().shell().view(&p.view_id)?.clone();
    Ok(state_of(cx, &w))
}

/// Which slot to show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
pub(crate) enum SlotChoice {
    /// Slot A.
    A,
    /// Slot B.
    B,
    /// The slot that is not active.
    #[default]
    #[serde(rename = "other")]
    Other,
}

/// `anim.view.slot.select` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SlotParams {
    /// A view window.
    view_id: String,
    /// The slot to restore (default: the other one).
    #[serde(default)]
    slot: SlotChoice,
}

/// `{viewId, slot, state}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SlotResult {
    view_id: String,
    /// The active slot now.
    slot: String,
    /// The view's state now (as `anim.view.get`).
    state: ViewState,
}

#[command(
    id = "anim.view.slot.select",
    kind = ui,
    label = "Switch active view",
    scopes = [ui],
    needs_project,
    example(title = "Switch the Camera view window to its other slot", params = r#"{"viewId": "cameraView"}"#),
    gui = "View > Switch Active View and the view window's switch (M6 C6.1)",
)]
pub(crate) fn anim_view_slot_select(cx: &mut Cx, p: SlotParams) -> Result<SlotResult, CommandError> {
    cx.ui().shell().view(&p.view_id)?;
    super::view::agent_may_move(cx)?;
    let w = cx.ui_mut().shell_mut().view_mut(&p.view_id)?;
    let before = w.active_slot;
    let target = match p.slot {
        SlotChoice::A => 0,
        SlotChoice::B => 1,
        SlotChoice::Other => 1 - w.active_slot,
    };
    // The active slot is the window's state (`anim.view.get`'s `slot`): a switch is announced even when both slots
    // hold the same view (M6 C6.1b: the view chrome's slot label followed no notice after a first switch).
    let moved = w.select_slot(target);
    if moved || w.active_slot != before {
        super::view::announce(cx, &p.view_id);
    }
    let w = cx.ui().shell().view(&p.view_id)?.clone();
    Ok(SlotResult { view_id: p.view_id.clone(), slot: slot_name(w.active_slot), state: state_of(cx, &w) })
}

/// A view type (`anim.view.type.set` has no `previous`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TypeChoice {
    Drawing,
    Camera,
    Top,
    Side,
}

/// `anim.view.type.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ViewTypeParams {
    /// A view window.
    view_id: String,
    /// The type.
    #[serde(rename = "type")]
    ty: TypeChoice,
}

/// `{viewId, type}`.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ViewTypeResult {
    view_id: String,
    #[serde(rename = "type")]
    ty: ViewType,
}

#[command(
    id = "anim.view.type.set",
    kind = ui,
    label = "Switch a view window's type",
    scopes = [ui],
    needs_project,
    example(title = "Show the Top view in the Camera view window", params = r#"{"viewId": "cameraView", "type": "top"}"#),
    agent_only = "the same state as view.type.set, which the view window's type switch sends (SI-143; ruling F-6)",
)]
pub(crate) fn anim_view_type_set(cx: &mut Cx, p: ViewTypeParams) -> Result<ViewTypeResult, CommandError> {
    cx.ui().shell().view(&p.view_id)?;
    super::view::agent_may_move(cx)?;
    let ty = match p.ty {
        TypeChoice::Drawing => ViewType::Drawing,
        TypeChoice::Camera => ViewType::Camera,
        TypeChoice::Top => ViewType::Top,
        TypeChoice::Side => ViewType::Side,
    };
    let w = cx.ui_mut().shell_mut().view_mut(&p.view_id)?;
    let before = w.ty;
    w.switch_type(ty);
    if before != ty {
        super::view::announce(cx, &p.view_id);
    }
    Ok(ViewTypeResult { view_id: p.view_id, ty })
}

//! The function editor's state (05 §11.1-§11.2; M6 C6.2a, design note 6 §4; ruling F-61): one editor per window, the
//! shell's state for the session (as the Timeline's view, M5), never the document's. `anim.functionEditor.open` puts a
//! node, a channel and a projection in it and shows the panel; it follows the selection (the node it was opened on until
//! the staging selection changes, then the selected node, else the current element; the channel kept where the node has
//! it, else the first the channel picker lists); `.get` answers it; `.syncFrame.set` and `.view.set` change its Sync flag
//! and its view. Each change is announced by the host-only `shell.functionEditor` (its `.get` answer, or `null` when
//! the editor shows nothing).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_model::Id;
use tt_model::document::Document;
use tt_registry::{CommandError, command};

use super::anim_common::{node, node_id, unsupported};
use super::timing::err;
use crate::app::AppContext;
use crate::cx::Cx;

/// The panel the editor lives in (01 §5.2).
pub(crate) const PANEL: &str = "functionEditor";

/// The motion path's channel, the one a projection applies to (05 §11.2, §11.4).
const PATH: &str = "position";

/// The bounds of a zoom (a magnification of the fitted view: 1 shows the whole curve).
const ZOOM: (f64, f64) = (0.01, 1000.0);

/// The side the editing panel docks to (05 §11.2 readout row).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PanelSide {
    /// Left of the plot.
    #[default]
    Left,
    /// Right of the plot.
    Right,
    /// Above the plot.
    Top,
    /// Below the plot.
    Bottom,
}

/// The editor's view (ruling F-61: what `anim.functionEditor.view.set` answers as `state` and `.get` as `view`). The
/// zooms magnify the fitted view (1: the whole curve fits the plot; `fit` sets both to 1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EditorView {
    grid: bool,
    zoom_x: f64,
    zoom_y: f64,
    show_panel: bool,
    show_toolbars: bool,
    panel_side: PanelSide,
}

impl Default for EditorView {
    fn default() -> Self {
        Self {
            grid: true,
            zoom_x: 1.0,
            zoom_y: 1.0,
            show_panel: true,
            show_toolbars: true,
            panel_side: PanelSide::Left,
        }
    }
}

/// The editor's stored state (the session's, cleared with the project).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EditorState {
    /// The node `open` named, and the staging selection then (the editor follows the selection once it changes).
    opened: Option<(Id, Vec<String>)>,
    channel: Option<String>,
    projection: Option<String>,
    selected_frames: Vec<f64>,
    sync: bool,
    view: EditorView,
}

/// What the editor shows: its node, channel and projection (`""` for a channel that is not the motion path).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shown {
    pub node: Id,
    pub channel: String,
    pub projection: String,
}

/// The node the editor shows when none was opened, or the selection changed since (05 §11.1): the first selected node
/// in the views (the staging selection), else in the Timeline, else the current element.
fn default_node(app: &AppContext, doc: &Document) -> Option<Id> {
    let exists = |id: &Id| doc.element(id).is_some();
    app.selection_of("staging")
        .iter()
        .chain(app.selection_of("timeline").iter())
        .filter_map(|k| Id::parse(k).ok())
        .find(|id| exists(id))
        .or_else(|| app.element.clone().filter(|id| exists(id)))
}

/// What the editor shows in the document `doc` with the application state `app` (05 §11.1: it follows the selection),
/// or `None` when no node with channels is selected or current.
pub(crate) fn shown(st: &EditorState, app: &AppContext, doc: &Document) -> Option<Shown> {
    let selection = app.selection_of("staging");
    let node = match &st.opened {
        Some((n, at)) if *at == selection && doc.element(n).is_some() => n.clone(),
        _ => default_node(app, doc)?,
    };
    let allowed = doc.element(&node)?.element_type().allowed_channels();
    let channel =
        st.channel.as_deref().filter(|c| allowed.contains(c)).or_else(|| allowed.first().copied())?.to_owned();
    let projection =
        if channel == PATH { st.projection.clone().unwrap_or_else(|| "x".to_owned()) } else { String::new() };
    Some(Shown { node, channel, projection })
}

/// The `.get` answer of a state (ruling F-61: `syncFrame` the Sync flag, `view` the view object).
fn answer(st: &EditorState, s: &Shown) -> EditorGet {
    EditorGet {
        node_id: s.node.as_str().to_owned(),
        channel: s.channel.clone(),
        projection: s.projection.clone(),
        selected_frames: st.selected_frames.clone(),
        sync_frame: st.sync,
        view: st.view,
    }
}

/// The host-only notice `shell.functionEditor`: the `.get` answer, or `null` when the editor shows nothing.
pub(crate) fn notice(s: &crate::session::Session) -> Value {
    let Some(p) = &s.project else { return Value::Null };
    let st = &s.timeline.function_editor;
    shown(st, &s.app, &p.doc).map_or(Value::Null, |sh| serde_json::to_value(answer(st, &sh)).unwrap_or(Value::Null))
}

fn nothing_shown() -> CommandError {
    err(
        "anim.notFound",
        "the function editor shows no node: nothing is selected or current, or the node has no channels",
        json!({ "what": "functionEditor" }),
    )
    .hint("select a node, or open the editor on one (anim.functionEditor.open)")
}

// ----- anim.functionEditor.open --------------------------------------------------------------------------------------

/// A motion path's coordinate (05 §11.2's projection selector).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Projection {
    /// East-west.
    X,
    /// Up-down.
    Y,
    /// Back-front.
    Z,
}

impl Projection {
    fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }
}

/// `anim.functionEditor.open` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct OpenParams {
    /// The node; default: the selected node (in the views, else in the Timeline), else the current element.
    #[serde(default)]
    node_id: Option<String>,
    /// A channel the channel picker lists for the node (`anim.function.list`).
    channel: String,
    /// The motion path's coordinate (default: the one set before, else `x`); only for the motion path (`position`).
    #[serde(default)]
    projection: Option<Projection>,
}

/// `anim.functionEditor.open` result.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenResult {
    /// The editor: the window's function editor panel.
    editor_id: String,
}

/// The node and channel `open` puts in the editor, with its projection (the precheck and the handler share it, O-24).
fn opened(cx: &Cx, p: &OpenParams) -> Result<(Id, Option<String>), CommandError> {
    let doc = cx.document()?;
    let id = match &p.node_id {
        Some(r) => node_id(cx, r)?,
        None => default_node(cx.app(), doc).ok_or_else(nothing_shown)?,
    };
    let e = node(doc, &id)?;
    if !e.element_type().allowed_channels().contains(&p.channel.as_str()) {
        return Err(unsupported(&p.channel, e, "not a channel the function editor lists for this node"));
    }
    let projection = match (p.channel == PATH, p.projection) {
        // Not given: the one set before stays (`x` when none was).
        (true, q) => q.map(|q| q.as_str().to_owned()),
        (false, None) => None,
        (false, Some(_)) => {
            return Err(err(
                "arg.invalid",
                "a projection applies to the motion path (`position`) only",
                json!({ "pointer": "/projection", "channel": p.channel }),
            ));
        }
    };
    Ok((id, projection))
}

/// `anim.functionEditor.open`'s precheck: the handler's resolution (O-24).
pub(crate) fn precheck_open(cx: &Cx, v: &Value) -> Result<(), CommandError> {
    let Ok(p) = serde_json::from_value::<OpenParams>(v.clone()) else { return Ok(()) };
    opened(cx, &p).map(|_| ())
}

#[command(
    id = "anim.functionEditor.open",
    precheck = precheck_open,
    kind = ui,
    label = "Open the function editor on a node/channel/projection",
    scopes = [ui],
    needs_project,
    example(title = "Edit Bob's rotation", params = r#"{"nodeId": "scene:\"Intro\"/element:\"Bob\"", "channel": "rotation"}"#),
    gui = "Window menu: Function Editor; Properties: Velocity… and the animatable fields' editor controls (05 §11.1; window M6 C6.2b)",
)]
pub(crate) fn anim_function_editor_open(cx: &mut Cx, p: OpenParams) -> Result<OpenResult, CommandError> {
    let (id, projection) = opened(cx, &p)?;
    let selection = cx.app().selection_of("staging");
    let st = &mut cx.session_mut().timeline.function_editor;
    st.opened = Some((id, selection));
    st.channel = Some(p.channel.clone());
    if projection.is_some() {
        st.projection = projection;
    }
    st.selected_frames.clear();
    cx.ui_mut().set_panel(PANEL, Some(true), None, false, None)?;
    Ok(OpenResult { editor_id: PANEL.to_owned() })
}

// ----- anim.functionEditor.get ----------------------------------------------------------------------------------------

/// `anim.functionEditor.get` parameters (none).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GetParams {}

/// `anim.functionEditor.get` result (ruling F-61).
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EditorGet {
    /// The node shown.
    node_id: String,
    /// The channel shown.
    channel: String,
    /// The motion path's coordinate (`x`, `y`, `z`), `""` for another channel.
    projection: String,
    /// The selected key frames.
    selected_frames: Vec<f64>,
    /// Sync current frame (05 §11.2): what `anim.functionEditor.syncFrame.set` sets.
    sync_frame: bool,
    /// The view: what `anim.functionEditor.view.set` answers as `state`.
    view: EditorView,
}

/// `anim.functionEditor.get`'s precheck: the handler's (O-24).
pub(crate) fn precheck_get(cx: &Cx, _: &Value) -> Result<(), CommandError> {
    shown(&cx.session().timeline.function_editor, cx.app(), cx.document()?).map(|_| ()).ok_or_else(nothing_shown)
}

#[command(
    id = "anim.functionEditor.get",
    precheck = precheck_get,
    kind = query,
    label = "Function-editor state",
    scopes = [read],
    needs_project,
    example(title = "The function editor's state", params = r#"{}"#),
    gui = "Function editor: the panel reads it on each `shell.functionEditor` (05 §11; window M6 C6.2b)",
)]
pub(crate) fn anim_function_editor_get(cx: &mut Cx, _: GetParams) -> Result<EditorGet, CommandError> {
    let st = &cx.session().timeline.function_editor;
    let sh = shown(st, cx.app(), cx.document()?).ok_or_else(nothing_shown)?;
    Ok(answer(st, &sh))
}

// ----- anim.functionEditor.syncFrame.set ------------------------------------------------------------------------------

/// `anim.functionEditor.syncFrame.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SyncParams {
    /// Keep the editor's selected frame and the scene's current frame synchronised.
    enabled: bool,
}

/// `{enabled}`.
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct SyncResult {
    enabled: bool,
}

#[command(
    id = "anim.functionEditor.syncFrame.set",
    kind = ui,
    label = "Sync the editor's selected frame with the current frame",
    scopes = [ui],
    needs_project,
    example(title = "Sync the editor with the current frame", params = r#"{"enabled": true}"#),
    gui = "Function editor: Sync current frame (05 §11.2; window M6 C6.2b)",
)]
pub(crate) fn anim_function_editor_sync_frame_set(cx: &mut Cx, p: SyncParams) -> Result<SyncResult, CommandError> {
    cx.session_mut().timeline.function_editor.sync = p.enabled;
    Ok(SyncResult { enabled: p.enabled })
}

// ----- anim.functionEditor.view.set -----------------------------------------------------------------------------------

/// `anim.functionEditor.view.set` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ViewParams {
    /// Fit the curve to the plot (both zooms back to 1).
    #[serde(default)]
    fit: Option<bool>,
    /// The grid.
    #[serde(default)]
    grid: Option<bool>,
    /// Horizontal magnification of the fitted view (0.01-1000).
    #[serde(default)]
    zoom_x: Option<f64>,
    /// Vertical magnification of the fitted view (0.01-1000).
    #[serde(default)]
    zoom_y: Option<f64>,
    /// The editing panel shown.
    #[serde(default)]
    show_panel: Option<bool>,
    /// The tool bars shown.
    #[serde(default)]
    show_toolbars: Option<bool>,
    /// The side the editing panel docks to.
    #[serde(default)]
    panel_side: Option<PanelSide>,
}

/// `anim.functionEditor.view.set` result (ruling F-61).
#[derive(Debug, Serialize, JsonSchema)]
pub(crate) struct ViewResult {
    /// The view after the change.
    state: EditorView,
}

fn zoom(pointer: &str, v: Option<f64>) -> Result<Option<f64>, CommandError> {
    match v {
        Some(z) if !(z.is_finite() && (ZOOM.0..=ZOOM.1).contains(&z)) => Err(err(
            "arg.invalid",
            format!("zoom {z} is outside {}-{}", ZOOM.0, ZOOM.1),
            json!({ "pointer": pointer, "allowed": { "minimum": ZOOM.0, "maximum": ZOOM.1 } }),
        )),
        z => Ok(z),
    }
}

#[command(
    id = "anim.functionEditor.view.set",
    kind = ui,
    label = "Function-editor view: fit, grid, zooms, panel and toolbar visibility, panel side",
    scopes = [ui],
    needs_project,
    example(title = "Fit the curve and show the grid", params = r#"{"fit": true, "grid": true}"#),
    gui = "Function editor: tools (fit, grid, zoom), the editing panel's and tool bars' visibility and side (05 §11.2; window M6 C6.2b)",
)]
pub(crate) fn anim_function_editor_view_set(cx: &mut Cx, p: ViewParams) -> Result<ViewResult, CommandError> {
    let (zx, zy) = (zoom("/zoomX", p.zoom_x)?, zoom("/zoomY", p.zoom_y)?);
    let v = &mut cx.session_mut().timeline.function_editor.view;
    if p.fit == Some(true) {
        (v.zoom_x, v.zoom_y) = (1.0, 1.0);
    }
    if let Some(z) = zx {
        v.zoom_x = z;
    }
    if let Some(z) = zy {
        v.zoom_y = z;
    }
    if let Some(g) = p.grid {
        v.grid = g;
    }
    if let Some(b) = p.show_panel {
        v.show_panel = b;
    }
    if let Some(b) = p.show_toolbars {
        v.show_toolbars = b;
    }
    if let Some(s) = p.panel_side {
        v.panel_side = s;
    }
    Ok(ViewResult { state: *v })
}

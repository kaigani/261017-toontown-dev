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
    /// The frame Sync chose where no key is (05 line 835: "keeps the editor's selected frame and the scene's current
    /// frame synchronised"), kept while no key is selected. It is the only frame stored: with keys selected, the selected
    /// frames are derived from them on every read (ruling F-108 item 1, [`selected_frames`]).
    free_frame: Option<f64>,
    sync: bool,
    view: EditorView,
    /// The node and channel the selected frames were last derived for (F-106 items 3, 4: a change of what the editor
    /// shows derives them again from the selected keys).
    followed: Option<(Id, String)>,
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
    // Settling reads this before and after every command: the selections are borrowed, never copied, and a Timeline
    // selection of cells (100,000 references) is skipped by its prefix, never parsed (c31_r1_selection_budget).
    app.selection_list("staging")
        .iter()
        .chain(app.selection_list("timeline").iter())
        .filter(|k| !k.starts_with(crate::app::CELL_REF_PREFIX))
        .filter_map(|k| Id::parse(k).ok())
        .find(|id| exists(id))
        .or_else(|| app.element.clone().filter(|id| exists(id)))
}

/// What the editor shows in the document `doc` with the application state `app` (05 §11.1: it follows the selection),
/// or `None` when no node with channels is selected or current.
pub(crate) fn shown(st: &EditorState, app: &AppContext, doc: &Document) -> Option<Shown> {
    let selection = app.selection_list("staging");
    let node = match &st.opened {
        Some((n, at)) if at.as_slice() == selection && doc.element(n).is_some() => n.clone(),
        _ => default_node(app, doc)?,
    };
    // The listed channels (05 line 829; F-106 item 1: a camera's FOV only while dynamic): a channel no longer listed
    // gives way to the first listed, which the header then names.
    let allowed = super::anim_function::listed_channels(doc, doc.element(&node)?);
    let channel =
        st.channel.as_deref().filter(|c| allowed.contains(c)).or_else(|| allowed.first().copied())?.to_owned();
    let projection =
        if channel == PATH { st.projection.clone().unwrap_or_else(|| "x".to_owned()) } else { String::new() };
    Some(Shown { node, channel, projection })
}

/// The editor's selected frames (design note 10 §3; ruling F-108 item 1): the frames of the selected keys and keyframes
/// on the shown channel, derived from the selection on every read, so no command that moves a key in time (a typed
/// Frame, the timing drag, the motion point page, the Timeline, undo, redo, an agent) can leave them behind: a key keeps
/// its object id when it moves. With no key of the shown channel selected, the frame Sync chose there, if any.
pub(crate) fn selected_frames(st: &EditorState, app: &AppContext, doc: &Document) -> Vec<f64> {
    let context = super::common::EditContext::FunctionEditor.as_str();
    let keys = app.selections.get(context).map(|v| v.as_slice()).unwrap_or_default();
    let frames = if keys.is_empty() { Vec::new() } else { selected_key_frames(st, app, doc, keys) };
    if frames.is_empty() { st.free_frame.into_iter().collect() } else { frames }
}

/// The `.get` answer of a state (ruling F-61: `syncFrame` the Sync flag, `view` the view object).
fn answer(st: &EditorState, s: &Shown, app: &AppContext, doc: &Document) -> EditorGet {
    EditorGet {
        node_id: s.node.as_str().to_owned(),
        channel: s.channel.clone(),
        projection: s.projection.clone(),
        selected_frames: selected_frames(st, app, doc),
        sync_frame: st.sync,
        view: st.view,
    }
}

/// The host-only notice `shell.functionEditor`: the `.get` answer, or `null` when the editor shows nothing.
pub(crate) fn notice(s: &crate::session::Session) -> Value {
    let Some(p) = &s.project else { return Value::Null };
    let st = &s.timeline.function_editor;
    shown(st, &s.app, &p.doc)
        .map_or(Value::Null, |sh| serde_json::to_value(answer(st, &sh, &s.app, &p.doc)).unwrap_or(Value::Null))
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
    if !super::anim_function::listed_channels(doc, e).contains(&p.channel.as_str()) {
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
    st.free_frame = None;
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
    Ok(answer(st, &sh, cx.app(), cx.document()?))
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
    // 05 line 835 (F-67 item 2): turned on, the editor's selected frame becomes the scene's current frame; the scene's
    // frame is the one state (plan §11: the editor holds no frame of its own while synchronised).
    let frame = f64::from(cx.app().frame);
    let turned_on = p.enabled && !cx.session().timeline.function_editor.sync;
    cx.session_mut().timeline.function_editor.sync = p.enabled;
    // One state (F-106 item 3): the selected key follows the selected frame Sync set; where no key is, the frame is kept.
    if turned_on {
        let doc = cx.document()?.clone();
        let ids = keys_at(&cx.session().timeline.function_editor, cx.app(), &doc, frame);
        cx.session_mut().timeline.function_editor.free_frame = ids.is_empty().then_some(frame);
        put_editor_selection(cx.app_mut(), ids);
    }
    Ok(SyncResult { enabled: p.enabled })
}

/// The keys (and motion keyframes) of the shown channel at a scene frame, as the selection names them (the plot's ids).
fn keys_at(st: &EditorState, app: &AppContext, doc: &Document, frame: f64) -> Vec<String> {
    let Some(sh) = shown(st, app, doc) else { return Vec::new() };
    key_ids(doc, &sh.node, &sh.channel).remove(&frame_key(frame)).into_iter().collect()
}

/// The `functionEditor` context's selection set to `ids` without changing which context is the reported one (the
/// reported selection follows when it is this context).
fn put_editor_selection(app: &mut AppContext, ids: Vec<String>) {
    let context = super::common::EditContext::FunctionEditor.as_str();
    // Written only when it changes (Sync during playback: a selection change only where a key is passed).
    if app.selections.get(context).is_some_and(|now| **now == ids)
        || (ids.is_empty() && !app.selections.contains_key(context))
    {
        return;
    }
    let ids: crate::app::Ids = std::sync::Arc::new(ids);
    if app.selection.context == context {
        app.selection.ids = ids.clone();
    }
    app.selections.insert(context.to_owned(), ids);
}

/// The scene frames of the keys and keyframes of the shown channel among the `functionEditor` context's selection, in
/// ascending order (the editor's selection: `edit.selection.set {context: "functionEditor"}`, `anim.path.point.select`,
/// the plot's selection in the window).
fn selected_key_frames(st: &EditorState, app: &AppContext, doc: &Document, keys: &[String]) -> Vec<f64> {
    let Some(sh) = shown(st, app, doc) else { return Vec::new() };
    let Some(channel) = doc.element(&sh.node).and_then(|e| {
        e.channels().as_ref().and_then(|c| c.get(sh.channel.as_str())).map(|c| c.id().as_str().to_owned())
    }) else {
        return Vec::new();
    };
    let Ok(data) =
        super::anim_common::data_of(doc, &sh.node, &mut super::timing::Budget::new("the editor's selection"))
    else {
        return Vec::new();
    };
    let mut frames: Vec<f64> = keys
        .iter()
        .filter(|k| doc.locate(k).is_some_and(|l| l.parent.as_deref() == Some(channel.as_str())))
        .filter_map(|k| doc.object_raw_json(k).ok().and_then(|(_, v)| super::anim_common::frame_of(&v)))
        .map(|f| data.bar.scene(f64::from(f)))
        .collect();
    frames.sort_by(f64::total_cmp);
    frames.dedup();
    frames
}

/// Settling's part for the editor (05 line 835 "keeps the editor's selected frame and the scene's current frame
/// synchronised"; F-67 item 2), before the state is observed: a change of the `functionEditor` context's selection sets
/// the selected frames to its keys' frames in the shown channel and, with Sync on, moves the current frame to the first;
/// otherwise, with Sync on, a change of the current frame becomes the selected frame.
pub(crate) fn follow(s: &mut crate::session::Session, frame_before: u32, selection_before: Option<&crate::app::Ids>) {
    let Some(doc) = s.project.as_ref().map(|p| p.doc.clone()) else { return };
    let context = super::common::EditContext::FunctionEditor.as_str();
    let now = s.app.selections.get(context).cloned();
    let empty = |x: Option<&crate::app::Ids>| x.is_none_or(|v| v.is_empty());
    let selection_changed = match (selection_before, now.as_ref()) {
        (Some(a), Some(b)) => !std::sync::Arc::ptr_eq(a, b) && a != b,
        (a, b) => !(empty(a) && empty(b)),
    };
    let sync = s.timeline.function_editor.sync;
    // What the editor shows: a change of it drops the frame Sync chose on the old channel (the selected frames of the
    // new one are derived from the selected keys on every read, F-106 item 4).
    let shown_now = shown(&s.timeline.function_editor, &s.app, &doc).map(|sh| (sh.node, sh.channel));
    let shown_changed = shown_now != s.timeline.function_editor.followed;
    s.timeline.function_editor.followed = shown_now;
    if shown_changed {
        s.timeline.function_editor.free_frame = None;
    }
    if selection_changed {
        let keys: Vec<String> = now.as_ref().map(|v| v.as_ref().clone()).unwrap_or_default();
        let frames = selected_key_frames(&s.timeline.function_editor, &s.app, &doc, &keys);
        // A selection change ends the frame Sync chose where no key was.
        s.timeline.function_editor.free_frame = None;
        if sync
            && let Some(first) = frames.first().copied()
            && first >= 1.0
            && first.round() as u32 != s.app.frame
        {
            let mut next = s.app.clone();
            next.frame = first.round() as u32;
            next.drawing = None;
            next.repair(&doc);
            s.app = next;
        }
    } else if sync && s.app.frame != frame_before {
        let frame = f64::from(s.app.frame);
        // One state (F-106 item 3; design note 10 §3): Sync moved the selected frame, so the selected key follows it:
        // the key at that frame on the shown channel, or none (the frame then kept as the free frame). A later click on
        // the old key is then a selection change.
        let ids = keys_at(&s.timeline.function_editor, &s.app, &doc, frame);
        s.timeline.function_editor.free_frame = ids.is_empty().then_some(frame);
        put_editor_selection(&mut s.app, ids);
    }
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

// ----- the plot answer (F-33; design note 6 §5) -----------------------------------------------------------------------

/// What a key or handle drag would change, for the plot's preview: `anim.function.key.set`'s parameters but the node
/// and channel (the plot's). The plot answers as if it were committed (a dry run): the committed curve equals the last
/// preview (F-33).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PlotPreview {
    frame: f64,
    /// A path projection's control point (its object id): the preview is that point moved along the projected axis to
    /// `value` (05 lines 858-859: "only their value is editable"; ruling F-99 items 3 and 7), `anim.path.point.set` as
    /// a dry run, in place of a key's edit.
    #[serde(default)]
    point_id: Option<String>,
    #[serde(default)]
    new_frame: Option<f64>,
    #[serde(default)]
    value: Option<f64>,
    #[serde(default)]
    left: Option<Value>,
    #[serde(default)]
    right: Option<Value>,
}

/// The plot's request: the plot size in pixels, and optionally another node, channel, projection or frame range than
/// the editor's, and a preview.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PlotRequest {
    #[serde(default)]
    node_id: Option<String>,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    projection: Option<String>,
    #[serde(default)]
    frames: Option<[f64; 2]>,
    /// The value range shown, `[lo, hi]` (the window's pan, ruling F-99 item 7); absent: the fitted range.
    #[serde(default)]
    values: Option<[f64; 2]>,
    width: f64,
    height: f64,
    #[serde(default)]
    pub preview: Option<PlotPreview>,
}

/// The largest plot side, pixels.
const MAX_PLOT_PX: f64 = 10_000.0;

/// The nearest (on a log scale) of 1, 2, 5 times a power of ten to `raw`: a ruler step.
fn nice_step(raw: f64) -> f64 {
    if !(raw.is_finite() && raw > 0.0) {
        return 1.0;
    }
    let p = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * p)
        .min_by(|a, b| (a.ln() - raw.ln()).abs().total_cmp(&(b.ln() - raw.ln()).abs()))
        .unwrap_or(p)
}

/// A number as the Properties fields show it: at most six decimals, no float noise.
fn tidy_text(v: f64) -> String {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { "0".to_owned() } else { format!("{r}") }
}

/// A value's ruler label in the units the staging preferences choose (05 §11.2; 05 §1.2: 1 field = 1 inch = 2.54 cm;
/// a distance shows its direction letter in place of the minus sign when suffixes are shown, as the Properties fields).
fn value_label(cx: &Cx, channel: &str, projection: &str, v: f64) -> String {
    let pref = |k: &str| cx.pref(k);
    let suffix = pref("staging.units.showSuffix").and_then(|x| x.as_bool()).unwrap_or(true);
    let axis = match (channel, projection) {
        (PATH, "x") | ("pivot.x", _) => Some(("E", "W")),
        (PATH, "y") | ("pivot.y", _) => Some(("N", "S")),
        (PATH, "z") => Some(("F", "B")),
        _ => None,
    };
    if let Some((pos, neg)) = axis {
        let factor = if pref("staging.units.coordinate").as_ref().and_then(Value::as_str) == Some("centimetres") {
            2.54
        } else {
            1.0
        };
        let d = v * factor;
        return if !suffix || d == 0.0 {
            tidy_text(d)
        } else {
            format!("{} {}", tidy_text(d.abs()), if d < 0.0 { neg } else { pos })
        };
    }
    if matches!(channel, "rotation" | "skew" | "fov") {
        return if pref("staging.units.angle").as_ref().and_then(Value::as_str) == Some("radians") {
            format!("{} rad", tidy_text(v.to_radians()))
        } else {
            format!("{}°", tidy_text(v))
        };
    }
    tidy_text(v)
}

fn internal(e: impl std::fmt::Display) -> CommandError {
    CommandError::internal(e.to_string())
}

/// The function editor's plot (F-33: the kernel samples the curve, the window draws it): the curve sampled once a pixel
/// column through the channel's evaluation (`anim.function.sample`'s), the key points (`anim.function.get`'s) with their
/// handles for a spline, the motion path's control points on a path projection (`anim.path.get`'s), the current frame
/// and the rulers, all in plot pixels (y down). The frame range is the request's, else the keys' extent with a margin
/// magnified by the view's horizontal zoom; the value range the curve's and the keys' with a margin, magnified by the
/// vertical zoom.
///
/// # Errors
/// `arg.invalid` for a plot size outside 1-10,000 pixels or a range not in order; `anim.notFound` when the editor shows
/// nothing; the reused reads' refusals.
/// Each key's object id (`<channelId>/<keyId>`, 10 ID-03) by its scene frame (ruling F-80): the plot's click selects
/// these in the `functionEditor` context (`follow` reads them back as the selected frames). A path projection's keys are
/// the `position` channel's motion keyframes (its points with a frame).
fn key_ids(doc: &Document, node: &Id, channel: &str) -> std::collections::HashMap<i64, String> {
    let mut out = std::collections::HashMap::new();
    let Some(c) = doc.element(node).and_then(|e| e.channels().as_ref().and_then(|cs| cs.get(channel)).cloned()) else {
        return out;
    };
    let Ok(data) = super::anim_common::data_of(doc, node, &mut super::timing::Budget::new("the plot's keys")) else {
        return out;
    };
    let cid = c.id().as_str().to_owned();
    let mut add = |frame: u32, id: &str| {
        out.insert(frame_key(data.bar.scene(f64::from(frame))), format!("{cid}/{id}"));
    };
    for k in c.keys().iter().flatten() {
        add(*k.frame(), k.id().as_str());
    }
    for q in c.points().iter().flatten() {
        if let Some(f) = q.frame() {
            add(*f, q.id().as_str());
        }
    }
    out
}

/// A scene frame as a lookup key (to 1e-6 frame: the same evaluation gives the same frame).
fn frame_key(f: f64) -> i64 {
    (f * 1e6).round() as i64
}

pub(crate) fn plot(cx: &Cx, r: &PlotRequest) -> Result<Value, CommandError> {
    let bad = |pointer: &str, m: &str| err("arg.invalid", m.to_owned(), json!({ "pointer": pointer }));
    for (k, v) in [("/width", r.width), ("/height", r.height)] {
        if !(v.is_finite() && (1.0..=MAX_PLOT_PX).contains(&v)) {
            return Err(bad(k, "the plot side must be 1-10,000 pixels"));
        }
    }
    let (node, channel, projection) = match (&r.node_id, &r.channel) {
        (Some(n), Some(c)) => {
            let projection = match (c.as_str(), &r.projection) {
                (PATH, Some(q)) if matches!(q.as_str(), "x" | "y" | "z") => q.clone(),
                (PATH, None) => "x".to_owned(),
                (PATH, Some(_)) => return Err(bad("/projection", "a projection is x, y or z")),
                _ => String::new(),
            };
            (node_id(cx, n)?, c.clone(), projection)
        }
        (None, None) => {
            let st = cx.session().timeline.function_editor.clone();
            let sh = shown(&st, cx.app(), cx.document()?).ok_or_else(nothing_shown)?;
            (sh.node, sh.channel, sh.projection)
        }
        _ => return Err(bad("", "give both nodeId and channel, or neither (the editor's)")),
    };
    let function = if channel == PATH { format!("position.{projection}") } else { channel.clone() };
    let nid = node.as_str().to_owned();
    let got = serde_json::to_value(super::anim_function::function_get_of(
        cx,
        serde_json::from_value(json!({ "nodeId": nid, "channel": function })).map_err(internal)?,
    )?)
    .map_err(internal)?;
    // 05 line 836 (F-67 item 3): a path projection plots the effective position, the static offset plus the animated
    // value: the curve, the keys and the control points carry the offset.
    let off = projection_offset(cx, &node, &channel, &projection)?;
    let mut keys = got["keys"].as_array().cloned().unwrap_or_default();
    for k in &mut keys {
        if let Some(v) = k["value"].as_f64() {
            k["value"] = json!(v + off);
        }
    }
    let spline = got["curveType"] == "spline";
    let view = cx.session().timeline.function_editor.view;
    let key_frames: Vec<f64> = keys.iter().filter_map(|k| k["frame"].as_f64()).collect();
    let (from, to) = match r.frames {
        Some([a, b]) if a.is_finite() && b.is_finite() && b > a => (a, b),
        Some(_) => return Err(bad("/frames", "the frame range is [from, to] with from before to")),
        None => {
            let (a, b) = match (key_frames.first(), key_frames.last()) {
                (Some(a), Some(b)) if b > a => (*a, *b),
                (Some(a), _) => (*a - 12.0, *a + 12.0),
                _ => (1.0, 48.0),
            };
            let pad = (b - a) * 0.05;
            let (mid, half) = ((a + b) / 2.0, ((b - a) / 2.0 + pad) / view.zoom_x);
            (mid - half, mid + half)
        }
    };
    let columns = r.width.round().max(1.0);
    let step = (to - from) / columns;
    // The columns the channel is evaluated at (1-100,000, the evaluation's range); the others are gaps.
    // The first column at or after frame 1, within 1e-9 of a column counted as that column (C62A-R1-02).
    let first = ((1.0 - from) / step - 1e-9).ceil().max(0.0);
    let count = columns as usize + 1;
    let mut values: Vec<Option<f64>> = vec![None; count];
    let a = from + first * step;
    let b = to.min(tt_anim::exposure::MAX_FRAMES as f64);
    if b >= a {
        let start = a;
        let sampled = serde_json::to_value(super::anim_eval::function_sample_of(
            cx,
            serde_json::from_value(json!({ "nodeId": nid, "channel": function, "from": start, "to": b, "step": step }))
                .map_err(internal)?,
        )?)
        .map_err(internal)?;
        for s in sampled["samples"].as_array().into_iter().flatten() {
            let (Some(f), Some(v)) = (s["frame"].as_f64(), s["value"].as_f64()) else { continue };
            let i = ((f - from) / step).round();
            if (0.0..count as f64).contains(&i) {
                values[i as usize] = Some(v + off);
            }
        }
    }
    let handle_tip = |k: &Value, side: &str| -> Option<(f64, f64)> {
        Some((k["frame"].as_f64()? + k[side]["dt"].as_f64()?, k["value"].as_f64()? + k[side]["dv"].as_f64()?))
    };
    let mut seen: Vec<f64> = values.iter().flatten().copied().collect();
    seen.extend(keys.iter().filter_map(|k| k["value"].as_f64()));
    if spline {
        seen.extend(keys.iter().flat_map(|k| [handle_tip(k, "left"), handle_tip(k, "right")]).flatten().map(|t| t.1));
    }
    let (mut lo, mut hi) = seen.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(*v), h.max(*v)));
    if !(lo.is_finite() && hi.is_finite()) {
        (lo, hi) = (-1.0, 1.0);
    }
    if hi - lo < 1e-9 {
        (lo, hi) = (lo - 1.0, hi + 1.0);
    }
    let (mid, half) = ((lo + hi) / 2.0, (hi - lo) * 0.55 / view.zoom_y);
    let (lo, hi) = match r.values {
        Some([a, b]) if a.is_finite() && b.is_finite() && b > a => (a, b),
        Some(_) => return Err(bad("/values", "the value range is [lo, hi] with lo below hi")),
        None => (mid - half, mid + half),
    };
    let x_of = |f: f64| (f - from) / (to - from) * r.width;
    let y_of = |v: f64| r.height - (v - lo) / (hi - lo) * r.height;
    let px = |f: f64, v: f64| json!([tidy_px(x_of(f)), tidy_px(y_of(v))]);
    let curve: Vec<Value> = values.iter().map(|v| v.map_or(Value::Null, |v| json!(tidy_px(y_of(v))))).collect();
    let ids = key_ids(cx.document()?, &node, if channel == PATH { PATH } else { function.as_str() });
    // The handle offsets the values panel shows: the editor's selected keys' only, when this plot is the editor's node
    // (a 1,000-key spline channel's offsets were about a fifth of the answer; the F-85 bound, measured in the fix round).
    let editor = &cx.session().timeline.function_editor;
    let shown_node = shown(editor, cx.app(), cx.document()?).map(|sh| sh.node);
    let selected_now =
        if shown_node.as_ref() == Some(&node) { selected_frames(editor, cx.app(), cx.document()?) } else { Vec::new() };
    let selected: &[f64] = &selected_now;
    let key_points: Vec<Value> = keys
        .iter()
        .filter_map(|k| {
            let (f, v) = (k["frame"].as_f64()?, k["value"].as_f64()?);
            let mut o = json!({ "frame": f, "value": v, "at": px(f, v), "constant": k["constantSegment"] });
            if let Some(id) = ids.get(&frame_key(f)) {
                o["id"] = json!(id);
            }
            if spline {
                if let Some((hf, hv)) = handle_tip(k, "left") {
                    o["left"] = px(hf, hv);
                }
                if let Some((hf, hv)) = handle_tip(k, "right") {
                    o["right"] = px(hf, hv);
                }
                // Ruling F-99 item 7 (05 lines 769-770, 834): the handles' own offsets `{dt, dv}` (frames, the channel's
                // value units), from which the values panel shows the selected key's handle angle and length.
                if selected.iter().any(|s| (s - f).abs() < 1e-6) {
                    for side in ["left", "right"] {
                        if k[side].is_object() {
                            o[format!("{side}Offset")] = k[side].clone();
                        }
                    }
                }
            }
            Some(o)
        })
        .collect();
    let mut control_points = Vec::new();
    if channel == PATH {
        let axis = match projection.as_str() {
            "x" => 0,
            "y" => 1,
            _ => 2,
        };
        let path = super::anim_path::path_result(cx.document()?, &node)?;
        // Ruling F-99 items 3 and 7: whether each control point is selected (the function editor's selection), in the
        // same answer as the plot, so the values panel edits the point the plot shows selected.
        let chosen = super::edit::selection_in(cx, super::common::EditContext::FunctionEditor);
        for q in path.points.iter().filter(|q| q.kind == "control") {
            let v = [q.x, q.y, q.z][axis] + off;
            let selected = chosen.iter().any(|r| r == &q.id || r.ends_with(&format!("/{}", q.id)));
            control_points
                .push(json!({ "id": q.id, "frame": q.frame, "value": v, "at": px(q.frame, v), "selected": selected }));
        }
    }
    let now = f64::from(cx.app().frame);
    let frame_step = nice_step((to - from) / (r.width / 80.0).max(1.0)).max(1.0);
    let frame_ticks: Vec<Value> = {
        let mut out = Vec::new();
        let mut f = (from / frame_step).ceil() * frame_step;
        while f <= to && out.len() < 200 {
            out.push(json!({ "frame": f, "x": tidy_px(x_of(f)), "label": tidy_text(f) }));
            f += frame_step;
        }
        out
    };
    let value_step = nice_step((hi - lo) / (r.height / 40.0).max(1.0));
    let value_ticks: Vec<Value> = {
        let mut out = Vec::new();
        let mut v = (lo / value_step).ceil() * value_step;
        while v <= hi && out.len() < 200 {
            out.push(
                json!({ "value": tidy_px(v), "y": tidy_px(y_of(v)), "label": value_label(cx, &channel, &projection, v) }),
            );
            v += value_step;
        }
        out
    };
    let param =
        cx.document()?.element(&node).and_then(|e| super::fx_params::animated_param(*e.element_type(), &channel));
    let whole = param.is_some_and(super::fx_params::Param::whole);
    Ok(json!({
        "nodeId": nid,
        "channel": channel,
        "projection": projection,
        // Ruling F-99 item 4 (05 line 836): the static offset this answer's values carry (0 but for a path projection),
        // so the window subtracts the offset of the plot it shows, from the same answer (one answer, one state).
        "staticOffset": off,
        // Ruling G-35 item 8: whether the keys are whole numbers (06 §3.2), for a drag that rounds.
        "whole": whole,
        "frames": [tidy_px(from), tidy_px(to)],
        "values": [tidy_px(lo), tidy_px(hi)],
        "width": r.width,
        "height": r.height,
        "columns": columns,
        "curve": curve,
        "keys": key_points,
        "controlPoints": control_points,
        "currentFrame": { "frame": now, "x": tidy_px(x_of(now)) },
        "rulers": { "frames": frame_ticks, "values": value_ticks },
    }))
}

/// The static offset's coordinate a path projection's plot adds to the animated value (05 line 836); 0 for another
/// channel or a node without static values.
fn projection_offset(cx: &Cx, node: &Id, channel: &str, projection: &str) -> Result<f64, CommandError> {
    // The pivot path's projections (ruling F-104 item 1; 05 lines 829, 831): the animated pivot adds to the static
    // pivot (05 §2.3), so its plot is the effective pivot too: the element's rotation pivot when it rotates about it,
    // else its scale pivot; a peg's or skeleton's pivot; a camera has none.
    let pivot_axis = match channel {
        "pivot.x" => Some(0),
        "pivot.y" => Some(1),
        _ => None,
    };
    if channel != PATH && pivot_axis.is_none() {
        return Ok(0.0);
    }
    let data = super::anim_common::data_of(cx.document()?, node, &mut super::timing::Budget::new("the function plot"))?;
    let Some(s) = data.statics else { return Ok(0.0) };
    if let Some(axis) = pivot_axis {
        let pivot = match s.pivots {
            tt_model::entities::element::PivotSet::Camera => [0.0, 0.0],
            tt_model::entities::element::PivotSet::Element => {
                if s.rotate_about_pivot {
                    s.rotation_pivot
                } else {
                    s.scale_pivot
                }
            }
            _ => s.pivot,
        };
        return Ok(pivot[axis]);
    }
    let axis = match projection {
        "x" => 0,
        "y" => 1,
        _ => 2,
    };
    Ok(s.position[axis])
}

/// A plot coordinate to 1/1000 pixel (stable answers).
fn tidy_px(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// The parameters of the `anim.function.key.set` a plot preview stands for, on the plot's node and channel.
///
/// # Errors
/// As [`plot`]'s choice of node and channel.
pub(crate) fn preview_command(cx: &Cx, r: &PlotRequest) -> Result<Option<(&'static str, Value)>, CommandError> {
    let Some(p) = &r.preview else { return Ok(None) };
    let (node, channel, projection) = match (&r.node_id, &r.channel) {
        (Some(n), Some(c)) => (node_id(cx, n)?, c.clone(), r.projection.clone().unwrap_or_else(|| "x".to_owned())),
        _ => {
            let st = cx.session().timeline.function_editor.clone();
            let sh = shown(&st, cx.app(), cx.document()?).ok_or_else(nothing_shown)?;
            (sh.node, sh.channel, sh.projection)
        }
    };
    // The plot shows the effective position of a path projection: an edit writes the animated value that gives the
    // dragged effective value (05 line 836: edits subtract the static offset).
    let off = projection_offset(cx, &node, &channel, &projection)?;
    if let Some(point) = &p.point_id {
        if channel != PATH {
            return Err(err(
                "arg.invalid",
                "a control point is previewed on a path projection".to_owned(),
                json!({ "pointer": "/preview/pointId" }),
            ));
        }
        let v = p.value.ok_or_else(|| {
            err(
                "arg.invalid",
                "a control point's preview names its value".to_owned(),
                json!({ "pointer": "/preview/value" }),
            )
        })?;
        let axis = if matches!(projection.as_str(), "x" | "y" | "z") { projection.clone() } else { "x".to_owned() };
        let mut params = json!({ "pointIds": [point] });
        params[axis] = json!(v - off);
        return Ok(Some(("anim.path.point.set", params)));
    }
    let function = if channel == PATH { format!("position.{projection}") } else { channel };
    let mut params = json!({ "nodeId": node.as_str(), "channel": function, "frame": p.frame });
    if let Some(v) = p.new_frame {
        params["newFrame"] = json!(v);
    }
    if let Some(v) = p.value {
        params["value"] = json!(v - off);
    }
    if let Some(v) = &p.left {
        params["left"] = v.clone();
    }
    if let Some(v) = &p.right {
        params["right"] = v.clone();
    }
    Ok(Some(("anim.function.key.set", params)))
}

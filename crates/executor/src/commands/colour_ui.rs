//! The colour panel's window commands (03 §2.3, §5.6, §6, §4.5–§4.6, §16.3; M7 C7.1a, design note 1 §4.7, §4.8):
//! `colour.editor.open`, `colour.editor.close`, `colour.tintDialog.open` and `colour.swatchNames.set`.
//!
//! The kernel holds whether the colour editor is open and its target, fixed by id at the open (ruling G-5, the
//! reduced form); the pending value lives in the window. The window is told through host-only `shell.*` notices,
//! never forwarded to an MCP client (ADR-0021), as `ui.preferences.open` does.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tt_model::Id;
use tt_registry::{CommandError, command};

use super::colour_model::{self as m, colour_ref, editable, palette_or_current, style_or_current};
use super::common::Empty;
use crate::cx::{Cx, Effect, SettingsChange};

/// The settings key of the swatch-names preference (03 §5.6 "persisted view preference").
pub(crate) const NAMES_SETTING: &str = "colour.swatchNames.visible";

/// The colour panel's kernel state (not document content).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColourUi {
    /// The colour editor's target `(palette, colour, style)` while it is open.
    pub editor: Option<(Id, Id, Id)>,
    /// Counts the editor's sessions: one for each target it takes.
    pub session: u64,
    /// The session just left, as `(colour, style, session)`: its window commits after the target moved or the editor
    /// closed, and that one commit still belongs to it.
    pub leaving: Option<(Id, Id, u64)>,
    /// The tint dialog's `(mode, palette, style)` while it is open.
    pub tint_dialog: Option<(String, Id, Id)>,
    /// Swatch names shown (list mode) or chips only.
    pub names_visible: bool,
}

impl Default for ColourUi {
    fn default() -> Self {
        Self { editor: None, session: 0, leaving: None, tint_dialog: None, names_visible: true }
    }
}

impl ColourUi {
    /// Moves the editor to a target, or closes it: a new target is a new session.
    fn aim(&mut self, target: Option<(Id, Id, Id)>) {
        if self.editor == target {
            return;
        }
        self.leaving = self.editor.take().map(|(_, c, s)| (c, s, self.session));
        self.session += 1;
        self.editor = target;
    }
}

/// The history run an edit of `colour` belongs to: the person's edits of the swatch the colour editor is on, or has
/// just left, are one undoable step for each session (03 §5.3, lines 424-425; design note 3 §4.2). `None`: an agent's
/// edit, or one made elsewhere.
pub(crate) fn editor_run(cx: &mut Cx, colour: &Id, style: Option<&str>) -> Option<String> {
    if *cx.origin() != crate::types::Origin::User {
        return None;
    }
    let ui = &mut cx.session_mut().colour_ui;
    let on_it = ui.editor.as_ref().is_some_and(|(_, c, _)| c == colour);
    let left = ui.leaving.as_ref().filter(|(c, s, _)| c == colour && (!on_it || style == Some(s.as_str())));
    let session = match left.map(|l| l.2) {
        Some(n) => {
            ui.leaving = None;
            n
        }
        None if on_it => ui.session,
        None => return None,
    };
    Some(format!("{}{}/{session}", crate::history::EDITOR_RUN, colour.as_str()))
}

/// The swatch-names preference stored at the last run (03 §5.6), default shown.
pub(crate) fn names_of(stored: Option<&Value>) -> bool {
    stored.and_then(Value::as_bool).unwrap_or(true)
}

/// After a transaction: an editor or tint dialog whose target, style or palette no longer exists is closed, with a
/// host notice the window shows as a line (ruling G-5 condition 3). Edits of a target that still exists are told by
/// `colour.swatch.changed`, which the window watches.
pub(crate) fn repair(s: &mut crate::session::Session, doc: &tt_model::document::Document) {
    let alive = |p: &Id, c: Option<&Id>, st: &Id| {
        doc.palette(p).is_some_and(|pal| {
            pal.styles().iter().any(|x| x.id() == st)
                && c.is_none_or(|c| pal.swatches().iter().any(|x| x.colour_id() == c))
        })
    };
    if let Some((p, c, st)) = &s.colour_ui.editor
        && !alive(p, Some(c), st)
    {
        let colour = c.as_str().to_owned();
        s.colour_ui.aim(None);
        s.emit("shell.colourEditor", json!({ "open": false, "commit": false, "deleted": colour }));
    }
    if let Some((_, p, st)) = &s.colour_ui.tint_dialog
        && !alive(p, None, st)
    {
        s.colour_ui.tint_dialog = None;
        s.emit("shell.tintDialog", json!({ "open": false }));
    }
}

/// The open editor with the current colour beside it, as a call found them.
pub(crate) type EditorSeen = Option<((Id, Id, Id), Option<Id>)>;

/// What [`follow`] compares: nothing is read while the editor is closed.
pub(crate) fn editor_seen(s: &crate::session::Session) -> EditorSeen {
    let target = s.colour_ui.editor.clone()?;
    let doc = &s.project.as_ref()?.doc;
    Some((target, crate::app::current_colour_of(&s.app, doc).1.map(|(c, _)| c)))
}

/// After a call that left the editor open: the editor re-targets itself to a newly selected swatch (03 §6.3, lines
/// 487-489), whoever selected it and however, and to the style the shown scene now uses for its palette. An editor
/// opened by its id on another swatch than the current one stays there until a swatch is selected; when no swatch is
/// current any more, it commits and closes (ruling G-28 item 1). The notice says `follow`, so the host does not raise
/// the editor's window: the person is working in the panel or a view.
pub(crate) fn follow(s: &mut crate::session::Session, before: &EditorSeen) {
    let (Some((was, colour_was)), Some((now, colour_now))) = (before, editor_seen(s)) else { return };
    if *was != now {
        return;
    }
    let Some(p) = &s.project else { return };
    let colour = match colour_now {
        c if c == *colour_was => now.1.clone(),
        Some(c) => c,
        None => {
            s.colour_ui.aim(None);
            s.emit("shell.colourEditor", json!({ "open": false, "commit": true }));
            return;
        }
    };
    let Some(pal) = p.doc.palettes().find(|p| p.swatches().iter().any(|x| *x.colour_id() == colour)) else { return };
    let scene = crate::camera_view::shown_scene(&s.app, &p.doc);
    let Some(style) = m::scene_style(&p.doc, scene.as_ref(), pal) else { return };
    let target = (pal.id().clone(), colour, style);
    if target == now {
        return;
    }
    let notice = json!({
        "open": true,
        "follow": true,
        "paletteId": target.0.as_str(),
        "colourId": target.1.as_str(),
        "styleId": target.2.as_str(),
    });
    s.colour_ui.aim(Some(target));
    s.emit("shell.colourEditor", notice);
}

// ----- colour.editor.open -------------------------------------------------------------------------------------------

/// `colour.editor.open` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct EditorOpenParams {
    /// The swatch to edit (default: the current colour).
    #[serde(default)]
    colour_id: Option<String>,
}

/// The current colour as the editor's default target: none when the current palette is empty (03 §2.5 "a swatch is
/// selected"; one function for the precheck and the handler).
///
/// # Errors
/// `colour.notFound`.
pub(crate) fn current_target(cx: &Cx) -> Result<(Id, usize, Id), CommandError> {
    let doc = cx.document()?;
    match crate::app::current_colour_of(cx.app(), doc) {
        (Some(pal), Some((c, i))) => Ok((pal, i, c)),
        _ => Err(m::not_found("colour", "@current", "/colourId").hint("the current palette is empty: add a colour")),
    }
}

#[command(
    id = "colour.editor.open",
    precheck = crate::prechecks::colour_editor_open,
    kind = ui,
    label = "Edit Colour…",
    scopes = [ui],
    needs_project,
    example(title = "Open the editor on the current colour", params = "{}"),
    example(title = "Open the editor on Skin", params = r#"{"colourId": "palette:\"Main\"/swatch:\"Skin\""}"#),
    gui = "Colour panel: Edit Colour, a swatch's double-click (M7 C7.1)",
)]
pub(crate) fn colour_editor_open(cx: &mut Cx, p: EditorOpenParams) -> Result<Empty, CommandError> {
    let (pid, _, colour) = match &p.colour_id {
        Some(c) => colour_ref(cx, c, "/colourId")?,
        None => current_target(cx)?,
    };
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/colourId")?;
    let style = style_or_current(cx, pal, None, "/colourId")?;
    cx.session_mut().colour_ui.aim(Some((pid.clone(), colour.clone(), style.clone())));
    cx.emit(
        "shell.colourEditor",
        json!({ "open": true, "paletteId": pid.as_str(), "colourId": colour.as_str(), "styleId": style.as_str() }),
    );
    Ok(Empty {})
}

// ----- colour.editor.close ------------------------------------------------------------------------------------------

/// `colour.editor.close` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EditorCloseParams {
    /// Commit the pending edit (else drop it).
    #[serde(default = "yes")]
    commit: bool,
}

fn yes() -> bool {
    true
}

#[command(
    id = "colour.editor.close",
    kind = ui,
    label = "Close the colour editor",
    scopes = [ui],
    needs_project,
    example(title = "Close the editor, keeping the edit", params = "{}"),
    example(title = "Close the editor, dropping the edit", params = r#"{"commit": false}"#),
    gui = "the colour editor's close button and Escape (M7 C7.1)",
)]
pub(crate) fn colour_editor_close(cx: &mut Cx, p: EditorCloseParams) -> Result<Empty, CommandError> {
    // Headless there is no pending value: closing commits nothing (design note 1 §4.8).
    if cx.session().colour_ui.editor.is_some() {
        cx.session_mut().colour_ui.aim(None);
        cx.emit("shell.colourEditor", json!({ "open": false, "commit": p.commit }));
    }
    Ok(Empty {})
}

// ----- colour.tintDialog.open ---------------------------------------------------------------------------------------

/// Which tint dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TintMode {
    /// Tint Offset (03 §4.5).
    Offset,
    /// Tint Blend (03 §4.6).
    Blend,
}

/// `colour.tintDialog.open` parameters.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TintDialogParams {
    /// Which dialog.
    mode: TintMode,
    /// The palette (default: current).
    #[serde(default)]
    palette_id: Option<String>,
    /// The style (default: the current scene's).
    #[serde(default)]
    style_id: Option<String>,
}

#[command(
    id = "colour.tintDialog.open",
    kind = ui,
    label = "Tint…",
    scopes = [ui],
    needs_project,
    example(title = "Open Tint Offset on the current style", params = r#"{"mode": "offset"}"#),
    gui = "Colour panel menu: Tint Offset… and Tint Blend… (M7 C7.1)",
)]
pub(crate) fn colour_tint_dialog_open(cx: &mut Cx, p: TintDialogParams) -> Result<Empty, CommandError> {
    let pid = palette_or_current(cx, p.palette_id.as_deref(), "/paletteId")?;
    let doc = cx.document()?.clone();
    let pal = editable(&doc, &pid, "/paletteId")?;
    let style = style_or_current(cx, pal, p.style_id.as_deref(), "/styleId")?;
    let mode = match p.mode {
        TintMode::Offset => "offset",
        TintMode::Blend => "blend",
    };
    cx.session_mut().colour_ui.tint_dialog = Some((mode.to_owned(), pid.clone(), style.clone()));
    cx.emit(
        "shell.tintDialog",
        json!({ "open": true, "mode": mode, "paletteId": pid.as_str(), "styleId": style.as_str() }),
    );
    Ok(Empty {})
}

// ----- colour.swatchNames.set ---------------------------------------------------------------------------------------

/// `{visible}`.
#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct VisibleParams {
    /// Show the names (list mode) or chips only.
    visible: bool,
}

#[command(
    id = "colour.swatchNames.set",
    kind = toggle,
    label = "Show Colour Names",
    scopes = [ui],
    example(title = "Show swatch chips only", params = r#"{"visible": false}"#),
    gui = "Colour panel: Show/Hide Colour Names (M7 C7.1)",
)]
pub(crate) fn colour_swatch_names_set(cx: &mut Cx, p: VisibleParams) -> Result<VisibleParams, CommandError> {
    if cx.session().colour_ui.names_visible != p.visible {
        cx.session_mut().colour_ui.names_visible = p.visible;
        cx.defer(Effect::Settings(SettingsChange::LastUsed(NAMES_SETTING.to_owned(), json!(p.visible))));
        cx.emit("shell.colourNames", json!({ "visible": p.visible }));
    }
    Ok(VisibleParams { visible: p.visible })
}

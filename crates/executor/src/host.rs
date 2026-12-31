//! The kernel API of the desktop host (M4 C4.1; ADR-0021, `reviews/M4-design-busy-arbitration.md`): sensor reports,
//! key dispatch, user priority for agent calls, and the event count the UI-freshness wait uses.
//!
//! None of these are commands. A sensor report changes no document, setting or layout and is not audited; agents
//! cannot send one. Key dispatch only *resolves* a key to a command reference: the caller then invokes that command
//! through the ordinary entry points, so a key press and an agent's `key` tool run exactly the same command.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tt_registry::{CommandError, Kind};

use crate::session::Event;
use crate::shell::{ModalReport, Screen, Size};
use crate::{Envelope, ExecutorHandle, Origin};

/// The event bus: subscribers and the number of events broadcast so far.
#[derive(Debug, Default)]
pub(crate) struct Bus {
    pub subs: Mutex<Vec<Sender<Event>>>,
    pub seq: AtomicU64,
}

/// State shared between the document thread, the host and agent callers.
#[derive(Debug)]
pub(crate) struct ShellShared {
    /// The reported modal state (also kept in the session for `app.state.get`).
    modal: Mutex<Option<ModalReport>>,
    /// The reported UI tree with the engine event number it reflects, as one value (C41-R1-14): `None` before any
    /// report; a tree reported without a number is kept with `seq: None` and is never fresh.
    rendered: Mutex<Option<Rendered>>,
    /// `waitForUserMs` (01 §12.1 rule 8, 11 §6.4), in milliseconds.
    wait_for_user_ms: AtomicU64,
    /// A host window renders the UI (attached mode).
    attached: std::sync::atomic::AtomicBool,
    /// The document thread stopped itself after a panic outside an invocation (ruling E-29): set once, never cleared.
    pub(crate) degraded: std::sync::atomic::AtomicBool,
    /// The panels the kernel shows as floating windows, published by the document thread after every request and
    /// before its reply (round 3, C41-R3-06): a tree reported after a command was answered is judged against the
    /// arrangement that command left.
    floats: Mutex<Vec<String>>,
    /// Headless captures: (running, waiting) (design note 5 §1c).
    captures: Mutex<(usize, usize)>,
    /// What the desktop host gives attached mode (M4 C4.2b): agent gestures into windows, captures of what the user sees.
    attached_io: Mutex<Option<Arc<dyn AttachedIo>>>,
    /// Signalled when a capture slot frees.
    capture_freed: std::sync::Condvar,
}

/// What a desktop host gives the executor in attached mode (M4 C4.2b; design note 2 §6, design note 5 §2, D-6). Only
/// the desktop host installs one ([`ExecutorHandle::set_attached_io`]); the headless binary never does.
pub trait AttachedIo: Send + Sync + std::fmt::Debug {
    /// Routes an agent's `pointer` request to the window showing `view` (P1, P2): `None` when no window shows it (the
    /// headless path runs), else the envelope of the window's commit, or its refusal (a user press: `ui.busy` with
    /// `reason: "userInput"`, SI-135), within `budget`.
    fn route_pointer(&self, view: &str, origin: &Origin, request: &Value, budget: Duration) -> Option<Envelope>;
    /// Opens the context menu of a window control for an agent's Shift+F10 (11 §7.6: simulated input takes the real
    /// input's path; M5 rulings E-48, E-52): `target` names the control by its window id (`None`: the focused control).
    /// `None` when no window is attached (the headless path); else what the window did, within `budget`: `{handled:
    /// true, contextMenu, menuId}` when a menu opened, `{handled: false, reason: "noContextMenu"}` when the control
    /// offers none, `view.notFound` (`reason: "noControl"`) when no control has that id.
    fn route_context_menu(&self, target: Option<&str>, origin: &Origin, budget: Duration) -> Option<Envelope> {
        let _ = (target, origin, budget);
        None
    }
    /// Captures what the user sees for `target` (`window`, a view id or a float's panel id), cropped to `region` (`x, y,
    /// w, h` in the target's view pixels), refused before capturing when the result's long side would exceed
    /// `max_side` (`render.inlineTooLarge`), within `budget`.
    ///
    /// # Errors
    /// `render.inlineTooLarge`, `view.notFound`, `command.timeout`, `render.failed`.
    fn capture(
        &self,
        target: &str,
        region: Option<[f64; 4]>,
        max_side: u32,
        budget: Duration,
    ) -> Result<CapturedPng, CommandError>;
}

/// One attached capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedPng {
    /// The PNG's bytes.
    pub png: Vec<u8>,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The view window the target shows (`""` for the whole window).
    pub view_id: String,
}

/// Callers that may wait for a capture slot at once; one more answers `limit.exceeded` (design note 5 §1c).
pub(crate) const MAX_WAITING_CAPTURES: usize = 8;

/// A held capture slot, released when the call returns.
pub(crate) struct CaptureSlot<'a>(&'a ShellShared);

impl Drop for CaptureSlot<'_> {
    fn drop(&mut self) {
        let mut c = self.0.captures.lock().unwrap_or_else(PoisonError::into_inner);
        c.0 = c.0.saturating_sub(1);
        drop(c);
        self.0.capture_freed.notify_one();
    }
}

impl ShellShared {
    /// The attached-mode routes, when a desktop host installed them.
    pub(crate) fn attached_io(&self) -> Option<Arc<dyn AttachedIo>> {
        self.attached_io.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Takes a capture slot on the caller's thread (never the document thread): at most `MAX_CAPTURES` captures run,
    /// at most `MAX_WAITING_CAPTURES` callers wait for one (each on its own thread, so no thread is added), bounded by
    /// `budget` and `cancelled`; beyond either bound the call answers `limit.exceeded` before anything starts.
    pub(crate) fn capture_slot(
        &self,
        budget: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<CaptureSlot<'_>, CommandError> {
        let max = crate::commands::inspect::MAX_CAPTURES;
        let limit = |running: usize, waiting: usize, what: &str| {
            CommandError::with_details(
                tt_registry::codes::LIMIT_EXCEEDED,
                format!("{running} captures run and {waiting} wait; {what}"),
                json!({ "limit": "concurrentCaptures", "max": max, "maxWaiting": MAX_WAITING_CAPTURES,
                        "running": running, "waiting": waiting }),
            )
            .hint("retry when a capture has answered")
        };
        let start = Instant::now();
        let mut c = self.captures.lock().unwrap_or_else(PoisonError::into_inner);
        if c.0 < max {
            c.0 += 1;
            return Ok(CaptureSlot(self));
        }
        if c.1 >= MAX_WAITING_CAPTURES {
            return Err(limit(c.0, c.1, "no more callers may wait"));
        }
        c.1 += 1;
        loop {
            let (next, _) = self.capture_freed.wait_timeout(c, WAIT_POLL).unwrap_or_else(PoisonError::into_inner);
            c = next;
            if c.0 < max {
                c.1 -= 1;
                c.0 += 1;
                return Ok(CaptureSlot(self));
            }
            if cancelled() || start.elapsed() >= budget {
                c.1 -= 1;
                if cancelled() {
                    return Err(crate::request_cancelled_error("inspect.screenshot"));
                }
                return Err(limit(c.0, c.1 + 1, "the wait for a slot reached the call's budget"));
            }
        }
    }

    /// Publishes the kernel's visible floats (the document thread, after each request).
    /// Publishes the kernel's visible floats (the document thread, after each request).
    pub(crate) fn publish_floats(&self, s: &crate::session::Session) {
        let now = visible_floats(&s.ui.panels());
        let mut f = self.floats.lock().unwrap_or_else(PoisonError::into_inner);
        if *f != now {
            *f = now;
        }
    }
}

impl Default for ShellShared {
    fn default() -> Self {
        Self {
            modal: Mutex::new(None),
            rendered: Mutex::new(None),
            wait_for_user_ms: AtomicU64::new(10_000),
            attached: std::sync::atomic::AtomicBool::new(false),
            degraded: std::sync::atomic::AtomicBool::new(false),
            floats: Mutex::new(Vec::new()),
            captures: Mutex::new((0, 0)),
            attached_io: Mutex::new(None),
            capture_freed: std::sync::Condvar::new(),
        }
    }
}

/// Broadcasts the agent-activity notice (`shell.agentActing`, host only) around an agent request, so the agent
/// indicator can show the acting state while the command runs (01 §12.1 rule 9).
pub(crate) fn acting(bus: &Bus, origin: &Origin, command: &str, on: bool) {
    acting_batch(bus, origin, command, None, on);
}

/// [`acting`], with a batch's undo label and step count (D-62 item 3: the indicator names a batch by its label, or
/// "Batch (n steps)").
pub(crate) fn acting_batch(bus: &Bus, origin: &Origin, command: &str, batch: Option<(&str, usize)>, on: bool) {
    if let Origin::Agent { session, name, .. } = origin {
        let mut payload = json!({ "sessionId": session, "client": name, "commandId": command, "acting": on });
        if let (Some((label, steps)), Some(m)) = (batch, payload.as_object_mut()) {
            m.insert("label".to_owned(), json!(label));
            m.insert("steps".to_owned(), json!(steps));
        }
        let e = Event { name: "shell.agentActing".to_owned(), payload };
        let mut subs = bus.subs.lock().unwrap_or_else(PoisonError::into_inner);
        subs.retain(|s| s.send(e.clone()).is_ok());
        bus.seq.fetch_add(1, Ordering::AcqRel);
    }
}

/// Reads a member that is present: `null` becomes `Some(None)`, a value `Some(Some(v))`; an absent member stays `None`
/// through `#[serde(default)]`.
fn present<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// An engine's recovery ownership token and its fence (C41-R1-15).
#[derive(Debug)]
pub(crate) struct RecoveryFence {
    pub engine: String,
    pub fence: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// The recovery ownership of an abandoned engine, named for the engine that replaces it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryOwner {
    engine: String,
}

/// Engines abandoned in this process ([`ExecutorHandle::abandon`]); [`ExecutorHandle::release_abandoned_recovery`]
/// releases theirs, never a live engine's.
static ABANDONED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A sensor report (ADR-0021): every member present replaces that fact; absent members are left as they are.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShellReport {
    /// The modal state: `{kind, title}`, or `null` when it ended. Absent (`None`) and `null` (`Some(None)`) differ on
    /// the wire: plain serde would read `null` as absent and a closed dialog would never be reported (C41-R1-01).
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub modal: Option<Option<ModalReport>>,
    /// A text field has focus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_focus: Option<bool>,
    /// The focused text field's kind: `canvasText` for the canvas's text editor, `ordinary` otherwise (SI-193).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_field_kind: Option<String>,
    /// The view that holds the keyboard focus in the active window: `timeline`, `xsheet`, or empty for neither. A key
    /// bound to Previous / Next Element follows it (04 lines 862 to 863; M5 ruling E-82 item 7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_view: Option<String>,
    /// The panel a press in the window landed in: the Timeline, the Exposure Sheet, the function editor or a view
    /// (C81B-R1L-01). It becomes the focused panel, so the next key's edit command acts in that panel's context (01
    /// §6.4): a press in the Timeline left the Camera view focused, and Delete on a selected sound clip deleted its
    /// element. A press elsewhere (Properties, a menu, a dialog) is not reported and leaves the focus as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressed_panel: Option<String>,
    /// The status bar's description segment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The status bar's pointer segment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer: Option<String>,
    /// View canvas sizes by view id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_sizes: Option<std::collections::BTreeMap<String, Size>>,
    /// The Timeline's track viewport width in pixels (`timeline.view.set`'s `lastFrame`; M5 C5.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_viewport: Option<u32>,
    /// The last frame the window presented during playback (frame-based playback waits for it, 09 line 170).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presented_frame: Option<u32>,
    /// The screens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screens: Option<Vec<Screen>>,
    /// The main window is up (attached mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached: Option<bool>,
    /// The rendered UI tree (11 §7.5 `inspect_ui`) and the last engine event number it reflects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_tree: Option<Value>,
    /// The engine event number the front end has rendered (with `ui_tree`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered_seq: Option<u64>,
    /// A message the GUI showed (emitted as `ui.message.shown` with `source: "user"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_shown: Option<Value>,
    /// `true`: no window has a tree any more (the main window reloads, every window went away): the stored tree and
    /// its sequence are cleared, explicitly, so an absent `uiTree` is never read as "the old tree still stands"
    /// (round 3, C41-R3-04).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_tree_cleared: Option<bool>,
    /// The native menu as the person sees it (ruling D-38; C43B-R2S-03): the host's model of its menus at its last
    /// refresh, the nodes the window tree's menu bar carries (`desktop/src-tauri/src/menu_model.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu_bar: Option<Value>,
    /// The pointer over a view's canvas, in view pixels, or that it left (`at: null`): what View › Centre on Pointer
    /// centres on (`view.pan.set {atPointer}`, 01 line 595; C61C-R1-01). A gesture sets it too, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_pointer: Option<ViewPointerReport>,
}

/// One view's pointer, for [`ShellReport::view_pointer`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewPointerReport {
    /// The view.
    pub view_id: String,
    /// The point in the view's pixels, or `null` when the pointer left the canvas.
    pub at: Option<[f64; 2]>,
}

/// What a key sequence runs (01 §8.4).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "outcome")]
pub enum KeyResolution {
    /// No binding in the current mode or `global`.
    Unbound {
        /// Canonical sequence.
        keys: String,
    },
    /// Shortcuts are suspended (`modal`) or the key belongs to the focused text field (`textField`).
    Suspended {
        /// Canonical sequence.
        keys: String,
        /// Why.
        reason: String,
    },
    /// The bound command and its parameters (fixed parameters, plus a toggle's next state when the binding leaves
    /// it open). `dialog` is true when required parameters are still missing: the GUI collects them with a dialog
    /// (01 §0); an agent's call fails with `arg.missing`.
    Command {
        /// Canonical sequence.
        keys: String,
        /// Command id.
        command_id: String,
        /// Parameters.
        params: Value,
        /// The command can run now. Always true from [`ExecutorHandle::resolve_key`], which answers a disabled command's
        /// `command.disabled` instead (C41-R2-09); a menu or toolbar reference ([`ExecutorHandle::complete_reference`])
        /// can be disabled.
        enabled: bool,
        /// Required parameters are missing.
        dialog: bool,
    },
}

/// Focus-changing `ui` commands refused for agents while a user dialog is open (11 §6.4 `ui.modalOpen`).
const FOCUS_CHANGING: &[&str] = &[
    "window.panel.set",
    "window.panel.move",
    "view.active.set",
    "view.type.set",
    "app.mode.set",
    "workspace.select",
    "workspace.layout.set",
    "workspace.reset",
    "window.fullScreen.set",
    "window.minimized.set",
    "window.raiseAll.run",
    "window.geometry.set",
    "ui.preferences.open",
    "ui.help.open",
    "ui.startScreen.set",
    // M4 C4.2 (C42A-R1-05, ruling D-12): the active tool decides what the user's next input does.
    "tool.active.set",
    "tool.group.select",
];

/// The poll interval of a waiting agent caller.
const WAIT_POLL: Duration = Duration::from_millis(20);

/// The next state of a toggle the binding leaves open: the boolean parameter and its negated current value.
fn toggle_fill(
    s: &crate::session::Session,
    command: &str,
    params: &Map<String, Value>,
) -> Option<(&'static str, bool)> {
    let ui = &s.ui;
    Some(match command {
        "window.fullScreen.set" => ("enabled", !ui.full_screen()),
        "window.floatingPanels.set" => ("visible", !ui.floating_visible()),
        "window.sidePanelsExtended.set" => ("enabled", !ui.side_panels_extended()),
        "window.minimized.set" => ("minimized", !ui.shell().minimized),
        "ui.contextHelpMode.set" => ("enabled", !ui.shell().context_help),
        "ui.statusBar.set" => {
            ("visible", !s.env.pref("interface.statusBar.visible").and_then(|v| v.as_bool()).unwrap_or(true))
        }
        "ui.startScreen.set" => {
            let project = s.project.as_ref().map(|p| p.doc.project().id().as_str().to_owned());
            ("visible", !ui.shell().start_screen_visible(project.as_deref()))
        }
        "window.panel.set" => {
            // Shown and in front: hide; hidden or behind another tab: show and bring forward (01 §5.4).
            let id = params.get("panelId").and_then(Value::as_str)?;
            let entry = ui.panels().into_iter().find(|p| p.panel_id == id);
            ("visible", !entry.is_some_and(|p| p.visible && (p.current || p.floating)))
        }
        // The main toolbar's drawing-aid toggles (01 §5.7; 02 §10): their references leave the state open, the next
        // one is completed here (C43B-R1-08: the Grid button sent `{}`, which changed nothing).
        "drawAid.grid.set" if !params.contains_key("type") && !params.contains_key("overlay") => {
            ("visible", !ui.drawing().aids.grid.visible)
        }
        "drawAid.onionSkin.set" if !params.contains_key("previous") && !params.contains_key("next") => {
            ("enabled", !ui.drawing().aids.onion_skin.enabled)
        }
        "drawAid.autoLightTable.set" => ("enabled", !ui.drawing().aids.auto_light_table),
        // The Play menu's toggles (09 §2.2; M5 C5.1b).
        "playback.loop.set" => ("enabled", !s.timeline.playback.loop_on),
        "playback.forceRate.set" => ("enabled", !s.timeline.playback.force_rate),
        // The Colour view's Show / Hide Names (03 §2.2; M7 design note 3 §2, SI-254): shown when hidden, hidden when
        // shown; the check mark is the names' state, which an attached agent reads in the same availability answer.
        "colour.swatchNames.set" => ("visible", !s.colour_ui.names_visible),
        // The Colour view menu's Auto Colour Update (03 §11.3): the project's flag, on when off.
        "colour.autoColourUpdate.set" => ("enabled", !*s.project.as_ref()?.doc.project().auto_colour_update()),
        // The Timeline toolbar's solo mode, a toggle (04 line 604; M5 C5.1b): on when off, off when on.
        "element.solo.set" => ("enabled", s.timeline.solo.is_none()),
        // The Timeline contexts' toggles (04 line 708; M5 ruling E-49): one effect's parameter rows, the sound
        // waveforms, and Constant Z of the segment a motion keyframe starts.
        "timeline.effectParameterRows.set" if params.contains_key("elementId") => {
            let id = params.get("elementId").and_then(Value::as_str)?;
            let t = &s.timeline;
            ("visible", !t.parameter_rows.get(id).copied().unwrap_or(!t.parameter_rows_hidden))
        }
        "timeline.soundWaveforms.set" | "sound.waveforms.set" => ("enabled", !s.audio.waveforms),
        // The Play menu's sound switches (07 §8.1; M8 C8.1a).
        "sound.playback.set" => ("enabled", !s.audio.playback),
        "sound.scrubbing.set" => ("enabled", !s.audio.scrubbing),
        // The scene views' display options, peg-only mode and snap last keyframe (05 §4, §6.1, §6.5; M6 C6.1).
        "anim.display.allPegs.set" => ("enabled", !ui.drawing().staging.all_pegs),
        // Effects in Views (05 line 376; 06 §2.9): one state with `anim.display.get`'s `effects` (SI-226, F-44).
        "fx.allEffects.set" => ("enabled", !ui.drawing().staging.effects),
        "anim.display.pivotPath.set" => ("enabled", !ui.drawing().staging.pivot_path),
        "anim.display.pegGhosts.set" => ("enabled", !ui.drawing().staging.peg_ghosts),
        "anim.display.arms.set" => ("enabled", !ui.drawing().staging.arms),
        "anim.display.frameMarkers.set" => ("enabled", !ui.drawing().staging.frame_markers),
        "anim.display.envelopes.set" => ("enabled", !ui.drawing().staging.envelopes),
        "anim.display.smoothPaths.set" => {
            let key = crate::commands::anim_display::SMOOTH_PATHS_KEY;
            ("enabled", !s.env.pref(key).and_then(|v| v.as_bool()).unwrap_or(true))
        }
        "anim.display.antialiasToolOverlays.set" => {
            let key = crate::commands::anim_display::SMOOTH_TOOLS_KEY;
            ("enabled", !s.env.pref(key).and_then(|v| v.as_bool()).unwrap_or(true))
        }
        "anim.pegOnlyMode.set" => (
            "enabled",
            !s.env.pref(crate::commands::anim_display::PEG_ONLY_KEY).and_then(|v| v.as_bool()).unwrap_or(false),
        ),
        "anim.snapLastKey.set" => (
            "enabled",
            !s.env.pref(crate::commands::anim_display::SNAP_LAST_KEY).and_then(|v| v.as_bool()).unwrap_or(false),
        ),
        // The Timeline's per-row motion-path switch and Show / Hide Motion Path (05 §4 line 371; SI-229; M6 C6.1b): one
        // node's own switch, shown when hidden and hidden when shown.
        "anim.node.pathDisplay.set" => {
            let [one] = params.get("nodeIds").and_then(Value::as_array)?.as_slice() else { return None };
            let id = tt_model::Id::parse(one.as_str()?).ok()?;
            let scene = s.project.as_ref()?.doc.scene_of(&id)?;
            let shown = s.timeline.path_display.get(scene.as_str()).is_some_and(|set| set.contains(id.as_str()));
            ("visible", !shown)
        }
        "anim.path.lockDepth.set" => {
            let doc = &s.project.as_ref()?.doc;
            let id = tt_model::Id::parse(params.get("nodeId").and_then(Value::as_str)?).ok()?;
            let frame = params.get("frame").and_then(Value::as_i64)?;
            ("enabled", !crate::commands::anim_path::lock_depth_at(doc, &id, frame)?)
        }
        "window.toolbar.set" => {
            let id = params.get("toolbarId").and_then(Value::as_str)?;
            let l = ui.layout();
            let visible = if id == "main" {
                l.main_toolbar.visible
            } else {
                l.tool_palettes.iter().find(|p| p.id == id).is_some_and(|p| p.visible)
            };
            ("visible", !visible)
        }
        _ => return None,
    })
}

fn resolve_on(core: &mut crate::run::Core, keys: &str) -> Result<KeyResolution, CommandError> {
    let platform = crate::keymap::Platform::current();
    let seq = crate::keymap::parse(keys, platform)?;
    let canonical = seq.canonical();
    let registry = core.registry();
    core.with_lent_session(|cx| resolve_in(registry, cx, canonical, &seq, platform))
        .unwrap_or_else(|| Err(CommandError::internal("the session is unavailable")))
}

fn resolve_in(
    registry: &tt_registry::Registry,
    cx: &crate::cx::Cx,
    canonical: String,
    seq: &crate::keymap::Sequence,
    platform: crate::keymap::Platform,
) -> Result<KeyResolution, CommandError> {
    let s = cx.session();
    if s.ui.shell().sensors.modal.as_ref().is_some_and(|m| m.kind == "dialog") {
        return Ok(KeyResolution::Suspended { keys: canonical, reason: "modal".into() });
    }
    // D-73 item 2: the one text-field rule the window's dispatcher reads too (function keys reach the keymap, Shift+F10
    // excepted; the platform's text-editing chords are the field's).
    // SI-193: in the canvas's text editor the undo and redo chords are the document's (the rule's `fieldKinds`).
    let sensors = &s.ui.shell().sensors;
    if sensors.text_focus && crate::keymap::text_field_owns_kind(seq, platform, sensors.text_field_kind) {
        return Ok(KeyResolution::Suspended { keys: canonical, reason: "textField".into() });
    }
    let bindings = crate::keymap::effective(&s.env.settings.keymap, platform);
    let mode = match s.ui.mode() {
        crate::app::Mode::Drawing => crate::keymap::Context::Drawing,
        crate::app::Mode::Staging => crate::keymap::Context::Staging,
    };
    let mode = s.project.as_ref().map(|_| mode);
    let Some(mut b) = crate::keymap::resolve(&bindings, &canonical, mode).cloned() else {
        return Ok(KeyResolution::Unbound { keys: canonical });
    };
    // The Contour Editor's Delete (02 §7.1.2 line 457; SI-184; design note 3 §2): while the Contour Editor is active (in
    // either view type: its overlay is drawn in both), a sequence bound to `edit.delete` deletes the selected anchors
    // instead. The keymap is unchanged.
    if b.command_id == "edit.delete" && mode.is_some() && s.ui.drawing().active_tool == crate::contour_gesture::TOOL {
        b.command_id = "draw.point.delete".into();
        b.params = None;
    }
    // The key dispatch reads the same availability as every other surface (ruling O-10). A key bound to a command
    // that cannot run now answers that command's own refusal (11 §7.6: the envelope of the command the key invoked;
    // §10 `command.disabled` with the reason; C41-R2-09): the GUI consumes it with no message box (01 §8.4).
    let a = availability_in(registry, cx, &b.command_id, b.params.clone().unwrap_or_default());
    if !a.enabled {
        let reason = a.reason.unwrap_or_default();
        return Err(CommandError::with_details(
            tt_registry::codes::COMMAND_DISABLED,
            format!("`{}` is not enabled: {reason}", b.command_id),
            json!({ "commandId": b.command_id, "reason": reason, "keys": canonical }),
        ));
    }
    // Ruling D-83 item 3: a key is the person's input like a gesture; its contextual edit of the current target is
    // refused where a gesture's would be (Delete on a locked or hidden element in the Camera view), nothing sent.
    crate::person::person_rule(cx, &b.command_id, &a.params)?;
    Ok(KeyResolution::Command {
        keys: canonical,
        command_id: b.command_id,
        params: a.params,
        enabled: a.enabled,
        dialog: a.dialog,
    })
}

/// Whether a command reference can run now, what it shows and how it runs, for every GUI surface (ruling O-10): the
/// native menu, toolbars, the tool rail, context menus, dialog buttons and the key dispatch all read this one answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Availability {
    /// Command id.
    pub command_id: String,
    /// The parameters as the GUI runs them (a toggle the reference leaves open gets its next state).
    pub params: Value,
    /// The command can run now: registered, not an event, implemented, a project when it needs one, and its
    /// enablement rule satisfied (the same checks the transaction pipeline makes, 11 §8).
    pub enabled: bool,
    /// Why not, when disabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The check mark of a toggle: its current state (a panel: shown).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// A label that depends on the state ("Undo Move Peg — agent: Assistant", 01 §6.1); `None`: the static label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Required parameters are still missing: the GUI collects them with a dialog (01 §0).
    pub dialog: bool,
}

/// Why a command reference cannot run now (ruling O-23; reviews/M4-design-availability.md): the pipeline's static
/// checks in their order (11 §8: registered, not an event, a project when it needs one, the declared enablement rule,
/// implemented), then, for a complete reference, the common addressing check of the point-taking commands
/// (`crate::addressing::check`, the conversion the pipeline makes first) and the command's declared precheck, the same
/// function the pipeline runs before the handler. Nothing else of the pipeline runs; a panicking precheck is contained.
///
/// An incomplete reference (`dialog`: a person enters the rest, 01 §0) is asked of its precheck too, and only a refusal of
/// a parameter it already gives counts (its `pointer`): nothing a person enters changes that one, so the item is
/// disabled before the dialog opens (Rename of a built-in preset; ruling G-47 item 8).
fn unavailable(
    registry: &tt_registry::Registry,
    cx: &crate::cx::Cx,
    command_id: &str,
    params: &Value,
    dialog: bool,
) -> Option<String> {
    let Some(entry) = registry.get(command_id) else { return Some(format!("`{command_id}` is not registered")) };
    if entry.spec.kind == Kind::Event {
        return Some("an event cannot be invoked".into());
    }
    if let Some(c) = entry.command {
        if c.decl.needs_project && cx.session().project.is_none() {
            return Some("no project is open".into());
        }
        if let Some(check) = c.decl.enablement.check
            && let Err(d) = check(cx)
        {
            return Some(d.reason);
        }
    }
    if let tt_registry::Status::NotImplemented { owner } = entry.status() {
        return Some(format!("arrives with {owner}"));
    }
    // The common addressing check of the point-taking commands (C43A-R1-03): the conversion the call makes first.
    if !dialog && let Err(e) = crate::addressing::check(cx, command_id, params) {
        return Some(e.message);
    }
    let pre = entry.command.and_then(|c| c.decl.precheck)?;
    let any: &dyn std::any::Any = cx;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pre(any, params))) {
        Ok(Ok(())) => None,
        Ok(Err(e)) if dialog && !names_a_given_parameter(&e, params) => None,
        Ok(Err(e)) => Some(e.message),
        Err(_) if dialog => None,
        Err(_) => Some(format!("internal: the precheck of `{command_id}` failed unexpectedly")),
    }
}

/// Whether a refusal's `pointer` is of a parameter `params` holds.
fn names_a_given_parameter(e: &CommandError, params: &Value) -> bool {
    let pointer = e.details.get("pointer").and_then(Value::as_str);
    let first = pointer.and_then(|p| p.strip_prefix('/')).and_then(|p| p.split('/').next());
    first.is_some_and(|name| params.get(name).is_some())
}

/// References one availability request evaluates at most (ruling O-23).
const AVAILABILITY_CHUNK: usize = 32;
/// The time after which an availability request ends its chunk (ruling O-24): it holds the document thread at most
/// this plus one precheck.
const AVAILABILITY_SLICE: Duration = Duration::from_millis(2);

/// The check mark of a toggle reference: the toggled state now.
fn checked_of(s: &crate::session::Session, command_id: &str, params: &Map<String, Value>) -> Option<bool> {
    if command_id == "window.panel.set" {
        let id = params.get("panelId").and_then(Value::as_str)?;
        return Some(s.ui.panels().into_iter().any(|p| p.panel_id == id && p.visible));
    }
    // A radio item of Colour › Auto Close Gap (03 §8.8: exactly one mode is active): checked when it names the mode.
    if command_id == "colour.gapClosing.set" {
        let mode = params.get("mode").and_then(Value::as_str)?;
        let now = crate::commands::colour::GapMode::of(s.env.pref(crate::commands::colour::GAP_PREF).as_ref());
        return Some(serde_json::to_value(now).ok()?.as_str() == Some(mode));
    }
    // The Play menu's radio items (09 §2.2; M5 C5.1b): the playback rate the item names, the current scene's range mode.
    if command_id == "playback.rate.set" {
        let want = params.get("fps")?;
        let now = s.timeline.playback.rate;
        return Some(match (want.as_str(), want.as_f64(), now) {
            (Some("project"), _, crate::commands::playback::Rate::Project) => true,
            (_, Some(f), crate::commands::playback::Rate::Fps(r)) => (f - r).abs() < 1e-9,
            _ => false,
        });
    }
    // The Timeline ruler's Automatic Fit and Free (04 line 706; M5 ruling E-49): checked when it names the current mode.
    if command_id == "timeline.playbackRange.set" && params.len() == 1 {
        let want = params.get("mode").and_then(Value::as_str)?;
        let scene = s.app.scene.as_ref()?;
        let mode = crate::commands::timeline::range_mode(&s.timeline.ranges, scene);
        let name = serde_json::to_value(mode).ok()?;
        return Some(name.as_str() == Some(want));
    }
    if command_id == "playback.range.mode.set" {
        let want = params.get("mode").and_then(Value::as_str)?;
        let scene = s.app.scene.as_ref()?;
        let mode = crate::commands::timeline::range_mode(&s.timeline.ranges, scene);
        let name = serde_json::to_value(mode).ok()?;
        return Some(name.as_str() == Some(want));
    }
    toggle_fill(s, command_id, params).map(|(_, next)| !next)
}

/// "Undo <label>" / "Redo <label>", with the agent's name for an agent's step (01 §6.1).
fn history_label(s: &crate::session::Session, undo: bool) -> Option<String> {
    let h = &s.project.as_ref()?.history;
    let position = h.position();
    let step = if undo { h.steps().get(position.checked_sub(1)?)? } else { h.steps().get(position)? };
    let mut label = format!("{} {}", if undo { "Undo" } else { "Redo" }, step.label);
    if let crate::types::Origin::Agent { name, .. } = &step.origin {
        label.push_str(&format!(" \u{2014} agent: {name}"));
    }
    Some(label)
}

/// The availability of one reference in `cx` (a dry-run context of the session).
pub(crate) fn availability_in(
    registry: &tt_registry::Registry,
    cx: &crate::cx::Cx,
    command_id: &str,
    params: Map<String, Value>,
) -> Availability {
    let s = cx.session();
    let checked = registry.get(command_id).and_then(|_| checked_of(s, command_id, &params));
    // A nudge peg-only mode refuses says why (F-45 item 2): the press's refusal, not a missing parameter.
    let nudge_refused = match nudge_targets(s, command_id, &params) {
        Some(Err(e)) => Some(e.message),
        _ => None,
    };
    let (params, _, dialog) = complete(registry, s, command_id, params);
    // The static checks first; a reference that passes them is then asked of its precheck (C41-R3-03). A reference with
    // required parameters missing is completed by a dialog (01 §0): most of its refusals depend on what the user enters,
    // so of those only a refusal of a parameter it already gives counts (ruling G-47 item 8).
    let reason = nudge_refused.or_else(|| unavailable(registry, cx, command_id, &params, dialog));
    let label = match command_id {
        "edit.undo" => history_label(s, true),
        "edit.redo" => history_label(s, false),
        _ => None,
    };
    Availability {
        command_id: command_id.to_owned(),
        params,
        enabled: reason.is_none(),
        reason,
        checked,
        label,
        dialog,
    }
}

/// The targets of a nudge (05 line 350; design note 4 §4): the window's arrow nudge (`anim.transform.set {relative:
/// true}`) and the depth nudge (`anim.depth.move`, Move Forward / Backward: its keys, menu items and the scene views'
/// context) with no nodes act on the staging selection, resolved in peg-only mode by the resolution a press uses
/// (ruling F-45 item 2, C61B-R1S-02; the depth nudge found by its F-41 D-39 row); `None` for any other reference, an
/// error when peg-only mode refuses a node.
fn nudge_targets(
    s: &crate::session::Session,
    command_id: &str,
    params: &Map<String, Value>,
) -> Option<Result<Vec<String>, CommandError>> {
    let arrow = command_id == "anim.transform.set" && params.get("relative") == Some(&json!(true));
    if !(arrow || command_id == "anim.depth.move") || params.contains_key("nodeIds") {
        return None;
    }
    let doc = &s.project.as_ref()?.doc;
    let key = crate::commands::anim_display::PEG_ONLY_KEY;
    let peg_only = s.env.pref(key).and_then(|v| v.as_bool()).unwrap_or(false);
    // Every availability pass completes these references, with every element selected on a large project too (the
    // `c41` availability budget): the targets are kept once each through a set, never by a search of the list.
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut resolver = crate::scene_gesture::PegOnly::new(doc);
    for k in s.app.selection_list("staging") {
        let Ok(id) = tt_model::Id::parse(k) else { continue };
        let target = if peg_only {
            match resolver.resolve(&id) {
                Ok(t) => t,
                Err(e) => return Some(Err(e)),
            }
        } else {
            id
        };
        // A locked node is not nudged: the nudges are view interaction (04 line 72; ruling F-120 item 3).
        if doc.element(&target).is_some_and(|e| *e.locked()) {
            continue;
        }
        let t = target.as_str().to_owned();
        if seen.insert(t.clone()) {
            out.push(t);
        }
    }
    Some(Ok(out))
}

/// Completes a command reference as the GUI invokes it: a toggle the reference leaves open gets its next state;
/// `enabled` says whether the command can run now; `dialog` whether required parameters are still missing.
fn complete(
    registry: &tt_registry::Registry,
    s: &crate::session::Session,
    command_id: &str,
    mut params: Map<String, Value>,
) -> (Value, bool, bool) {
    let entry = registry.get(command_id);
    // A toggle, or a setter whose reference is used as one (the toolbar's drawing aids): `toggle_fill` names them.
    if let Some((name, next)) = toggle_fill(s, command_id, &params)
        && !params.contains_key(name)
    {
        params.insert(name.to_owned(), json!(next));
    }
    // Previous / Next Element follows the focus (04 lines 862 to 863; M5 ruling E-82 item 7): a reference that leaves
    // the order open moves in the order of the view the person's keyboard is in (the Timeline's or the sheet's); with
    // neither focused it stays open and the command's own default applies (spec A: `"xsheet"`). A direct call is not
    // completed: this is the GUI's and the key dispatch's completion.
    let focused_view = &s.ui.shell().sensors.focused_view;
    if command_id == "element.current.move" && !params.contains_key("order") && !focused_view.is_empty() {
        params.insert("order".to_owned(), json!(focused_view));
    }
    // The main menu's Element › Edit Sound and Element › Import Sound… (07 lines 368 and 156; M8 C8.1b): Edit Sound acts
    // on the current element (the command requires `elementId`; without it the window would ask for it), and Import
    // Sound makes a new sound element in the current scene (`sound.import` without a target fills the current sound
    // element, 07 line 176's generic rule). A direct call is not completed.
    if command_id == "sound.editor.open"
        && !params.contains_key("elementId")
        && let Some(e) = &s.app.element
    {
        params.insert("elementId".to_owned(), json!(e.as_str()));
    }
    if command_id == "sound.import"
        && !params.contains_key("elementId")
        && !params.contains_key("sceneId")
        && let Some(scene) = &s.app.scene
    {
        params.insert("sceneId".to_owned(), json!(scene.as_str()));
    }
    // A flip from the GUI keys the animated scale while a keyframing scene tool is current, else it sets the static
    // scale (05 §6.3 line 486; M6 C6.1, design note 4 §3.4). The command itself never reads the tool (05 line 1184).
    if command_id == "anim.flip.apply" && !params.contains_key("target") {
        let keyed = matches!(s.ui.shell().scene_tool.as_str(), "transform" | "rotate" | "skew" | "scale");
        params.insert("target".to_owned(), json!(if keyed { "key" } else { "static" }));
        if keyed && !params.contains_key("frame") {
            params.insert("frame".to_owned(), json!(s.app.frame.max(1)));
        }
    }
    // An empty staging selection leaves the depth nudge's own default (the selected rows, else the current element,
    // 05 §19.1.3); the arrow nudge has no other target.
    // A staging selection of locked nodes only leaves no target either (F-120 item 3): the depth nudge does not fall
    // back to its default then.
    if let Some(Ok(ids)) = nudge_targets(s, command_id, &params)
        && (!ids.is_empty() || command_id == "anim.transform.set" || !s.app.selection_list("staging").is_empty())
    {
        params.insert("nodeIds".to_owned(), json!(ids));
    }
    // The Animation menu's hierarchy items act on the staging selection (05 §7.2; design note 4 §3.4). Read only for
    // those three: every reference of an availability pass is completed here (O-24).
    let fills = matches!(command_id, "anim.hierarchy.attach" | "anim.hierarchy.detach" | "anim.peg.create");
    let staging: Vec<String> = if fills { s.app.selection_list("staging").to_vec() } else { Vec::new() };
    if !staging.is_empty() {
        match command_id {
            "anim.hierarchy.attach" if !params.contains_key("childIds") => {
                params.insert("childIds".to_owned(), json!(staging));
            }
            "anim.hierarchy.detach" if !params.contains_key("nodeIds") => {
                params.insert("nodeIds".to_owned(), json!(staging));
            }
            "anim.peg.create" if params.get("wrapIds") == Some(&json!([])) => {
                params.insert("wrapIds".to_owned(), json!(staging));
            }
            _ => {}
        }
    }
    let schema = entry.map(tt_registry::Entry::params_schema).unwrap_or(Value::Null);
    let dialog = schema
        .get("required")
        .and_then(Value::as_array)
        .is_some_and(|r| r.iter().filter_map(Value::as_str).any(|k| !params.contains_key(k)));
    let enabled = entry.is_some_and(|e| {
        e.spec.kind != Kind::Event
            && matches!(e.status(), tt_registry::Status::Implemented)
            && e.command.is_none_or(|c| !c.decl.needs_project || s.project.is_some())
    });
    (Value::Object(params), enabled, dialog)
}

fn ui_busy(m: &ModalReport, waited: Duration) -> CommandError {
    CommandError::with_details(
        "ui.busy",
        format!("the user is busy ({} \u{201C}{}\u{201D}); the agent's change waited and gave up", m.kind, m.title),
        json!({ "blockedBy": { "kind": m.kind, "title": m.title }, "waitedMs": u64::try_from(waited.as_millis()).unwrap_or(u64::MAX) }),
    )
    .hint("retry when the user is done; app.state.get reports `modal`")
}

/// The UI tree the front end rendered and the engine event number it vouches for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rendered {
    /// The last engine event the tree reflects (`None`: not vouched for, never fresh).
    pub seq: Option<u64>,
}

/// The panels the kernel shows as floating windows now (their window labels are `float-<panelId>`).
pub(crate) fn visible_floats(panels: &[crate::ui::PanelEntry]) -> Vec<String> {
    panels.iter().filter(|p| p.floating && p.visible).map(|p| p.panel_id.clone()).collect()
}

/// The sequence a combined tree vouches for (round 3, C41-R3-06; reviews/M4-design-floating-windows.md §3a): `seq`
/// when every float the kernel shows has its window node (`float-<panelId>`) among the tree's children, else `None`
/// (unvouched). Pure.
#[must_use]
pub fn vouched(seq: Option<u64>, tree: &Value, kernel_floats: &[String]) -> Option<u64> {
    let ids: Vec<&str> = tree
        .get("children")
        .and_then(Value::as_array)
        .map(|c| c.iter().filter_map(|n| n.get("id").and_then(Value::as_str)).collect())
        .unwrap_or_default();
    let all = kernel_floats.iter().all(|p| ids.contains(&format!("float-{p}").as_str()));
    seq.filter(|_| all)
}

/// Whether a reported tree replaces the stored one (C41-R1-14): a sequence from the future (beyond the last broadcast
/// event) is refused; an older one than the stored tree's does not replace it; a tree without a sequence is kept but
/// never fresh.
/// A bone preview's `samples` (design note 13 §11; ruling F-137 item 4): the stroke's view points since the press,
/// `[[x, y], ...]`, each finite and within [`crate::gesture::MAX_COORD`], at most [`crate::gesture::MAX_EVENTS`] (a
/// release's own bound). Absent or null: none.
///
/// # Errors
/// `arg.invalid` naming the member.
fn preview_samples(v: Option<&Value>) -> Result<Vec<crate::shell::Point>, CommandError> {
    let bad = |pointer: String, m: String| {
        CommandError::with_details(tt_registry::codes::ARG_INVALID, m, json!({ "pointer": pointer }))
    };
    let list = match v {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a,
        Some(_) => return Err(bad("/samples".into(), "`samples` must be an array of [x, y] points".into())),
    };
    if list.len() > crate::gesture::MAX_EVENTS {
        return Err(CommandError::with_details(
            tt_registry::codes::ARG_INVALID,
            format!("`samples` has at most {} points", crate::gesture::MAX_EVENTS),
            json!({ "pointer": "/samples", "limit": "pointerEvents", "max": crate::gesture::MAX_EVENTS, "actual": list.len() }),
        ));
    }
    list.iter()
        .enumerate()
        .map(|(i, q)| {
            let xy = q.as_array().and_then(|a| match a.as_slice() {
                [x, y] => Some((x.as_f64()?, y.as_f64()?)),
                _ => None,
            });
            match xy {
                Some((x, y))
                    if x.is_finite()
                        && y.is_finite()
                        && x.abs() <= crate::gesture::MAX_COORD
                        && y.abs() <= crate::gesture::MAX_COORD =>
                {
                    Ok(crate::shell::Point { x, y })
                }
                _ => Err(bad(
                    format!("/samples/{i}"),
                    "a sample is [x, y], finite and within ±10,000,000 view pixels".into(),
                )),
            }
        })
        .collect()
}

fn accept_tree(stored: Option<&Rendered>, seq: Option<u64>, broadcast: u64) -> bool {
    match seq {
        Some(n) if n > broadcast => false,
        Some(n) => stored.and_then(|r| r.seq).is_none_or(|old| n >= old),
        None => true,
    }
}

/// The most samples a Record tool dots read takes: `anim.record.run`'s own ceiling (its schema; ruling F-99 item 8).
const RECORD_SAMPLES_MAX: usize = 100_000;

/// The remembered setting that holds the colour editor window's place.
const COLOUR_EDITOR_PLACE: &str = "colourEditor.window";

impl ExecutorHandle {
    /// Applies a sensor report from the desktop host (ADR-0021). Never blocks: the modal flag is shared at once, the
    /// rest is posted to the document thread and applied between requests.
    pub fn report_shell(&self, report: ShellReport) {
        if let Some(m) = &report.modal {
            *self.shell.modal.lock().unwrap_or_else(PoisonError::into_inner) = m.clone();
        }
        // The tree and its sequence are judged together, once, here; a refused tree is not posted.
        let mut report = report;
        let cleared = report.ui_tree_cleared == Some(true);
        if cleared {
            *self.shell.rendered.lock().unwrap_or_else(PoisonError::into_inner) = None;
            report.ui_tree = None;
        }
        if report.ui_tree.is_some() {
            let mut stored = self.shell.rendered.lock().unwrap_or_else(PoisonError::into_inner);
            if accept_tree(stored.as_ref(), report.rendered_seq, self.events_broadcast()) {
                // Vouched only when every float the kernel shows has its node (C41-R3-06).
                let floats = self.shell.floats.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let tree = report.ui_tree.as_ref().unwrap_or(&Value::Null);
                *stored = Some(Rendered { seq: vouched(report.rendered_seq, tree, &floats) });
            } else {
                report.ui_tree = None;
            }
        }
        // A sequence without a tree vouches for nothing.
        let tree_seq = report.rendered_seq.take();
        if let Some(a) = report.attached {
            self.shell.attached.store(a, Ordering::Release);
        }
        let shared = self.shell.clone();
        let _ = self.tx.send(crate::Request::Run(Box::new(move |core| {
            let Some(s) = core.session_mut() else { return };
            // `app.state.changed` follows a reported change of an `AppState` field (`modal`; 01 §12.3).
            let before = crate::run::observe(s);
            let sh = s.ui.shell_mut();
            if let Some(m) = report.modal {
                sh.sensors.modal = m;
            }
            if let Some(t) = report.text_focus {
                sh.sensors.text_focus = t;
            }
            if let Some(k) = report.text_field_kind {
                sh.sensors.text_field_kind = crate::keymap::FieldKind::from_report(&k);
            }
            if let Some(v) = report.focused_view {
                sh.sensors.focused_view = if v == "timeline" || v == "xsheet" { v } else { String::new() };
            }
            if let Some(d) = report.description {
                sh.sensors.description = d;
            }
            if let Some(p) = report.pointer {
                sh.sensors.pointer = p;
            }
            if let Some(a) = report.attached {
                sh.sensors.attached = a;
            }
            if let Some(m) = report.menu_bar.filter(Value::is_array) {
                sh.sensors.menu_bar = Some(m);
            }
            if let Some(w) = report.timeline_viewport.filter(|w| (1..=100_000).contains(w)) {
                s.timeline.viewport = Some(w);
            }
            if let Some(f) = report.presented_frame
                && s.timeline.playback.playing
            {
                s.timeline.playback.presented = Some(f);
            }
            if let Some(p) = report.pressed_panel {
                s.ui.focus_pressed(&p);
            }
            let sh = s.ui.shell_mut();
            if let Some(vp) = report.view_pointer
                && let Ok(v) = sh.view_mut(&vp.view_id)
            {
                v.pointer =
                    vp.at.filter(|a| a.iter().all(|c| c.is_finite())).map(|a| crate::shell::Point { x: a[0], y: a[1] });
            }
            if let Some(sizes) = report.view_sizes {
                for (id, size) in sizes {
                    if let Ok(v) = sh.view_mut(&id)
                        && size.width.is_finite()
                        && size.height.is_finite()
                        && size.width >= 1.0
                        && size.height >= 1.0
                    {
                        v.size = size;
                    }
                }
            }
            if let Some(screens) = report.screens.filter(|s| !s.is_empty()) {
                sh.screens = screens;
                let clamped = sh.clamp(sh.window);
                sh.window = clamped;
            }
            // The same order rule on the document thread, where reports posted from several threads may arrive out of
            // order: a newer tree is never replaced by an older one.
            if cleared {
                sh.sensors.ui_tree = None;
                sh.sensors.ui_tree_seq = None;
            }
            if let Some(tree) = report.ui_tree
                && accept_tree(Some(&Rendered { seq: sh.sensors.ui_tree_seq }), tree_seq, u64::MAX)
            {
                // A float the kernel shows that has no window node in the tree makes it unvouched, whatever the
                // windows that did report vouch for (round 3, C41-R3-06): the expected windows come from the
                // kernel's arrangement, not from how far the host has got in opening windows.
                let floats = visible_floats(&s.ui.panels());
                let seq = vouched(tree_seq, &tree, &floats);
                if seq != tree_seq {
                    let mut stored = shared.rendered.lock().unwrap_or_else(PoisonError::into_inner);
                    if stored.as_ref().is_some_and(|r| r.seq == tree_seq) {
                        *stored = Some(Rendered { seq: None });
                    }
                }
                let sh = s.ui.shell_mut();
                sh.sensors.ui_tree = Some(tree);
                sh.sensors.ui_tree_seq = seq;
            }
            if let Some(msg) = report.message_shown {
                let mut m = msg.as_object().cloned().unwrap_or_default();
                m.insert("source".into(), json!("user"));
                m.entry("suppressed").or_insert(json!(false));
                s.emit("ui.message.shown", Value::Object(m));
            }
            crate::run::Core::settle(s, &before);
        })));
    }

    /// An agent's Shift+F10 through the `key` tool, once the key's coexistence checks have passed (11 §6.4, §7.6; M5
    /// rulings E-48, E-52): the window opens the context menu of the control `target` names, or of its focused control,
    /// and the answer is what it did ([`AttachedIo::route_context_menu`]). Without a window nothing has a context menu:
    /// a named control is `view.notFound`, the focused one `{handled: false}`.
    #[must_use]
    pub fn context_menu(&self, origin: &crate::types::Origin, target: Option<String>) -> crate::types::Envelope {
        if let Some(io) = self.shell.attached_io()
            && let Some(env) = io.route_context_menu(target.as_deref(), origin, self.config.budget)
        {
            return env;
        }
        match target {
            Some(t) => crate::types::Envelope::error(
                CommandError::with_details(
                    "view.notFound",
                    format!("no window shows a control `{t}`"),
                    json!({ "view": t, "reason": "noControl", "pointer": "/view" }),
                ),
                None,
            ),
            None => crate::types::Envelope::ok(json!({ "handled": false, "reason": "noWindow" }), None),
        }
    }

    /// The window's thumbnails (04 §12.3; M5 ruling E-56): one short call on the document thread takes each drawing's
    /// current revision and an immutable snapshot (the document, the planar-map cache, the blobs); the answer is what
    /// the cache holds for those revisions and sizes, the rest queued for the worker, announced by the host-only notice
    /// `shell.thumbnailsReady` as each finishes. A read replaces the queue (work out of view is dropped). Not a command:
    /// agents keep the synchronous queries.
    ///
    /// # Errors
    /// `no.project`-like `command.disabled` when no project is open; `command.timeout` when the document thread does
    /// not answer within the budget.
    pub fn thumbnails_read(
        &self,
        items: Vec<crate::thumbnails::ThumbnailRequest>,
    ) -> Result<crate::thumbnails::ThumbnailRead, CommandError> {
        if items.len() > crate::thumbnails::MAX_READ_ITEMS {
            return Err(CommandError::with_details(
                tt_registry::codes::ARG_INVALID,
                format!(
                    "a thumbnail read asks for at most {} drawings (a screenful with margin); it asked for {}",
                    crate::thumbnails::MAX_READ_ITEMS,
                    items.len()
                ),
                json!({ "pointer": "/items", "allowed": { "maximum": crate::thumbnails::MAX_READ_ITEMS } }),
            ));
        }
        let snapshot = crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let s = core.session().ok_or_else(|| CommandError::internal("the session is unavailable"))?;
            let p = s.project.as_ref().ok_or_else(|| {
                CommandError::with_details(
                    tt_registry::codes::COMMAND_DISABLED,
                    "no project is open",
                    json!({ "reason": "noProject" }),
                )
            })?;
            Ok::<_, CommandError>(crate::thumbnails::Snapshot {
                doc: std::sync::Arc::new(p.doc.clone()),
                planar: s.planar.clone(),
                blobs: Some(std::sync::Arc::new(p.store.blobs.clone())),
                generation: p.generation,
            })
        })??;
        #[cfg(feature = "test-hooks")]
        crate::hooks::pause("thumbnails.afterSnapshot");
        Ok(self.thumbs.read(&items, &snapshot))
    }

    /// Where the colour editor's window was when it last closed, in this run or an earlier one (logical `x, y, width,
    /// height`), as a floating panel's place is remembered (M7 ruling G-25 item 12). The editor is not a panel, so no
    /// command sets its place: a host read of a value the host keeps with the remembered settings, never an agent's.
    #[must_use]
    pub fn colour_editor_place(&self) -> Option<[i64; 4]> {
        let stored = crate::Poster(self.tx.clone())
            .run(self.config.budget, |core| {
                core.session().and_then(|s| s.env.settings.last_used.get(COLOUR_EDITOR_PLACE).cloned())
            })
            .ok()??;
        serde_json::from_value::<[i64; 4]>(stored).ok().filter(|p| p[2] > 0 && p[3] > 0)
    }

    /// Keeps the colour editor's place for the next open and the next run ([`Self::colour_editor_place`]).
    pub fn remember_colour_editor_place(&self, place: [i64; 4]) {
        let _ = crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            if let Some(s) = core.session_mut() {
                s.env.apply(crate::cx::SettingsChange::LastUsed(COLOUR_EDITOR_PLACE.to_owned(), json!(place)));
            }
        });
    }

    /// The Exposure Sheet's view state for the window (M5 C5.2b): the display options, the panels' shown state and the
    /// column widths, as the host-only notice `shell.xsheetView` carries them on a change. A host read, not a command:
    /// agents read each part through the command that sets it.
    ///
    /// # Errors
    /// `command.timeout` when the document thread does not answer within the budget.
    pub fn xsheet_view(&self) -> Result<Value, CommandError> {
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let s = core.session().ok_or_else(|| CommandError::internal("the session is unavailable"))?;
            Ok::<_, CommandError>(crate::commands::xsheet_view::view_state_of(s))
        })?
    }

    /// The thumbnail cache's size in bytes and its number of thumbnails (tests of its bound).
    #[must_use]
    pub fn thumbnails_usage(&self) -> (usize, usize) {
        self.thumbs.usage()
    }

    /// The `pointer` tool (11 §7.6; M4 C4.2, design note 4): the events are grouped into gestures, each gesture's
    /// equivalent command ([`crate::gesture::to_command`]) is invoked with `origin`, all on the document thread as one
    /// request. The answer is the first refused command's envelope, else `{commands, hover}`.
    #[must_use]
    pub fn pointer(&self, origin: crate::types::Origin, request: Value) -> crate::types::Envelope {
        self.pointer_routed(origin, request, true)
    }

    /// The Text tool's input path (M4 C4.4b, design note 5 §4): typed text, an editing key, a paste or a cut into the
    /// edit session `origin` opened, as one document-thread request. The result is `{commands: [{commandId, params,
    /// envelope}], session}`; a refused command's error is the answer. `arg.missing` without a session, `ui.busy`
    /// while another origin's is open.
    pub fn text_input(&self, origin: crate::types::Origin, input: crate::text_edit::Input) -> crate::types::Envelope {
        let run = crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let rev = |core: &crate::run::Core| core.session().and_then(|s| s.project.as_ref()).map(|p| p.doc.document_rev());
            match crate::text_edit::input(core, &origin, input) {
                Ok(answered) => {
                    if let Some((_, _, e)) = answered.iter().find(|(_, _, e)| !e.is_ok()) {
                        return e.clone();
                    }
                    let commands: Vec<Value> = answered
                        .into_iter()
                        .map(|(c, p, e)| json!({ "commandId": c, "params": p, "envelope": e }))
                        .collect();
                    let session = core
                        .with_lent_session(|cx| {
                            cx.app().text_edit.as_ref().map(|s| {
                                json!({ "drawingId": s.drawing, "textId": s.text, "anchor": s.anchor, "caret": s.caret })
                            })
                        })
                        .flatten();
                    crate::types::Envelope::ok(json!({ "commands": commands, "session": session }), rev(core))
                }
                Err(e) => crate::types::Envelope::error(e, rev(core)),
            }
        });
        run.unwrap_or_else(|e| crate::types::Envelope::error(e, None))
    }

    /// The edit session open now, `{drawingId, textId, origin, anchor, caret, viewId}` (design note 5 §4): the `key`
    /// tool routes editing keys of the session's origin to the input path; the desktop host reads it for its notice.
    ///
    /// # Errors
    /// `command.timeout` when the document thread does not answer within the budget.
    pub fn text_session(&self) -> Result<Option<Value>, CommandError> {
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            Ok(core
                .with_lent_session(|cx| {
                    cx.app().text_edit.as_ref().map(|s| {
                        json!({ "drawingId": s.drawing, "textId": s.text, "origin": s.origin, "anchor": s.anchor,
                                "caret": s.caret, "viewId": s.view_id })
                    })
                })
                .flatten())
        })?
    }

    /// A key sequence in the keymap's canonical form (`Shift+Left`, `Primary+A`), as the dispatch compares it.
    ///
    /// # Errors
    /// `keymap.invalidSequence` and `keymap.reservedKey` for a malformed sequence.
    pub fn canonical_keys(keys: &str) -> Result<String, CommandError> {
        Ok(crate::keymap::parse(keys, crate::keymap::Platform::current())?.canonical())
    }

    /// The command and parameters a `pointer` request's `tool` runs first in `view` (SI-148): a scene tool id in a Camera
    /// view selects the scene tool (`anim.tool.set`), any other id the drawing tool (`tool.active.set`). The desktop host
    /// runs it before it routes an agent's gesture to the window showing the view, as the gesture driver does.
    ///
    /// # Errors
    /// `command.timeout` when the document thread does not answer within the budget.
    pub fn gesture_tool_choice(&self, view: &str, tool: &str) -> Result<(String, Value), CommandError> {
        let (view, tool) = (view.to_owned(), tool.to_owned());
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let s = core.session().ok_or_else(|| CommandError::internal("the session is unavailable"))?;
            let (command, params) = crate::gesture::tool_choice_in(&s.ui, &view, &tool);
            Ok((command.to_owned(), params))
        })?
    }

    /// [`ExecutorHandle::pointer`] for a gesture a window played (attached mode, design note 2 §6): never routed again.
    #[must_use]
    pub fn pointer_in_window(&self, origin: crate::types::Origin, request: Value) -> crate::types::Envelope {
        self.pointer_routed(origin, request, false)
    }

    /// A Timeline gesture of the window (M5 C5.1; the timing-gesture interpreter, rulings E-7 and E-10): `{phase:
    /// "press", layout, sample}` answers the grab and what is under it; `{phase: "release", grabId, samples}` runs the
    /// gesture's commands as `origin` and answers them with their envelopes, or its cancellation
    /// (`timeline.targetChanged`) when what it acts on changed since the press; `{phase: "abort", grabId}` drops the
    /// grab. Never blocks past the budget.
    ///
    /// # Errors
    /// `arg.invalid` for a malformed request; `project.none`; `command.timeout`.
    pub fn timing_gesture(&self, origin: crate::types::Origin, request: Value) -> Result<Value, CommandError> {
        let req: crate::timing_gesture::Request = serde_json::from_value(request).map_err(|e| {
            CommandError::with_details(tt_registry::codes::ARG_INVALID, e.to_string(), json!({ "pointer": "" }))
        })?;
        crate::Poster(self.tx.clone())
            .run(self.config.budget, move |core| crate::timing_gesture::run(core, &origin, req))?
    }

    /// The headless replay of a Timeline gesture (ruling E-7): the plan the interpreter makes for `samples` with
    /// `layout` against the present state, run as `origin` when `execute`.
    ///
    /// # Errors
    /// `arg.invalid` for a malformed layout or sample; `project.none`; `command.timeout`.
    pub fn timing_replay(
        &self,
        origin: crate::types::Origin,
        layout: Value,
        samples: Value,
        execute: bool,
    ) -> Result<Value, CommandError> {
        let bad = |e: serde_json::Error| {
            CommandError::with_details(tt_registry::codes::ARG_INVALID, e.to_string(), json!({ "pointer": "" }))
        };
        let g: crate::timing_gesture::GestureLayout = serde_json::from_value(layout).map_err(bad)?;
        let s: Vec<crate::timing_gesture::Sample> = serde_json::from_value(samples).map_err(bad)?;
        crate::Poster(self.tx.clone())
            .run(self.config.budget, move |core| crate::timing_gesture::replay(core, &origin, &g, &s, execute))?
    }

    /// Installs (or removes) attached mode's routes (M4 C4.2b): only the desktop host calls this.
    pub fn set_attached_io(&self, io: Option<Arc<dyn AttachedIo>>) {
        *self.shell.attached_io.lock().unwrap_or_else(PoisonError::into_inner) = io;
    }

    fn pointer_routed(&self, origin: crate::types::Origin, request: Value, route: bool) -> crate::types::Envelope {
        self.pointer_routed_grab(origin, request, route, None)
    }

    /// [`ExecutorHandle::pointer_in_window`] for a scene-view gesture whose press the window recorded with
    /// [`ExecutorHandle::scene_press`] (design note 2 §7): the gesture acts on what the press found.
    #[must_use]
    pub fn pointer_in_window_grab(
        &self,
        origin: crate::types::Origin,
        request: Value,
        grab: Option<u64>,
    ) -> crate::types::Envelope {
        self.pointer_routed_grab(origin, request, false, grab)
    }

    /// A press in a scene view (design note 2 §7; M6 C6.1): `{view, x, y, modifiers}` in view pixels. The kernel records
    /// what the press grabs and the targets' state, and answers `{grabId, grab}`; the window sends the gesture at its
    /// release with the grab id (`pointer_in_window_grab`). `scene_abort` drops it (Escape, lost capture). Never
    /// blocks past the budget.
    ///
    /// # Errors
    /// `arg.invalid` for a malformed request; `project.none`; the mapping's refusals; `command.timeout`.
    pub fn scene_press(&self, request: Value) -> Result<Value, CommandError> {
        let bad = |m: String| CommandError::with_details(tt_registry::codes::ARG_INVALID, m, json!({ "pointer": "" }));
        let view =
            request.get("view").and_then(Value::as_str).ok_or_else(|| bad("`view` is required".into()))?.to_owned();
        let x = request.get("x").and_then(Value::as_f64).ok_or_else(|| bad("`x` is required".into()))?;
        let y = request.get("y").and_then(Value::as_f64).ok_or_else(|| bad("`y` is required".into()))?;
        if !(x.is_finite()
            && y.is_finite()
            && x.abs() <= crate::gesture::MAX_COORD
            && y.abs() <= crate::gesture::MAX_COORD)
        {
            return Err(bad("the press must be within ±10,000,000 view pixels".into()));
        }
        let mods: Vec<crate::gesture::Modifier> =
            request.get("modifiers").and_then(|m| serde_json::from_value(m.clone()).ok()).unwrap_or_default();
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let mods = crate::gesture::Mods::of(&mods);
            let stored = core.session().map(|s| s.ui.shell().scene_tool.clone()).unwrap_or_default();
            let tool = crate::scene_gesture::acting_tool(&stored, mods).to_owned();
            let rec = core
                .with_lent_session(|cx| crate::scene_gesture::press(cx, &view, crate::shell::Point { x, y }, &tool))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let grab = rec.grab.to_json();
            let id = crate::gesture::store_press(core, rec).ok_or_else(crate::cx::no_project)?;
            Ok(json!({ "grabId": id, "tool": tool, "grab": grab }))
        })?
    }

    /// A press of the Edit Texture tool in a Drawing or Camera view (design note M7-design-edit-texture §3): `{view, x,
    /// y, modifiers?}` in view pixels. The kernel records the manipulated object, its colour, kind and matrix, the
    /// handle under the press and what a click there selects, and answers `{grabId, handle, objectId}` (`handle` and
    /// `objectId` `null` off the manipulator); the window sends the gesture at its release with the grab id
    /// (`pointer_in_window_grab`). `scene_abort` drops it. Never blocks past the budget.
    ///
    /// # Errors
    /// `arg.invalid` for a malformed request; `project.none`; the view's refusals; `command.timeout`.
    pub fn fill_press(&self, request: Value) -> Result<Value, CommandError> {
        let bad = |m: String| CommandError::with_details(tt_registry::codes::ARG_INVALID, m, json!({ "pointer": "" }));
        let view =
            request.get("view").and_then(Value::as_str).ok_or_else(|| bad("`view` is required".into()))?.to_owned();
        let x = request.get("x").and_then(Value::as_f64).ok_or_else(|| bad("`x` is required".into()))?;
        let y = request.get("y").and_then(Value::as_f64).ok_or_else(|| bad("`y` is required".into()))?;
        if !(x.is_finite()
            && y.is_finite()
            && x.abs() <= crate::gesture::MAX_COORD
            && y.abs() <= crate::gesture::MAX_COORD)
        {
            return Err(bad("the press must be within ±10,000,000 view pixels".into()));
        }
        let mods: Vec<crate::gesture::Modifier> = match request.get("modifiers") {
            None | Some(Value::Null) => Vec::new(),
            Some(m) => serde_json::from_value(m.clone()).map_err(|e| {
                CommandError::with_details(
                    tt_registry::codes::ARG_INVALID,
                    format!("`modifiers`: {e}"),
                    json!({ "pointer": "/modifiers" }),
                )
            })?,
        };
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let mods = crate::gesture::Mods::of(&mods);
            let at = crate::shell::Point { x, y };
            let rec = core
                .with_lent_session(|cx| crate::fill_gesture::press_in_view(cx, &view, at, mods))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let handle = rec.handle.map_or(Value::Null, crate::fill_gesture::FillHandle::to_json);
            let object = rec.shown.as_ref().filter(|_| rec.handle.is_some()).map(|s| s.object.clone());
            let s = core.session_mut().ok_or_else(crate::cx::no_project)?;
            let t = &mut s.timeline;
            t.scene_grab_seq = t.scene_grab_seq.wrapping_add(1);
            let id = t.scene_grab_seq;
            t.fill_grabs.insert(id, rec);
            while t.fill_grabs.len() > crate::fill_gesture::MAX_GRABS {
                let Some(oldest) = t.fill_grabs.keys().next().copied() else { break };
                t.fill_grabs.remove(&oldest);
            }
            Ok(json!({ "grabId": id, "handle": handle, "objectId": object }))
        })?
    }

    /// The Edit Texture tool's drag preview (design note M7-design-edit-texture §2; rulings F-62, F-131): `{view, grabId,
    /// x, y, samples?}` answers `{commandId, matrix}`: the command a release at `{x, y}` would send (`null` for none)
    /// and the manipulated object's matrix after it. The release's own command runs as a dry run and the matrix is read
    /// from its staged document, so the committed matrix equals the last preview; nothing is committed. `samples` are
    /// the stroke's view points since the press, for the click rule (ruling F-137 item 4). An unknown grab or a changed
    /// target refuses `gesture.targetChanged`, as a release would.
    ///
    /// # Errors
    /// `arg.invalid`, `gesture.targetChanged`, the command's own refusals, `command.timeout`.
    pub fn fill_preview(&self, request: Value) -> Result<Value, CommandError> {
        let bad = |m: String| CommandError::with_details(tt_registry::codes::ARG_INVALID, m, json!({ "pointer": "" }));
        let grab = request.get("grabId").and_then(Value::as_u64).ok_or_else(|| bad("`grabId` is required".into()))?;
        let x = request.get("x").and_then(Value::as_f64).ok_or_else(|| bad("`x` is required".into()))?;
        let y = request.get("y").and_then(Value::as_f64).ok_or_else(|| bad("`y` is required".into()))?;
        if !(x.is_finite()
            && y.is_finite()
            && x.abs() <= crate::gesture::MAX_COORD
            && y.abs() <= crate::gesture::MAX_COORD)
        {
            return Err(bad("the point must be within ±10,000,000 view pixels".into()));
        }
        let samples = preview_samples(request.get("samples"))?;
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let to = crate::shell::Point { x, y };
            let press = core
                .with_lent_session(|cx| crate::fill_gesture::grab(cx, grab))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let click = crate::gesture::is_click_path(
                std::iter::once(press.at).chain(samples.iter().copied()).chain(std::iter::once(to)),
            );
            let built = core
                .with_lent_session(|cx| crate::fill_gesture::release(cx, &press, to, click))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let shown = press.shown.clone();
            let held = shown.as_ref().map_or(Value::Null, |s| json!(s.matrix));
            let Some((command, params)) = built.filter(|(c, _)| c == "colour.fillMapping.set") else {
                return Ok(json!({ "commandId": Value::Null, "matrix": held }));
            };
            let entry = core
                .registry()
                .get(&command)
                .copied()
                .ok_or_else(|| CommandError::internal(format!("unregistered command `{command}`")))?;
            let env = core.run_staged(&crate::types::Origin::User, &command, entry.id(), "preview", true, |cx| {
                crate::run::run_step(cx, &entry, params, &crate::types::InvokeOptions::default())?;
                let m = shown.as_ref().and_then(|s| {
                    let doc = cx.document().ok()?;
                    let d = doc.drawing(&s.drawing)?;
                    crate::commands::colour_edit::mapped_object(cx, d, &s.object).map(|o| o.3)
                });
                Ok(json!({ "commandId": command, "matrix": m }))
            });
            match env.error {
                Some(e) => Err(e),
                None => Ok(env.result.unwrap_or(Value::Null)),
            }
        })?
    }

    /// The Motion tool's drag preview (ruling F-62; design note 6 §2): `{view, grabId, x, y}` answers `{path}`, the
    /// dragged motion point's node's path as the scene answer would draw it after a release at `{x, y}`. The release's
    /// own command runs as a dry run and the path is drawn from its staged document, so the committed path equals the
    /// last preview; nothing is committed. A press that is no Motion tool point drag refuses `arg.invalid`; an unknown
    /// grab, `gesture.targetChanged` (`reason: "unknownGrab"`), as a release would.
    ///
    /// `{view, set}` instead (the motion point page's sliders, design note 10 §4): `set` is `anim.path.point.set`'s
    /// parameters, run as a dry run; the answer is the path of the first point's node as it would be drawn after it.
    ///
    /// # Errors
    /// `arg.invalid`, `gesture.targetChanged`, the command's own refusals, `command.timeout`.
    pub fn scene_path_preview(&self, request: Value) -> Result<Value, CommandError> {
        let bad = |m: String| CommandError::with_details(tt_registry::codes::ARG_INVALID, m, json!({ "pointer": "" }));
        let view =
            request.get("view").and_then(Value::as_str).ok_or_else(|| bad("`view` is required".into()))?.to_owned();
        if let Some(set) = request.get("set") {
            let set = set.as_object().cloned().ok_or_else(|| bad("`set` is an object".into()))?;
            return self.point_set_preview(view, set);
        }
        let grab = request.get("grabId").and_then(Value::as_u64).ok_or_else(|| bad("`grabId` is required".into()))?;
        let x = request.get("x").and_then(Value::as_f64).ok_or_else(|| bad("`x` is required".into()))?;
        let y = request.get("y").and_then(Value::as_f64).ok_or_else(|| bad("`y` is required".into()))?;
        if !(x.is_finite()
            && y.is_finite()
            && x.abs() <= crate::gesture::MAX_COORD
            && y.abs() <= crate::gesture::MAX_COORD)
        {
            return Err(bad("the point must be within ±10,000,000 view pixels".into()));
        }
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let press = core.session().and_then(|s| s.timeline.scene_grabs.get(&grab).cloned()).ok_or_else(|| {
                CommandError::with_details(
                    "gesture.targetChanged",
                    "the gesture's press is no longer known (it was cancelled, newer presses replaced it, or the engine restarted)",
                    json!({ "reason": "unknownGrab", "grabId": grab }),
                )
            })?;
            let built = core
                .with_lent_session(|cx| crate::scene_gesture::motion_point_drag(cx, &press, crate::shell::Point { x, y }))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let Some((node, (command, params))) = built else {
                return Err(bad("the path preview reads a Motion tool drag of a motion point".into()));
            };
            let entry = core
                .registry()
                .get(&command)
                .copied()
                .ok_or_else(|| CommandError::internal(format!("unregistered command `{command}`")))?;
            let mapping = press.mapping.clone();
            let env = core.run_staged(&crate::types::Origin::User, &command, entry.id(), "preview", true, |cx| {
                crate::run::run_step(cx, &entry, params, &crate::types::InvokeOptions::default())?;
                let size = cx.ui().shell().view(&view)?.size;
                let path = crate::scene_overlay::path_of_node(cx, &mapping, [size.width, size.height], &node)?;
                Ok(json!({ "path": path }))
            });
            match env.error {
                Some(e) => Err(e),
                None => Ok(env.result.unwrap_or(Value::Null)),
            }
        })?
    }

    /// The value a drag on an effect's control holds before its release (M7 C7.2b; design note 5 §2): `{effectId, frame,
    /// values}` for a parameter, `{effectId, frame, transform}` (the parameters of `fx.dropShadow.transform.set` but for
    /// the effect) or `{effectId, frame, matrix}` for a shadow's place, or `null` to drop it. The Camera view's
    /// scene answer shows the document as the release would leave it until the release, a change of the effect by
    /// anyone, an undo or a redo, or another frame, scene or project; no other read sees it, and nothing is committed.
    /// Answers `{held}`.
    ///
    /// `{effectId, frame, press: true}` is the drag's press (ruling G-46 item 1): it keeps the effect as it is and
    /// answers `{held: false, press}`, the number the release names beside its call
    /// ([`crate::InvokeOptions::effect_press`]). No value sent later moves what it is compared with.
    ///
    /// # Errors
    /// `arg.invalid`; `gesture.targetChanged` (`reason: "frame"`) when the current frame is another; the command's own
    /// refusals, after which nothing is held; `command.timeout`.
    pub fn fx_preview(&self, request: Value) -> Result<Value, CommandError> {
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| core.hold_effect(&request))?
    }

    /// The final renderer's picture of a Camera view, for a canvas that cannot draw the effects itself (M7 design note 5
    /// §7.4; `docs/canvas-format.md` §24.6). The list is taken on the document thread, the held value of
    /// [`Self::fx_preview`] in it; the pixels are made while this caller waits. A newer request of the same view ends
    /// this one.
    ///
    /// # Errors
    /// `arg.invalid`, `view.notFound`; `canvas.stale` when the view has asked again; the renderer's `limit.exceeded`;
    /// `command.timeout`.
    pub fn canvas_picture(&self, request: crate::PictureRequest) -> Result<crate::ViewPicture, CommandError> {
        let turn = self.pictures.newest(&request.view_id);
        self.drawn_for_a_view("canvas_picture", &turn, move |core| core.plan_view_picture(&request))
    }

    /// The effect preview's kept picture of a frame of the current scene (M7 design note 7 §8; `docs/canvas-format.md`
    /// §25.9): what `fx.preview.frame.get` gives an agent, not encoded. Nothing is rendered for it.
    ///
    /// # Errors
    /// `project.none`; `fx.valueAboveMaximum`, `fx.valueBelowMinimum` for the frame; `fx.previewSizeUnavailable`;
    /// `command.timeout`.
    pub fn preview_picture(&self, request: crate::KeptRequest) -> Result<crate::KeptPicture, CommandError> {
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            core.with_lent_session(|cx| crate::commands::fx_preview::kept_picture(cx, &request))
                .unwrap_or_else(|| Err(crate::cx::no_project()))
        })?
    }

    /// The places of the particles a Camera view shows (M7 design note 7 §3.2; `docs/canvas-format.md` §25.2): those of
    /// its last scene answer's blocks, or of the one before it, by their stamps. The blocks are stepped while this
    /// caller waits, off the document thread. A newer request of the same view ends this one.
    ///
    /// # Errors
    /// `arg.invalid`; `canvas.stale` when the view shows other particles or has asked again; `limit.exceeded` past
    /// [`crate::particle_view::MAX_PLACES`]; `command.timeout`.
    pub fn canvas_particles(
        &self,
        request: crate::particle_view::PlacesRequest,
    ) -> Result<crate::particle_view::Places, CommandError> {
        let turn = self.pictures.newest(&format!("particles of {}", request.view_id));
        self.drawn_for_a_view("canvas_particles", &turn, move |core| core.plan_places(&request))
    }

    /// The pictures of a particle block's sprites for a Camera view (M7 design note 7 §4.2; `docs/canvas-format.md`
    /// §25.6): the artwork of a block of its last scene answer, or of the one before it, drawn by the final renderer
    /// while this caller waits. A newer request of the view for the same artwork ends this one.
    ///
    /// # Errors
    /// `arg.invalid`; `canvas.stale` when the view shows other particles or has asked again; `limit.exceeded` when the
    /// sprites need more than the bytes asked for at any scale, and the renderer's; `command.timeout`.
    pub fn canvas_sprites(
        &self,
        request: crate::sprite_view::SpritesRequest,
    ) -> Result<crate::sprite_view::SpriteSheet, CommandError> {
        let turn = self.pictures.newest(&format!("sprites {} of {}", request.sprites, request.view_id));
        self.drawn_for_a_view("canvas_sprites", &turn, move |core| core.plan_sprites(&request))
    }

    /// Work planned on the document thread and done while this caller waits, until a newer request of the view.
    fn drawn_for_a_view<T: 'static>(
        &self,
        what: &'static str,
        turn: &crate::offload::Turn<'_>,
        plan: impl FnOnce(&mut crate::run::Core) -> Result<crate::offload::Planned, CommandError> + Send + 'static,
    ) -> Result<T, CommandError> {
        let deadline = Instant::now() + self.config.budget;
        let planned = crate::Poster(self.tx.clone()).run(self.config.budget, plan)??;
        match self.pictures.work(what, planned, deadline, &|| turn.is_over()) {
            Ok(made) => made.take(),
            Err(crate::offload::Stopped::Timeout) => Err(crate::timeout(what, self.config.budget)),
            Err(crate::offload::Stopped::Cancelled) => {
                Err(CommandError::with_details("canvas.stale", "the view has asked for a newer picture", json!({})))
            }
        }
    }

    /// A bone tool's drag preview (design note 13 §11; ruling F-131 item 1): `{view, grabId, x, y, modifiers?,
    /// samples?}` answers `{documentRev, bones, furniture, skins, skeletons, selectionBoxes, selectionUnion, outlines}`
    /// ([`crate::canvas::bone_preview_kept`]; the last three design note 13 §12) as the
    /// Camera view would show them after a release at `{x, y}`. The release's own commands run as one dry run and the
    /// answer is read from its staged document, so the committed result equals the last preview; nothing is committed
    /// and no skin job starts. `samples` (`[[x, y], ...]`, at most [`crate::gesture::MAX_EVENTS`]) are the stroke's view
    /// points since the press: the release's click rule reads them with the press and the point (ruling F-137 item 4),
    /// and a click, like any drag that would send nothing, answers the view as it is. A press that is no bone drag
    /// refuses `arg.invalid`; an unknown grab, `gesture.targetChanged` (`reason: "unknownGrab"`), as a release would.
    ///
    /// # Errors
    /// `arg.invalid`, `gesture.targetChanged`, the commands' own refusals, `command.timeout`.
    pub fn scene_bone_preview(&self, request: Value) -> Result<Value, CommandError> {
        let bad = |m: String| CommandError::with_details(tt_registry::codes::ARG_INVALID, m, json!({ "pointer": "" }));
        let view =
            request.get("view").and_then(Value::as_str).ok_or_else(|| bad("`view` is required".into()))?.to_owned();
        let grab = request.get("grabId").and_then(Value::as_u64).ok_or_else(|| bad("`grabId` is required".into()))?;
        let x = request.get("x").and_then(Value::as_f64).ok_or_else(|| bad("`x` is required".into()))?;
        let y = request.get("y").and_then(Value::as_f64).ok_or_else(|| bad("`y` is required".into()))?;
        if !(x.is_finite()
            && y.is_finite()
            && x.abs() <= crate::gesture::MAX_COORD
            && y.abs() <= crate::gesture::MAX_COORD)
        {
            return Err(bad("the point must be within ±10,000,000 view pixels".into()));
        }
        let mods: Vec<crate::gesture::Modifier> = match request.get("modifiers") {
            None | Some(Value::Null) => Vec::new(),
            Some(m) => serde_json::from_value(m.clone()).map_err(|e| {
                CommandError::with_details(
                    tt_registry::codes::ARG_INVALID,
                    format!("`modifiers`: {e}"),
                    json!({ "pointer": "/modifiers" }),
                )
            })?,
        };
        let samples = preview_samples(request.get("samples"))?;
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let mods = crate::gesture::Mods::of(&mods);
            let press = core.session().and_then(|s| s.timeline.scene_grabs.get(&grab).cloned()).ok_or_else(|| {
                CommandError::with_details(
                    "gesture.targetChanged",
                    "the gesture's press is no longer known (it was cancelled, newer presses replaced it, or the engine restarted)",
                    json!({ "reason": "unknownGrab", "grabId": grab }),
                )
            })?;
            let to = crate::shell::Point { x, y };
            // The release's click rule over the press, the stroke so far and the point (ruling F-137 item 4).
            let is_click = crate::gesture::is_click_path(
                std::iter::once(press.at).chain(samples.iter().copied()).chain(std::iter::once(to)),
            );
            let built = core
                .with_lent_session(|cx| crate::scene_gesture::bone_drag(cx, &press, to, mods, is_click))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let Some(commands) = built else {
                return Err(bad("the bone preview reads a bone tool's drag in the Camera view".into()));
            };
            if commands.is_empty() {
                return core
                    .with_lent_session(|cx| crate::canvas::bone_preview(cx, &view))
                    .unwrap_or_else(|| Err(crate::cx::no_project()));
            }
            let mut steps = Vec::with_capacity(commands.len());
            for (command, params) in commands {
                let entry = core
                    .registry()
                    .get(&command)
                    .copied()
                    .ok_or_else(|| CommandError::internal(format!("unregistered command `{command}`")))?;
                steps.push((entry, params));
            }
            let (first, id) = match steps.first() {
                Some((e, _)) => (e.id().to_owned(), e.id()),
                None => return Err(CommandError::internal("no step to preview")),
            };
            let mut kept = Vec::new();
            let env = core.run_staged(&crate::types::Origin::User, &first, id, "preview", true, |cx| {
                for (entry, params) in steps {
                    crate::run::run_step(cx, &entry, params, &crate::types::InvokeOptions::default())?;
                }
                let (answer, outlines) = crate::canvas::bone_preview_kept(cx, &view)?;
                kept = outlines;
                Ok(answer)
            });
            match env.error {
                Some(e) => Err(e),
                None => {
                    // The previewed outline poses, for the window's loads at them (design note 13 §12).
                    if let Some(s) = core.session_mut() {
                        for k in kept {
                            let poses = s.outline_previews.entry(k.element.clone()).or_default();
                            poses.retain(|p| p.pose != k.pose);
                            poses.push_back(k);
                            while poses.len() > crate::canvas::OUTLINE_PREVIEWS {
                                poses.pop_front();
                            }
                        }
                    }
                    Ok(env.result.unwrap_or(Value::Null))
                }
            }
        })?
    }

    /// The motion point page's read (design note 10 §2, §4): `{pointIds?}` answers `{points}`, the selected motion
    /// points (the `functionEditor` context's, or `pointIds`) with their node, values and, for a keyframe, the node's
    /// rotation, scale and pivot at its frame. Nothing is changed.
    ///
    /// # Errors
    /// `arg.invalid`; `anim.notFound` for a named id that is no motion point; `command.timeout`.
    pub fn motion_points(&self, request: Value) -> Result<Value, CommandError> {
        let ids: Option<Vec<String>> = match request.get("pointIds") {
            None | Some(Value::Null) => None,
            Some(v) => Some(serde_json::from_value(v.clone()).map_err(|e| {
                CommandError::with_details(
                    tt_registry::codes::ARG_INVALID,
                    format!("`pointIds`: {e}"),
                    json!({ "pointer": "/pointIds" }),
                )
            })?),
        };
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            core.with_lent_session(|cx| crate::commands::anim_path::motion_points_page(cx, ids))
                .unwrap_or_else(|| Err(crate::cx::no_project()))
        })?
    }

    /// The page of a particle effect (design note reviews/M7-design-particles-window.md §6.1): `{effectId, frame?}`
    /// answers the block at the frame or the nearest, its values there and what stands beside it. Nothing is changed and
    /// no block is stepped.
    ///
    /// # Errors
    /// `arg.invalid`; `fx.notFound`, `fx.wrongType`; `command.timeout`.
    pub fn effect_page(&self, request: Value) -> Result<Value, CommandError> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        struct Ask {
            effect_id: String,
            #[serde(default)]
            frame: Option<i64>,
        }
        let ask: Ask = serde_json::from_value(request).map_err(|e| {
            CommandError::with_details(
                tt_registry::codes::ARG_INVALID,
                format!("an effect's page: {e}"),
                json!({ "pointer": "" }),
            )
        })?;
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            core.with_lent_session(|cx| crate::commands::fx_block_page::page(cx, &ask.effect_id, ask.frame))
                .unwrap_or_else(|| Err(crate::cx::no_project()))
        })?
    }

    /// `scene_path_preview`'s set form: `anim.path.point.set {..set}` as a dry run, the first point's node's path in view
    /// `view` from the staged document.
    fn point_set_preview(&self, view: String, set: serde_json::Map<String, Value>) -> Result<Value, CommandError> {
        let first = set
            .get("pointIds")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                CommandError::with_details(
                    tt_registry::codes::ARG_INVALID,
                    "`set.pointIds` names no motion point",
                    json!({ "pointer": "/set/pointIds" }),
                )
            })?;
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let (node, mapping) = core
                .with_lent_session(|cx| {
                    let doc = cx.document()?.clone();
                    let (node, _) = crate::commands::anim_path::point_ref(cx, &doc, &first)?;
                    let w = cx.ui().shell().view(&view)?.clone();
                    Ok((node, crate::scene_mapping::of(cx, &w)?))
                })
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let command = "anim.path.point.set";
            let entry = core
                .registry()
                .get(command)
                .copied()
                .ok_or_else(|| CommandError::internal(format!("unregistered command `{command}`")))?;
            let env = core.run_staged(&crate::types::Origin::User, command, entry.id(), "preview", true, |cx| {
                crate::run::run_step(cx, &entry, Value::Object(set), &crate::types::InvokeOptions::default())?;
                let size = cx.ui().shell().view(&view)?.size;
                let path = crate::scene_overlay::path_of_node(cx, &mapping, [size.width, size.height], &node)?;
                Ok(json!({ "path": path }))
            });
            match env.error {
                Some(e) => Err(e),
                None => Ok(env.result.unwrap_or(Value::Null)),
            }
        })?
    }

    /// The function editor's plot (ruling F-33; design note 6 §5): `{width, height}` for the editor's node, channel and
    /// projection, or with `nodeId`, `channel` (and `projection`, `frames: [from, to]`) for another reading; it answers
    /// the curve sampled once a pixel column, the key points with their handles, the control points of a path projection,
    /// the current frame and the rulers, in plot pixels. With `preview` (`anim.function.key.set`'s parameters but the
    /// node and channel: `frame`, `newFrame`, `value`, `left`, `right`) it answers the plot as if that edit were made: the
    /// command runs as a dry run and the plot is read from its staged document, so a drag previews through this read and
    /// the committed curve equals the last preview. Nothing is committed.
    ///
    /// # Errors
    /// `arg.invalid`; `anim.notFound` when the editor shows nothing; the reads' and the previewed command's refusals;
    /// `command.timeout`.
    pub fn function_plot(&self, request: Value) -> Result<Value, CommandError> {
        let req: crate::commands::function_editor::PlotRequest = serde_json::from_value(request).map_err(|e| {
            CommandError::with_details(tt_registry::codes::ARG_INVALID, e.to_string(), json!({ "pointer": "" }))
        })?;
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let preview = core
                .with_lent_session(|cx| crate::commands::function_editor::preview_command(cx, &req))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            // Ruling F-85 (c): a plain read (no preview) is read from the session as it is, outside a staged run; the
            // staging is for the preview's dry run only.
            let Some((command, params)) = preview else {
                return core
                    .with_lent_session(|cx| crate::commands::function_editor::plot(cx, &req))
                    .unwrap_or_else(|| Err(crate::cx::no_project()));
            };
            let entry = core
                .registry()
                .get(command)
                .copied()
                .ok_or_else(|| CommandError::internal(format!("unregistered command `{command}`")))?;
            let env = core.run_staged(&crate::types::Origin::User, command, entry.id(), "plot", true, |cx| {
                crate::run::run_step(cx, &entry, params, &crate::types::InvokeOptions::default())?;
                crate::commands::function_editor::plot(cx, &req)
            });
            match env.error {
                Some(e) => Err(e),
                None => Ok(env.result.unwrap_or(Value::Null)),
            }
        })?
    }

    /// The Record tool's dots (ruling F-34; design note 7 §4; at most [`RECORD_SAMPLES_MAX`] samples, F-99 item 8): `{view, grabId, samples: [{t, x, y}]}` (seconds from the
    /// press, view pixels) answers `{dots: [{frame, at}]}`, one dot per frame the release would key: 05 §14.4 step 1's
    /// resampling at the scene's frame rate × the stored capture speed, from the press's frame, at the pointer's view
    /// position at each recorded time. A press that is not a Record tool recording refuses `arg.invalid`; an unknown
    /// grab, `gesture.targetChanged` (`reason: "unknownGrab"`), as a release would.
    ///
    /// # Errors
    /// `arg.invalid`, `anim.samplesInvalid`, `gesture.targetChanged`, `command.timeout`.
    pub fn record_dots(&self, request: Value) -> Result<Value, CommandError> {
        let bad = |m: String| CommandError::with_details(tt_registry::codes::ARG_INVALID, m, json!({ "pointer": "" }));
        let grab = request.get("grabId").and_then(Value::as_u64).ok_or_else(|| bad("`grabId` is required".into()))?;
        let list =
            request.get("samples").and_then(Value::as_array).ok_or_else(|| bad("`samples` is required".into()))?;
        // Ruling F-99 item 8: the ceiling `anim.record.run` gives its own samples (its schema's 100,000), so the dots
        // read never takes more than the release could commit.
        if list.len() > RECORD_SAMPLES_MAX {
            return Err(bad(format!("at most {RECORD_SAMPLES_MAX} samples (anim.record.run's ceiling)")));
        }
        let samples: Vec<(f64, f64, f64)> = list
            .iter()
            .map(|s| -> Option<(f64, f64, f64)> {
                Some((s.get("t")?.as_f64()?, s.get("x")?.as_f64()?, s.get("y")?.as_f64()?))
            })
            .collect::<Option<_>>()
            .ok_or_else(|| bad("each sample is {t, x, y}".into()))?;
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let press = core.session().and_then(|s| s.timeline.scene_grabs.get(&grab).cloned()).ok_or_else(|| {
                CommandError::with_details(
                    "gesture.targetChanged",
                    "the gesture's press is no longer known (it was cancelled, newer presses replaced it, or the engine restarted)",
                    json!({ "reason": "unknownGrab", "grabId": grab }),
                )
            })?;
            if press.tool != crate::scene_gesture::SCENE_RECORD || crate::scene_gesture::record_kind(&press).is_none() {
                return Err(bad("the dots read a Record tool recording".into()));
            }
            let rate = core
                .with_lent_session(|cx| -> Result<f64, CommandError> {
                    Ok(*cx.document()?.project().frame_rate() * cx.ui().drawing().recording.capture_speed)
                })
                .unwrap_or_else(|| Err(crate::cx::no_project()))?;
            let first = press.mapping.frame();
            let points = crate::commands::anim_record::resampled(&samples, rate)?;
            let dots: Vec<Value> = points
                .iter()
                .enumerate()
                .map(|(k, p)| json!({ "frame": u64::from(first) + k as u64, "at": [p[0], p[1]] }))
                .collect();
            Ok(json!({ "dots": dots }))
        })?
    }

    /// Drops a scene press (Escape, a lost capture, an engine restart: nothing runs; design note 2 §7).
    ///
    /// # Errors
    /// `command.timeout`.
    pub fn scene_abort(&self, grab: u64) -> Result<(), CommandError> {
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            if let Some(s) = core.session_mut() {
                s.timeline.scene_grabs.remove(&grab);
                s.timeline.fill_grabs.remove(&grab);
            }
        })
    }

    /// Drops a scene press after the pointer's capture was lost, telling whether its targets changed meanwhile (ruling
    /// F-45 item 1): the comparison a release would make; nothing runs either way (design note 2 §7).
    ///
    /// # Errors
    /// `gesture.targetChanged` when a target changed since the press; `command.timeout`.
    pub fn scene_abort_checked(&self, grab: u64) -> Result<(), CommandError> {
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            if let Some(fill) = core.session_mut().and_then(|s| s.timeline.fill_grabs.remove(&grab)) {
                return core.with_lent_session(|cx| crate::fill_gesture::still_current(cx, &fill)).unwrap_or(Ok(()));
            }
            let Some(press) = core.session_mut().and_then(|s| s.timeline.scene_grabs.remove(&grab)) else {
                return Ok(());
            };
            core.with_lent_session(|cx| crate::scene_gesture::still_current(cx, &press)).unwrap_or(Ok(()))
        })?
    }

    fn pointer_routed_grab(
        &self,
        origin: crate::types::Origin,
        request: Value,
        route: bool,
        grab: Option<u64>,
    ) -> crate::types::Envelope {
        let raw = request.clone();
        let req: crate::gesture::PointerRequest = match serde_json::from_value(request) {
            Ok(r) => r,
            Err(e) => {
                return crate::types::Envelope::error(
                    CommandError::with_details(
                        tt_registry::codes::ARG_INVALID,
                        e.to_string(),
                        json!({ "pointer": "" }),
                    ),
                    None,
                );
            }
        };
        // Raw input simulation needs the `input` scope (11 §6.1; C42A-R1-06), checked before anything is produced; the
        // produced commands' own scopes still apply.
        if !origin.has_scope(tt_registry::Scope::Input) {
            return crate::types::Envelope::error(
                CommandError::with_details(
                    tt_registry::codes::PERMISSION_DENIED,
                    "simulated pointer input needs the scope input",
                    json!({ "tool": "pointer", "missingScopes": ["input"] }),
                ),
                None,
            );
        }
        // User priority (11 §6.4; ruling D-12): an agent's gestures wait for the user's dialog or gesture, then `ui.busy`.
        // A window's commit (`route` false) is not arbitrated again: the user's own gesture never waits, and an agent's
        // gesture the window played was arbitrated when it was routed; the window holds the modal state for it until
        // this commit has answered (SI-157).
        if route && let Err(e) = self.user_priority(&origin, "pointer", &|| false) {
            return crate::types::Envelope::error(e, None);
        }
        // Attached mode (M4 C4.2b; design note 2 §6): an agent's gesture on a view shown in a window goes through that
        // window's input queue and comes back through `pointer_in_window`; a view no window shows keeps this path.
        if route
            && matches!(origin, crate::types::Origin::Agent { .. })
            && let Some(io) = self.shell.attached_io()
        {
            let view = if req.view == "drawing" { "drawingView" } else { req.view.as_str() };
            if let Some(env) = io.route_pointer(view, &origin, &raw, self.config.budget) {
                return env;
            }
        }
        // The user's own gesture committed by a window: its answer's hover needs no hit test (the window reads the
        // commands; an agent's call, routed or not, still gets the objects under the pointer).
        let hover_objects = route || !matches!(origin, crate::types::Origin::User);
        let run = crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let out = crate::gesture::run(core, &origin, &req, hover_objects, grab);
            let rev = core.session().and_then(|s| s.project.as_ref()).map(|p| p.doc.document_rev());
            match out {
                Ok(o) => o.envelope(rev),
                // Refused before any gesture ran: no revision is reported (nothing was attempted on the document).
                Err(e) => crate::types::Envelope::error(e, None),
            }
        });
        run.unwrap_or_else(|e| crate::types::Envelope::error(e, None))
    }

    /// Resolves a key sequence to the command it runs now (01 §8.4); the caller invokes it.
    ///
    /// # Errors
    /// `keymap.invalidSequence` and `keymap.reservedKey` for a malformed sequence; `command.disabled` (details
    /// `commandId`, `reason`, `keys`) for a key bound to a command that cannot run now; `command.timeout` when the
    /// document thread does not answer within the budget.
    pub fn resolve_key(&self, keys: &str) -> Result<KeyResolution, CommandError> {
        let keys = keys.to_owned();
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| resolve_on(core, &keys))?
    }

    /// Completes a command reference the way the GUI invokes it (menus, toolbars): a toggle the reference leaves open
    /// gets its next state, and the answer says whether the command is enabled and whether a dialog must collect
    /// missing parameters. The same completion the key dispatch applies.
    ///
    /// # Errors
    /// `command.timeout` when the document thread does not answer within the budget.
    pub fn complete_reference(
        &self,
        command_id: &str,
        params: Map<String, Value>,
    ) -> Result<KeyResolution, CommandError> {
        let id = command_id.to_owned();
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let registry = core.registry();
            let a = core
                .with_lent_session(|cx| availability_in(registry, cx, &id, params))
                .ok_or_else(|| CommandError::internal("the session is unavailable"))?;
            Ok(KeyResolution::Command {
                keys: String::new(),
                command_id: id,
                params: a.params,
                enabled: a.enabled,
                dialog: a.dialog,
            })
        })?
    }

    /// The availability of command references for the GUI (ruling O-10): enabled, check mark, dynamic label and the
    /// parameters as run, for each reference, from one dry-run context of the current state. The native menu, the
    /// toolbars, the tool rail and the key dispatch all read this.
    ///
    /// # Errors
    /// `command.timeout` when the document thread does not answer within the budget.
    pub fn availability(&self, refs: Vec<(String, Map<String, Value>)>) -> Result<Vec<Availability>, CommandError> {
        self.availability_timed(refs).map(|(out, _)| out)
    }

    /// [`Self::availability`] and how long each of its requests held the document thread (tests of the budgets of
    /// rulings O-23 and O-24).
    #[doc(hidden)]
    pub fn availability_holds(&self, refs: Vec<(String, Map<String, Value>)>) -> Result<Vec<Duration>, CommandError> {
        self.availability_timed(refs).map(|(_, holds)| holds)
    }

    fn availability_timed(
        &self,
        refs: Vec<(String, Map<String, Value>)>,
    ) -> Result<(Vec<Availability>, Vec<Duration>), CommandError> {
        // In chunks, each its own request on the document thread, so a user command waits at most one chunk (ruling
        // O-23; reviews/M4-design-availability.md §4). A chunk ends after `AVAILABILITY_CHUNK` references or once it
        // has held the thread `AVAILABILITY_SLICE` (the first pass after a large selection or clipboard changes reads
        // it once: ruling O-24), so a request holds the thread at most the slice plus one precheck.
        let mut out = Vec::with_capacity(refs.len());
        let mut holds = Vec::new();
        let mut rest: std::collections::VecDeque<(String, Map<String, Value>)> = refs.into();
        while !rest.is_empty() {
            let chunk = std::mem::take(&mut rest);
            let (part, left, held) = crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
                let registry = core.registry();
                let started = Instant::now();
                let mut chunk = chunk;
                let part = core
                    .with_lent_session(|cx| {
                        let mut part = Vec::new();
                        while let Some((id, params)) = chunk.pop_front() {
                            part.push(availability_in(registry, cx, &id, params));
                            if part.len() >= AVAILABILITY_CHUNK || started.elapsed() >= AVAILABILITY_SLICE {
                                break;
                            }
                        }
                        (part, chunk)
                    })
                    .ok_or_else(|| CommandError::internal("the session is unavailable"))?;
                Ok::<_, CommandError>((part.0, part.1, started.elapsed()))
            })??;
            out.extend(part);
            holds.push(held);
            rest = left;
        }
        Ok((out, holds))
    }

    /// The time one availability chunk held the document thread, measured on it (tests of ruling O-23's budget).
    #[doc(hidden)]
    pub fn availability_chunk_hold(&self, refs: Vec<(String, Map<String, Value>)>) -> Result<Duration, CommandError> {
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let registry = core.registry();
            let started = Instant::now();
            let _ = core.with_lent_session(|cx| {
                refs.into_iter().map(|(id, params)| availability_in(registry, cx, &id, params)).collect::<Vec<_>>()
            });
            started.elapsed()
        })
    }

    /// Releases the recovery data an earlier executor of this process left when it stopped answering, so this
    /// executor offers it as recoverable work (reviews/M4-design-engine-restart.md). Returns the number of entries.
    ///
    /// # Errors
    /// `command.timeout` when the document thread does not answer within the budget.
    pub fn release_abandoned_recovery(&self) -> Result<usize, CommandError> {
        let abandoned: Vec<String> = ABANDONED.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let mut released = 0;
        for engine in abandoned.iter().filter(|e| **e != self.recovery.engine) {
            released += self.release_recovery_of(&RecoveryOwner { engine: engine.clone() })?;
        }
        Ok(released)
    }

    /// Abandons this engine (it stopped answering; reviews/M4-design-engine-restart.md): fences it at once, without its
    /// document thread, so it writes no autosave, recovery data or heartbeat if it wakes up, and names its recovery
    /// ownership for the engine that replaces it ([`ExecutorHandle::release_recovery_of`]).
    #[must_use]
    pub fn abandon(&self) -> RecoveryOwner {
        self.recovery.fence.store(true, Ordering::Release);
        let mut list = ABANDONED.lock().unwrap_or_else(PoisonError::into_inner);
        if !list.contains(&self.recovery.engine) {
            list.push(self.recovery.engine.clone());
        }
        RecoveryOwner { engine: self.recovery.engine.clone() }
    }

    /// Releases the recovery data of the named abandoned engine only (C41-R1-15): it becomes recoverable work this
    /// engine offers. Other engines' data, live or not, is untouched. Returns the number of entries released.
    ///
    /// # Errors
    /// `command.timeout`.
    pub fn release_recovery_of(&self, owner: &RecoveryOwner) -> Result<usize, CommandError> {
        let engine = owner.engine.clone();
        crate::Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let Some(s) = core.session() else { return 0 };
            let keep = s.project.as_ref().map(|p| p.store.recovery_id.clone());
            tt_persist::recovery::release_engine(&s.env.dirs.recovery, &engine, keep.as_deref())
        })
    }

    /// Sets `waitForUserMs` (01 §12.1 rule 8): how long a conflicting agent change waits for the user's modal
    /// interaction to end before `ui.busy`. 0 fails at once.
    pub fn set_wait_for_user(&self, wait: Duration) {
        self.shell.wait_for_user_ms.store(u64::try_from(wait.as_millis()).unwrap_or(u64::MAX), Ordering::Release);
    }

    /// The number of engine events broadcast so far.
    #[must_use]
    pub fn events_broadcast(&self) -> u64 {
        self.subscribers.seq.load(Ordering::Acquire)
    }

    /// Whether a host window renders the UI (attached mode, reported by the host).
    #[must_use]
    pub fn attached(&self) -> bool {
        self.shell.attached.load(Ordering::Acquire)
    }

    /// Waits on the caller's thread until the front end has rendered every event broadcast before the call, at most
    /// `bound`; `true` when it has (headless: always, nothing renders). (`inspect_ui` freshness.)
    #[must_use]
    pub fn await_rendered(&self, bound: Duration) -> bool {
        if !self.attached() {
            return true;
        }
        let target = self.events_broadcast();
        let start = Instant::now();
        loop {
            let seq = self.shell.rendered.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|r| r.seq);
            if seq.is_some_and(|n| n >= target) {
                return true;
            }
            if start.elapsed() >= bound {
                return false;
            }
            std::thread::sleep(WAIT_POLL.min(bound.saturating_sub(start.elapsed())));
        }
    }

    /// User priority for an agent call (01 §12.1 rule 8, 11 §6.4), on the caller's thread before anything is
    /// queued: a focus-changing `ui` command under a user dialog is refused (`ui.modalOpen`); an action, a job or a
    /// batch waits while a dialog or gesture is open, up to `waitForUserMs` and the call's budget, then `ui.busy`. A
    /// cancellation during the wait answers `command.timeout` with `reason: "cancelled"`. User calls and queries are
    /// never held.
    pub(crate) fn user_priority(
        &self,
        origin: &Origin,
        command: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), CommandError> {
        if !matches!(origin, Origin::Agent { .. }) {
            return Ok(());
        }
        // A batch and a `pointer` call are arbitrated as actions (the gestures' commands change the document).
        let kind = if command == "batch" || command == "pointer" {
            Some(Kind::Action)
        } else {
            self.registry.get(command).map(|e| e.spec.kind)
        };
        let modal = || self.shell.modal.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some(m) = modal() else { return Ok(()) };
        match kind {
            Some(Kind::Ui | Kind::Toggle) if m.kind == "dialog" && FOCUS_CHANGING.contains(&command) => {
                Err(CommandError::with_details(
                    "ui.modalOpen",
                    format!("the user has a dialog open (\u{201C}{}\u{201D}); `{command}` would change focus", m.title),
                    json!({ "blockedBy": { "kind": m.kind, "title": m.title } }),
                ))
            }
            // Under a dialog actions and jobs wait (C4.1); while the user is mid-gesture every agent command that
            // writes document or session state waits, `ui` and toggle kinds included (11 §6.4; ruling D-12).
            Some(Kind::Action | Kind::Job) if m.kind == "dialog" || m.kind == "gesture" => {
                self.wait_for_user(&modal, command, cancelled)
            }
            Some(Kind::Ui | Kind::Toggle) if m.kind == "gesture" => self.wait_for_user(&modal, command, cancelled),
            _ => Ok(()),
        }
    }

    /// Waits while the user's dialog or gesture lasts, up to `waitForUserMs` and the call's budget, then `ui.busy`.
    fn wait_for_user(
        &self,
        modal: &dyn Fn() -> Option<ModalReport>,
        command: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), CommandError> {
        let wait = Duration::from_millis(self.shell.wait_for_user_ms.load(Ordering::Acquire)).min(self.config.budget);
        let start = Instant::now();
        loop {
            match modal() {
                None => return Ok(()),
                Some(now) if now.kind != "dialog" && now.kind != "gesture" => return Ok(()),
                Some(now) => {
                    if cancelled() {
                        return Err(crate::request_cancelled_error(command));
                    }
                    if start.elapsed() >= wait {
                        return Err(ui_busy(&now, start.elapsed()));
                    }
                }
            }
            std::thread::sleep(WAIT_POLL.min(wait.saturating_sub(start.elapsed())).max(Duration::from_millis(1)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The quorum invariant's kernel clause (reviews/M4-design-floating-windows.md §3a; C41-R3-06): a tree vouches for
    /// its sequence only when every float the kernel shows has its window node; no sequence vouches for nothing.
    #[test]
    fn a_tree_without_a_kernel_float_vouches_for_nothing() {
        let floats = vec!["history".to_owned(), "colour".to_owned()];
        let both = json!({ "id": "main", "children": [{ "id": "float-history" }, { "id": "float-colour" }] });
        let one = json!({ "id": "main", "children": [{ "id": "float-history" }] });
        assert_eq!(vouched(Some(7), &both, &floats), Some(7));
        assert_eq!(vouched(Some(7), &one, &floats), None, "a float the kernel shows is missing");
        assert_eq!(vouched(Some(7), &json!({ "id": "main" }), &[]), Some(7), "no float: the main window vouches");
        assert_eq!(vouched(None, &both, &floats), None, "a tree without a number vouches for nothing");
        // An older tree is refused by the order rule; a newer one replaces it; one from the future is refused.
        let stored = Rendered { seq: Some(5) };
        assert!(!accept_tree(Some(&stored), Some(4), 9));
        assert!(accept_tree(Some(&stored), Some(6), 9));
        assert!(!accept_tree(Some(&stored), Some(10), 9));
    }
}

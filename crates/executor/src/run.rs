//! The transaction pipeline on the document thread (11 §2): validate → enablement → permission → execute as a
//! transaction → record the undo step → emit change events; plus `dryRun`, `expectRev`, `requestId`, batches
//! (11 §7.2–§7.3), the guarded load transaction and the two halves of `job.wait`.
//!
//! **Effects.** Everything a command does outside the staged document — cancelling a job, creating a checkpoint,
//! emitting an event — is deferred (`cx::Effect`) and applied only after its transaction commits; session state
//! (context, window, clipboard, checkpoints) is restored when a call fails or is a dry run. A dry-run sequential batch
//! runs the real batch on a clone of the session, so later steps see the simulated earlier ones, and then discards the
//! clone (C12-R1-02/03).

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::time::Duration;

use serde_json::{Map, Value, json};
use tt_model::change::ELIDE_BYTES;
use tt_model::document::Document;
use tt_registry::{CommandError, Entry, Kind, Registry, Status, codes, validate_params};

use crate::app::AppContext;
use crate::cx::{Cx, Effect, Txn, TxnKind, no_project};
use crate::history::{Step, StepEdit};
use crate::session::{Back, Checkpoint, Event, OpenProject, Session};
use crate::types::{
    BatchRequest, ChangeRecord, Envelope, Invocation, InvokeOptions, OpenOptions, Origin, Status as EnvStatus, UndoRef,
    UnsavedPolicy,
};
use crate::ui::UiState;
use crate::{CHANGES_CAP, MAX_BATCH_STEPS};

/// Results remembered per session for `requestId` (11 §7.2; ADR-0013 §5): at most this many …
pub(crate) const REQUEST_CACHE_ENTRIES: usize = 100_000;
/// … and at most this many bytes of envelopes. Evicted ids are still known (`request.unknownId`).
pub(crate) const REQUEST_CACHE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
struct Cached {
    fingerprint: u64,
    command: String,
    envelope: Envelope,
    bytes: usize,
}

/// One session's remembered requests.
#[derive(Debug, Default, Clone)]
struct SessionRequests {
    order: VecDeque<String>,
    entries: HashMap<String, Cached>,
    bytes: usize,
    /// A hash of every request id the session used (8 bytes each): an evicted id is never executed again.
    seen: HashSet<u64>,
    /// Ids of calls in flight (a `job.wait` waiting off the document thread; C12-R2-06, C12-R3-03).
    pending: HashMap<String, InFlight>,
}

/// The call that owns an id while it is in flight, and the identical retries attached to it.
#[derive(Debug, Clone)]
struct InFlight {
    fingerprint: u64,
    command: String,
    /// Identical retries waiting for the owner's envelope (each receives exactly that envelope).
    attached: Vec<std::sync::mpsc::Sender<Envelope>>,
}

/// `requestId` idempotency, scoped to the session (ADR-0013 §5; C12-R1-06/22).
#[derive(Debug, Default, Clone)]
struct RequestCache {
    sessions: HashMap<String, SessionRequests>,
}

enum Lookup {
    Miss,
    /// The identical call is in flight: attach to it.
    InFlight,
    Hit(Box<Envelope>),
    Refused(CommandError),
}

fn hash64(x: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// What makes two invocations "the same request": command, parameters (canonical text) and options.
fn fingerprint(inv: &Invocation) -> u64 {
    let params = tt_model::canonical::to_canonical_string(&inv.params).unwrap_or_else(|_| inv.params.to_string());
    let expect: Vec<(&String, &u64)> = inv.options.expect_rev.iter().collect();
    hash64((&inv.command, params, inv.options.dry_run, expect))
}

impl RequestCache {
    fn lookup(&self, session: &str, id: &str, fp: u64) -> Lookup {
        let Some(s) = self.sessions.get(session) else { return Lookup::Miss };
        if let Some(p) = s.pending.get(id) {
            // In flight: the first call owns the id; an identical retry attaches to it, any other call conflicts.
            if p.fingerprint == fp {
                return Lookup::InFlight;
            }
            return Lookup::Refused(
                CommandError::with_details(
                    "request.conflict",
                    format!("requestId `{id}` is in use by a call in progress"),
                    json!({ "requestId": id, "originalCommand": p.command, "inProgress": true }),
                )
                .hint("use a new requestId for a different call"),
            );
        }
        if let Some(c) = s.entries.get(id) {
            if c.fingerprint == fp {
                return Lookup::Hit(Box::new(c.envelope.clone()));
            }
            return Lookup::Refused(
                CommandError::with_details(
                    "request.conflict",
                    format!("requestId `{id}` was used for a different call"),
                    json!({ "requestId": id, "originalCommand": c.command }),
                )
                .hint("use a new requestId for a different call"),
            );
        }
        if s.seen.contains(&hash64(id)) {
            return Lookup::Refused(
                CommandError::with_details(
                    "request.unknownId",
                    format!("the result of requestId `{id}` is no longer retained; the call is not executed again"),
                    json!({ "requestId": id, "reason": "evicted" }),
                )
                .hint("read doc.state.get / doc.diff to learn the outcome, then retry with a new requestId"),
            );
        }
        Lookup::Miss
    }

    /// Reserves an id for the call in flight that owns it.
    fn reserve(&mut self, session: &str, id: &str, fp: u64, command: &str) {
        let s = self.sessions.entry(session.to_owned()).or_default();
        s.seen.insert(hash64(id));
        s.pending
            .insert(id.to_owned(), InFlight { fingerprint: fp, command: command.to_owned(), attached: Vec::new() });
    }

    /// Attaches an identical retry to the call in flight; it receives the owner's envelope.
    fn attach(&mut self, session: &str, id: &str) -> Option<std::sync::mpsc::Receiver<Envelope>> {
        let p = self.sessions.get_mut(session)?.pending.get_mut(id)?;
        let (tx, rx) = std::sync::mpsc::channel();
        p.attached.push(tx);
        Some(rx)
    }

    /// Ends the call in flight: its envelope goes to every attached retry.
    fn release(&mut self, session: &str, id: &str, envelope: &Envelope) {
        if let Some(s) = self.sessions.get_mut(session)
            && let Some(p) = s.pending.remove(id)
        {
            for tx in p.attached {
                let _ = tx.send(envelope.clone());
            }
        }
    }

    /// Replaces the remembered `needs_confirmation` of an id by the call's final outcome (C14-R1-04).
    fn settle(&mut self, session: &str, id: &str, envelope: Envelope) {
        let bytes = serde_json::to_vec(&envelope).map_or(0, |v| v.len());
        if let Some(s) = self.sessions.get_mut(session)
            && let Some(c) = s.entries.get_mut(id)
        {
            s.bytes = s.bytes.saturating_sub(c.bytes).saturating_add(bytes);
            c.bytes = bytes;
            c.envelope = envelope;
        }
    }

    fn insert(&mut self, session: &str, id: &str, fp: u64, command: &str, envelope: Envelope) {
        let bytes = serde_json::to_vec(&envelope).map_or(0, |v| v.len());
        let s = self.sessions.entry(session.to_owned()).or_default();
        s.seen.insert(hash64(id));
        if s.entries.contains_key(id) {
            return; // the first envelope of an id is the one remembered (C12-R3-03)
        }
        if let Some(old) =
            s.entries.insert(id.to_owned(), Cached { fingerprint: fp, command: command.to_owned(), envelope, bytes })
        {
            s.bytes = s.bytes.saturating_sub(old.bytes);
        } else {
            s.order.push_back(id.to_owned());
        }
        s.bytes = s.bytes.saturating_add(bytes);
        while (s.entries.len() > REQUEST_CACHE_ENTRIES || s.bytes > REQUEST_CACHE_BYTES) && s.order.len() > 1 {
            if let Some(old) = s.order.pop_front()
                && let Some(c) = s.entries.remove(&old)
            {
                s.bytes = s.bytes.saturating_sub(c.bytes);
            }
        }
    }
}

/// Session state restored when an invocation fails or is a dry run: everything a handler may change besides the
/// staged document and its deferred effects.
struct Rollback {
    app: AppContext,
    ui: UiState,
    checkpoints: Option<Vec<Checkpoint>>,
    clipboard: Option<std::sync::Arc<Value>>,
    edit_options: std::collections::BTreeMap<String, serde_json::Map<String, Value>>,
    /// The agent hub's sessions, grants and policy (C23-R3-01). Its confirmation requests and activity log are
    /// records a refused call makes on purpose (11 §6.3, §11) and are kept.
    agents: crate::agents::AgentHub,
    /// Timeline/Exposure Sheet view state (solo, category colours, light tables; C31-R1-02).
    timeline: crate::commands::timing::TimelineState,
    /// The colour editor, tint dialog and swatch names (M7 C7.1).
    colour_ui: crate::commands::colour_ui::ColourUi,
    /// The sound switches, asset formats, recent sounds and the sound element editor's working copy (M8 C8.1a).
    audio: crate::audio::AudioSession,
    events: usize,
}

impl Rollback {
    fn take(s: &Session) -> Self {
        Self {
            app: s.app.clone(),
            ui: s.ui.clone(),
            checkpoints: s.project.as_ref().map(|p| p.checkpoints.clone()),
            clipboard: s.clipboard.clone(),
            edit_options: s.edit_options.clone(),
            // Field by field: the activity log grows with every agent call and is never copied here.
            agents: crate::agents::AgentHub {
                sessions: s.agents.sessions.clone(),
                limits: s.agents.limits.clone(),
                pending: BTreeMap::new(),
                activity: Vec::new(),
                next_seq: s.agents.next_seq,
                next_session: s.agents.next_session,
                persist: s.agents.persist,
                typed_tools: s.agents.typed_tools.clone(),
                typed_tools_version: s.agents.typed_tools_version,
                ttl: s.agents.ttl,
                server_enabled: s.agents.server_enabled,
                serving: s.agents.serving.clone(),
            },
            timeline: s.timeline.clone(),
            colour_ui: s.colour_ui.clone(),
            audio: s.audio.clone(),
            events: s.events.len(),
        }
    }

    fn apply(self, s: &mut Session) {
        s.app = self.app;
        s.timeline = self.timeline;
        s.colour_ui = self.colour_ui;
        s.audio = self.audio;
        s.ui = self.ui;
        s.clipboard = self.clipboard;
        s.edit_options = self.edit_options;
        let pending = std::mem::take(&mut s.agents.pending);
        let activity = std::mem::take(&mut s.agents.activity);
        let next_seq = s.agents.next_seq;
        s.agents = crate::agents::AgentHub { pending, activity, next_seq, ..self.agents };
        s.events.truncate(self.events);
        if let (Some(p), Some(c)) = (s.project.as_mut(), self.checkpoints) {
            p.checkpoints = c;
        }
    }
}

/// What observers see of the session, to emit `app.state.changed`, `edit.selection.changed`, `workspace.changed`,
/// `edit.history.changed` and `project.dirty.changed` only when something changed.
pub(crate) struct Observed {
    state: Value,
    history: Option<(usize, usize)>,
    dirty: Option<bool>,
    /// The persisted form of the workspaces (written to the settings when it changes; 01 §11).
    workspaces: Value,
    /// The persisted form of the drawing settings (written when it changes; M4 C4.2).
    drawing: Value,
    /// The current arrangement (docks, floats and their geometry, toolbars, and whether floats are shown at all):
    /// `workspace.changed` announces any change of it, so every window and the host follow a panel moved, a float
    /// placed or all floats hidden by any caller (ruling O-2; C41-R2-10).
    arrangement: Value,
    /// The reported selection (shared list: compared by pointer, then by content only when it was replaced).
    selection: crate::app::Ids,
    /// The Timeline/Exposure Sheet position and cell/row selection (`cell.selection.changed`, 04 §17.4).
    cells: (Option<crate::app::Ids>, Option<crate::app::Ids>, Option<tt_model::Id>, u32),
    /// The current scene (`timeline.currentFrame.changed`, playback's stop on a scene change; M5 C5.1a).
    scene: Option<tt_model::Id>,
    /// The current scene's effective playback range (`timeline.playbackRange.changed`, `playback.range.changed`).
    range: Option<(crate::commands::timeline::RangeMode, u32, u32)>,
    /// The Timeline's view state as the host-only notice `shell.timelineView` carries it (SI-210).
    view: Value,
    /// The function editor's state as the host-only notice `shell.functionEditor` carries it (design note 6 §4).
    editor: Value,
    /// The `functionEditor` edit context's selection (shared list): the editor's selected frames follow it (F-67).
    editor_selection: Option<crate::app::Ids>,
    /// The current colour's palette as the document shared it before the call (no copy): the successor of a removed
    /// current colour is read from its list as it was (ruling G-17 item 2).
    colour_palette: Option<std::sync::Arc<tt_model::entities::palette::Palette>>,
    /// The open colour editor's target and the current colour, so the editor follows a newly selected swatch (03 §6.3).
    colour_editor: crate::commands::colour_ui::EditorSeen,
}

/// The observed application state. The selection lists are kept as shared lists rather than serialised, so a large
/// cell selection costs nothing per call; the full state is built only when something changed.
pub(crate) fn observe(s: &Session) -> Observed {
    Observed {
        state: crate::commands::app::app_state_without_selection_ids(s),
        selection: s.app.selection.ids.clone(),
        history: s.project.as_ref().map(|p| (p.history.position(), p.history.len())),
        dirty: s.project.as_ref().map(OpenProject::dirty),
        workspaces: s.ui.persisted(),
        drawing: s.ui.drawing().to_stored(),
        // With the global float visibility (`window.floatingPanels.set`): which floats the user sees is part of the
        // arrangement the windows and the host follow (C41-R2-10).
        arrangement: json!([serde_json::to_value(s.ui.layout()).unwrap_or(Value::Null), s.ui.floating_visible()]),
        cells: (
            s.app.selections.get("xsheet").cloned(),
            s.app.selections.get("timeline").cloned(),
            s.app.element.clone(),
            s.app.frame,
        ),
        scene: s.app.scene.clone(),
        range: match (&s.project, &s.app.scene) {
            (Some(p), Some(scene)) => {
                let len = crate::commands::timeline::length_of(&p.doc, scene);
                Some(crate::commands::timeline::effective_range(&s.timeline.ranges, scene, len))
            }
            _ => None,
        },
        view: crate::commands::timeline::view_notice(&s.timeline, s.app.scene.as_ref(), s.audio.waveforms),
        editor: crate::commands::function_editor::notice(s),
        editor_selection: s.app.selections.get(crate::commands::common::EditContext::FunctionEditor.as_str()).cloned(),
        colour_palette: match (&s.project, &s.app.colour) {
            (Some(p), Some((_, palette))) => p.doc.palette_shared(palette).cloned(),
            _ => None,
        },
        colour_editor: crate::commands::colour_ui::editor_seen(s),
    }
}

/// Proof that the load guard passed (ADR-0013 §16; C12-R1-01). Only [`Core::load`] creates one, and only
/// [`Core::install`] — the one place that replaces the open project — accepts it; neither is reachable from other
/// crates, which can only ask for the guarded load through `ExecutorHandle::open_document`.
pub struct LoadGrant {
    _private: (),
}

/// The outcome of the first half of `job.wait`.
pub(crate) enum WaitStart {
    /// Answered on the document thread (final job, `timeoutMs: 0`, an error, or a remembered request).
    Done(Box<Envelope>),
    /// Wait on the caller's thread, then finish on the document thread.
    Wait {
        /// The job.
        job_id: String,
        /// How long.
        timeout: Duration,
    },
    /// An identical retry of a call in flight: receive that call's envelope (C12-R3-03).
    Attached {
        /// Delivers the owner's envelope.
        envelope: std::sync::mpsc::Receiver<Envelope>,
        /// The owner's wait (the retry has the same parameters).
        timeout: Duration,
    },
}

/// The first part of a call whose picture is made off the document thread ([`crate::offload`]).
pub(crate) enum Plan {
    /// The work left, and the document's revision.
    Work(crate::offload::Planned, Option<u64>),
    /// The call has no picture to make: it is refused, or its `requestId` is answered from memory.
    None,
    /// The call is answered: its handler panicked while it planned.
    Answer(Box<Envelope>),
}

/// The core on the document thread.
#[derive(Debug)]
pub(crate) struct Core {
    session: Option<Session>,
    requests: RequestCache,
    registry: &'static Registry,
    /// Running a dry-run batch on a clone of the session: no effect leaves it, no request is remembered.
    simulating: bool,
    /// The watchdog budget of one call (bounds waits on the document thread).
    budget: Duration,
    /// The last `invoke` was answered from the `requestId` cache (read and cleared by `take_served_from_cache`).
    served_from_cache: bool,
    /// When the running caller's request was enqueued: its caller's watchdog deadline is this plus `budget`, so waits on
    /// the document thread are bounded from here, not from when the request began.
    call_start: Option<std::time::Instant>,
    /// The undo label the next staged invocation takes instead of its own: a gesture's command carries the label of
    /// the tool that is acting (02 §5.2, §7) where that tool reuses another tool's command (the alternate Scissor's
    /// polygon cut is the Scissor's, 02 §7.4.3). Set by the gesture driver around one invocation, taken by
    /// [`Core::run_staged`].
    label_override: Option<&'static str>,
    /// The text object the next staged invocation types into (design note 5 §3): set by the Text tool's input path
    /// around one keystroke's commands, copied onto the invocation's step transaction, taken by [`Core::run_staged`].
    typing: Option<String>,
    /// Handler panics contained since the executor started (ruling E-29): stderr, the host-only `shell.handlerPanicked`
    /// notice and [`crate::ExecutorHandle::caught_panics`] report it; never a member of a spec A result (D-57).
    caught_panics: u64,
}

fn unknown(id: &str, registry: &Registry) -> CommandError {
    let ns = id.split('.').next().unwrap_or_default();
    let suggestions: Vec<&str> = registry.entries().map(Entry::id).filter(|e| e.starts_with(ns)).take(10).collect();
    CommandError::with_details(
        codes::COMMAND_UNKNOWN,
        format!("no command `{id}`"),
        json!({ "commandId": id, "suggestions": suggestions }),
    )
    .hint("list_commands shows every registered command")
}

/// The scopes an origin lacks for an entry.
fn missing_scopes(entry: &Entry, origin: &Origin) -> Vec<&'static str> {
    entry.scopes().into_iter().filter(|s| !origin.has_scope(*s)).map(|s| s.as_str()).collect()
}

/// Whether a command declares its own `dryRun` parameter and the call sets it (10 AG-02).
fn param_dry_run(entry: &Entry, params: &Value) -> bool {
    params.get("dryRun") == Some(&Value::Bool(true)) && entry.params_schema().pointer("/properties/dryRun").is_some()
}

/// The validation and execution of one command inside a context (11 §8 order: existence, kind, permission,
/// parameters, project, enablement, implementation status, `expectRev`, handler).
pub(crate) fn run_step(cx: &mut Cx, entry: &Entry, params: Value, opts: &InvokeOptions) -> Result<Value, CommandError> {
    let id = entry.id();
    cx.set_command(id);
    if entry.spec.kind == Kind::Event {
        return Err(CommandError::with_details(
            codes::COMMAND_DISABLED,
            format!("`{id}` is an event; events are delivered to subscribers and cannot be invoked"),
            json!({ "commandId": id, "reason": "event" }),
        ));
    }
    let missing = missing_scopes(entry, cx.origin());
    if !missing.is_empty() {
        return Err(CommandError::with_details(
            codes::PERMISSION_DENIED,
            format!("`{id}` needs the scopes {missing:?}"),
            json!({ "commandId": id, "missingScopes": missing }),
        ));
    }
    let params = match params {
        Value::Null => Value::Object(Map::new()),
        v @ Value::Object(_) => v,
        _ => {
            return Err(CommandError::with_details(
                codes::ARG_INVALID,
                format!("`{id}`: parameters must be a JSON object"),
                json!({ "pointer": "" }),
            ));
        }
    };
    validate_params(id, &entry.params_schema(), &params)?;
    // The common addressing parameters of the point-taking `draw.*` commands (02 §13.1 item 5): view-space points
    // become drawing-space points here, before the precheck and the handler.
    let target = crate::addressing::target(&*cx, id, &params)?;
    cx.set_addressed(target);
    let params = crate::addressing::normalise(&*cx, id, params)?;
    if let Some(c) = entry.command {
        if c.decl.needs_project && !cx.has_project() {
            return Err(no_project());
        }
        if let Some(check) = c.decl.enablement.check {
            check(&*cx).map_err(|d| d.to_error(id))?;
        }
    }
    if let Status::NotImplemented { owner } = entry.status() {
        return Err(CommandError::not_implemented(id, owner));
    }
    if !opts.expect_rev.is_empty() {
        let pairs: Vec<(String, u64)> = opts.expect_rev.iter().map(|(k, v)| (k.clone(), *v)).collect();
        check_expect_rev(cx, &pairs)?;
    }
    let Some(command) = entry.command else { return Err(CommandError::internal("implemented entry without handler")) };
    // The declared precheck, immediately before the handler (where the handler gave the same refusal before, so the
    // order of refusals is unchanged: `expectRev` is checked first): the state refusal availability reads too, so the
    // two are one predicate (ruling O-23). A panicking precheck is contained.
    if let Some(pre) = command.decl.precheck {
        let any: &dyn std::any::Any = &*cx;
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pre(any, &params))) {
            Ok(r) => r?,
            Err(_) => return Err(CommandError::internal(format!("the precheck of `{id}` failed unexpectedly"))),
        }
    }
    // Ruling E-29: a panicking handler (or its settle) is contained here: the call fails with `internal` naming the
    // command, and the caller's failure path discards the staged commit and restores the `Rollback`
    // ([`Core::contained`] counts it and cancels the jobs the call started).
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<Value, CommandError> {
        let result = (command.handler)(cx, params)?;
        // 02 §3.12 item 1: the layers the call changed are settled (re-noded, zones and fills updated) before the next
        // step of a batch reads them; handlers that report stroke or zone IDs settle earlier themselves.
        cx.settle()?;
        Ok(result)
    }));
    match out {
        Ok(r) => r,
        Err(payload) => Err(caught_panic(id, payload.as_ref())),
    }
}

/// The `details.reason` of a contained handler panic (ruling E-29).
pub(crate) const HANDLER_PANICKED: &str = "handlerPanicked";

/// The failure a contained panic of `id`'s handler answers (ruling E-29): `internal`, naming the command.
pub(crate) fn caught_panic(id: &str, payload: &(dyn std::any::Any + Send)) -> CommandError {
    let message = payload
        .downcast_ref::<&str>()
        .map(|m| (*m).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    CommandError::with_details(
        codes::INTERNAL,
        format!("`{id}` failed unexpectedly; nothing was changed"),
        json!({ "commandId": id, "reason": HANDLER_PANICKED, "panic": message }),
    )
    .hint("This is a defect in the engine, not in the request; the engine keeps serving. Report the command and the message.")
}

/// Whether a failure is a contained handler panic.
pub(crate) fn is_caught_panic(e: &CommandError) -> bool {
    e.code == codes::INTERNAL && e.details.get("reason").and_then(Value::as_str) == Some(HANDLER_PANICKED)
}

/// REV-05 (C12-R1-07): every listed object must still have the expected `rev`; a mismatch is `rev.conflict` with
/// `details.currentRev` and, when its JSON is smaller than 64 KiB, the current object.
pub(crate) fn check_expect_rev(cx: &Cx, expect: &[(String, u64)]) -> Result<(), CommandError> {
    let doc = cx.document()?;
    for (r, expected) in expect {
        let key = match cx.resolve(r)? {
            tt_model::document::Target::Object { key, .. } => key,
            tt_model::document::Target::Cell { element, .. } => element.as_str().to_owned(),
        };
        let current = doc.locate(&key).map_or(0, |l| l.rev);
        if current != *expected {
            let mut details = json!({
                "ref": r,
                "id": key,
                "expectedRev": expected,
                "currentRev": current,
                "documentRev": doc.document_rev(),
            });
            if let Ok((_, object)) = doc.object_raw_json(&key)
                && serde_json::to_vec(&object).is_ok_and(|b| b.len() < ELIDE_BYTES)
                && let Some(m) = details.as_object_mut()
            {
                m.insert("current".into(), object);
            }
            return Err(CommandError::with_details(
                codes::REV_CONFLICT,
                format!("`{r}` changed: rev {current}, expected {expected}"),
                details,
            )
            .hint("re-read the object and retry"));
        }
    }
    Ok(())
}

fn cap(mut changes: Vec<ChangeRecord>, before_rev: u64) -> (Vec<ChangeRecord>, bool, Option<u64>) {
    if changes.len() > CHANGES_CAP {
        changes.truncate(CHANGES_CAP);
        (changes, true, Some(before_rev))
    } else {
        (changes, false, None)
    }
}

/// Elides values over 64 KiB in event payloads (10 §2.6).
fn elide(changes: &[ChangeRecord]) -> Vec<ChangeRecord> {
    changes
        .iter()
        .map(|c| {
            let mut c = c.clone();
            if let Some(p) = c.patch.as_mut() {
                for op in p.iter_mut() {
                    if let Some(m) = op.as_object_mut() {
                        let big = |v: Option<&Value>| v.is_some_and(|v| v.to_string().len() > ELIDE_BYTES);
                        if big(m.get("value")) || big(m.get("oldValue")) {
                            m.shift_remove("value");
                            m.shift_remove("oldValue");
                            m.insert("elided".into(), json!(true));
                        }
                    }
                }
            }
            c
        })
        .collect()
}

fn back_of(t: &Txn) -> Back {
    match (&t.edit, t.kind) {
        (StepEdit::Snapshot { .. }, _) => Back::Snapshot(t.before.clone()),
        (StepEdit::Patches(commits), TxnKind::Step | TxnKind::Redo(_) | TxnKind::System) => {
            Back::Patches(commits.iter().rev().map(|c| (c.key.clone(), c.undo.clone())).collect())
        }
        (StepEdit::Patches(commits), TxnKind::Undo(_)) => {
            Back::Patches(commits.iter().map(|c| (c.key.clone(), c.redo.clone())).collect())
        }
    }
}

/// The revisions the objects a transaction stamped had before it (so `doc.diff` can rebuild them; C12-R1-08).
fn earlier_revs(t: &Txn) -> Vec<(String, u64)> {
    t.after
        .locations_with_rev(t.rev)
        .filter_map(|l| t.before.locate(&l.key).filter(|b| b.key == l.key).map(|b| (l.key.clone(), b.rev)))
        .collect()
}

/// VER-02: objects holding enum values of a newer minor version are read-only. A transaction that changes the entry
/// of such an object (the object, or anything stored in its entry) fails with `doc.unknownValue`; the entry is written
/// back as read on save. The `modifiedAt` stamp of a save (a system transaction) is exempt: a frozen `project.json` is
/// written as read anyway.
fn frozen_guard(s: &Session, txns: &[Txn]) -> Result<(), CommandError> {
    let Some(p) = s.project.as_ref() else { return Ok(()) };
    if p.store.preserved.frozen.is_empty() {
        return Ok(());
    }
    for t in txns.iter().filter(|t| t.kind != TxnKind::System) {
        for (key, f) in &p.store.preserved.frozen {
            let same = match (t.before.entry_canonical(key), t.after.entry_canonical(key)) {
                (Ok(a), Ok(b)) => a == b,
                (Err(_), Err(_)) => true,
                _ => false,
            };
            if !same {
                let entry = tt_persist::layout::entry_path(&t.before, key);
                let values: Vec<Value> =
                    f.substitutes.iter().map(|(ptr, v, _)| json!({ "pointer": ptr, "value": v })).collect();
                return Err(CommandError::with_details(
                    tt_persist::codes::UNKNOWN_VALUE,
                    format!(
                        "`{}` holds values of a newer format version and is read-only",
                        entry.as_deref().unwrap_or("an entry")
                    ),
                    json!({ "entry": entry, "unknownValues": values }),
                )
                .hint("open the project with a newer version of the application to edit it"));
            }
        }
    }
    Ok(())
}

/// The envelope of a failed call. `confirmation.required` (11 §6.3) is not a failure: the call had no effect and
/// returns `needs_confirmation` with the token, the summary and the consequences; `agent.confirmation.requested` tells
/// the GUI (attached mode).
fn needs_confirmation(session: &mut Session, e: CommandError, rev: Option<u64>) -> Envelope {
    // A parameter-based confirmation (04 §17.1 item 6, `element.drawing.delete {ifInUse: "fail"}`): the call changed
    // nothing and answers `needs_confirmation` with the consequences and the parameters that perform it; no token.
    if e.details.get("x-needsConfirmation") == Some(&Value::Bool(true)) {
        let result = json!({
            "status": "needs_confirmation",
            "code": e.code,
            "summary": e.message,
            "consequences": e.details.get("consequences"),
            "retryWith": e.details.get("retryWith"),
        });
        let mut env = Envelope::ok(result, rev);
        env.status = crate::types::Status::NeedsConfirmation;
        return env;
    }
    if e.code != "confirmation.required" {
        return Envelope::error(e, rev);
    }
    let d = &e.details;
    let result = json!({
        "status": "needs_confirmation",
        "confirmToken": d.get("confirmToken"),
        "summary": d.get("summary"),
        "consequences": d.get("consequences"),
        "category": d.get("category"),
    });
    session.emit(
        "agent.confirmation.requested",
        json!({
            "confirmationId": d.get("confirmToken"), "sessionId": d.get("sessionId"),
            "summary": d.get("summary"), "consequences": d.get("consequences"),
        }),
    );
    let mut env = Envelope::ok(result, rev);
    env.status = crate::types::Status::NeedsConfirmation;
    env
}

/// A request whose caller timed out is not accepted (C23-R2-01, C23-R3-01): checked at the acceptance boundary, before
/// any session state, document transaction or effect is kept, and again by `commit` before it installs anything.
fn cancelled_check(what: &str) -> Result<(), CommandError> {
    cancelled_check_for(what, false)
}

/// [`cancelled_check`] for a command that may be a query: a query changes nothing, so its caller's cancellation does
/// not refuse it at a boundary (it stops at its next work-account check); a timed-out caller's still does
/// (ADR-0020 decision 8, rule 1).
fn cancelled_check_for(what: &str, query: bool) -> Result<(), CommandError> {
    match crate::cancellation() {
        None => Ok(()),
        Some(tt_vector::work::Cause::Cancelled) if query => Ok(()),
        // The caller cancelled its request (SI-111).
        Some(tt_vector::work::Cause::Cancelled) => Err(CommandError::with_details(
            tt_registry::codes::COMMAND_TIMEOUT,
            format!("`{what}` was cancelled by its caller"),
            serde_json::json!({ "commandId": what, "reason": "cancelled" }),
        )),
        // The caller's watchdog budget passed (never relabelled as a cancellation; C34-R3-02).
        Some(tt_vector::work::Cause::Timeout) => Err(CommandError::with_details(
            tt_registry::codes::COMMAND_TIMEOUT,
            format!("`{what}` was cancelled: its caller's watchdog budget passed"),
            serde_json::json!({ "commandId": what }),
        )),
    }
}

/// Commits transactions: installs each stamped snapshot, records undo steps or moves the history position, logs
/// the revision and emits `doc.changed`. `anim` is the call's coalesced `anim.changed` payload: a new step keeps it, and
/// an undo or redo of a step emits the step's again after its `doc.changed` (05 §19.4: one animation invalidation per
/// undo step, a replayed step included; C32-R2-02).
fn commit(
    s: &mut Session,
    txns: Vec<Txn>,
    origin: &Origin,
    command: &str,
    anim: Option<&Value>,
) -> Result<Option<UndoRef>, CommandError> {
    if txns.is_empty() {
        return Ok(None);
    }
    cancelled_check(command)?;
    frozen_guard(s, &txns)?;
    let mut undo_ref = None;
    let mut events = Vec::new();
    let cache = s.planar.clone();
    let previews = s.previews.clone();
    {
        let p = s.project.as_mut().ok_or_else(no_project)?;
        for t in txns {
            let previewed = crate::commands::fx_preview::reached(&previews, p.generation, &t.before, &t.after);
            let drawing = drawing_events(&t.changes, t.rev, command, &t.before, &t.after, &cache);
            let colour_replay = if matches!(t.kind, TxnKind::Undo(_) | TxnKind::Redo(_)) {
                crate::commands::colour_model::replay_events(&t.before, &t.after)
            } else {
                Vec::new()
            };
            let effects = crate::commands::fx::changed_events(&t.changes, &t.before, &t.after);
            let sounds = crate::commands::lipsync::changed_events(&t.changes, &t.before, &t.after);
            p.log_commit(t.rev, back_of(&t), t.before.clone(), &t.after, earlier_revs(&t));
            let mut replayed_anim = None;
            let step_id = match t.kind {
                // A keystroke of the Text tool's input path extends the open typing run (design note 5 §3).
                TxnKind::Step if t.typing.as_deref().is_some_and(|k| p.history.extends_run(k, &origin.label())) => {
                    p.history.extend_top(t.edit, t.touched, t.structural, crate::time::now_iso());
                    // A colour editor's session: its step names the widest of its edits, and one that came back to
                    // where it began is no step (Cancel; design note 3 §4.2).
                    let colour = t.typing.as_deref().and_then(crate::history::editor_run_colour);
                    if let Some(c) = colour {
                        p.history.widen_top_label(&t.label);
                        if p.history.run_start() == crate::commands::colour_model::swatch_state(&t.after, c).as_ref() {
                            p.history.drop_top();
                        }
                    }
                    match p.history.top().filter(|_| p.history.run_is_open()) {
                        Some(top) => {
                            undo_ref = Some(UndoRef { step_id: top.id.clone(), label: top.label.clone() });
                            top.id.clone()
                        }
                        None => String::new(),
                    }
                }
                TxnKind::Step => {
                    let id = p.history.next_step_id();
                    p.history.push(Step {
                        id: id.clone(),
                        label: t.label.clone(),
                        origin: origin.clone(),
                        time: crate::time::now_iso(),
                        edit: t.edit,
                        touched: t.touched,
                        structural: t.structural,
                        anim: anim.cloned(),
                    });
                    undo_ref = Some(UndoRef { step_id: id.clone(), label: t.label.clone() });
                    if let Some(k) = &t.typing {
                        let start = crate::history::editor_run_colour(k)
                            .and_then(|c| crate::commands::colour_model::swatch_state(&t.before, c));
                        p.history.open_run(k, &origin.label(), start);
                    }
                    id
                }
                TxnKind::Undo(i) => {
                    p.history.replace_edit(i, t.edit);
                    p.history.moved_back();
                    replayed_anim = p.history.steps().get(i).and_then(|st| st.anim.clone());
                    p.history.steps().get(i).map(|st| st.id.clone()).unwrap_or_default()
                }
                TxnKind::Redo(i) => {
                    p.history.replace_edit(i, t.edit);
                    p.history.moved_forward();
                    replayed_anim = p.history.steps().get(i).and_then(|st| st.anim.clone());
                    p.history.steps().get(i).map(|st| st.id.clone()).unwrap_or_default()
                }
                TxnKind::System => String::new(),
            };
            p.doc = t.after;
            let step_value = if step_id.is_empty() { Value::Null } else { Value::String(step_id) };
            let origin_label = if t.kind == TxnKind::System { "system".to_owned() } else { origin.label() };
            events.push((
                "doc.changed",
                json!({
                    "undoStepId": step_value,
                    "documentRev": t.rev,
                    "label": t.label,
                    "origin": origin_label,
                    "changes": elide(&t.changes),
                }),
            ));
            events.extend(drawing.into_iter().map(|e| ("draw.drawing.changed", e)));
            // An undo or redo announces the colour model it changed, as the forward call did (ruling G-17 item 1).
            events.extend(colour_replay);
            events.extend(effects.into_iter().map(|e| ("fx.changed", e)));
            events.extend(sounds);
            events.extend(previewed.map(|e| ("fx.preview.invalidated", e)));
            if let Some(a) = replayed_anim {
                events.push(("anim.changed", a));
            }
        }
        // The memory bound once every transaction of the call is in: an undo or redo measured its replayed steps again
        // (ruling E-70); the replays carry step indices fixed before the call, so none is discarded under them.
        p.history.apply_bound();
    }
    for (name, e) in events {
        s.emit(name, e);
    }
    Ok(undo_ref)
}

/// `draw.drawing.changed` payloads (02 §13.5, §13.6; spec A): one per drawing whose content a committed transaction
/// changed — every command, batch, undo, redo and checkpoint restore commits here — with the drawing's new revision,
/// the command and the local IDs of the nodes and strokes it created, modified and removed. Drawings are those the
/// change records report as modified or created (content decides, ADR-0013 §4); deleted drawings have no content
/// event.
fn drawing_events(
    changes: &[ChangeRecord],
    rev: u64,
    command: &str,
    before: &tt_model::document::Document,
    after: &tt_model::document::Document,
    cache: &crate::planar::SharedCache,
) -> Vec<Value> {
    let mut out = Vec::new();
    for d in changes.iter().filter(|c| c.ty == "drawing" && c.op != "deleted") {
        let prefix = format!("{}/", d.id);
        let mut created: Vec<String> = Vec::new();
        let mut modified: Vec<String> = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        for c in changes {
            let Some(local) = c.id.strip_prefix(&prefix) else { continue };
            match c.op.as_str() {
                "created" => created.push(local.to_owned()),
                "deleted" => removed.push(local.to_owned()),
                _ => modified.push(local.to_owned()),
            }
        }
        // Derived zones (02 §3.12 item 4; C2.2 readiness item 4): new zone IDs are created, vanished ones removed, and
        // zones whose fill changed (same boundary, same ID) modified.
        if let Ok(id) = tt_model::Id::parse(&d.id) {
            let delta = crate::planar::zone_delta(cache, before.drawing(&id), after.drawing(&id));
            created.extend(delta.created);
            removed.extend(delta.removed);
            modified.extend(delta.modified);
        }
        out.push(json!({
            "drawingId": d.id,
            "rev": rev,
            "commandId": command,
            "createdIds": created,
            "modifiedIds": modified,
            "removedIds": removed,
        }));
    }
    out
}

/// Stages the file writes of a call about to commit: each is written to a temporary sibling of its target (C14-R1-03).
/// A failure removes what was staged and fails the call.
fn stage_files(effects: &mut [Effect]) -> Result<(), CommandError> {
    let mut failure = None;
    for e in effects.iter_mut() {
        if let Effect::WriteFile(w) = e
            && w.staged.is_none()
            && failure.is_none()
        {
            let tmp = tt_persist::fsx::temp_sibling(&w.path);
            if let Some(dir) = w.path.parent()
                && !dir.as_os_str().is_empty()
                && let Err(err) = std::fs::create_dir_all(dir)
            {
                failure = Some(CommandError::from(tt_persist::fsx::fs_error(&err, dir, "cannot create the folder")));
                continue;
            }
            let written = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
                .and_then(|mut f| std::io::Write::write_all(&mut f, &w.bytes).and_then(|()| f.sync_all()));
            match written {
                Ok(()) => w.staged = Some(tmp),
                Err(err) => {
                    let _ = std::fs::remove_file(&tmp);
                    failure = Some(CommandError::from(tt_persist::fsx::fs_error(&err, &w.path, "cannot write")));
                }
            }
        }
    }
    match failure {
        Some(err) => {
            discard_files(effects);
            Err(err)
        }
        None => Ok(()),
    }
}

/// Removes the staged file writes of a call that did not commit.
fn discard_files(effects: &[Effect]) {
    for e in effects {
        if let Effect::WriteFile(w) = e
            && let Some(tmp) = &w.staged
        {
            let _ = std::fs::remove_file(tmp);
        }
    }
}

/// The step id of an atomic group inside a sequential batch (C14-R3-02, ADR-0015 §13): its params are a batch.
pub(crate) const GROUP_STEP: &str = "batch";

/// Applies the deferred effects of a committed call. A simulation applies none. A file that cannot be published
/// (moved from its stage onto its target) after the commit is the call's error (C14-R2-01, ADR-0015 §12): every
/// other effect still applies, the target keeps what it had, and the stage is removed.
fn apply_effects(
    s: &mut Session,
    mut effects: Vec<Effect>,
    simulating: bool,
    origin: &Origin,
) -> Result<(), CommandError> {
    if simulating {
        return Ok(());
    }
    // One `anim.changed` per undo step (05 §19.4).
    crate::commands::anim_camera::coalesce_changed(&mut effects);
    let mut failure: Option<CommandError> = None;
    for e in effects {
        match e {
            Effect::CancelJob(id) => {
                let _ = s.jobs.cancel(&id);
            }
            Effect::Event(ev) => s.events.push(ev),
            Effect::Blob(name, bytes) => {
                if let Some(p) = s.project.as_mut() {
                    p.store.blobs.insert(name, tt_persist::container::BlobData::Bytes(bytes));
                }
            }
            Effect::Close => crate::persistence::close(s),
            Effect::Install(i) => {
                // The handler checked the candidate; the gate runs again here (ADR-0013 §16).
                if gate(&i.project.doc).is_ok() {
                    install_into(s, LoadGrant { _private: () }, *i, origin);
                }
            }
            Effect::Save(p) => crate::persistence::apply_pending(s, &p),
            Effect::WriteFile(w) => {
                // The content is complete beside its target; a rename that fails after the commit leaves the target
                // as it was, removes the staged copy and fails the call.
                if let Some(tmp) = &w.staged {
                    match std::fs::rename(tmp, &w.path) {
                        Ok(()) => {
                            if w.private {
                                restrict_to_user(&w.path);
                            }
                        }
                        Err(err) => {
                            let _ = std::fs::remove_file(tmp);
                            failure.get_or_insert_with(|| {
                                CommandError::with_details(
                                    tt_persist::codes::FS_IO,
                                    format!("`{}` could not be published: {err}", w.path.display()),
                                    json!({ "path": w.path.to_string_lossy(), "reason": "publish" }),
                                )
                            });
                        }
                    }
                }
            }
            Effect::Settings(change) => s.env.apply(change),
            Effect::Playback(control) => {
                if let Some(clock) = &s.timeline.playback.clock {
                    let _ = clock.send(control);
                }
            }
            Effect::Prefs(values) => {
                // Only values that differ from the defaults are stored (01 §11; C13-R1-15). A transfer-option key stores
                // the members that were set, even at the `edit.*` family's values, since they also govern the 04 family
                // (ruling E-19); its empty set is "nothing stored".
                for (k, v) in values {
                    let transfer = crate::commands::transfer_options::operation_of_key(&k).is_some();
                    let unset = if transfer {
                        v.as_object().is_some_and(serde_json::Map::is_empty)
                    } else {
                        crate::store::pref_default(&k).is_some_and(|d| same_value(&d, &v))
                    };
                    if unset {
                        s.env.settings.prefs.shift_remove(&k);
                    } else {
                        s.env.settings.prefs.insert(k, v);
                    }
                }
                s.env.save("preferences");
            }
        }
    }
    // A settings write that failed is told once per file per session (ruling O-12).
    for n in s.env.take_notices() {
        s.emit("ui.message.shown", n);
    }
    failure.map_or(Ok(()), Err)
}

/// Makes a file readable by its owner only (POSIX); on Windows the per-user settings folder is already private.
fn restrict_to_user(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// The envelope of a call whose transaction committed but whose file could not be published (C14-R2-01): an error
/// that keeps the commit's `changes`, `undo` and `documentRev`, and says in `details.committed` whether the document
/// changed (the change stays; undo reverts it).
fn publish_failed(mut env: Envelope, mut e: CommandError) -> Envelope {
    let committed = !env.changes.is_empty();
    if let Some(m) = e.details.as_object_mut() {
        m.insert("committed".into(), json!(committed));
        m.insert("documentRev".into(), json!(env.document_rev));
    }
    env.status = crate::types::Status::Error;
    env.result = None;
    env.error = Some(e);
    env
}

/// Two preference values are the same (numbers compare by value: `24` and `24.0` are one frame rate).
fn same_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < f64::EPSILON,
        _ => a == b,
    }
}

/// A project to install (C1.3): the open project with its store, the `doc.changed` of its load repairs (REP-01) and
/// its last-session UI state (10 §6.12).
#[derive(Debug, Clone)]
pub(crate) struct Install {
    pub project: OpenProject,
    pub repairs: Option<Value>,
    pub restore: Option<Value>,
}

/// The integrity gate (C12-R2-01): a candidate is installed only when the model reports no error (schemas,
/// references, REV-01/02, §5 limits, names, trees, exposures).
fn gate(doc: &Document) -> Result<(), CommandError> {
    let errors: Vec<tt_model::document::Issue> =
        doc.issues().into_iter().filter(|i| i.severity == tt_model::document::Severity::Error).collect();
    let Some(first) = errors.first() else { return Ok(()) };
    let listed: Vec<Value> = errors
        .iter()
        .take(50)
        .map(|i| json!({ "code": i.code, "objectId": i.object_id, "pointer": i.pointer, "message": i.message }))
        .collect();
    Err(CommandError::with_details(
        first.code,
        format!("the document is not installed: {} integrity error(s); first: {}", errors.len(), first.message),
        json!({ "count": errors.len(), "issues": listed }),
    ))
}

/// Replaces the open project — only with a [`LoadGrant`]. The replacement is recorded: `project.closed` for the
/// previous project, `project.opened` for the new one, and the `doc.changed` of its load repairs (origin `load`).
fn install_into(s: &mut Session, _grant: LoadGrant, inst: Install, origin: &Origin) -> Value {
    if let Some(old) = s.project.take() {
        crate::persistence::clear_cache(&s.env, &old);
        s.emit("project.closed", json!({ "projectId": old.doc.project().id().as_str() }));
    }
    for id in s.agents.project_replaced() {
        s.emit(
            "shell.agentConfirmation",
            json!({ "confirmationId": id, "outcome": "expired", "reason": "the project was replaced" }),
        );
    }
    let Install { project, repairs, restore } = inst;
    s.app = AppContext::for_document(&project.doc);
    s.timeline.ranges.clear();
    s.timeline.views.clear();
    s.timeline.parameter_rows.clear();
    s.timeline.parameter_rows_hidden = false;
    s.timeline.function_editor = crate::commands::function_editor::EditorState::default();
    if let Some(v) = &restore {
        crate::persistence::restore_session(&mut s.app, &mut s.timeline, &project.doc, v);
    }
    let rev = project.doc.document_rev();
    let id = project.doc.project().id().as_str().to_owned();
    let path = project.path.clone();
    let read_only = project.read_only;
    let base = project.history.steps().first().map(|st| st.id.clone());
    s.project = Some(project);
    s.emit("project.opened", json!({ "projectId": id, "path": path, "readOnly": read_only, "origin": origin.label() }));
    // Each sound asset's format, the missing ones announced, the decodes not yet cached started (M8 C8.1a).
    crate::commands::sound_asset::project_opened(s);
    if let Some(changes) = repairs {
        s.emit(
            "doc.changed",
            json!({ "undoStepId": base, "documentRev": rev, "label": "Repair on Open", "origin": "load", "changes": changes }),
        );
    }
    json!({ "projectId": id, "readOnly": read_only, "documentRev": rev })
}

fn changed_fields(a: &Value, b: &Value) -> Vec<String> {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else { return Vec::new() };
    b.iter().filter(|(k, v)| a.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect()
}

/// `project.unsavedChanges` (01 §11.2 rule 3) for the open project of a session.
pub(crate) fn unsaved_changes(p: &OpenProject) -> CommandError {
    CommandError::with_details(
        "project.unsavedChanges",
        "the project has unsaved changes",
        json!({
            "projectId": p.doc.project().id().as_str(),
            "name": p.doc.project().name(),
            "path": p.path,
            "projectDirty": true,
            "globalLibraryDirty": false,
        }),
    )
    .hint("pass onUnsaved: \"save\" or \"discard\"")
}

/// A Camera view's scene answer from `cx`.
fn camera_answer(cx: &Cx, view: &str) -> Result<crate::canvas::Scene, CommandError> {
    let mut scene = crate::canvas::camera_scene(cx, view)?;
    // Ruling D-79 (finding C44B-R1-03): the drawing tools' overlays and hit targets follow the visibility the ink
    // follows; an element the view does not draw shows none.
    if crate::canvas::shows_current(&scene) {
        scene.contours = crate::contour_gesture::scene_contours(cx);
        scene.fill_mapping = crate::fill_gesture::scene_fill_mapping(cx);
        scene.tool_box = crate::envelope_gesture::scene_tool_box(cx);
        (scene.text_edit, scene.text_boxes) = crate::text_edit::scene_text(cx);
    }
    Ok(scene)
}

impl Core {
    /// Sets (or clears) the label the next staged invocation takes ([`Core::label_override`]'s field).
    pub(crate) fn set_label_override(&mut self, label: Option<&'static str>) {
        self.label_override = label;
    }

    /// Sets (or clears) the typing key of the next staged invocations ([`Core::typing`]'s field).
    pub(crate) fn set_typing(&mut self, text_id: Option<String>) {
        self.typing = text_id;
    }

    pub(crate) fn new(registry: &'static Registry, session: Session, budget: Duration) -> Self {
        Self {
            session: Some(session),
            requests: RequestCache::default(),
            registry,
            simulating: false,
            budget,
            served_from_cache: false,
            call_start: None,
            label_override: None,
            typing: None,
            caught_panics: 0,
        }
    }

    /// Handler panics contained so far (ruling E-29).
    pub(crate) fn caught_panics(&self) -> u64 {
        self.caught_panics
    }

    /// After a contained handler panic and the restored `Rollback` (ruling E-29): counts it, cancels the jobs the call
    /// started (submitted after `jobs_mark`), reports it on stderr and raises the host-only notice, which the person
    /// sees as the call's failure on the status line (D-87).
    fn contained(&mut self, session: &mut Session, e: &CommandError, jobs_mark: u64) {
        self.caught_panics = self.caught_panics.saturating_add(1);
        let cancelled = session.jobs.cancel_since(jobs_mark);
        let command = e.details.get("commandId").and_then(Value::as_str).unwrap_or_default().to_owned();
        let panic = e.details.get("panic").and_then(Value::as_str).unwrap_or_default().to_owned();
        use std::io::Write as _;
        let _ = writeln!(
            std::io::stderr(),
            "toontown: contained handler panic #{n} in `{command}`: {panic}; the call failed and nothing was changed",
            n = self.caught_panics
        );
        session.emit(
            "shell.handlerPanicked",
            json!({ "commandId": command, "count": self.caught_panics, "cancelledJobIds": cancelled }),
        );
    }

    /// The enqueue instant of the caller's request about to run (none for internal work).
    pub(crate) fn set_call_start(&mut self, at: Option<std::time::Instant>) {
        self.call_start = at;
    }

    /// Whether the last `invoke` was answered from the `requestId` cache (C14-R2-03); clears the flag.
    pub(crate) fn take_served_from_cache(&mut self) -> bool {
        std::mem::take(&mut self.served_from_cache)
    }

    /// The origin a call runs with: an agent session registered in the hub gets its current name and grant.
    fn effective_origin(&self, origin: &Origin) -> Origin {
        if let Origin::Agent { session, .. } = origin
            && let Some(s) = self.session.as_ref().and_then(|x| x.agents.sessions.get(session))
        {
            return Origin::Agent { session: session.clone(), name: s.client.clone(), scopes: s.scopes.clone() };
        }
        origin.clone()
    }

    /// Registers an agent session (`agent.session.connected`).
    pub(crate) fn connect_agent(&mut self, c: crate::agents::AgentConnect) -> crate::agents::AgentSession {
        let roots = c.roots.clone();
        let Some(s) = self.session.as_mut() else {
            return crate::agents::AgentHub::default().connect(c, crate::time::now_iso());
        };
        let a = s.agents.connect(c, crate::time::now_iso());
        if !roots.is_empty() {
            s.env.roots.insert(a.session_id.clone(), roots);
        }
        s.emit(
            "agent.session.connected",
            json!({ "sessionId": a.session_id, "client": a.client, "policy": a.policy.as_str() }),
        );
        a
    }

    /// Removes an agent session (`agent.session.disconnected`).
    pub(crate) fn disconnect_agent(&mut self, session: &str, reason: &str) {
        if let Some(s) = self.session.as_mut()
            && s.agents.sessions.remove(session).is_some()
        {
            s.agents.pending.retain(|_, p| p.session != session);
            s.env.roots.remove(session);
            s.emit("agent.session.disconnected", json!({ "sessionId": session, "reason": reason }));
        }
    }

    /// The state an MCP server polls.
    pub(crate) fn agent_status(&self, session: &str) -> crate::agents::AgentStatus {
        self.session
            .as_ref()
            .map_or_else(|| crate::agents::AgentHub::default().status(session), |s| s.agents.status(session))
    }

    /// Appends one activity entry for an agent call (11 §11), and beside the project when persisting is on.
    pub(crate) fn audit(&mut self, entry: crate::agents::ActivityEntry) -> crate::agents::ActivityEntry {
        let Some(s) = self.session.as_mut() else { return entry };
        let e = s.agents.record(entry);
        // The Activity panel appends the entry from this host-only notice (no polling; SI-175); MCP clients never
        // receive `shell.*` notices.
        if let Ok(v) = serde_json::to_value(&e) {
            s.emit("shell.agentActivity", json!({ "entry": v }));
        }
        if s.agents.persist
            && let Some(dir) =
                s.project.as_ref().and_then(|p| p.path.as_ref()).and_then(|p| crate::commands::agent::activity_file(p))
            && let Ok(line) = serde_json::to_string(&e)
        {
            let _ = crate::commands::agent::append_line(&dir, &line);
        }
        e
    }

    fn take_session(&mut self) -> Session {
        self.session.take().unwrap_or_default()
    }

    /// Lends the session to a read-only dry-run context for `f` and takes it back (availability, ruling O-23): no copy
    /// is made, nothing is staged or emitted. `None` when there is no session, or when `f` unwinds (the session is
    /// back either way: it is never moved into the closure).
    pub(crate) fn with_lent_session<T>(&mut self, f: impl FnOnce(&crate::cx::Cx) -> T) -> Option<T> {
        let s = self.session.take()?;
        let cx = crate::cx::Cx::new(s, Origin::User, "availability", true);
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::memo::enabled(|| f(&cx))));
        self.session = Some(cx.into_session());
        out.ok()
    }

    pub(crate) fn session(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    /// A view's composition for the canvas (M4 C4.2b, design note 1 §9; the Camera view, M4 C4.3a, camera-view note
    /// §3; the Top and Side views, M6 C6.1, design note 1 §3): by the view window's type.
    pub(crate) fn canvas_scene(&mut self, view_id: &str) -> Result<crate::canvas::Scene, CommandError> {
        let session = self.session().ok_or_else(crate::cx::no_project)?;
        let ty = session.ui.shell().view(view_id).map(|w| (w.ty, w.clone()));
        match ty {
            Ok((crate::shell::ViewType::Camera, _)) => {
                let view = view_id.to_owned();
                // A drag's held value (M7 design note 5 §2): the scene as its release would leave it, at the revision
                // the document has, since nothing is committed.
                let rev = self.rev();
                let held = self.with_hold(|cx| camera_answer(cx, &view)).map(|mut scene| {
                    scene.document_rev = rev.unwrap_or(scene.document_rev);
                    Ok(scene)
                });
                let scene = held
                    .or_else(|| self.with_lent_session(|cx| camera_answer(cx, &view)))
                    .unwrap_or_else(|| Err(crate::cx::no_project()))?;
                self.keep_particles(view, scene.particles.clone());
                self.particles_ahead();
                return Ok(scene);
            }
            Ok((crate::shell::ViewType::Top | crate::shell::ViewType::Side, _)) => {
                // The Top and Side views' composition (M6 C6.1, design note 1 §3).
                let view = view_id.to_owned();
                return self
                    .with_lent_session(move |cx| crate::canvas::ortho_scene(cx, &view))
                    .unwrap_or_else(|| Err(crate::cx::no_project()));
            }
            _ => {}
        }
        let mut scene = crate::canvas::scene(self.session().ok_or_else(crate::cx::no_project)?, view_id)?;
        // The selection walk needs a context: the session is lent to a read-only one (nothing staged or emitted).
        scene.selection = self.with_lent_session(crate::canvas::selection).transpose()?.flatten();
        scene.contours = self.with_lent_session(crate::contour_gesture::scene_contours).flatten();
        scene.fill_mapping = self.with_lent_session(crate::fill_gesture::scene_fill_mapping).flatten();
        scene.tool_box = self.with_lent_session(crate::envelope_gesture::scene_tool_box).flatten();
        if let Some((edit, boxes)) = self.with_lent_session(crate::text_edit::scene_text) {
            (scene.text_edit, scene.text_boxes) = (edit, boxes);
        }
        Ok(scene)
    }

    /// Keeps what the places of a Camera view's newest answer are made from, for as long as the view is there.
    fn keep_particles(&mut self, view: String, shown: Option<std::sync::Arc<crate::particle_view::Shown>>) {
        let Some(Session { project: Some(p), ui, jobs, swarm_jobs, planar, .. }) = self.session_mut() else { return };
        let viewer = crate::swarm_jobs::Viewer { opening: p.generation, view: view.clone() };
        let runs = std::sync::Arc::clone(&crate::planar::lock(planar).runs);
        swarm_jobs.shown(jobs, &runs, &viewer, &shown.as_ref().map(|s| s.needs()).unwrap_or_default());
        p.particle_views.entry(view).or_default().keep(shown);
        p.particle_views.retain(|view, kept| !kept.is_empty() && ui.shell().view(view).is_ok());
    }

    /// While the scene plays, steps the particles of the next frames before they are asked for ([`crate::swarm_ahead`]).
    fn particles_ahead(&self) {
        let Some(Session { project: Some(p), app, timeline, planar, swarm_jobs, .. }) = self.session() else { return };
        let Some(scene) = app.scene.as_ref().filter(|_| timeline.playback.playing) else { return };
        let len = crate::commands::timeline::length_of(&p.doc, scene);
        let (_, first, last) = crate::commands::timeline::effective_range(&timeline.ranges, scene, len);
        let frames = crate::swarm_ahead::played(app.frame, (first, last), timeline.playback.loop_on);
        crate::swarm_ahead::start(&p.doc, scene, (frames, first), planar, swarm_jobs);
    }

    /// What the places of a Camera view's particles need ([`crate::particle_view`]).
    pub(crate) fn plan_places(
        &self,
        r: &crate::particle_view::PlacesRequest,
    ) -> Result<crate::offload::Planned, CommandError> {
        let s = self.session().ok_or_else(crate::cx::no_project)?;
        let p = s.project.as_ref().ok_or_else(crate::cx::no_project)?;
        let kept = p.particle_views.get(&r.view_id);
        let with =
            crate::particle_view::With { cache: s.planar.clone(), jobs: s.jobs.clone(), swarms: s.swarm_jobs.clone() };
        let work = crate::particle_view::plan(r, (p.generation, kept), with)?;
        Ok(crate::offload::Planned::new(p.generation, work))
    }

    /// What the pictures of a block's sprites need ([`crate::sprite_view`]).
    pub(crate) fn plan_sprites(
        &self,
        r: &crate::sprite_view::SpritesRequest,
    ) -> Result<crate::offload::Planned, CommandError> {
        let s = self.session().ok_or_else(crate::cx::no_project)?;
        let p = s.project.as_ref().ok_or_else(crate::cx::no_project)?;
        let kept = p.particle_views.get(&r.view_id);
        let work = crate::sprite_view::plan(r, (p.generation, kept), Some(p.store.blobs.clone()), s.planar.clone())?;
        Ok(crate::offload::Planned::new(p.generation, work))
    }

    /// What the picture of a Camera view needs ([`crate::effect_picture`]), a drag's held value in it.
    pub(crate) fn plan_view_picture(
        &mut self,
        r: &crate::effect_picture::PictureRequest,
    ) -> Result<crate::offload::Planned, CommandError> {
        let p = self.session().and_then(|s| s.project.as_ref()).ok_or_else(crate::cx::no_project)?;
        let (rev, generation) = (p.doc.document_rev(), p.generation);
        let held = self.with_hold(|cx| crate::effect_picture::plan(cx, r, rev));
        let work = match held {
            Some(work) => work,
            None => self
                .with_lent_session(|cx| crate::effect_picture::plan(cx, r, rev))
                .unwrap_or_else(|| Err(crate::cx::no_project()))?,
        };
        Ok(crate::offload::Planned::new(generation, work))
    }

    /// The snapshot an interactive canvas payload is built from (M4 C4.2b; design note 1 §6): the document by
    /// reference count, the drawing (`drawing` or the current one), the planar cache's handle and the blob store.
    pub(crate) fn canvas_source(&self, drawing: Option<&str>) -> Result<crate::canvas::CanvasSource, CommandError> {
        let s = self.session().ok_or_else(crate::cx::no_project)?;
        let p = s.project.as_ref().ok_or_else(crate::cx::no_project)?;
        let id = match drawing {
            Some(d) => tt_model::Id::parse(d)?,
            None => s.app.current_drawing(&p.doc).ok_or_else(|| {
                CommandError::with_details("drawing.noTarget", "there is no current drawing", serde_json::json!({}))
            })?,
        };
        // The drawing's selected objects (local ids), for the selection parts (preview note §3).
        let prefix = format!("{}/", id.as_str());
        let selection = s
            .app
            .selection_of("drawing")
            .into_iter()
            .filter_map(|k| k.strip_prefix(&prefix).map(str::to_owned))
            .collect();
        Ok(crate::canvas::CanvasSource {
            doc: p.doc.clone(),
            drawing: id,
            styles: crate::commands::colour_model::styles_in(
                &p.doc,
                crate::camera_view::shown_scene(&s.app, &p.doc).as_ref(),
            ),
            selection,
            cache: s.planar.clone(),
            blobs: Some(p.store.blobs.clone()),
        })
    }

    /// A skin element's payload source as the Camera view `view_id` draws it now (TTSK, `docs/canvas-format.md` §19.4):
    /// `ref.notFound` for an element the view does not draw deformed.
    pub(crate) fn skin_source(
        &mut self,
        view_id: &str,
        element: &str,
    ) -> Result<crate::canvas::SkinSource, CommandError> {
        let id = tt_model::Id::parse(element)?;
        let view = view_id.to_owned();
        let found = self
            .with_lent_session(|cx| crate::canvas::skin_entry(cx, &view, &id))
            .unwrap_or_else(|| Err(crate::cx::no_project()))?;
        let Some((drawing, placement)) = found else {
            return Err(CommandError::with_details(
                "ref.notFound",
                format!("`{element}` is not drawn deformed in `{view_id}`"),
                serde_json::json!({ "elementId": element, "viewId": view_id }),
            ));
        };
        let rev = *self
            .session()
            .and_then(|s| s.project.as_ref())
            .and_then(|p| p.doc.drawing(&drawing))
            .ok_or_else(crate::cx::no_project)?
            .rev();
        let stamp = placement.stamp(&id, &drawing, rev);
        let canvas = self.canvas_source(Some(drawing.as_str()))?;
        Ok(crate::canvas::SkinSource { canvas, element: id, placement, stamp })
    }

    pub(crate) fn session_mut(&mut self) -> Option<&mut Session> {
        self.session.as_mut()
    }

    pub(crate) fn registry(&self) -> &'static Registry {
        self.registry
    }

    fn rev(&self) -> Option<u64> {
        self.session.as_ref().and_then(|s| s.project.as_ref()).map(|p| p.doc.document_rev())
    }

    /// Repairs the context after a change and emits the state events.
    pub(crate) fn settle(s: &mut Session, before: &Observed) {
        crate::effect_preview::settle(s);
        let opening = s.project.as_ref().map(|p| p.generation);
        let there = |v: &crate::swarm_jobs::Viewer| {
            let camera = s.ui.shell().view(&v.view).is_ok_and(|w| w.ty == crate::shell::ViewType::Camera);
            Some(v.opening) == opening && camera && s.ui.panel_visible(&v.view)
        };
        s.swarm_jobs.follow(&s.jobs, there);
        if let Some(p) = &s.project {
            let doc = p.doc.clone();
            let cache = s.planar.clone();
            let zones = |d: &str, z: &str| crate::planar::zone_exists(&cache, &doc, d, z);
            let lists = |app: &crate::app::AppContext| -> Vec<crate::app::Ids> {
                std::iter::once(app.selection.ids.clone()).chain(app.selections.values().cloned()).collect()
            };
            let key = (p.generation, doc.document_rev());
            let unchanged = s.selection_checked.as_ref().is_some_and(|(opening, rev, before)| {
                let now = lists(&s.app);
                *opening == key.0
                    && *rev == key.1
                    && before.len() == now.len()
                    && before.iter().zip(&now).all(|(a, b)| std::sync::Arc::ptr_eq(a, b))
            });
            let colour_before = (s.app.colour.clone(), s.app.palette.clone());
            s.app.follow_removed_colour(before.colour_palette.as_deref(), &doc);
            s.app.repair_checked(&doc, Some(&zones), !unchanged);
            s.selection_checked = Some((key.0, key.1, lists(&s.app)));
            // 03 §2.4 (M7 design note 1 §3): a current colour or palette the document moved is announced like one
            // `colour.current.set` changed (a handler that sets them emits its own event before this point).
            if (s.app.colour.clone(), s.app.palette.clone()) != colour_before {
                let payload = crate::commands::colour_swatch::current_changed_payload(&s.app);
                s.emit("colour.current.changed", payload);
            }
            // Ruling G-5 condition 3: the colour editor's target, its style or its palette deleted by anyone closes
            // the editor; the window drops its pending edit and says why.
            crate::commands::colour_ui::repair(s, &doc);
        }
        // The function editor's selected frames follow its selection and, with Sync on, the current frame (F-67).
        crate::commands::function_editor::follow(s, before.cells.3, before.editor_selection.as_ref());
        crate::commands::colour_ui::follow(s, &before.colour_editor);
        let after = observe(s);
        let mut changed = changed_fields(&before.state, &after.state);
        if after.selection != before.selection && !changed.iter().any(|c| c == "selection") {
            changed.push("selection".to_owned());
        }
        if !changed.is_empty() {
            let full = serde_json::to_value(crate::commands::app::app_state(s)).unwrap_or(Value::Null);
            if changed.iter().any(|c| c == "selection")
                && let Some(sel) = full.get("selection")
            {
                s.emit("edit.selection.changed", json!({ "context": sel.get("context"), "ids": sel.get("ids") }));
            }
            if (changed.iter().any(|c| c == "workspace") || after.arrangement != before.arrangement)
                && let Some(w) = after.state.get("workspace")
            {
                s.emit("workspace.changed", w.clone());
            }
            s.emit("app.state.changed", json!({ "changed": changed, "state": full }));
        } else if after.arrangement != before.arrangement
            && let Some(w) = after.state.get("workspace")
        {
            // The arrangement changed without any app-state field (a float moved, a panel re-docked in a modified
            // workspace): announced all the same.
            s.emit("workspace.changed", w.clone());
        }
        // One `cell.selection.changed` per invocation that moved the current position or changed the cell or row
        // selection, whichever command caused it (an explicit selection, a creation, a hidden current column, a
        // deletion repaired here; C31-R1-03).
        if after.cells != before.cells && s.project.is_some() {
            let payload = crate::commands::timing::cell_selection_state(&s.app);
            s.emit("cell.selection.changed", payload);
        }
        let scrub = crate::commands::playback::settle_timeline(
            s,
            before.scene.as_ref(),
            before.cells.3,
            before.range,
            &before.view,
        );
        // The audio output follows what the session wants heard (design note 1 §6-§8).
        crate::sound_engine::settle(s, scrub);
        // Whether a one-shot plays, told to the window on a change: its Escape then stops it (07 D12). One that sounded
        // to its end is seen at the next call.
        let playing = s.audio.oneshot.is_some();
        if playing != s.audio.oneshot_told {
            s.audio.oneshot_told = playing;
            s.emit("shell.soundOneShot", serde_json::json!({ "playing": playing }));
        }
        // The function editor follows the selection and the document (05 §11.1): the window reads it again on a change.
        let editor = crate::commands::function_editor::notice(s);
        if editor != before.editor {
            s.emit("shell.functionEditor", editor);
        }
        if after.history != before.history
            && let Some(p) = &s.project
        {
            let top = p.history.top();
            s.emit(
                "edit.history.changed",
                json!({
                    "position": p.history.position(),
                    "entryCount": p.history.len(),
                    "lastLabel": top.map(|t| t.label.clone()),
                    "source": top.map(|t| t.origin.source()),
                }),
            );
        }
        if after.dirty != before.dirty
            && let Some(d) = after.dirty
        {
            s.emit("project.dirty.changed", json!({ "projectDirty": d, "globalLibraryDirty": false }));
        }
        // D-58: an in-app confirmation is bound to the document revision; a change ends it (the held call answers
        // `confirmation.expired`; the sheet says why).
        let rev = s.project.as_ref().map(|p| p.doc.document_rev());
        for id in s.agents.expire_stale(rev) {
            s.emit(
                "shell.agentConfirmation",
                json!({ "confirmationId": id, "outcome": "expired", "reason": "the document changed" }),
            );
        }
        if after.drawing != before.drawing {
            s.env.save_drawing(&after.drawing);
            for n in s.env.take_notices() {
                s.emit("ui.message.shown", n);
            }
        }
        if after.workspaces != before.workspaces {
            s.env.save_workspaces(&after.workspaces);
            for n in s.env.take_notices() {
                s.emit("ui.message.shown", n);
            }
        }
    }

    /// One invocation, with `requestId` idempotency (C12-R1-06/22).
    /// Whether `command` is a query (registry kind): it changes nothing.
    /// A standalone probed query (a notice-only link): its caller's cancellation does not refuse it at a boundary. A
    /// query step of a cancelled batch is refused like any later step.
    fn is_query(&self, command: &str) -> bool {
        crate::notice_only_link() && self.registry.get(command).is_some_and(|e| e.spec.kind == tt_registry::Kind::Query)
    }

    /// Whether `command` is a job command (registry kind): its handler starts its job.
    fn is_job(&self, command: &str) -> bool {
        self.registry.get(command).is_some_and(|e| e.spec.kind == tt_registry::Kind::Job)
    }

    /// Runs `inv` up to its picture ([`crate::cx::Cx::picture`]) as a dry run: nothing it did stays, and the call
    /// itself checks everything again when it delivers the picture.
    pub(crate) fn plan_picture(&mut self, inv: &Invocation) -> Plan {
        if let Some(id) = &inv.options.request_id {
            let again = match self.requests.lookup(&inv.origin.session_key(), id, fingerprint(inv)) {
                Lookup::Miss => true,
                // A remembered question answered with its token runs the command (see `invoke_inner`).
                Lookup::Hit(env) => {
                    env.status == crate::types::Status::NeedsConfirmation && inv.options.confirm_token.is_some()
                }
                _ => false,
            };
            if !again {
                return Plan::None;
            }
        }
        let origin = self.effective_origin(&inv.origin);
        let Some(entry) = self.registry.get(&inv.command).copied() else { return Plan::None };
        let Some(offload) = self.session.as_ref().map(|s| s.offload.clone()) else { return Plan::None };
        offload.plan();
        let (params, opts) = (inv.params.clone(), inv.options.clone());
        let mut caught = false;
        let env = self.run_staged(&origin, &inv.command, entry.id(), "", true, |cx| {
            if opts.person {
                crate::person::person_rule(cx, entry.id(), &params)?;
            }
            run_step(cx, &entry, params, &opts).inspect_err(|e| caught = is_caught_panic(e))
        });
        let rev = env.document_rev;
        match offload.planned() {
            Some(p) => Plan::Work(p, rev),
            None if caught => Plan::Answer(Box::new(env)),
            None => Plan::None,
        }
    }

    pub(crate) fn invoke(&mut self, inv: &Invocation) -> Envelope {
        let mut env = self.invoke_inner(inv);
        crate::label_cancellation(&mut env);
        // The Text tool's session ends when its condition holds (design note 5 §2), after every accepted call.
        if env.is_ok() && !self.simulating && !self.is_query(&inv.command) {
            crate::text_edit::settle(self, &inv.origin);
        }
        env
    }

    fn invoke_inner(&mut self, inv: &Invocation) -> Envelope {
        self.served_from_cache = false;
        // Before the handler runs (a job command would start its job) and before its `requestId` is looked up or
        // remembered: a cancelled request is not run (ADR-0020 decision 8, C34-R2-01).
        if let Err(e) = cancelled_check_for(&inv.command, self.is_query(&inv.command)) {
            return Envelope::error(e, self.rev());
        }
        let Some(id) = inv.options.request_id.clone().filter(|_| !self.simulating) else { return self.run(inv) };
        let session = inv.origin.session_key();
        let fp = fingerprint(inv);
        match self.requests.lookup(&session, &id, fp) {
            // The remembered outcome is a confirmation and this retry carries its token (by the agent, or by the
            // server after an accepted or declined elicitation): the logical call is settled now, and its final
            // outcome replaces the remembered one, so a later retry of the requestId returns it (C14-R1-04).
            Lookup::Hit(env)
                if env.status == crate::types::Status::NeedsConfirmation
                    && inv.options.confirm_token.is_some()
                    && env.result.as_ref().and_then(|r| r.get("confirmToken")).and_then(Value::as_str)
                        == inv.options.confirm_token.as_deref() =>
            {
                let settled = self.run(inv);
                self.requests.settle(&session, &id, settled.clone());
                settled
            }
            Lookup::Hit(env) => {
                self.served_from_cache = true;
                *env
            }
            Lookup::Refused(e) => Envelope::error(e, self.rev()),
            // Only `job.wait` is in flight across calls, and it is answered by `wait_begin`; an identical call that
            // reaches this route while its twin is pending is told so rather than run twice.
            Lookup::InFlight => Envelope::error(
                CommandError::with_details(
                    "request.conflict",
                    format!("requestId `{id}` is in use by a call in progress"),
                    json!({ "requestId": id, "originalCommand": inv.command, "inProgress": true }),
                ),
                self.rev(),
            ),
            Lookup::Miss => {
                let env = self.run(inv);
                // A request refused because it was cancelled before its commit never happened: nothing is remembered,
                // so a retry executes once (ADR-0020 decision 8, C34-R2-01). A commit that got there first stands and
                // is remembered.
                if !(env.status == crate::types::Status::Error && crate::request_cancelled()) {
                    self.requests.insert(&session, &id, fp, &inv.command, env.clone());
                }
                env
            }
        }
    }

    /// The session limits of agent submissions (11 §6.5), checked once here for every entry point: protocol
    /// wrappers, typed tools, batches and batch scripts (C14-R1-11). `steps`: the size of a batch being admitted;
    /// `job`: a job command being admitted.
    fn admit(&self, origin: &Origin, steps: Option<usize>, job: Option<&str>) -> Result<(), CommandError> {
        let Origin::Agent { .. } = origin else { return Ok(()) };
        let Some(s) = self.session.as_ref() else { return Ok(()) };
        let limits = &s.agents.limits;
        if let Some(n) = steps
            && n > limits.max_batch_steps as usize
        {
            return Err(CommandError::with_details(
                codes::LIMIT_EXCEEDED,
                format!("a batch of this session has at most {} steps", limits.max_batch_steps),
                json!({ "limit": "maxBatchSteps", "value": limits.max_batch_steps, "actual": n }),
            ));
        }
        if let Some(command) = job {
            let running = s.jobs.list(None, Some(&origin.session_key())).iter().filter(|j| !j.state.is_final()).count();
            if running >= limits.max_jobs as usize {
                return Err(CommandError::with_details(
                    codes::LIMIT_EXCEEDED,
                    format!("this session already runs {running} job(s); the limit is {}", limits.max_jobs),
                    json!({ "limit": "maxJobs", "value": limits.max_jobs, "commandId": command }),
                )
                .hint("wait for a job with job_wait, or cancel one"));
            }
        }
        Ok(())
    }

    fn run(&mut self, inv: &Invocation) -> Envelope {
        // An agent session's grant is the hub's (11 §6.1; `agent.session.grant` applies to the next call).
        let resolved = Invocation { origin: self.effective_origin(&inv.origin), ..inv.clone() };
        let inv = &resolved;
        let Some(entry) = self.registry.get(&inv.command).copied() else {
            return Envelope::error(unknown(&inv.command, self.registry), self.rev());
        };
        if !self.simulating
            && !inv.options.dry_run
            && let Err(e) =
                self.admit(&inv.origin, None, (entry.spec.kind == Kind::Job).then_some(inv.command.as_str()))
        {
            return Envelope::error(e, self.rev());
        }
        // A command that declares its own `dryRun` parameter (doc.object.patch, doc.import.json, doc.repair) is a dry
        // run when it is set, exactly as with the invocation option.
        let dry = inv.options.dry_run || param_dry_run(&entry, &inv.params);
        let label =
            entry.command.and_then(|c| c.decl.undo).map(str::to_owned).unwrap_or_else(|| entry.spec.summary.to_owned());
        let fingerprint = crate::agents::fingerprint(entry.id(), &inv.params);
        let (token, confirm) = (inv.options.confirm_token.clone(), inv.options.confirm);
        let (params, opts) = (inv.params.clone(), inv.options.clone());
        // Ruling G-46 item 1: a person's release of an effect's slider names its press.
        let release = opts.effect_press.filter(|_| inv.origin == Origin::User);
        let env = self.run_staged(&inv.origin, &inv.command, entry.id(), &label, dry, |cx| {
            cx.set_confirmation(token, confirm, fingerprint);
            cx.set_editor_session(opts.editor_session);
            // Ruling D-83 item 3: the person's contextual edit of the current target, whatever the input (a key, a Tool
            // options or Properties control, a menu or context-menu item), follows the gesture path's rule.
            if opts.person {
                crate::person::person_rule(cx, entry.id(), &params)?;
            }
            if let Some(press) = release {
                crate::effect_preview::release_rule(cx, entry.id(), &params, press)?;
            }
            run_step(cx, &entry, params, &opts)
        });
        if !dry && let (Some(press), Some(s)) = (release, self.session.as_mut()) {
            s.fx_press.end(press);
        }
        // A drag's release ends its held value, also a refused one and one that changed nothing (M7 design note 5 §2).
        if !dry
            && inv.origin == Origin::User
            && let Some(s) = self.session.as_mut()
            && s.fx_hold.as_ref().is_some_and(|h| h.is_of(entry.id()))
        {
            s.fx_hold = None;
        }
        env
    }

    /// One invocation's staging and acceptance: `step` runs on the invocation's working session (in a fresh [`Cx`]),
    /// its staged document changes become one transaction labelled by the command (`default_label` unless the step
    /// set one), and [`Core::accept`] keeps all of it or none. Commands come here through [`Core::run`]; a job that
    /// commits an edit (`draw.vectorize.run`, M2 C2.4) posts a step here, so it has the same atomicity, undo step,
    /// cancellation and event contracts as a command.
    pub(crate) fn run_staged(
        &mut self,
        origin: &Origin,
        command: &str,
        id: &'static str,
        default_label: &str,
        dry: bool,
        step: impl FnOnce(&mut Cx) -> Result<Value, CommandError>,
    ) -> Envelope {
        let forced = self.label_override.take();
        let typing = self.typing.clone();
        let session = self.take_session();
        let before = observe(&session);
        let rollback = Rollback::take(&session);
        let jobs_mark = session.jobs.watermark();
        let mut cx = Cx::new(session, origin.clone(), id, dry);
        let outcome = step(&mut cx).and_then(|result| {
            let label = forced
                .map(str::to_owned)
                .or_else(|| cx.label().map(str::to_owned))
                .unwrap_or_else(|| default_label.to_owned());
            let mut txns = cx.take_txns();
            if let Some(t) = cx.finish_staged(label)? {
                txns.push(t);
            }
            let run = typing.or_else(|| cx.take_run());
            for t in &mut txns {
                if t.kind == TxnKind::Step {
                    t.typing.clone_from(&run);
                }
            }
            Ok((result, txns))
        });
        let warnings = cx.take_warnings();
        let targets = cx.take_targets();
        let effects = cx.take_effects();
        let mut session = cx.into_session();
        let rev_before = session.project.as_ref().map(|p| p.doc.document_rev());
        let env = match outcome {
            Err(e) => {
                rollback.apply(&mut session);
                if is_caught_panic(&e) {
                    self.contained(&mut session, &e, jobs_mark);
                }
                let mut env = needs_confirmation(&mut session, e, rev_before);
                env.warnings = warnings;
                env
            }
            Ok((result, txns)) => {
                let changes: Vec<ChangeRecord> = txns.iter().flat_map(|t| t.changes.iter().cloned()).collect();
                let last_rev = txns.last().map(|t| t.rev);
                let (changes, truncated, since) = cap(changes, rev_before.unwrap_or(0));
                let mut env = Envelope::ok(result, rev_before);
                env.targets = targets;
                env.warnings = warnings;
                env.changes = changes;
                env.changes_truncated = truncated;
                env.changes_since = since;
                if dry {
                    let refused = frozen_guard(&session, &txns);
                    rollback.apply(&mut session);
                    env.dry_run = true;
                    if let Err(e) = refused {
                        env = Envelope::error(e, rev_before);
                    }
                } else {
                    match self.accept(&mut session, rollback, txns, effects, origin, command) {
                        Ok((u, published)) => {
                            env.undo = u;
                            env.document_rev = last_rev.or(rev_before);
                            env.committed = !self.simulating;
                            if let Err(e) = published {
                                env = publish_failed(env, e);
                            }
                        }
                        Err(e) => env = Envelope::error(e, rev_before),
                    }
                }
                if env.document_rev.is_none() {
                    env.document_rev = session.project.as_ref().map(|p| p.doc.document_rev());
                }
                env
            }
        };
        if !dry {
            Self::settle(&mut session, &before);
        }
        self.session = Some(session);
        env
    }

    /// Runs `f` on a clone of the session and discards everything it did (a dry-run sequential batch, C12-R1-03).
    fn simulate<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.session.clone();
        let was = self.simulating;
        self.simulating = true;
        // What the simulated calls do to the preview's frames is discarded too.
        if let Some(s) = self.session.as_mut() {
            let copy = crate::preview_cache::lock(&s.previews).copy();
            s.previews = std::sync::Arc::new(std::sync::Mutex::new(copy));
            // Nor does it end what is simulated for the views.
            s.swarm_jobs = std::sync::Arc::default();
        }
        let out = f(self);
        self.simulating = was;
        self.session = saved;
        out
    }

    /// A batch (11 §7.3).
    pub(crate) fn batch(&mut self, req: &BatchRequest, origin: &Origin) -> Envelope {
        let mut env = self.batch_inner(req, origin);
        crate::label_cancellation(&mut env);
        env
    }

    fn batch_inner(&mut self, req: &BatchRequest, origin: &Origin) -> Envelope {
        let resolved = self.effective_origin(origin);
        let origin = &resolved;
        if req.steps.is_empty() || req.steps.len() > MAX_BATCH_STEPS {
            return Envelope::error(
                CommandError::with_details(
                    if req.steps.is_empty() { codes::ARG_INVALID } else { codes::LIMIT_EXCEEDED },
                    format!("a batch has 1–{MAX_BATCH_STEPS} steps"),
                    json!({ "pointer": "/steps", "limit": MAX_BATCH_STEPS, "actual": req.steps.len() }),
                ),
                self.rev(),
            );
        }
        if let Err(e) = self.admit(origin, Some(req.steps.len()), None) {
            return Envelope::error(e, self.rev());
        }
        // Atomic groups (C14-R3-02) run as steps of a sequential batch only: an atomic batch (or a group) cannot
        // contain one.
        if req.atomic
            && let Some((i, _)) = req.steps.iter().enumerate().find(|(_, s)| s.id == GROUP_STEP)
        {
            return Envelope::error(
                CommandError::with_details(
                    "batch.nestedGroup",
                    format!("step {} is an atomic group; groups cannot be nested in an atomic batch or a group", i + 1),
                    json!({ "stepIndex": i + 1, "pointer": format!("/steps/{i}") }),
                )
                .hint("make the outer batch sequential (atomic: false)"),
                self.rev(),
            );
        }
        if req.atomic
            && let Some((i, s)) = req
                .steps
                .iter()
                .enumerate()
                .find(|(_, s)| self.registry.get(&s.id).is_some_and(|e| e.spec.kind == Kind::Job))
        {
            return Envelope::error(
                CommandError::with_details(
                    codes::BATCH_JOB_NOT_ALLOWED,
                    format!("step {} (`{}`) is a job; jobs cannot run inside an atomic batch", i + 1, s.id),
                    json!({ "stepIndex": i + 1, "commandId": s.id }),
                ),
                self.rev(),
            );
        }
        // `expectRev` guards one transaction: an atomic batch or group. A sequential batch commits step by step, so a
        // single precondition would not hold for its later steps (ADR-0015 §13).
        if !req.atomic && !req.expect_rev.is_empty() {
            return Envelope::error(
                CommandError::with_details(
                    codes::ARG_INVALID,
                    "expectRev applies to an atomic batch or an atomic group step, not to a sequential batch",
                    json!({ "pointer": "/expectRev" }),
                )
                .hint("put the steps it guards in an atomic group step: {\"id\": \"batch\", \"params\": {label, steps, expectRev}}"),
                self.rev(),
            );
        }
        if req.atomic { self.batch_atomic(req, origin) } else { self.batch_sequential(req, origin) }
    }

    /// An atomic group step of a sequential batch (C14-R3-02): `params` is a batch (`label`, `steps`, `atomic`
    /// absent or `true`) run as one transaction.
    fn group_step(&mut self, params: &Value, origin: &Origin) -> Envelope {
        let group: BatchRequest = match serde_json::from_value(params.clone()) {
            Ok(g) => g,
            Err(e) => {
                return Envelope::error(
                    CommandError::with_details(
                        codes::ARG_INVALID,
                        format!("an atomic group step needs a batch as its params: {e}"),
                        json!({ "pointer": "/params" }),
                    ),
                    self.rev(),
                );
            }
        };
        if !group.atomic {
            return Envelope::error(
                CommandError::with_details(
                    codes::ARG_INVALID,
                    "a group step is atomic: its params cannot set atomic: false",
                    json!({ "pointer": "/params/atomic" }),
                ),
                self.rev(),
            );
        }
        self.batch(&group, origin)
    }

    fn batch_sequential(&mut self, req: &BatchRequest, origin: &Origin) -> Envelope {
        if req.dry_run && !self.simulating {
            // Run the real sequence on a clone of the session: every step sees the simulated earlier steps, and
            // nothing leaves the clone (C12-R1-03).
            let mut real = req.clone();
            real.dry_run = false;
            let rev = self.rev();
            let mut env = self.simulate(|core| core.batch_sequential(&real, origin));
            env.dry_run = true;
            env.undo = None;
            env.document_rev = rev;
            for s in env.steps.iter_mut().flatten() {
                s.dry_run = true;
                s.undo = None;
            }
            return env;
        }
        // The batch's waits are bounded by its caller's deadline: measured from when the request was enqueued, so the
        // margin is left for the rest of the batch and the reply, not spent on queueing.
        let started = self.call_start.unwrap_or_else(std::time::Instant::now);
        let mut steps: Vec<Envelope> = Vec::new();
        let mut names: BTreeMap<String, usize> = BTreeMap::new();
        let mut failed: Option<(usize, CommandError)> = None;
        for (i, step) in req.steps.iter().enumerate() {
            let env = if step.id == GROUP_STEP {
                // An atomic group: one transaction and one undo step, exactly like `batch {atomic: true}`; its steps'
                // references are relative to the group (C14-R3-02).
                self.group_step(&step.params, origin)
            } else {
                match resolve_refs(&step.params, &steps, &names) {
                    Ok(params) => {
                        let inv = Invocation {
                            command: step.id.clone(),
                            params,
                            options: InvokeOptions::default(),
                            origin: origin.clone(),
                        };
                        let env = crate::particles::in_batch(|| self.invoke(&inv));
                        self.finish_batched_wait(&inv, env, started)
                    }
                    Err(e) => Envelope::error(e, self.rev()),
                }
            };
            if let Some(n) = &step.name {
                names.insert(n.clone(), i);
            }
            let ok = env.is_ok();
            if !ok && failed.is_none() {
                failed = env.error.clone().map(|e| (i, e));
            }
            steps.push(env);
            if !ok && req.stop_on_error {
                break;
            }
        }
        let mut env = match failed {
            Some((i, e)) => Envelope::error(step_failed(i, &req.steps[i].id, e), self.rev()),
            None => Envelope::ok(json!({ "stepCount": steps.len() }), self.rev()),
        };
        env.changes = steps.iter().flat_map(|s| s.changes.iter().cloned()).take(CHANGES_CAP).collect();
        env.steps = Some(steps);
        env
    }

    /// A `job.wait` step of a sequential batch waits like a direct call (C12-R2-07): on the job table's condition
    /// variable for its `timeoutMs`, bounded by what remains of the watchdog budget of the batch call (minus a margin
    /// for the rest of the batch), so the caller still gets an answer. Ownership and parameters were checked by the
    /// invocation that returned the pending record.
    fn finish_batched_wait(&mut self, inv: &Invocation, env: Envelope, started: std::time::Instant) -> Envelope {
        if inv.command != "job.wait" {
            return self.finish_batched_job(inv, env, started);
        }
        let pending = env.result.as_ref().is_some_and(|r| r.get("timedOut") == Some(&Value::Bool(true)));
        if !env.is_ok() || !pending {
            return env;
        }
        let Ok(p) = tt_registry::decode_params::<crate::commands::job::WaitParams>(inv.params.clone()) else {
            return env;
        };
        let margin = self.budget / 10;
        let left = self.budget.saturating_sub(started.elapsed()).saturating_sub(margin);
        let wait = Duration::from_millis(p.timeout_ms).min(left);
        if wait.is_zero() {
            return env;
        }
        let Some(jobs) = self.session.as_ref().map(|s| s.jobs.clone()) else { return env };
        // A `job.wait` step stops waiting when the batch's request is cancelled, like a waited job step.
        let Some(waited) = crate::wait_sliced(&jobs, &p.job_id, wait, &crate::request_cancelled) else {
            return Envelope::error(
                CommandError::with_details(
                    tt_registry::codes::COMMAND_TIMEOUT,
                    format!("the request was cancelled by its caller; job `{}` continues", p.job_id),
                    json!({ "jobId": p.job_id, "reason": "cancelled" }),
                ),
                self.rev(),
            );
        };
        let outcome = waited.and_then(|(record, timed_out)| crate::commands::job::wait_result(record, timed_out));
        match outcome {
            Ok(result) => Envelope::ok(result, self.rev()),
            Err(e) => Envelope::error(e, self.rev()),
        }
    }

    /// `wait: true` of a job command in a sequential batch (09 §11.1 item 4; found by E1 in M3 C3.4): the step waits
    /// for its job like a `job.wait` step, bounded by what remains of the batch's watchdog budget minus the margin, and
    /// answers as a direct call does ([`crate::wait_envelope`]).
    fn finish_batched_job(&mut self, inv: &Invocation, env: Envelope, started: std::time::Instant) -> Envelope {
        if inv.params.get("wait") != Some(&Value::Bool(true)) || !env.is_ok() {
            return env;
        }
        let Some(job) = env
            .result
            .as_ref()
            .and_then(|r| r.get("jobId"))
            .and_then(Value::as_str)
            .filter(|j| *j != "dryRun")
            .map(str::to_owned)
        else {
            return env;
        };
        let margin = self.budget / 10;
        let left = self.budget.saturating_sub(started.elapsed()).saturating_sub(margin);
        let Some(jobs) = self.session.as_ref().map(|s| s.jobs.clone()) else { return env };
        // The batch's own request cancellation (its watchdog token, marked by a timed-out or cancelling caller) ends
        // the wait (ADR-0020 decision 8).
        crate::wait_envelope(&jobs, &job, left, self.rev(), &crate::request_cancelled)
    }

    fn batch_atomic(&mut self, req: &BatchRequest, origin: &Origin) -> Envelope {
        let session = self.take_session();
        let before = observe(&session);
        let rollback = Rollback::take(&session);
        let jobs_mark = session.jobs.watermark();
        let rev_before = session.project.as_ref().map(|p| p.doc.document_rev());
        let mut cx = Cx::new(session, origin.clone(), "batch", req.dry_run);
        cx.set_atomic_batch(true);
        let mut steps: Vec<Envelope> = Vec::new();
        let mut names: BTreeMap<String, usize> = BTreeMap::new();
        let mut failed: Option<(usize, CommandError)> = None;
        let opts = InvokeOptions { dry_run: req.dry_run, ..InvokeOptions::default() };
        // The batch's `expectRev` is checked once, before its first step, against the state the transaction starts
        // from; a mismatch refuses the whole batch with `rev.conflict` and runs nothing (C14-R3-02).
        let expect: Vec<(String, u64)> = req.expect_rev.iter().map(|(k, v)| (k.clone(), *v)).collect();
        let precondition = if expect.is_empty() { Ok(()) } else { check_expect_rev(&cx, &expect) };
        let to_run = if precondition.is_ok() { req.steps.as_slice() } else { &[] };
        for (i, step) in to_run.iter().enumerate() {
            cx.set_step(Some(i));
            let mut preview = false;
            let mut savepoint = None;
            let outcome =
                resolve_refs(&step.params, &steps, &names).and_then(|params| match self.registry.get(&step.id) {
                    Some(entry) => {
                        // A step that sets its own `dryRun` previews inside the batch and leaves no trace in it
                        // (10 AG-02; C12-R1-03).
                        preview = param_dry_run(entry, &params);
                        if preview {
                            savepoint = Some(cx.savepoint());
                        }
                        crate::particles::in_batch(|| run_step(&mut cx, entry, params, &opts))
                    }
                    None => Err(unknown(&step.id, self.registry)),
                });
            if let Some(n) = &step.name {
                names.insert(n.clone(), i);
            }
            let rev_now = cx.predicted_rev().ok().or(rev_before);
            if let Some(sp) = savepoint {
                cx.rollback_to(sp);
            }
            match outcome {
                Ok(result) => {
                    let mut env = Envelope::ok(result, rev_now);
                    env.warnings = cx.take_warnings();
                    env.targets = cx.take_targets();
                    env.dry_run = preview;
                    steps.push(env);
                }
                Err(mut e) => {
                    // The cause is carried before the error is copied into the step and the `batch.stepFailed`
                    // wrapper (C34-R4-01).
                    crate::label_cancelled_error(&mut e);
                    let mut env = Envelope::error(e.clone(), rev_before);
                    env.warnings = cx.take_warnings();
                    steps.push(env);
                    failed = Some((i, e));
                    break;
                }
            }
        }
        cx.set_step(None);
        // A save inside the batch stamps `modifiedAt` into the batch's own changes: one transaction, one undo step,
        // and the written file is the revision the batch commits (C13-R2-01).
        if failed.is_none()
            && precondition.is_ok()
            && !req.dry_run
            && let Some(now) = cx.pending_batch_save()
            && let Err(e) = crate::persistence::stamp_staged(&mut cx, &now)
        {
            failed = Some((req.steps.len().saturating_sub(1), e));
        }
        let panicked = failed.as_ref().and_then(|(_, e)| is_caught_panic(e).then(|| e.clone()));
        let committed = match (precondition, failed) {
            (Err(e), _) => Err(e),
            (Ok(()), Some((i, e))) => Err(step_failed(i, &req.steps[i].id, e)),
            (Ok(()), None) => {
                // Anything sealed during the batch belongs to its single commit.
                let sealed = cx.take_txns();
                if sealed.is_empty() {
                    cx.finish_staged(req.label.clone())
                } else {
                    Err(CommandError::new(codes::INTERNAL, "an atomic batch sealed a transaction"))
                }
            }
        };
        let effects = cx.take_effects();
        let mut session = cx.into_session();
        let env = match committed {
            Err(e) => {
                rollback.apply(&mut session);
                if let Some(p) = &panicked {
                    self.contained(&mut session, p, jobs_mark);
                }
                let mut env = Envelope::error(e, rev_before);
                env.steps = Some(steps);
                env.dry_run = req.dry_run;
                env
            }
            Ok(txn) => {
                let changes = txn.as_ref().map(|t| t.changes.clone()).unwrap_or_default();
                let last_rev = txn.as_ref().map(|t| t.rev);
                let (changes, truncated, since) = cap(changes, rev_before.unwrap_or(0));
                let mut env = Envelope::ok(json!({ "stepCount": steps.len() }), rev_before);
                env.changes = changes;
                env.changes_truncated = truncated;
                env.changes_since = since;
                if req.dry_run {
                    let refused = txn.as_ref().map_or(Ok(()), |t| frozen_guard(&session, std::slice::from_ref(t)));
                    rollback.apply(&mut session);
                    env.dry_run = true;
                    if let Err(e) = refused {
                        env = Envelope::error(e, rev_before);
                    }
                } else {
                    match self.accept(&mut session, rollback, txn.into_iter().collect(), effects, origin, "batch") {
                        Ok((u, published)) => {
                            env.undo = u;
                            env.document_rev = last_rev.or(rev_before);
                            env.committed = !self.simulating;
                            if let Err(e) = published {
                                env = publish_failed(env, e);
                            }
                        }
                        Err(e) => env = Envelope::error(e, rev_before),
                    }
                }
                env.steps = Some(steps);
                env
            }
        };
        if !req.dry_run {
            Self::settle(&mut session, &before);
        }
        self.session = Some(session);
        env
    }

    /// The guarded load transaction (ADR-0013 §16; C12-R1-01): the guards of the registered `project.open` — the
    /// caller's scopes and the unsaved-changes rule of 01 §11.2 — then installation with a [`LoadGrant`].
    pub(crate) fn load(&mut self, doc: Document, opts: &OpenOptions, origin: &Origin) -> Envelope {
        let project = OpenProject::new(doc, opts.path.clone(), opts.read_only);
        self.install_guarded(Install { project, repairs: None, restore: None }, opts.on_unsaved, origin, None)
    }

    /// Installs a candidate project after the guards: the scopes of `project.open`, the unsaved-changes policy of the
    /// open project (`save` saves it now), the integrity gate, and — for an open job — the job's commit point, so a
    /// cancelled open installs nothing (LOAD-02).
    pub(crate) fn install_guarded(
        &mut self,
        inst: Install,
        on_unsaved: UnsavedPolicy,
        origin: &Origin,
        commit: Option<&crate::jobs::JobProgress>,
    ) -> Envelope {
        let rev = self.rev();
        let Some(entry) = self.registry.get("project.open").copied() else {
            return Envelope::error(CommandError::internal("project.open is not registered"), rev);
        };
        let missing = missing_scopes(&entry, origin);
        if !missing.is_empty() {
            return Envelope::error(
                CommandError::with_details(
                    codes::PERMISSION_DENIED,
                    format!("opening a project needs the scopes {missing:?}"),
                    json!({ "commandId": "project.open", "missingScopes": missing }),
                ),
                rev,
            );
        }
        if let Some(p) = self.session.as_ref().and_then(|s| s.project.as_ref())
            && p.dirty()
        {
            match on_unsaved {
                UnsavedPolicy::Fail => return Envelope::error(unsaved_changes(p), rev),
                UnsavedPolicy::Save => {
                    if let Err(e) = self.save_open_project(origin) {
                        return Envelope::error(e, self.rev());
                    }
                }
                // Discarding unsaved work is the `app` scope's (11 §6.1), which is never an agent's by itself.
                UnsavedPolicy::Discard => {
                    if let Origin::Agent { scopes, .. } = origin
                        && !scopes.contains(&tt_registry::Scope::App)
                    {
                        return Envelope::error(
                            CommandError::with_details(
                                codes::PERMISSION_DENIED,
                                "discarding unsaved changes needs the scope app",
                                json!({ "commandId": "project.open", "missingScopes": ["app"] }),
                            ),
                            rev,
                        );
                    }
                }
            }
        }
        if let Err(e) = gate(&inst.project.doc) {
            return Envelope::error(e, rev);
        }
        if let Some(c) = commit
            && !c.commit()
        {
            return Envelope::error(
                CommandError::with_details("job.cancelled", "the open was cancelled", json!({})),
                rev,
            );
        }
        let mut session = self.take_session();
        let before = observe(&session);
        // The project being replaced is discarded (its unsaved changes were dealt with above).
        if let Some(old) = session.project.as_ref() {
            let _ = tt_persist::recovery::delete(&session.env.dirs.recovery, &old.store.recovery_id);
        }
        let result = install_into(&mut session, LoadGrant { _private: () }, inst, origin);
        Self::settle(&mut session, &before);
        let rev = session.project.as_ref().map(|p| p.doc.document_rev());
        self.session = Some(session);
        Envelope::ok(result, rev)
    }

    /// Writes the pending saves of an invocation about to commit `final_doc` (`None`: nothing to commit, the live
    /// document is saved); none while simulating.
    /// The acceptance boundary of every invocation and atomic batch (C23-R3-01; ADR-0015 history). A handler changes
    /// only the invocation's working session: the staged document, its deferred effects, and the session and UI state
    /// it writes (selection, point selection, tool memory, panels, clipboard, remembered options, checkpoints, queued
    /// events). Nothing of it is accepted before this point, and here, in order: the caller's cancellation (a request
    /// whose caller timed out is refused whether or not it changes the document), the frozen guard, pending saves, the
    /// document commit (which checks the cancellation again before installing anything). Any refusal restores the
    /// saved session state in full and removes staged files. After the document commit the call is accepted: its
    /// effects apply, and a file that cannot be published is the call's post-commit error (ADR-0015 §12), returned
    /// beside the undo reference.
    fn accept(
        &self,
        session: &mut Session,
        rollback: Rollback,
        txns: Vec<Txn>,
        mut effects: Vec<Effect>,
        origin: &Origin,
        command: &str,
    ) -> Result<(Option<UndoRef>, Result<(), CommandError>), CommandError> {
        // Pending saves are written only now that every step succeeded, and before anything commits; a failed write
        // rolls the invocation back (C13-R1-01).
        // One `anim.changed` per undo step (05 §19.4); the step keeps it for its undo and redo.
        for t in txns.iter().filter(|t| !matches!(t.kind, TxnKind::Undo(_) | TxnKind::Redo(_))) {
            let done = crate::commands::anim_common::animation_events(&t.changes, &t.before, &t.after);
            effects
                .extend(done.into_iter().map(|payload| Effect::Event(Event { name: "anim.changed".into(), payload })));
        }
        crate::commands::anim_camera::coalesce_changed(&mut effects);
        let anim = effects.iter().find_map(|e| match e {
            Effect::Event(ev) if ev.name == "anim.changed" => Some(ev.payload.clone()),
            _ => None,
        });
        // A job command's commit is its job's start, which happened in its handler: at acceptance its caller's
        // cancellation does not refuse it (the job started first and stays the caller's to wait on or cancel; ADR-0020
        // decision 8, rules 3 and 4). A query is not refused for its caller's cancellation either.
        let committed = cancelled_check_for(command, self.is_query(command) || self.is_job(command))
            .and_then(|()| frozen_guard(session, &txns))
            .and_then(|()| self.write_pending(session, txns.last().map(|t| &t.after), &mut effects))
            .and_then(|()| commit(session, txns, origin, command, anim.as_ref()));
        match committed {
            Ok(u) => {
                tt_persist::lock::boundary(tt_persist::lock::Boundary::Committed, std::path::Path::new(""));
                Ok((u, apply_effects(session, effects, self.simulating, origin)))
            }
            Err(e) => {
                discard_files(&effects);
                rollback.apply(session);
                Err(e)
            }
        }
    }

    fn write_pending(
        &self,
        s: &Session,
        final_doc: Option<&Document>,
        effects: &mut [Effect],
    ) -> Result<(), CommandError> {
        if self.simulating {
            return Ok(());
        }
        stage_files(effects)?;
        if !effects.iter().any(|e| matches!(e, Effect::Save(_))) {
            return Ok(());
        }
        let live = s.project.as_ref().map(|p| p.doc.clone());
        match final_doc.cloned().or(live) {
            Some(doc) => crate::persistence::write_pending(s, &doc, effects),
            None => Err(crate::cx::no_project()),
        }
    }

    /// Saves the open project to its location (the `onUnsaved: "save"` of the load path), as an internal invocation
    /// of `project.save`: its `modifiedAt` stamp commits like any transaction.
    fn save_open_project(&mut self, origin: &Origin) -> Result<(), CommandError> {
        let session = self.take_session();
        let mut cx = Cx::new(session, origin.clone(), "project.save", false);
        // The load path's internal save has no call of its own to confirm: an external change refuses it
        // (`project.changedOnDisk`); the commands that offer `onUnsaved: "save"` confirm before reaching it.
        let outcome = crate::persistence::save_now(&mut cx, false, false);
        let txns = cx.take_txns();
        let mut effects = cx.take_effects();
        let mut session = cx.into_session();
        let committed = outcome
            .and_then(|()| self.write_pending(&session, txns.last().map(|t| &t.after), &mut effects))
            .and_then(|()| commit(&mut session, txns, origin, "project.save", None).map(|_| ()));
        let committed = match committed {
            Ok(()) => apply_effects(&mut session, effects, self.simulating, origin),
            Err(e) => {
                discard_files(&effects);
                Err(e)
            }
        };
        self.session = Some(session);
        committed
    }

    /// The first half of `job.wait` (C12-R1-04): the whole invocation contract on the document thread — remembered
    /// requests, scopes, parameters, `expectRev`, ownership — answering at once when the job is final or the timeout
    /// is zero.
    pub(crate) fn wait_begin(&mut self, inv: &Invocation) -> WaitStart {
        if let Some(id) = &inv.options.request_id {
            match self.requests.lookup(&inv.origin.session_key(), id, fingerprint(inv)) {
                Lookup::Hit(env) => return WaitStart::Done(env),
                Lookup::Refused(e) => return WaitStart::Done(Box::new(Envelope::error(e, self.rev()))),
                Lookup::InFlight => {
                    let timeout = tt_registry::decode_params::<crate::commands::job::WaitParams>(inv.params.clone())
                        .map_or(Duration::ZERO, |p| Duration::from_millis(p.timeout_ms));
                    if let Some(envelope) = self.requests.attach(&inv.origin.session_key(), id) {
                        return WaitStart::Attached { envelope, timeout };
                    }
                }
                Lookup::Miss => {}
            }
        }
        let env = self.run(inv);
        let running = env.result.as_ref().is_some_and(|r| r.get("timedOut") == Some(&Value::Bool(true)));
        if env.is_ok()
            && running
            && let Ok(p) = tt_registry::decode_params::<crate::commands::job::WaitParams>(inv.params.clone())
            && p.timeout_ms > 0
        {
            if let Some(id) = &inv.options.request_id
                && !self.simulating
            {
                self.requests.reserve(&inv.origin.session_key(), id, fingerprint(inv), &inv.command);
            }
            return WaitStart::Wait { job_id: p.job_id, timeout: Duration::from_millis(p.timeout_ms) };
        }
        self.remember(inv, &env);
        WaitStart::Done(Box::new(env))
    }

    /// The second half of `job.wait`: the envelope for the record the caller waited for.
    pub(crate) fn wait_finish(&mut self, inv: &Invocation, outcome: Result<Value, CommandError>) -> Envelope {
        let env = match outcome {
            Ok(result) => Envelope::ok(result, self.rev()),
            Err(e) => Envelope::error(e, self.rev()),
        };
        self.remember(inv, &env);
        if let Some(id) = &inv.options.request_id
            && !self.simulating
        {
            self.requests.release(&inv.origin.session_key(), id, &env);
        }
        env
    }

    fn remember(&mut self, inv: &Invocation, env: &Envelope) {
        if let Some(id) = &inv.options.request_id
            && !self.simulating
        {
            self.requests.insert(&inv.origin.session_key(), id, fingerprint(inv), &inv.command, env.clone());
        }
    }

    /// Drains pending events.
    /// A tick of the playback clock (M5 C5.1a): applied when it is the running generation's, else that generation's
    /// clock is told to stop and nothing changes.
    pub(crate) fn playback_tick(&mut self, generation: u64, ms: f64) {
        let Some(s) = self.session.as_mut() else { return };
        let pb = &s.timeline.playback;
        if !pb.playing || pb.generation != generation {
            if let Some(clock) = &pb.clock {
                let _ = clock.send(crate::commands::playback::ClockControl::Stop { generation });
            }
            return;
        }
        let before = observe(s);
        // The audio master clock (07 line 326): the device's position when the run plays with sound.
        let ms = crate::sound_engine::clock_ms(s, generation).unwrap_or(ms);
        let heard = crate::sound_engine::run_heard(s, generation);
        crate::commands::playback::on_tick(s, ms, heard);
        if !s.timeline.playback.playing
            && let Some(clock) = &s.timeline.playback.clock
        {
            let _ = clock.send(crate::commands::playback::ClockControl::Stop { generation });
        }
        Self::settle(s, &before);
    }

    pub(crate) fn take_events(&mut self) -> Vec<Event> {
        self.session.as_mut().map(|s| std::mem::take(&mut s.events)).unwrap_or_default()
    }
}

fn step_failed(i: usize, id: &str, e: CommandError) -> CommandError {
    CommandError::with_details(
        codes::BATCH_STEP_FAILED,
        format!("step {} (`{id}`) failed: {}", i + 1, e.message),
        json!({ "stepIndex": i + 1, "commandId": id, "error": e }),
    )
}

/// Replaces batch references in parameters: a string that is exactly `$<n>.<path>` (step `n`, 1-based) or
/// `$<name>.<path>` (a step named with `as`) becomes the value at that dotted path of the step's envelope
/// (11 §7.3; ADR-0013 §6).
pub(crate) fn resolve_refs(
    params: &Value,
    done: &[Envelope],
    names: &BTreeMap<String, usize>,
) -> Result<Value, CommandError> {
    fn walk(v: &Value, done: &[Envelope], names: &BTreeMap<String, usize>, at: &str) -> Result<Value, CommandError> {
        match v {
            Value::String(s) if s.starts_with('$') && s.contains('.') => {
                let Some((head, path)) = s[1..].split_once('.') else { return Ok(v.clone()) };
                let index = match head.parse::<usize>() {
                    Ok(n) if n >= 1 => Some(n - 1),
                    Ok(_) => None,
                    Err(_) => names.get(head).copied(),
                };
                let bad = |why: &str| {
                    CommandError::with_details(
                        codes::ARG_INVALID,
                        format!("batch reference `{s}` {why}"),
                        json!({ "pointer": at, "reference": s }),
                    )
                };
                let Some(env) = index.and_then(|i| done.get(i)) else {
                    return Err(bad("names no earlier step"));
                };
                let mut cur = serde_json::to_value(env).map_err(|e| CommandError::internal(e.to_string()))?;
                for seg in path.split('.') {
                    cur = match (&cur, seg.parse::<usize>()) {
                        (Value::Array(a), Ok(i)) => a.get(i).cloned(),
                        (Value::Object(m), _) => m.get(seg).cloned(),
                        _ => None,
                    }
                    .ok_or_else(|| bad("names no value"))?;
                }
                Ok(cur)
            }
            Value::Array(a) => a
                .iter()
                .enumerate()
                .map(|(i, x)| walk(x, done, names, &format!("{at}/{i}")))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            Value::Object(m) => {
                let mut out = Map::new();
                for (k, x) in m {
                    out.insert(k.clone(), walk(x, done, names, &format!("{at}/{}", tt_model::pointer::escape(k)))?);
                }
                Ok(Value::Object(out))
            }
            other => Ok(other.clone()),
        }
    }
    walk(params, done, names, "")
}

impl Envelope {
    /// `true` when the envelope reports a failure.
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.status == EnvStatus::Error
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "test")]

    use serde_json::json;
    use tt_model::change::PatchOp;
    use tt_model::document::EntryKey;

    use super::*;
    use crate::types::Invocation;

    fn core() -> Core {
        let doc = tt_model::fixture::sample_document(1).unwrap();
        let session = Session { project: Some(OpenProject::new(doc, None, false)), ..Session::default() };
        Core::new(crate::registry().unwrap(), session, Duration::from_secs(30))
    }

    fn doc(core: &Core) -> Document {
        core.session().unwrap().project.as_ref().unwrap().doc.clone()
    }

    /// Stages raw entry patches as one new step (what an M2 area command will do through `Cx::patch_entries`).
    fn structural(core: &mut Core, changes: Vec<(EntryKey, Vec<PatchOp>)>) -> Vec<ChangeRecord> {
        let session = core.take_session();
        let mut cx = Cx::new(session, Origin::User, "test.structural", false);
        cx.patch_entries(changes).unwrap();
        let txn = cx.finish_staged("Add Stroke".into()).unwrap().unwrap();
        let changes = txn.changes.clone();
        let mut session = cx.into_session();
        commit(&mut session, vec![txn], &Origin::User, "draw.stroke.add", None).unwrap();
        core.session = Some(session);
        changes
    }

    fn d0_pointer(d: &Document, key: &str) -> String {
        d.object_pointer(key).unwrap().2
    }

    fn op(op: &'static str, path: &str, value: Option<Value>) -> PatchOp {
        PatchOp { op, from: None, path: path.into(), range: None, value, old_value: None, elided: false }
    }

    #[test]
    fn created_objects_survive_undo_redo_cycles_with_rising_revisions() {
        let mut core = core();
        let d0 = doc(&core);
        let mut strokes: Vec<String> = d0
            .locations()
            .filter(|l| l.ty == tt_model::ObjectType::Stroke)
            .map(|l| l.key.clone())
            .filter(|k| d0.object_raw_json(k).unwrap().1["kind"] == "pencil")
            .collect();
        strokes.sort();
        let stroke_key = strokes[0].clone();
        let (entry, _, at) = d0.object_pointer(&stroke_key).unwrap();
        let EntryKey::Drawing(drawing) = entry.clone() else { panic!("stroke outside a drawing") };
        let (_, mut stroke) = d0.object_raw_json(&stroke_key).unwrap();
        stroke["id"] = json!("s_c12_new");
        stroke["rev"] = json!(1);
        // Away from the layer's other strokes, so re-noding (02 §3.12 item 1) leaves the new stroke whole.
        stroke["points"] = json!([[1000, 1000, 0, 0, 0, 0], [1100, 1000, 0, 0, 0, 0]]);
        let strokes = at.rsplit_once('/').unwrap().0.to_owned();
        let changes =
            structural(&mut core, vec![(entry.clone(), vec![op("add", &format!("{strokes}/-"), Some(stroke))])]);
        let new_key = format!("{drawing}/s_c12_new");
        assert!(changes.iter().any(|c| c.id == new_key && c.op == "created"), "{changes:?}");
        let r1 = doc(&core).document_rev();
        assert_eq!(doc(&core).locate(&new_key).unwrap().rev, r1, "a created object carries its transaction's rev");
        // Edit it through the property path, then undo both and redo both, twice.
        let mut swatches: Vec<String> =
            d0.locations().filter(|l| l.ty == tt_model::ObjectType::Swatch).map(|l| l.key.clone()).collect();
        swatches.sort();
        let swatch = swatches[0].clone();
        let env = core.invoke(&Invocation::user(
            "doc.object.patch",
            json!({ "targets": [new_key], "props": { "colourId": swatch } }),
        ));
        assert!(env.is_ok(), "{:?}", env.error);
        // The creation step's undo is one operation, not a copy of the layer (ID-keyed list diff).
        let p = core.session().unwrap().project.as_ref().unwrap();
        let StepEdit::Patches(commits) = &p.history.steps()[0].edit else { panic!("patch step") };
        assert_eq!(commits[0].undo.len(), 1, "{:?}", commits[0].undo);
        assert_eq!(commits[0].undo[0].op, "remove");
        // A step that replaces the whole stroke object (as a tool may) records the stroke's pre-stamp `rev` in its
        // patches; once stamped, the stored undo names a revision the live stroke no longer has. Replays align it
        // modulo rev (ADR-0013 §4; `align::tests` shows a checked precondition), and undo/redo work.
        let new_at = d0_pointer(&doc(&core), &new_key);
        let (_, mut replaced) = doc(&core).object_raw_json(&new_key).unwrap();
        replaced["rev"] = json!(1);
        replaced["meta"] = json!({ "replaced": true });
        structural(&mut core, vec![(entry.clone(), vec![op("replace", &new_at, Some(replaced))])]);
        let p = core.session().unwrap().project.as_ref().unwrap();
        let StepEdit::Patches(commits) = &p.history.steps().last().unwrap().edit else { panic!("patch step") };
        let undo = commits[0].undo.clone();
        assert!(undo.iter().any(|o| o.path.ends_with("/rev")), "{undo:?}");
        let aligned = crate::align::prepare(&doc(&core), &entry, &undo).unwrap();
        assert!(doc(&core).with_patched_entries(&[(entry.clone(), aligned)]).is_ok(), "aligned replay applies");
        let env = core.invoke(&Invocation::user("edit.undo", json!({})));
        assert!(env.is_ok(), "{:?}", env.error);
        assert!(doc(&core).object_raw_json(&new_key).unwrap().1.get("meta").is_none());
        assert!(core.invoke(&Invocation::user("edit.redo", json!({}))).is_ok());
        assert_eq!(doc(&core).object_raw_json(&new_key).unwrap().1["meta"]["replaced"], true);
        assert!(core.invoke(&Invocation::user("edit.undo", json!({}))).is_ok());
        let mut last = doc(&core).document_rev();
        for _ in 0..2 {
            for _ in 0..2 {
                let env = core.invoke(&Invocation::user("edit.undo", json!({})));
                assert!(env.is_ok(), "undo: {:?}", env.error);
                assert_eq!(env.document_rev, Some(last + 1));
                last += 1;
            }
            assert!(doc(&core).locate(&new_key).is_none(), "the created stroke is gone again");
            for _ in 0..2 {
                let env = core.invoke(&Invocation::user("edit.redo", json!({})));
                assert!(env.is_ok(), "redo: {:?}", env.error);
                last += 1;
            }
            let now = doc(&core);
            let loc = now.locate(&new_key).unwrap();
            assert_eq!(loc.rev, last, "redo re-creates and stamps it");
            assert_eq!(now.object_raw_json(&new_key).unwrap().1["colourId"], json!(swatch));
            assert_eq!(now.locate(drawing.as_str()).unwrap().rev, last, "and the drawing with it");
        }
        // doc.diff reconstructs earlier revisions through the same replay.
        let env = core.invoke(&Invocation::user("doc.diff", json!({ "sinceRev": r1 - 1 })));
        assert!(env.is_ok(), "{:?}", env.error);
    }

    /// The session state a cancelled call must leave as it was: app context (selections, point selection, tool memory,
    /// frame, mode), UI, clipboard, remembered options, the agent policy, queued events, the revision.
    fn accepted_state(core: &Core) -> String {
        let s = core.session().unwrap();
        let rev = s.project.as_ref().map(|p| p.doc.document_rev());
        format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{}|{rev:?}",
            s.app,
            s.ui,
            s.clipboard,
            s.edit_options,
            s.agents.limits,
            s.events.len()
        )
    }

    /// C23-R3-01: the acceptance boundary refuses a request whose caller timed out, whatever the request changes:
    /// session/UI state only, through handlers that charge no work account (so nothing but the boundary sees the
    /// cancellation), agent policy, or a document transaction. The saved state is restored in full; once the
    /// cancellation is gone the same calls are accepted.
    #[test]
    fn the_acceptance_boundary_refuses_a_cancelled_request_and_restores_the_session() {
        let mut core = core();
        let d = "dr_01K742SG0KKMCAP9X1E6Z5P4SW";
        let all = core.invoke(&Invocation::user("draw.selection.set", json!({ "drawingId": d, "by": "all" })));
        assert!(all.is_ok(), "{:?}", all.error);
        let first = all.result.unwrap()["selectedIds"][0].as_str().unwrap().to_owned();
        // A previous non-empty selection, a point selection, a frame and a mode.
        for (cmd, params) in [
            ("draw.selection.set", json!({ "drawingId": d, "ids": [first] })),
            ("draw.pointSelection.set", json!({ "drawingId": d, "points": [{ "strokeId": first, "anchor": 0 }] })),
            ("app.frame.set", json!({ "frame": 2 })),
            ("app.mode.set", json!({ "mode": "drawing" })),
        ] {
            let env = core.invoke(&Invocation::user(cmd, params));
            assert!(env.is_ok(), "{cmd}: {:?}", env.error);
        }
        let before = accepted_state(&core);
        let calls = [
            ("draw.selection.set", json!({ "drawingId": d, "by": "none" })),
            ("draw.pointSelection.set", json!({ "drawingId": d, "points": [] })),
            ("edit.selection.set", json!({ "context": "drawing", "ids": [] })),
            ("app.frame.set", json!({ "frame": 3 })),
            ("agent.policy.defaults.set", json!({ "maxJobs": 1 })),
            ("draw.drawing.rename", json!({ "drawingId": d, "name": "cancelled" })),
        ];
        let cancel = std::sync::Arc::new(tt_vector::work::CancelState::default());
        tt_vector::work::set_cancel_state(Some(cancel.clone()));
        let token = cancel.token();
        cancel.current.store(token, std::sync::atomic::Ordering::Release);
        cancel.mark(token);
        for (cmd, params) in &calls {
            let env = core.invoke(&Invocation::user(cmd, params.clone()));
            assert_eq!(env.error.as_ref().map(|e| e.code.as_str()), Some("command.timeout"), "{cmd}: {env:?}");
            assert!(!env.committed, "{cmd}");
            assert_eq!(accepted_state(&core), before, "{cmd}: the session is as it was");
        }
        // An atomic batch of the calls that charge no work account is refused at its boundary the same way.
        let steps: Vec<Value> = calls[1..5].iter().map(|(c, p)| json!({ "id": c, "params": p })).collect();
        let req: BatchRequest =
            serde_json::from_value(json!({ "label": "cancelled", "steps": steps, "atomic": true })).unwrap();
        let env = core.batch(&req, &Origin::User);
        assert_eq!(env.error.as_ref().map(|e| e.code.as_str()), Some("command.timeout"), "{env:?}");
        assert_eq!(accepted_state(&core), before, "batch: the session is as it was");
        // Not cancelled: the same calls are accepted.
        cancel.current.store(0, std::sync::atomic::Ordering::Release);
        for (cmd, params) in &calls {
            let env = core.invoke(&Invocation::user(cmd, params.clone()));
            assert!(env.is_ok(), "{cmd}: {:?}", env.error);
        }
        assert_ne!(accepted_state(&core), before);
        tt_vector::work::set_cancel_state(None);
    }
}

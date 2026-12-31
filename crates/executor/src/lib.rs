//! # tt-executor — serialized command executor
//!
//! The single document thread and transaction queue through which **every** document mutation flows, from the GUI
//! and from agents alike (11 P2): validate → enablement → permission → execute as a transaction → record the undo
//! step → emit change events. Undo/redo, copy-on-write checkpoints, atomic batches, `dryRun`, `expectRev`,
//! `requestId` idempotency and a never-block watchdog.
//!
//! - [`ExecutorHandle`] is the public face: [`ExecutorHandle::spawn`] starts the document thread; `invoke`,
//!   `batch`, `open_document`, `snapshot`, `subscribe`, `list_commands` and `describe_command` talk to it over a
//!   channel. Every call answers within the watchdog budget (`command.timeout` otherwise) and never waits for user
//!   input (11 P5). `job.wait` waits on the caller's thread, never on the document thread.
//! - [`Cx`] is the exclusive mutation capability: only the executor creates one, handlers receive `&mut Cx`, and
//!   staged changes become visible only when the executor commits them (see `cx.rs`; compile-fail tests in
//!   `tests/ui`).
//! - Commands are declared next to their handlers with `#[tt_registry::command]` (`commands/*`); the registry holds
//!   them together with the stubs of the full spec A inventory.
//!
//! - Persistence (C1.3): `project.*` and the file, media and validation commands of `doc.*` read and write through
//!   `tt-persist` on job threads; a loaded candidate is installed only by the executor, after its integrity gate.
//!   Saves serialise copy-on-write snapshots; background maintenance autosaves, refreshes locks and watches the
//!   project file (`maintenance.rs`). User folders and settings come from [`PersistOptions`].
//!
//! Spec sections: 11 §2 (executor), §5.1 (special references), §7.1–§7.3, §7.7; 10 §2.5–§2.6 (REV-01…06, change
//! sets), AG-01…AG-09, §6–§8 and §10.2–§10.3 through the executor; 01 §3 (projects), §5 (window, panels, workspaces:
//! kernel state), §6.1 (undo/redo), §11 (settings), §12.4. Milestone: M1 (C1.2, C1.3). Decisions: ADR-0013, ADR-0014.

mod addressing;
pub mod agents;
mod align;
mod app;
mod audio;
mod bone_gesture;
mod camera_view;
pub mod canvas;
pub mod commands;
mod contour_gesture;
mod cx;
mod drawing;
mod effect_picture;
mod effect_preview;
pub mod effect_scene;
mod envelope_gesture;
pub mod fill_gesture;
mod fonts_gate;
pub mod gesture;
mod heap;
mod help;
mod history;
pub mod host;
mod jobs;
pub mod keymap;
mod load_repair;
mod maintenance;
mod memo;
mod offload;
mod ortho_view;
#[cfg(test)]
mod panic_tests;
mod particle_view;
mod particles;
mod persistence;
/// The interactive-target rule for a person's contextual edits from keys, panels and menus (ruling D-83 item 3).
pub(crate) mod person;
mod planar;
mod prechecks;
mod prefs;
mod preview_cache;
mod rules;
mod run;
mod runs;
mod scene_gesture;
mod scene_mapping;
mod scene_overlay;
mod scene_pick;
mod session;
mod shadow_gesture;
pub mod shell;
mod skin_jobs;
mod sound_engine;
mod sprite_view;
mod sprites;
mod store;
mod swarm_ahead;
mod swarm_jobs;
pub mod text_edit;
pub mod thumbnails;

mod themes;
mod time;
pub mod timeline_layout;
mod timing_gesture;
/// The largest coordinate a Timeline gesture's sample may have (ruling E-31).
pub use timing_gesture::COORDINATE_BOUND as TIMING_COORDINATE_BOUND;
mod types;
mod ui;
pub mod xsheet_gesture;

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use tt_model::document::Document;
use tt_registry::{AssemblyError, Kind, Registry, Status as DeclStatus, codes};

pub use app::{AppState, Mode};
pub use commands::agent::TOKEN_BYTES as AGENT_TOKEN_BYTES;
pub use cx::Cx;
pub use effect_picture::{KeptPicture, KeptRequest, PictureRequest, ViewPicture};
pub use history::MAX_STEPS as MAX_UNDO_STEPS;
pub use host::{AttachedIo, CapturedPng};
pub use jobs::{JobNotifier, JobProgress, JobRecord, JobState, JobTable};
pub use maintenance::Timings as MaintenanceTimings;
pub use particle_view::{Places, PlacesRequest};
pub use run::LoadGrant;
pub use session::Event;
pub use sprite_view::{SpriteSheet, SpritesRequest};
pub use store::{Maintenance, PersistOptions};
pub use tt_persist::fsx::{is_secret_token, random_token, secret_token};
pub use tt_persist::host::set_memory_mb as set_machine_memory_mb;
pub use tt_persist::settings::UserDirs;
/// The registry types hosts need without depending on the registry crate (M4 C4.1).
pub use tt_registry::{CommandError, Scope, Status as DeclarationStatus};
pub use types::{
    BatchRequest, BatchStep, ChangeRecord, Envelope, Invocation, InvokeOptions, OpenOptions, Origin, Status, UndoRef,
    UnsavedPolicy, Warning,
};
pub use ui::{Layout, PANELS as PANEL_CATALOGUE, PanelEntry, TOOL_PALETTES, WorkspaceEntry};

/// Crate name as linked into the engine (the headless self-test lists it to prove the crate is present).
pub const NAME: &str = env!("CARGO_PKG_NAME");

/// Spec sections this crate is responsible for.
pub const SPEC_SECTIONS: &[&str] = &[
    "11 §2 (executor)",
    "11 §5.1 (special references)",
    "11 §7.1–§7.3",
    "11 §7.7",
    "10 §2.5–§2.6 (REV-01…06, change sets)",
    "10 §10.1 (AG-01…AG-09)",
    "01 §5 (window/workspace state)",
    "01 §6.1 (undo/redo)",
    "10 §6–§8, §10.2–§10.3 (projects and doc.* through the executor)",
    "01 §3 (projects), §11 (settings)",
];

/// Milestone(s) in which this crate receives its implementation (plan §4).
pub const MILESTONE: &str = "M1 (C1.2, C1.3)";

/// Maximum change records in an envelope (11 §7.2); the rest is read with `doc.diff` from `changesSince`.
pub const CHANGES_CAP: usize = 500;

/// Maximum steps of one batch (11 §6.5 `maxBatchSteps` default).
pub const MAX_BATCH_STEPS: usize = 1000;

/// Default never-block budget for one call (11 §14.6; ADR-0013 §3).
pub const DEFAULT_BUDGET: Duration = Duration::from_secs(30);

/// This machine's system time in microseconds since the Unix epoch (0 before it): the clock the host and the engine
/// stamp the scene answer's trip with, comparable with the page's `performance.timeOrigin + performance.now()` on the
/// same machine (M6 C6.1c step (b)).
#[must_use]
pub fn epoch_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

/// The assembled registry: every spec A entry, typed declarations attached.
///
/// # Errors
/// [`AssemblyError`] if a declaration does not match spec A (a build defect, covered by tests).
pub fn registry() -> Result<&'static Registry, AssemblyError> {
    static REGISTRY: OnceLock<Result<Registry, AssemblyError>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| {
            // Hand-written declarations and the generated ones of every other spec A entry (C12-R1-12).
            let mut all: Vec<&'static tt_registry::Command> = commands::ALL.to_vec();
            all.extend(tt_registry::declared::DECLARED.iter());
            Registry::assemble(&all)
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// What a call's caller made before the call itself runs on the document thread.
#[derive(Default)]
struct Prepared {
    /// The number of the palette file it read (rulings G-11, G-13 item 4).
    import: Option<u64>,
    /// The number of the sound file it read and decoded (M8 C8.1a, as palette files).
    sound: Option<u64>,
    /// The picture it made (ruling G-31, Q15).
    picture: Option<offload::Finished>,
}

enum Request {
    /// A call, with what its caller prepared. `None`: the picture its caller made is of a project closed meanwhile, and
    /// the call has not run.
    Invoke(Invocation, Prepared, Sender<Option<(Envelope, bool)>>),
    /// The first part of a call whose picture is made off the document thread (ruling G-31, Q15).
    Plan(Invocation, Sender<run::Plan>),
    Batch(BatchRequest, Origin, Sender<Envelope>),
    Open(Box<Document>, OpenOptions, Origin, Sender<Envelope>),
    WaitBegin(Invocation, Sender<run::WaitStart>),
    WaitFinish(Invocation, Result<Value, CommandError>, Sender<Envelope>),
    Snapshot(Sender<Option<Document>>),
    List(Origin, Sender<Vec<Value>>),
    /// Work posted by a job thread (installing a loaded project, finishing a save; C1.3).
    Run(Box<dyn FnOnce(&mut run::Core) + Send>),
    /// A caller's request with its cancellation token, allocated before enqueueing (C23-R2-01), and the link to a caller
    /// that can cancel it (the worker asks it directly at its boundaries; C34-R2-01).
    /// The `Instant` is when the request was enqueued (its caller's deadline is that plus the budget).
    Tagged(u64, Option<CallerLink>, std::time::Instant, Box<Request>),
    /// Background maintenance: autosave, heartbeats, external-change detection.
    Tick,
    /// Maintenance now (forcing autosave or not), answered after its events are delivered.
    Maintenance(bool, Sender<maintenance::Timings>),
    /// A tick of the playback clock: the run's generation and its time in milliseconds (M5 C5.1a).
    PlaybackTick(u64, f64),
    /// The last handle was dropped.
    Shutdown,
}

/// Posts work to the document thread (job threads use it to install projects and finish saves).
#[derive(Clone)]
pub(crate) struct Poster(Sender<Request>);

impl std::fmt::Debug for Poster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Poster")
    }
}

impl Poster {
    /// Runs `f` on the document thread and returns its value, waiting at most `timeout`.
    pub(crate) fn run<T: Send + 'static>(
        &self,
        timeout: Duration,
        f: impl FnOnce(&mut run::Core) -> T + Send + 'static,
    ) -> Result<T, CommandError> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send(Request::Run(Box::new(move |core| {
                let _ = tx.send(f(core));
            })))
            .map_err(|_| stopped())?;
        rx.recv_timeout(timeout).map_err(|e| match e {
            RecvTimeoutError::Timeout => crate::timeout("document thread", timeout),
            RecvTimeoutError::Disconnected => stopped(),
        })
    }
}

/// Stops the document thread when the last handle is dropped.
struct ShutdownGuard(Sender<Request>, Mutex<Option<Receiver<()>>>);

/// How long dropping the last handle waits for the document thread to release the project (its lock and files).
const SHUTDOWN_WAIT: Duration = Duration::from_secs(10);

impl Drop for ShutdownGuard {
    fn drop(&mut self) {
        let _ = self.0.send(Request::Shutdown);
        // Deterministic shutdown: once the last handle is gone, the project's lock and files are released (a caller
        // may remove the folder next). Bounded, so a stuck worker never blocks the dropper for long.
        if let Ok(mut done) = self.1.lock()
            && let Some(rx) = done.take()
        {
            let _ = rx.recv_timeout(SHUTDOWN_WAIT);
        }
    }
}

/// Executor options: the never-block budget and persistence (C1.3).
#[derive(Debug, Clone, Default)]
pub struct ExecutorOptions {
    /// Never-block budget.
    pub config: ExecutorConfig,
    /// Persistence: user folders, maintenance schedule, migrations.
    pub persist: PersistOptions,
}

/// Executor configuration.
#[derive(Debug, Clone)]
pub struct ExecutorConfig {
    /// Never-block budget per call.
    pub budget: Duration,
}

impl Default for ExecutorConfig {
    fn default() -> Self {
        Self { budget: DEFAULT_BUDGET }
    }
}

/// One logical call to record in the activity log ([`ExecutorHandle::audit_logical_call`]).
#[derive(Debug, Clone, Copy)]
pub struct AuditCall<'a> {
    /// The MCP tool the client called.
    pub tool: &'a str,
    /// The command it ran (the tool's name for a server-side tool; `batch` for a batch).
    pub command: &'a str,
    /// The call's parameters (redacted before they are stored).
    pub params: &'a Value,
    /// The final answer.
    pub env: &'a Envelope,
    /// The whole call's duration.
    pub took: Duration,
    /// The answer came from the `requestId` cache: nothing executed (C14-R2-03).
    pub cached: bool,
}

/// A handle to the document thread. Cloning shares the thread; the thread ends when the last handle is dropped.
#[derive(Clone)]
pub struct ExecutorHandle {
    tx: Sender<Request>,
    registry: &'static Registry,
    jobs: Arc<JobTable>,
    subscribers: Arc<host::Bus>,
    /// Facts the desktop host reports and the user-priority state agent calls consult (M4 C4.1; ADR-0021).
    shell: Arc<host::ShellShared>,
    config: ExecutorConfig,
    /// The document thread's watchdog cancellation state (C23-R1-07).
    cancel: Arc<tt_vector::work::CancelState>,
    /// This engine's recovery ownership token and its fence (C41-R1-15), reachable without the document thread.
    recovery: Arc<host::RecoveryFence>,
    /// The window's thumbnails, off the document thread (M5 ruling E-56).
    thumbs: Arc<thumbnails::Service>,
    /// Long skin weight computations (F-93), shared with the session's staging.
    skin_jobs: Arc<skin_jobs::SkinJobs>,
    /// Palette files prepared on the caller's thread (ruling G-11), shared with the import's handler.
    imports: Arc<commands::colour_file::PreparedImports>,
    /// Sound files prepared on the caller's thread (M8 C8.1a), shared with the imports' handlers.
    sounds: Arc<commands::sound_asset::PreparedSounds>,
    /// Pictures being made off the document thread (ruling G-31, Q15).
    pictures: Arc<offload::Slots>,
    /// The audio output and its feeder, read without the document thread (`sound_heard`).
    sound: Option<Arc<sound_engine::Engine>>,
    _guard: Arc<ShutdownGuard>,
}

/// What the audio output reports at one instant (M8 C8.1b; the sync receipt of SI-281 reads it at each presented frame).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundHeard {
    /// A stream is open.
    pub open: bool,
    /// The output's position: stream frames at 48 kHz heard so far, after the latency the device reports.
    pub position: u64,
    /// Stream frames past the position already handed to the device.
    pub lead: u64,
    /// The mix sample heard now (scene time at 48 kHz from frame 1's start), while a program plays.
    pub mix_sample: Option<u64>,
    /// The program is a playback run's (not a one-shot).
    pub run: bool,
    /// Times the device found nothing to play since the stream opened.
    pub underruns: u64,
    /// The stream frame of the program's time 0 (a run's or a one-shot's start; a re-position never moves it), while
    /// one plays: when it began to be heard (the start-latency receipt, M8 C8.1b).
    pub program_start: Option<u64>,
    /// The stream frame where the last scrub slice begins (the scrub-latency receipt, SI-285).
    pub slice_start: Option<u64>,
}

impl std::fmt::Debug for ExecutorHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExecutorHandle").field("config", &self.config).finish_non_exhaustive()
    }
}

fn timeout(what: &str, budget: Duration) -> CommandError {
    CommandError::with_details(
        codes::COMMAND_TIMEOUT,
        format!("`{what}` did not answer within {} ms", budget.as_millis()),
        json!({ "commandId": what, "budgetMs": u64::try_from(budget.as_millis()).unwrap_or(u64::MAX) }),
    )
    .hint("the call was cancelled: unless it had already committed, it changed nothing; read doc.state.get before retrying")
}

/// The answer of every call once the document thread has ended: it died, or it stopped itself after a panic outside an
/// invocation left its session in a state it cannot vouch for (degraded; ruling E-29). The hint names the way out.
fn stopped() -> CommandError {
    CommandError::with_details(codes::INTERNAL, "the document thread has stopped", json!({ "reason": ENGINE_STOPPED }))
        .hint(STOPPED_HINT)
}

/// What to do about a stopped engine (ruling E-29 item 4: an agent can act on it).
const STOPPED_HINT: &str = concat!(
    "The engine must be restarted: in the desktop application, Restart the engine; with the headless engine or an MCP ",
    "client, restart the engine process. Then `project.recovery.list` offers the work of the last autosave.",
);

/// The `details.reason` of a call answered by an engine whose document thread has ended (ruling E-29).
pub const ENGINE_STOPPED: &str = "engineStopped";

#[cfg(feature = "test-hooks")]
impl ExecutorHandle {
    /// Every picture this engine makes off its document thread waits before its work, until `false` (ruling G-31, Q15:
    /// other callers are answered meanwhile).
    pub fn hold_pictures(&self, hold: bool) {
        self.pictures.gate.hold(hold);
    }

    /// Lets one held picture go while the gate holds the others.
    #[cfg(feature = "test-hooks")]
    pub fn let_one_picture(&self) {
        self.pictures.gate.let_one();
    }

    /// Waits until `n` pictures are held; false after `timeout`.
    #[must_use]
    pub fn wait_pictures_held(&self, n: usize, timeout: Duration) -> bool {
        self.pictures.gate.wait_held(n, timeout)
    }

    /// The jobs that simulate particles for a view wait before each step, until `false`.
    pub fn hold_particle_jobs(&self, hold: bool) {
        let _ = Poster(self.tx.clone()).run(self.config.budget, move |core| {
            if let Some(s) = core.session_mut() {
                s.swarm_jobs.held.store(hold, std::sync::atomic::Ordering::Release);
            }
        });
    }

    /// Whether the particles of an effect at a frame need no step any more.
    #[must_use]
    pub fn particles_stepped(&self, effect_id: &str, frame: u32) -> bool {
        let id = effect_id.to_owned();
        let found = Poster(self.tx.clone()).run(self.config.budget, move |core| {
            let s = core.session()?;
            let doc = &s.project.as_ref()?.doc;
            let e = doc.elements().find(|e| e.id().as_str() == id)?;
            let (_, input, _) = crate::particles::shown(doc, e, None, frame).ok()??;
            let runs = Arc::clone(&crate::planar::lock(&s.planar).runs);
            let ready = crate::runs::lock(&runs).ready(&input, i32::try_from(frame).ok()?);
            Some(ready)
        });
        found.ok().flatten().unwrap_or(false)
    }

    /// The effect preview's job waits between what a frame is rendered from and its pixels, until `false`.
    pub fn hold_preview(&self, hold: bool) {
        let _ = Poster(self.tx.clone()).run(self.config.budget, move |core| {
            if let Some(s) = core.session_mut() {
                crate::preview_cache::lock(&s.previews).held = hold;
            }
        });
    }

    /// Waits until the effect preview's job has begun a frame; false after `timeout`.
    #[must_use]
    pub fn wait_preview_begun(&self, timeout: Duration) -> bool {
        let until = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < until {
            let begun = Poster(self.tx.clone()).run(self.config.budget, |core| {
                core.session_mut().is_some_and(|s| crate::preview_cache::lock(&s.previews).begun())
            });
            if begun.unwrap_or(false) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }

    /// The next picture made off the document thread panics in its work.
    pub fn panic_next_picture(&self) {
        self.pictures.gate.panic_next();
    }

    /// The bytes of the particle states that the views' needs hold past the bound of the states kept (ruling G-63 item
    /// 1): none once no view needs them.
    #[must_use]
    pub fn particle_states_held(&self) -> usize {
        let held = Poster(self.tx.clone())
            .run(self.config.budget, |core| core.session_mut().map_or(0, |s| s.swarm_jobs.held_bytes()));
        held.unwrap_or(0)
    }

    /// The palette files prepared and kept now (ruling G-13 item 4): none once every import has returned.
    #[must_use]
    pub fn prepared_imports_held(&self) -> usize {
        self.imports.held()
    }

    /// The sound files prepared and kept now: none once every sound import has returned.
    #[must_use]
    pub fn prepared_sounds_held(&self) -> usize {
        self.sounds.held()
    }

    /// Renders what the audio output is due now, without waiting for the feeder (its blocks are the same either way).
    pub fn sound_feed_now(&self) {
        let _ = Poster(self.tx.clone()).run(self.config.budget, |core| {
            if let Some(e) = core.session_mut().and_then(|s| s.audio.engine.clone()) {
                e.feed_now();
            }
        });
    }

    /// Sets the per-user sound cache's folder bound (H-2's 4 GiB in the product) and answers the cache's folder: the
    /// bound's test with small files (C81A-R1S-03).
    pub fn set_pcm_folder_bound(&self, bytes: u64) -> Option<std::path::PathBuf> {
        Poster(self.tx.clone())
            .run(self.config.budget, move |core| {
                let cache = core.session()?.audio.cache.clone()?;
                cache.set_bound(bytes);
                Some(cache.dir().to_path_buf())
            })
            .ok()
            .flatten()
    }

    /// How many sound files were prepared by their handler on the document thread since the process started.
    #[must_use]
    pub fn sounds_prepared_on_document_thread(&self) -> u64 {
        commands::sound_asset::PREPARED_HERE.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Holds the document thread until `release` receives or is dropped (at most a minute): a test lines calls up
    /// behind it.
    pub fn hold_document(&self, release: std::sync::mpsc::Receiver<()>) {
        let _ = self.tx.send(Request::Run(Box::new(move |_core| {
            let _ = release.recv_timeout(Duration::from_secs(60));
        })));
    }

    /// The names of the open project's binary entries, sorted (ruling G-16 items 2 and 8: a refusal's snapshot sees
    /// the store); empty without a project.
    ///
    /// # Errors
    /// `command.timeout`, `internal`.
    pub fn blob_names(&self) -> Result<Vec<String>, CommandError> {
        self.call("blob_names", |r| {
            Request::Run(Box::new(move |core| {
                // The saved container's entries and the ones added since, once each.
                let names: std::collections::BTreeSet<String> = core
                    .session_mut()
                    .and_then(|s| s.project.as_ref())
                    .map(|p| {
                        let b = &p.store.blobs;
                        b.base()
                            .map(tt_persist::container::Container::names)
                            .unwrap_or_default()
                            .into_iter()
                            .chain(b.extra().keys().cloned())
                            .collect()
                    })
                    .unwrap_or_default();
                let _ = r.send(names.into_iter().collect());
            }))
        })
    }
}

impl ExecutorHandle {
    /// Starts the document thread.
    ///
    /// # Errors
    /// `internal` if the registry does not assemble or the thread cannot start.
    pub fn spawn(config: ExecutorConfig) -> Result<Self, CommandError> {
        let registry = registry().map_err(|e| CommandError::internal(format!("registry assembly failed: {}", e.0)))?;
        Self::spawn_with_registry(config, registry)
    }

    /// Starts a document thread over another registry (embedding hosts and the never-block tests, which declare a
    /// handler that does not return). The executor's guarantees are the same: handlers still stage only through
    /// their `Cx`, and the load transaction is still guarded.
    ///
    /// # Errors
    /// `internal` if the thread cannot start.
    pub fn spawn_with_registry(config: ExecutorConfig, registry: &'static Registry) -> Result<Self, CommandError> {
        Self::spawn_full(ExecutorOptions { config, persist: PersistOptions::default() }, registry)
    }

    /// Starts the document thread with persistence options (user folders, maintenance; C1.3). Hosts pass the
    /// platform's user folders ([`UserDirs::platform`]); without them the executor uses an isolated temporary folder.
    ///
    /// # Errors
    /// `internal` if the registry does not assemble or the threads cannot start.
    pub fn spawn_with_options(options: ExecutorOptions) -> Result<Self, CommandError> {
        let registry = registry().map_err(|e| CommandError::internal(format!("registry assembly failed: {}", e.0)))?;
        Self::spawn_full(options, registry)
    }

    fn spawn_full(options: ExecutorOptions, registry: &'static Registry) -> Result<Self, CommandError> {
        let ExecutorOptions { config, persist } = options;
        // The system font list (text layout, missingFonts lint) is read once, off the document thread.
        tt_vector::fonts::warm();
        let (tx, rx) = mpsc::channel::<Request>();
        let subscribers: Arc<host::Bus> = Arc::new(host::Bus::default());
        // While a call waits for the font list the window says so on its status line (ruling E-43; host-only).
        let font_subs = Arc::downgrade(&subscribers);
        tt_vector::fonts::add_wait_observer(move |waiting| {
            if let Some(bus) = font_subs.upgrade() {
                broadcast(
                    &bus,
                    &[Event {
                        name: "shell.fontsLoading".to_owned(),
                        payload: serde_json::json!({ "waiting": waiting }),
                    }],
                );
            }
        });
        let job_subs = subscribers.clone();
        let jobs = Arc::new(JobTable::with_notifier(Box::new(move |e| broadcast(&job_subs, std::slice::from_ref(&e)))));
        let mut env = store::Env::new(&persist);
        let recovery = Arc::new(host::RecoveryFence { engine: env.engine.clone(), fence: env.fence.clone() });
        env.poster = Some(Poster(tx.clone()));
        let mut session = session::Session { jobs: jobs.clone(), env, ..session::Session::default() };
        let skin_jobs = session.skin_jobs.clone();
        let imports = session.imports.clone();
        let sounds = session.sounds.clone();
        // The playback clock (09 §2.3; M5 C5.1a): its control channel lives in the session, its thread starts below.
        let (clock_tx, clock_rx) = mpsc::channel::<commands::playback::ClockControl>();
        session.timeline.playback.clock = Some(clock_tx);
        // The playback rate chosen at the last run (09 line 161; SI-209).
        session.timeline.playback.rate =
            commands::playback::rate_of(session.env.settings.last_used.get(commands::playback::RATE_SETTING));
        // The sound switches and the recent sounds as at the last run (07 §8.1; M8 C8.1a).
        session.audio = audio::AudioSession::from_settings(&session.env.settings.last_used);
        // The per-user cache of decoded sound (design note 1 §3 item 4): beside the settings folder, or in this
        // executor's own temporary folder (removed when it stops).
        session.audio.cache = Some(tt_audio::pcm_store::PcmCache::new(audio::pcm_dir(&session.env)));
        // The audio output (design note 1 §6): none until the host gives its device (`set_audio_out`).
        session.audio.engine = Some(sound_engine::Engine::start(Box::new(tt_audio::output::NullOut)));
        let sound = session.audio.engine.clone();
        // Swatch names shown or chips only, as at the last run (03 §5.6).
        session.colour_ui.names_visible =
            commands::colour_ui::names_of(session.env.settings.last_used.get(commands::colour_ui::NAMES_SETTING));
        // The saved agent policy defaults and limits (`agent.policy.defaults.set`; C14-R1-06).
        if let Some(saved) = session.env.pref("agent.policy.defaults")
            && let Ok(limits) = serde_json::from_value::<agents::Limits>(saved)
        {
            session.agents.limits = limits;
        }
        // SI-179: the activity log's persistence and the typed tools saved at the last run.
        session.agents.persist = session.env.pref(agents::PERSIST_PREF).and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(v) = session.env.pref(agents::TYPED_TOOLS_PREF) {
            session.agents.typed_tools = agents::typed_tools_of(&v);
        }
        // M4 C4.1: the start-screen rule follows `general.startup.behaviour`; the main window geometry saved at the
        // last quit is restored (01 §1.1, §11), clamped to the screens when the host reports them.
        let by_default = session.env.pref("general.startup.behaviour").and_then(|v| v.as_str().map(str::to_owned));
        session.ui.shell_mut().start_screen_by_default = by_default.as_deref() == Some("startScreen");
        if let Some(g) =
            session.env.settings.window.clone().and_then(|w| serde_json::from_value::<shell::WindowGeometry>(w).ok())
        {
            let clamped = session.ui.shell().clamp(g);
            session.ui.shell_mut().window = clamped;
        }
        maintenance::start(&mut session);
        let thumbs = thumbnails::Service::new(Arc::clone(&subscribers), thumbnails::CACHE_BOUND);
        session.thumbs = Some(Arc::clone(&thumbs));
        let subs = subscribers.clone();
        let budget = config.budget;
        let cancel = Arc::new(tt_vector::work::CancelState::default());
        let worker_cancel = cancel.clone();
        let (done_tx, done_rx) = mpsc::channel::<()>();
        let tick = persist.maintenance.tick;
        let shell = Arc::new(host::ShellShared::default());
        let published = shell.clone();
        std::thread::Builder::new()
            .name("tt-document".to_owned())
            .spawn(move || {
                let core = run::Core::new(registry, session, budget);
                document_thread(core, &rx, &subs, &published, &worker_cancel, budget);
                let _ = done_tx.send(());
            })
            .map_err(|e| CommandError::internal(format!("cannot start the document thread: {e}")))?;
        if !tick.is_zero() {
            let ticker = tx.clone();
            std::thread::Builder::new()
                .name("tt-maintenance".to_owned())
                .spawn(move || {
                    loop {
                        std::thread::sleep(tick);
                        if ticker.send(Request::Tick).is_err() {
                            break;
                        }
                    }
                })
                .map_err(|e| CommandError::internal(format!("cannot start the maintenance thread: {e}")))?;
        }
        let clock_poster = tx.clone();
        std::thread::Builder::new()
            .name("tt-playback".to_owned())
            .spawn(move || {
                commands::playback::clock_thread(&clock_rx, &|generation, ms| {
                    clock_poster.send(Request::PlaybackTick(generation, ms)).is_ok()
                });
            })
            .map_err(|e| CommandError::internal(format!("cannot start the playback clock: {e}")))?;
        let guard = Arc::new(ShutdownGuard(tx.clone(), Mutex::new(Some(done_rx))));
        Ok(Self {
            tx,
            registry,
            jobs,
            subscribers,
            shell,
            config,
            cancel,
            recovery,
            thumbs,
            skin_jobs,
            imports,
            sounds,
            pictures: Arc::default(),
            sound,
            _guard: guard,
        })
    }

    /// Handler panics contained so far (ruling E-29; reported on stderr and by the host-only `shell.handlerPanicked`
    /// notice, never in a spec A result).
    ///
    /// # Errors
    /// `internal` (`engineStopped`) once the document thread has ended; `command.timeout`.
    pub fn caught_panics(&self) -> Result<u64, CommandError> {
        Poster(self.tx.clone()).run(self.config.budget, |core| core.caught_panics())
    }

    /// Whether the engine stopped itself after a panic outside an invocation (ruling E-29): every call then answers
    /// `internal` with reason `engineStopped` and the hint that names the way out.
    #[must_use]
    pub fn degraded(&self) -> bool {
        self.shell.degraded.load(std::sync::atomic::Ordering::Acquire)
    }

    /// The never-block budget of every call (D-68 item 4: the MCP host bounds its own waits by it).
    #[must_use]
    pub fn budget(&self) -> Duration {
        self.config.budget
    }

    /// Grants an agent session file-system roots (11 §6.2): paths given by that session must lie inside one of them
    /// or inside the open project's folder (`fs.outsideRoots` otherwise). The MCP host (C1.4) grants the project
    /// folder, `--allow-path` folders and the client's roots.
    ///
    /// # Errors
    /// `command.timeout`, `internal`.
    pub fn grant_roots(&self, session: &str, roots: Vec<std::path::PathBuf>) -> Result<(), CommandError> {
        let session = session.to_owned();
        self.call("grant_roots", |r| {
            Request::Run(Box::new(move |core| {
                if let Some(s) = core.session_mut() {
                    s.env.roots.insert(session, roots);
                }
                let _ = r.send(());
            }))
        })
    }

    /// Runs the background maintenance now (autosave, heartbeats, external-change detection), regardless of the
    /// schedule. Hosts never need it; tests use it to make autosave deterministic.
    ///
    /// # Errors
    /// `command.timeout`, `internal`.
    pub fn run_maintenance(&self, force_autosave: bool) -> Result<(), CommandError> {
        self.run_maintenance_timed(force_autosave).map(|_| ())
    }

    /// [`ExecutorHandle::run_maintenance`], reporting how long each part held the document thread (C1.4 obligations 4
    /// and 5: the folder fingerprint and the autosave snapshot are measured where callers wait for them).
    ///
    /// # Errors
    /// `command.timeout`, `internal`.
    pub fn run_maintenance_timed(&self, force_autosave: bool) -> Result<MaintenanceTimings, CommandError> {
        self.call("maintenance", |r| Request::Maintenance(force_autosave, r))
    }

    fn call<T>(&self, what: &str, make: impl FnOnce(Sender<T>) -> Request) -> Result<T, CommandError> {
        self.call_with(what, make, &not_cancelled, Link::None, std::time::Instant::now())
    }

    /// [`ExecutorHandle::call`] for a caller that can cancel a request that may change something (an action, a job, a
    /// batch; ADR-0020 decision 8, C34-R2-01):
    /// - a request already cancelled when the call is made never begins (no token, nothing enqueued, nothing
    ///   remembered under its `requestId`);
    /// - the worker asks the caller directly, through a link, at dequeue, before each invocation or batch step, and at
    ///   each acceptance and commit check, so once the cancellation is observable no later boundary is passed;
    /// - the caller also marks the call's watchdog token when it sees the cancellation (polled every [`CANCEL_POLL`]),
    ///   which stops work-account checks and wakes waits;
    /// - each question is bounded ([`ask_bound`]); a caller that does not answer in time is taken as not cancelled at
    ///   that boundary and is not asked again for this request (C34-R3-01).
    fn call_until<T>(
        &self,
        what: &str,
        make: impl FnOnce(Sender<T>) -> Request,
        cancelled: Cancelled<'_>,
    ) -> Result<T, CommandError> {
        if cancelled() {
            return Err(request_cancelled_error(what));
        }
        self.call_with(what, make, cancelled, Link::Direct, std::time::Instant::now())
    }

    /// The caller's side of a call: enqueue with a token (and a link when `link` is direct), then wait for the reply,
    /// answering the worker's questions, polling `cancelled` and enforcing the watchdog budget, which runs from
    /// `queued` (the call's start: its picture may have taken part of it already).
    fn call_with<T>(
        &self,
        what: &str,
        make: impl FnOnce(Sender<T>) -> Request,
        cancelled: Cancelled<'_>,
        link: Link,
        queued: std::time::Instant,
    ) -> Result<T, CommandError> {
        let (reply, rx) = mpsc::channel();
        let (asks, questions) = mpsc::channel::<CallerMsg>();
        let linked = !matches!(link, Link::None);
        let link = linked.then_some(CallerLink { tx: asks, ask: matches!(link, Link::Direct) });
        // The token travels with the request: a timeout cancels exactly this request, queued or running (C23-R2-01).
        let token = self.cancel.token();
        self.tx.send(Request::Tagged(token, link, queued, Box::new(make(reply)))).map_err(|_| stopped())?;
        let deadline = queued + self.config.budget;
        let mut marked = false;
        // Whether a probe evaluation ended at or after the deadline: the caller was held inside its own probe.
        let mut held = false;
        // While the worker holds the link, the caller waits on it (questions, a discard notice, or its release right
        // after the reply); otherwise on the reply itself.
        let mut link_open = linked;
        loop {
            // The watchdog first: a caller held past its budget inside its own probe answers the timeout even if the
            // reply has arrived meanwhile; a commit that happened stands and is remembered under its `requestId`. A
            // caller that was waiting takes a reply already delivered when it sees its deadline, since its thread
            // may wake late on a loaded machine (C3.4 round 4).
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                if !held && let Ok(v) = rx.try_recv() {
                    return Ok(v);
                }
                // Queued: the worker drops it at dequeue. Running: it stops at its next work-account check and before
                // any commit. Either way it never begins or commits after this answer (ADR-0015 history).
                self.cancel.mark(token);
                return Err(timeout(what, self.config.budget));
            }
            match rx.try_recv() {
                Ok(v) => return Ok(v),
                Err(mpsc::TryRecvError::Disconnected) => {
                    // The worker dropped the request without answering. Only its positive notice that it discarded a
                    // cancelled request makes that a cancellation; a marked token alone proves nothing, and anything
                    // else is a worker that stopped (C34-R2-04, C34-R3-03).
                    let discarded = questions.try_iter().any(|m| matches!(m, CallerMsg::Discarded));
                    return Err(if discarded { request_cancelled_error(what) } else { stopped() });
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            let wait = left.min(CANCEL_POLL);
            if link_open {
                match questions.recv_timeout(wait) {
                    Ok(CallerMsg::Ask(answer)) => {
                        let c = cancelled();
                        held |= std::time::Instant::now() >= deadline;
                        if c && !marked {
                            self.cancel.mark_cancelled(token);
                            marked = true;
                        }
                        let _ = answer.send(c);
                        continue;
                    }
                    Ok(CallerMsg::Discarded) => return Err(request_cancelled_error(what)),
                    // The worker released the link: the reply was sent first.
                    Err(RecvTimeoutError::Disconnected) => {
                        link_open = false;
                        continue;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            } else {
                match rx.recv_timeout(wait) {
                    Ok(v) => return Ok(v),
                    Err(RecvTimeoutError::Disconnected) => {
                        let discarded = questions.try_iter().any(|m| matches!(m, CallerMsg::Discarded));
                        return Err(if discarded { request_cancelled_error(what) } else { stopped() });
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
            if !marked {
                let c = cancelled();
                held |= std::time::Instant::now() >= deadline;
                if c {
                    self.cancel.mark_cancelled(token);
                    marked = true;
                }
            }
        }
    }

    /// Runs one command (11 §7.2 `run_command`).
    #[must_use]
    pub fn invoke(&self, inv: Invocation) -> Envelope {
        if inv.command == "job.wait" {
            return self.job_wait(inv);
        }
        self.invoke_served(inv).0
    }

    /// `wait: true` of a job command (09 §11.1 item 4; C33-R1-02): the call is answered on the document thread with
    /// `{jobId}` as usual, then the caller's thread (never the document thread) waits for the job, bounded by the call's
    /// watchdog budget, and the envelope carries the job's final result (its manifest, with `jobId`) or its failure. A
    /// job still running at the timeout answers `job.waitTimeout` with the `jobId`, which stays addressable
    /// (`job.wait`, `job.cancel`).
    ///
    /// `always`: the command's job is always waited for (`inspect.screenshot`, a query whose capture runs off the
    /// document thread; design note 5 §1a, C42A-R1-02).
    fn waited(&self, params: &Value, env: Envelope, cancelled: Cancelled<'_>, always: bool) -> Envelope {
        if (!always && params.get("wait") != Some(&Value::Bool(true))) || !env.is_ok() {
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
        wait_envelope(&self.jobs, &job, self.config.budget, env.document_rev, cancelled)
    }

    /// [`ExecutorHandle::invoke`], also saying whether the answer came from the `requestId` cache: a retry that
    /// executed nothing (C14-R2-03; the envelope is the remembered one, identical to the first answer).
    #[must_use]
    pub fn invoke_served(&self, inv: Invocation) -> (Envelope, bool) {
        self.serve(inv, None)
    }

    /// [`ExecutorHandle::invoke_served`] for a caller that can cancel its request (an MCP request the client cancelled,
    /// 11 §4): `cancelled` is polled while the command runs and while a `wait: true` waits. A cancelled wait answers
    /// `command.timeout` with `reason: "cancelled"` and the `jobId`; the job is not the request's and continues
    /// (`job.list`, `job.wait`, `job.cancel`; ADR-0020 decision 8).
    #[must_use]
    pub fn invoke_served_until(&self, inv: Invocation, cancelled: Cancelled<'_>) -> (Envelope, bool) {
        self.serve(inv, Some(cancelled))
    }

    /// One command, with the caller's cancellation probe or none. Without a probe the call carries no link and costs no
    /// question (C34-R3-01).
    fn serve(&self, inv: Invocation, probe: Option<Cancelled<'_>>) -> (Envelope, bool) {
        let cancelled = probe.unwrap_or(&not_cancelled);
        if inv.command == "job.wait" {
            return (self.job_wait_until(inv, cancelled), false);
        }
        let what = inv.command.clone();
        let params = inv.params.clone();
        // User priority (M4 C4.1): an agent change waits for the user's dialog or gesture, on this thread.
        if let Err(e) = self.user_priority(&inv.origin, &what, cancelled) {
            return (Envelope::error(e, None), false);
        }
        // A query changes nothing: it is not refused before it begins and the worker never asks its caller; a
        // cancellation marks its token, which stops it at its next work-account check, and a link carries only the
        // notice that it was discarded (ADR-0020 decision 8).
        let query = self.registry.get(&what).is_some_and(|e| e.spec.kind == tt_registry::Kind::Query);
        // Headless captures: a slot on this thread first (design note 5 §1c); released when this call returns.
        let _slot = if what == "inspect.screenshot" {
            match self.shell.capture_slot(self.config.budget, cancelled) {
                Ok(s) => Some(s),
                Err(e) => return (Envelope::error(e, None), false),
            }
        } else {
            None
        };
        // Attached mode (M4 C4.2b; D-6): what the user sees, captured by the host on this thread (never the document
        // thread), in the headless answer's shape (S3).
        if let Some(io) = _slot.as_ref().and_then(|_| self.shell.attached_io()) {
            let mut env = attached_screenshot(io.as_ref(), &params, self.config.budget);
            if env.is_ok() {
                let target = params.get("target").and_then(Value::as_str).unwrap_or("window").to_owned();
                let notices =
                    Poster(self.tx.clone()).run(self.config.budget, move |core| particle_notices(core, &target));
                env.warnings.extend(notices.into_iter().flatten());
            }
            return (env, false);
        }
        // Ruling G-11: a palette import's file is read, parsed, checked and its textures decoded here, on the caller's
        // thread, so the document thread answers other calls meanwhile; its handler takes the result.
        let import = self.prepare_import(&inv);
        let sound = match self.prepare_sound(&inv, cancelled) {
            Ok(s) => s,
            Err(e) => return (Envelope::error(e, None), false),
        };
        let from = std::time::Instant::now();
        // Ruling G-31 (Q15): the pixels of a picture are made on this caller's side, the document thread serving others.
        // Made again when another project was opened meanwhile (ruling G-46 item 4), until the call's budget is over.
        let mut inv = inv;
        let called = loop {
            let picture = match self.make_picture(&inv, cancelled, probe.is_some(), from) {
                Ok(p) => p,
                Err(env) => return (*env, false),
            };
            let again = picture.is_some().then(|| inv.clone());
            let prepared = Prepared { import, sound, picture };
            let called = match probe {
                None => self.call_with(&what, |r| Request::Invoke(inv, prepared, r), &not_cancelled, Link::None, from),
                Some(_) if query => {
                    self.call_with(&what, |r| Request::Invoke(inv, prepared, r), cancelled, Link::Notify, from)
                }
                Some(c) => self.call_until(&what, |r| Request::Invoke(inv, prepared, r), c),
            };
            match called {
                Ok(Some(answer)) => break Ok(answer),
                Err(e) => break Err(e),
                Ok(None) => match again {
                    Some(call) => inv = call,
                    None => break Err(CommandError::internal("a call without a picture was not answered")),
                },
            }
        };
        if let Some(id) = import {
            self.imports.discard(id);
        }
        if let Some(id) = sound {
            self.sounds.discard(id);
        }
        let (env, cached) = called.unwrap_or_else(|e| (Envelope::error(e, None), false));
        (self.waited(&params, env, cancelled, what == "inspect.screenshot"), cached)
    }

    /// Prepares the file of a `colour.palette.import` on this thread (ruling G-11) when its path is one the caller may
    /// read (an agent's roots are checked on the document thread first, as the handler checks them). Answers the
    /// prepared file's number, or `None` when the handler is to prepare it (not an import, a dry run, a path refused).
    fn prepare_import(&self, inv: &Invocation) -> Option<u64> {
        if inv.command != "colour.palette.import" || inv.options.dry_run {
            return None;
        }
        let given = inv.params.get("path")?.as_str()?.to_owned();
        let origin = inv.origin.clone();
        let path = Poster(self.tx.clone())
            .run(self.config.budget, move |core| {
                let p = tt_persist::fsx::absolute(&given, "/path").ok()?;
                persistence::check_roots(core.session()?, &origin, &p, "/path").ok()?;
                Some(p)
            })
            .ok()??;
        let prepared = commands::colour_file::prepare(&path, Some(commands::colour_file::PREPARED_BYTES));
        Some(self.imports.put(path, prepared))
    }

    /// Reads and decodes the file of a sound import on this thread (as [`Self::prepare_import`] does for palettes), when
    /// its path is one the caller may read. Answers the prepared file's number, or `None` when the handler is to read it.
    /// The preparation can take seconds (F-134: a 60-minute WAV): it tells its progress under the call's `progress_key`
    /// ([`Self::preparation_progress`]) and stops when its caller cancels.
    ///
    /// # Errors
    /// `command.timeout` with `reason: "cancelled"`: the caller cancelled while the file was read or decoded.
    fn prepare_sound(&self, inv: &Invocation, cancelled: Cancelled<'_>) -> Result<Option<u64>, CommandError> {
        // A dry run reports the file's numbers too, so it is prepared here alike (C81A-R1S-01).
        if !commands::sound_asset::PREPARED_COMMANDS.contains(&inv.command.as_str()) {
            return Ok(None);
        }
        let Some(given) = inv.params.get("path").and_then(Value::as_str).map(str::to_owned) else { return Ok(None) };
        let origin = inv.origin.clone();
        let found = Poster(self.tx.clone())
            .run(self.config.budget, move |core| {
                let s = core.session()?;
                let p = tt_persist::fsx::absolute(&given, "/path").ok()?;
                persistence::check_roots(s, &origin, &p, "/path").ok()?;
                Some((p, commands::sound_asset::cache_of(s)))
            })
            .ok()
            .flatten();
        let Some((path, cache)) = found else { return Ok(None) };
        let key = inv.options.progress_key.clone();
        let tell = |f: f64| {
            if let Some(k) = &key {
                self.sounds.set_progress(k, f);
            }
        };
        let watch = commands::sound_asset::Watch { cancelled, progress: &tell };
        let prepared = commands::sound_asset::prepare_watched(&path, &cache, &watch);
        if let Some(k) = &key {
            self.sounds.end_progress(k);
        }
        match prepared {
            Err(e) if cancelled() => Err(e),
            prepared => Ok(Some(self.sounds.put(path, prepared))),
        }
    }

    /// The progress (0..1) of the preparation on the caller's thread of the call whose `progress_key` is `key` (F-134:
    /// a sound import's file read and decoded), while it runs; `None` before and after it, and for a call without one.
    #[must_use]
    pub fn preparation_progress(&self, key: &str) -> Option<f64> {
        self.sounds.progress_of(key)
    }

    /// The picture of a command that makes one ([`offload`]): planned on the document thread, made while this caller
    /// waits. `None`: the call makes no picture, or is refused before one, and runs whole on the document thread.
    /// `Err`: the call has its answer (its budget passed, its caller cancelled it, its handler panicked).
    fn make_picture(
        &self,
        inv: &Invocation,
        cancelled: Cancelled<'_>,
        probed: bool,
        from: std::time::Instant,
    ) -> Result<Option<offload::Finished>, Box<Envelope>> {
        let Some(command) = offload::command(inv) else { return Ok(None) };
        let link = if probed { Link::Notify } else { Link::None };
        let plan = self
            .call_with(command, |r| Request::Plan(inv.clone(), r), cancelled, link, from)
            .map_err(|e| Box::new(Envelope::error(e, None)))?;
        let (planned, rev) = match plan {
            run::Plan::Work(p, rev) => (p, rev),
            run::Plan::None => return Ok(None),
            run::Plan::Answer(env) => return Err(env),
        };
        let budget = self.config.budget;
        self.pictures.work(command, planned, from + budget, &|| cancelled()).map(Some).map_err(|stopped| {
            Box::new(match stopped {
                offload::Stopped::Timeout => Envelope::error(timeout(command, budget), None),
                offload::Stopped::Cancelled => Envelope::error(picture_cancelled(command), rev),
            })
        })
    }

    /// Runs a batch (11 §7.3).
    #[must_use]
    pub fn batch(&self, req: BatchRequest, origin: Origin) -> Envelope {
        if let Err(e) = self.user_priority(&origin, "batch", &not_cancelled) {
            return Envelope::error(e, None);
        }
        self.call("batch", |r| Request::Batch(req, origin, r)).unwrap_or_else(|e| Envelope::error(e, None))
    }

    /// [`ExecutorHandle::batch`] for a caller that can cancel its request: once `cancelled` holds, the step running
    /// stops at its next safe point (a waited job step within [`CANCEL_POLL`]) and every later step is refused at its
    /// acceptance boundary, so nothing after the cancellation changes the document. Jobs the batch started continue
    /// (ADR-0020 decision 8).
    #[must_use]
    pub fn batch_until(&self, req: BatchRequest, origin: Origin, cancelled: Cancelled<'_>) -> Envelope {
        if let Err(e) = self.user_priority(&origin, "batch", cancelled) {
            return Envelope::error(e, None);
        }
        self.call_until("batch", |r| Request::Batch(req, origin, r), cancelled)
            .unwrap_or_else(|e| Envelope::error(e, None))
    }

    /// Registers an agent session with the hub (11 §6.1; `agent.session.connected`). Its grant is authoritative for
    /// every later call of `Origin::Agent { session, .. }`.
    ///
    /// # Errors
    /// `command.timeout`, `internal` (executor stopped).
    pub fn connect_agent(&self, c: agents::AgentConnect) -> Result<agents::AgentSession, CommandError> {
        self.call("agent.connect", |r| {
            Request::Run(Box::new(move |core| {
                let _ = r.send(core.connect_agent(c));
            }))
        })
    }

    /// Removes an agent session (`agent.session.disconnected`); its pending confirmations and roots go with it.
    ///
    /// # Errors
    /// `command.timeout`, `internal` (executor stopped).
    pub fn disconnect_agent(&self, session: &str, reason: &str) -> Result<(), CommandError> {
        let (session, reason) = (session.to_owned(), reason.to_owned());
        self.call("agent.disconnect", |r| {
            Request::Run(Box::new(move |core| {
                core.disconnect_agent(&session, &reason);
                let _ = r.send(());
            }))
        })
    }

    /// The session state an MCP server polls between calls (connected, paused, grant, limits, typed tools).
    ///
    /// # Errors
    /// `command.timeout`, `internal` (executor stopped).
    pub fn agent_status(&self, session: &str) -> Result<agents::AgentStatus, CommandError> {
        let session = session.to_owned();
        self.call("agent.status", |r| {
            Request::Run(Box::new(move |core| {
                let _ = r.send(core.agent_status(&session));
            }))
        })
    }

    /// Asks the person in the app for a pending confirmation (ruling D-58, R-a: attached, a window present and the
    /// session's `askInApp` on): the request is marked in-app, so its token is refused until the person accepts, and
    /// the windows re-read the pending requests (`shell.agentConfirmation`). `false` when no such request is pending.
    ///
    /// # Errors
    /// `command.timeout`, `internal` (executor stopped).
    pub fn hold_in_app(&self, token: &str) -> Result<bool, CommandError> {
        let token = token.to_owned();
        self.call("agent.holdInApp", |r| {
            Request::Run(Box::new(move |core| {
                let marked = core.session_mut().is_some_and(|s| {
                    let found = s.agents.pending.get_mut(&token).map(|p| p.in_app = true).is_some();
                    if found {
                        s.emit(
                            "shell.agentConfirmation",
                            serde_json::json!({ "confirmationId": token, "outcome": "requested" }),
                        );
                    }
                    found
                });
                let _ = r.send(marked);
            }))
        })
    }

    /// Whether an in-app confirmation still waits for the person's answer (D-58): unanswered, within its lifetime and
    /// bound to the current document revision.
    ///
    /// # Errors
    /// `command.timeout`, `internal` (executor stopped).
    pub fn confirmation_waiting(&self, token: &str) -> Result<bool, CommandError> {
        let token = token.to_owned();
        self.call("agent.confirmationWaiting", |r| {
            Request::Run(Box::new(move |core| {
                let waiting = core.session().is_some_and(|s| {
                    let rev = s.project.as_ref().map(|p| p.doc.document_rev());
                    s.agents.waiting(&token, rev)
                });
                let _ = r.send(waiting);
            }))
        })
    }

    /// Sets how long confirmation tokens are valid (11 §6.3: five minutes; tests shorten it).
    ///
    /// # Errors
    /// `command.timeout`, `internal` (executor stopped).
    pub fn set_confirmation_ttl(&self, ttl: Duration) -> Result<(), CommandError> {
        self.call("agent.ttl", |r| {
            Request::Run(Box::new(move |core| {
                if let Some(s) = core.session_mut() {
                    s.agents.ttl = Some(ttl);
                }
                let _ = r.send(());
            }))
        })
    }

    /// Runs one agent call and appends its activity entry (11 §11): exactly one entry per call, whatever its outcome,
    /// with the MCP tool that made it.
    #[must_use]
    pub fn invoke_audited(&self, inv: Invocation, tool: &str) -> Envelope {
        let started = std::time::Instant::now();
        let (command, params, origin) = (inv.command.clone(), inv.params.clone(), inv.origin.clone());
        let env = self.invoke(inv);
        self.audit_call(&origin, tool, &command, &params, &env, started.elapsed());
        env
    }

    /// Runs one agent batch and appends its activity entry (one for the batch; 11 §11 groups by batch).
    #[must_use]
    pub fn batch_audited(&self, req: BatchRequest, origin: Origin, tool: &str) -> Envelope {
        let started = std::time::Instant::now();
        let params = serde_json::to_value(&req).unwrap_or(Value::Null);
        let env = self.batch(req, origin.clone());
        self.audit_call(&origin, tool, "batch", &params, &env, started.elapsed());
        env
    }

    /// [`ExecutorHandle::batch_audited`] for a caller that can cancel its request ([`ExecutorHandle::batch_until`]).
    #[must_use]
    pub fn batch_audited_until(
        &self,
        req: BatchRequest,
        origin: Origin,
        tool: &str,
        cancelled: Cancelled<'_>,
    ) -> Envelope {
        let started = std::time::Instant::now();
        let params = serde_json::to_value(&req).unwrap_or(Value::Null);
        let env = self.batch_until(req, origin.clone(), cancelled);
        self.audit_call(&origin, tool, "batch", &params, &env, started.elapsed());
        env
    }

    /// Appends one activity entry for a call the MCP server answered itself (a server-side tool such as
    /// `describe_command`, or a tool whose capability arrives with a later milestone). No-op for non-agent origins.
    pub fn audit_call(
        &self,
        origin: &Origin,
        tool: &str,
        command: &str,
        params: &Value,
        env: &Envelope,
        took: Duration,
    ) {
        self.audit_logical_call(origin, &AuditCall { tool, command, params, env, took, cached: false });
    }

    /// What the audio output reports now, read without the document thread (`None` in an executor without one).
    #[must_use]
    pub fn sound_heard(&self) -> Option<SoundHeard> {
        self.sound.as_ref().map(|e| e.heard_now())
    }

    /// The host gives its audio output (design note 1 §6: the device in the window, a capture in tests); without one
    /// playback is silent and `sound.deviceUnavailable` is told once. What played on the previous output stops.
    ///
    /// # Errors
    /// `internal` (`engineStopped`) once the document thread has ended; `command.timeout`.
    pub fn set_audio_out(&self, out: Box<dyn tt_audio::output::AudioOut>) -> Result<(), CommandError> {
        Poster(self.tx.clone()).run(self.config.budget, move |core| {
            if let Some(s) = core.session_mut()
                && let Some(e) = s.audio.engine.clone()
            {
                s.audio.device = out.name();
                e.set_out(out);
                s.audio.device_told = false;
            }
        })
    }

    /// The host tells the kernel where its attached-mode HTTP server serves (`Some(url)`, the discovery file's
    /// endpoint) or that it stopped (`None`), so `agent.server.status` reports the serving endpoint however the server
    /// was started (D-62 item 1, C44A-R1-40; 11 §15.1). Queued without waiting, like the activity record.
    pub fn set_agent_serving(&self, endpoint: Option<String>) {
        let _ = self.tx.send(Request::Run(Box::new(move |core| {
            if let Some(s) = core.session_mut() {
                s.agents.serving = endpoint;
            }
        })));
    }

    /// [`ExecutorHandle::audit_call`] for a call whose answer may have come from the `requestId` cache (`cached`):
    /// the entry is marked, and a replay leaves it out (C14-R2-03). A batch records the steps it committed
    /// (C14-R2-02).
    pub fn audit_logical_call(&self, origin: &Origin, call: &AuditCall<'_>) {
        let Origin::Agent { session, name, .. } = origin else { return };
        let AuditCall { tool, command, params, env, took, cached } = *call;
        // Steps that committed: an atomic batch commits all of them or none; a sequential batch commits each
        // successful step on its own (11 §7.3). A dry run commits nothing.
        // Commit facts come from the commits themselves, not from the answer's status (C14-R3-01): an atomic batch
        // whose file could not be published still committed all its steps.
        let committed_steps = (command == "batch").then(|| {
            let atomic = params.get("atomic").and_then(Value::as_bool).unwrap_or(true);
            let steps = env.steps.as_deref().unwrap_or_default();
            if env.dry_run || params.get("dryRun").and_then(Value::as_bool) == Some(true) {
                Vec::new()
            } else if atomic {
                if env.committed { (0..steps.len()).collect() } else { Vec::new() }
            } else {
                steps.iter().enumerate().filter(|(_, s)| s.committed && !s.dry_run).map(|(i, _)| i).collect()
            }
        });
        let entry = agents::ActivityEntry {
            seq: 0,
            time: time::now_iso(),
            session_id: session.clone(),
            client: name.clone(),
            tool: tool.to_owned(),
            command_id: command.to_owned(),
            params: agents::redact(params),
            status: match env.status {
                Status::Ok => "ok",
                Status::NeedsConfirmation => "needs_confirmation",
                Status::Error => "error",
            }
            .to_owned(),
            error_code: env.error.as_ref().map(|e| e.code.clone()),
            error_reason: env.error.as_ref().and_then(|e| error_reason(&e.details)),
            undo_step_id: env.undo.as_ref().map(|u| u.step_id.clone()),
            changed_count: env.changes.len(),
            dry_run: env.dry_run,
            cached_retry: cached,
            committed_steps,
            document_rev: env.document_rev,
            duration_ms: u64::try_from(took.as_millis()).unwrap_or(u64::MAX),
        };
        // Queued behind the call it records, without waiting: the reply never blocks on a busy worker (C23-R1-07).
        let _ = self.tx.send(Request::Run(Box::new(move |core| {
            let _ = core.audit(entry);
        })));
    }

    /// Opens a document as the project, as the user, refusing to discard unsaved changes of an open project
    /// ([`ExecutorHandle::open_document_with`] with [`UnsavedPolicy::Fail`]).
    #[must_use]
    pub fn open_document(&self, doc: Document, path: Option<String>, read_only: bool) -> Envelope {
        self.open_document_with(doc, OpenOptions { path, read_only, on_unsaved: UnsavedPolicy::Fail }, Origin::User)
    }

    /// The guarded load transaction (ADR-0013 §16; C12-R1-01): the origin needs the scopes of `project.open`, and a
    /// modified open project is only replaced as `on_unsaved` says (`project.unsavedChanges` by default). The
    /// replacement is recorded (`project.closed`, `project.opened`). `project.open` installs packages the same way.
    #[must_use]
    pub fn open_document_with(&self, doc: Document, options: OpenOptions, origin: Origin) -> Envelope {
        self.call("project.open", |r| Request::Open(Box::new(doc), options, origin, r))
            .unwrap_or_else(|e| Envelope::error(e, None))
    }

    /// An immutable snapshot of the live document (copy-on-write: cheap).
    ///
    /// # Errors
    /// `command.timeout`, `internal`.
    pub fn snapshot(&self) -> Result<Option<Document>, CommandError> {
        self.call("snapshot", Request::Snapshot)
    }

    /// The composition of a Drawing view for the interactive canvas (M4 C4.2b; design note 1 §9): the drawings shown
    /// with their revisions, the background, the grid and the solid colour values. A read on the document thread.
    ///
    /// # Errors
    /// `view.notFound`, `no.project`, `command.timeout`, `internal`.
    pub fn canvas_scene(&self, view_id: &str) -> Result<canvas::Scene, CommandError> {
        let view = view_id.to_owned();
        self.call("canvas", |r| {
            Request::Run(Box::new(move |core| {
                let _ = r.send(core.canvas_scene(&view));
            }))
        })?
    }

    /// [`Self::canvas_scene`] with its build sequence number (form 1.7, `docs/canvas-format.md` §16; ruling F-83 item
    /// 6), taken on the engine's thread as the answer is built: the window's answers by either channel (a view's own
    /// request, the commit trip) are ordered by it when their `documentRev` is the same.
    ///
    /// # Errors
    /// As [`Self::canvas_scene`].
    pub fn canvas_scene_numbered(&self, view_id: &str) -> Result<(canvas::Scene, u64), CommandError> {
        let view = view_id.to_owned();
        self.call("canvas", |r| {
            Request::Run(Box::new(move |core| {
                let answer = core.canvas_scene(&view);
                let _ = r.send(answer.map(|scene| (scene, canvas::next_build_seq())));
            }))
        })?
    }

    /// [`Self::canvas_scene`] with its trip's times on the engine's side (M6 C6.1c step (b), the window's
    /// `--canvas-metrics` receipt; design note 4 §8.4), in epoch microseconds ([`epoch_us`]): when the call was queued,
    /// when the document thread took it, and when the answer was built; and its build sequence number (as
    /// [`Self::canvas_scene_numbered`]).
    ///
    /// # Errors
    /// As [`Self::canvas_scene`].
    pub fn canvas_scene_timed(&self, view_id: &str) -> Result<(canvas::Scene, [u64; 3], u64), CommandError> {
        let view = view_id.to_owned();
        let queued = epoch_us();
        self.call("canvas", |r| {
            Request::Run(Box::new(move |core| {
                let started = epoch_us();
                let answer = core.canvas_scene(&view);
                let built = epoch_us();
                let _ = r.send(answer.map(|scene| (scene, [queued, started, built], canvas::next_build_seq())));
            }))
        })?
    }

    /// The interactive canvas's payload of one drawing (M4 C4.2b; design note 1): `drawing_id`, or the current drawing
    /// when `None`, at `generation` and zoom `bucket`, in the variant `opts` names (outlines only, 02 §10.2;
    /// approximate pencil strokes, `display.fastPencilRendering`). The document thread only takes the snapshot; the walk, the
    /// tessellation and the encoding run on the calling thread.
    ///
    /// # Errors
    /// `drawing.noTarget`, `ref.notFound`, `no.project`, the walk's refusals, `command.timeout`, `internal`.
    pub fn canvas_drawing(
        &self,
        drawing_id: Option<&str>,
        generation: u64,
        bucket: i16,
        opts: canvas::PayloadOptions,
    ) -> Result<canvas::CanvasPayload, CommandError> {
        let want = drawing_id.map(str::to_owned);
        let src = self.call("canvas", |r| {
            Request::Run(Box::new(move |core| {
                let _ = r.send(core.canvas_source(want.as_deref()));
            }))
        })??;
        canvas::payload(&src, generation, bucket, opts)
    }

    /// A texture image's pixels for the interactive canvas (`docs/canvas-format.md` §23; M7 ruling G-28 item 3), reduced
    /// to at most `max_side` pixels a side. The document thread only hands out the blob store; the image is read and
    /// decoded on the calling thread.
    ///
    /// # Errors
    /// `no.project`, `ref.notFound` for an image the project does not hold or that cannot be read, `command.timeout`.
    pub fn canvas_image(&self, image: &str, max_side: u32) -> Result<Vec<u8>, CommandError> {
        let blobs = self.call("canvas", |r| {
            Request::Run(Box::new(move |core| {
                let _ = r.send(
                    core.session()
                        .and_then(|s| s.project.as_ref())
                        .map(|p| p.store.blobs.clone())
                        .ok_or_else(cx::no_project),
                );
            }))
        })??;
        canvas::image_payload(&blobs, image, max_side)
    }

    /// A skin element's deformed outline (`docs/canvas-format.md` §19.7; ruling F-126): the TTRD outline payload at
    /// `bucket` in the skeleton's drawing units, when the element's outline key is still `pose`, or `pose` is one a bone
    /// drag's preview kept for it at its current stamp (design note 13 §12; ruling F-145 item 1).
    ///
    /// # Errors
    /// `canvas.stale` (`details.pose`: the current key) when the pose moved on; `ref.notFound` for an element the view
    /// does not draw deformed; the walk's refusals.
    pub fn canvas_skin_outline(
        &self,
        view_id: &str,
        element_id: &str,
        pose: &str,
        bucket: i16,
        generation: u64,
    ) -> Result<Vec<u8>, CommandError> {
        let (view, element) = (view_id.to_owned(), element_id.to_owned());
        let wanted = pose.to_owned();
        let (mut src, previewed) = self.call("canvas", |r| {
            Request::Run(Box::new(move |core| {
                let previewed = core
                    .session()
                    .and_then(|s| s.outline_previews.get(&element))
                    .and_then(|ps| ps.iter().find(|p| p.pose == wanted))
                    .cloned();
                let _ = r.send(core.skin_source(&view, &element).map(|src| (src, previewed)));
            }))
        })??;
        let current = canvas::stamp_hex(&src.placement.pose_key(&src.stamp));
        if current != pose
            && let Some(p) = previewed.filter(|p| p.stamp == src.stamp)
        {
            src.placement = p.placement;
            return canvas::skin_outline_payload(&src, generation, bucket.clamp(-8, 8));
        }
        if current != pose {
            return Err(CommandError::with_details(
                "canvas.stale",
                format!("the outline of `{element_id}` is now at pose {current}"),
                serde_json::json!({ "elementId": element_id, "pose": current }),
            ));
        }
        canvas::skin_outline_payload(&src, generation, bucket.clamp(-8, 8))
    }

    /// `canvas_skin` (`docs/canvas-format.md` §19.4): the TTSK payload of skin element `element_id` as the Camera view
    /// `view_id` draws it now, when its stamp is `stamp` (16 hexadecimal digits). The snapshot is taken on the document
    /// thread; the walk, the tessellation, the weights and the encoding run on the calling thread.
    ///
    /// # Errors
    /// `canvas.stale` when the current stamp differs; `ref.notFound` for an element not drawn deformed; `canvas.pending`
    /// while its job runs; `canvas.tooLarge` past §18.6's bound; `view.notFound`,
    /// `no.project`, the walk's refusals, `command.timeout`, `internal`.
    pub fn canvas_skin(
        &self,
        view_id: &str,
        element_id: &str,
        stamp: &str,
        generation: u64,
    ) -> Result<Vec<u8>, CommandError> {
        let (view, element) = (view_id.to_owned(), element_id.to_owned());
        let src = self.call("canvas", |r| {
            Request::Run(Box::new(move |core| {
                let _ = r.send(core.skin_source(&view, &element));
            }))
        })??;
        let current = canvas::stamp_hex(&src.stamp);
        if current != stamp {
            return Err(CommandError::with_details(
                "canvas.stale",
                format!("the skin of `{element_id}` is now at stamp {current}"),
                serde_json::json!({ "elementId": element_id, "stamp": current }),
            ));
        }
        let pending = |job: Option<String>| {
            CommandError::with_details(
                "canvas.pending",
                format!("the skin of `{element_id}` is being deformed; its payload follows when the job ends"),
                serde_json::json!({ "elementId": element_id, "stamp": current, "jobId": job }),
            )
        };
        match skin_jobs::ensure(&self.jobs, &self.skin_jobs, &src, generation, true)? {
            skin_jobs::State::Ready(b) => Ok(b.as_ref().clone()),
            skin_jobs::State::Inline(parts) => {
                // Within a frame's work (vertices x bones), so never past §18.6's bound; refused if it were.
                let mut weights = tt_render::skin::SkinWeights::new();
                src.placement
                    .weights_of(&parts.positions(), &mut weights)
                    .map_err(|reached| skin_jobs::too_large(element_id, &src.stamp, reached))?;
                canvas::skin_encode(&src, parts, weights, generation)
            }
            skin_jobs::State::Pending(job) => Err(pending(job)),
            // An explicit ask restarts a cancelled key (`restart`), so this is not answered; refused as pending.
            skin_jobs::State::Cancelled => Err(pending(None)),
            skin_jobs::State::TooLarge(reached) => Err(skin_jobs::too_large(element_id, &src.stamp, reached)),
        }
    }

    /// Subscribes to events (11 §9). Events are delivered after each call that produced them.
    #[must_use]
    pub fn subscribe(&self) -> Receiver<Event> {
        let (tx, rx) = mpsc::channel();
        self.subscribers.subs.lock().unwrap_or_else(PoisonError::into_inner).push(tx);
        rx
    }

    /// `list_commands` (11 §7.1): every command with `enabled` evaluated for the given origin.
    ///
    /// # Errors
    /// `command.timeout`, `internal`.
    pub fn list_commands(&self, origin: Origin) -> Result<Vec<Value>, CommandError> {
        self.call("list_commands", |r| Request::List(origin, r))
    }

    /// `describe_command` (11 §7.1).
    #[must_use]
    pub fn describe_command(&self, id: &str) -> Option<Value> {
        registry().ok().and_then(|r| r.get(id)).map(tt_registry::Entry::describe)
    }

    /// The job table (job commands submit work to it).
    #[must_use]
    pub fn jobs(&self) -> &Arc<JobTable> {
        &self.jobs
    }

    /// `job.wait` (C12-R1-04): the invocation contract runs on the document thread (remembered requests, scopes,
    /// parameters, `expectRev`, ownership); the wait itself happens on the caller's thread (11 P5), bounded by the
    /// command's own `timeoutMs` (11 §15.2), and the envelope is completed and remembered on the document thread.
    fn job_wait(&self, inv: Invocation) -> Envelope {
        self.job_wait_until(inv, &not_cancelled)
    }

    /// `job.wait` for a caller that can cancel its request (C34-R2-02): the wait (and the attached retry's wait) ends
    /// on cancellation with `command.timeout`, `reason: "cancelled"` and the `jobId`; the job is untouched. The two
    /// bookkeeping halves on the document thread run as usual, so the call in flight is always finished.
    fn job_wait_until(&self, inv: Invocation, cancelled: Cancelled<'_>) -> Envelope {
        let start = match self.call("job.wait", |r| Request::WaitBegin(inv.clone(), r)) {
            Ok(s) => s,
            Err(e) => return Envelope::error(e, None),
        };
        let (job_id, timeout) = match start {
            run::WaitStart::Done(env) => return *env,
            run::WaitStart::Wait { job_id, timeout } => (job_id, timeout),
            // An identical retry gets the envelope of the call in flight (C12-R3-03), at most the owner's wait plus
            // one watchdog budget later.
            run::WaitStart::Attached { envelope, timeout: owner_wait } => {
                let job = inv.params.get("jobId").and_then(Value::as_str).unwrap_or_default().to_owned();
                let deadline = std::time::Instant::now() + owner_wait.saturating_add(self.config.budget);
                loop {
                    let left = deadline.saturating_duration_since(std::time::Instant::now());
                    match envelope.recv_timeout(left.min(CANCEL_POLL)) {
                        Ok(env) => return env,
                        Err(RecvTimeoutError::Timeout) if cancelled() => {
                            return Envelope::error(wait_cancelled_error(&job), None);
                        }
                        Err(RecvTimeoutError::Timeout) if !left.is_zero() => {}
                        Err(_) => return Envelope::error(timeout("job.wait", self.config.budget), None),
                    }
                }
            }
        };
        let outcome = match wait_sliced(&self.jobs, &job_id, timeout, cancelled) {
            Some(waited) => waited.and_then(|(record, timed_out)| commands::job::wait_result(record, timed_out)),
            None => Err(wait_cancelled_error(&job_id)),
        };
        self.call("job.wait", |r| Request::WaitFinish(inv, outcome, r)).unwrap_or_else(|e| Envelope::error(e, None))
    }
}

fn document_thread(
    mut core: run::Core,
    rx: &Receiver<Request>,
    subscribers: &host::Bus,
    shell: &host::ShellShared,
    cancel: &Arc<tt_vector::work::CancelState>,
    budget: Duration,
) {
    let bound = ask_bound(budget);
    // A call's events are broadcast before its reply is sent, so a subscriber has them when the caller has the result;
    // the kernel's visible floats are published at the same point (the freshness quorum, C41-R3-06).
    let flush = |core: &mut run::Core| {
        if let Some(s) = core.session() {
            shell.publish_floats(s);
            // The thumbnails and the preview's frames follow the open project's generation (rulings E-70, E-71, G-56).
            let generation = s.project.as_ref().map_or(0, |p| p.generation);
            if let Some(t) = &s.thumbs {
                t.follow(generation);
            }
            preview_cache::lock(&s.previews).follow(generation);
        }
        broadcast(subscribers, &core.take_events());
    };
    tt_vector::work::set_cancel_state(Some(cancel.clone()));
    let mut degraded = false;
    while let Ok(req) = rx.recv() {
        let (token, link, queued, req) = match req {
            Request::Tagged(t, link, at, r) => (t, link, Some(at), *r),
            r => (0, None, None, r),
        };
        // A request whose caller already timed out never begins (C23-R2-01), nor one whose caller says at dequeue that
        // it cancelled (C34-R2-01); that caller is told it was discarded, not that the worker stopped (C34-R2-04).
        caller::set(link.clone(), bound);
        // A probed query (a notice-only link) is not discarded for its caller's cancellation: it changes nothing and
        // stops at its next work-account check; a timed-out caller's request is discarded whatever it is.
        let query = link.as_ref().is_some_and(|l| !l.ask);
        let marked = match cancel.cause(token) {
            Some(tt_vector::work::Cause::Cancelled) => !query,
            Some(tt_vector::work::Cause::Timeout) => true,
            None => false,
        };
        if token != 0 && (marked || caller::cancelled()) {
            if let Some(l) = &link {
                let _ = l.tx.send(CallerMsg::Discarded);
            }
            caller::set(None, bound);
            cancel.forget(token);
            continue;
        }
        cancel.current.store(token, std::sync::atomic::Ordering::Release);
        core.set_call_start(queued);
        let shutdown = matches!(req, Request::Shutdown);
        // Ruling E-29: a panic while serving a request, outside the invocation boundary that contains handler panics
        // (`run::run_step`), leaves the session in a state the engine cannot vouch for. The engine is degraded: it
        // raises the host-only notice once, stops serving (every later call answers `stopped()`, which names the way
        // out) and writes no snapshot of that session.
        let served = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match req {
            Request::Invoke(_, Prepared { picture: Some(p), .. }, reply)
                if !p.is_of(core.session().and_then(|s| s.project.as_ref()).map_or(0, |p| p.generation)) =>
            {
                let _ = reply.send(None);
            }
            Request::Invoke(inv, prepared, reply) => {
                host::acting(subscribers, &inv.origin, &inv.command, true);
                // Ruling G-13 item 4: the handler takes the file this call prepared, never another call's.
                if let Some(s) = core.session() {
                    s.imports.select(prepared.import);
                    s.sounds.select(prepared.sound);
                    s.offload.finish(prepared.picture);
                }
                let env = core.invoke(&inv);
                if let Some(s) = core.session() {
                    s.imports.select(None);
                    s.sounds.select(None);
                    s.offload.finish(None);
                }
                let cached = core.take_served_from_cache();
                flush(&mut core);
                host::acting(subscribers, &inv.origin, &inv.command, false);
                let _ = reply.send(Some((env, cached)));
            }
            Request::Plan(inv, reply) => {
                let plan = core.plan_picture(&inv);
                flush(&mut core);
                let _ = reply.send(plan);
            }
            Request::Batch(b, origin, reply) => {
                host::acting_batch(subscribers, &origin, "batch", Some((&b.label, b.steps.len())), true);
                let env = core.batch(&b, &origin);
                flush(&mut core);
                host::acting_batch(subscribers, &origin, "batch", Some((&b.label, b.steps.len())), false);
                let _ = reply.send(env);
            }
            Request::Open(doc, options, origin, reply) => {
                let env = core.load(*doc, &options, &origin);
                flush(&mut core);
                let _ = reply.send(env);
            }
            Request::WaitBegin(inv, reply) => {
                let start = core.wait_begin(&inv);
                flush(&mut core);
                let _ = reply.send(start);
            }
            Request::WaitFinish(inv, outcome, reply) => {
                let env = core.wait_finish(&inv, outcome);
                flush(&mut core);
                let _ = reply.send(env);
            }
            Request::Snapshot(reply) => {
                let doc = core.session().and_then(|s| s.project.as_ref()).map(|p| p.doc.clone());
                let _ = reply.send(doc);
            }
            Request::List(origin, reply) => {
                let listed = list(&mut core, origin);
                flush(&mut core);
                let _ = reply.send(listed);
            }
            Request::Run(f) => {
                f(&mut core);
                // Events of posted work (a sound decoded in the background: `sound.waveform.ready`) go out at once.
                flush(&mut core);
            }
            Request::Tick => {
                let _ = maintenance::tick(&mut core, false);
            }
            Request::PlaybackTick(generation, ms) => core.playback_tick(generation, ms),
            Request::Maintenance(force, reply) => {
                let timings = maintenance::tick(&mut core, force);
                flush(&mut core);
                let _ = reply.send(timings);
            }
            Request::Shutdown | Request::Tagged(..) => {}
        }));
        if let Err(payload) = served {
            let message = payload
                .downcast_ref::<&str>()
                .map(|m| (*m).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stderr(),
                "toontown: the engine is degraded after a panic outside an invocation: {message}; it stops serving"
            );
            shell.degraded.store(true, std::sync::atomic::Ordering::Release);
            broadcast(
                subscribers,
                &[Event { name: "shell.engineDegraded".to_owned(), payload: json!({ "message": message }) }],
            );
            degraded = true;
        }
        // The link is released only after the reply was sent, so a caller woken by its release finds the reply.
        caller::set(None, bound);
        drop(link);
        core.set_call_start(None);
        cancel.current.store(0, std::sync::atomic::Ordering::Release);
        if token != 0 {
            cancel.forget(token);
        }
        if shutdown || degraded {
            break;
        }
        flush(&mut core);
    }
    maintenance::stop(&mut core);
    // The project (lock, recovery files) is released before the dropper is told the thread is done.
    drop(core);
}

/// Delivers one event from outside the document thread (the thumbnails' worker, M5 ruling E-56).
pub(crate) fn broadcast_one(bus: &host::Bus, event: Event) {
    broadcast(bus, &[event]);
}

/// Delivers events to every live subscriber (dropping closed ones).
fn broadcast(bus: &host::Bus, events: &[Event]) {
    if events.is_empty() {
        return;
    }
    let mut subs = bus.subs.lock().unwrap_or_else(PoisonError::into_inner);
    subs.retain(|s| events.iter().all(|e| s.send(e.clone()).is_ok()));
    // Counted under the lock, after delivery: a subscriber that has seen N events finds the count at least N.
    bus.seq.fetch_add(u64::try_from(events.len()).unwrap_or(u64::MAX), std::sync::atomic::Ordering::AcqRel);
}

/// `list_commands` on the document thread: enablement is evaluated against the current context.
fn list(core: &mut run::Core, origin: Origin) -> Vec<Value> {
    let registry = core.registry();
    let Some(session) = core.session_mut().map(std::mem::take) else { return Vec::new() };
    let cx = Cx::new(session, origin.clone(), "list_commands", true);
    let mut out = Vec::with_capacity(registry.len());
    for e in registry.entries() {
        let missing: Vec<&str> = e.scopes().into_iter().filter(|s| !origin.has_scope(*s)).map(|s| s.as_str()).collect();
        let disabled: Option<String> = if e.spec.kind == Kind::Event {
            Some("events are delivered to subscribers, not invoked".to_owned())
        } else if let DeclStatus::NotImplemented { owner } = e.status() {
            Some(format!("implemented in {owner}"))
        } else if !missing.is_empty() {
            Some(format!("needs the scopes {missing:?}"))
        } else if let Some(c) = e.command {
            if c.decl.needs_project && !cx.has_project() {
                Some("no project is open".to_owned())
            } else {
                c.decl.enablement.check.and_then(|check| check(&cx).err()).map(|d| d.reason)
            }
        } else {
            None
        };
        let mut v = json!({
            "id": e.id(),
            "kind": e.spec.kind.as_str(),
            "label": e.command.map_or(e.spec.summary, |c| c.decl.label),
            "summary": e.spec.summary,
            "enabled": disabled.is_none(),
            "scopes": e.scopes().iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            "undoable": e.command.is_some_and(|c| c.decl.undo.is_some()),
        });
        if let (Some(r), Some(m)) = (disabled, v.as_object_mut()) {
            m.insert("disabledReason".into(), json!(r));
        }
        out.push(v);
    }
    if let Some(s) = core.session_mut() {
        *s = cx.into_session();
    }
    out
}

/// Measurement hooks (dev-only feature `test-hooks`; never in a product build): lift Flatten's work budget so the
/// C22-T2 measurement can time a 100 000-stroke merge to completion (M2 C2.4); set the undo history's memory bound
/// (M5 ruling E-51).
#[cfg(feature = "test-hooks")]
pub mod hooks {
    use std::sync::atomic::{AtomicU64, Ordering};

    static MERGE_BUDGET: AtomicU64 = AtomicU64::new(0);

    /// Flatten's work budget from now on (0: the product's).
    pub fn set_merge_work_budget(units: u64) {
        MERGE_BUDGET.store(units, Ordering::Release);
    }

    pub(crate) fn merge_work_budget() -> Option<u64> {
        let b = MERGE_BUDGET.load(Ordering::Acquire);
        (b > 0).then_some(b)
    }

    static HISTORY_BOUND: AtomicU64 = AtomicU64::new(0);

    /// The undo history's memory bound in bytes from now on (0: the product's 1 GiB; M5 ruling E-51): the tests of the
    /// bound run with steps of a known size against a small bound.
    pub fn set_history_bound(bytes: u64) {
        HISTORY_BOUND.store(bytes, Ordering::Release);
    }

    static THUMBNAIL_DELAY_MS: AtomicU64 = AtomicU64::new(0);

    /// A delay before each of the window's thumbnails renders, from now on (0: none; M5 ruling E-56's test: thumbnails
    /// pending while ordinary commands answer at their normal speed).
    pub fn set_thumbnail_delay_ms(ms: u64) {
        THUMBNAIL_DELAY_MS.store(ms, Ordering::Release);
    }

    /// Palette files whose preparation waits (by file name): entered, released.
    static IMPORT_GATES: std::sync::Mutex<Vec<(String, bool, bool)>> = std::sync::Mutex::new(Vec::new());
    static IMPORT_GATE_MOVED: std::sync::Condvar = std::sync::Condvar::new();

    fn gates() -> std::sync::MutexGuard<'static, Vec<(String, bool, bool)>> {
        IMPORT_GATES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The next preparation of a palette file named `name` waits until [`release_import`] (ruling G-11's test: a query
    /// is answered while an import reads its file). Gated by name, so other tests' imports never wait.
    pub fn gate_import(name: &str) {
        gates().push((name.to_owned(), false, false));
    }

    /// Waits until a preparation of `name` has entered its gate; false after `timeout`.
    #[must_use]
    pub fn wait_import_entered(name: &str, timeout: std::time::Duration) -> bool {
        let guard = gates();
        let (held, waited) = IMPORT_GATE_MOVED
            .wait_timeout_while(guard, timeout, |g| !g.iter().any(|(n, entered, _)| n == name && *entered))
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        drop(held);
        !waited.timed_out()
    }

    /// Lets the gated preparation of `name` go on.
    pub fn release_import(name: &str) {
        for g in gates().iter_mut().filter(|(n, _, _)| n == name) {
            g.2 = true;
        }
        IMPORT_GATE_MOVED.notify_all();
    }

    /// Called by the preparation: waits at a gate of the file's name (at most a minute), then removes it.
    pub(crate) fn import_gate(path: &std::path::Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut guard = gates();
        let Some(g) = guard.iter_mut().find(|(n, entered, _)| *n == name && !*entered) else { return };
        g.1 = true;
        IMPORT_GATE_MOVED.notify_all();
        let (mut guard, _) = IMPORT_GATE_MOVED
            .wait_timeout_while(guard, std::time::Duration::from_secs(60), |g| {
                g.iter().any(|(n, _, released)| *n == name && !*released)
            })
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.retain(|(n, _, _)| *n != name);
    }

    static HELD_TEXTURES: AtomicU64 = AtomicU64::new(0);
    static OFFSCREEN: AtomicU64 = AtomicU64::new(0);

    /// The decoded-texture bytes one render may hold, from now on (0: the product's 1 GiB; M7 design note 1 §6.1):
    /// the test of the bound renders full-size textures against a small bound.
    pub fn set_held_texture_bound(bytes: u64) {
        HELD_TEXTURES.store(bytes, Ordering::Release);
    }

    /// Sets the most bytes of offscreen images a render may hold, until it is set to 0 (the product's bound; M7 C7.2a).
    pub fn set_offscreen_bound(bytes: u64) {
        OFFSCREEN.store(bytes, Ordering::Release);
    }

    pub(crate) fn offscreen_bound() -> Option<u64> {
        Some(OFFSCREEN.load(Ordering::Acquire)).filter(|b| *b > 0)
    }

    pub(crate) fn held_texture_bound() -> Option<usize> {
        let b = HELD_TEXTURES.load(Ordering::Acquire);
        (b > 0).then(|| usize::try_from(b).unwrap_or(usize::MAX))
    }

    static THUMBNAIL_PIXELS: AtomicU64 = AtomicU64::new(0);

    /// The thumbnail pixels one `colour.palette.get` may render, from now on (0: the product's 65,536 x 32 x 32; ruling
    /// G-17 item 8): the test of the bound reads a small palette against a small bound.
    pub fn set_thumbnail_pixel_bound(pixels: u64) {
        THUMBNAIL_PIXELS.store(pixels, Ordering::Release);
    }

    pub(crate) fn thumbnail_pixel_bound() -> Option<u64> {
        let b = THUMBNAIL_PIXELS.load(Ordering::Acquire);
        (b > 0).then_some(b)
    }

    static THUMBNAIL_BOUND: AtomicU64 = AtomicU64::new(0);

    /// The thumbnail cache's bound in bytes from now on (0: the product's; E-56's test of the bound).
    pub fn set_thumbnail_cache_bound(bytes: u64) {
        THUMBNAIL_BOUND.store(bytes, Ordering::Release);
    }

    pub(crate) fn thumbnail_cache_bound() -> Option<usize> {
        let b = THUMBNAIL_BOUND.load(Ordering::Acquire);
        (b > 0).then(|| usize::try_from(b).unwrap_or(usize::MAX))
    }

    /// The open project's undo history as its memory bound counts it: `(steps, bytes)` (ruling E-70's measurement of
    /// the counted size against the memory really held).
    ///
    /// # Errors
    /// `project.none`, `command.timeout`.
    pub fn history_counted(h: &crate::ExecutorHandle) -> Result<(usize, usize), crate::CommandError> {
        crate::Poster(h.tx.clone()).run(h.config.budget, |core| {
            let s = core.session().ok_or_else(crate::cx::no_project)?;
            let p = s.project.as_ref().ok_or_else(crate::cx::no_project)?;
            Ok::<_, crate::CommandError>((p.history.len(), p.history.bytes()))
        })?
    }

    /// Every document the open project holds checked against the full derivation of its object index (M6 C6.1p,
    /// ruling F-25 item 3): the live document, each revision record's earlier document and snapshot, each undo step's
    /// snapshots and each checkpoint. Returns `(documents checked, differences)`, each difference naming its document.
    ///
    /// # Errors
    /// `project.none`, `command.timeout`.
    pub fn index_check(h: &crate::ExecutorHandle) -> Result<(usize, Vec<String>), crate::CommandError> {
        crate::Poster(h.tx.clone()).run(h.config.budget, |core| {
            let s = core.session().ok_or_else(crate::cx::no_project)?;
            let p = s.project.as_ref().ok_or_else(crate::cx::no_project)?;
            let mut docs: Vec<(String, &tt_model::document::Document)> = vec![("live".to_owned(), &p.doc)];
            for r in &p.log {
                if let Some(d) = &r.before {
                    docs.push((format!("revision {} before", r.rev), d));
                }
                if let crate::session::Back::Snapshot(d) = &r.back {
                    docs.push((format!("revision {} back snapshot", r.rev), d));
                }
            }
            for st in p.history.steps() {
                if let crate::history::StepEdit::Snapshot { before, after } = &st.edit {
                    docs.push((format!("step {} before", st.id), before));
                    docs.push((format!("step {} after", st.id), after));
                }
            }
            for c in &p.checkpoints {
                docs.push((format!("checkpoint {}", c.name), &c.doc));
            }
            let found: Vec<String> = docs
                .iter()
                .filter_map(|(what, d)| d.index_difference_from_full().map(|x| format!("{what}: {x}")))
                .collect();
            Ok::<_, crate::CommandError>((docs.len(), found))
        })?
    }

    /// Takes the open project's undo history out, leaving an empty one, and gives it to the caller (ruling E-73's
    /// check: a counting allocator measures what dropping it frees, the memory the steps really hold, against the
    /// history's count). The project's undo is gone afterwards; for that test only.
    ///
    /// # Errors
    /// `project.none`, `command.timeout`.
    pub fn history_take(h: &crate::ExecutorHandle) -> Result<Box<dyn std::any::Any + Send>, crate::CommandError> {
        crate::Poster(h.tx.clone()).run(h.config.budget, |core| {
            let s = core.session_mut().ok_or_else(crate::cx::no_project)?;
            let p = s.project.as_mut().ok_or_else(crate::cx::no_project)?;
            let taken: Box<dyn std::any::Any + Send> =
                Box::new(std::mem::replace(&mut p.history, crate::history::History::clean()));
            Ok::<_, crate::CommandError>(taken)
        })?
    }

    static SNAPSHOT_BUDGET: AtomicU64 = AtomicU64::new(0);

    /// The revision log's snapshot budget in bytes from now on (0: the product's 256 MiB; ruling E-73's test with a
    /// small budget).
    pub fn set_snapshot_budget(bytes: u64) {
        SNAPSHOT_BUDGET.store(bytes, Ordering::Release);
    }

    pub(crate) fn snapshot_budget() -> Option<usize> {
        let b = SNAPSHOT_BUDGET.load(Ordering::Acquire);
        (b > 0).then(|| usize::try_from(b).unwrap_or(usize::MAX))
    }

    /// The open project's revision log: `(records, kept snapshots, the memory they hold alone by the estimate)`.
    ///
    /// # Errors
    /// `project.none`, `command.timeout`.
    pub fn log_counted(h: &crate::ExecutorHandle) -> Result<(usize, usize, usize), crate::CommandError> {
        crate::Poster(h.tx.clone()).run(h.config.budget, |core| {
            let s = core.session().ok_or_else(crate::cx::no_project)?;
            let p = s.project.as_ref().ok_or_else(crate::cx::no_project)?;
            let (kept, bytes) = crate::session::kept_snapshots(&p.log);
            Ok::<_, crate::CommandError>((p.log.len(), kept, bytes))
        })?
    }

    /// The time the revision log's budget accounting takes on the open project's log, the mean of `runs` calls, with the
    /// log's length (ruling F-30 item 5: the accounting sums every record at each commit).
    ///
    /// # Errors
    /// `project.none`, `command.timeout`.
    pub fn log_budget_time(
        h: &crate::ExecutorHandle,
        runs: u32,
    ) -> Result<(usize, std::time::Duration), crate::CommandError> {
        crate::Poster(h.tx.clone()).run(h.config.budget, move |core| {
            let s = core.session_mut().ok_or_else(crate::cx::no_project)?;
            let p = s.project.as_mut().ok_or_else(crate::cx::no_project)?;
            let started = std::time::Instant::now();
            for _ in 0..runs.max(1) {
                p.fit_log_budget();
            }
            Ok::<_, crate::CommandError>((p.log.len(), started.elapsed() / runs.max(1)))
        })?
    }

    /// Takes the open project's revision log out (an empty one left), so that dropping it shows what the log held
    /// alone (ruling F-30 item 1: the estimate against the counting allocator).
    ///
    /// # Errors
    /// `project.none`, `command.timeout`.
    pub fn log_take(h: &crate::ExecutorHandle) -> Result<Box<dyn std::any::Any + Send>, crate::CommandError> {
        crate::Poster(h.tx.clone()).run(h.config.budget, |core| {
            let s = core.session_mut().ok_or_else(crate::cx::no_project)?;
            let p = s.project.as_mut().ok_or_else(crate::cx::no_project)?;
            let taken: Box<dyn std::any::Any + Send> = Box::new(std::mem::take(&mut p.log));
            Ok::<_, crate::CommandError>(taken)
        })?
    }

    /// One entry of `doc` weighed both ways (ruling F-58): `(the typed estimate, the JSON estimate)`, the bytes the
    /// memory bounds count for it held alone.
    #[must_use]
    pub fn entry_estimates(doc: &tt_model::document::Document, key: &tt_model::document::EntryKey) -> (usize, usize) {
        (crate::heap::entry(doc, key), crate::heap::entry_json(doc, key))
    }

    /// Pause points (ruling E-74's forced interleavings): a point armed by [`arm`] stops the next thread that reaches
    /// it until [`release`]; [`wait_reached`] waits (bounded) until a thread has reached a point. A point never armed
    /// passes at once.
    #[derive(Default)]
    struct Points {
        armed: std::collections::BTreeSet<String>,
        reached: std::collections::BTreeSet<String>,
    }

    static POINTS: std::sync::Mutex<Option<Points>> = std::sync::Mutex::new(None);
    static POINTS_CHANGED: std::sync::Condvar = std::sync::Condvar::new();

    fn points() -> std::sync::MutexGuard<'static, Option<Points>> {
        POINTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Arms a pause point: the next thread reaching it waits until [`release`].
    pub fn arm(point: &str) {
        points().get_or_insert_with(Points::default).armed.insert(point.to_owned());
    }

    /// Releases a pause point (and forgets that it was reached).
    pub fn release(point: &str) {
        let mut g = points();
        let p = g.get_or_insert_with(Points::default);
        p.armed.remove(point);
        p.reached.remove(point);
        POINTS_CHANGED.notify_all();
    }

    /// Waits, at most `bound`, until a thread has reached `point`; whether it has.
    pub fn wait_reached(point: &str, bound: std::time::Duration) -> bool {
        let start = std::time::Instant::now();
        let mut g = points();
        loop {
            if g.as_ref().is_some_and(|p| p.reached.contains(point)) {
                return true;
            }
            let left = bound.saturating_sub(start.elapsed());
            if left.is_zero() {
                return false;
            }
            g = POINTS_CHANGED.wait_timeout(g, left).unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
    }

    /// Marks `point` reached without stopping (an observation point).
    pub(crate) fn reached(point: &str) {
        points().get_or_insert_with(Points::default).reached.insert(point.to_owned());
        POINTS_CHANGED.notify_all();
    }

    /// A pause point in product code: stops while armed (bounded at 30 s, so a test that forgets to release does not
    /// hang the engine).
    pub(crate) fn pause(point: &str) {
        let start = std::time::Instant::now();
        let mut g = points();
        if !g.as_ref().is_some_and(|p| p.armed.contains(point)) {
            return;
        }
        g.get_or_insert_with(Points::default).reached.insert(point.to_owned());
        POINTS_CHANGED.notify_all();
        while g.as_ref().is_some_and(|p| p.armed.contains(point))
            && start.elapsed() < std::time::Duration::from_secs(30)
        {
            g = POINTS_CHANGED
                .wait_timeout(g, std::time::Duration::from_millis(50))
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    pub(crate) fn thumbnail_delay() {
        let ms = THUMBNAIL_DELAY_MS.load(Ordering::Acquire);
        if ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    }

    pub(crate) fn history_bound() -> Option<usize> {
        let b = HISTORY_BOUND.load(Ordering::Acquire);
        (b > 0).then(|| usize::try_from(b).unwrap_or(usize::MAX))
    }
}

/// The answer of a waited job (09 §11.1 item 4; C33-R1-02): the job's final result with its `jobId` when it
/// succeeded, its error with the `jobId` when it failed or was cancelled, `job.waitTimeout` with the `jobId` when it is
/// still running after `wait` (it continues). Used by `wait: true` on a direct call and in a sequential batch.
pub(crate) fn wait_envelope(
    jobs: &JobTable,
    job: &str,
    wait: std::time::Duration,
    document_rev: Option<u64>,
    cancelled: Cancelled<'_>,
) -> Envelope {
    let outcome = match wait_sliced(jobs, job, wait, cancelled) {
        Some(o) => o,
        None => return Envelope::error(wait_cancelled_error(job), document_rev),
    };
    match outcome {
        Ok((record, false)) if record.state == JobState::Succeeded => {
            let mut result = record.result.unwrap_or(Value::Null);
            if let Some(m) = result.as_object_mut() {
                m.insert("jobId".into(), Value::String(job.to_owned()));
            }
            Envelope::ok(result, document_rev)
        }
        Ok((record, false)) => {
            let mut e = record
                .error
                .unwrap_or_else(|| CommandError::new("job.failed", format!("job `{job}` ended {:?}", record.state)));
            if let Some(m) = e.details.as_object_mut() {
                m.insert("jobId".into(), Value::String(job.to_owned()));
            } else {
                *e.details = serde_json::json!({ "jobId": job });
            }
            Envelope::error(e, document_rev)
        }
        Ok((_, true)) => Envelope::error(
            CommandError::with_details(
                "job.waitTimeout",
                format!("job `{job}` is still running after {} ms; it continues", wait.as_millis()),
                serde_json::json!({ "jobId": job, "timeoutMs": u64::try_from(wait.as_millis()).unwrap_or(u64::MAX) }),
            )
            .hint("wait for it with job.wait, or cancel it with job.cancel"),
            document_rev,
        ),
        Err(e) => Envelope::error(e, document_rev),
    }
}

/// A caller's cancellation probe: `true` once the caller cancelled its request (an MCP `notifications/cancelled`, 11 §4).
pub type Cancelled<'a> = &'a (dyn Fn() -> bool + Sync);

/// How often a call and a wait look at their caller's cancellation probe.
pub const CANCEL_POLL: Duration = Duration::from_millis(20);

fn not_cancelled() -> bool {
    false
}

/// Waits for a job up to `wait`, looking at `cancelled` every [`CANCEL_POLL`]: `None` when the caller cancelled first,
/// else the job table's answer (the record and whether the wait timed out).
pub(crate) fn wait_sliced(
    jobs: &JobTable,
    job: &str,
    wait: Duration,
    cancelled: Cancelled<'_>,
) -> Option<Result<(JobRecord, bool), CommandError>> {
    let deadline = std::time::Instant::now() + wait;
    loop {
        // A caller that has cancelled is answered the cancellation (the job continues), also when the job would end
        // within the next slice: the order of the two events, not the job's speed, decides the answer.
        if cancelled() {
            return None;
        }
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let slice = left.min(CANCEL_POLL);
        match jobs.wait(job, slice) {
            Ok((_, true)) if cancelled() => return None,
            Ok((record, true)) if slice >= left => return Some(Ok((record, true))),
            Ok((_, true)) => {}
            other => return Some(other),
        }
    }
}

/// Whether a call carries a link to its caller: none (no probe), a notice-only link (a probed query: the worker never
/// asks, but tells the caller when it discards the request), or a link the worker asks (C34-R2-01, C34-R3-01).
#[derive(Clone, Copy)]
enum Link {
    None,
    Notify,
    Direct,
}

/// The link a request carries to its caller.
#[derive(Clone)]
struct CallerLink {
    tx: Sender<CallerMsg>,
    /// Whether the worker asks this caller at its boundaries.
    ask: bool,
}

/// What the worker sends a cancellable caller (C34-R2-01, C34-R2-04).
enum CallerMsg {
    /// "Is the request cancelled?": the caller answers its probe at once.
    Ask(Sender<bool>),
    /// The request was discarded at dequeue because it was cancelled.
    Discarded,
}

/// The longest the document thread waits for one answer of a caller's probe (C34-R3-01).
pub const ASK_BOUND_MAX: Duration = Duration::from_millis(250);

/// One question's bound: [`ASK_BOUND_MAX`] or a quarter of the watchdog budget, whichever is smaller.
#[must_use]
pub fn ask_bound(budget: Duration) -> Duration {
    ASK_BOUND_MAX.min(budget / 4)
}

/// The link to the caller of the request the document thread is running.
mod caller {
    use std::cell::{Cell, RefCell};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::{Duration, Instant};

    use super::{CallerLink, CallerMsg};

    thread_local! {
        static LINK: RefCell<Option<CallerLink>> = const { RefCell::new(None) };
        static BOUND: Cell<Duration> = const { Cell::new(Duration::ZERO) };
        /// Latched when the caller did not answer in time: it is asked nothing more for this request.
        static UNRESPONSIVE: Cell<bool> = const { Cell::new(false) };
    }

    /// The running request's link (or none) and the bound of one question.
    pub(super) fn set(link: Option<CallerLink>, bound: Duration) {
        LINK.with(|l| *l.borrow_mut() = link);
        BOUND.with(|b| b.set(bound));
        UNRESPONSIVE.with(|u| u.set(false));
    }

    /// Whether the running request carries a notice-only link (a probed standalone query).
    pub(super) fn notice_only() -> bool {
        LINK.with(|l| l.borrow().as_ref().is_some_and(|link| !link.ask))
    }

    /// Asks the caller of the running request whether it cancelled. No link, a notice-only link or a caller that once
    /// failed to answer in time: `false` without asking. An answer within the bound, measured with `Instant`: that
    /// answer. Silence: `false` (the request proceeds as not cancelled; a cancellation seen late is like a commit that
    /// got there first) and the link is latched. An answer at or after the bound is silence, whatever it says
    /// (C34-R4-02). A caller that is gone: `true` (C34-R3-01).
    pub(super) fn cancelled() -> bool {
        let Some(link) = LINK.with(|l| l.borrow().clone()) else { return false };
        if !link.ask || UNRESPONSIVE.with(Cell::get) {
            return false;
        }
        tt_vector::work::note_ask();
        let bound = BOUND.with(Cell::get);
        let asked = Instant::now();
        let (tx, rx) = mpsc::channel();
        if link.tx.send(CallerMsg::Ask(tx)).is_err() {
            return true;
        }
        match rx.recv_timeout(bound) {
            Ok(answer) if asked.elapsed() < bound => answer,
            // An answer at or after the bound (a receive that overshot its timer) is late, and late is silence
            // whatever it says (C34-R4-02): not cancelled at this boundary, and the link latches. A caller that did
            // cancel has marked its token, which every later boundary sees.
            Ok(_) => {
                UNRESPONSIVE.with(|u| u.set(true));
                false
            }
            Err(RecvTimeoutError::Timeout) => {
                UNRESPONSIVE.with(|u| u.set(true));
                false
            }
            Err(RecvTimeoutError::Disconnected) => true,
        }
    }
}

/// Why the request the document thread is running is cancelled, if it is: its watchdog token's cause (a timed-out
/// caller, or a cancelling caller's mark), else its caller's answer when asked (ADR-0020 decision 8; C34-R3-02).
pub(crate) fn cancellation() -> Option<tt_vector::work::Cause> {
    tt_vector::work::cancel_cause().or_else(|| caller::cancelled().then_some(tt_vector::work::Cause::Cancelled))
}

/// Whether the running request is a probed standalone query (its link carries notices only).
pub(crate) fn notice_only_link() -> bool {
    caller::notice_only()
}

/// Whether the request the document thread is running is cancelled ([`cancellation`]). Consulted at every
/// invocation's and batch step's start, at acceptance and before commit, and by waits on the document thread.
pub(crate) fn request_cancelled() -> bool {
    cancellation().is_some()
}

/// Labels a request's refusals for its caller's cancellation (C34-R3-02, C34-R4-01): when the running token's cause is
/// the caller, every `command.timeout` in the envelope says `details.reason: "cancelled"` with a matching hint: the
/// envelope's error, each step's, and every copy nested in a `details.error` (an atomic batch's or group's
/// `batch.stepFailed`). A watchdog timeout is never relabelled.
pub(crate) fn label_cancellation(env: &mut Envelope) {
    if let Some(e) = env.error.as_mut() {
        label_cancelled_error(e);
    }
    for step in env.steps.iter_mut().flatten() {
        if let Some(e) = step.error.as_mut() {
            label_cancelled_error(e);
        }
    }
}

/// The `details.reason` of an error, or of the error nested in its `details.error` (a `batch.stepFailed` whose step was
/// refused for its caller's cancellation says `"cancelled"`; C34-R4-01).
fn error_reason(details: &Value) -> Option<String> {
    match details.get("reason").and_then(Value::as_str) {
        Some(r) => Some(r.to_owned()),
        None => details.get("error").and_then(|e| e.get("details")).and_then(error_reason),
    }
}

/// The hint of a `command.timeout` its caller's cancellation caused.
const CANCELLED_HINT: &str = "its caller cancelled the request: the call stopped before it changed anything";

/// Labels one refusal, and the copies nested in its `details.error`, for the caller's cancellation (see
/// [`label_cancellation`]). Called before an error is cloned or wrapped, so every copy carries the cause. A no-op unless
/// the running token's cause is the caller.
pub(crate) fn label_cancelled_error(e: &mut CommandError) {
    if tt_vector::work::cancel_cause() != Some(tt_vector::work::Cause::Cancelled) {
        return;
    }
    if e.code == tt_registry::codes::COMMAND_TIMEOUT
        && e.details.get("reason").and_then(Value::as_str) != Some("cancelled")
    {
        if let Some(m) = e.details.as_object_mut() {
            m.insert("reason".to_owned(), Value::String("cancelled".to_owned()));
        } else {
            *e.details = serde_json::json!({ "reason": "cancelled" });
        }
        e.hint = Some(CANCELLED_HINT.to_owned());
    }
    label_nested(&mut e.details);
}

/// [`label_cancelled_error`] on a serialized error nested at `details.error`, at any depth.
fn label_nested(details: &mut Value) {
    let Some(inner) = details.get_mut("error").and_then(Value::as_object_mut) else { return };
    if inner.get("code").and_then(Value::as_str) == Some(tt_registry::codes::COMMAND_TIMEOUT) {
        let d = inner.entry("details").or_insert_with(|| serde_json::json!({}));
        if d.get("reason").and_then(Value::as_str) != Some("cancelled") {
            if let Some(m) = d.as_object_mut() {
                m.insert("reason".to_owned(), Value::String("cancelled".to_owned()));
            } else {
                *d = serde_json::json!({ "reason": "cancelled" });
            }
            inner.insert("hint".to_owned(), Value::String(CANCELLED_HINT.to_owned()));
        }
    }
    if let Some(d) = inner.get_mut("details") {
        label_nested(d);
    }
}

/// The refusal of a request its caller cancelled (SI-111: `command.timeout`, `details.reason: "cancelled"`).
fn request_cancelled_error(what: &str) -> CommandError {
    CommandError::with_details(
        tt_registry::codes::COMMAND_TIMEOUT,
        format!("`{what}` was not run: its caller cancelled the request"),
        serde_json::json!({ "commandId": what, "reason": "cancelled" }),
    )
}

/// A picture whose caller cancelled its request while it was made off the document thread.
fn picture_cancelled(what: &str) -> CommandError {
    CommandError::with_details(
        tt_registry::codes::COMMAND_TIMEOUT,
        format!("`{what}` was cancelled: its caller cancelled the request"),
        serde_json::json!({ "commandId": what, "reason": "cancelled" }),
    )
    .hint(CANCELLED_HINT)
}

/// A wait its caller cancelled; the job continues (SI-111).
fn wait_cancelled_error(job: &str) -> CommandError {
    CommandError::with_details(
        tt_registry::codes::COMMAND_TIMEOUT,
        format!("the request was cancelled by its caller; job `{job}` continues"),
        serde_json::json!({ "jobId": job, "reason": "cancelled" }),
    )
    .hint("wait for it with job.wait, or cancel it with job.cancel")
}

/// What the captured views say of particles they do not show as they are at the frame (M7 design note 7 §11): an agent is
/// told what a person reads beside the picture.
fn particle_notices(core: &mut run::Core, target: &str) -> Vec<types::Warning> {
    fn walk(node: &Value, target: &str, out: &mut Vec<types::Warning>) {
        let text = |key: &str| node.get(key).and_then(Value::as_str);
        if let Some((view, message)) = text("id").and_then(|id| id.strip_suffix(".particlesNotice")).zip(text("label"))
            && (target == "window" || target == view)
        {
            out.push(types::Warning {
                code: "view.particlesPending".to_owned(),
                message: format!("{view}: {message}"),
                object_ids: Vec::new(),
            });
        }
        for child in node.get("children").and_then(Value::as_array).into_iter().flatten() {
            walk(child, target, out);
        }
    }
    let mut out = Vec::new();
    if let Some(tree) = core.session().and_then(|s| s.ui.shell().sensors.ui_tree.as_ref()) {
        walk(tree, target, &mut out);
    }
    out
}

/// `inspect.screenshot` in attached mode (M4 C4.2b; design note 5 §2, D-6): the host's capture of what the user sees,
/// in the headless answer's shape (S3); the inline caps are checked before capturing (the long side, S2) and after
/// encoding (the bytes).
fn attached_screenshot(io: &dyn host::AttachedIo, params: &Value, budget: Duration) -> Envelope {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct P {
        #[serde(default)]
        target: Option<String>,
        #[serde(default)]
        region: Option<R>,
    }
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct R {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }
    let p: P = match serde_json::from_value(params.clone()) {
        Ok(p) => p,
        Err(e) => {
            return Envelope::error(
                CommandError::with_details(codes::ARG_INVALID, e.to_string(), json!({ "pointer": "" })),
                None,
            );
        }
    };
    let target = p.target.unwrap_or_else(|| "window".to_owned());
    let region = p.region.map(|r| [r.x, r.y, r.w, r.h]);
    if let Some(r) = region
        && !(r.iter().all(|v| v.is_finite()) && r[2] >= 1.0 && r[3] >= 1.0)
    {
        return Envelope::error(
            CommandError::with_details(
                codes::ARG_INVALID,
                "a region needs finite numbers and a width and height of at least 1",
                json!({ "pointer": "/region" }),
            ),
            None,
        );
    }
    let side = commands::inspect::SCREENSHOT_MAX_SIDE;
    match io.capture(&target, region, side, budget) {
        Ok(c) => {
            let max_bytes = commands::inspect::SCREENSHOT_MAX_BYTES;
            if c.png.len() as u64 > max_bytes {
                return Envelope::error(
                    CommandError::with_details(
                        "render.inlineTooLarge",
                        format!(
                            "a {} x {} screenshot is over the inline limit of {max_bytes} bytes",
                            c.width, c.height
                        ),
                        json!({ "width": c.width, "height": c.height, "bytes": c.png.len(), "maxInlineBytes": max_bytes, "maxInlinePixels": side }),
                    ),
                    None,
                );
            }
            Envelope::ok(
                json!({
                    "png": tt_persist::b64::encode(&c.png),
                    "width": c.width,
                    "height": c.height,
                    "sha256": tt_persist::fsx::sha256(&c.png),
                    "target": target,
                    "viewId": c.view_id,
                    "source": "gui",
                    "drawingId": null,
                    "note": "what the user sees: the window's own pixels, captured by the host (D-6)",
                }),
                None,
            )
        }
        Err(e) => Envelope::error(e, None),
    }
}

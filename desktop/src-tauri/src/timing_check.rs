//! M5 C5.1b (plan §9, design note `reviews/M5-design-timeline-view.md` §10): the Timeline's three-way check through the
//! window's event path, `toontown --timing-check <out.json> [--timing-check-external]`. A diagnostics build only
//! (`m0-diagnostics`, as `--ipc-bench`).
//!
//! The host opens the kernel's sample document (`tt_model::fixture::sample_document(1)`, the document the kernel's
//! three-way tests use) and the window plays each gesture of the plan's §6.3 on the Timeline
//! (`desktop/src/diagnostics/timingCheck.ts`): real DOM pointer events on its canvases and layer list, or, with
//! `--timing-check-external`, a person's or a script's real input (`scripts/c51b-timing-three-way.py`). For each gesture
//! the window replays the samples it is about to send through [`timing_replay`] (the kernel interpreter, nothing
//! committed) before its own release commits them, then compares the two plans, and the state its commit made with
//! the state the plan's commands make run directly. The report is written here and the app exits; without one in
//! [`TIMEOUT`] the app writes a failure and exits with status 2.

use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State};

use crate::diagnostics::{Diagnostics, TimingCheckSettings};
use crate::host::Host;

/// The host gives up and exits with status 2 if no report arrives within this time.
pub const TIMEOUT: Duration = Duration::from_secs(900);

/// What the window runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingCheckPlan {
    /// See [`TimingCheckSettings::external`].
    pub external: bool,
    /// See [`TimingCheckSettings::only`].
    pub only: Option<String>,
    /// See [`TimingCheckSettings::budgets`].
    pub budgets: bool,
    /// The report's folder: where the budgets save their scene while building it.
    pub work_dir: Option<String>,
}

/// The plan when the app was started with `--timing-check`, otherwise `null`.
#[tauri::command]
#[must_use]
pub fn timing_check_plan(diagnostics: State<'_, Diagnostics>) -> Option<TimingCheckPlan> {
    diagnostics.timing_check.as_ref().filter(|t| !t.layout).map(|t| TimingCheckPlan {
        external: t.external,
        only: t.only.clone(),
        budgets: t.budgets,
        // The out path as given may be relative; the work folder holds a project, whose path must be absolute.
        work_dir: std::path::absolute(&t.out)
            .ok()
            .and_then(|out| out.parent().map(|p| p.to_string_lossy().into_owned())),
    })
}

/// The kernel interpreter's plan for the window's layout and samples (`ExecutorHandle::timing_replay`, nothing
/// committed): `{"layout": ..., "samples": [...]}` in, the replay's value out.
///
/// # Errors
/// The JSON text of the interpreter's refusal, or of `arg.invalid` for a request that is not JSON.
#[tauri::command]
pub async fn timing_replay(app: AppHandle, json: String) -> Result<Value, String> {
    let request: Value = serde_json::from_str(&json).map_err(|e| refusal("arg.invalid", &e.to_string()))?;
    let layout = request.get("layout").cloned().unwrap_or(Value::Null);
    let samples = request.get("samples").cloned().unwrap_or(Value::Null);
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Host>().exec().timing_replay(tt_executor::Origin::User, layout, samples, false)
    })
    .await
    .map_err(|e| refusal("internal", &e.to_string()))?
    .map_err(|e| refusal(&e.code, &e.message))
}

/// Writes the window's report next to host facts and exits the app.
///
/// # Errors
/// `diagnostics.notRequested` without `--timing-check`; `fs.unwritable` when the file cannot be written (exit 3).
#[tauri::command]
pub fn timing_check_report(
    app: AppHandle,
    diagnostics: State<'_, Diagnostics>,
    engine: State<'_, tt_engine::Engine>,
    report: Value,
) -> Result<(), tt_engine::ErrorInfo> {
    let Some(settings) = diagnostics.timing_check.as_ref() else {
        return Err(info("diagnostics.notRequested", "the app was not started with --timing-check".into()));
    };
    // The core type the run was pinned to (ruling F-39: scripts/pinned-receipt.ps1 and scripts/sync-receipt.ps1 set
    // TT_CORES), else unpinned.
    let cores = std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned());
    match write_json(&settings.out, &json!({ "host": engine.info(), "cores": cores, "frontend": report })) {
        Ok(()) => {
            app.exit(0);
            Ok(())
        }
        Err(e) => {
            app.exit(3);
            Err(info("fs.unwritable", format!("cannot write {}: {e}", settings.out.display())))
        }
    }
}

/// M8 C8.1b, the sync receipt (SI-281; `--timing-check-budgets --timing-check-only sync`,
/// `desktop/src/diagnostics/syncCheck.ts`): `{"op": "prepare", "dir": ...}` writes the receipt's click track into the
/// folder and answers its path; `{"op": "heard"}` answers what the audio output reports now, with the host's clock in
/// nanoseconds since the first read (the window reads it at each presented frame).
///
/// # Errors
/// The JSON text of `arg.invalid` for an unknown operation, of `fs.unwritable` when the track cannot be written.
#[tauri::command]
pub fn timing_sync(app: AppHandle, op: String, dir: Option<String>) -> Result<Value, String> {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    match op.as_str() {
        "prepare" => {
            let dir = std::path::PathBuf::from(dir.unwrap_or_default());
            let path = dir.join("sync-clicks.wav");
            std::fs::write(&path, click_track()).map_err(|e| refusal("fs.unwritable", &e.to_string()))?;
            Ok(json!({ "path": path.to_string_lossy() }))
        }
        "heard" => {
            let at = EPOCH.get_or_init(std::time::Instant::now).elapsed();
            let heard = app.state::<Host>().exec().sound_heard();
            Ok(json!({ "atNs": u64::try_from(at.as_nanos()).unwrap_or(u64::MAX), "heard": heard }))
        }
        other => Err(refusal("arg.invalid", &format!("unknown operation `{other}`"))),
    }
}

/// The receipt's sound: 65 s of 48 kHz mono 16-bit silence with a 2 ms click at every second, 60 dB below full scale
/// (the measurement reads the device's position, not the sound; the clicks are there for a person's ear, faintly).
fn click_track() -> Vec<u8> {
    const RATE: u32 = 48_000;
    const SECONDS: u32 = 65;
    let frames = RATE * SECONDS;
    let mut data = Vec::with_capacity(2 * frames as usize);
    for i in 0..frames {
        let v: i16 = if i % RATE < 96 { 33 } else { 0 };
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + 2 * frames).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(2 * RATE).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(2 * frames).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// Opens the sample document again, its changes discarded: each gesture starts from the same document.
///
/// # Errors
/// The JSON text of the open's refusal.
#[tauri::command]
pub async fn timing_check_reset(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_sample(&app))
        .await
        .map_err(|e| refusal("internal", &e.to_string()))?
}

fn open_sample(app: &AppHandle) -> Result<(), String> {
    let doc = tt_model::fixture::sample_document(1).map_err(|e| refusal("internal", &format!("{e:?}")))?;
    let options =
        tt_executor::OpenOptions { path: None, read_only: false, on_unsaved: tt_executor::UnsavedPolicy::Discard };
    let env = app.state::<Host>().exec().open_document_with(doc, options, tt_executor::Origin::User);
    match env.error {
        Some(e) => Err(refusal(&e.code, &e.message)),
        None => Ok(()),
    }
}

/// At start-up: the sample document opened, and the timeout armed.
pub fn start(app: &AppHandle, settings: &TimingCheckSettings) {
    if let Err(e) = open_sample(app) {
        let _ = writeln!(std::io::stderr(), "toontown: --timing-check could not open the sample document: {e}");
    }
    let app = app.clone();
    let out = settings.out.clone();
    std::thread::spawn(move || {
        std::thread::sleep(TIMEOUT);
        let _ = write_json(
            &out,
            &json!({ "frontend": { "ok": false, "error": "timeout waiting for timing_check_report" } }),
        );
        app.exit(2);
    });
}

fn write_json(path: &Path, value: &Value) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    std::fs::write(path, text + "\n")
}

fn refusal(code: &str, message: &str) -> String {
    json!({ "code": code, "message": message }).to_string()
}

fn info(code: &str, message: String) -> tt_engine::ErrorInfo {
    tt_engine::ErrorInfo { code: code.to_owned(), message, details: json!({}) }
}

//! Tauri commands exposed to the web front end. The front end reaches them only through `desktop/src/ipc/`.
//!
//! Values cross as **JSON text** (ADR-0012): the request arrives as one `json` string argument, the result is returned
//! as a UTF-8 JSON body (`ArrayBuffer` in the webview), and errors reject with the JSON text of the engine's
//! `{code, message, details}` envelope (11 §10). The front end parses the text losslessly.
//!
//! M4 C4.1 (ADR-0021): `run_command` is the one entry point of every GUI action — it invokes a registered command on
//! the executor as the user, exactly as an agent's call would, and answers its envelope. `cancel_request` cancels a
//! cancellable request; `report_shell` carries sensor facts; `dispatch_key` resolves a key through the kernel's keymap;
//! `pick_path` shows a native file picker.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};
use tt_engine::wire::{error_json, from_wire_json, to_wire_json};
use tt_engine::{Engine, PingRequest};

use crate::host::Host;

fn respond<T: serde::Serialize>(value: &T) -> Result<Response, String> {
    to_wire_json(value).map(|text| Response::new(text.into_bytes())).map_err(|e| error_json(&e))
}

fn parse<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, String> {
    from_wire_json(json).map_err(|e| error_json(&e))
}

fn internal(message: impl Into<String>) -> String {
    error_json(&tt_engine::ErrorInfo { code: "internal".into(), message: message.into(), details: json!({}) })
}

/// Round-trip probe for the IPC latency readout.
///
/// # Errors
/// The JSON text of the engine's error envelope.
#[tauri::command]
pub async fn ping(engine: State<'_, Engine>, json: String) -> Result<Response, String> {
    let request: PingRequest = parse(&json)?;
    let response = engine.ping(request).map_err(|e| error_json(&e.to_info()))?;
    respond(&response)
}

/// Internal engine bootstrap information (`EngineInfo`); not the spec query `app.info.get`.
///
/// # Errors
/// The JSON text of an `internal` error if serialisation fails.
#[tauri::command]
pub fn app_info(engine: State<'_, Engine>) -> Result<Response, String> {
    respond(&engine.info())
}

/// `run_command` request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RunRequest {
    command: String,
    #[serde(default)]
    params: Map<String, Value>,
    #[serde(default)]
    options: Option<RunOptions>,
    /// Set when the GUI offers Cancel for this request.
    #[serde(default)]
    request_token: Option<String>,
    /// Ruling F-75 (design note 4 §8.5): for `edit.undo` and `edit.redo`, the open views whose scene answers come back
    /// in the same trip when the call made a step.
    #[serde(default)]
    scenes: Option<Vec<SceneAsk>>,
    /// The colour editor window's own commits name the session they belong to (ruling G-34 item 1): the number that came
    /// with its target. Not a parameter of the command; another window's is not taken.
    #[serde(default)]
    editor_session: Option<u64>,
    /// The release of an effect's slider names its press (ruling G-46 item 1): the number `fx_preview` answered. Not a
    /// parameter of the command.
    #[serde(default)]
    effect_press: Option<u64>,
}

/// One open canvas view in a window commit's trip (ruling F-75): its id and the stamps of the parts it holds (§13.1).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SceneAsk {
    view_id: String,
    #[serde(default)]
    known: Option<Value>,
}

/// The most views one commit's trip answers for (a window has a handful).
const MAX_SCENE_ASKS: usize = 16;

/// The commands whose window answer may carry the scenes (F-75: the window's undo and redo; its commit is
/// `gesture_commit`).
const SCENE_COMMANDS: [&str; 2] = ["edit.undo", "edit.redo"];

/// A view's scene answer for the window, `{generation, scene}` (form 1.5, docs/canvas-format.md §13 and §14): the
/// kernel's scene in plane units, cut by the stamps the window holds, with its build sequence number (form 1.7, §16).
/// `canvas_scene` and the commit's trip (F-75) answer through this one function.
fn window_scene(host: &Host, view_id: &str, known: Option<&Value>) -> Result<Value, tt_executor::CommandError> {
    let generation = host.generation();
    host.exec().canvas_scene_numbered(view_id).map(|(scene, seq)| window_value(generation, scene, seq, known))
}

/// The window's form of a built scene: the plane conversion, the cut by `known` and the build sequence (§13, §14, §16).
fn window_value(generation: u64, scene: tt_executor::canvas::Scene, seq: u64, known: Option<&Value>) -> Value {
    let opening = scene.opening;
    let mut v = json!({ "generation": generation, "scene": scene });
    tt_executor::canvas::plane_answer(&mut v["scene"]);
    tt_executor::canvas::cut_answer(&mut v["scene"], known);
    v["scene"]["buildSeq"] = json!(seq);
    v["scene"]["opening"] = json!(opening);
    v
}

/// Whether a window call made a step (it succeeded and changed the document).
fn made_step(env: &tt_executor::Envelope) -> bool {
    env.error.is_none() && (!env.changes.is_empty() || env.changes_truncated)
}

/// Ruling F-75 (design note 4 §8.5): the window's answer with the asked views' scenes, `{envelope, scenes: [{viewId,
/// answer} | {viewId, error}]}`, built after the call in the same blocking task (the same engine queue: at the call's
/// revision or later). Without an ask, or without a step, the envelope alone as before. With D-50's dev-only scene delay
/// set, no scenes: the delayed path (the notice and the scene trip) stays the one exercised.
fn with_scenes(host: &Host, env: tt_executor::Envelope, asks: Option<Vec<SceneAsk>>) -> Result<Value, String> {
    let asks = match asks {
        Some(a) if made_step(&env) && crate::delay_hooks::scene_delay().is_none() => a,
        _ => return serde_json::to_value(&env).map_err(|e| internal(e.to_string())),
    };
    let scenes: Vec<Value> = asks
        .iter()
        .take(MAX_SCENE_ASKS)
        .map(|a| match window_scene(host, &a.view_id, a.known.as_ref()) {
            Ok(answer) => json!({ "viewId": a.view_id, "answer": answer }),
            Err(e) => {
                json!({ "viewId": a.view_id, "error": { "code": e.code, "message": e.message, "details": *e.details } })
            }
        })
        .collect();
    let envelope = serde_json::to_value(&env).map_err(|e| internal(e.to_string()))?;
    Ok(json!({ "envelope": envelope, "scenes": scenes }))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RunOptions {
    #[serde(default)]
    dry_run: bool,
}

/// Runs one registered command as the user and answers its envelope (11 §7.2). The call runs off the main thread, so
/// the window stays responsive while the executor works (never-block, 11 P5). A successful `app.quit` ends the
/// application after the answer is sent.
///
/// # Errors
/// The JSON text of an `arg.invalid` error for a malformed request; command failures are envelopes, not errors.
#[tauri::command]
pub async fn run_command(app: AppHandle, window: tauri::Window, json: String) -> Result<Response, String> {
    let req: RunRequest = parse(&json)?;
    let app2 = app.clone();
    let label = window.label().to_owned();
    let asks = req.scenes.filter(|_| SCENE_COMMANDS.contains(&req.command.as_str()));
    let (ok, answer) = tauri::async_runtime::spawn_blocking(move || {
        let host = app2.state::<Host>();
        let env = host.run_from(
            &label,
            &req.command,
            Value::Object(req.params),
            req.options.unwrap_or_default().dry_run,
            req.request_token.as_deref(),
            crate::host::Beside { editor_session: req.editor_session, effect_press: req.effect_press },
        );
        let ok = env.is_ok();
        // F-75: the window's undo or redo brings its views' scenes back in the same trip. Every other command's
        // envelope is written to the response directly, as before F-75 (no JSON value between: the window's reads run
        // at every playback frame).
        (ok, if asks.is_some() { with_scenes(&host, env, asks).and_then(|v| respond(&v)) } else { respond(&env) })
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    let quit = ok && json.contains("\"app.quit\"") && is_quit(&json);
    let response = answer?;
    if quit {
        crate::shell::quit_soon(&app);
    }
    Ok(response)
}

fn is_quit(json: &str) -> bool {
    from_wire_json::<RunRequest>(json).is_ok_and(|r| r.command == "app.quit")
}

/// `cancel_request` request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CancelRequest {
    token: String,
}

/// Cancels a cancellable request (ADR-0020 decision 8): its probe sees the flag at the executor's next boundary. A
/// request cancellation never cancels a job.
///
/// # Errors
/// The JSON text of an `arg.invalid` error for a malformed request.
#[tauri::command]
pub fn cancel_request(host: State<'_, Host>, window: tauri::Window, json: String) -> Result<Response, String> {
    let req: CancelRequest = parse(&json)?;
    host.cancel_from(window.label(), &req.token);
    respond(&json!({}))
}

/// The progress of a cancellable request's preparation before the document thread (F-134; M8 C8.1b: a sound import's
/// file read and decoded), `{fraction}`: 0..1 while it runs, `null` before and after it and for a request without one.
/// The busy window's progress bar reads it. Never blocks.
///
/// # Errors
/// The JSON text of an `arg.invalid` error for a malformed request.
#[tauri::command]
pub fn request_progress(host: State<'_, Host>, window: tauri::Window, json: String) -> Result<Response, String> {
    let req: CancelRequest = parse(&json)?;
    respond(&json!({ "fraction": host.progress_from(window.label(), &req.token) }))
}

/// Applies a sensor report (ADR-0021). Never blocks.
///
/// # Errors
/// The JSON text of an `arg.invalid` error for a malformed report.
#[tauri::command]
pub fn report_shell(host: State<'_, Host>, window: tauri::Window, json: String) -> Result<Response, String> {
    let value: Value = parse(&json)?;
    // A report names the engine generation the window last saw; one of another generation is ignored (ruling O-14).
    // Each window's facts are its own; the executor gets their combination (ruling O-2).
    respond(&host.report_from(window.label(), value)?)
}

/// `dispatch_key` request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyRequest {
    keys: String,
}

/// Resolves a key sequence through the kernel's keymap (01 §8.4): the one dispatch real keys and the MCP `key` tool
/// share. The front end then runs the command through `run_command` (with a dialog when parameters are missing).
///
/// # Errors
/// The JSON text of `keymap.invalidSequence` / `keymap.reservedKey`, or `command.timeout`.
#[tauri::command]
pub async fn dispatch_key(app: AppHandle, json: String) -> Result<Response, String> {
    let req: KeyRequest = parse(&json)?;
    let r = tauri::async_runtime::spawn_blocking(move || app.state::<Host>().exec().resolve_key(&req.keys))
        .await
        .map_err(|e| internal(e.to_string()))?;
    match r {
        Ok(resolution) => respond(&resolution),
        Err(e) => Err(error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details })),
    }
}

/// `availability` request: the command references a GUI surface shows.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AvailabilityRequest {
    refs: Vec<CommandRef>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CommandRef {
    command_id: String,
    #[serde(default)]
    params: Map<String, Value>,
}

/// The most references one availability request may name.
const MAX_REFS: usize = 1024;

/// The availability of command references (ruling O-10): enabled, check mark, dynamic label and the parameters as run,
/// from the kernel, the one source the native menu, toolbars, the tool rail and the key dispatch share.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed or oversized request, or `command.timeout`.
#[tauri::command]
pub async fn availability(app: AppHandle, json: String) -> Result<Response, String> {
    let req: AvailabilityRequest = parse(&json)?;
    if req.refs.len() > MAX_REFS {
        return Err(error_json(&tt_engine::ErrorInfo {
            code: "arg.invalid".into(),
            message: format!("at most {MAX_REFS} references per request"),
            details: json!({ "pointer": "/refs", "max": MAX_REFS }),
        }));
    }
    let refs = req.refs.into_iter().map(|r| (r.command_id, r.params)).collect();
    let r = tauri::async_runtime::spawn_blocking(move || app.state::<Host>().exec().availability(refs))
        .await
        .map_err(|e| internal(e.to_string()))?;
    match r {
        Ok(list) => respond(&list),
        Err(e) => Err(error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details })),
    }
}

/// `pick_path` request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PickRequest {
    kind: String,
    title: String,
    #[serde(default)]
    filters: Vec<PickFilter>,
    #[serde(default)]
    default_path: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PickFilter {
    name: String,
    extensions: Vec<String>,
}

/// Shows a native Open, Save As or folder picker (01 §3.2, §3.6) and answers `{path}` (`null` when cancelled). The
/// picker runs off the main thread. It is owned by the window that asked (modal to it), and that window takes the
/// keyboard focus back when it closes: the question that follows a choice (keymap Import's Merge / Replace / Cancel,
/// C43B-R2-08) then answers the keyboard at once (found by the D-39 table: Enter reached no page after the picker).
///
/// # Errors
/// The JSON text of an `arg.invalid` error for a malformed request.
#[tauri::command]
pub async fn pick_path(app: AppHandle, window: tauri::WebviewWindow, json: String) -> Result<Response, String> {
    use tauri_plugin_dialog::DialogExt;
    let req: PickRequest = parse(&json)?;
    let owner = window.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        let mut d = app.dialog().file().set_title(&req.title).set_parent(&owner);
        for f in &req.filters {
            let exts: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
            d = d.add_filter(&f.name, &exts);
        }
        if let Some(p) = &req.default_path {
            d = d.set_directory(p);
        }
        let picked = match req.kind.as_str() {
            "save" => d.blocking_save_file(),
            "folder" => d.blocking_pick_folder(),
            _ => d.blocking_pick_file(),
        };
        picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    let _ = window.set_focus();
    respond(&json!({ "path": path }))
}

/// What the front end does at start (01 §1.1 rules 7-8): the documents the OS or the command line asked for before the
/// window existed (taken once), and the start-up behaviour preference.
///
/// # Errors
/// The JSON text of an `internal` error if serialisation fails.
#[tauri::command]
pub fn startup(host: State<'_, Host>) -> Result<Response, String> {
    let open: Vec<String> = host.take_pending_open().iter().map(|p| p.to_string_lossy().into_owned()).collect();
    // The canvas's launch options (M4 C4.2b measurements): metrics published, a forced back end.
    let canvas = json!({
        "metrics": host.options.canvas_metrics,
        "backend": host.options.canvas_backend,
        "effectBytes": host.options.canvas_effect_bytes,
    });
    respond(&json!({ "open": open, "canvas": canvas }))
}

/// Restarts a stuck engine at the user's request (reviews/M4-design-engine-restart.md): a new executor over the same
/// user folders, a new event pump, the HTTP server restarted; the front end resyncs and offers the autosave as
/// recoverable work. Never called automatically.
///
/// # Errors
/// The JSON text of the new executor's start error.
#[tauri::command]
pub async fn restart_engine(app: AppHandle) -> Result<Response, String> {
    let app2 = app.clone();
    let (generation, restarted) = tauri::async_runtime::spawn_blocking(move || app2.state::<Host>().restart())
        .await
        .map_err(|e| internal(e.to_string()))?
        .map_err(|e| error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details }))?;
    // Only the call that restarted starts the new generation's event pump (a waiting second call does not).
    if restarted {
        crate::shell::start_event_pump(&app);
    }
    crate::menu::refresh(&app);
    respond(&json!({ "generation": generation }))
}

/// `canvas_scene` request (design note 1 §9).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CanvasSceneRequest {
    view_id: String,
    /// The parts the window holds, by stamp (form 1.4, docs/canvas-format.md §13.1).
    #[serde(default)]
    known: Option<Value>,
}

/// The composition of a Drawing view for the interactive canvas (M4 C4.2b; design note 1 §9): `{generation, scene}`,
/// the drawings shown with their revisions, the background, the grid and the solid colour values. A read; it runs off
/// the main thread.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request, or of the kernel's refusal (`view.notFound`, `no.project`).
#[tauri::command]
pub async fn canvas_scene(app: AppHandle, json: String) -> Result<Response, String> {
    let received = tt_executor::epoch_us();
    let req: CanvasSceneRequest = parse(&json)?;
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let pool = tt_executor::epoch_us();
        let host = app.state::<Host>();
        let generation = host.generation();
        // `--canvas-metrics` (M6 C6.1c step (b), design note 4 §8.4): the answer carries its trip's times on this side,
        // epoch microseconds: the command received, the blocking pool's start, the engine's queue, take and build, the
        // conversion to a JSON value, and (below) the send.
        let answer = if host.options.canvas_metrics {
            host.exec().canvas_scene_timed(&req.view_id).map(|(scene, [queued, started, built], seq)| {
                let mut v = window_value(generation, scene, seq, req.known.as_ref());
                v["trip"] = json!({ "received": received, "pool": pool, "queued": queued, "started": started,
                                    "built": built, "valued": tt_executor::epoch_us() });
                v
            })
        } else {
            // Form 1.4 (docs/canvas-format.md §13): only the parts that changed since the ones the window holds.
            window_scene(&host, &req.view_id, req.known.as_ref())
        };
        // Ruling D-50: a dev-only delay of the answer's delivery (the scene is built now, at the current revision).
        if let Some(d) = crate::delay_hooks::scene_delay() {
            std::thread::sleep(d);
        }
        answer
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    let mut answer = answer.map_err(|e| error_json(&engine_error(&e)))?;
    let timed = answer.get("trip").is_some();
    if let Some(trip) = answer.get_mut("trip") {
        // The text encoding happens after the send's stamp: the previous answer's encoding time travels with this one.
        trip["wire"] = json!(LAST_WIRE_US.load(std::sync::atomic::Ordering::Relaxed));
        trip["sent"] = json!(tt_executor::epoch_us());
    }
    let start = std::time::Instant::now();
    let out = respond(&answer);
    if timed {
        let us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
        LAST_WIRE_US.store(us, std::sync::atomic::Ordering::Relaxed);
    }
    out
}

/// The last timed scene answer's text encoding, microseconds (M6 C6.1c step (b), `--canvas-metrics`).
static LAST_WIRE_US: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `canvas_load` request (design note 1 §9).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CanvasLoadRequest {
    drawing_id: String,
    bucket: i16,
    /// The outline-only form (02 §10.2); absent: false.
    #[serde(default)]
    outline: bool,
    /// Approximate pencil strokes (`display.fastPencilRendering`); absent: false.
    #[serde(default)]
    fast_pencil: bool,
    /// Which objects (M4 C4.3b, preview note §3): `all` (absent), `selection` or `rest`.
    #[serde(default)]
    part: Option<String>,
    /// A skin element's deformed outline (`docs/canvas-format.md` §19.7; ruling F-126): the element, with `pose` and
    /// `outline: true`.
    #[serde(default)]
    element_id: Option<String>,
    /// The deformed outline's key (§19.7), with `elementId`.
    #[serde(default)]
    pose: Option<String>,
    /// The Camera view the skin is drawn in, with `elementId`; absent: the main one.
    #[serde(default)]
    view_id: Option<String>,
}

/// One drawing's TTRD payload for the interactive canvas (M4 C4.2b; design note 1 §2, §8, §9), binary, at the
/// drawing's current revision and the engine's generation. The walk, tessellation and encoding run off the main thread
/// and off the document thread.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request, or of the kernel's refusal (`ref.notFound`, ...).
#[tauri::command]
pub async fn canvas_load(app: AppHandle, json: String) -> Result<Response, String> {
    let req: CanvasLoadRequest = parse(&json)?;
    // Which objects (M4 C4.3b, preview note §3).
    let part = match req.part.as_deref() {
        None | Some("all") => tt_executor::canvas::Part::All,
        Some("selection") => tt_executor::canvas::Part::Selection,
        Some("rest") => tt_executor::canvas::Part::Rest,
        Some(other) => {
            return Err(error_json(&tt_engine::ErrorInfo {
                code: "arg.invalid".into(),
                message: format!("unknown part `{other}` (all, selection, rest)"),
                details: json!({ "pointer": "/part" }),
            }));
        }
    };
    // A skin's deformed outline (§19.7): the element with its pose, in the outline form only.
    let skin = match (req.element_id.clone(), req.pose.clone()) {
        (None, None) => None,
        (Some(element), Some(pose)) if req.outline => Some((element, pose)),
        _ => {
            return Err(error_json(&tt_engine::ErrorInfo {
                code: "arg.invalid".into(),
                message: "a skin's outline takes `elementId` and `pose` together, with `outline: true`".into(),
                details: json!({ "pointer": if req.element_id.is_some() { "/pose" } else { "/elementId" } }),
            }));
        }
    };
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        let generation = host.generation();
        let bucket = req.bucket.clamp(-8, 8);
        if let Some((element, pose)) = skin {
            let view = req.view_id.as_deref().unwrap_or("cameraView");
            return host.exec().canvas_skin_outline(view, &element, &pose, bucket, generation);
        }
        let opts = tt_executor::canvas::PayloadOptions { outline: req.outline, fast_pencil: req.fast_pencil, part };
        host.exec().canvas_drawing(Some(&req.drawing_id), generation, bucket, opts).map(|p| p.bytes)
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    answer.map(Response::new).map_err(|e| error_json(&engine_error(&e)))
}

/// Answers a request for binary data from a blocking task, the reading of the request included, so that every one ends
/// in an answer or an error: work that panics fails its task, and the failure is the `internal` error (ruling G-41 item
/// 2). What the work asks of the engine has its own bound and its own refusals (`command.timeout`, a stopped engine).
async fn answered(work: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static) -> Result<Response, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| internal(e.to_string()))?.map(Response::new)
}

/// `canvas_image` request (`docs/canvas-format.md` §23).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CanvasImageRequest {
    /// The image entry id, as a texture mesh names it (§4.5).
    image: String,
    /// The longest side the canvas takes, in pixels.
    max_side: u32,
}

/// A texture image's premultiplied pixels for the interactive canvas (M7 ruling G-28 item 3), binary (TTIM, §23), read
/// and decoded off the main thread and off the document thread.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request, or of the kernel's refusal (`ref.notFound`, ...).
#[tauri::command]
pub async fn canvas_image(app: AppHandle, json: String) -> Result<Response, String> {
    answered(move || {
        let req: CanvasImageRequest = parse(&json)?;
        let exec = app.state::<Host>().exec();
        exec.canvas_image(&req.image, req.max_side).map_err(|e| error_json(&engine_error(&e)))
    })
    .await
}

/// `canvas_skin` request (`docs/canvas-format.md` §19.4; design note 13 §1.2).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CanvasSkinRequest {
    element_id: String,
    stamp: String,
    /// The Camera view the skin is drawn in; absent: the main one.
    #[serde(default)]
    view_id: Option<String>,
}

/// One skin element's TTSK payload (§18) for the Camera view, binary, when its key's stamp is still `stamp` (§19.4).
/// The engine generation in the header (offset 16) is this host's: a payload built by a job the scene answer started
/// carries 0, so it is written here, as the window compares it with the scene answer's.
///
/// # Errors
/// The JSON text of the kernel's refusal: `canvas.stale`, `canvas.pending` (with the job's id), `ref.notFound`.
#[tauri::command]
pub async fn canvas_skin(app: AppHandle, json: String) -> Result<Response, String> {
    let req: CanvasSkinRequest = parse(&json)?;
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        let generation = host.generation();
        let view = req.view_id.as_deref().unwrap_or("cameraView");
        host.exec().canvas_skin(view, &req.element_id, &req.stamp, generation).map(|mut bytes| {
            if let Some(field) = bytes.get_mut(16..24) {
                field.copy_from_slice(&generation.to_le_bytes());
            }
            bytes
        })
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    answer.map(Response::new).map_err(|e| error_json(&engine_error(&e)))
}

/// The final renderer's picture of a Camera view (TTPX, `docs/canvas-format.md` §24.6; M7 design note 5 §7.4), for a
/// canvas that cannot draw the scene's effects itself: `{viewId, width, height, scale}`, the canvas in device pixels. A
/// newer request of the view ends an older one.
///
/// # Errors
/// The JSON text of `arg.invalid`, `view.notFound`, `canvas.stale`, the renderer's `limit.exceeded`, `command.timeout`.
#[tauri::command]
pub async fn canvas_picture(app: AppHandle, json: String) -> Result<Response, String> {
    let req: tt_executor::PictureRequest = parse(&json)?;
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        let generation = host.generation();
        host.exec().canvas_picture(req).map(|p| p.to_bytes(generation))
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    answer.map(Response::new).map_err(|e| error_json(&engine_error(&e)))
}

/// The effect preview's kept picture of a frame of the current scene (TTPX with flags, `docs/canvas-format.md` §25.9; M7
/// design note 7 §8): `{frame, size}`. Nothing is rendered for it.
///
/// # Errors
/// The JSON text of `arg.invalid`, `project.none`, `fx.previewSizeUnavailable`, `command.timeout`.
#[tauri::command]
pub async fn preview_picture(app: AppHandle, json: String) -> Result<Response, String> {
    let req: tt_executor::KeptRequest = parse(&json)?;
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        let generation = host.generation();
        host.exec().preview_picture(req).map(|p| p.to_bytes(generation))
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    answer.map(Response::new).map_err(|e| error_json(&engine_error(&e)))
}

/// The places of the particles a Camera view shows (TTPP, `docs/canvas-format.md` §25.2; M7 design note 7 §3):
/// `{viewId, stamps, opening, generation}`, the stamps of one scene answer's particle draws with that answer's `opening`
/// and `generation`. A newer request of the view ends an older one.
///
/// # Errors
/// The JSON text of `arg.invalid`, `canvas.stale` (another engine or project, or the view shows others by now),
/// `limit.exceeded`, `command.timeout`.
#[tauri::command]
pub async fn canvas_particles(app: AppHandle, json: String) -> Result<Response, String> {
    of_engine(app, &json, |host, request, generation| {
        host.exec().canvas_particles(request).map(|p| p.to_bytes(generation))
    })
    .await
}

/// Answers a request that names the `generation` of the engine its view's scene came from.
async fn of_engine<R: serde::de::DeserializeOwned>(
    app: AppHandle,
    json: &str,
    answer: impl FnOnce(&Host, R, u64) -> Result<Vec<u8>, tt_executor::CommandError> + Send + 'static,
) -> Result<Response, String> {
    let mut request: Value = parse(json)?;
    answered(move || {
        let generation = generation_of(&mut request)?;
        let request = serde_json::from_value(request).map_err(|e| arg_invalid("", &e.to_string()))?;
        let host = app.state::<Host>();
        if generation != host.generation() {
            return Err(error_json(&tt_engine::ErrorInfo {
                code: "canvas.stale".into(),
                message: "the engine was started again since this view's scene was made".into(),
                details: json!({}),
            }));
        }
        answer(&host, request, generation).map_err(|e| error_json(&engine_error(&e)))
    })
    .await
}

/// The pictures of a particle block's sprites (TTSP, `docs/canvas-format.md` §25.6; M7 design note 7 §4.2): `{viewId,
/// sprites, step, mostBytes, opening, generation}`, the artwork of one of a scene answer's particle draws with that
/// answer's `opening` and `generation`. A newer request of the view for the artwork ends an older one.
///
/// # Errors
/// The JSON text of `arg.invalid`, `canvas.stale` (another engine or project, or the view shows others by now),
/// `limit.exceeded`, `command.timeout`.
#[tauri::command]
pub async fn canvas_sprites(app: AppHandle, json: String) -> Result<Response, String> {
    of_engine(app, &json, |host, request, generation| {
        host.exec().canvas_sprites(request).map(|s| s.to_bytes(generation))
    })
    .await
}

/// A gesture the user made in a Drawing view window (M4 C4.2b; design note 2 §6): the `pointer` request's events,
/// run by the same gesture driver as the headless `pointer` tool, with the user's origin, so the window path and the
/// headless path produce the same command (G2, ruling D-4). Answers the `pointer` envelope. The request names the
/// engine generation the window made it on; a gesture of a replaced engine is refused with the SI-120 refusal and
/// nothing runs (D-7b).
///
/// # Errors
/// The JSON text of `arg.invalid` for a request that is not JSON or lacks its generation; every other refusal is the
/// envelope's.
#[tauri::command]
pub async fn gesture_commit(app: AppHandle, json: String) -> Result<Response, String> {
    let mut request: Value = parse(&json)?;
    // An agent's gesture the window played (design note 2 §6) carries its request id: it runs with the agent's origin
    // and answers the waiting agent call too.
    let agent = agent_request_of(&mut request)?;
    let generation = generation_of(&mut request)?;
    // A scene view's gesture whose press the window recorded (`scene_gesture`, design note 2 §7; M6 C6.1b): its grab.
    let grab = grab_of(&mut request)?;
    // Ruling F-75 (design note 4 §8.5): the open views whose scenes come back with the commit (not part of the
    // `pointer` request: taken off before it runs).
    let asks = scene_asks_of(&mut request)?;
    let events = request.get("events").and_then(Value::as_array).map_or(0, Vec::len);
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        match (agent, host.attached()) {
            // An agent's gesture goes by the notice and the scene trip (F-75 item 2).
            (Some(id), Some(io)) => serde_json::to_value(for_window(io.finish(id, generation, request), events))
                .map_err(|e| internal(e.to_string())),
            _ if generation != host.generation() => {
                serde_json::to_value(for_window(stale_gesture(generation, host.generation()), events))
                    .map_err(|e| internal(e.to_string()))
            }
            // The user's own gesture, played by this window: never routed, and its answer needs no hover hit test.
            _ => {
                let env = match grab {
                    Some(g) => host.exec().pointer_in_window_grab(tt_executor::Origin::User, request, Some(g)),
                    None => host.exec().pointer_in_window(tt_executor::Origin::User, request),
                };
                // Ruling D-50: a dev-only delay of the answer's delivery (the commit is made now).
                if let Some(d) = crate::delay_hooks::commit_delay() {
                    std::thread::sleep(d);
                }
                with_scenes(&host, for_window(env, events), asks)
            }
        }
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    respond(&answer?)
}

/// `text_input` (M4 C4.4b, design note 5 §4): one input of the Text tool's editor into the kernel's input path, with the
/// user's origin: `{generation, kind: "text" | "key" | "paste" | "cut", text?, keys?}`. Another generation's input is
/// refused and nothing runs (D-7b). The answer is the input path's envelope (`ExecutorHandle::text_input`).
///
/// # Errors
/// The JSON text of `arg.invalid` for a request that is not JSON, lacks its generation or names no input.
#[tauri::command]
pub async fn text_input(app: AppHandle, json: String) -> Result<Response, String> {
    let mut request: Value = parse(&json)?;
    let generation = generation_of(&mut request)?;
    let text = request.get("text").and_then(Value::as_str).map(str::to_owned);
    let input = match request.get("kind").and_then(Value::as_str) {
        Some("text") => {
            tt_executor::text_edit::Input::Text(text.ok_or_else(|| arg_invalid("/text", "the typed text"))?)
        }
        Some("paste") => {
            tt_executor::text_edit::Input::Paste(text.ok_or_else(|| arg_invalid("/text", "the pasted text"))?)
        }
        Some("cut") => tt_executor::text_edit::Input::Cut,
        Some("key") => {
            let keys = request.get("keys").and_then(Value::as_str).ok_or_else(|| arg_invalid("/keys", "a key"))?;
            let canonical =
                tt_executor::ExecutorHandle::canonical_keys(keys).map_err(|e| arg_invalid("/keys", &e.message))?;
            tt_executor::text_edit::Input::Key(canonical)
        }
        _ => return Err(arg_invalid("/kind", "text, key, paste or cut")),
    };
    let env = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        if generation != host.generation() {
            return stale_gesture(generation, host.generation());
        }
        host.exec().text_input(tt_executor::Origin::User, input)
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    respond(&env)
}

/// A Timeline press, release or abort (M5 C5.1b; `reviews/M5-design-timeline-view.md` §3) through the kernel's
/// timing-gesture interpreter, with the user's origin, on the generation the window follows: a request of a replaced
/// engine is refused and nothing runs (D-7b). The answer is the interpreter's value (`ExecutorHandle::timing_gesture`).
///
/// # Errors
/// The JSON text of `arg.invalid` for a request that is not JSON or lacks its generation, of the interpreter's refusal
/// (`project.none`, `timeline.targetChanged` for an unknown grab), or of a stale generation.
#[tauri::command]
pub async fn timing_gesture(app: AppHandle, json: String) -> Result<Response, String> {
    let mut request: Value = parse(&json)?;
    let generation = generation_of(&mut request)?;
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        if generation != host.generation() {
            return Err(tt_executor::CommandError::with_details(
                "command.timeout",
                "the engine was restarted while this gesture was made; nothing of it was committed",
                json!({ "reason": "engineRestarted", "generation": generation, "currentGeneration": host.generation() }),
            ));
        }
        host.exec().timing_gesture(tt_executor::Origin::User, request)
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    match answer {
        Ok(v) => respond(&v),
        Err(e) => Err(error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details })),
    }
}

/// `thumbnails_read` request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ThumbnailsReadRequest {
    items: Vec<tt_executor::thumbnails::ThumbnailRequest>,
}

/// The window's thumbnails (04 §12.3; M5 ruling E-56): a host read, not a command. The answer is what the cache holds
/// for the drawings' current revisions, the rest queued off the document thread and announced by the host-only notice
/// `shell.thumbnailsReady` (`ExecutorHandle::thumbnails_read`). Each read replaces the queue: the window asks for what it
/// shows.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request, of `command.disabled` with no project, or of
/// `command.timeout`.
#[tauri::command]
pub async fn thumbnails_read(app: AppHandle, json: String) -> Result<Response, String> {
    let req: ThumbnailsReadRequest = parse(&json)?;
    let answer = tauri::async_runtime::spawn_blocking(move || app.state::<Host>().exec().thumbnails_read(req.items))
        .await
        .map_err(|e| internal(e.to_string()))?;
    match answer {
        Ok(v) => respond(&v),
        Err(e) => Err(error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details })),
    }
}

/// The Exposure Sheet's view state (M5 C5.2b): the display options, the panels and the column widths, as
/// `shell.xsheetView` carries them on a change (`ExecutorHandle::xsheet_view`). A host read the panel makes when it
/// mounts, not a command.
///
/// # Errors
/// The JSON text of `command.timeout`.
#[tauri::command]
pub async fn xsheet_view_read(app: AppHandle) -> Result<Response, String> {
    let answer = tauri::async_runtime::spawn_blocking(move || app.state::<Host>().exec().xsheet_view())
        .await
        .map_err(|e| internal(e.to_string()))?;
    match answer {
        Ok(v) => respond(&v),
        Err(e) => Err(error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details })),
    }
}

/// The window keeps a record of a gesture of more than this many events by count, its commands by id (SI-141 item 9);
/// the canvas's `RECORD_EVENTS`.
const RECORD_EVENTS: usize = 4096;

/// The answer the window gets for a gesture of `events` events: the envelope as it is, except that a gesture over
/// [`RECORD_EVENTS`] answers its commands without their parameters, which repeat every sample and which the window
/// does not keep (C42B-R1-04: parsing them cost the window about 20 ms per 10,000 samples). An agent's routed call is
/// answered with the whole envelope by [`crate::attached::WindowIo::finish`].
/// Takes F-75's `scenes` ask off a gesture request (`[{viewId, known?}]`), when present.
fn scene_asks_of(request: &mut Value) -> Result<Option<Vec<SceneAsk>>, String> {
    let Some(v) = request.as_object_mut().and_then(|o| o.remove("scenes")) else { return Ok(None) };
    serde_json::from_value(v).map(Some).map_err(|e| {
        error_json(&tt_engine::ErrorInfo {
            code: "arg.invalid".into(),
            message: format!("`scenes`: {e}"),
            details: json!({ "pointer": "/scenes" }),
        })
    })
}

fn for_window(mut env: tt_executor::Envelope, events: usize) -> tt_executor::Envelope {
    if events > RECORD_EVENTS
        && let Some(commands) = env.result.as_mut().and_then(|r| r.get_mut("commands")).and_then(Value::as_array_mut)
    {
        for c in commands.iter_mut().filter_map(Value::as_object_mut) {
            c.remove("params");
        }
    }
    env
}

fn engine_error(e: &tt_executor::CommandError) -> tt_engine::ErrorInfo {
    tt_engine::ErrorInfo { code: e.code.clone(), message: e.message.clone(), details: (*e.details).clone() }
}

/// `gesture_abort` request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GestureAbortRequest {
    agent_request: u64,
}

/// A press or an abort in a scene view (design note 2 §7; M6 C6.1b), with the user's origin, on the generation the
/// window follows: `{generation, phase: "press", view, x, y, modifiers}` records what the press grabs and answers
/// `{grabId, tool, grab}` (`ExecutorHandle::scene_press`); `{generation, phase: "abort", grabId}` drops it (Escape, a
/// lost capture). The release is `gesture_commit` with the grab id. A request of a replaced engine is refused and
/// nothing runs (D-7b).
///
/// # Errors
/// The JSON text of `arg.invalid` for a request that is not JSON, lacks its generation or names no phase, of the press's
/// refusals, or of a stale generation.
#[tauri::command]
pub async fn scene_gesture(app: AppHandle, json: String) -> Result<Response, String> {
    let mut request: Value = parse(&json)?;
    let generation = generation_of(&mut request)?;
    let phase = request.get("phase").and_then(Value::as_str).map(str::to_owned);
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        if generation != host.generation() {
            return Err(tt_executor::CommandError::with_details(
                "command.timeout",
                "the engine was restarted while this gesture was made; nothing of it was committed",
                json!({ "reason": "engineRestarted", "generation": generation, "currentGeneration": host.generation() }),
            ));
        }
        match phase.as_deref() {
            Some("press") => host.exec().scene_press(request),
            Some("abort") => {
                let grab = request.get("grabId").and_then(Value::as_u64).ok_or_else(|| {
                    tt_executor::CommandError::with_details(
                        "arg.invalid",
                        "`grabId` is required",
                        json!({ "pointer": "/grabId" }),
                    )
                })?;
                // A lost capture asks the release's comparison (ruling F-45 item 1); Escape only drops the grab.
                if request.get("check").and_then(Value::as_bool) == Some(true) {
                    host.exec().scene_abort_checked(grab).map(|()| json!({}))
                } else {
                    host.exec().scene_abort(grab).map(|()| json!({}))
                }
            }
            _ => Err(tt_executor::CommandError::with_details(
                "arg.invalid",
                "`phase` is press or abort",
                json!({ "pointer": "/phase" }),
            )),
        }
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    match answer {
        Ok(v) => respond(&v),
        Err(e) => Err(error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details })),
    }
}

/// One of the animation window's kernel reads (M6 C6.2b, design note 10 §2), run off the main thread on the generation the
/// window follows: a read of a replaced engine is refused, nothing read (D-7b).
async fn window_read(
    app: AppHandle,
    json: String,
    read: fn(&tt_executor::ExecutorHandle, Value) -> Result<Value, tt_executor::CommandError>,
) -> Result<Response, String> {
    let mut request: Value = parse(&json)?;
    let generation = generation_of(&mut request)?;
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = app.state::<Host>();
        if generation != host.generation() {
            return Err(tt_executor::CommandError::with_details(
                "command.timeout",
                "the engine was restarted; ask again",
                json!({ "reason": "engineRestarted", "generation": generation, "currentGeneration": host.generation() }),
            ));
        }
        read(&host.exec(), request)
    })
    .await
    .map_err(|e| internal(e.to_string()))?;
    match answer {
        Ok(v) => respond(&v),
        Err(e) => Err(error_json(&tt_engine::ErrorInfo { code: e.code, message: e.message, details: *e.details })),
    }
}

/// The function editor's plot (05 §11.2; ruling F-33; design note 6 §5): `function_plot`'s request with the window's
/// generation, answered as the kernel's plot (a dry-run preview with `preview`).
///
/// # Errors
/// The JSON text of `arg.invalid` for a request that is not JSON or lacks its generation, of the read's refusals, or of
/// a stale generation.
#[tauri::command]
pub async fn function_plot(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.function_plot(r)).await
}

/// The Motion tool's drag preview (ruling F-62; design note 6 §2): `{generation, view, grabId, x, y}` answers the path
/// through the dragged point as a release there would draw it. Nothing is committed.
///
/// # Errors
/// The JSON text of `arg.invalid`, `gesture.targetChanged`, the previewed command's refusals, or of a stale generation.
#[tauri::command]
pub async fn scene_path_preview(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.scene_path_preview(r)).await
}

/// The Edit Texture tool's press in a Drawing or Camera view (M7 design note 3 §6; docs/canvas-format.md §20.2):
/// `{generation, view, x, y, modifiers?}` records the manipulated object, its matrix and the handle under the press
/// and answers `{grabId, handle, objectId}`. The release is `gesture_commit` with the grab id; `scene_gesture` with
/// `phase: "abort"` drops it.
///
/// # Errors
/// The JSON text of `arg.invalid`, the press's refusals, or of a stale generation.
#[tauri::command]
pub async fn fill_press(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.fill_press(r)).await
}

/// The Edit Texture tool's drag preview (canvas-format §20.2): `{generation, grabId, x, y, samples?}` answers
/// `{commandId, matrix}`, the command a release at the point would send and the object's matrix after it, from that
/// command's dry run. Nothing is committed.
///
/// # Errors
/// The JSON text of `arg.invalid`, `gesture.targetChanged`, the previewed command's refusals, or of a stale generation.
#[tauri::command]
pub async fn fill_preview(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.fill_preview(r)).await
}

/// A bone tool's drag preview (ruling F-131 item 1; design note 13 §11): `{generation, view, grabId, x, y, modifiers}`
/// answers the bone overlay, the bone furniture, the skins' stamps and the skeletons' matrices as a release there would
/// show them. Nothing is committed.
///
/// # Errors
/// The JSON text of `arg.invalid`, `gesture.targetChanged`, the previewed commands' refusals, or of a stale generation.
#[tauri::command]
pub async fn scene_bone_preview(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.scene_bone_preview(r)).await
}

/// The value a drag on an effect's control holds before its release (M7 C7.2b; design note 5 §2): `{generation, value}`,
/// `value` `{effectId, frame, values}`, `{effectId, frame, transform}`, `{effectId, frame, matrix}` or `null` to drop it.
/// The Camera view's next scene answers show it. `{effectId, frame, press: true}` is the drag's press, whose number the
/// release names ([`RunRequest::effect_press`]). Nothing is committed.
///
/// # Errors
/// The JSON text of `arg.invalid`, `gesture.targetChanged`, the held command's refusals, or of a stale generation.
#[tauri::command]
pub async fn fx_preview(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| match r.get("value") {
        Some(v) => h.fx_preview(v.clone()),
        None => Err(tt_executor::CommandError::with_details(
            "arg.invalid",
            "`value` is required: the value to hold, or null",
            json!({ "pointer": "/value" }),
        )),
    })
    .await
}

/// The motion recording's dots while dragging (ruling F-34; design note 7 §4): the samples so far with the window's
/// generation, answered as the kernel's resampling (one dot per frame that will be keyed).
///
/// # Errors
/// The JSON text of `arg.invalid`, the read's refusals, or of a stale generation.
#[tauri::command]
pub async fn record_dots(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.record_dots(r)).await
}

/// The motion point page's read (design note 10 §2, §4): the selected motion points with their node and values, with
/// the window's generation.
///
/// # Errors
/// The JSON text of `arg.invalid`, the read's refusals, or of a stale generation.
#[tauri::command]
pub async fn motion_points(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.motion_points(r)).await
}

/// The page of a particle effect (M7 C7.3b, design note 7 §6.1): the block at a frame with its values, with the window's
/// generation.
///
/// # Errors
/// The JSON text of `arg.invalid`, the read's refusals, or of a stale generation.
#[tauri::command]
pub async fn effect_page(app: AppHandle, json: String) -> Result<Response, String> {
    window_read(app, json, |h, r| h.effect_page(r)).await
}

/// Event name of the relay that asks for a Properties page.
pub const PROPERTIES_PAGE_EVENT: &str = "properties-page";

/// `properties_page` request.
#[derive(Debug, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PropertiesPage {
    page: SelectionPage,
}

/// The pages a person's own act may ask for (`desktop/src/panels/propertiesPage.ts`).
#[derive(Debug, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum SelectionPage {
    Element,
    MotionPoint,
}

/// A person's act in one window asks for a page of the Properties panel, which may stand in another (a floated palette or
/// view; ruling G-47 item 10): sent on to every window. It stores nothing, the kernel does not see it, and no MCP client
/// can send it.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request.
#[tauri::command]
pub fn properties_page(app: AppHandle, json: String) -> Result<Response, String> {
    use tauri::Emitter;
    let p: PropertiesPage = parse(&json)?;
    app.emit(PROPERTIES_PAGE_EVENT, to_wire_json(&p).map_err(|e| error_json(&e))?)
        .map_err(|e| internal(e.to_string()))?;
    respond(&json!({}))
}

/// Event name of the colour preview relay (M7 design note 3 §2, §4.2).
pub const COLOUR_PREVIEW_EVENT: &str = "colour-preview";

/// The largest relay text: a gradient at spec A's stop bound (100,000 stops) with its ids fits.
const COLOUR_PREVIEW_MAX: usize = 8 << 20;

/// The longest colour or style id a relay names.
const COLOUR_PREVIEW_ID_MAX: usize = 256;

/// `colour_preview` request: the pending value of one colour in one style, or `null` to clear it.
#[derive(Debug, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ColourPreview {
    colour_id: String,
    style_id: String,
    /// Required: the value, an object, or `null` to clear.
    value: Value,
}

/// The relay's checked request and its text as it is sent on, or `arg.invalid`.
fn colour_preview_checked(json: &str) -> Result<(String, ColourPreview), String> {
    let refuse = |message: String, details: Value| {
        error_json(&tt_engine::ErrorInfo { code: "arg.invalid".into(), message, details })
    };
    if json.len() > COLOUR_PREVIEW_MAX {
        return Err(refuse(
            format!("a colour preview is at most {COLOUR_PREVIEW_MAX} bytes"),
            json!({ "pointer": "", "max": COLOUR_PREVIEW_MAX }),
        ));
    }
    let p: ColourPreview = parse(json)?;
    if !(p.value.is_null() || p.value.is_object()) {
        return Err(refuse("`/value` is an object or null".into(), json!({ "pointer": "/value" })));
    }
    for (id, pointer) in [(&p.colour_id, "/colourId"), (&p.style_id, "/styleId")] {
        if id.is_empty() || id.len() > COLOUR_PREVIEW_ID_MAX {
            return Err(refuse(
                format!("`{pointer}` is 1 to {COLOUR_PREVIEW_ID_MAX} bytes"),
                json!({ "pointer": pointer, "max": COLOUR_PREVIEW_ID_MAX }),
            ));
        }
    }
    let text = to_wire_json(&p).map_err(|e| error_json(&e))?;
    Ok((text, p))
}

/// The colour editor's preview relay (M7 design note 3 §2, §4.2; ruling G-5's reduced form): the editor's pending
/// value, sent on to every window as [`COLOUR_PREVIEW_EVENT`], where each canvas draws it in place of the committed
/// value; `value: null` clears it. It stores nothing: the kernel, its reads, renders, export and save see the committed
/// value only (G-5 condition 1), so it is a host relay, as the agent input events are, and not a command.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed or oversized request.
#[tauri::command]
pub fn colour_preview(app: AppHandle, json: String) -> Result<Response, String> {
    use tauri::Emitter;
    let (text, p) = colour_preview_checked(&json)?;
    // The editor window's host share: a preview it leaves when it goes is cleared everywhere.
    crate::colour_editor::relayed(&p.colour_id, &p.style_id, &p.value);
    app.emit(COLOUR_PREVIEW_EVENT, text).map_err(|e| internal(e.to_string()))?;
    respond(&json!({}))
}

/// The colour editor's target as the kernel last told it (`shell.colourEditor`; M7 design note 3 §4.1):
/// `{paletteId, colourId, styleId}`, or `null` when the editor is closed. The editor window reads it once it has
/// subscribed to the engine events, so a re-target between its opening and its subscription is not lost.
///
/// # Errors
/// Never in practice (the answer's serialisation).
#[tauri::command]
pub fn colour_editor_target() -> Result<Response, String> {
    respond(&crate::colour_editor::target())
}

/// The editor window committed or dropped its pending value and relayed `null` after `{open: false}`: the host closes
/// the window, unless the editor was opened again meanwhile (design note 3 §4.2).
///
/// # Errors
/// Never in practice (the answer's serialisation).
#[tauri::command]
pub fn colour_editor_done(app: AppHandle) -> Result<Response, String> {
    crate::colour_editor::done(&app);
    respond(&json!({}))
}

/// The longest swatch name and reason a [`colour_editor_refused`] request carries, in characters.
const REFUSED_TEXT_MAX: usize = 1500;

/// `colour_editor_refused` request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditorRefused {
    name: String,
    part: RefusedPart,
    message: String,
}

/// What of an edit was not kept.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum RefusedPart {
    Edit,
    Name,
    Cancel,
}

/// The main window's line for a refused commit: the swatch's name and the kernel's reason, each cut to
/// [`REFUSED_TEXT_MAX`] characters.
fn refused_line(json: &str) -> Result<String, String> {
    let r: EditorRefused = parse(json)?;
    let cut = |t: &str| t.chars().take(REFUSED_TEXT_MAX).collect::<String>();
    let (name, message) = (cut(&r.name), cut(&r.message));
    Ok(match r.part {
        RefusedPart::Edit => format!("The edit of the colour \"{name}\" was not kept: {message}"),
        RefusedPart::Name => format!("The new name of the colour \"{name}\" was not kept: {message}"),
        RefusedPart::Cancel => format!("The colour \"{name}\" was not put back as it was: {message}"),
    })
}

/// The kernel refused a commit the editor's window made while it closed or moved to another swatch (ruling G-34 item 3):
/// the main window says so, since a message in a window that is closing is not seen.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request.
#[tauri::command]
pub fn colour_editor_refused(app: AppHandle, json: String) -> Result<Response, String> {
    crate::shell::notice(&app, "colour.editRefused", "warning", &refused_line(&json)?);
    respond(&json!({}))
}

/// A user press during an agent gesture the window was playing (P2; SI-135): the agent's call answers `ui.busy` with
/// `reason: "userInput"`; nothing is committed.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request.
#[tauri::command]
pub fn gesture_abort(host: State<'_, Host>, json: String) -> Result<Response, String> {
    let req: GestureAbortRequest = parse(&json)?;
    if let Some(io) = host.attached() {
        io.abort(req.agent_request);
    }
    respond(&json!({}))
}

/// `context_menu_answer` request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ContextMenuAnswerRequest {
    agent_request: u64,
    outcome: String,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    menu_id: Option<String>,
}

/// The window's answer to an agent's Shift+F10 the host routed to it (M5 ruling E-52): what it did, which answers the
/// waiting `key` call.
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request.
#[tauri::command]
pub fn context_menu_answer(host: State<'_, Host>, json: String) -> Result<Response, String> {
    let req: ContextMenuAnswerRequest = parse(&json)?;
    if let Some(io) = host.attached() {
        io.context_menu_answer(req.agent_request, &req.outcome, req.target, req.menu_id);
    }
    respond(&json!({}))
}

/// `canvas_presence` request.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CanvasPresenceRequest {
    view_id: String,
    /// The canvas's rectangle in the window's view pixels; `null` when the canvas went away.
    rect: Option<PresenceRect>,
    #[serde(default)]
    dpr: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PresenceRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// A window's canvas for a view appeared, moved or went away (attached mode's routing and screenshot targets).
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request.
#[tauri::command]
pub fn canvas_presence(host: State<'_, Host>, window: tauri::Window, json: String) -> Result<Response, String> {
    let (view, presence) = presence_of(&json)?;
    if let Some(io) = host.attached() {
        io.set_presence(window.label(), &view, presence);
    }
    respond(&json!({}))
}

/// The agent token for Preferences › Agent access (ruling D-62 item 2): asked for only when the person reveals it or
/// presses Copy, held by the page only while it is shown. Not a registry command (no agent reaches the page's IPC);
/// nothing here logs it.
///
/// D-65 item 2: each answer is a numbered delivery, `{token, delivery}`, counted as possibly on screen until the window
/// acknowledges it hidden (`token_hidden`); while a capture runs nothing is delivered and the answer is
/// `{token: null, delivery: null}`.
///
/// # Errors
/// The JSON text of `internal` when no token can be read or made.
#[tauri::command]
pub fn agent_token(host: State<'_, Host>, window: tauri::Window) -> Result<Response, String> {
    main_only(window.label())?;
    let token = host.agent_token().map_err(internal)?;
    match host.reveals.deliver(window.label()) {
        Some(delivery) => respond(&json!({ "token": token, "delivery": delivery })),
        None => respond(&json!({ "token": null, "delivery": null })),
    }
}

/// The agents' requests running now (ruling D-86 item 2; 01 §12.1 rule 9): `{generation, seq, acting}`, for a window
/// that mounts while an agent acts. The window subscribes to engine events first and keeps any later
/// `shell.agentActing` (a higher `seq`) over this answer.
///
/// # Errors
/// None in practice (the JSON text of an internal error if the answer cannot be written).
#[tauri::command]
pub fn agent_acting(host: State<'_, Host>) -> Result<Response, String> {
    respond(&host.acting_snapshot())
}

/// The window acknowledges delivery `{delivery}` hidden (D-65 item 2): the mask painted over it, or the token never
/// painted (a Copy, or an answer that came after the reveal was ended).
///
/// # Errors
/// The JSON text of `arg.invalid` for a malformed request.
#[tauri::command]
pub fn token_hidden(host: State<'_, Host>, window: tauri::Window, json: String) -> Result<Response, String> {
    main_only(window.label())?;
    let v: Value = parse(&json)?;
    let delivery =
        v.get("delivery").and_then(Value::as_u64).ok_or_else(|| arg_invalid("/delivery", "a delivery number"))?;
    host.reveals.hidden(window.label(), delivery);
    respond(&json!({}))
}

/// D-69 item 1: the agent token's calls are the main window's only (Preferences lives there); any other window's call
/// is refused (`permission.denied`) and changes nothing.
fn main_only(label: &str) -> Result<(), String> {
    if crate::token_reveal::caller_allowed(label) {
        return Ok(());
    }
    Err(error_json(&tt_engine::ErrorInfo {
        code: "permission.denied".into(),
        message: format!("window `{label}` may not call the agent token's host calls"),
        details: json!({ "window": label }),
    }))
}

/// D-69 item 1, D-72 item 1: a page's bootstrap reports that its new document has painted (after its first frame): for
/// a navigation the host saw start and finish, the old document's token deliveries end with its pixels and the window is
/// capturable again; any other report is ignored.
///
/// # Errors
/// None today (the JSON text of `internal` is reserved).
#[tauri::command]
pub fn page_ready(host: State<'_, Host>, window: tauri::Window) -> Result<Response, String> {
    // D-72 item 1: accepted only for a navigation the host saw start and finish, once; `{accepted}` tells the page
    // whether to report again (a report that came before the load finished is ignored).
    let accepted = host.reveals.page_ready(window.label());
    respond(&json!({ "accepted": accepted }))
}

/// D-69 item 1: the main window's page shows the token field (`{present: true}`, from its mount) or no longer does
/// (`{present: false}`, after the page without it has painted). While present, a capture of the main window
/// overpaints it.
///
/// # Errors
/// `permission.denied` from another window; `arg.invalid` for a malformed request.
#[tauri::command]
pub fn token_field(host: State<'_, Host>, window: tauri::Window, json: String) -> Result<Response, String> {
    main_only(window.label())?;
    let v: Value = parse(&json)?;
    let present = v.get("present").and_then(Value::as_bool).ok_or_else(|| arg_invalid("/present", "true or false"))?;
    host.reveals.field_shown(window.label(), present);
    respond(&json!({}))
}

/// D-69 item 1: the main window's answer to a `token-rect` request: `{request, rect: {x, y, width, height} | null}` in
/// its CSS pixels (`null`: no field).
///
/// # Errors
/// `permission.denied` from another window; `arg.invalid` for a malformed request.
#[tauri::command]
pub fn token_rect(host: State<'_, Host>, window: tauri::Window, json: String) -> Result<Response, String> {
    main_only(window.label())?;
    let v: Value = parse(&json)?;
    let request =
        v.get("request").and_then(Value::as_u64).ok_or_else(|| arg_invalid("/request", "a request number"))?;
    let rect = match v.get("rect") {
        None | Some(Value::Null) => None,
        Some(r) => {
            let f = |k: &str| {
                r.get(k).and_then(Value::as_f64).ok_or_else(|| arg_invalid(&format!("/rect/{k}"), "a number"))
            };
            Some([f("x")?, f("y")?, f("width")?, f("height")?])
        }
    };
    host.reveals.answer_rect(window.label(), request, rect);
    respond(&json!({}))
}

/// The SI-120 refusal of a user gesture made on a replaced engine (ruling O-14, D-7b): nothing runs.
fn stale_gesture(made_on: u64, now: u64) -> tt_executor::Envelope {
    tt_executor::Envelope::error(
        tt_executor::CommandError::with_details(
            "command.timeout",
            "the engine was restarted while this gesture was made; nothing of it was committed",
            json!({ "reason": "engineRestarted", "generation": made_on, "currentGeneration": now }),
        ),
        None,
    )
}

/// The `generation` member of a request, removed from it (D-7e): required, the engine generation the window made it on (a
/// non-negative integer); absent, `null` or anything else is refused.
fn generation_of(request: &mut Value) -> Result<u64, String> {
    let what = "the engine generation the request was made on (a non-negative integer)";
    let m = request.as_object_mut().ok_or_else(|| arg_invalid("", "an object"))?;
    m.remove("generation").and_then(|v| v.as_u64()).ok_or_else(|| arg_invalid("/generation", what))
}

/// The `grabId` member of a `gesture_commit` request, removed from it (a host-only member, never in the `pointer`
/// schema; design note 2 §7): absent, a gesture without a recorded press; a grab id; anything else is refused.
fn grab_of(request: &mut Value) -> Result<Option<u64>, String> {
    let Some(m) = request.as_object_mut() else { return Ok(None) };
    match m.remove("grabId") {
        None => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or_else(|| arg_invalid("/grabId", "a grab id (a non-negative integer)")),
    }
}

/// The `agentRequest` member of a `gesture_commit` request, removed from it (D-7e): absent, a user gesture; a request
/// id, an agent gesture the window played; anything else (`null` included) is refused.
fn agent_request_of(request: &mut Value) -> Result<Option<u64>, String> {
    let Some(m) = request.as_object_mut() else { return Ok(None) };
    match m.remove("agentRequest") {
        None => Ok(None),
        Some(v) => {
            v.as_u64().map(Some).ok_or_else(|| arg_invalid("/agentRequest", "a request id (a non-negative integer)"))
        }
    }
}

/// A `canvas_presence` request (D-7e): `viewId` required; `rect` required, an object (the canvas's rectangle) or `null`
/// (the canvas went away); `dpr` absent (1) or a positive number, never `null`.
fn presence_of(json: &str) -> Result<(String, Option<crate::attached::Presence>), String> {
    let v: Value = parse(json)?;
    let o = v.as_object().ok_or_else(|| arg_invalid("", "an object"))?;
    if !o.contains_key("rect") {
        return Err(arg_invalid("/rect", "the canvas's rectangle, or null when it went away"));
    }
    if o.get("dpr").is_some_and(Value::is_null) {
        return Err(arg_invalid("/dpr", "a positive number (absent: 1)"));
    }
    let req: CanvasPresenceRequest = parse(json)?;
    let rect = match req.rect {
        Some(r) if [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 1.0 && r.h >= 1.0 => Some(r),
        Some(_) => return Err(arg_invalid("/rect", "finite numbers with a width and height of at least 1")),
        None => None,
    };
    let dpr = match req.dpr {
        Some(d) if d.is_finite() && d > 0.0 => d,
        Some(_) => return Err(arg_invalid("/dpr", "a positive number")),
        None => 1.0,
    };
    Ok((req.view_id, rect.map(|r| crate::attached::Presence { rect: [r.x, r.y, r.w, r.h], dpr })))
}

fn arg_invalid(pointer: &str, what: &str) -> String {
    error_json(&tt_engine::ErrorInfo {
        code: "arg.invalid".into(),
        message: format!("{pointer}: {what}"),
        details: json!({ "pointer": pointer }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(r: &Result<impl std::fmt::Debug, String>) -> Option<String> {
        r.as_ref()
            .err()
            .and_then(|e| serde_json::from_str::<Value>(e).ok())
            .and_then(|v| v["code"].as_str().map(str::to_owned))
    }

    /// The relay's checked text: the request as it is sent on, or `arg.invalid`.
    fn colour_preview_text(json: &str) -> Result<String, String> {
        colour_preview_checked(json).map(|(text, _)| text)
    }

    /// Ruling G-41 item 2: a request for binary data ends in its bytes, in the refusal, or, when the work behind it
    /// panics, in an error; it never stays unanswered.
    #[test]
    fn a_binary_request_is_answered_whatever_its_work_does() {
        let ask = |work: fn() -> Result<Vec<u8>, String>| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || tx.send(tauri::async_runtime::block_on(answered(work)).map(|_| ())));
            rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap()
        };
        assert_eq!(ask(|| Ok(vec![1, 2, 3])), Ok(()));
        assert_eq!(code(&ask(|| parse::<CanvasImageRequest>("{").map(|_| Vec::new()))).as_deref(), Some("arg.invalid"));
        assert_eq!(code(&ask(|| Err(internal("refused")))).as_deref(), Some("internal"));
        let died = ask(|| std::panic::panic_any("test: the decoder panics"));
        assert_eq!(code(&died).as_deref(), Some("internal"), "{died:?}");
    }

    /// Ruling G-34 item 3: the main window's line names the swatch, what was not kept and the kernel's reason; a long name
    /// or reason is cut, so the notice stays within the front end's bound (4,096 characters).
    #[test]
    fn a_refused_commit_is_told_with_the_swatch_and_the_reason() {
        let line = |part: &str, name: &str, message: &str| {
            refused_line(&json!({ "name": name, "part": part, "message": message }).to_string())
        };
        let told = line("edit", "Skin", "the palette is locked").unwrap();
        assert_eq!(told, "The edit of the colour \"Skin\" was not kept: the palette is locked");
        assert!(line("name", "Skin", "x").unwrap().starts_with("The new name of the colour \"Skin\""));
        assert!(line("cancel", "Skin", "x").unwrap().contains("not put back"));
        let long = "\u{e9}".repeat(REFUSED_TEXT_MAX + 1);
        let told = line("cancel", &long, &long).unwrap();
        assert!(told.chars().count() < 4096 && told.matches('\u{e9}').count() == 2 * REFUSED_TEXT_MAX);
        for bad in [json!({ "name": "S", "part": "all", "message": "x" }), json!({ "name": "S", "part": "edit" })] {
            assert!(refused_line(&bad.to_string()).is_err(), "{bad}");
        }
    }

    /// Ruling G-47 item 10: the two pages a person's act asks for, by the names the window listens for; nothing else.
    #[test]
    fn the_properties_page_relay_takes_the_two_pages() {
        for page in ["element", "motionPoint"] {
            let p: PropertiesPage = parse(&json!({ "page": page }).to_string()).unwrap();
            assert_eq!(serde_json::to_value(&p).unwrap(), json!({ "page": page }));
        }
        for bad in [json!({}), json!({ "page": null }), json!({ "page": "pen" }), json!({ "page": "element", "x": 1 })]
        {
            assert_eq!(code(&parse::<PropertiesPage>(&bad.to_string())).as_deref(), Some("arg.invalid"), "{bad}");
        }
    }

    /// M7 design note 3 §2: the colour preview relay sends a well-formed request on unchanged, and refuses a malformed
    /// or oversized one with `arg.invalid`, at its bounds and one past them.
    #[test]
    fn the_colour_preview_relay_checks_its_request() {
        let solid =
            json!({ "colourId": "c1", "styleId": "s1", "value": { "kind": "solid", "colour": [1, 2, 3, 255] } });
        let sent: Value = serde_json::from_str(&colour_preview_text(&solid.to_string()).unwrap()).unwrap();
        assert_eq!(sent, solid);
        let clear = json!({ "colourId": "c1", "styleId": "s1", "value": null });
        let sent: Value = serde_json::from_str(&colour_preview_text(&clear.to_string()).unwrap()).unwrap();
        assert_eq!(sent, clear);
        let at = "x".repeat(COLOUR_PREVIEW_ID_MAX);
        assert!(colour_preview_text(&json!({ "colourId": at, "styleId": "s", "value": null }).to_string()).is_ok());
        let past = "x".repeat(COLOUR_PREVIEW_ID_MAX + 1);
        for bad in [
            json!({ "colourId": past, "styleId": "s", "value": null }),
            json!({ "colourId": "c", "styleId": "", "value": null }),
            json!({ "colourId": "c", "styleId": "s" }),
            json!({ "colourId": "c", "styleId": "s", "value": 3 }),
            json!({ "colourId": "c", "styleId": "s", "value": null, "x": 1 }),
            json!({ "colourId": 1, "styleId": "s", "value": null }),
        ] {
            assert_eq!(code(&colour_preview_text(&bad.to_string())).as_deref(), Some("arg.invalid"), "{bad}");
        }
        // The text bound: a request of exactly the bound passes, one byte more is refused.
        let head = json!({ "colourId": "c", "styleId": "s", "value": { "pad": "" } }).to_string();
        let fill = COLOUR_PREVIEW_MAX - head.len();
        let at = json!({ "colourId": "c", "styleId": "s", "value": { "pad": "y".repeat(fill) } }).to_string();
        assert_eq!(at.len(), COLOUR_PREVIEW_MAX);
        assert!(colour_preview_text(&at).is_ok());
        let past = json!({ "colourId": "c", "styleId": "s", "value": { "pad": "y".repeat(fill + 1) } }).to_string();
        assert_eq!(code(&colour_preview_text(&past)).as_deref(), Some("arg.invalid"));
    }

    /// D-7e: every field of every new message, in every state (absent, null, a value, an empty value), through the real
    /// parsing: accepted with its meaning, or refused with `arg.invalid`.
    #[test]
    fn every_canvas_message_field_distinguishes_absent_null_and_values() {
        let scene = |j: Value| parse::<CanvasSceneRequest>(&j.to_string()).map(|r| r.view_id);
        assert_eq!(scene(json!({ "viewId": "drawingView" })), Ok("drawingView".into()));
        assert_eq!(
            scene(json!({ "viewId": "" })),
            Ok(String::new()),
            "empty: parsed, refused by the kernel (view.notFound)"
        );
        for bad in [json!({}), json!({ "viewId": null }), json!({ "viewId": 1 }), json!({ "viewId": "v", "x": 1 })] {
            assert_eq!(code(&scene(bad.clone())).as_deref(), Some("arg.invalid"), "{bad}");
        }

        let load = |j: Value| {
            parse::<CanvasLoadRequest>(&j.to_string()).map(|r| (r.drawing_id, r.bucket, r.outline || r.fast_pencil))
        };
        assert_eq!(
            load(json!({ "drawingId": "dr_X", "bucket": 2 })),
            Ok(("dr_X".into(), 2, false)),
            "outline absent: the filled form"
        );
        assert_eq!(load(json!({ "drawingId": "dr_X", "bucket": -1, "outline": true })), Ok(("dr_X".into(), -1, true)));
        assert_eq!(load(json!({ "drawingId": "dr_X", "bucket": 0, "fastPencil": true })), Ok(("dr_X".into(), 0, true)));
        for bad in [
            json!({ "bucket": 0 }),
            json!({ "drawingId": null, "bucket": 0 }),
            json!({ "drawingId": "dr_X" }),
            json!({ "drawingId": "dr_X", "bucket": null }),
            json!({ "drawingId": "dr_X", "bucket": 0, "outline": null }),
            json!({ "drawingId": "dr_X", "bucket": 0, "fastPencil": null }),
        ] {
            assert_eq!(code(&load(bad.clone())).as_deref(), Some("arg.invalid"), "{bad}");
        }

        let abort = |j: Value| parse::<GestureAbortRequest>(&j.to_string()).map(|r| r.agent_request);
        assert_eq!(abort(json!({ "agentRequest": 7 })), Ok(7));
        for bad in
            [json!({}), json!({ "agentRequest": null }), json!({ "agentRequest": -1 }), json!({ "agentRequest": "7" })]
        {
            assert_eq!(code(&abort(bad.clone())).as_deref(), Some("arg.invalid"), "{bad}");
        }

        let agent = |mut j: Value| agent_request_of(&mut j).map(|a| (a, j));
        assert_eq!(
            agent(json!({ "view": "drawingView", "events": [] })).map(|(a, _)| a),
            Ok(None),
            "absent: a user gesture"
        );
        let (a, rest) = agent(json!({ "view": "drawingView", "events": [], "agentRequest": 3 })).unwrap();
        assert_eq!((a, rest.get("agentRequest").is_none()), (Some(3), true), "an agent gesture; the member is removed");
        for bad in [json!({ "agentRequest": null }), json!({ "agentRequest": "3" }), json!({ "agentRequest": 1.5 })] {
            assert_eq!(code(&agent(bad.clone())).as_deref(), Some("arg.invalid"), "{bad}");
        }

        let generation = |mut j: Value| generation_of(&mut j).map(|g| (g, j));
        let (g, rest) = generation(json!({ "view": "drawingView", "events": [], "generation": 4 })).unwrap();
        assert_eq!((g, rest.get("generation").is_none()), (4, true), "the window's generation; the member is removed");
        assert_eq!(generation(json!({ "generation": 0 })).map(|(g, _)| g), Ok(0), "zero: the first engine");
        for bad in [
            json!({ "view": "drawingView", "events": [] }),
            json!({ "generation": null }),
            json!({ "generation": -1 }),
            json!({ "generation": "4" }),
            json!({ "generation": 1.5 }),
            json!([]),
        ] {
            assert_eq!(code(&generation(bad.clone())).as_deref(), Some("arg.invalid"), "{bad}");
        }
        // The window's answer to a gesture over the record's cap carries its commands without their parameters.
        let env = |n: usize| {
            let e = tt_executor::Envelope::ok(
                json!({ "commands": [{ "commandId": "draw.stroke.add", "params": { "points": [] }, "envelope": {} }] }),
                None,
            );
            for_window(e, n).result.unwrap()["commands"][0].clone()
        };
        assert_eq!(env(RECORD_EVENTS)["params"], json!({ "points": [] }), "within the cap: as it is");
        assert!(env(RECORD_EVENTS + 1).get("params").is_none(), "over the cap: no parameters");
        assert_eq!(env(RECORD_EVENTS + 1)["commandId"], "draw.stroke.add");
        let stale = stale_gesture(2, 3);
        let e = stale.error.as_ref().unwrap();
        assert_eq!(
            (e.code.as_str(), e.details["reason"].as_str(), e.details["generation"].as_u64()),
            ("command.timeout", Some("engineRestarted"), Some(2)),
            "SI-120"
        );

        let presence = |j: Value| presence_of(&j.to_string());
        let rect = json!({ "x": 1, "y": 2, "w": 300, "h": 200 });
        let (v, p) = presence(json!({ "viewId": "drawingView", "rect": rect, "dpr": 2 })).unwrap();
        assert_eq!((v.as_str(), p.map(|p| (p.rect, p.dpr))), ("drawingView", Some(([1.0, 2.0, 300.0, 200.0], 2.0))));
        assert_eq!(
            presence(json!({ "viewId": "v", "rect": rect })).unwrap().1.map(|p| p.dpr),
            Some(1.0),
            "dpr absent: 1"
        );
        assert_eq!(
            presence(json!({ "viewId": "v", "rect": null })).unwrap().1,
            None,
            "rect null: the canvas went away"
        );
        for bad in [
            json!({ "viewId": "v" }),
            json!({ "rect": null }),
            json!({ "viewId": "v", "rect": rect, "dpr": null }),
            json!({ "viewId": "v", "rect": rect, "dpr": 0 }),
            json!({ "viewId": "v", "rect": { "x": 0, "y": 0, "w": 0, "h": 5 } }),
            json!({ "viewId": "v", "rect": {} }),
        ] {
            assert_eq!(code(&presence(bad.clone())).as_deref(), Some("arg.invalid"), "{bad}");
        }
    }

    /// Ruling G-47 item 1 (`docs/canvas-format.md` §24.8): the window's answer names the project's opening, 0 included, so
    /// the canvas never orders two projects by their revisions.
    #[test]
    fn every_scene_answer_names_the_projects_opening() {
        let h = tt_executor::ExecutorHandle::spawn(tt_executor::ExecutorConfig::default()).unwrap();
        let openings: Vec<u64> = (0..2)
            .map(|_| {
                let made = h.invoke(tt_executor::Invocation::user(
                    "project.create",
                    json!({ "name": "Walk", "onUnsaved": "discard" }),
                ));
                assert!(made.is_ok(), "{made:?}");
                let (scene, seq) = h.canvas_scene_numbered("cameraView").unwrap();
                let answer = window_value(1, scene, seq, None);
                assert_eq!(answer["scene"]["buildSeq"], json!(seq));
                answer["scene"]["opening"].as_u64().unwrap()
            })
            .collect();
        assert!(openings[0] < openings[1], "{openings:?}");
    }

    /// F-75 (design note 4 §8.5): a call made a step when it succeeded and changed the document; the `scenes` ask is
    /// taken off a gesture request (never passed to the `pointer` driver) and read as `[{viewId, known?}]`.
    #[test]
    fn the_commit_trip_asks_only_for_a_step_and_takes_its_ask_off_the_gesture() {
        let ok = tt_executor::Envelope::ok(json!({}), Some(4));
        assert!(!made_step(&ok), "no change: no step");
        let mut changed = ok.clone();
        changed.changes.push(tt_executor::ChangeRecord {
            id: "el_1".into(),
            ty: "element".into(),
            op: "modified".into(),
            rev: 4,
            parent_id: None,
            index: None,
            patch: None,
        });
        assert!(made_step(&changed), "a change: a step");
        let mut truncated = ok;
        truncated.changes_truncated = true;
        assert!(made_step(&truncated), "changes capped: a step");
        let refused = tt_executor::Envelope::error(
            tt_executor::CommandError::with_details("edit.nothingToUndo", "nothing to undo", json!({})),
            Some(4),
        );
        assert!(!made_step(&refused), "a refusal: no step");

        let mut request = json!({ "view": "topView", "events": [], "scenes": [
            { "viewId": "topView", "known": { "paths": {} } }, { "viewId": "cameraView" } ] });
        let asks = scene_asks_of(&mut request).unwrap().unwrap();
        assert_eq!(asks.iter().map(|a| a.view_id.as_str()).collect::<Vec<_>>(), ["topView", "cameraView"]);
        assert!(asks[0].known.is_some() && asks[1].known.is_none());
        assert!(request.get("scenes").is_none(), "taken off the pointer request");
        assert!(scene_asks_of(&mut json!({ "view": "v" })).unwrap().is_none(), "no ask");
        let bad = scene_asks_of(&mut json!({ "scenes": [{ "view": "v" }] }));
        assert_eq!(code(&bad).as_deref(), Some("arg.invalid"));
    }
}

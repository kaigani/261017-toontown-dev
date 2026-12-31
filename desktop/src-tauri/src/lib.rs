//! # tt-desktop — Toontown desktop host (Tauri 2)
//!
//! Hosts the engine in-process (attached run mode, 11 §3), builds the native menu bar from the UI-bindings
//! manifest, and exposes a small set of typed commands to the web front end (React + dockview in `desktop/src`).
//!
//! The host holds no document state of its own (M4 C4.1, ADR-0021): every GUI action reaches the executor through
//! `run_command` as a registered command, exactly as an agent's call does (11 P2); engine events are forwarded to the
//! webviews; native-window changes are applied from the executor's `shell.*` notices; attached mode serves MCP over
//! Streamable HTTP (ADR-0022).
//!
//! **M0 diagnostics** (`--ipc-bench`, `--spike …` and their commands) exist only in builds with the Cargo feature
//! `m0-diagnostics` (C0.4). The default build registers the product commands alone; [`COMMANDS`] lists them.

pub mod attached;
pub mod audio;
pub mod bindings;
pub mod capture;
pub mod colour_editor;
pub mod degrade_hook;
pub mod delay_hooks;
pub mod diagnostics;
pub mod floats;
pub mod host;
pub mod instance;
pub mod ipc;
pub mod menu;
pub mod menu_hint;
pub mod menu_model;
pub mod shell;
pub mod token_reveal;
pub mod watchdog;
// Spike code is compiled into a build only with the feature; unit tests always compile it so its tests keep running.
#[cfg(feature = "m0-diagnostics")]
pub mod layout_check;
#[cfg(any(test, feature = "m0-diagnostics"))]
pub mod spikes;
#[cfg(feature = "m0-diagnostics")]
pub mod timing_check;

use std::sync::Arc;

use tt_engine::{Engine, EngineConfig, EngineError, RunMode};

/// Tells the kernel the computer's memory (06 §6.9: the recommended texture cache follows it). Where the system does not
/// say, the kernel keeps its fixed default.
fn tell_memory() {
    let what = sysinfo::RefreshKind::nothing().with_memory(sysinfo::MemoryRefreshKind::nothing().with_ram());
    if let Ok(system) = sysinfo::System::new_with_specifics(what) {
        tt_executor::set_machine_memory_mb(system.total_memory() >> 20);
    }
}

/// Declares the command registry from one list: [`COMMANDS`] (the paths, for the gating tests) and the Tauri invoke
/// handler are generated from the same tokens, so they cannot disagree.
macro_rules! command_registry {
    ($($($segment:ident)::+),+ $(,)?) => {
        /// Every command this build registers with Tauri, as its Rust path (the command name is the last segment).
        pub const COMMANDS: &[&str] = &[$(stringify!($($segment)::+)),+];

        fn invoke_handler() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
            // The release gating scan (scripts/check-diagnostics-gating.py) reads the registered names from the
            // executable. The handler's own name match is not enough: an optimised build may compare a name as
            // integers, so no copy of it is left (`colour_editor_target`, M7 C7.1b). The list itself is kept.
            std::hint::black_box(COMMANDS);
            tauri::generate_handler![$($($segment)::+),+]
        }
    };
}

#[cfg(not(feature = "m0-diagnostics"))]
command_registry![
    ipc::ping,
    ipc::app_info,
    ipc::run_command,
    ipc::cancel_request,
    ipc::request_progress,
    ipc::report_shell,
    ipc::dispatch_key,
    ipc::availability,
    ipc::pick_path,
    ipc::startup,
    ipc::restart_engine,
    ipc::canvas_scene,
    ipc::canvas_load,
    ipc::canvas_image,
    ipc::canvas_skin,
    ipc::canvas_picture,
    ipc::preview_picture,
    ipc::canvas_particles,
    ipc::canvas_sprites,
    ipc::gesture_commit,
    ipc::gesture_abort,
    ipc::context_menu_answer,
    ipc::thumbnails_read,
    ipc::xsheet_view_read,
    ipc::canvas_presence,
    ipc::agent_token,
    ipc::token_hidden,
    ipc::page_ready,
    ipc::token_field,
    ipc::token_rect,
    ipc::text_input,
    ipc::timing_gesture,
    ipc::scene_gesture,
    ipc::agent_acting,
    ipc::function_plot,
    ipc::scene_path_preview,
    ipc::scene_bone_preview,
    ipc::fx_preview,
    ipc::record_dots,
    ipc::motion_points,
    ipc::effect_page,
    ipc::colour_preview,
    ipc::properties_page,
    ipc::colour_editor_target,
    ipc::colour_editor_done,
    ipc::colour_editor_refused,
    ipc::fill_press,
    ipc::fill_preview,
];

#[cfg(feature = "m0-diagnostics")]
command_registry![
    ipc::ping,
    ipc::app_info,
    ipc::run_command,
    ipc::cancel_request,
    ipc::request_progress,
    ipc::report_shell,
    ipc::dispatch_key,
    ipc::availability,
    ipc::pick_path,
    ipc::startup,
    ipc::restart_engine,
    ipc::canvas_scene,
    ipc::canvas_load,
    ipc::canvas_image,
    ipc::canvas_skin,
    ipc::canvas_picture,
    ipc::preview_picture,
    ipc::canvas_particles,
    ipc::canvas_sprites,
    ipc::gesture_commit,
    ipc::gesture_abort,
    ipc::context_menu_answer,
    ipc::thumbnails_read,
    ipc::xsheet_view_read,
    ipc::canvas_presence,
    ipc::agent_token,
    ipc::token_hidden,
    ipc::page_ready,
    ipc::token_field,
    ipc::token_rect,
    ipc::text_input,
    ipc::timing_gesture,
    ipc::scene_gesture,
    ipc::agent_acting,
    ipc::function_plot,
    ipc::scene_path_preview,
    ipc::scene_bone_preview,
    ipc::fx_preview,
    ipc::record_dots,
    ipc::motion_points,
    ipc::effect_page,
    ipc::colour_preview,
    ipc::properties_page,
    ipc::colour_editor_target,
    ipc::colour_editor_done,
    ipc::colour_editor_refused,
    ipc::fill_press,
    ipc::fill_preview,
    diagnostics::bench_plan,
    diagnostics::bench_report,
    timing_check::timing_check_plan,
    timing_check::timing_replay,
    timing_check::timing_check_reset,
    timing_check::timing_check_report,
    timing_check::timing_sync,
    layout_check::layout_check_plan,
    layout_check::layout_check_put,
    layout_check::layout_check_get,
    layout_check::layout_check_view,
    spikes::tablet::spike_mode,
    spikes::tablet::spike_tablet_native_start,
    spikes::tablet::spike_tablet_native_stop,
    spikes::tablet::spike_pen_simulate,
    spikes::tablet::spike_save_log,
    spikes::tablet::spike_environment,
    spikes::tablet::spike_probe_native_window,
    spikes::tablet::spike_raw_input_sink,
    spikes::canvas::spike_canvas_scene,
    spikes::canvas::spike_canvas_pixels,
];

/// Errors that stop the desktop host from starting.
#[derive(Debug, thiserror::Error)]
pub enum DesktopError {
    /// The engine failed to start.
    #[error("engine failed to start ({code}): {0}", code = .0.code())]
    Engine(#[from] EngineError),
    /// The UI-bindings manifest is invalid (a build defect; covered by unit tests).
    #[error(transparent)]
    Bindings(#[from] bindings::BindingsError),
    /// The command line is invalid.
    #[error(transparent)]
    Args(#[from] diagnostics::ArgsError),
    /// An M0 diagnostic flag was given to a build without the `m0-diagnostics` feature.
    #[error(
        "`{0}` is an M0 diagnostic and this build has none; build with `--config src-tauri/tauri.diagnostics.conf.json` (docs/dev-setup.md)"
    )]
    DiagnosticsNotBuilt(&'static str),
    /// Tauri failed.
    #[error("window system error: {0}")]
    Tauri(#[from] tauri::Error),
    /// The executor did not start.
    #[error("the executor did not start ({}): {}", .0.code, .0.message)]
    Executor(tt_executor::CommandError),
}

/// Starts the desktop application and blocks until it exits.
///
/// # Errors
/// [`DesktopError`] when the arguments, the engine, the menu manifest or the window system fails.
pub fn run() -> Result<(), DesktopError> {
    let launch = diagnostics::parse_args(std::env::args().skip(1))?;
    #[cfg(not(feature = "m0-diagnostics"))]
    if let Some(flag) = launch.requested_diagnostic() {
        return Err(DesktopError::DiagnosticsNotBuilt(flag));
    }
    let engine = Engine::new(EngineConfig { run_mode: RunMode::Attached })?;
    let manifest = Arc::new(bindings::Manifest::embedded()?);
    let options = host::HostOptions {
        user_dir: launch.user_dir.clone(),
        mcp_http: launch.mcp_http,
        canvas_metrics: launch.canvas_metrics,
        canvas_backend: launch.canvas_backend.clone(),
        canvas_effect_bytes: launch.canvas_effect_bytes,
        discovery: launch.mcp_discovery.clone(),
        open: launch.open.clone(),
    };
    // Dev-only (`test-hooks`; ruling E-29 item 3): the watchdog's live check stops the engine on a trigger file.
    degrade_hook::install();
    tell_memory();
    let host = host::Host::start(options).map_err(DesktopError::Executor)?;
    // 01 §1.1 rule 1: one instance per user session; a second one forwards its documents and exits.
    let settings = host.settings_dir.clone();
    let listener = match instance::claim(&settings, &launch.open) {
        instance::Start::Forwarded => return Ok(()),
        instance::Start::First(listener, key) => listener.map(|l| (l, key)),
    };
    let menu_manifest = Arc::clone(&manifest);
    #[cfg(feature = "m0-diagnostics")]
    let diagnostics_launch = launch.clone();
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(engine)
        .manage(host)
        .manage(menu::MenuSlot::default())
        .menu(move |app| menu::build(app, &menu_manifest))
        .on_menu_event(move |app, event| menu::on_event(app, event.id().as_ref()))
        .on_window_event(shell::on_window_event)
        // A reloaded page reports from scratch: what the old page reported ends with it (ruling O-9).
        .on_page_load(|webview, payload| {
            // D-72 item 1: the host's own record of a navigation's finish; only then is the page's `page_ready` taken.
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                use tauri::Manager;
                if let Some(host) = webview.app_handle().try_state::<host::Host>() {
                    host.reveals.navigation_finished(webview.label());
                }
            }
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                use tauri::Manager;
                if let Some(host) = webview.app_handle().try_state::<host::Host>() {
                    host.forget_window_reports(webview.label());
                    // D-69 item 1: the old document's pixels stay until the new one paints: nothing is retired, and
                    // the window is not capturable until its bootstrap reports the paint (`page_ready`).
                    host.reveals.navigation_started(webview.label());
                    if let Some(io) = host.attached() {
                        io.forget_window(webview.label());
                    }
                    // A float that reloads is still open: it stays in the freshness quorum (C41-R2-06).
                    if webview.label().starts_with(floats::PREFIX) {
                        host.expect_window(webview.label());
                    }
                }
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            // Attached mode's routes into the windows (M4 C4.2b): agent gestures and screenshots of what the user sees.
            tauri::Manager::state::<host::Host>(&handle)
                .install_attached(std::sync::Arc::new(attached::WindowIo::new(handle.clone())));
            // D-70 item 2: no browser menu or keys in the product's webview.
            if let Some(main) = tauri::Manager::get_webview_window(&handle, "main") {
                capture::harden(&main);
            }
            shell::start_event_pump(&handle);
            shell::restore_window(&handle);
            // The floats of the restored workspace (ruling O-2).
            floats::reconcile(&handle);
            watchdog::start(&handle);
            menu::refresh(&handle);
            menu_hint::install(&handle);
            shell::sync_agent_server(&handle, true);
            if let Some((listener, key)) = listener {
                let h = handle.clone();
                instance::serve(listener, key, move |paths| shell::open_documents(&h, &paths));
            }
            #[cfg(feature = "m0-diagnostics")]
            m0_setup(&handle, &diagnostics_launch);
            Ok(())
        });
    #[cfg(feature = "m0-diagnostics")]
    let builder = with_m0_diagnostics(builder, &launch);
    builder.invoke_handler(invoke_handler()).run(tauri::generate_context!())?;
    instance::release(&settings);
    Ok(())
}

/// Managed state of the M0 diagnostics (benchmark and spikes).
#[cfg(feature = "m0-diagnostics")]
fn with_m0_diagnostics(
    builder: tauri::Builder<tauri::Wry>,
    launch: &diagnostics::LaunchOptions,
) -> tauri::Builder<tauri::Wry> {
    builder
        .manage(diagnostics::Diagnostics { bench: launch.bench.clone(), timing_check: launch.timing_check.clone() })
        .manage(spikes::tablet::TabletSpike::new(launch.spike.clone()))
        .manage(spikes::canvas::CanvasSpike::new(launch.spike.clone()))
}

/// Start-up hooks of the M0 diagnostics, run from the application's setup.
#[cfg(feature = "m0-diagnostics")]
fn m0_setup(app: &tauri::AppHandle, launch: &diagnostics::LaunchOptions) {
    if let Some(settings) = &launch.bench {
        diagnostics::arm_timeout(app, settings);
    }
    if let Some(settings) = &launch.timing_check {
        timing_check::start(app, settings);
    }
    if let Some(settings) = &launch.spike {
        spikes::tablet::arm_auto_timeout(app, settings);
        if settings.name == "canvas" {
            // Measure on the largest canvas the display allows (the page records the actual size).
            if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
                let _ = window.maximize();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::COMMANDS;

    /// Command names (the last path segment) this build registers.
    fn names() -> Vec<&'static str> {
        COMMANDS.iter().map(|path| path.rsplit("::").next().unwrap_or(path).trim()).collect()
    }

    #[test]
    fn tauri_config_matches_workspace_and_plan() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["version"], env!("CARGO_PKG_VERSION"), "tauri.conf.json version drifted from Cargo");
        assert_eq!(conf["identifier"], "dev.toontown.app");
        assert_eq!(conf["mainBinaryName"], "toontown");
        assert_eq!(conf["productName"], "Toontown");
        assert_eq!(conf["app"]["windows"][0]["label"], "main");
    }

    /// C0.4: the default build registers the product commands only; no spike or benchmark command exists in it.
    #[cfg(not(feature = "m0-diagnostics"))]
    #[test]
    fn default_build_registers_no_diagnostic_commands() {
        assert_eq!(
            names(),
            [
                "ping",
                "app_info",
                "run_command",
                "cancel_request",
                "request_progress",
                "report_shell",
                "dispatch_key",
                "availability",
                "pick_path",
                "startup",
                "restart_engine",
                "canvas_scene",
                "canvas_load",
                // M7 ruling G-28 item 3: a texture image's pixels for the canvas.
                "canvas_image",
                "canvas_skin",
                "canvas_picture",
                "preview_picture",
                "canvas_particles",
                "canvas_sprites",
                "gesture_commit",
                "gesture_abort",
                // M5 ruling E-52: the window's answer to an agent's Shift+F10 (what it did with the routed request).
                "context_menu_answer",
                // M5 ruling E-56: the window's thumbnails, read off the document thread.
                "thumbnails_read",
                // M5 C5.2b: the Exposure Sheet's view state when the panel mounts.
                "xsheet_view_read",
                "canvas_presence",
                // D-62 item 2: Preferences › Agent access shows the agent token (never a registry command).
                "agent_token",
                "token_hidden",
                // D-69 item 1: a page's paint after a navigation; the token field's presence and place.
                "page_ready",
                "token_field",
                "token_rect",
                // M4 C4.4b (design note 5 §4): the Text tool's editor feeds the kernel's input path.
                "text_input",
                // M5 C5.1b (view note §3): the Timeline's presses and releases through the timing-gesture interpreter.
                "timing_gesture",
                // M6 C6.1b (design note 2 §7): a scene view's press and abort, the release through gesture_commit.
                "scene_gesture",
                // D-86 item 2: the agents' running requests, for a window that mounts while one acts.
                "agent_acting",
                // M6 C6.2b (design note 10 §2): the animation window's kernel reads.
                "function_plot",
                "scene_path_preview",
                // M6 C6.3 fix pass (ruling F-131 item 1): a bone drag's live preview.
                "scene_bone_preview",
                // M7 C7.2b (design note 5 §2): the value an effect's slider or handle holds before its release.
                "fx_preview",
                "record_dots",
                "motion_points",
                // M7 C7.3b (design note 7 §6.1): the page of a particle effect.
                "effect_page",
                // M7 C7.1b (design note 3 §2): the colour editor's preview relay to every window.
                "colour_preview",
                "properties_page",
                // M7 C7.1b (design note 3 §4.1): the colour editor window's target and its close.
                "colour_editor_target",
                "colour_editor_done",
                "colour_editor_refused",
                // M7 C7.1b (design note 3 §6): the Edit Texture tool's press and drag preview.
                "fill_press",
                "fill_preview"
            ]
        );
        for path in COMMANDS {
            assert!(!path.contains("spike") && !path.contains("bench") && !path.contains("diagnostics"), "{path}");
        }
    }

    /// The diagnostics build registers every benchmark and spike command next to the product ones.
    #[cfg(feature = "m0-diagnostics")]
    #[test]
    fn diagnostics_build_registers_the_m0_commands() {
        let names = names();
        // The product commands first, in their order; the slice is the list's own length (it said 31, then 32, and
        // each new command turned it red: runs 49081536248, 49137303427).
        let product = [
            "ping",
            "app_info",
            "run_command",
            "cancel_request",
            "request_progress",
            "report_shell",
            "dispatch_key",
            "availability",
            "pick_path",
            "startup",
            "restart_engine",
            "canvas_scene",
            "canvas_load",
            // M7 ruling G-28 item 3: a texture image's pixels for the canvas.
            "canvas_image",
            "canvas_skin",
            "canvas_picture",
            "preview_picture",
            "canvas_particles",
            "canvas_sprites",
            "gesture_commit",
            "gesture_abort",
            // M5 ruling E-52: the window's answer to an agent's Shift+F10 (what it did with the routed request).
            "context_menu_answer",
            // M5 ruling E-56: the window's thumbnails, read off the document thread.
            "thumbnails_read",
            // M5 C5.2b: the Exposure Sheet's view state when the panel mounts.
            "xsheet_view_read",
            "canvas_presence",
            // D-62 item 2: Preferences › Agent access shows the agent token (never a registry command).
            "agent_token",
            "token_hidden",
            // D-69 item 1: a page's paint after a navigation; the token field's presence and place.
            "page_ready",
            "token_field",
            "token_rect",
            // M4 C4.4b (design note 5 §4): the Text tool's editor feeds the kernel's input path.
            "text_input",
            // M5 C5.1b (view note §3): the Timeline's presses and releases through the timing-gesture interpreter.
            "timing_gesture",
            // M6 C6.1b (design note 2 §7): a scene view's press and abort, the release through gesture_commit.
            "scene_gesture",
            // D-86 item 2: the agents' running requests, for a window that mounts while one acts.
            "agent_acting",
            // M6 C6.2b (design note 10 §2): the animation window's kernel reads.
            "function_plot",
            "scene_path_preview",
            // M6 C6.3 fix pass (ruling F-131 item 1): a bone drag's live preview.
            "scene_bone_preview",
            // M7 C7.2b (design note 5 §2): the value an effect's slider or handle holds before its release.
            "fx_preview",
            "record_dots",
            "motion_points",
            // M7 C7.3b (design note 7 §6.1): the page of a particle effect.
            "effect_page",
            "colour_preview",
            "properties_page",
            "colour_editor_target",
            "colour_editor_done",
            "colour_editor_refused",
            "fill_press",
            "fill_preview",
        ];
        assert_eq!(&names[..product.len()], product);
        assert!(names.contains(&"bench_plan") && names.contains(&"bench_report"));
        assert_eq!(names.iter().filter(|n| n.starts_with("spike_")).count(), 10);
    }

    /// The diagnostics overlay config enables the feature and the matching front-end build, and nothing else.
    #[test]
    fn diagnostics_overlay_config_enables_both_halves() {
        let overlay: serde_json::Value = serde_json::from_str(include_str!("../tauri.diagnostics.conf.json")).unwrap();
        assert_eq!(overlay["build"]["features"], serde_json::json!(["m0-diagnostics"]));
        assert_eq!(overlay["build"]["beforeBuildCommand"], "pnpm build:diagnostics");
        assert_eq!(overlay.as_object().map(|o| o.len()), Some(2), "only $schema and build");
    }
}

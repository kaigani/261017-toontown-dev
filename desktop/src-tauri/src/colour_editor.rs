//! The colour editor's window (M7 design note 3 §4.1, §4.2; ruling G-5, the reduced form).
//!
//! The kernel decides whether the editor is open and on which swatch (`colour.editor.open` / `close`, told by the
//! `shell.colourEditor` notice); the host opens and closes one OS window, labelled [`LABEL`], to follow it, and keeps the
//! latest target so the window reads it once it has subscribed ([`target`]). The window's webview owns the pending
//! value: on `{open: false, commit: true}` it commits what it shows, relays `null` and asks the host to close it
//! ([`done`]). The host closes the window itself when the webview does not within [`CLOSE_GRACE`], and relays `null` for a
//! preview the window left when it goes, so no pending value outlives its window. The OS close button closes the editor
//! through the kernel (`colour.editor.close {commit: true}`: closing commits, 03 §6.3).

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::host::Host;

/// The editor window's label.
pub const LABEL: &str = "colour-editor";

/// How long the host waits for the webview to commit and close before it closes the window itself.
pub const CLOSE_GRACE: Duration = Duration::from_secs(2);

/// The editor window's first logical size, and its smallest.
const SIZE: (f64, f64) = (360.0, 600.0);
const MIN_SIZE: (f64, f64) = (300.0, 440.0);

/// What the host does after a `shell.colourEditor` notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Open the window, or raise it when it is open (a re-target).
    Open,
    /// The editor closed: the webview commits or drops and closes; the host closes the window after the grace.
    Close,
    /// A malformed notice: nothing.
    Nothing,
}

/// The host's share of the editor state: a pure value, tested without a window.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct EditorState {
    /// The kernel's target while the editor is open (`{paletteId, colourId, styleId}`), else `None`.
    target: Option<Value>,
    /// The colour and style of the last preview relayed with a value (cleared by a `null` relay).
    previewing: Option<(String, String)>,
    /// The window's last logical geometry `(x, y, width, height)` in this run.
    geometry: Option<(i32, i32, u32, u32)>,
}

impl EditorState {
    /// A `shell.colourEditor` notice.
    pub fn notice(&mut self, payload: &Value) -> Step {
        match payload.get("open").and_then(Value::as_bool) {
            Some(true) => {
                let ids = ["paletteId", "colourId", "styleId"];
                if ids.iter().any(|k| payload.get(*k).and_then(Value::as_str).is_none()) {
                    return Step::Nothing;
                }
                self.target = Some(json!({
                    "paletteId": payload["paletteId"],
                    "colourId": payload["colourId"],
                    "styleId": payload["styleId"],
                }));
                Step::Open
            }
            Some(false) => {
                self.target = None;
                Step::Close
            }
            None => Step::Nothing,
        }
    }

    /// The target the window reads at mount: `null` when the editor is closed.
    #[must_use]
    pub fn target(&self) -> Value {
        self.target.clone().unwrap_or(Value::Null)
    }

    /// Whether the editor is open in the kernel.
    #[must_use]
    pub fn open(&self) -> bool {
        self.target.is_some()
    }

    /// A relay went out: with a value it names the preview to clear when the window goes; `null` clears it.
    pub fn relayed(&mut self, colour_id: &str, style_id: &str, value: &Value) {
        self.previewing = if value.is_null() { None } else { Some((colour_id.to_owned(), style_id.to_owned())) };
    }

    /// The window went: the preview it left, to relay `null` for (taken).
    pub fn window_gone(&mut self) -> Option<(String, String)> {
        self.previewing.take()
    }
}

static STATE: Mutex<EditorState> = Mutex::new(EditorState { target: None, previewing: None, geometry: None });

fn state() -> std::sync::MutexGuard<'static, EditorState> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The target the window reads once it has subscribed (`colour_editor_target`).
#[must_use]
pub fn target() -> Value {
    state().target()
}

/// Records a relay (`colour_preview`), so the window's preview is cleared if it goes without clearing it.
pub fn relayed(colour_id: &str, style_id: &str, value: &Value) {
    state().relayed(colour_id, style_id, value);
}

/// `shell.colourEditor` from the event pump.
pub fn on_notice(app: &AppHandle, payload: &Value) {
    let step = state().notice(payload);
    match step {
        Step::Open => {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || open_window(&a));
        }
        Step::Close => {
            let a = app.clone();
            let _ = std::thread::Builder::new().name("tt-colour-editor-close".into()).spawn(move || {
                std::thread::sleep(CLOSE_GRACE);
                let b = a.clone();
                let _ = a.run_on_main_thread(move || close_if_closed(&b));
            });
        }
        Step::Nothing => {}
    }
}

/// The webview committed or dropped its edit and relayed `null` (`colour_editor_done`): the window closes, unless the
/// editor was opened again meanwhile (the webview then follows the new target).
pub fn done(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || close_if_closed(&a));
}

fn close_if_closed(app: &AppHandle) {
    if state().open() {
        return;
    }
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    if let Some(host) = app.try_state::<Host>() {
        host.expect_window(LABEL);
    }
    let remembered = state().geometry;
    let url = WebviewUrl::App("index.html?surface=colourEditor".into());
    let mut builder = WebviewWindowBuilder::new(app, LABEL, url)
        .title("Colour Editor")
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        // Built hidden, as a float is: shown once it has its own geometry and no menu bar.
        .visible(false);
    builder = match remembered {
        Some((x, y, w, h)) => builder.position(f64::from(x), f64::from(y)).inner_size(f64::from(w), f64::from(h)),
        None => {
            builder = builder.inner_size(SIZE.0, SIZE.1);
            match first_place(app) {
                Some((x, y)) => builder.position(x, y),
                None => builder.center(),
            }
        }
    };
    match builder.build() {
        Ok(win) => {
            if !cfg!(target_os = "macos") {
                let _ = win.remove_menu();
            }
            crate::capture::harden(&win);
            let _ = win.show();
            let _ = win.set_focus();
        }
        Err(e) => {
            if let Some(host) = app.try_state::<Host>() {
                host.window_destroyed(LABEL);
            }
            crate::shell::notice(
                app,
                "colour.editorFailed",
                "warning",
                &format!("The colour editor could not open: {e}"),
            );
            close_in_kernel(app, false);
        }
    }
}

/// The first place of the editor: inside the main window's right edge, below its toolbars.
fn first_place(app: &AppHandle) -> Option<(f64, f64)> {
    let main = app.get_webview_window("main")?;
    let scale = main.scale_factor().ok()?;
    let pos = main.outer_position().ok()?;
    let size = main.outer_size().ok()?;
    let x = (f64::from(pos.x) + f64::from(size.width)) / scale - SIZE.0 - 24.0;
    let y = f64::from(pos.y) / scale + 96.0;
    Some((x.max(0.0), y.max(0.0)))
}

fn close_in_kernel(app: &AppHandle, commit: bool) {
    let a = app.clone();
    let _ = std::thread::Builder::new().name("tt-colour-editor-close".into()).spawn(move || {
        let host = a.state::<Host>();
        let _ = host.run("colour.editor.close", json!({ "commit": commit }), false, None);
    });
}

/// Window events of the editor window.
pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    let app = window.app_handle().clone();
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            // Closing the editor commits what it shows (03 §6.3): through the kernel, whose notice the webview follows.
            if state().open() {
                api.prevent_close();
                close_in_kernel(&app, true);
            }
        }
        WindowEvent::Destroyed => {
            if let Some(host) = app.try_state::<Host>() {
                host.window_destroyed(LABEL);
            }
            // No pending value outlives its window (design note 3 §4.2): a preview it left is cleared everywhere, and
            // an editor the kernel still holds open (the webview failed) is closed without a commit.
            let (left, open) = {
                let mut s = state();
                (s.window_gone(), s.open())
            };
            if let Some((colour_id, style_id)) = left {
                let relay = json!({ "colourId": colour_id, "styleId": style_id, "value": Value::Null });
                if let Ok(text) = tt_engine::wire::to_wire_json(&relay) {
                    let _ = app.emit(crate::ipc::COLOUR_PREVIEW_EVENT, text);
                }
            }
            if open {
                close_in_kernel(&app, false);
            }
        }
        WindowEvent::Focused(true) => {
            if let Some(host) = app.try_state::<Host>() {
                host.window_focused(LABEL);
            }
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if window.is_minimized().unwrap_or(false) {
                return;
            }
            let scale = window.scale_factor().unwrap_or(1.0);
            let (Ok(pos), Ok(size)) = (window.outer_position(), window.inner_size()) else { return };
            let lg = |v: f64| (v / scale).round();
            state().geometry = Some((
                lg(f64::from(pos.x)) as i32,
                lg(f64::from(pos.y)) as i32,
                (lg(f64::from(size.width)) as u32).max(1),
                (lg(f64::from(size.height)) as u32).max(1),
            ));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(c: &str) -> Value {
        json!({ "open": true, "paletteId": "pal_1", "colourId": c, "styleId": "sty_1" })
    }

    #[test]
    fn the_notices_open_retarget_and_close_and_the_target_follows() {
        let mut s = EditorState::default();
        assert_eq!(s.target(), Value::Null, "closed: the window reads null");
        assert_eq!(s.notice(&opened("col_1")), Step::Open);
        assert_eq!(s.target(), json!({ "paletteId": "pal_1", "colourId": "col_1", "styleId": "sty_1" }));
        // A re-target is another open: the window is raised and the webview follows the new target.
        assert_eq!(s.notice(&opened("col_2")), Step::Open);
        assert_eq!(s.target()["colourId"], json!("col_2"));
        assert_eq!(s.notice(&json!({ "open": false, "commit": true })), Step::Close);
        assert!(!s.open());
        assert_eq!(s.target(), Value::Null);
        // A deletion's close (the kernel's repair) is a close too.
        s.notice(&opened("col_3"));
        assert_eq!(s.notice(&json!({ "open": false, "commit": false, "deleted": "col_3" })), Step::Close);
    }

    #[test]
    fn a_malformed_notice_changes_nothing() {
        let mut s = EditorState::default();
        s.notice(&opened("col_1"));
        let before = s.clone();
        for bad in [
            json!({}),
            json!({ "open": "yes" }),
            json!({ "open": true, "paletteId": "pal_1", "colourId": "col_9" }),
            json!({ "open": true, "paletteId": 1, "colourId": "col_9", "styleId": "sty_1" }),
        ] {
            assert_eq!(s.notice(&bad), Step::Nothing, "{bad}");
            assert_eq!(s, before, "{bad}");
        }
    }

    #[test]
    fn a_window_that_goes_leaves_no_preview() {
        let mut s = EditorState::default();
        assert_eq!(s.window_gone(), None, "nothing relayed: nothing to clear");
        s.relayed("col_1", "sty_1", &json!({ "rgba": "#FF0000FF" }));
        s.relayed("col_1", "sty_1", &json!({ "rgba": "#00FF00FF" }));
        assert_eq!(s.window_gone(), Some(("col_1".into(), "sty_1".into())));
        assert_eq!(s.window_gone(), None, "cleared once");
        // A null relay already cleared it: nothing is left when the window goes.
        s.relayed("col_1", "sty_1", &json!({ "rgba": "#FF0000FF" }));
        s.relayed("col_1", "sty_1", &Value::Null);
        assert_eq!(s.window_gone(), None);
    }
}

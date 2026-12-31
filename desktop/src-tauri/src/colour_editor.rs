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
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};

use crate::host::Host;

/// The editor window's label.
pub const LABEL: &str = "colour-editor";

/// How long the host waits for the webview to commit and close before it closes the window itself.
pub const CLOSE_GRACE: Duration = Duration::from_secs(2);

/// The editor window's first logical size, and its smallest.
const SIZE: (f64, f64) = (360.0, 600.0);
pub(crate) const MIN_SIZE: (f64, f64) = (300.0, 440.0);

/// What the host does after a `shell.colourEditor` notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Open the window, or raise it when it is open (a re-target).
    Open,
    /// The editor follows a swatch selected elsewhere (03 §6.3): the webview re-targets; the window is not raised, so
    /// the keyboard stays where the person is working.
    Follow,
    /// The editor closed: the webview commits or drops and closes; the host closes the window after the grace.
    Close,
    /// A malformed notice: nothing.
    Nothing,
}

/// The host's share of the editor state: a pure value, tested without a window.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct EditorState {
    /// The kernel's target while the editor is open (`{paletteId, colourId, styleId, session}`), else `None`.
    target: Option<Value>,
    /// The colour and style of the last preview relayed with a value (cleared by a `null` relay).
    previewing: Option<(String, String)>,
    /// The window's last logical geometry `(x, y, width, height)`: this run's, kept at each close for the next run
    /// (`tt_executor::ExecutorHandle::remember_colour_editor_place`; ruling G-25 item 12).
    geometry: Option<(i32, i32, u32, u32)>,
}

impl EditorState {
    /// A `shell.colourEditor` notice.
    pub fn notice(&mut self, payload: &Value) -> Step {
        match payload.get("open").and_then(Value::as_bool) {
            Some(true) => {
                let ids = ["paletteId", "colourId", "styleId"];
                let session = payload.get("session").and_then(Value::as_u64);
                if ids.iter().any(|k| payload.get(*k).and_then(Value::as_str).is_none()) || session.is_none() {
                    return Step::Nothing;
                }
                self.target = Some(json!({
                    "paletteId": payload["paletteId"],
                    "colourId": payload["colourId"],
                    "styleId": payload["styleId"],
                    "session": session,
                }));
                if payload.get("follow").and_then(Value::as_bool) == Some(true) { Step::Follow } else { Step::Open }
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
            // The last run's place, read here: the event pump's thread may wait for the engine, the main one may not.
            if state().geometry.is_none() {
                let kept = app.try_state::<Host>().and_then(|h| h.exec().colour_editor_place()).and_then(rect_of);
                state().geometry = kept;
            }
            let a = app.clone();
            let _ = app.run_on_main_thread(move || open_window(&a));
        }
        Step::Close => {
            let a = app.clone();
            let place = state().geometry;
            let _ = std::thread::Builder::new().name("tt-colour-editor-close".into()).spawn(move || {
                if let (Some((x, y, w, h)), Some(host)) = (place, a.try_state::<Host>()) {
                    host.exec().remember_colour_editor_place([x.into(), y.into(), w.into(), h.into()]);
                }
                std::thread::sleep(CLOSE_GRACE);
                let b = a.clone();
                let _ = a.run_on_main_thread(move || close_if_closed(&b));
            });
        }
        Step::Follow | Step::Nothing => {}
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
    // A place on no screen now (a monitor gone since) is not used.
    let remembered = state().geometry.filter(|p| reachable(*p, &screens(app)));
    let url = WebviewUrl::App("index.html?surface=colourEditor".into());
    let mut builder = WebviewWindowBuilder::new(app, LABEL, url)
        .title("Colour Editor")
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        // Built hidden, as a float is: shown once it has its own geometry and no menu bar.
        .visible(false);
    builder = match remembered {
        Some((x, y, w, h)) => builder.position(f64::from(x), f64::from(y)).inner_size(f64::from(w), f64::from(h)),
        None => builder.inner_size(SIZE.0, SIZE.1).center(),
    };
    // The main window's own: it stays above it while a person selects swatches there (03 §6.3), and goes with it.
    let built = match app.get_webview_window("main") {
        Some(main) => builder.parent(&main).and_then(WebviewWindowBuilder::build),
        None => builder.build(),
    };
    match built {
        Ok(win) => {
            if !cfg!(target_os = "macos") {
                let _ = win.remove_menu();
            }
            crate::capture::harden(&win);
            // Placed while it is still hidden, by the size it has with its frame. Without a screen to place it on it
            // stays at the first one's centre.
            if remembered.is_none() {
                let _ = put_first(app, &win);
            }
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

/// A remembered place as a window's geometry; `None` when a member is out of its range.
fn rect_of(p: [i64; 4]) -> Option<(i32, i32, u32, u32)> {
    Some((i32::try_from(p[0]).ok()?, i32::try_from(p[1]).ok()?, u32::try_from(p[2]).ok()?, u32::try_from(p[3]).ok()?))
}

/// The screens' logical rectangles `(x, y, width, height)`.
fn screens(app: &AppHandle) -> Vec<(f64, f64, f64, f64)> {
    let list = app.available_monitors().unwrap_or_default();
    list.iter()
        .map(|m| {
            let s = m.scale_factor();
            let (p, z) = (m.position(), m.size());
            (f64::from(p.x) / s, f64::from(p.y) / s, f64::from(z.width) / s, f64::from(z.height) / s)
        })
        .collect()
}

/// Whether a person can take hold of a window at this place: at least 80 by 24 pixels of its title bar are on one
/// screen. With no screen known every place is taken as reachable.
fn reachable(place: (i32, i32, u32, u32), screens: &[(f64, f64, f64, f64)]) -> bool {
    let (x, y, w) = (f64::from(place.0), f64::from(place.1), f64::from(place.2));
    screens.is_empty()
        || screens
            .iter()
            .any(|&(sx, sy, sw, sh)| (x + w).min(sx + sw) - x.max(sx) >= 80.0 && y >= sy - 1.0 && y + 24.0 <= sy + sh)
}

/// The width a first place leaves free at the main window's right edge: the default layout's column with the Colour
/// panel, whose swatches a person selects while the editor is open (03 §6.3).
const PANEL_COLUMN: f64 = 340.0;

/// A rectangle `(x, y, width, height)` in logical pixels.
type Rect = (f64, f64, f64, f64);

/// The editor's first place in a main window at `(x, y)` that is `width` wide: beside the Colour panel's column, below
/// the toolbars, its left edge never left of the window's.
fn beside_the_panel((x, y): (f64, f64), width: f64) -> (f64, f64) {
    ((x + width - PANEL_COLUMN - SIZE.0 - 24.0).max(x), y + 96.0)
}

/// The editor window's outer size and its frame around the content, both in pixels of a screen with scale `to`: what the
/// window measured where it was built, at scale `built`, taken to the screen it goes to (ruling G-41 item 1).
fn outer_size(outer: (f64, f64), inner: (f64, f64), built: f64, to: f64) -> ((f64, f64), (f64, f64)) {
    let edge = |o: f64, i: f64| ((o - i).max(0.0) * to / built).ceil();
    let frame = (edge(outer.0, inner.0), edge(outer.1, inner.1));
    ((SIZE.0 * to + frame.0, SIZE.1 * to + frame.1), frame)
}

/// A window of the size `outer` moved from `place` so that all of it lies on the usable part `work` of the screen the
/// main window is on (one left of or above the first screen has negative coordinates; rulings G-34 item 6 and G-41
/// item 1), as `(x, y, height)`. One larger than `work` starts at its top left corner, no higher than it is, so the
/// buttons at the bottom stay on it.
fn on_the_screen(place: (f64, f64), outer: (f64, f64), work: Rect) -> (f64, f64, f64) {
    let (x, y, w, h) = work;
    let height = outer.1.min(h);
    (place.0.min(x + w - outer.0).max(x), place.1.min(y + h - height).max(y), height)
}

/// Puts the editor, built and still hidden, at its first place ([`beside_the_panel`], [`on_the_screen`]): computed in
/// physical pixels of the main window's screen, since the screens of a machine may have different scales.
fn put_first(app: &AppHandle, win: &tauri::WebviewWindow) -> tauri::Result<()> {
    let Some(main) = app.get_webview_window("main") else { return Ok(()) };
    let Some(screen) = main.current_monitor()? else { return Ok(()) };
    let scale = screen.scale_factor();
    let (pos, size) = (main.outer_position()?, main.outer_size()?);
    let lg = |v: f64| v / scale;
    let beside = beside_the_panel((lg(f64::from(pos.x)), lg(f64::from(pos.y))), lg(f64::from(size.width)));
    let pair = |s: tauri::PhysicalSize<u32>| (f64::from(s.width), f64::from(s.height));
    let (outer, frame) = outer_size(pair(win.outer_size()?), pair(win.inner_size()?), win.scale_factor()?, scale);
    let (p, z) = (screen.work_area().position, pair(screen.work_area().size));
    let work = (f64::from(p.x), f64::from(p.y), z.0, z.1);
    let (x, y, height) = on_the_screen((beside.0 * scale, beside.1 * scale), outer, work);
    win.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))?;
    if height < outer.1 {
        let content = ((height - frame.1) / scale).max(1.0);
        win.set_min_size(Some(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1.min(content))))?;
        win.set_size(LogicalSize::new(SIZE.0, content))?;
    }
    Ok(())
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
        json!({ "open": true, "paletteId": "pal_1", "colourId": c, "styleId": "sty_1", "session": 7 })
    }

    #[test]
    fn the_first_place_leaves_the_colour_panels_column_free() {
        for width in [1280.0, 1920.0, 2560.0] {
            let (x, y) = beside_the_panel((100.0, 50.0), width);
            assert!(x + SIZE.0 <= 100.0 + width - PANEL_COLUMN, "{width}: the column stays free");
            assert!(x >= 100.0 && y > 50.0);
        }
        // A window narrower than both: the editor starts at its left edge.
        assert_eq!(beside_the_panel((100.0, 50.0), 600.0), (100.0, 146.0));
    }

    /// Rulings G-34 item 6 and G-41 item 1: with its frame the editor lies wholly on the usable part of the main window's
    /// screen, whichever side the taskbar is on, also on a screen left of or above the first one, at either scale.
    #[test]
    fn the_first_place_is_wholly_on_the_usable_screen() {
        let (bar, first) = (48.0, (0.0, 0.0, 1920.0, 1080.0));
        let screens: [Rect; 4] =
            [first, (-2560.0, -300.0, 2560.0, 1440.0), (0.0, -1200.0, 1920.0, 1200.0), (1920.0, 0.0, 1600.0, 1100.0)];
        for (sx, sy, sw, sh) in screens {
            for work in [
                (sx, sy, sw, sh - bar),
                (sx, sy + bar, sw, sh - bar),
                (sx + bar, sy, sw - bar, sh),
                (sx, sy, sw - bar, sh),
            ] {
                for (scale, built) in [(1.0, 1.0), (1.5, 1.5), (1.5, 1.0), (1.0, 1.5)] {
                    // As the window measures where it was built: 16 by 39 pixels of frame at scale 1.
                    let inner = (SIZE.0 * built, SIZE.1 * built);
                    let (outer, frame) =
                        outer_size((inner.0 + 16.0 * built, inner.1 + 39.0 * built), inner, built, scale);
                    assert!(
                        (frame.0 - 16.0 * scale).abs() <= 1.0 && (frame.1 - 39.0 * scale).abs() <= 1.0,
                        "{frame:?}"
                    );
                    assert_eq!((outer.0 - frame.0, outer.1 - frame.1), (360.0 * scale, 600.0 * scale));
                    // The main window filling its screen; hanging over each edge; over the corner at the bottom right.
                    for (dx, dy, w) in [
                        (0.0, 0.0, sw),
                        (-8.0, -8.0, sw + 16.0),
                        (300.0, 200.0, 900.0),
                        (-200.0, sh - 400.0, 900.0),
                        (sw - 500.0, -100.0, 900.0),
                        (sw - 700.0, sh - 254.0, 1296.0),
                    ] {
                        let (x, y) = beside_the_panel(((sx + dx) / scale, (sy + dy) / scale), w / scale);
                        let (x, y, h) = on_the_screen((x * scale, y * scale), outer, work);
                        let inside = x >= work.0
                            && y >= work.1
                            && x + outer.0 <= work.0 + work.2
                            && y + h <= work.1 + work.3
                            && h == outer.1;
                        assert!(
                            inside,
                            "{work:?} at {scale}, the window at {dx} {dy}: the editor at {x} {y}, {h} high"
                        );
                    }
                }
            }
        }
        // The closure's own case: the main window over the corner of a screen with the taskbar below.
        let beside = beside_the_panel((1220.0, 826.0), 1296.0);
        assert_eq!(on_the_screen(beside, (376.0, 639.0), (0.0, 0.0, 1920.0, 1032.0)), (1544.0, 393.0, 639.0));
        // Where it fits, it stays beside the panel: nothing is moved.
        let beside = beside_the_panel((-1600.0, 0.0), 1600.0);
        assert!(beside.0 < 0.0);
        let left = (-1600.0, 0.0, 1600.0, 900.0);
        assert_eq!(on_the_screen(beside, (376.0, 639.0), left), (beside.0, beside.1, 639.0));
        // A usable part smaller than the window: from its top left corner, and no higher than it is.
        for work in [(0.0, 0.0, 300.0, 400.0), (-1280.0, 28.0, 360.0, 600.0)] {
            assert_eq!(on_the_screen((90.0, 96.0), (376.0, 639.0), work), (work.0, work.1, work.3));
        }
    }

    #[test]
    fn the_notices_open_retarget_and_close_and_the_target_follows() {
        let mut s = EditorState::default();
        assert_eq!(s.target(), Value::Null, "closed: the window reads null");
        assert_eq!(s.notice(&opened("col_1")), Step::Open);
        assert_eq!(s.target(), json!({ "paletteId": "pal_1", "colourId": "col_1", "styleId": "sty_1", "session": 7 }));
        // A re-target is another open: the window is raised and the webview follows the new target.
        assert_eq!(s.notice(&opened("col_2")), Step::Open);
        assert_eq!(s.target()["colourId"], json!("col_2"));
        // Following a swatch selected in the panel moves the target without raising the window.
        let mut followed = opened("col_4");
        followed["follow"] = json!(true);
        assert_eq!(s.notice(&followed), Step::Follow);
        assert_eq!(s.target()["colourId"], json!("col_4"));
        assert_eq!(s.notice(&json!({ "open": false, "commit": true })), Step::Close);
        assert!(!s.open());
        assert_eq!(s.target(), Value::Null);
        // A deletion's close (the kernel's repair) is a close too.
        s.notice(&opened("col_3"));
        assert_eq!(s.notice(&json!({ "open": false, "commit": false, "deleted": "col_3" })), Step::Close);
    }

    #[test]
    fn a_remembered_place_is_used_only_where_a_person_can_reach_it() {
        let one = [(0.0, 0.0, 1920.0, 1080.0)];
        let two = [(0.0, 0.0, 1920.0, 1080.0), (1920.0, 0.0, 1280.0, 1024.0)];
        assert!(reachable((100, 100, 360, 600), &one));
        // Across the right edge with 80 pixels left, and with fewer.
        assert!(reachable((1840, 100, 360, 600), &one));
        assert!(!reachable((1841, 100, 360, 600), &one));
        // On the second screen, then with that screen gone.
        assert!(reachable((2000, 100, 360, 600), &two));
        assert!(!reachable((2000, 100, 360, 600), &one));
        // The title bar above or below every screen.
        assert!(!reachable((100, -40, 360, 600), &one));
        assert!(!reachable((100, 1070, 360, 600), &one));
        assert!(reachable((5000, 5000, 360, 600), &[]), "no screen known: the place is kept");
        assert_eq!(rect_of([1, -2, 360, 600]), Some((1, -2, 360, 600)));
        assert_eq!(rect_of([1, 2, -1, 600]), None);
        assert_eq!(rect_of([i64::MAX, 2, 360, 600]), None);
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
            json!({ "open": true, "paletteId": 1, "colourId": "col_9", "styleId": "sty_1", "session": 8 }),
            json!({ "open": true, "paletteId": "pal_1", "colourId": "col_9", "styleId": "sty_1" }),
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

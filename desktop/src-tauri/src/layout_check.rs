//! M7 C7.1b (ruling G-28 item 4): the layout check of the colour surfaces, `toontown --layout-check <out.json>`. A
//! diagnostics build only (`m0-diagnostics`). The host opens the kernel's sample document, as `--timing-check` does, and
//! the windows judge themselves (`desktop/src/diagnostics/LayoutCheck.tsx`): every control of every dialog and window
//! of C7.1 has a size, a visible name and a place in its window. The colour editor's window and a floating panel's leave
//! their answers here and the main window reads them. The report goes through `timing_check_report`, which writes it and exits.

use std::sync::Mutex;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, LogicalSize, Manager, State};

use crate::diagnostics::Diagnostics;

/// What the window needs to run the check.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutCheckPlan {
    /// A picture for the texture swatch: `texture.png` beside the report, when the script put one there.
    pub image: Option<String>,
    /// The report's folder: where the check writes the sound it imports (M8 C8.1b: the sound panels' rows).
    pub dir: Option<String>,
}

/// The last answer of a window other than the main one.
static EDITOR: Mutex<Value> = Mutex::new(Value::Null);

/// The plan when the app was started with `--layout-check`, otherwise `null`.
#[tauri::command]
#[must_use]
pub fn layout_check_plan(diagnostics: State<'_, Diagnostics>) -> Option<LayoutCheckPlan> {
    let settings = diagnostics.timing_check.as_ref().filter(|t| t.layout)?;
    let out = std::path::absolute(&settings.out).ok();
    let image = out
        .as_ref()
        .map(|out| out.with_file_name("texture.png"))
        .filter(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned());
    let dir = out.as_ref().and_then(|out| out.parent()).map(|d| d.to_string_lossy().into_owned());
    Some(LayoutCheckPlan { image, dir })
}

/// The colour editor's window leaves its answer.
#[tauri::command]
pub fn layout_check_put(answer: Value) {
    *EDITOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = answer;
}

/// The colour editor window's last answer, or `null`.
#[tauri::command]
#[must_use]
pub fn layout_check_get() -> Value {
    EDITOR.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

/// The main window at `size` (logical pixels) and at `zoom` (1.5 lays out as a display at 150 percent does), and the
/// editor's window at its least size (`editor: "least"`).
///
/// # Errors
/// `internal` when the window system refuses.
#[tauri::command]
pub fn layout_check_view(
    app: AppHandle,
    zoom: Option<f64>,
    editor: Option<String>,
    size: Option<(f64, f64)>,
) -> Result<(), tt_engine::ErrorInfo> {
    let failed = |e: tauri::Error| tt_engine::ErrorInfo {
        code: "internal".to_owned(),
        message: e.to_string(),
        details: serde_json::json!({}),
    };
    if let (Some((w, h)), Some(main)) = (size, app.get_webview_window("main")) {
        main.set_size(LogicalSize::new(w, h)).map_err(failed)?;
    }
    if let (Some(zoom), Some(main)) = (zoom, app.get_webview_window("main")) {
        main.set_zoom(zoom).map_err(failed)?;
    }
    if editor.as_deref() == Some("least")
        && let Some(window) = app.get_webview_window(crate::colour_editor::LABEL)
    {
        let (w, h) = crate::colour_editor::MIN_SIZE;
        window.set_size(LogicalSize::new(w, h)).map_err(failed)?;
    }
    Ok(())
}

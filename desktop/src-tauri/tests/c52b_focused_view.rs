//! M5 C5.2b round 1, ruling E-82 item 7: the view holding the keyboard focus (`focusedView`) is the active window's
//! fact, as the text focus is (E-62): a window reports its own; a report from a window that is not active never
//! overrides the active window's; when the active window changes, the kernel takes the new window's current fact.
//!
//! The kernel's fact is read through the key dispatch: `]` (Next Element) is completed with the focused view's order.
#![allow(clippy::unwrap_used, clippy::expect_used, missing_docs, reason = "test")]

use std::error::Error;

use serde_json::{Value, json};
use tt_desktop::host::{Host, HostOptions};
use tt_executor::host::KeyResolution;

fn host() -> Result<(Host, std::path::PathBuf), Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("tt-c52b-view-{}", tt_executor::random_token(12)));
    let h = Host::start(HostOptions { user_dir: Some(dir.clone()), ..Default::default() })?;
    let created = h
        .exec()
        .invoke(tt_executor::Invocation::user("project.create", json!({ "name": "Focus", "onUnsaved": "fail" })));
    assert!(created.is_ok(), "{created:?}");
    Ok((h, dir))
}

/// The order `]` runs with: the kernel's completion from the combined `focusedView` fact.
fn order(h: &Host) -> Option<String> {
    match h.exec().resolve_key("]") {
        Ok(KeyResolution::Command { params, .. }) => params.get("order").and_then(Value::as_str).map(str::to_owned),
        _ => None,
    }
}

#[test]
fn the_active_windows_focused_view_completes_next_element() -> Result<(), Box<dyn Error>> {
    let (h, dir) = host()?;
    h.window_focused("main");
    h.report_from("main", json!({ "generation": 0, "textFocus": false, "focusedView": "timeline" }))?;
    assert_eq!(order(&h).as_deref(), Some("timeline"));
    // A float that is not active reports its sheet focused: the main window's fact stands.
    h.report_from("float-xsheet", json!({ "generation": 0, "textFocus": false, "focusedView": "xsheet" }))?;
    assert_eq!(order(&h).as_deref(), Some("timeline"), "an inactive window's report overrode the active one's");
    // The float becomes active: its fact, at once.
    h.window_focused("float-xsheet");
    assert_eq!(order(&h).as_deref(), Some("xsheet"));
    // Its focus leaves the sheet: no view, the order stays open.
    h.report_from("float-xsheet", json!({ "generation": 0, "textFocus": false, "focusedView": "" }))?;
    assert_eq!(order(&h), None);
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

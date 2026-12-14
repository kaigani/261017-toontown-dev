//! M6 C6.2b fix round (builder), ruling F-102 item 1 (C62B-R1B-01; 05 line 1032: the Motion recording tool's panel):
//! choosing the Motion recording tool, by the person (the palette and its key send `anim.tool.set` as the user) or by an
//! agent, shows the Motion recording panel and announces the arrangement (`workspace.changed`); no undo step; closing
//! the panel leaves the tool chosen; another tool shows nothing.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Invocation, InvokeOptions, Origin};
use tt_registry::Scope;

fn shown(h: &ExecutorHandle) -> bool {
    let panels = ok(h, "window.panel.list", json!({}));
    panels.as_array().unwrap().iter().any(|p| p["panelId"] == "motionRecording" && p["visible"] == true)
}

fn hidden() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "window.panel.set", json!({"panelId": "motionRecording", "visible": false}));
    assert!(!shown(&h), "the panel starts hidden");
    h
}

fn tool_set(h: &ExecutorHandle, origin: &Origin, tool: &str) -> Value {
    let env = h.invoke(Invocation {
        command: "anim.tool.set".to_owned(),
        params: json!({"tool": tool}),
        options: InvokeOptions::default(),
        origin: origin.clone(),
    });
    assert!(env.is_ok(), "{tool}: {env:?}");
    env.result.unwrap()
}

#[test]
fn choosing_the_record_tool_shows_its_panel_by_either_origin() {
    let agent = agent(&[Scope::Read, Scope::Ui]);
    for (who, origin) in [("user", Origin::User), ("agent", agent)] {
        let h = hidden();
        let history = ok(&h, "edit.history.get", json!({}));
        let ev = h.subscribe();
        tool_set(&h, &origin, "record");
        assert!(shown(&h), "{who}: the Motion recording panel is shown");
        assert!(ev.try_iter().any(|e| e.name == "workspace.changed"), "{who}: the arrangement is announced");
        assert_eq!(ok(&h, "edit.history.get", json!({})), history, "{who}: view state, no undo step");
        // Closing the panel does not unchoose the tool.
        ok(&h, "window.panel.set", json!({"panelId": "motionRecording", "visible": false}));
        assert_eq!(ok(&h, "anim.tool.get", json!({}))["tool"], "record", "{who}");
        // Choosing it again (already chosen) shows the panel again.
        tool_set(&h, &origin, "record");
        assert!(shown(&h), "{who}: chosen again, the panel is shown again");
    }
}

#[test]
fn another_tool_shows_no_recording_panel() {
    let h = hidden();
    for tool in ["select", "transform", "rotate", "motion"] {
        tool_set(&h, &Origin::User, tool);
        assert!(!shown(&h), "{tool} leaves the Motion recording panel hidden");
    }
}

//! M5 C5.2b round 1, ruling E-82 item 7 (C52B-R1-02; 04 lines 862 to 863, 1250 to 1256): Previous / Next Element
//! follows the focus, Previous / Next Element in Exposure Sheet does not. The default keys `[` and `]` leave the order
//! open; the key dispatch completes it from the view the window reports holding the keyboard focus (the `focusedView`
//! sensor). `Alt+Shift+,` and `Alt+Shift+.` state `order: "xsheet"`. A direct call keeps spec A's default (`"xsheet"`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
use tt_executor::host::{KeyResolution, ShellReport};

fn focus(h: &ExecutorHandle, view: &str) {
    h.report_shell(ShellReport { focused_view: Some(view.to_owned()), ..ShellReport::default() });
}

/// The command and parameters a key runs, as both the window's and the agents' key dispatch resolve it.
fn resolved(h: &ExecutorHandle, keys: &str) -> (String, Value) {
    match h.resolve_key(keys).unwrap() {
        KeyResolution::Command { command_id, params, .. } => (command_id, params),
        other => panic!("{keys} resolves to {other:?}"),
    }
}

#[test]
fn previous_and_next_element_follow_the_focused_view_and_the_sheet_pair_does_not() {
    let h = fixture();
    for (view, order) in [("timeline", Some("timeline")), ("xsheet", Some("xsheet")), ("", None)] {
        focus(&h, view);
        for (keys, direction) in [("[", "previous"), ("]", "next")] {
            let (command, params) = resolved(&h, keys);
            assert_eq!(command, "element.current.move", "{keys}");
            assert_eq!(params["direction"], direction, "{keys}");
            assert_eq!(params.get("order").and_then(Value::as_str), order, "{keys} with the focus in `{view}`");
        }
        // The sheet's pair states its order whatever the focus.
        for keys in ["Alt+Shift+,", "Alt+Shift+."] {
            assert_eq!(resolved(&h, keys).1["order"], "xsheet", "{keys} with the focus in `{view}`");
        }
    }
    // An unknown view reported is no view.
    focus(&h, "cameraView");
    assert!(resolved(&h, "]").1.get("order").is_none());
}

#[test]
fn the_completed_key_moves_as_the_direct_command_with_that_order_does() {
    for order in ["timeline", "xsheet"] {
        let (hk, hd) = (fixture(), fixture());
        for h in [&hk, &hd] {
            let first =
                ok(h, "element.current.move", json!({"direction": "next", "order": order}))["elementId"].clone();
            assert!(first.is_string());
        }
        focus(&hk, order);
        let (command, params) = resolved(&hk, "]");
        let by_key = ok(&hk, &command, params);
        let direct = ok(&hd, "element.current.move", json!({"direction": "next", "order": order}));
        assert_eq!(by_key, direct, "order {order}");
    }
    // A direct call without an order keeps spec A's default, whatever the focus.
    let (h, d) = (fixture(), fixture());
    focus(&h, "timeline");
    assert_eq!(
        ok(&h, "element.current.move", json!({"direction": "next"})),
        ok(&d, "element.current.move", json!({"direction": "next", "order": "xsheet"}))
    );
}

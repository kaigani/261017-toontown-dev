//! M6 C6.2b fix round, rulings F-88 and F-100 (the interim until the user rules SI-244): an agent's `edit.cutSpecial` in
//! the staging context is refused with `command.disabled` naming `anim.channel.cut`, and nothing is cut; for the user's
//! origin the command stays as it was (the Edit menu's item takes its enabled state from the precheck). In every other
//! context both origins behave alike. For each origin and context the precheck (a dry run) and the handler agree
//! (D-35 per origin).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{Envelope, ExecutorHandle, Invocation, InvokeOptions, Origin};
use tt_registry::Scope;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

fn as_origin(h: &ExecutorHandle, origin: &Origin, params: Value, dry_run: bool) -> Envelope {
    h.invoke(Invocation {
        command: "edit.cutSpecial".to_owned(),
        params,
        options: InvokeOptions { dry_run, ..InvokeOptions::default() },
        origin: origin.clone(),
    })
}

/// Bob selected in every context, and cells 1-2 of Bob in the cell contexts.
fn selected() -> ExecutorHandle {
    let h = fixture();
    for context in ["timeline", "staging", "xsheet"] {
        ok(&h, "edit.selection.set", json!({ "context": context, "ids": [BOB] }));
    }
    h
}

#[test]
fn an_agents_cut_special_in_the_staging_context_is_refused_and_the_users_is_not() {
    let agent = agent(&[Scope::Read, Scope::Edit, Scope::Ui]);
    let user = Origin::User;
    for (who, origin) in [("agent", &agent), ("user", &user)] {
        for context in ["staging", "timeline", "xsheet"] {
            let h = selected();
            if context == "xsheet" {
                ok(&h, "cell.select", json!({ "elementIds": [BOB], "from": 1, "to": 2 }));
            }
            let params = json!({ "context": context });
            let dry = as_origin(&h, origin, params.clone(), true);
            let before = rev(&h);
            let run = as_origin(&h, origin, params, false);
            // The precheck equals the handler for this origin and context.
            assert_eq!(
                dry.error.as_ref().map(|e| e.code.clone()),
                run.error.as_ref().map(|e| e.code.clone()),
                "{who} {context}"
            );
            let refused = who == "agent" && context == "staging";
            if refused {
                let e = run.error.expect("refused");
                assert_eq!(e.code, "command.disabled", "{who} {context}");
                assert!(e.message.contains("anim.channel.cut"), "{}", e.message);
                assert_eq!(e.details["reason"], "useChannelCut");
                assert_eq!(rev(&h), before, "nothing is cut");
            } else {
                assert!(run.error.is_none(), "{who} {context}: {:?}", run.error);
            }
        }
    }
}

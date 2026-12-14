//! Ruling G-11: a palette import reads, parses, checks and decodes its file without holding the document, so a query
//! from the window and from an agent is answered while it does; the import then commits as one step. The import is held
//! inside its file's preparation by a test hook (gated by the file's name, so no other test waits).

#[cfg(feature = "test-hooks")]
use std::time::{Duration, Instant};

use serde_json::json;
use tt_executor::{Invocation, Origin};

use super::support::*;
use crate::common::*;
use crate::support::*;

#[cfg(feature = "test-hooks")]
#[test]
fn queries_are_answered_while_an_import_reads_its_file() {
    let d = dir();
    let source = fixture();
    let file = d.join("held-import.animpal");
    export(&source, &[MAIN], &file);
    let h = fixture();
    // The window's import of a copy (the file's ids are the fixture's own).
    let before = palette_names(&h);
    tt_executor::hooks::gate_import("held-import.animpal");
    let importer = {
        let h = h.clone();
        let path = s(&file);
        std::thread::spawn(move || h.invoke(Invocation::user("colour.palette.import", json!({ "path": path }))))
    };
    assert!(
        tt_executor::hooks::wait_import_entered("held-import.animpal", Duration::from_secs(60)),
        "the import reached its file"
    );
    // While it is held there: the window's query and an agent's query are answered, and see no import yet.
    let t = Instant::now();
    assert_eq!(palette_names(&h), before, "the window's query, before the import");
    let a =
        h.connect_agent(tt_executor::agents::AgentConnect { client: "Reader".into(), ..Default::default() }).unwrap();
    let agent = Origin::Agent { session: a.session_id.clone(), name: a.client.clone(), scopes: a.scopes.clone() };
    let listed = h.invoke(Invocation {
        command: "colour.palette.list".into(),
        params: json!({}),
        options: Default::default(),
        origin: agent,
    });
    assert!(listed.is_ok(), "{listed:?}");
    assert_eq!(listed.result.unwrap()["palettes"].as_array().unwrap().len(), before.len(), "the agent's query");
    assert!(t.elapsed() < Duration::from_secs(10), "answered while the import reads its file: {:?}", t.elapsed());
    tt_executor::hooks::release_import("held-import.animpal");
    let env = importer.join().unwrap();
    assert!(env.is_ok(), "{env:?}");
    assert_eq!(palette_names(&h).len(), before.len() + 1, "the import committed");
    assert_eq!(last_label(&h), "Import Palette");
    let _ = std::fs::remove_dir_all(&d);
}

/// The same file imported inside a batch (prepared by the handler, on the document thread) and directly (prepared on
/// the caller's thread) gives the same palettes, and a dry run imports nothing.
#[test]
fn a_prepared_import_and_an_import_in_a_batch_give_the_same_palettes() {
    let d = dir();
    let source = fixture();
    let file = d.join("both-ways.animpal");
    export(&source, &[MAIN], &file);
    let direct = fixture();
    ok(&direct, "colour.palette.import", json!({ "path": s(&file) }));
    let batched = fixture();
    let env = batch(
        &batched,
        json!({ "label": "import", "steps": [{ "id": "colour.palette.import", "params": { "path": s(&file) } }] }),
    );
    assert!(env.is_ok(), "{env:?}");
    let list = |h: &tt_executor::ExecutorHandle| ok(h, "colour.palette.list", json!({}));
    assert_eq!(list(&direct), list(&batched));
    let dry = fixture();
    let before = list(&dry);
    let r = dry.invoke(Invocation {
        command: "colour.palette.import".into(),
        params: json!({ "path": s(&file) }),
        options: tt_executor::InvokeOptions { dry_run: true, ..Default::default() },
        origin: Origin::User,
    });
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(list(&dry), before, "a dry run imports nothing");
    let _ = std::fs::remove_dir_all(&d);
}

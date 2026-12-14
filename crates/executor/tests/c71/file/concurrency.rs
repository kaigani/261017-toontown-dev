//! Ruling G-11: a palette import reads, parses, checks and decodes its file without holding the document, so a query
//! from the window and from an agent is answered while it does; the import then commits as one step. The import is held
//! inside its file's preparation by a test hook (gated by the file's name, so no other test waits).
//!
//! Ruling G-13 item 4: a prepared file is state outside the document. The handler checks the file's palettes against the
//! document as it is when the handler runs, not as it was during the preparation; two imports of one path at once each
//! import their own preparation; a project closed meanwhile ends the import with nothing kept; and no prepared file
//! outlives its call. (The bound of kept files and the ownership rule: `colour_file::tests` in the crate.)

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

/// Holds an import of `file` (named `name`) inside its preparation; answers the importing thread.
#[cfg(feature = "test-hooks")]
fn held_import(
    h: &tt_executor::ExecutorHandle,
    file: &std::path::Path,
    name: &str,
    params: serde_json::Value,
) -> std::thread::JoinHandle<tt_executor::Envelope> {
    tt_executor::hooks::gate_import(name);
    let importer = {
        let h = h.clone();
        let mut params = params;
        params["path"] = json!(s(file));
        std::thread::spawn(move || h.invoke(Invocation::user("colour.palette.import", params)))
    };
    assert!(tt_executor::hooks::wait_import_entered(name, Duration::from_secs(60)), "the import reached its file");
    importer
}

/// The handler checks against the document as it is then: a palette id absent while the file was prepared and present
/// when the handler runs is a conflict (`onIdConflict: "skip"` leaves it out); the control, with no change meanwhile,
/// imports it.
#[cfg(feature = "test-hooks")]
#[test]
fn an_import_checks_the_document_as_it_is_when_its_handler_runs() {
    let d = dir();
    let file = d.join("changed-under.animpal");
    export(&fixture(), &[MAIN], &file);
    let run = |undo_meanwhile: bool| {
        let h = fixture();
        let main = palette_id(&h, MAIN);
        ok(&h, "colour.palette.delete", json!({ "paletteId": main, "confirm": true }));
        let importer = held_import(&h, &file, "changed-under.animpal", json!({ "onIdConflict": "skip" }));
        // While the file is prepared: the palette with the file's id comes back.
        if undo_meanwhile {
            ok(&h, "edit.undo", json!({}));
        }
        let names = palette_names(&h);
        tt_executor::hooks::release_import("changed-under.animpal");
        let env = importer.join().unwrap();
        assert!(env.is_ok(), "{env:?}");
        assert_eq!(h.prepared_imports_held(), 0, "nothing kept after the call");
        (env.result.unwrap()["paletteIds"].clone(), names, palette_names(&h), main)
    };
    let (ids, before, after, _) = run(true);
    assert_eq!(ids, json!([]), "the id is in use when the handler runs: skipped");
    assert_eq!(after, before);
    let (ids, before, after, main) = run(false);
    assert_eq!(ids, json!([main]), "control: nothing changed meanwhile, the palette is imported with its own id");
    assert_eq!(after.len(), before.len() + 1);
    let _ = std::fs::remove_dir_all(&d);
}

/// Two imports of one path at once: the second runs while the first is held in its preparation; each imports its own
/// preparation (the file is rewritten between them, so the two differ), each as one step, and nothing is kept after.
#[cfg(feature = "test-hooks")]
#[test]
fn the_same_path_imported_twice_at_once_imports_each_calls_own_file() {
    let d = dir();
    let file = d.join("twice.animpal");
    let source = fixture();
    export(&source, &[MAIN], &file);
    let h = fixture();
    let before = palette_names(&h).len();
    let first = held_import(&h, &file, "twice.animpal", json!({}));
    // The second call of the same path is not held: it reads Main and imports it.
    let second = ok(&h, "colour.palette.import", json!({ "path": s(&file) }));
    // The file changes before the first call reads it: it holds Effects now.
    export(&source, &[EFFECTS], &file);
    tt_executor::hooks::release_import("twice.animpal");
    let first = importer_result(first);
    let name_of = |id: &serde_json::Value| ok(&h, "colour.palette.get", json!({ "paletteId": id }))["name"].clone();
    assert!(name_of(&second["paletteIds"][0]).as_str().unwrap().starts_with("Main"), "{second}");
    assert!(name_of(&first["paletteIds"][0]).as_str().unwrap().starts_with("Effects"), "{first}");
    assert_eq!(palette_names(&h).len(), before + 2);
    let labels = history(&h).0;
    assert_eq!(labels.iter().filter(|l| *l == "Import Palette").count(), 2, "one step each: {labels:?}");
    assert_eq!(h.prepared_imports_held(), 0);
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(feature = "test-hooks")]
fn importer_result(t: std::thread::JoinHandle<tt_executor::Envelope>) -> serde_json::Value {
    let env = t.join().unwrap();
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()
}

/// The project closes while an import prepares its file: the handler finds no project and refuses (`project.none`),
/// nothing is imported, and the prepared file is not kept. (The engine itself cannot end while a call is in flight: the
/// call holds a handle, and each call removes its own prepared file when it returns.)
#[cfg(feature = "test-hooks")]
#[test]
fn a_project_closed_while_an_import_prepares_keeps_nothing() {
    let d = dir();
    let file = d.join("closed-under.animpal");
    export(&fixture(), &[MAIN], &file);
    let h = fixture();
    let importer = held_import(&h, &file, "closed-under.animpal", json!({}));
    ok(&h, "project.close", json!({ "onUnsaved": "discard" }));
    tt_executor::hooks::release_import("closed-under.animpal");
    let env = importer.join().unwrap();
    assert!(!env.is_ok(), "{env:?}");
    assert_eq!(env.error.map(|e| e.code), Some("project.none".to_owned()));
    assert_eq!(h.prepared_imports_held(), 0);
    let _ = std::fs::remove_dir_all(&d);
}

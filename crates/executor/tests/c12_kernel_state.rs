//! C1.2 kernel state and liveness: queryable window/panel/workspace state with explicit full-screen `enabled`
//! (readiness bullet 4), the application context, jobs off the document thread, the never-block watchdog, and every
//! declared example run on the fixture project under the watchdog (11 §14.2, §14.6).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation, Status};

#[test]
fn window_and_panel_state_is_queryable_and_settable() {
    let h = fixture();
    let panels = ok(&h, "window.panel.list", json!({}));
    let panels = panels.as_array().unwrap();
    // 01 §5.2's 21 panels and the Activity panel of 11 §6.4, §11 (SI-174).
    assert_eq!(panels.len(), 22, "01 §5.2 panel catalogue and the Activity panel");
    let find = |list: &Value, id: &str| list.as_array().unwrap().iter().find(|p| p["panelId"] == id).cloned().unwrap();
    let list = json!(panels);
    assert_eq!(find(&list, "cameraView")["area"], "central");
    assert_eq!(find(&list, "history")["visible"], false);
    let p = ok(&h, "window.panel.set", json!({ "panelId": "history", "visible": true }));
    assert_eq!((p["visible"].clone(), p["focused"].clone()), (json!(true), json!(true)));
    let p = ok(&h, "window.panel.set", json!({ "panelId": "colour", "floating": true }));
    assert_eq!((p["floating"].clone(), p["visible"].clone()), (json!(true), json!(true)));
    let p = ok(&h, "window.panel.set", json!({ "panelId": "colour", "floating": false }));
    assert_eq!(p["area"], "right", "docking again restores the remembered area");
    ok(&h, "window.panel.set", json!({ "panelId": "history", "visible": false }));
    let p = ok(&h, "window.panel.set", json!({ "panelId": "history", "visible": true }));
    assert_eq!(p["area"], "right");
    let e = err(&h, "window.panel.set", json!({ "panelId": "cameraView", "visible": false }));
    assert_eq!(e.code, "arg.invalid");
    assert_eq!(err(&h, "window.panel.set", json!({ "panelId": "nope" })).code, "window.panelNotFound");
    let l = ok(&h, "window.panel.move", json!({ "panelId": "drawingView", "area": "central" }));
    assert_eq!(l["centralPanel"], "drawingView");
    assert_eq!(ok(&h, "app.state.get", json!({}))["activeView"]["panelId"], "drawingView");
    // Full screen is explicit state with its own arrangement (01 §5.6).
    for enabled in [true, true, false] {
        assert_eq!(ok(&h, "window.fullScreen.set", json!({ "enabled": enabled }))["enabled"], enabled);
        assert_eq!(ok(&h, "app.state.get", json!({}))["fullScreen"], enabled);
    }
    let e = err(&h, "window.fullScreen.set", json!({}));
    assert_eq!(e.code, "arg.missing", "no toggle without a value");
    assert_eq!(ok(&h, "window.floatingPanels.set", json!({ "visible": false }))["visible"], false);
    assert_eq!(ok(&h, "window.sidePanelsExtended.set", json!({ "enabled": false }))["enabled"], false);
    // Toolbars.
    let bars = ok(&h, "window.toolbar.list", json!({}));
    assert_eq!(bars.as_array().unwrap().len(), 6);
    assert!(bars[0]["allowedItems"].as_array().unwrap().contains(&json!("edit.undo")));
    let e = err(&h, "window.toolbar.items.set", json!({ "items": ["not.a.command"] }));
    assert_eq!(e.details["pointer"], "/items/0");
    ok(&h, "window.toolbar.items.set", json!({ "items": ["edit.undo", "separator", "playStop"] }));
    let reset = ok(&h, "window.toolbar.items.reset", json!({}));
    assert_eq!(reset["items"][0], "drawAid.grid.set");
    let bar = ok(&h, "window.toolbar.set", json!({ "toolbarId": "boneTools", "visible": false }));
    assert_eq!(bar["visible"], false);
}

#[test]
fn workspaces_are_kernel_state() {
    let h = fixture();
    let list = ok(&h, "workspace.list", json!({}));
    let names: Vec<&str> = list.as_array().unwrap().iter().map(|w| w["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Default", "Staging", "Drawing", "Focused drawing"]);
    ok(&h, "workspace.select", json!({ "name": "Drawing" }));
    let st = ok(&h, "app.state.get", json!({}));
    assert_eq!(st["workspace"], json!({ "name": "Drawing", "modified": false }));
    assert_eq!(st["activeView"]["panelId"], "drawingView");
    ok(&h, "window.panel.set", json!({ "panelId": "history", "visible": true }));
    assert_eq!(ok(&h, "app.state.get", json!({}))["workspace"]["modified"], true);
    let created = ok(&h, "workspace.create", json!({ "name": "Inking", "position": 1 }));
    assert_eq!(created, json!({ "name": "Inking", "position": 1 }));
    assert_eq!(err(&h, "workspace.create", json!({ "name": "Inking" })).code, "workspace.exists");
    assert_eq!(err(&h, "workspace.create", json!({ "name": "  " })).code, "workspace.nameInvalid");
    assert_eq!(err(&h, "workspace.delete", json!({ "name": "Default" })).code, "workspace.builtIn");
    ok(&h, "workspace.rename", json!({ "name": "Inking", "newName": "Ink" }));
    let stored = ok(&h, "workspace.get", json!({ "name": "Ink" }));
    assert!(
        stored["docks"]["right"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["tabs"].as_array().unwrap().contains(&json!("history")))
    );
    ok(&h, "workspace.delete", json!({ "name": "Ink" }));
    assert_eq!(err(&h, "workspace.get", json!({ "name": "Ink" })).code, "workspace.notFound");
    ok(&h, "workspace.reset", json!({ "name": "Drawing", "select": true }));
    assert_eq!(ok(&h, "app.state.get", json!({}))["workspace"]["modified"], false);
    let layout = ok(&h, "workspace.get", json!({}));
    let applied = ok(&h, "workspace.layout.set", json!({ "layout": layout }));
    assert_eq!(applied, layout);
    let mut bad = layout.clone();
    bad["centralPanel"] = json!("timeline");
    assert_eq!(err(&h, "workspace.layout.set", json!({ "layout": bad })).details["pointer"], "/layout/centralPanel");
    let mut extra = layout;
    extra["surprise"] = json!(1);
    assert_eq!(err(&h, "workspace.layout.set", json!({ "layout": extra })).code, "arg.unknown");
}

#[test]
fn the_application_context_follows_commands() {
    let h = fixture();
    let st = ok(&h, "app.state.get", json!({}));
    assert_eq!(st["frame"], 1);
    let len = st["scene"]["frameCount"].as_u64().unwrap();
    assert_eq!(ok(&h, "app.frame.move", json!({ "direction": "next", "count": 3 }))["frame"], 4.min(len));
    assert_eq!(ok(&h, "app.frame.move", json!({ "direction": "previous", "count": 99 }))["frame"], 1);
    let e = err(&h, "app.frame.set", json!({ "frame": len + 1 }));
    assert_eq!(e.details["allowed"]["maximum"], len);
    let next = ok(&h, "app.currentElement.move", json!({ "direction": "next", "order": "timeline" }));
    assert_ne!(next["elementId"], st["element"]["id"]);
    ok(&h, "app.currentElement.set", json!({ "elementId": st["element"]["id"] }));
    assert_eq!(ok(&h, "app.state.get", json!({}))["element"]["id"], st["element"]["id"]);
    // Focus-aware editing: `auto` follows the focused panel.
    ok(&h, "window.panel.set", json!({ "panelId": "timeline", "visible": true, "focus": true }));
    assert_eq!(ok(&h, "edit.selectAll", json!({}))["context"], "timeline");
    ok(&h, "window.panel.set", json!({ "panelId": "library", "visible": true, "focus": true }));
    assert_eq!(ok(&h, "edit.selection.get", json!({}))["context"], "library");
    let e = err(&h, "edit.selection.set", json!({ "context": "drawing", "ids": [st["element"]["id"]] }));
    assert_eq!(e.code, "ref.wrongType");
    // Dirty-project quit (01 §11.2 rule 3): an unsaved project refuses to quit unless told.
    let e = err(&h, "app.quit", json!({}));
    assert_eq!(e.code, "project.unsavedChanges");
    assert_eq!(e.details["projectDirty"], true);
    // `save` needs a location (01 §12.1 rule 3: `project.pathRequired`); a discarding quit closes the project.
    assert_eq!(err(&h, "app.quit", json!({ "onUnsaved": "save" })).code, "project.pathRequired");
    assert_eq!(ok(&h, "app.quit", json!({ "onUnsaved": "discard" }))["quitting"], true);
    assert_eq!(err(&h, "doc.state.get", json!({})).code, "project.none");
}

#[test]
fn jobs_run_off_the_document_thread() {
    let h = fixture();
    let events = h.subscribe();
    // The job runs until the test lets it go: what the document thread answers while a caller waits is judged by order,
    // not by a clock (M7 ruling G-69 item 2). A Windows CI runner once took 1,916 ms for the answer below against a
    // bound of 250 ms (run 52809834970), where a 300 ms job had been waited for; that figure alone cannot tell a
    // blocked document thread from a stalled runner. Here a blocked thread could not answer before the job ends.
    let (release, held) = std::sync::mpsc::channel::<()>();
    let started = h
        .jobs()
        .submit("test.job", "user", move |p| {
            p.report(0.5, "half");
            let _ = held.recv_timeout(Duration::from_secs(60));
            Ok(json!({ "done": true }))
        })
        .unwrap();
    let waiter = {
        let h = h.clone();
        let id = started.clone();
        std::thread::spawn(move || run(&h, "job.wait", json!({ "jobId": id, "timeoutMs": 60_000 })))
    };
    // While a caller waits, the document thread answers others, and the job is still held when it does.
    std::thread::sleep(Duration::from_millis(30));
    let t = Instant::now();
    assert!(run(&h, "app.state.get", json!({})).is_ok());
    // The receipt, with a bound for a slow runner: an answer, not a wait for the job (which is held for 60 s).
    crate::common::timing::record("c12_kernel_state.rs:154", t.elapsed(), Duration::from_secs(10));
    assert!(t.elapsed() < Duration::from_secs(10), "the document thread is not blocked by job.wait");
    let jobs = ok(&h, "job.list", json!({}));
    let state = jobs.as_array().and_then(|a| a.iter().find(|j| j["jobId"] == started)).map(|j| j["state"].clone());
    assert_eq!(state, Some(json!("running")), "answered while the waited job still runs: {jobs}");
    release.send(()).unwrap();
    let env = waiter.join().unwrap();
    assert!(env.is_ok(), "{:?}", env.error);
    assert_eq!(env.result.as_ref().unwrap()["state"], "succeeded");
    assert_eq!(env.result.as_ref().unwrap()["result"]["done"], true);
    let slow = h.jobs().submit("test.slow", "user", |p| {
        while !p.cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(json!({}))
    });
    let slow = slow.unwrap();
    let env = run(&h, "job.wait", json!({ "jobId": slow, "timeoutMs": 20 }));
    assert_eq!(env.result.as_ref().unwrap()["timedOut"], true);
    ok(&h, "job.cancel", json!({ "jobId": slow }));
    let env = run(&h, "job.wait", json!({ "jobId": slow, "timeoutMs": 5000 }));
    assert_eq!(env.result.as_ref().unwrap()["state"], "cancelled");
    let all = ok(&h, "job.list", json!({}));
    assert_eq!(all.as_array().unwrap().len(), 2);
    assert_eq!(err(&h, "job.wait", json!({ "jobId": "job-99" })).code, "job.notFound");
    let names: Vec<String> = events.try_iter().map(|e| e.name).collect();
    assert!(names.iter().any(|n| n == "job.progress"), "{names:?}");
    assert_eq!(names.iter().filter(|n| *n == "job.finished").count(), 2, "{names:?}");
}

#[test]
fn the_watchdog_answers_within_its_budget() {
    // A tiny budget and a slow query: the caller gets `command.timeout` in time; the document thread finishes the
    // query and answers the next call.
    // Opening the fixture is itself bound by the 1 ms budget; on a loaded machine it may time out (the document
    // thread still completes it), so it is retried until it answers in time or the earlier open is seen to be done.
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_millis(1) }).unwrap();
    let mut opened = false;
    for _ in 0..200 {
        let env = h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false);
        match env.error {
            None => {
                opened = true;
                break;
            }
            // A previous attempt that timed out has completed meanwhile: the untitled fixture is open (and modified).
            Some(e) if e.code == "project.unsavedChanges" => {
                opened = true;
                break;
            }
            Some(e) => assert_eq!(e.code, "command.timeout", "{e:?}"),
        }
    }
    // Setup only: the fixture is open (possibly by an attempt that finished after its caller timed out). What the test
    // proves is below: every caller invocation returns within 500 ms, and a 1 ms budget yields `command.timeout`.
    assert!(opened, "setup: the fixture project is installed (an open may complete after its caller timed out)");
    let mut timed_out = false;
    for _ in 0..50 {
        let t = Instant::now();
        // A 2048-pixel drawing render: well over 1 ms on every runner. (M2 C2.3 round 2 used a whole-project export,
        // which the macOS runner finished inside 1 ms in round 3.)
        let env = h.invoke(Invocation::user(
            "draw.drawing.render",
            json!({ "drawingId": "drawingBank:#1/drawing:#1", "width": 2048,
                    "region": {"x": -60, "y": -60, "width": 170, "height": 170} }),
        ));
        crate::common::timing::record("c12_kernel_state.rs:215", t.elapsed(), Duration::from_millis(500));
        assert!(t.elapsed() < Duration::from_millis(500));
        if env.error.as_ref().is_some_and(|e| e.code == "command.timeout") {
            timed_out = true;
            assert_eq!(env.error.unwrap().details["budgetMs"], 1);
            break;
        }
    }
    assert!(timed_out, "a 1 ms budget times out a 2048-pixel render");
}

/// The state every example expects: one checkpoint, a user workspace, a job, undo and redo steps.
fn prepared() -> ExecutorHandle {
    let h = fixture();
    edits(&h);
    h
}

fn edits(h: &ExecutorHandle) {
    let scene = first(h, "scene");
    ok(h, "checkpoint.create", json!({ "name": "before-walk" }));
    ok(h, "doc.object.patch", json!({ "targets": [scene], "props": { "meta": { "p": 1 } } }));
    ok(h, "doc.object.patch", json!({ "targets": [scene], "props": { "meta": { "p": 2 } } }));
    ok(h, "edit.undo", json!({}));
    ok(h, "workspace.create", json!({ "name": "Inking" }));
    h.jobs().submit("test.job", "user", |_| Ok(json!({}))).unwrap();
}

/// Commands whose examples work with files (C1.3): they run on the fixture saved as a package with its embedded sound,
/// with a backup `bk_1a2b3c4d`, recovery data `rc_1a2b3c4d`, `Short.animpkg` and a `media` folder in a temporary folder
/// that stands for the examples' `/tmp`.
fn with_files(id: &str) -> bool {
    [
        "project.",
        "doc.asset.",
        "doc.blob.",
        "doc.package.",
        "agent.",
        "draw.vectorize.",
        "render.range.",
        // M4 C4.1: keymap and workspace files.
        "keymap.export",
        "keymap.import",
        "workspace.export",
        "workspace.import",
        // M7 C7.1: the palette file examples write and read `/tmp/main.animpal`.
        "colour.palette.export",
        "colour.palette.import",
        // M7 C7.2: the preset file examples write and read `/tmp/shakes.json`.
        "fx.preset.export",
        "fx.preset.import",
        // M8 C8.1a: the sound examples read `/tmp/line.wav`, `/tmp/line-take2.wav` and the embedded `line1.wav`.
        "sound.asset.",
        "sound.import",
        "sound.placement.add",
        "sound.waveform.get",
        "sound.silence.list",
        "sound.play",
    ]
    .iter()
    .any(|p| id.starts_with(p))
}

fn wait_job(h: &ExecutorHandle, started: &Value) {
    let r = ok(h, "job.wait", json!({ "jobId": started["jobId"], "timeoutMs": 60_000 }));
    let rec = if r.get("record").is_some() { r["record"].clone() } else { r };
    assert_eq!(rec["state"], "succeeded", "{rec}");
}

fn prepared_with_files(id: &str, dir: &std::path::Path) -> ExecutorHandle {
    use tt_persist::container::{BlobData, Blobs};
    let doc = tt_model::fixture::sample_document(1).unwrap();
    let mut blobs = Blobs::default();
    blobs.insert(
        "media/as_01K742SG0G5HPQ0RBF5X4DSR0W.wav".into(),
        // M8 C8.1a: a sound the sound examples decode; zero bytes for the others, as before.
        BlobData::Bytes(std::sync::Arc::new(if id.starts_with("sound.") { line_wav(2) } else { vec![0; 352_844] })),
    );
    let preserved = tt_persist::load::Preserved::default();
    let input = tt_persist::save::SaveInput {
        doc: &doc,
        preserved: &preserved,
        blobs: &blobs,
        session: None,
        saved_at: "2026-10-01T09:00:00Z".into(),
    };
    let sample = dir.join("Sample.animpkg");
    tt_persist::save::save_package(&sample, &input, None).unwrap();
    std::fs::copy(&sample, dir.join("Short.animpkg")).unwrap();
    std::fs::create_dir_all(dir.join("media")).unwrap();
    let user = tt_persist::settings::UserDirs::under(&dir.join("user"));
    let project_id = doc.project().id().to_string();
    if id.starts_with("sound.") {
        std::fs::write(dir.join("line.wav"), line_wav(2)).unwrap();
        std::fs::write(dir.join("line-take2.wav"), line_wav(1)).unwrap();
    }
    // Only the files an example uses are made (file creation is slow on CI runners).
    if id.starts_with("draw.vectorize.") {
        // The E2 line art (M2 C2.4) as the examples' `/tmp/lineart.png`.
        let art =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vectorize/e2-lineart.png");
        std::fs::copy(art, dir.join("lineart.png")).unwrap();
    }
    if id.starts_with("project.backup.") {
        let backups = user.backups.join(&project_id);
        std::fs::create_dir_all(&backups).unwrap();
        std::fs::copy(&sample, backups.join("20261001T090000Z.animpkg")).unwrap();
        let index = json!({ "format": "toontown-backups", "formatVersion": "1.0", "backups": [{
            "backupId": "bk_1a2b3c4d", "originalPath": sample.to_string_lossy(), "projectName": "Sample",
            "savedAt": "2026-10-01T09:00:00Z", "documentRev": 1, "sizeBytes": 1, "file": "20261001T090000Z.animpkg" }] });
        std::fs::write(backups.join("backup.json"), serde_json::to_vec(&index).unwrap()).unwrap();
    }
    if id.starts_with("project.recovery.") {
        let info = tt_persist::recovery::RecoveryInfo {
            recovery_id: "rc_1a2b3c4d".into(),
            project_id,
            project_name: "Sample".into(),
            original_path: Some(sample.to_string_lossy().into_owned()),
            saved_at: "2026-10-01T09:00:00Z".into(),
            document_rev: 1,
            app_version: "0.1.0".into(),
            process_id: 0,
            host: String::new(),
            heartbeat_at: "2026-10-01T09:00:00Z".into(),
        };
        tt_persist::recovery::write(&user.recovery, &info, &input).unwrap();
    }
    let h = tt_executor::ExecutorHandle::spawn_with_options(tt_executor::ExecutorOptions {
        config: ExecutorConfig { budget: Duration::from_secs(60) },
        persist: tt_executor::PersistOptions {
            user_dirs: Some(user),
            maintenance: tt_executor::Maintenance { tick: Duration::ZERO, ..Default::default() },
            ..Default::default()
        },
    })
    .unwrap();
    wait_job(&h, &ok(&h, "project.open", json!({ "path": sample.to_string_lossy() })));
    edits(&h);
    // M4 C4.1: the files the keymap and workspace import examples read.
    if id == "keymap.import" {
        let file = json!({ "format": "toontown-keymap", "formatVersion": "1.0", "baseSet": "default",
            "bindings": [{ "commandId": "project.save", "keys": "F2", "context": "global" }] });
        std::fs::write(dir.join("keymap.json"), serde_json::to_vec(&file).unwrap()).unwrap();
    }
    // M7 C7.1: the palette file the import example reads, written by the export command.
    if id == "colour.palette.import" {
        let path = dir.join("main.animpal");
        ok(&h, "colour.palette.export", json!({ "paletteIds": ["palette:\"Main\""], "path": path.to_string_lossy() }));
    }
    if id == "fx.preset.import" {
        let path = dir.join("shakes.json");
        ok(&h, "fx.preset.export", json!({ "presetIds": ["builtin.shake.small"], "path": path.to_string_lossy() }));
    }
    if id == "workspace.import" {
        let layout = ok(&h, "workspace.get", json!({ "name": "Drawing" }));
        let file =
            json!({ "format": "toontown-workspace", "formatVersion": "1.0", "name": "Drawing", "layout": layout });
        std::fs::write(dir.join("drawing.ttworkspace"), serde_json::to_vec(&file).unwrap()).unwrap();
    }
    // Examples that replace the open project run on a saved one.
    if matches!(
        id,
        "project.close" | "project.create" | "project.open" | "project.backup.open" | "project.recovery.open"
    ) {
        wait_job(&h, &ok(&h, "project.save", json!({})));
    }
    h
}

/// Maps the examples' `/tmp/…` paths into `dir`.
fn map_tmp(v: &mut Value, dir: &std::path::Path) {
    match v {
        Value::String(s) if s.starts_with("/tmp/") => *s = dir.join(&s["/tmp/".len()..]).to_string_lossy().into_owned(),
        Value::Array(a) => a.iter_mut().for_each(|x| map_tmp(x, dir)),
        Value::Object(m) => m.values_mut().for_each(|x| map_tmp(x, dir)),
        _ => {}
    }
}

/// `agent.*` examples (C1.4) name a session `a1` and a confirmation `cf_1`: an agent session is connected and a
/// confirmable call of it (an overwriting Save As) leaves a pending confirmation; the placeholders become their ids.
fn agent_placeholders(h: &ExecutorHandle, dir: &std::path::Path, params: &mut Value) {
    let a = h
        .connect_agent(tt_executor::agents::AgentConnect { client: "Example agent".into(), ..Default::default() })
        .unwrap();
    let origin =
        tt_executor::Origin::Agent { session: a.session_id.clone(), name: a.client.clone(), scopes: a.scopes.clone() };
    let env = h.invoke(tt_executor::Invocation {
        command: "project.saveAs".into(),
        params: json!({ "path": dir.join("Short.animpkg").to_string_lossy(), "onExists": "overwrite" }),
        options: Default::default(),
        origin,
    });
    assert_eq!(env.status, Status::NeedsConfirmation, "{env:?}");
    let token = env.result.unwrap()["confirmToken"].as_str().unwrap().to_owned();
    fn walk(v: &mut Value, map: &[(&str, &str)]) {
        match v {
            Value::String(s) => {
                if let Some((_, to)) = map.iter().find(|(from, _)| s == from) {
                    *s = (*to).to_owned();
                }
            }
            Value::Array(x) => x.iter_mut().for_each(|y| walk(y, map)),
            Value::Object(m) => m.values_mut().for_each(|y| walk(y, map)),
            _ => {}
        }
    }
    walk(params, &[("a1", &a.session_id), ("cf_1", &token)]);
}

/// What the `fx.*` examples name beyond the fixture's own effects (M7 C7.2): `Window` with `Shape` in its mask, and the
/// preset `user.0`.
fn effects_for(h: &ExecutorHandle, id: &str) {
    match id {
        "fx.paramElement.remove" => {
            let window = ok(h, "fx.create", json!({ "type": "clipping", "name": "Window" }));
            let shape = ok(h, "element.create", json!({ "type": "drawing", "name": "Shape" }));
            ok(
                h,
                "fx.paramElement.add",
                json!({ "effectId": window["effectIds"][0], "slot": "mask", "elementIds": shape["elementIds"] }),
            );
        }
        // The sample's blocks are empty, so that its pictures are of its other elements.
        "fx.particles.get" | "fx.simulation.run" => {
            let snow = "scene:\"Intro\"/element:\"Snow\"";
            let first = ok(h, "fx.block.get", json!({ "effectId": snow, "frame": 1 }));
            ok(h, "fx.block.set", json!({ "blockId": first["id"], "values": { "maxParticles": 400 } }));
        }
        "fx.preset.rename" | "fx.preset.delete" => {
            let body = json!({ "effectType": "blur", "dynamic": { "radius": { "value": 3 } } });
            ok(h, "fx.preset.create", json!({ "name": "Haze", "body": body }));
        }
        _ => {}
    }
}

/// The clipboard a paste example expects (paste examples paste cells of `Bob`).
fn clipboard_for(h: &ExecutorHandle, id: &str) {
    effects_for(h, id);
    // M5 C5.2a: the static light table's examples name items `lt1` and `lt2` (two drawings of Bob sent first), and
    // the bare `xsheet.lightTable.add` sends the drawings of the selected cells.
    if id == "xsheet.lightTable.add" {
        ok(h, "cell.select", json!({ "elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 2 }));
    }
    if matches!(id, "xsheet.lightTable.move" | "xsheet.lightTable.remove" | "xsheet.lightTable.set") {
        let bob = "scene:\"Intro\"/element:\"Bob\"";
        ok(
            h,
            "xsheet.lightTable.add",
            json!({ "items": [{ "elementId": bob, "frame": 1 }, { "elementId": bob, "frame": 5 }] }),
        );
    }
    if id == "cell.clipboard.apply" {
        ok(h, "cell.clipboard.set", json!({ "elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 8 }));
    }
    // M6 C6.3a: the skin.remove example takes Bob out of the Rig's skin, so Bob is put in it first.
    if id == "anim.skeleton.skin.remove" {
        ok(
            h,
            "anim.skeleton.skin.add",
            json!({ "skeletonId": "scene:\"Intro\"/element:\"Rig\"", "elementIds": ["scene:\"Intro\"/element:\"Bob\""] }),
        );
    }
    // M8 C8.1a: the sound element editor's close and state examples act on an editor open on `Dialogue`.
    if matches!(id, "sound.editor.close" | "sound.editor.state.set") {
        ok(h, "sound.editor.open", json!({ "elementId": "scene:\"Intro\"/element:\"Dialogue\"" }));
    }
    if id == "anim.camera.delete" {
        // A scene keeps at least one camera (05 §12.1): the example deletes a second one.
        ok(h, "anim.camera.create", json!({ "name": "Wide" }));
    }
    // M6 C6.2a (design note 8): the motion point and channel pastes paste what a copy put on the clipboard.
    if id == "anim.point.paste" {
        ok(
            h,
            "anim.point.copy",
            json!({ "pointId": "scene:\"Intro\"/element:\"Bob\"/channel:\"position\"/key:\"24\"" }),
        );
    }
    if id == "anim.channel.paste" {
        ok(h, "anim.channel.copy", json!({ "nodeId": "scene:\"Intro\"/element:\"Bob\"", "channels": ["rotation"] }));
    }
    if matches!(id, "edit.paste" | "edit.pasteSpecial" | "edit.pasteAsNewElement") {
        ok(h, "edit.copy", json!({ "context": "xsheet", "objectIds": ["scene:#1/element:\"Bob\"/cell:#1"] }));
    }
}

/// Ruling D-56 (correcting D-51): the worked examples' answers stay under 1 MiB, a measurement of the examples, not a
/// cap on answers (the spec's own limits govern those: 11 §6.5, `doc.blob.get` `maxBytes`). An answer reaches the client
/// inside a tool result (a text summary and the structured envelope), so the bound leaves room for that wrapper.
const ANSWER_CAP: usize = (1 << 20) - 8 * 1024;

/// The curves and constants that differ between two states of a document without an `anim.changed` that names them, as
/// `element name: channel` (05 §19.4). An element that came or went is the element events'.
fn unannounced(
    was: Option<&tt_model::document::Document>,
    now: Option<&tt_model::document::Document>,
    rx: &std::sync::mpsc::Receiver<tt_executor::Event>,
) -> Vec<String> {
    let said: Vec<Value> = rx.try_iter().filter(|e| e.name == "anim.changed").map(|e| e.payload).collect();
    let (Some(was), Some(now)) = (was, now) else { return Vec::new() };
    let mut out = Vec::new();
    for a in now.elements() {
        let Some(b) = was.element(a.id()) else { continue };
        let names = |list: &str, v: &str| {
            said.iter().any(|p| p[list].as_array().is_some_and(|l| l.iter().any(|x| x.as_str() == Some(v))))
        };
        let (old, new) = (b.channels().clone().unwrap_or_default(), a.channels().clone().unwrap_or_default());
        let mut changed: Vec<&str> =
            old.keys().chain(new.keys()).filter(|c| old.get(*c) != new.get(*c)).map(String::as_str).collect();
        let (old_bone, new_bone) = (b.bone().as_ref(), a.bone().as_ref());
        let loops = |e: &tt_model::entities::element::Element| (*e.loops(), *e.loop_type(), *e.cycle_length());
        // A parameter that took or lost its curve is named by the curve.
        let params = old.keys().eq(new.keys()) && b.params() != a.params();
        let constants = [
            (params, "params"),
            (b.camera() != a.camera(), "camera"),
            (old_bone.map(|x| &x.rest) != new_bone.map(|x| &x.rest), "bone.rest"),
            (old_bone.map(|x| &x.influence) != new_bone.map(|x| &x.influence), "bone.influence"),
            (b.skeleton() != a.skeleton(), "skeleton"),
            (b.transform().as_ref().map(|t| t.offset) != a.transform().as_ref().map(|t| t.offset), "transform"),
            (b.transform().as_ref().map(|t| t.lock_depth) != a.transform().as_ref().map(|t| t.lock_depth), "options"),
            (loops(b) != loops(a), "loop"),
        ];
        changed.extend(constants.iter().filter(|c| c.0).map(|c| c.1));
        changed.retain(|c| !(names("nodeIds", a.id().as_str()) && names("channels", c)));
        out.extend(changed.iter().map(|c| format!("{}: {c}", a.name())));
    }
    out
}

#[test]
fn every_example_runs_on_the_fixture_under_the_watchdog() {
    let registry = tt_executor::registry().unwrap();
    let envelope_schema = tt_registry::schema_of::<tt_executor::Envelope>();
    let mut schema_checked = 0;
    let mut ran = 0;
    let mut failures = Vec::new();
    // D-56's measurement: the largest answer of every command's example, and of every job example's final record.
    let mut largest: (usize, String) = (0, String::new());
    let mut measure = |what: String, bytes: usize, failures: &mut Vec<String>| {
        if bytes > largest.0 {
            largest = (bytes, what.clone());
        }
        if bytes > ANSWER_CAP {
            failures.push(format!("{what}: {bytes} bytes, over the {ANSWER_CAP}-byte bound on the examples (D-56)"));
        }
    };
    for e in registry.entries() {
        let Some(c) = e.command else { continue };
        for ex in c.decl.examples {
            let dir = std::env::temp_dir().join(format!("tt-examples-{}", tt_persist::fsx::random_token(6)));
            let files = with_files(e.id()) && !matches!(e.status(), tt_registry::Status::NotImplemented { .. });
            let h = if files {
                std::fs::create_dir_all(&dir).unwrap();
                prepared_with_files(e.id(), &dir)
            } else {
                prepared()
            };
            clipboard_for(&h, e.id());
            let mut params: Value = serde_json::from_str(ex.params).unwrap();
            if files {
                map_tmp(&mut params, &dir);
            }
            if e.id().starts_with("agent.") {
                agent_placeholders(&h, &dir, &mut params);
            }
            let (was, rx) = (h.snapshot().unwrap(), h.subscribe());
            let t = Instant::now();
            let env = h.invoke(Invocation::user(e.id(), params));
            crate::common::timing::record("c12_kernel_state.rs:439", t.elapsed(), Duration::from_secs(30));
            assert!(t.elapsed() < Duration::from_secs(30), "{}: `{}` took {:?}", e.id(), ex.title, t.elapsed());
            measure(
                format!("{} example `{}`", e.id(), ex.title),
                serde_json::to_string(&env).unwrap().len(),
                &mut failures,
            );
            let code = env.error.as_ref().map(|x| x.code.clone());
            match (e.spec.kind, e.status()) {
                (tt_registry::Kind::Event, _) => assert_eq!(code.as_deref(), Some("command.disabled"), "{}", e.id()),
                (_, tt_registry::Status::NotImplemented { owner }) => {
                    assert_eq!(code.as_deref(), Some("command.notImplemented"), "{}: {:?}", e.id(), env.error);
                    assert_eq!(env.error.unwrap().details["milestone"], owner);
                }
                _ => {
                    if env.status != Status::Ok {
                        failures.push(format!("{} example `{}` failed: {:?}", e.id(), ex.title, env.error));
                    } else {
                        // Ruling G-40 item 2: whatever a command did to an element's curves or constants, its events say.
                        let silent = unannounced(was.as_ref(), h.snapshot().unwrap().as_ref(), &rx);
                        if !silent.is_empty() {
                            failures.push(format!("{} example `{}`: changed in silence: {silent:?}", e.id(), ex.title));
                        }
                        // C1.4 r2 (CI schema-failure adjudication): every successful example's result matches its
                        // declared result schema and the envelope its schema, on every OS (portable paths above);
                        // a job example must finish `succeeded` (the job table checks its final result against
                        // `x-jobResult`, C12-R1-13).
                        let v = env.result.clone().unwrap_or(Value::Null);
                        for (what, schema, value) in [
                            ("result", e.result_schema(), v.clone()),
                            ("envelope", envelope_schema.clone(), serde_json::to_value(&env).unwrap()),
                        ] {
                            let validator = jsonschema::options()
                                .with_draft(jsonschema::Draft::Draft202012)
                                .build(&schema)
                                .unwrap();
                            let errors: Vec<String> = validator.iter_errors(&value).map(|x| x.to_string()).collect();
                            if !errors.is_empty() {
                                failures.push(format!("{} example `{}`: {what} schema: {errors:?}", e.id(), ex.title));
                            }
                        }
                        if e.spec.kind == tt_registry::Kind::Job
                            && let Some(job) = v.get("jobId").and_then(Value::as_str).filter(|j| *j != "dryRun")
                        {
                            let rec = h.jobs().wait(job, Duration::from_secs(30)).map(|(r, _)| r);
                            if let Ok(r) = &rec {
                                let what = format!("{} example `{}` job record", e.id(), ex.title);
                                measure(what, serde_json::to_string(r).unwrap().len(), &mut failures);
                            }
                            match rec {
                                Ok(r) if r.state == tt_executor::JobState::Succeeded => schema_checked += 1,
                                other => failures.push(format!("{} example `{}`: job {other:?}", e.id(), ex.title)),
                            }
                        } else {
                            schema_checked += 1;
                        }
                    }
                }
            }
            ran += 1;
            if files {
                drop(h);
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}",
        failures.join(
            "
"
        )
    );
    println!("examples run: {ran}; successful results schema-checked: {schema_checked}");
    println!("largest answer (D-51): {} bytes, {}", largest.0, largest.1);
    assert!(ran >= 140, "examples: {ran}");
}

#[test]
fn every_generated_declaration_answers_with_its_owner() {
    let registry = tt_executor::registry().unwrap();
    let h = fixture();
    let mut n = 0;
    for c in tt_registry::declared::DECLARED {
        let e = registry.get(c.decl.id).unwrap();
        assert!(std::ptr::eq(e.command.unwrap(), c), "{}: the generated declaration is attached", e.id());
        let params: Value = serde_json::from_str(c.decl.examples[0].params).unwrap();
        let env = h.invoke(Invocation::user(e.id(), params));
        let err = env.error.unwrap();
        if e.spec.kind == tt_registry::Kind::Event {
            assert_eq!(err.code, "command.disabled", "{}", e.id());
        } else {
            assert_eq!(err.code, "command.notImplemented", "{}: {err:?}", e.id());
            assert_eq!(err.details["milestone"], json!(tt_registry::owner_of(e.id())));
        }
        n += 1;
    }
    println!("generated declarations: {n}");
    // A floor against an empty table: the count falls as checkpoints implement declared commands (599 after M2 C2.4
    // implemented `draw.vectorize.*`, 498 after M3 C3.2 implemented its `anim.*`, 383 after M5 C5.1a, 280 after
    // M7 C7.1a, 192 after M8 C8.1a).
    assert!(n > 120, "{n}");
}

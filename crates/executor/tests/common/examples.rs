//! The fixture state every declared example expects (copied from `c12_kernel_state.rs`, whose runner stays
//! unchanged): one checkpoint, a user workspace, a job, undo and redo steps; file-based examples run on the fixture
//! saved as a package in a temporary folder that stands for the examples' `/tmp`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test helpers")]

use std::time::Duration;

use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Status};

use super::common::*;

pub fn prepared() -> ExecutorHandle {
    let h = fixture();
    edits(&h);
    h
}

pub fn edits(h: &ExecutorHandle) {
    let scene = first(h, "scene");
    ok(h, "checkpoint.create", json!({ "name": "before-walk" }));
    ok(h, "doc.object.patch", json!({ "targets": [scene], "props": { "meta": { "p": 1 } } }));
    ok(h, "doc.object.patch", json!({ "targets": [scene], "props": { "meta": { "p": 2 } } }));
    ok(h, "edit.undo", json!({}));
    ok(h, "workspace.create", json!({ "name": "Inking" }));
    // Finished before any example runs: the retained results of `job.*` show it succeeded, and a slow runner must not
    // reach `job.cancel` while it is still running (macOS, run 43231502361).
    let job = h.jobs().submit("test.job", "user", |_| Ok(json!({}))).unwrap();
    h.jobs().wait(&job, std::time::Duration::from_secs(30)).unwrap();
}

/// Commands whose examples work with files (C1.3): they run on the fixture saved as a package with its embedded sound,
/// with a backup `bk_1a2b3c4d`, recovery data `rc_1a2b3c4d`, `Short.animpkg` and a `media` folder in a temporary folder
/// that stands for the examples' `/tmp`.
pub fn with_files(id: &str) -> bool {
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

pub fn wait_job(h: &ExecutorHandle, started: &Value) {
    let r = ok(h, "job.wait", json!({ "jobId": started["jobId"], "timeoutMs": 60_000 }));
    let rec = if r.get("record").is_some() { r["record"].clone() } else { r };
    assert_eq!(rec["state"], "succeeded", "{rec}");
}

pub fn prepared_with_files(id: &str, dir: &std::path::Path) -> ExecutorHandle {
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
pub fn map_tmp(v: &mut Value, dir: &std::path::Path) {
    match v {
        Value::String(s) if s.starts_with("/tmp/") => *s = dir.join(&s["/tmp/".len()..]).to_string_lossy().into_owned(),
        Value::Array(a) => a.iter_mut().for_each(|x| map_tmp(x, dir)),
        Value::Object(m) => m.values_mut().for_each(|x| map_tmp(x, dir)),
        _ => {}
    }
}

/// `agent.*` examples (C1.4) name a session `a1` and a confirmation `cf_1`: an agent session is connected and a
/// confirmable call of it (an overwriting Save As) leaves a pending confirmation; the placeholders become their ids.
pub fn agent_placeholders(h: &ExecutorHandle, dir: &std::path::Path, params: &mut Value) {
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
pub fn effects_for(h: &ExecutorHandle, id: &str) {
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
pub fn clipboard_for(h: &ExecutorHandle, id: &str) {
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
    if id == "cell.clipboard.apply" {
        ok(h, "cell.clipboard.set", json!({ "elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 8 }));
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

#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;
use tt_audio::output::CaptureOut;

struct Temp(std::path::PathBuf);
impl Temp {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("tt-r2-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn hour_warning_refuses_then_allow_large_accepts() {
    let temp = Temp::new("large");
    let h = fixture();
    let path = temp.0.join("hour-plus.wav");
    let frames = 8000_u32 * 3601;
    let mut bytes = line_wav(1)[..44].to_vec();
    bytes[4..8].copy_from_slice(&(frames + 36).to_le_bytes());
    bytes[24..28].copy_from_slice(&8000_u32.to_le_bytes());
    bytes[28..32].copy_from_slice(&8000_u32.to_le_bytes());
    bytes[32..34].copy_from_slice(&1_u16.to_le_bytes());
    bytes[34..36].copy_from_slice(&8_u16.to_le_bytes());
    bytes[40..44].copy_from_slice(&frames.to_le_bytes());
    bytes.resize(frames as usize + 44, 128);
    std::fs::write(&path, bytes).unwrap();
    let before = ok(&h, "sound.asset.list", json!({}));
    let revision = rev(&h);
    assert_eq!(err(&h, "sound.import", json!({"path":path})).code, "sound.tooLarge");
    assert_eq!(rev(&h), revision);
    assert_eq!(ok(&h, "sound.asset.list", json!({})), before);
    let accepted = ok(&h, "sound.import", json!({"path":path,"allowLarge":true}));
    assert_eq!(accepted["durationSec"], 3601.0);
}

#[cfg(windows)]
#[test]
fn unreadable_existing_file_refuses_without_document_effect() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = Temp::new("unreadable");
    let h = fixture();
    let path = temp.0.join("locked.wav");
    std::fs::write(&path, line_wav(1)).unwrap();
    let locked = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let before = ok(&h, "sound.asset.list", json!({}));
    let revision = rev(&h);
    let failure = err(&h, "sound.import", json!({"path":path}));
    drop(locked);
    assert_eq!(failure.code, "sound.importFailed");
    assert_eq!(rev(&h), revision);
    assert_eq!(ok(&h, "sound.asset.list", json!({})), before);
}

#[test]
fn missing_blob_relink_same_other_and_undo() {
    let temp = Temp::new("missing");
    let h = fixture();
    let path = temp.0.join("source.wav");
    std::fs::write(&path, line_wav(1)).unwrap();
    let r = ok(&h, "sound.import", json!({"path":path,"frame":5}));
    let placement = json!({"placementId":r["placementId"]});
    let original = ok(&h, "sound.placement.get", placement.clone());
    let entry = get(&h, r["assetId"].as_str().unwrap())["entry"].as_str().unwrap().to_owned();
    let folder = temp.0.join("project");
    let export = ok(&h, "doc.package.export", json!({"path":folder,"form":"folder"}));
    ok(&h, "job.wait", json!({"jobId":export["jobId"],"timeoutMs":60000}));
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    std::fs::remove_file(folder.join(entry)).unwrap();
    let fresh = fixture();
    ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
    let events = fresh.subscribe();
    let opened = ok(&fresh, "project.open", json!({"path":folder}));
    ok(&fresh, "job.wait", json!({"jobId":opened["jobId"],"timeoutMs":60000}));
    let missing = ok(&fresh, "sound.placement.get", placement.clone());
    assert_eq!(missing["missing"], true);
    for key in ["startFrame", "stopFrame", "inPoint", "outPoint", "loops"] {
        assert_eq!(missing[key], original[key]);
    }
    let c = CaptureOut::default();
    fresh.set_audio_out(Box::new(c.clone())).unwrap();
    ok(&fresh, "sound.play", json!({"placementId":r["placementId"]}));
    fresh.sound_feed_now();
    assert!(c.seen().samples(0, 7200).iter().all(|v| *v == 0.0));
    ok(&fresh, "sound.play", json!({"placementId":r["placementId"]}));
    let count =
        events.try_iter().filter(|e| e.name == "sound.asset.missing" && e.payload["assetId"] == r["assetId"]).count();
    assert_eq!(count, 1);
    let same = temp.0.join("same.wav");
    std::fs::write(&same, line_wav(1)).unwrap();
    ok(&fresh, "sound.asset.relink", json!({"assetId":r["assetId"],"path":same}));
    assert_eq!(ok(&fresh, "sound.placement.get", placement.clone())["missing"], false);
    ok(&fresh, "edit.undo", json!({}));
    let undone = ok(&fresh, "sound.placement.get", placement.clone());
    ok(&fresh, "sound.play", json!({"placementId":r["placementId"]}));
    fresh.sound_feed_now();
    let audible = c.seen().samples(0, 7200).iter().any(|v| *v != 0.0);
    assert_eq!(
        (undone["missing"].as_bool(), audible),
        (Some(true), false),
        "undo restores missing status and silent playback"
    );
    std::fs::write(&path, line_wav(2)).unwrap();
    ok(&fresh, "sound.asset.relink", json!({"assetId":r["assetId"],"path":path}));
    let changed = ok(&fresh, "sound.placement.get", placement.clone());
    assert_eq!(changed["startFrame"], original["startFrame"]);
    assert_eq!(changed["stopFrame"], original["stopFrame"]);
    ok(&fresh, "edit.undo", json!({}));
    ok(&fresh, "edit.redo", json!({}));
    assert_eq!(ok(&fresh, "sound.placement.get", placement), changed);
    ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
}

fn render_hash(h: &tt_executor::ExecutorHandle) -> String {
    let c = CaptureOut::default();
    h.set_audio_out(Box::new(c.clone())).unwrap();
    ok(h, "sound.play", json!({"fromFrame":1,"toFrame":4}));
    h.sound_feed_now();
    let bytes: Vec<_> = c.seen().samples(0, 7200).iter().flat_map(|v| v.to_le_bytes()).collect();
    tt_persist::fsx::sha256(&bytes)
}

#[test]
fn forty_rows_valid_type_unknown_and_document_roundtrip() {
    let temp = Temp::new("commands");
    let path = temp.0.join("own.wav");
    std::fs::write(&path, line_wav(1)).unwrap();
    let names = [
        "asset.get",
        "asset.import",
        "asset.list",
        "asset.missing",
        "asset.probe",
        "asset.relink",
        "editor.close",
        "editor.open",
        "editor.state.get",
        "editor.state.set",
        "element.changed",
        "element.streamed.set",
        "envelope.clear",
        "envelope.get",
        "envelope.point.add",
        "envelope.point.move",
        "envelope.point.remove",
        "envelope.set",
        "fade.apply",
        "import",
        "placement.add",
        "placement.get",
        "placement.list",
        "placement.move",
        "placement.remove",
        "placement.set",
        "placement.split",
        "placement.trim",
        "play",
        "playback.set",
        "range.delete",
        "range.select",
        "recent.list",
        "scrubbing.set",
        "settings.get",
        "silence.list",
        "stop",
        "waveform.get",
        "waveform.ready",
        "waveforms.set",
    ];
    for suffix in names {
        let h = fixture();
        let r = ok(&h, "sound.import", json!({"path":path,"frame":1}));
        let p = r["placementId"].clone();
        let e = r["elementId"].clone();
        let a = r["assetId"].clone();
        ok(&h, "sound.envelope.set", json!({"placementId":p,"points":[{"time":0,"level":0.2},{"time":1,"level":0.8}]}));
        if suffix.starts_with("editor.") && suffix != "editor.open" {
            ok(&h, "sound.editor.open", json!({"elementId":e}));
        }
        let params = match suffix {
            "asset.get" => json!({"assetId":a}),
            "asset.import" | "asset.probe" => json!({"path":path}),
            "asset.relink" => json!({"assetId":a,"path":path}),
            "editor.open" => json!({"elementId":e}),
            "editor.close" => json!({"commit":false}),
            "editor.state.set" => json!({"zoom":63}),
            "element.streamed.set" => json!({"elementId":e,"enabled":true}),
            "envelope.point.add" => json!({"placementId":p,"time":0.5,"level":0.5}),
            "envelope.point.move" => json!({"placementId":p,"index":0,"level":0.3}),
            "envelope.point.remove" => json!({"placementId":p,"index":0}),
            "envelope.set" => json!({"placementId":p,"points":[{"time":0,"level":0.6}]}),
            "fade.apply" => json!({"placementId":p,"type":"in","inDuration":0.2}),
            "import" => json!({"path":path,"frame":200}),
            "placement.add" => json!({"elementId":e,"assetId":a,"frame":200}),
            "placement.list" => json!({"elementId":e}),
            "placement.move" => json!({"placementId":p,"startFrame":200}),
            "placement.set" => json!({"placementId":p,"volume":-31}),
            "placement.split" => json!({"placementId":p,"frame":10}),
            "placement.trim" => json!({"placementId":p,"inPoint":0.1}),
            "playback.set" | "scrubbing.set" | "waveforms.set" => json!({"enabled":false}),
            "range.delete" => json!({"elementId":e,"startFrame":4,"endFrame":6}),
            "range.select" | "placement.get" | "placement.remove" | "envelope.clear" | "envelope.get" | "play"
            | "silence.list" | "waveform.get" => json!({"placementId":p}),
            _ => json!({}),
        };
        let command = format!("sound.{suffix}");
        let event = ["asset.missing", "element.changed", "waveform.ready"].contains(&suffix);
        let revision = rev(&h);
        let history = ok(&h, "edit.history.get", json!({}));
        let before = (ok(&h, "sound.placement.list", json!({})), ok(&h, "sound.asset.list", json!({})));
        let events = h.subscribe();
        let mut wrong = params.clone();
        if let Some(key) = params.as_object().unwrap().keys().next() {
            wrong[key] = json!([]);
        } else {
            wrong = json!([]);
        }
        let bad = run(&h, &command, wrong);
        assert!(!bad.is_ok(), "{command} accepted array");
        assert_eq!(rev(&h), revision);
        assert!(!events.try_iter().any(|event| event.name == "sound.element.changed"));
        if let Some(key) = ["placementId", "elementId", "assetId"].into_iter().find(|k| params.get(*k).is_some()) {
            let mut unknown = params.clone();
            unknown[key] = json!("unknown-r2");
            assert!(!run(&h, &command, unknown).is_ok(), "{command} unknown id");
            assert_eq!(rev(&h), revision);
        }
        assert_eq!(ok(&h, "edit.history.get", json!({})), history);
        assert!(!events.try_iter().any(|event| event.name == "sound.element.changed"));
        let result = run(&h, &command, params.clone());
        if event {
            assert!(!result.is_ok());
            continue;
        }
        assert!(result.is_ok(), "{command}: {result:?}");
        if rev(&h) != revision {
            let state = || (ok(&h, "sound.placement.list", json!({})), ok(&h, "sound.asset.list", json!({})));
            let after = state();
            ok(&h, "edit.undo", json!({}));
            assert_eq!(state(), before, "{command} undo");
            ok(&h, "edit.redo", json!({}));
            assert_eq!(state(), after, "{command} roundtrip");
        }
        if [
            "asset.import",
            "asset.relink",
            "element.streamed.set",
            "envelope.clear",
            "envelope.point.move",
            "envelope.set",
            "placement.move",
            "placement.set",
            "placement.trim",
        ]
        .contains(&suffix)
        {
            let revision = rev(&h);
            let history = ok(&h, "edit.history.get", json!({}));
            let events = h.subscribe();
            ok(&h, &command, params);
            assert_eq!(rev(&h), revision, "{command} no-op revision");
            assert_eq!(ok(&h, "edit.history.get", json!({})), history, "{command} no-op history");
            assert!(!events.try_iter().any(|event| event.name == "sound.element.changed"), "{command} no-op event");
        }
    }
}

#[test]
fn reopened_mix_child() {
    let Ok(root) = std::env::var("TT_R2_MIX_ROOT") else { return };
    let root = std::path::PathBuf::from(root);
    let h = tt_executor::ExecutorHandle::spawn_with_options(tt_executor::ExecutorOptions {
        config: tt_executor::ExecutorConfig::default(),
        persist: tt_executor::PersistOptions {
            user_dirs: Some(tt_persist::settings::UserDirs::under(&root.join("user"))),
            ..Default::default()
        },
    })
    .unwrap();
    let opened = ok(&h, "project.open", json!({"path":root.join("mix.animpkg")}));
    ok(&h, "job.wait", json!({"jobId":opened["jobId"],"timeoutMs":60000}));
    std::fs::write(root.join("hash.txt"), render_hash(&h)).unwrap();
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
}

#[test]
fn mix_hash_across_processes_and_missing_corrupt_cache() {
    let root = std::env::temp_dir().join(format!("tt-r2-process-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let h = fixture();
    for (n, rate) in [44100_u32, 22050, 48000].into_iter().enumerate() {
        let mut bytes = line_wav(n as i32 + 1);
        bytes[24..28].copy_from_slice(&rate.to_le_bytes());
        bytes[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
        let path = root.join(format!("source-{n}.wav"));
        std::fs::write(&path, bytes).unwrap();
        let e = ok(&h, "element.create", json!({"type":"sound"}))["elementIds"][0].clone();
        ok(&h, "sound.import", json!({"path":path,"elementId":e,"frame":1}));
    }
    let saved = ok(&h, "project.saveAs", json!({"path":root.join("mix.animpkg")}));
    ok(&h, "job.wait", json!({"jobId":saved["jobId"],"timeoutMs":60000}));
    let expected = render_hash(&h);
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    let child = || {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["reopened_mix_child", "--exact", "--nocapture"])
            .env("TT_R2_MIX_ROOT", &root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(std::fs::read_to_string(root.join("hash.txt")).unwrap(), expected);
    };
    child();
    let cache = root.join("user/Cache/pcm");
    let pcm: Vec<_> = std::fs::read_dir(&cache)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|s| s == "ttpcm"))
        .collect();
    assert!(pcm.len() >= 3);
    std::fs::remove_file(&pcm[0]).unwrap();
    std::fs::OpenOptions::new().write(true).open(&pcm[1]).unwrap().set_len(17).unwrap();
    child();
    assert!(pcm[0].exists());
    assert!(std::fs::metadata(&pcm[1]).unwrap().len() > 17);
}

#[test]
fn one_shot_arbitration_and_matched_stop() {
    let h = fixture();
    let c = CaptureOut::default();
    h.set_audio_out(Box::new(c.clone())).unwrap();
    // The fixture's missing sound is replaced by bytes authored by this test helper.
    let dir = std::env::temp_dir().join(format!("tt-r2-cases-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir.clone());
    let path = dir.join("own.wav");
    std::fs::write(&path, line_wav(1)).unwrap();
    let r = ok(&h, "sound.import", json!({"path":path,"frame":1}));
    let first = ok(&h, "sound.play", json!({"assetId":r["assetId"],"loop":true}));
    h.sound_feed_now();
    assert!(!c.seen().blocks.is_empty());
    let second = ok(&h, "sound.play", json!({"placementId":r["placementId"],"loop":true}));
    assert_ne!(first["playbackId"], second["playbackId"]);
    ok(&h, "sound.stop", json!({"playbackId":first["playbackId"]}));
    c.set_position(12000);
    h.sound_feed_now();
    assert!(c.seen().queued_end() > 12000);
    ok(&h, "sound.stop", json!({"playbackId":second["playbackId"]}));
    let end = c.seen().queued_end();
    c.set_position(24000);
    h.sound_feed_now();
    assert_eq!(c.seen().queued_end(), end);
    ok(&h, "sound.play", json!({"assetId":r["assetId"],"loop":true}));
    ok(&h, "playback.forceRate.set", json!({"enabled":true}));
    ok(&h, "playback.start", json!({"fromFrame":1}));
    let before = c.seen().queued_end();
    ok(&h, "sound.stop", json!({"all":true}));
    c.set_position(30000);
    h.sound_feed_now();
    assert!(c.seen().queued_end() > before);
    ok(&h, "playback.stop", json!({}));
}

#[test]
fn relink_other_content_and_undo_restore_record() {
    let h = fixture();
    let dir = std::env::temp_dir().join(format!("tt-r2-relink-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir.clone());
    let path = dir.join("own.wav");
    std::fs::write(&path, line_wav(1)).unwrap();
    let r = ok(&h, "sound.import", json!({"path":path,"frame":1}));
    let params = json!({"placementId":r["placementId"]});
    let before = ok(&h, "sound.placement.get", params.clone());
    let waveform = json!({"placementId":r["placementId"],"startFrame":10,"endFrame":12});
    let original = ok(&h, "sound.waveform.get", waveform.clone());
    std::fs::write(&path, line_wav(2)).unwrap();
    ok(&h, "sound.asset.relink", json!({"assetId":r["assetId"],"path":path}));
    let changed = ok(&h, "sound.waveform.get", waveform.clone());
    assert_ne!(original["frames"], changed["frames"]);
    assert_eq!(ok(&h, "sound.placement.get", params.clone()), before);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(ok(&h, "sound.placement.get", params), before);
    assert_eq!(ok(&h, "sound.waveform.get", waveform)["frames"], original["frames"]);
}

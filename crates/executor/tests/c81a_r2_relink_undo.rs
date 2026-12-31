//! C81A-R2-01 (ruling H-24): a relink of a missing sound asset undone leaves it missing and silent, in every answer that
//! reports it, after a redo it sounds again, and a project written after the undo opens with the asset still missing.
//! The session's decoded sounds and the per-user cache are found by content, so they must never make an asset audible
//! whose bytes the document does not hold.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;
use common::*;
use serde_json::{Value, json};
use tt_audio::output::CaptureOut;
use tt_executor::ExecutorHandle;

struct Temp(std::path::PathBuf);
impl Temp {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("tt-r2fix-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes the project to a folder and opens it in a fresh handle.
fn write_and_reopen(h: &ExecutorHandle, folder: &std::path::Path) -> ExecutorHandle {
    let export = ok(h, "doc.package.export", json!({"path": folder, "form": "folder"}));
    ok(h, "job.wait", json!({"jobId": export["jobId"], "timeoutMs": 60000}));
    let fresh = fixture();
    ok(&fresh, "project.close", json!({"onUnsaved": "discard"}));
    let opened = ok(&fresh, "project.open", json!({"path": folder}));
    ok(&fresh, "job.wait", json!({"jobId": opened["jobId"], "timeoutMs": 60000}));
    fresh
}

/// Whether the placement sounds: one shot of it fed now.
fn audible(h: &ExecutorHandle, placement: &Value) -> bool {
    let c = CaptureOut::default();
    h.set_audio_out(Box::new(c.clone())).unwrap();
    ok(h, "sound.play", placement.clone());
    h.sound_feed_now();
    let heard = c.seen().samples(0, 7200).iter().any(|v| *v != 0.0);
    ok(h, "sound.stop", json!({"all": true}));
    heard
}

#[test]
fn an_undone_relink_to_the_same_content_is_missing_everywhere_and_a_redo_sounds_again() {
    let temp = Temp::new("undo");
    let h = fixture();
    let path = temp.0.join("source.wav");
    std::fs::write(&path, line_wav(1)).unwrap();
    let r = ok(&h, "sound.import", json!({"path": path, "frame": 5}));
    let asset = r["assetId"].as_str().unwrap().to_owned();
    let placement = json!({"placementId": r["placementId"]});
    let entry = get(&h, &asset)["entry"].as_str().unwrap().to_owned();
    let first = temp.0.join("first");
    let missing_now = write_and_reopen(&h, &first);
    ok(&h, "project.close", json!({"onUnsaved": "discard"}));
    ok(&missing_now, "project.close", json!({"onUnsaved": "discard"}));
    std::fs::remove_file(first.join(&entry)).unwrap();
    let fresh = fixture();
    ok(&fresh, "project.close", json!({"onUnsaved": "discard"}));
    let opened = ok(&fresh, "project.open", json!({"path": first}));
    ok(&fresh, "job.wait", json!({"jobId": opened["jobId"], "timeoutMs": 60000}));
    let asset_missing = |h: &ExecutorHandle| ok(h, "sound.asset.get", json!({"assetId": asset}))["missing"].clone();
    assert_eq!(asset_missing(&fresh), true);

    let same = temp.0.join("same.wav");
    std::fs::write(&same, line_wav(1)).unwrap();
    ok(&fresh, "sound.asset.relink", json!({"assetId": asset, "path": same}));
    assert_eq!(asset_missing(&fresh), false);
    assert!(audible(&fresh, &placement), "relinked: it sounds");

    ok(&fresh, "edit.undo", json!({}));
    assert_eq!(asset_missing(&fresh), true, "undone: sound.asset.get reports it missing");
    assert_eq!(ok(&fresh, "sound.placement.get", placement.clone())["missing"], true);
    let listed = ok(&fresh, "sound.asset.list", json!({"missingOnly": true}));
    assert!(
        listed["assets"].as_array().unwrap().iter().any(|a| a["assetId"] == asset.as_str()),
        "undone: the missing-only list holds it: {listed}"
    );
    assert!(!audible(&fresh, &placement), "undone: silent");

    // Written after the undo, the project opens with the asset missing: the session agreed with the document.
    let second = temp.0.join("second");
    let reopened = write_and_reopen(&fresh, &second);
    assert_eq!(asset_missing(&reopened), true, "written after the undo and opened again: still missing");
    ok(&reopened, "project.close", json!({"onUnsaved": "discard"}));

    ok(&fresh, "edit.redo", json!({}));
    assert_eq!(asset_missing(&fresh), false, "redone: present again");
    assert!(audible(&fresh, &placement), "redone: it sounds again");
    ok(&fresh, "project.close", json!({"onUnsaved": "discard"}));
}

#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
#![allow(dead_code, reason = "shared fixture helpers")]
mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use tt_audio::output::CaptureOut;
use tt_executor::ExecutorHandle;

const RATE: f64 = 23.976;
/// 150 ms at 48 kHz: what the feeder keeps queued.
const AHEAD: u64 = 7_200;

/// A folder of the test's own, deleted when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        // Ruling H-26: Windows' clock moves in 100 ns ticks, so two folders made in one process at once had one name, and
        // one test's Drop removed the other's folder; a counter of the process's folders keeps each name its own.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let k = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("tt-c81a-{tag}-{}-{n}-{k}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Sample `i` of the test sound.
fn sample(i: u64) -> i16 {
    (((i % 200) as i32 - 100) * 100) as i16
}

/// The test sound as the mixer reads it.
fn value(i: u64) -> f32 {
    f32::from(sample(i)) / 32768.0
}

/// A 48 kHz mono 16-bit WAV of `frames` samples of the test sound, scaled by `scale`.
fn wav(frames: u64, scale: f32) -> Vec<u8> {
    let data: Vec<u8> = (0..frames).flat_map(|i| ((f32::from(sample(i)) * scale) as i16).to_le_bytes()).collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&48_000u32.to_le_bytes());
    out.extend_from_slice(&96_000u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// The first mix sample of frame `f`.
fn frame_start(f: u32) -> u64 {
    (f64::from(f - 1) / RATE * 48_000.0).floor() as u64
}

fn codes(env: &tt_executor::Envelope) -> Vec<String> {
    env.warnings.iter().map(|w| w.code.clone()).collect()
}

/// A fixture with a 3 s sound imported at frame 1 of the current scene on a new element: `(handle, folder, import)`.
fn with_sound() -> (ExecutorHandle, Folder, Value) {
    let h = fixture();
    let f = Folder::new("scene");
    let path = f.file("tone.wav", &wav(144_000, 1.0));
    let r = ok(&h, "sound.import", json!({ "path": path, "frame": 1 }));
    (h, f, r)
}

fn on_capture(h: &ExecutorHandle) -> CaptureOut {
    let c = CaptureOut::default();
    h.set_audio_out(Box::new(c.clone())).unwrap();
    c
}

fn frame_now(h: &ExecutorHandle) -> u64 {
    ok(h, "playback.state.get", json!({}))["frame"].as_u64().unwrap()
}

/// Waits (bounded) until the current frame is `want`; the frame seen last.
fn wait_frame(h: &ExecutorHandle, want: u64) -> u64 {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let f = frame_now(h);
        if f == want || Instant::now() > until {
            return f;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn assert_samples(c: &CaptureOut, at: u64, n: usize, expect: impl Fn(u64) -> f32, what: &str) {
    let got = c.seen().samples(at, n);
    for k in 0..n {
        let e = expect(k as u64);
        assert_eq!((got[2 * k], got[2 * k + 1]), (e, e), "{what}: stream frame {}", at + k as u64);
    }
}

#[test]
fn reuse_unique_names_and_undo_redo() {
    let h = fixture();
    let f = Folder::new("review-import");
    let a = f.file("a.wav", &wav(4800, 1.0));
    let b = f.file("b.wav", &wav(4800, 1.0));
    let first = ok(&h, "sound.asset.import", json!({"path":a}));
    let reused = ok(&h, "sound.asset.import", json!({"path":b}));
    assert_eq!(reused["assetId"], first["assetId"]);
    assert_eq!(reused["reusedAsset"], true);
    f.file("a.wav", &wav(4800, 0.5));
    let other = ok(&h, "sound.asset.import", json!({"path":a}));
    assert_ne!(first["assetId"], other["assetId"]);
    let get = |id: &Value| ok(&h, "sound.asset.get", json!({"assetId":id}));
    assert_ne!(get(&first["assetId"])["name"], get(&other["assetId"])["name"]);
    let before = get(&other["assetId"]);
    ok(&h, "edit.undo", json!({}));
    ok(&h, "edit.redo", json!({}));
    assert_eq!(get(&other["assetId"]), before);
}

#[test]
fn refused_import_has_no_document_effect() {
    let h = fixture();
    let f = Folder::new("review-refusal");
    let before = ok(&h, "sound.asset.list", json!({}));
    let rev = rev(&h);
    for (path, code) in [
        (f.file("junk.wav", b"not audio"), "sound.formatUnsupported"),
        (f.0.join("absent.wav").to_string_lossy().into_owned(), "sound.fileNotFound"),
    ] {
        assert_eq!(err(&h, "sound.import", json!({"path":path})).code, code);
        assert_eq!(ok(&h, "sound.asset.list", json!({})), before);
        assert_eq!(common::rev(&h), rev);
    }
}

#[test]
fn editor_commit_undo_redo_records() {
    let (h, _f, r) = with_sound();
    let get = || ok(&h, "sound.placement.get", json!({"placementId":r["placementId"]}));
    let before = get();
    ok(&h, "sound.editor.open", json!({"elementId":r["elementId"]}));
    ok(&h, "sound.placement.set", json!({"placementId":r["placementId"],"volume":-37,"loops":2}));
    let changed = get();
    assert_ne!(before, changed);
    ok(&h, "sound.editor.close", json!({"commit":true}));
    ok(&h, "edit.undo", json!({}));
    assert_eq!(get(), before);
    ok(&h, "edit.redo", json!({}));
    assert_eq!(get(), changed);
}

#[test]
fn seeded_three_hundred_edits_with_reopen() {
    let (h, f, r) = with_sound();
    let mut seed = 0xc81a1234_u64;
    for step in 1..=300 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let p = r["placementId"].clone();
        match (seed >> 32) % 6 {
            0 => {
                ok(&h, "sound.placement.set", json!({"placementId":p,"volume":((seed>>40)%101) as i32-50}));
            }
            1 => {
                ok(
                    &h,
                    "sound.envelope.set",
                    json!({"placementId":p,"points":[{"time":0,"level":0.25},{"time":1,"level":0.75}]}),
                );
            }
            2 => {
                ok(&h, "sound.envelope.clear", json!({"placementId":p}));
            }
            3 => {
                ok(&h, "sound.fade.apply", json!({"placementId":p,"type":"inOut","inDuration":0.1,"outDuration":0.2}));
            }
            4 => {
                ok(&h, "sound.editor.open", json!({"elementId":r["elementId"]}));
                ok(&h, "sound.placement.set", json!({"placementId":p,"volume":-12}));
                ok(&h, "sound.editor.close", json!({"commit":step%2==0}));
            }
            _ => {
                let e = run(&h, "edit.undo", json!({}));
                assert!(e.is_ok());
                let e = run(&h, "edit.redo", json!({}));
                assert!(e.is_ok());
            }
        }
        if step % 75 == 0 {
            let args = json!({"elementId":r["elementId"],"startFrame":1,"endFrame":3});
            let before = ok(&h, "sound.waveform.get", args.clone());
            let path = f.0.join("walk.animpkg").to_string_lossy().into_owned();
            let saved = ok(&h, "project.saveAs", json!({"path":path,"onExists":"overwrite"}));
            if let Some(id) = saved["jobId"].as_str() {
                ok(&h, "job.wait", json!({"jobId":id,"timeoutMs":60000}));
            }
            let fresh = fixture();
            ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
            let opened = ok(&fresh, "project.open", json!({"path":path}));
            if let Some(id) = opened["jobId"].as_str() {
                ok(&fresh, "job.wait", json!({"jobId":id,"timeoutMs":60000}));
            }
            let after = ok(&fresh, "sound.waveform.get", args);
            assert_eq!(before["frames"], after["frames"], "step {step}");
            ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
        }
    }
}

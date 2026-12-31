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
fn waveform_placement_element_scene_agree_with_hand_samples() {
    let (h, _f, r) = with_sound();
    ok(&h, "sound.placement.set", json!({"placementId":r["placementId"],"volume":-50}));
    let n = (48000.0 / RATE).floor() as u64;
    let values: Vec<f64> = (0..n).map(|i| f64::from(value(i) * 0.5)).collect();
    let rms = (values.iter().map(|s| s * s).sum::<f64>() / n as f64).sqrt();
    let peak = values.iter().map(|s| s.abs()).fold(0.0, f64::max);
    for target in [json!({"placementId":r["placementId"]}), json!({"elementId":r["elementId"]}), json!({})] {
        let mut args = target;
        args["startFrame"] = json!(1);
        args["endFrame"] = json!(1);
        let out = ok(&h, "sound.waveform.get", args);
        let rec = &out["frames"][0];
        assert!((rec["rmsDb"].as_f64().unwrap() - 20.0 * rms.log10()).abs() < 1e-6, "{out}");
        assert!((rec["peakDb"].as_f64().unwrap() - 20.0 * peak.log10()).abs() < 1e-6, "{out}");
        assert_eq!(rec["silent"], false);
    }
}

#[test]
fn asset_silence_exact_interval() {
    let h = fixture();
    let f = Folder::new("review-silence");
    let mut bytes = wav(48000, 0.0);
    let loud = wav(48000, 1.0);
    bytes.extend_from_slice(&loud[44..]);
    bytes[4..8].copy_from_slice(&192036_u32.to_le_bytes());
    bytes[40..44].copy_from_slice(&192000_u32.to_le_bytes());
    let a = ok(&h, "sound.asset.import", json!({"path":f.file("pause.wav",&bytes)}));
    let out = ok(&h, "sound.silence.list", json!({"assetId":a["assetId"]}));
    assert_eq!(out["silences"][0]["startTime"], 0.0);
    assert_eq!(out["silences"][0]["endTime"], 1.0);
    assert_eq!(out["speech"][0]["startTime"], 1.0);
    assert_eq!(out["speech"][0]["endTime"], 2.0);
}

#[test]
fn hidden_disabled_muted_locked_audible() {
    let (h, _f, r) = with_sound();
    let read = || ok(&h, "sound.waveform.get", json!({"startFrame":1,"endFrame":1}))["frames"][0].clone();
    let audible = read();
    assert_eq!(audible["silent"], false);
    ok(&h, "element.lock.set", json!({"elementIds":[r["elementId"]],"locked":true}));
    assert_eq!(read(), audible);
    for scope in ["scene", "xsheet"] {
        ok(&h, "element.visibility.set", json!({"elementIds":[r["elementId"]],"scope":scope,"visible":false}));
        assert_eq!(read()["silent"], true);
        ok(&h, "element.visibility.set", json!({"elementIds":[r["elementId"]],"scope":scope,"visible":true}));
        assert_eq!(read(), audible);
    }
}

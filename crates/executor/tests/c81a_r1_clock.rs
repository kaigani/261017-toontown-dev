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
fn commit_cut_and_one_shot_deleted_placement() {
    let (h, _f, r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "playback.forceRate.set", json!({"enabled":true}));
    ok(&h, "playback.start", json!({"fromFrame":1}));
    h.sound_feed_now();
    c.set_position(1200);
    ok(&h, "sound.placement.set", json!({"placementId":r["placementId"],"volume":-50}));
    h.sound_feed_now();
    assert_samples(&c, 3100, 20, |i| value(3100 + i), "before 40ms cut");
    assert_samples(&c, 3120, 100, |i| value(3120 + i) * 0.5, "after 40ms cut");
    ok(&h, "playback.stop", json!({}));
    ok(&h, "sound.play", json!({"placementId":r["placementId"],"loop":true}));
    h.sound_feed_now();
    ok(&h, "sound.placement.remove", json!({"placementId":r["placementId"]}));
    h.sound_feed_now();
    assert_samples(&c, 3120, 100, |_| 0.0, "deleted placement silent after edit lead");
    ok(&h, "sound.stop", json!({"all":true}));
}

#[test]
fn device_clock_exact_positions_and_mute() {
    let (h, _f, _r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "playback.forceRate.set", json!({"enabled":true}));
    ok(&h, "playback.start", json!({"fromFrame":1}));
    for pos in [4800, 24000, 48000, 96000] {
        c.set_position(pos);
        let expected = 1 + (pos as f64 / 48000.0 * RATE).floor() as u64;
        assert_eq!(wait_frame(&h, expected), expected);
    }
    ok(&h, "playback.stop", json!({}));
    let fresh = on_capture(&h);
    ok(&h, "sound.playback.set", json!({"enabled":false}));
    ok(&h, "playback.start", json!({}));
    h.sound_feed_now();
    assert!(fresh.seen().blocks.is_empty());
    ok(&h, "playback.stop", json!({}));
}

#[test]
fn scrub_pending_newest_and_playback_switch() {
    let (h, _f, _r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "sound.scrubbing.set", json!({"enabled":true}));
    for frame in [2, 3, 4] {
        ok(&h, "timeline.currentFrame.set", json!({"frame":frame}));
    }
    let end = (48000.0 / RATE).floor() as u64;
    let n = (2.0 * 48000.0 / RATE).floor() as u64 - end;
    assert_eq!(
        c.seen().queued_end(),
        n + ((4.0 * 48000.0 / RATE).floor() as u64 - (3.0 * 48000.0 / RATE).floor() as u64)
    );
    assert_samples(&c, n + 240, 300, |i| value(frame_start(4) + 240 + i), "newest pending slice");
    ok(&h, "sound.playback.set", json!({"enabled":false}));
    let before = c.seen().queued_end();
    ok(&h, "timeline.currentFrame.set", json!({"frame":5}));
    assert_eq!(c.seen().queued_end(), before);
}

#[test]
fn lagging_picture_repositions_with_fades() {
    let (h, _f, _r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "playback.forceRate.set", json!({"enabled":false}));
    ok(&h, "playback.start", json!({"fromFrame":1}));
    // An outstanding presentation holds the shown frame while the device advances.
    h.report_shell(tt_executor::host::ShellReport { presented_frame: Some(0), ..Default::default() });
    let frame = frame_now(&h) as u32;
    c.set_position(48000);
    h.sound_feed_now();
    h.report_shell(tt_executor::host::ShellReport { presented_frame: Some(frame), ..Default::default() });
    let cut = 48000 + 1920;
    let until = Instant::now() + Duration::from_secs(2);
    while (!c.seen().flushes.contains(&cut) || c.seen().queued_end() < 55200) && Instant::now() < until {
        std::thread::yield_now();
    }
    let seen = c.seen();
    assert!(seen.flushes.contains(&cut));
    let old = seen.samples(cut, 240);
    for i in [0_usize, 60, 120, 239] {
        let gain = (0.5 - 0.5 * (std::f64::consts::PI * (239 - i) as f64 / 239.0).cos()) as f32;
        // The design fixes a raised cosine, but does not fix the discrete phase.
        assert!(
            (old[2 * i] - value(cut + i as u64) * gain).abs() < 0.002,
            "i={i}, actual={}, expected={}, flushes={:?}, frame={frame}",
            old[2 * i],
            value(cut + i as u64) * gain,
            seen.flushes
        );
    }
    let new = seen.samples(cut + 480, 100);
    for i in 0..100 {
        assert!((new[2 * i] - value(frame_start(frame) + 2400 + i as u64)).abs() < 1e-6, "frame {frame}, sample {i}");
    }
    ok(&h, "playback.stop", json!({}));
}

#[test]
fn playback_range_wraps_at_sample_boundary() {
    let (h, _f, _r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "playback.forceRate.set", json!({"enabled":true}));
    ok(&h, "playback.range.set", json!({"start":10,"end":20}));
    ok(&h, "playback.loop.set", json!({"enabled":true}));
    ok(&h, "playback.start", json!({"fromFrame":10}));
    let lo = frame_start(10);
    let length = frame_start(21) - lo;
    c.set_position(length - 100);
    h.sound_feed_now();
    assert_samples(&c, length - 50, 150, |i| value(lo + (length - 50 + i) % length), "range loop wrap");
    ok(&h, "playback.stop", json!({}));
}

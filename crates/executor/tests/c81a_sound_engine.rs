//! M8 C8.1a (design note 1, `reviews/M8-design-audio-engine.md`): sound files imported, de-duplicated, relinked and
//! read by number in the executor, and the audio output with the capture device standing for the host's (D-45: no
//! device in CI, no wall clock in a result). Each test writes its sounds into a folder of its own and deletes it.
//!
//! The sample's scene runs at 23.976 fps, so frame `f` begins at mix sample `floor((f - 1) * 48000 / 23.976)`. The
//! test sound is 48 kHz mono 16-bit with sample `i` = `((i % 200) - 100) * 100`: below the limiter's knee, so the mix
//! of one placement at volume 0 is the sound itself, sample by sample.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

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
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("tt-c81a-{tag}-{}-{n}", std::process::id()));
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

// ----- import, reuse, relink, reads ----------------------------------------------------------------------------------

#[test]
fn an_import_is_reused_by_content_previewed_by_a_dry_run_and_undone_in_one_step() {
    let h = fixture();
    let f = Folder::new("import");
    let a = f.file("a.wav", &wav(48_000, 1.0));
    let b = f.file("copy of a.wav", &wav(48_000, 1.0));
    let probe = ok(&h, "sound.asset.probe", json!({ "path": a }));
    assert_eq!(
        (probe["decodable"].as_bool(), probe["format"].as_str(), probe["sampleRate"].as_u64()),
        (Some(true), Some("wav"), Some(48_000))
    );
    assert_eq!((probe["channels"].as_u64(), probe["bitDepth"].as_u64()), (Some(1), Some(16)));
    assert!((probe["durationSec"].as_f64().unwrap() - 1.0).abs() < 1e-12);
    let dry = with(
        &h,
        "sound.asset.import",
        json!({ "path": a }),
        tt_executor::InvokeOptions { dry_run: true, ..Default::default() },
    );
    assert!(dry.is_ok(), "{dry:?}");
    assert!(ok(&h, "sound.asset.list", json!({}))["assets"].as_array().unwrap().iter().all(|x| x["name"] != "a.wav"));
    let first = ok(&h, "sound.asset.import", json!({ "path": a }));
    assert_eq!(first["reusedAsset"], false);
    let again = ok(&h, "sound.asset.import", json!({ "path": b }));
    assert_eq!((again["reusedAsset"].as_bool(), &again["assetId"]), (Some(true), &first["assetId"]), "same bytes");
    // The derived info (10 §4.16) of a read sound.
    let obj = ok(&h, "doc.object.get", json!({ "ref": first["assetId"], "include": ["derived"] }))["object"].clone();
    assert_eq!((obj["info"]["sampleRate"].as_u64(), obj["info"]["channels"].as_u64()), (Some(48_000), Some(1)));
    assert!((obj["info"]["durationSeconds"].as_f64().unwrap() - 1.0).abs() < 1e-12);
    ok(&h, "edit.undo", json!({}));
    let ids: Vec<Value> =
        ok(&h, "sound.asset.list", json!({}))["assets"].as_array().unwrap().iter().map(|x| x["id"].clone()).collect();
    assert!(!ids.contains(&first["assetId"]), "the import is one undo step");
    let e = err(&h, "sound.asset.import", json!({ "path": f.0.join("none.wav").to_string_lossy() }));
    assert_eq!(e.code, "sound.fileNotFound");
    let junk = f.file("junk.wav", b"RIFF\x04\x00\x00\x00WAVE");
    let e = err(&h, "sound.asset.import", json!({ "path": junk }));
    assert!(["sound.formatUnsupported", "sound.importFailed"].contains(&e.code.as_str()), "{e:?}");
}

#[test]
fn sound_import_places_the_sound_and_the_reads_answer_its_samples() {
    let (h, _f, r) = with_sound();
    assert_eq!((r["startFrame"].as_u64(), r["stopFrame"].as_u64()), (Some(1), Some(72)), "ceil(3 x 23.976)");
    let p = ok(&h, "sound.placement.get", json!({ "placementId": r["placementId"] }));
    assert_eq!((p["missing"].as_bool(), p["naturalEndFrame"].as_u64()), (Some(false), Some(72)));
    // Frame 1's record: the sound's own minimum and maximum (one placement, volume 0).
    let w = ok(&h, "sound.waveform.get", json!({ "placementId": r["placementId"], "startFrame": 1, "endFrame": 2 }));
    let rec = &w["frames"][0];
    assert_eq!((rec["min"].as_f64(), rec["max"].as_f64()), (Some(f64::from(value(0))), Some(f64::from(value(199)))));
    assert_eq!(w["frames"].as_array().unwrap().len(), 2);
    // A placement with a second's silence before it: the silence read finds it.
    let f2 = Folder::new("silence");
    let mut quiet = wav(48_000, 0.0);
    let loud = wav(48_000, 1.0);
    quiet.truncate(44);
    let data: Vec<u8> = wav(48_000, 0.0)[44..].iter().chain(&loud[44..]).copied().collect();
    quiet[4..8].copy_from_slice(&(36 + data.len() as u32).to_le_bytes());
    quiet[40..44].copy_from_slice(&(data.len() as u32).to_le_bytes());
    quiet.extend_from_slice(&data);
    let path = f2.file("pause.wav", &quiet);
    let a = ok(&h, "sound.asset.import", json!({ "path": path }));
    let s = ok(&h, "sound.silence.list", json!({ "assetId": a["assetId"] }));
    let first = &s["silences"][0];
    assert_eq!((first["startTime"].as_f64(), first["endTime"].as_f64()), (Some(0.0), Some(1.0)), "{s}");
    assert!((s["speech"][0]["startTime"].as_f64().unwrap() - 1.0).abs() < 1e-9, "{s}");
}

#[test]
fn a_relink_replaces_the_bytes_and_a_missing_sound_is_silent_in_a_scene_read() {
    let (h, f, r) = with_sound();
    let shorter = f.file("short.wav", &wav(48_000, 1.0));
    let out = ok(&h, "sound.asset.relink", json!({ "assetId": r["assetId"], "path": shorter }));
    assert_eq!(out["durationChanged"], true);
    let p = ok(&h, "sound.placement.get", json!({ "placementId": r["placementId"] }));
    assert!(p["outPoint"].as_f64().unwrap() <= 1.0 + 1e-12, "the out point is clamped to the new length: {p}");
    // The sample's `Dialogue` refers to a file that is not there: the scene read leaves it out and says so.
    let w = run(&h, "sound.waveform.get", json!({ "startFrame": 1, "endFrame": 1 }));
    assert!(w.is_ok(), "{w:?}");
    assert!(w.result.unwrap()["warnings"].to_string().contains("sound.assetMissing"));
    let missing = ok(&h, "sound.asset.list", json!({ "missingOnly": true }))["assets"].as_array().unwrap().clone();
    assert_eq!(missing.len(), 1, "line1.wav only: {missing:?}");
}

#[test]
fn placement_add_next_free_skips_to_the_first_gap() {
    let (h, _f, r) = with_sound();
    let add = ok(
        &h,
        "sound.placement.add",
        json!({ "elementId": r["elementId"], "assetId": r["assetId"], "frame": 10, "onOverlap": "nextFree" }),
    );
    assert_eq!((add["startFrame"].as_u64(), add["stopFrame"].as_u64()), (Some(73), Some(144)));
    let e = err(
        &h,
        "sound.placement.add",
        json!({ "elementId": r["elementId"], "assetId": r["assetId"], "frame": 10, "onOverlap": "reject" }),
    );
    assert_eq!(e.code, "sound.overlap");
}

// ----- the output ------------------------------------------------------------------------------------------------------

#[test]
fn without_a_device_playback_is_silent_and_told_once() {
    let (h, _f, _r) = with_sound();
    let events = h.subscribe();
    assert_eq!(ok(&h, "sound.settings.get", json!({}))["deviceAvailable"], false);
    let first = run(&h, "playback.start", json!({}));
    assert!(first.is_ok(), "{first:?}");
    assert!(codes(&first).contains(&"sound.deviceUnavailable".to_owned()), "{:?}", first.warnings);
    // A person's call is also told on the window's message line (C8.1b), once.
    let told = |events: &std::sync::mpsc::Receiver<tt_executor::Event>| {
        events
            .try_iter()
            .filter(|e| e.name == "ui.message.shown" && e.payload["messageId"] == "sound.deviceUnavailable")
            .count()
    };
    assert_eq!(told(&events), 1);
    ok(&h, "playback.stop", json!({}));
    let again = run(&h, "playback.start", json!({}));
    assert!(!codes(&again).contains(&"sound.deviceUnavailable".to_owned()), "once per session: {:?}", again.warnings);
    ok(&h, "playback.stop", json!({}));
    // (The sample's `Dialogue` is silent: its file is missing.)
    let play = run(&h, "sound.play", json!({}));
    assert!(play.is_ok() && !codes(&play).contains(&"sound.deviceUnavailable".to_owned()), "{play:?}");
    assert!(play.result.unwrap()["playbackId"].as_str().unwrap().starts_with("sound-playback-"));
    assert_eq!(told(&events), 0, "once per session");
}

#[test]
fn the_device_position_is_the_clock_of_a_run_with_sound() {
    let (h, _f, _r) = with_sound();
    let c = on_capture(&h);
    assert_eq!(ok(&h, "sound.settings.get", json!({}))["deviceAvailable"], true);
    ok(&h, "playback.forceRate.set", json!({ "enabled": true }));
    let start = run(&h, "playback.start", json!({ "fromFrame": 1 }));
    assert!(start.is_ok() && codes(&start).is_empty(), "{start:?}");
    h.sound_feed_now();
    let seen = c.seen();
    assert_eq!((seen.starts, seen.queued_end()), (1, AHEAD), "150 ms queued ahead of the device");
    assert_samples(&c, 0, AHEAD as usize, value, "the scene mix from frame 1");
    // The picture follows the device, not the clock thread: no frame moves while the device stands still.
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(frame_now(&h), 1, "the device has played nothing");
    c.set_position(48_000);
    assert_eq!(wait_frame(&h, 24), 24, "1 s at 23.976 fps: 23 whole frames after frame 1");
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(frame_now(&h), 24);
    h.sound_feed_now();
    assert_eq!(c.seen().queued_end(), 48_000 + AHEAD);
    assert_samples(&c, 48_000, 2_000, |k| value(48_000 + k), "the mix one second in");
    c.set_position(96_000);
    assert_eq!(wait_frame(&h, 48), 48);
    ok(&h, "playback.stop", json!({}));
    let flushed = *c.seen().flushes.last().unwrap();
    assert_eq!(flushed, 96_000, "a stop drops what was queued past the position");
}

#[test]
fn a_run_with_another_rate_or_sound_playback_off_is_mute() {
    let (h, _f, _r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "playback.rate.set", json!({ "fps": 12 }));
    ok(&h, "playback.start", json!({}));
    h.sound_feed_now();
    assert!(c.seen().blocks.is_empty(), "D4: another rate than the scene's plays without sound");
    ok(&h, "playback.stop", json!({}));
    ok(&h, "playback.rate.set", json!({ "fps": "project" }));
    ok(&h, "sound.playback.set", json!({ "enabled": false }));
    ok(&h, "playback.start", json!({}));
    h.sound_feed_now();
    assert!(c.seen().blocks.is_empty(), "Sound Playback off");
}

#[test]
fn a_commit_during_playback_is_heard_40_ms_past_the_position() {
    let (h, _f, r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "playback.forceRate.set", json!({ "enabled": true }));
    ok(&h, "playback.start", json!({ "fromFrame": 1 }));
    h.sound_feed_now();
    c.set_position(2_400);
    ok(&h, "sound.placement.set", json!({ "placementId": r["placementId"], "volume": -50 }));
    h.sound_feed_now();
    let cut = 2_400 + 1_920;
    assert!(c.seen().flushes.contains(&cut), "{:?}", c.seen().flushes);
    assert_samples(&c, cut - 100, 100, |k| value(cut - 100 + k), "before the cut: as queued");
    assert_samples(&c, cut, 1_000, |k| value(cut + k) * 0.5, "after the cut: the new volume (gain 0.5)");
    assert_eq!(c.seen().queued_end(), 2_400 + AHEAD);
}

#[test]
fn a_one_shot_plays_from_the_position_loops_and_stops() {
    let (h, _f, r) = with_sound();
    let c = on_capture(&h);
    let id = ok(&h, "sound.play", json!({ "assetId": r["assetId"] }))["playbackId"].clone();
    h.sound_feed_now();
    assert_samples(&c, 0, 3_000, value, "the asset from its start");
    assert_eq!(frame_now(&h), 1, "without the picture");
    // A loop between frames 2 and 3 of a placement: [2002, 6006) in mix samples, wrapping; started when the device
    // has played 10 frames.
    c.set_position(10);
    let looped = ok(
        &h,
        "sound.play",
        json!({ "placementId": r["placementId"], "fromFrame": 2, "toFrame": 3, "loop": true }),
    )["playbackId"]
        .clone();
    assert_ne!(looped, id);
    h.sound_feed_now();
    let (lo, hi) = (frame_start(2), frame_start(4));
    assert_eq!((lo, hi), (2_002, 6_006));
    // The new one-shot replaced the first at the position (10): stream frame 10 + k plays mix sample lo + k mod n.
    let n = hi - lo;
    assert_samples(&c, 10, 200, |k| value(lo + k), "the loop's start");
    c.set_position(10 + n - 100);
    h.sound_feed_now();
    assert_samples(&c, 10 + n - 50, 100, |k| value(lo + (n - 50 + k) % n), "across the wrap");
    // Stopping another id does nothing; stopping this one drops what was queued.
    ok(&h, "sound.stop", json!({ "playbackId": id }));
    let before = c.seen().flushes.len();
    ok(&h, "sound.stop", json!({ "playbackId": looped }));
    assert_eq!(c.seen().flushes.len(), before + 1);
    let e = err(&h, "sound.play", json!({ "placementId": r["placementId"], "fromFrame": 5, "toFrame": 3 }));
    assert_eq!(e.code, "sound.outOfRange");
    let e = err(&h, "sound.play", json!({ "elementId": r["elementId"], "assetId": r["assetId"] }));
    assert_eq!(e.code, "arg.invalid");
}

#[test]
fn playback_start_stops_a_one_shot_and_a_failed_call_starts_nothing() {
    let (h, _f, r) = with_sound();
    let c = on_capture(&h);
    let env = batch(
        &h,
        json!({ "label": "fails", "steps": [
            { "id": "sound.play", "params": { "assetId": r["assetId"] } },
            { "id": "sound.placement.get", "params": { "placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#9" } },
        ] }),
    );
    assert!(!env.is_ok(), "{env:?}");
    h.sound_feed_now();
    assert!(c.seen().blocks.is_empty(), "the failed call's one-shot never sounded");
    ok(&h, "sound.play", json!({ "assetId": r["assetId"] }));
    h.sound_feed_now();
    assert!(!c.seen().blocks.is_empty());
    ok(&h, "playback.forceRate.set", json!({ "enabled": true }));
    ok(&h, "playback.start", json!({ "fromFrame": 10 }));
    h.sound_feed_now();
    // D12: the run replaced the one-shot; it plays from frame 10's time.
    let at = frame_start(10);
    assert_samples(&c, 0, 500, |k| value(at + k), "the run from frame 10");
}

#[test]
fn scrubbing_plays_one_frame_with_its_fades() {
    let (h, _f, _r) = with_sound();
    let c = on_capture(&h);
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 4 }));
    h.sound_feed_now();
    assert!(c.seen().blocks.is_empty(), "scrubbing is off by default");
    ok(&h, "sound.scrubbing.set", json!({ "enabled": true }));
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 5 }));
    let seen = c.seen();
    assert_eq!(seen.blocks.len(), 1);
    let (at, block) = &seen.blocks[0];
    let (a, b) = (frame_start(5), frame_start(6));
    assert_eq!((*at, block.len() as u64 / 2), (0, b - a), "one frame's samples at the position");
    // Between the 5 ms fades the slice is the mix itself.
    assert_samples(&c, 240, 1_000, |k| value(a + 240 + k), "the slice's middle");
    assert!(block[0].abs() < value(a).abs().max(1e-6), "faded in");
    // A second change while the first slice sounds follows it.
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 6 }));
    let seen = c.seen();
    assert_eq!(seen.blocks.last().unwrap().0, b - a);
}

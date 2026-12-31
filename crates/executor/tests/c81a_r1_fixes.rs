//! C8.1a round 1 fixes in the executor (`reviews/M8-C8.1a-review-r1-static.md`): a placement set past another
//! (C81A-R1S-06), scrubbing after a one-shot (C81A-R1S-05), no import prepared on the document thread
//! (C81A-R1S-01), the cache folder's bound (C81A-R1S-03), sound reads off the document thread (C81A-R1S-07). Each test
//! failed before its fix. Sounds are written into a folder of the test's own, deleted after.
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

struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        // Ruling H-26: Windows' clock moves in 100 ns ticks, so two folders made in one process at once had one name, and
        // one test's Drop removed the other's folder; a counter of the process's folders keeps each name its own.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let k = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("tt-c81a-r1-{tag}-{}-{n}-{k}", std::process::id()));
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

/// A mono WAV of `frames` samples at `rate`, `bits` 8 or 16, sample `i` = `seed + i` folded into range.
fn wav(frames: u64, rate: u32, bits: u16, seed: u64) -> Vec<u8> {
    let data: Vec<u8> = if bits == 8 {
        (0..frames).map(|i| ((seed + i) % 200 + 28) as u8).collect()
    } else {
        (0..frames).flat_map(|i| ((((seed + i) % 200) as i32 - 100) as i16 * 100).to_le_bytes()).collect()
    };
    let block = u32::from(bits / 8);
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * block).to_le_bytes());
    out.extend_from_slice(&(block as u16).to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn frame_start(f: u32) -> u64 {
    (f64::from(f - 1) / RATE * 48_000.0).floor() as u64
}

fn on_capture(h: &ExecutorHandle) -> CaptureOut {
    let c = CaptureOut::default();
    h.set_audio_out(Box::new(c.clone())).unwrap();
    c
}

/// A fixture with a sound of 20,000 samples (frames 1-10 at 23.976 fps) imported at frame 1 on a new element.
fn with_short_sound() -> (ExecutorHandle, Folder, Value) {
    let h = fixture();
    let f = Folder::new("short");
    let path = f.file("short.wav", &wav(20_000, 48_000, 16, 0));
    let r = ok(&h, "sound.import", json!({ "path": path, "frame": 1 }));
    (h, f, r)
}

// ----- C81A-R1S-06 -------------------------------------------------------------------------------------------------------

#[test]
fn set_start_frame_moves_a_placement_past_another() {
    let (h, _f, r) = with_short_sound();
    let a = ok(&h, "sound.placement.get", json!({ "placementId": r["placementId"] }));
    assert_eq!((a["startFrame"].as_u64(), a["stopFrame"].as_u64()), (Some(1), Some(10)));
    let b = ok(
        &h,
        "sound.placement.add",
        json!({ "elementId": r["elementId"], "assetId": r["assetId"], "frame": 20, "onOverlap": "reject" }),
    );
    assert_eq!((b["startFrame"].as_u64(), b["stopFrame"].as_u64()), (Some(20), Some(29)));
    // The review's trace: A moved from 1-10 to the empty 40-49, past B.
    let moved =
        ok(&h, "sound.placement.set", json!({ "placementId": r["placementId"], "startFrame": 40, "volume": -6 }));
    assert_eq!((moved["startFrame"].as_u64(), moved["stopFrame"].as_u64()), (Some(40), Some(49)));
    assert_eq!(moved["volume"].as_i64(), Some(-6), "the other fields apply to the moved placement");
    let list = ok(&h, "sound.placement.list", json!({ "elementId": r["elementId"] }))["placements"].clone();
    let spans: Vec<(u64, u64, i64)> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["startFrame"].as_u64().unwrap(), p["stopFrame"].as_u64().unwrap(), p["volume"].as_i64().unwrap()))
        .collect();
    assert_eq!(spans, vec![(20, 29, 0), (40, 49, -6)], "B untouched, A moved");
    // Moving back over B is still refused.
    let e = err(&h, "sound.placement.set", json!({ "placementId": r["placementId"], "startFrame": 25 }));
    assert_eq!(e.code, "sound.overlap");
}

// ----- C81A-R1S-05 -------------------------------------------------------------------------------------------------------

#[test]
fn scrubbing_works_after_a_one_shot_played_to_its_end() {
    let (h, _f, r) = with_short_sound();
    let c = on_capture(&h);
    ok(&h, "sound.scrubbing.set", json!({ "enabled": true }));
    ok(&h, "sound.play", json!({ "assetId": r["assetId"] }));
    h.sound_feed_now();
    assert!(!c.seen().blocks.is_empty(), "the one-shot sounded");
    // The device passes the sound's last sample (20,000): the one-shot has played to its end.
    c.set_position(30_000);
    h.sound_feed_now();
    let before = c.seen().blocks.len();
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 5 }));
    let seen = c.seen();
    assert_eq!(seen.blocks.len(), before + 1, "a scrub slice follows the finished one-shot");
    let (at, block) = seen.blocks.last().unwrap();
    assert_eq!((*at, block.len() as u64 / 2), (30_000, frame_start(6) - frame_start(5)), "one frame at the position");
}

#[test]
fn a_one_shot_without_a_device_does_not_block_scrubbing_later() {
    let (h, _f, r) = with_short_sound();
    // No device: the one-shot is silent (told once).
    ok(&h, "sound.play", json!({ "assetId": r["assetId"] }));
    let c = on_capture(&h);
    ok(&h, "sound.scrubbing.set", json!({ "enabled": true }));
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 5 }));
    h.sound_feed_now();
    let seen = c.seen();
    assert_eq!(seen.blocks.len(), 1, "only the scrub slice: the silent one-shot was over, not started late");
    let (at, block) = &seen.blocks[0];
    assert_eq!((*at, block.len() as u64 / 2), (0, frame_start(6) - frame_start(5)));
}

// ----- C81A-R1S-01 -------------------------------------------------------------------------------------------------------

#[test]
fn a_dry_run_import_is_prepared_before_the_document_thread() {
    let h = fixture();
    let f = Folder::new("dry");
    let path = f.file("dry.wav", &wav(48_000, 48_000, 16, 7));
    let before = h.sounds_prepared_on_document_thread();
    let dry = with(
        &h,
        "sound.asset.import",
        json!({ "path": path }),
        tt_executor::InvokeOptions { dry_run: true, ..Default::default() },
    );
    assert!(dry.is_ok(), "{dry:?}");
    ok(&h, "sound.asset.import", json!({ "path": path }));
    assert_eq!(h.sounds_prepared_on_document_thread(), before, "neither call read its file on the document thread");
    assert_eq!(h.prepared_sounds_held(), 0, "each call's preparation went with it");
}

// ----- C81A-R1S-03 -------------------------------------------------------------------------------------------------------

fn sha256(bytes: &[u8]) -> String {
    tt_persist::fsx::sha256(bytes)
}

fn cache_names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|d| d.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.retain(|n| n.ends_with(".ttpcm") || n.ends_with(".ttpk"));
    names.sort();
    names
}

#[test]
fn the_cache_folder_keeps_its_bound_and_the_open_projects_sounds() {
    let h = fixture();
    let f = Folder::new("bound");
    // A bound smaller than one sound's files: each write leaves only what must be kept.
    let dir = h.set_pcm_folder_bound(1_000).unwrap();
    let bytes: Vec<Vec<u8>> = (1..=3).map(|seed| wav(24_000, 48_000, 16, seed)).collect();
    let (sa, sb, sc) = (sha256(&bytes[0]), sha256(&bytes[1]), sha256(&bytes[2]));
    ok(&h, "sound.asset.import", json!({ "path": f.file("a.wav", &bytes[0]) }));
    ok(&h, "sound.asset.import", json!({ "path": f.file("b.wav", &bytes[1]) }));
    let names = cache_names(&dir);
    assert!(names.iter().any(|n| n.starts_with(&sa)) && names.iter().any(|n| n.starts_with(&sb)), "{names:?}");
    // Another project: its sounds (none) are what the bound keeps now; a new import removes the others' files.
    let options =
        tt_executor::OpenOptions { path: None, read_only: false, on_unsaved: tt_executor::UnsavedPolicy::Discard };
    let env = h.open_document_with(tt_model::fixture::sample_document(1).unwrap(), options, tt_executor::Origin::User);
    assert!(env.is_ok(), "{env:?}");
    let c = ok(&h, "sound.asset.import", json!({ "path": f.file("c.wav", &bytes[2]) }));
    let until = Instant::now() + Duration::from_secs(10);
    let names = loop {
        let names = cache_names(&dir);
        if names.iter().all(|n| n.starts_with(&sc)) || Instant::now() > until {
            break names;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(names, vec![format!("{sc}.ttpcm"), format!("{sc}.ttpk")], "only the open project's sound is kept");
    // The kept sound still reads.
    let w = ok(&h, "sound.waveform.get", json!({ "assetId": c["assetId"], "bucketSeconds": 0.25 }));
    assert_eq!(w["frames"].as_array().unwrap().len(), 2);
}

// ----- C81A-R1S-07 -------------------------------------------------------------------------------------------------------

#[test]
fn an_hour_long_waveform_read_leaves_the_document_thread_free() {
    let h = fixture();
    let f = Folder::new("hour");
    // One hour at 8 kHz, 8-bit mono: 28.8 million samples.
    let path = f.file("hour.wav", &wav(8_000 * 3_600, 8_000, 8, 0));
    let asset = ok(&h, "sound.asset.import", json!({ "path": path }))["assetId"].clone();
    h.hold_pictures(true);
    let worker = {
        let h = h.clone();
        let asset = asset.clone();
        std::thread::spawn(move || {
            let p = json!({ "assetId": asset, "bucketSeconds": 3600.0, "wait": true });
            ok(&h, "sound.waveform.get", p)
        })
    };
    // The read is made off the document thread: it waits at the gate there, and another caller is answered at once.
    let held = h.wait_pictures_held(1, Duration::from_secs(30));
    let t = Instant::now();
    let state = ok(&h, "playback.state.get", json!({}));
    let answered = t.elapsed();
    h.hold_pictures(false);
    let w = worker.join().unwrap();
    assert!(held, "the waveform read never reached the off-thread gate");
    assert!(answered < Duration::from_secs(1), "another caller waited {answered:?}");
    assert_eq!(state["frame"].as_u64(), Some(1));
    let frames = w["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 1, "{w}");
    assert!(frames[0]["peakDb"].as_f64().unwrap() > -6.0, "{w}");
    // A scene read, per frame, takes the same path.
    h.hold_pictures(true);
    let worker = {
        let h = h.clone();
        std::thread::spawn(move || ok(&h, "sound.silence.list", json!({ "assetId": asset })))
    };
    let held = h.wait_pictures_held(1, Duration::from_secs(30));
    h.hold_pictures(false);
    worker.join().unwrap();
    assert!(held, "sound.silence.list never reached the off-thread gate");
}

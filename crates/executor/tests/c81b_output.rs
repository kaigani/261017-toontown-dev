//! M8 C8.1b (design note 1 §6): what the engine does with a real device's two properties, on the capture output that
//! stands for it (D-45: no device in CI). A device has frames handed over already past the position it reports (its
//! lead): a run starts where the device can still be changed, with the clock at zero until it is heard, and a commit is
//! cut no earlier. A device lost while it plays: the run goes on on its thread's clock and the message line tells it
//! once per session.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use tt_audio::output::CaptureOut;
use tt_executor::ExecutorHandle;

/// 150 ms at 48 kHz: what the feeder keeps queued.
const AHEAD: u64 = 7_200;
/// 50 ms: the lead of the simulated device.
const LEAD: u64 = 2_400;

struct Folder(PathBuf);

impl Folder {
    fn new(tag: &str) -> Self {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("tt-c81b-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sample(i: u64) -> i16 {
    (((i % 200) as i32 - 100) * 100) as i16
}

fn value(i: u64) -> f32 {
    f32::from(sample(i)) / 32768.0
}

/// A 48 kHz mono 16-bit WAV of `frames` samples of the test sound.
fn wav(frames: u64) -> Vec<u8> {
    let data: Vec<u8> = (0..frames).flat_map(|i| sample(i).to_le_bytes()).collect();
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

/// A 3 s sound at frame 1 of the current scene, on the capture output with a lead.
fn with_sound() -> (ExecutorHandle, Folder, Value, CaptureOut) {
    let h = fixture();
    let f = Folder::new("out");
    let path = f.0.join("tone.wav");
    std::fs::write(&path, wav(144_000)).unwrap();
    let r = ok(&h, "sound.import", json!({ "path": path.to_string_lossy(), "frame": 1 }));
    let c = CaptureOut::default();
    h.set_audio_out(Box::new(c.clone())).unwrap();
    c.set_lead(LEAD);
    (h, f, r, c)
}

fn frame_now(h: &ExecutorHandle) -> u64 {
    ok(h, "playback.state.get", json!({}))["frame"].as_u64().unwrap()
}

fn wait_frame(h: &ExecutorHandle, want: impl Fn(u64) -> bool) -> u64 {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let f = frame_now(h);
        if want(f) || Instant::now() > until {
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
fn a_run_starts_past_the_device_lead_and_the_clock_waits_for_it() {
    let (h, _f, _r, c) = with_sound();
    ok(&h, "playback.forceRate.set", json!({ "enabled": true }));
    ok(&h, "playback.start", json!({ "fromFrame": 1 }));
    h.sound_feed_now();
    // The frames the device holds already are not the program's: it begins after them, from its first sample.
    assert_samples(&c, 0, LEAD as usize, |_| 0.0, "the device's own lead");
    assert_samples(&c, LEAD, 2_000, value, "the scene mix from frame 1, where it is heard");
    // The clock reads zero until the program's first sample is heard, then counts from it.
    c.set_position(LEAD);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(frame_now(&h), 1);
    c.set_position(LEAD + 48_000);
    assert_eq!(wait_frame(&h, |f| f == 24), 24, "1 s after the first sample is heard: frame 24");
    h.sound_feed_now();
    assert_eq!(c.seen().queued_end(), LEAD + 48_000 + AHEAD);
}

#[test]
fn a_commit_is_cut_no_earlier_than_the_device_lead() {
    let (h, _f, r, c) = with_sound();
    ok(&h, "playback.forceRate.set", json!({ "enabled": true }));
    ok(&h, "playback.start", json!({ "fromFrame": 1 }));
    h.sound_feed_now();
    c.set_position(4_800);
    h.sound_feed_now();
    assert_eq!(c.seen().queued_end(), 4_800 + AHEAD, "queued past the cut");
    ok(&h, "sound.placement.set", json!({ "placementId": r["placementId"], "volume": -50 }));
    h.sound_feed_now();
    // 50 ms of lead is more than the 40 ms a commit waits otherwise.
    let cut = 4_800 + LEAD;
    assert!(c.seen().flushes.contains(&cut), "{:?}", c.seen().flushes);
    assert_samples(&c, cut - 100, 100, |k| value(cut - LEAD - 100 + k), "before the cut: as queued");
    assert_samples(&c, cut, 1_000, |k| value(cut - LEAD + k) * 0.5, "after the cut: the new volume");
}

#[test]
fn a_device_lost_while_playing_leaves_the_run_on_its_clock_told_once() {
    let (h, _f, _r, c) = with_sound();
    let events = h.subscribe();
    ok(&h, "playback.forceRate.set", json!({ "enabled": true }));
    let start = run(&h, "playback.start", json!({ "fromFrame": 1 }));
    assert!(start.is_ok() && start.warnings.is_empty(), "{start:?}");
    h.sound_feed_now();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(frame_now(&h), 1, "the device stands still: so does the picture");
    c.lose();
    // The next tick finds it lost: the stream is closed and the run goes on on the clock thread's time.
    assert!(wait_frame(&h, |f| f > 3) > 3, "the run goes on without the device");
    assert!(!c.seen().started, "the lost stream is closed");
    assert_eq!(ok(&h, "sound.settings.get", json!({}))["deviceAvailable"], false);
    let shown: Vec<_> = events.try_iter().filter(|e| e.name == "ui.message.shown").collect();
    assert_eq!(
        shown.iter().filter(|e| e.payload["messageId"] == "sound.deviceUnavailable").count(),
        1,
        "told on the message line: {shown:?}"
    );
    assert_eq!(shown[0].payload["severity"], "warning");
    // A later start tries the device again; losing it again is not told a second time in the session.
    ok(&h, "playback.stop", json!({}));
    let again = run(&h, "playback.start", json!({ "fromFrame": 1 }));
    assert!(again.is_ok() && again.warnings.is_empty(), "the device opens again: {again:?}");
    assert!(c.seen().started && c.seen().starts == 2);
    c.lose();
    assert!(wait_frame(&h, |f| f > 3) > 3);
    let until = Instant::now() + Duration::from_secs(5);
    while c.seen().started && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!c.seen().started);
    let shown: Vec<_> = events.try_iter().filter(|e| e.payload["messageId"] == "sound.deviceUnavailable").collect();
    assert!(shown.is_empty(), "once per session: {shown:?}");
    ok(&h, "playback.stop", json!({}));
}

/// The first stream frame of scene frame `f` (23.976 fps) of a program begun at stream frame `LEAD`.
fn heard_at(f: u32) -> u64 {
    LEAD + (f64::from(f - 1) / 23.976 * 48_000.0).floor() as u64
}

#[test]
fn frame_based_playback_with_sound_follows_the_heard_frame() {
    // SI-281: Force Frame Rate off with sound shows a frame once it is heard, not on the clock thread's own time
    // (whose phase against the device is arbitrary), so the picture is never ahead of the sound.
    let (h, _f, _r, c) = with_sound();
    ok(&h, "playback.forceRate.set", json!({ "enabled": false }));
    ok(&h, "playback.start", json!({ "fromFrame": 1 }));
    h.sound_feed_now();
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(frame_now(&h), 1, "the device stands still within its lead: so does the picture");
    for f in 2..=6 {
        c.set_position(heard_at(f) + 100);
        h.sound_feed_now();
        // No call while the clock moves the picture (a call between the device and the tick is a frame of drift).
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(frame_now(&h), u64::from(f), "frame {f} is heard");
    }
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(frame_now(&h), 6, "the picture waits for the sound");
    // The sound was never put back: the only cut is the start's, and it plays on from where it began.
    assert_eq!(c.seen().flushes, vec![LEAD]);
    assert_samples(&c, LEAD, 2_000, value, "frame 1 as begun");
    assert_samples(&c, heard_at(6), 2_000, |k| value(heard_at(6) - LEAD + k), "frame 6 as begun");
    ok(&h, "playback.stop", json!({}));
}

/// The first mix sample of scene frame `f` at 23.976 fps.
fn start(f: u32) -> u64 {
    (f64::from(f - 1) / 23.976 * 48_000.0).floor() as u64
}

fn close_to(v: &Value, want: f64) -> bool {
    v.as_f64().is_some_and(|x| (x - want).abs() < 1e-6)
}

#[test]
fn the_editors_transports_answer_what_plays_and_the_indicator_and_pointer_follow() {
    // 07 §9.2: the element transport plays the element's mix from the current frame, "the indicator follows";
    // §9.3: the playback pointer shows the playing position, Rewind puts it at the in-point.
    let (h, _f, r, c) = with_sound();
    ok(&h, "sound.editor.open", json!({ "elementId": r["elementId"] }));
    let s = ok(&h, "sound.editor.state.set", json!({ "currentFrame": 5 }));
    assert_eq!((s["playing"].clone(), s["pointer"].as_f64()), (Value::Null, Some(0.0)), "the pointer at the in-point");
    let p = ok(&h, "sound.play", json!({ "elementId": r["elementId"], "fromFrame": 5 }));
    h.sound_feed_now();
    let s = ok(&h, "sound.editor.state.get", json!({}));
    assert_eq!(s["playing"]["playbackId"], p["playbackId"]);
    assert_eq!(s["playing"]["kind"], "element");
    assert_eq!(s["playing"]["frame"], Value::Null, "nothing of it sounds within the device's lead");
    // Three frames and a bit past frame 5's start are heard.
    let heard = start(5) + 3 * 2_002 + 100;
    c.set_position(LEAD + 3 * 2_002 + 100);
    let s = ok(&h, "sound.editor.state.get", json!({}));
    assert_eq!(s["playing"]["frame"], 8);
    assert!(close_to(&s["playing"]["time"], heard as f64 / 48_000.0), "{s}");
    // The read's settle moved the indicator and the pointer there.
    let s = ok(&h, "sound.editor.state.get", json!({}));
    assert_eq!(s["currentFrame"], 8, "the indicator follows");
    assert!(close_to(&s["pointer"], heard as f64 / 48_000.0), "the pointer follows: {s}");
    // Stopped: nothing plays; the indicator stays where the sound got to.
    ok(&h, "sound.stop", json!({ "playbackId": p["playbackId"] }));
    let s = ok(&h, "sound.editor.state.get", json!({}));
    assert_eq!((s["playing"].clone(), s["currentFrame"].as_u64()), (Value::Null, Some(8)));
    // The current-sound transport: Rewind (the in-point), a pointer inside the kept range, one outside refused.
    assert!(close_to(&ok(&h, "sound.editor.state.set", json!({ "pointer": 0.0 }))["pointer"], 0.0));
    assert!(close_to(&ok(&h, "sound.editor.state.set", json!({ "pointer": 1.25 }))["pointer"], 1.25));
    let e = err(&h, "sound.editor.state.set", json!({ "pointer": 4.0 }));
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("sound.outOfRange", Some("/pointer")), "{e:?}");
    let pid = r["placementId"].as_str().unwrap();
    let q = ok(&h, "sound.play", json!({ "placementId": pid, "fromFrame": 31 }));
    h.sound_feed_now();
    let s = ok(&h, "sound.editor.state.get", json!({}));
    assert_eq!(
        (s["playing"]["playbackId"].clone(), s["playing"]["kind"].as_str()),
        (q["playbackId"].clone(), Some("placement"))
    );
    ok(&h, "sound.stop", json!({}));
}

#[test]
fn the_editors_scrubbing_plays_around_the_indicator_and_the_pointer() {
    // 07 §8.3 continuous scrubbing, §9.4: with the editor's Scrubbing on, a move of the current-frame indicator or of
    // the playback pointer plays the audio around it (a 40 ms window with 5 ms fades).
    let (h, _f, r, c) = with_sound();
    ok(&h, "sound.editor.open", json!({ "elementId": r["elementId"] }));
    ok(&h, "sound.editor.state.set", json!({ "currentFrame": 10 }));
    assert!(c.seen().blocks.is_empty(), "the editor's scrubbing is off by default");
    ok(&h, "sound.editor.state.set", json!({ "scrubbing": true, "currentFrame": 11 }));
    let seen = c.seen();
    assert_eq!(seen.blocks.len(), 1);
    assert_eq!((seen.blocks[0].0, seen.blocks[0].1.len() / 2), (LEAD, 1_920), "a 40 ms window past the device's lead");
    let centre = start(11) + (start(12) - start(11)) / 2;
    assert_samples(&c, LEAD + 240, 1_000, |k| value(centre - 960 + 240 + k), "the element's mix around frame 11");
    // The pointer's move, in the selected placement's source time (1 s in): the slice not yet heard is replaced.
    ok(&h, "sound.editor.state.set", json!({ "pointer": 1.0 }));
    assert_samples(&c, LEAD + 240, 1_000, |k| value(48_000 - 960 + 240 + k), "the placement around 1 s");
    // The same value again is no move: nothing more is queued.
    let before = c.seen().blocks.len();
    ok(&h, "sound.editor.state.set", json!({ "pointer": 1.0 }));
    assert_eq!(c.seen().blocks.len(), before);
    // Sound Playback off: scrubbing is silent.
    ok(&h, "sound.playback.set", json!({ "enabled": false }));
    let flushes = c.seen().flushes.len();
    ok(&h, "sound.editor.state.set", json!({ "currentFrame": 20 }));
    assert_eq!((c.seen().blocks.len(), c.seen().flushes.len()), (before, flushes), "nothing queued");
}

#[test]
fn a_scrub_slice_and_a_one_shot_start_past_the_device_lead_and_the_report_names_where() {
    let (h, _f, r, c) = with_sound();
    // A scrub slice (SI-285): where the device can still be changed, the frame's own samples there. The first change
    // opens the stream (its position starts at 0); the second comes once that slice has played.
    ok(&h, "sound.scrubbing.set", json!({ "enabled": true }));
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 4 }));
    c.set_position(4_800);
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 5 }));
    let heard = h.sound_heard().unwrap();
    assert_eq!(heard.slice_start, Some(4_800 + LEAD), "{heard:?}");
    assert_eq!(heard.lead, LEAD);
    let (at, _) = c.seen().blocks.last().cloned().unwrap();
    assert_eq!(at, 4_800 + LEAD);
    assert_samples(&c, at + 240, 1_000, |k| value(start(5) + 240 + k), "the slice's middle, past the lead");
    // A one-shot's start (plan §10): its time 0 is past the lead too, and the report names it while it plays.
    ok(&h, "sound.scrubbing.set", json!({ "enabled": false }));
    c.set_position(48_000);
    ok(&h, "sound.play", json!({ "elementId": r["elementId"] }));
    h.sound_feed_now();
    let heard = h.sound_heard().unwrap();
    assert_eq!(heard.program_start, Some(48_000 + LEAD), "{heard:?}");
    assert!(!heard.run);
    assert_samples(&c, 48_000 + LEAD, 1_000, value, "the element from its start, where it is heard");
    ok(&h, "sound.stop", json!({}));
    assert_eq!(h.sound_heard().unwrap().program_start, None);
}

#[test]
fn the_window_is_told_when_a_one_shot_plays_and_when_it_stops() {
    // 07 D12: the window's Escape stops one-shots; it is told whether one plays (`shell.soundOneShot`), on a change.
    let (h, _f, r, _c) = with_sound();
    let events = h.subscribe();
    let told = |events: &std::sync::mpsc::Receiver<tt_executor::Event>| -> Vec<Value> {
        events.try_iter().filter(|e| e.name == "shell.soundOneShot").map(|e| e.payload["playing"].clone()).collect()
    };
    ok(&h, "sound.play", json!({ "elementId": r["elementId"], "loop": true }));
    assert_eq!(told(&events), vec![json!(true)]);
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 3 }));
    assert_eq!(told(&events), Vec::<Value>::new(), "told on a change only");
    ok(&h, "sound.stop", json!({ "all": true }));
    assert_eq!(told(&events), vec![json!(false)]);
    // Another playback stops a one-shot (D12): told too.
    ok(&h, "sound.play", json!({ "elementId": r["elementId"], "loop": true }));
    ok(&h, "playback.start", json!({ "fromFrame": 1 }));
    assert_eq!(told(&events), vec![json!(true), json!(false)]);
    ok(&h, "playback.stop", json!({}));
}

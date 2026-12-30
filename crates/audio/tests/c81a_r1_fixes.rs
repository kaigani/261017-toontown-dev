//! C8.1a round 1 fixes in the engine (`reviews/M8-C8.1a-review-r1-static.md`): the limiter never reaches full scale
//! for any input (C81A-R1S-04); two processes writing the same sound into the per-user cache neither collide nor fail
//! (C81A-R1S-02). Each test failed before its fix.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tt_audio::decode::{self, Pcm, Sink, Stream};
use tt_audio::format::Format;
use tt_audio::limiter::limit;
use tt_audio::mixer::{Mix, Voice, render};
use tt_audio::pcm_store::PcmCache;
use tt_audio::peaks::PeaksBuilder;
use tt_audio::source::Source;

// ----- C81A-R1S-04: the limiter ------------------------------------------------------------------------------------------

#[test]
fn no_input_reaches_full_scale_through_the_limiter() {
    for x in [1e8_f32, 2e7, 16_777_216.0, 1e30, f32::MAX, f32::INFINITY] {
        for v in [x, -x] {
            let y = limit(v);
            assert!(y.abs() < 1.0, "limit({v}) = {y}");
            assert_eq!(y.signum(), v.signum(), "limit({v}) keeps the sign");
        }
    }
    // Still monotonic up to the ceiling.
    let mut prev = 0.0_f32;
    for x in [0.5_f32, 1.0, 10.0, 1e4, 1e6, 1e7, 1e8, 1e20, f32::MAX, f32::INFINITY] {
        let y = limit(x);
        assert!(y >= prev, "limit({x}) = {y} below {prev}");
        prev = y;
    }
}

/// A mono 48 kHz WAV of 32-bit float samples.
fn wav_f32(samples: &[f32]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&3_u16.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&48_000_u32.to_le_bytes());
    out.extend_from_slice(&192_000_u32.to_le_bytes());
    out.extend_from_slice(&4_u16.to_le_bytes());
    out.extend_from_slice(&32_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn constant(value: f32, frames: usize) -> Arc<dyn Source> {
    Arc::new(Pcm { channels: 1, rate: 48_000, samples: vec![value; frames] })
}

fn voice(source: Arc<dyn Source>) -> Voice {
    Voice {
        start_frame: 1,
        stop_frame: 10,
        in_point: 0.0,
        out_point: 0.1,
        loops: 1,
        volume: 0.0,
        envelope: vec![],
        source,
    }
}

#[test]
fn a_loud_float_file_and_an_overflowing_sum_stay_below_full_scale() {
    // The review's trace: a float WAV holding the finite sample 1e8, decoded and mixed at unity gain.
    let file = wav_f32(&[1e8; 4_800]);
    let (pcm, _) = decode::decode(Arc::from(file)).unwrap();
    assert_eq!(pcm.samples[0], 1e8);
    let loud = Mix { fps: 24.0, voices: vec![voice(Arc::new(pcm))] };
    // Two voices of the largest finite sample: their sum overflows to infinity before the limiter.
    let max = constant(f32::MAX, 4_800);
    let overflow = Mix { fps: 24.0, voices: vec![voice(max.clone()), voice(max)] };
    for (name, mix) in [("1e8", loud), ("f32::MAX twice", overflow)] {
        let mut out = vec![0.0_f32; 2 * 1_000];
        render(&mix, 100, &mut out);
        assert!(out.iter().all(|s| s.abs() < 1.0 && *s > 0.9), "{name}: {:?}", &out[..4]);
    }
}

// ----- C81A-R1S-02: two processes, one cache entry ---------------------------------------------------------------------

/// The SHA-256 both writers cache under (any 64 hex digits: the writer does not hash).
const SHA: &str = "c81a000000000000000000000000000000000000000000000000000000000002";
const FRAMES: usize = 48_000;

fn wait_for(paths: &[PathBuf]) {
    let until = Instant::now() + Duration::from_secs(30);
    while !paths.iter().all(|p| p.exists()) {
        assert!(Instant::now() < until, "waited for {paths:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One writer process (the parent runs this test binary twice with `TT_C81A_CACHE_DIR` and `TT_C81A_ROLE` set). Both
/// open their writers before either writes; `a` finishes first, then `b`. Without the variables it does nothing.
#[test]
fn cache_writer_child() {
    let (Ok(dir), Ok(role)) = (std::env::var("TT_C81A_CACHE_DIR"), std::env::var("TT_C81A_ROLE")) else { return };
    let dir = PathBuf::from(dir);
    let cache = PcmCache::new(dir.clone());
    let mut writer = cache.writer(SHA).unwrap();
    let stream = Stream { format: Format::Wav, file_channels: 1, channels: 1, rate: 48_000, bit_depth: Some(16) };
    writer.begin(&stream).unwrap();
    std::fs::write(dir.join(format!("{role}.ready")), b"").unwrap();
    wait_for(&[dir.join("a.ready"), dir.join("b.ready")]);
    if role == "b" {
        wait_for(&[dir.join("a.done")]);
    }
    let samples: Vec<f32> = (0..FRAMES).map(|i| (i % 100) as f32 / 200.0).collect();
    let mut peaks = PeaksBuilder::default();
    peaks.begin(&stream).unwrap();
    for chunk in samples.chunks(4_800) {
        writer.frames(chunk).unwrap();
        peaks.frames(chunk).unwrap();
    }
    writer.finish().unwrap_or_else(|e| panic!("{role}: the cache file was not installed: {e}"));
    cache.put_peaks(SHA, &peaks.finish()).unwrap_or_else(|e| panic!("{role}: the peaks were not installed: {e}"));
    if role == "a" {
        std::fs::write(dir.join("a.done"), b"").unwrap();
    }
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn child(dir: &Path, role: &str) -> std::process::Child {
    std::process::Command::new(std::env::current_exe().unwrap())
        .args(["cache_writer_child", "--exact", "--test-threads=1", "--nocapture"])
        .env("TT_C81A_CACHE_DIR", dir)
        .env("TT_C81A_ROLE", role)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn two_processes_caching_one_sound_both_succeed() {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = Folder(std::env::temp_dir().join(format!("tt-c81a-r1-cache-{}-{n}", std::process::id())));
    std::fs::create_dir_all(&folder.0).unwrap();
    let (a, b) = (child(&folder.0, "a"), child(&folder.0, "b"));
    for (role, c) in [("a", a), ("b", b)] {
        let out = c.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "writer {role} failed:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let cache = PcmCache::new(folder.0.clone());
    let pcm = cache.open(SHA).expect("the installed cache file verifies");
    assert_eq!((pcm.channels(), pcm.rate(), pcm.frames()), (1, 48_000, FRAMES as u64));
    let mut first = vec![0.0_f32; 200];
    pcm.read(0, &mut first);
    assert!(first.iter().enumerate().all(|(i, s)| *s == (i % 100) as f32 / 200.0));
    assert!(cache.peaks(SHA).is_some(), "the installed peaks verify");
    let left: Vec<_> = std::fs::read_dir(&folder.0)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "temporary files left: {left:?}");
}

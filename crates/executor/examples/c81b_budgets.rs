//! M8 C8.1b, plan §10: two of the sound budgets, printed as one JSON receipt; run pinned both ways
//! (`scripts/pinned-receipt.ps1`, F-39), the worse compared.
//!
//! - **The mixer at 32 audible placements** (engineering bound: at most 25 % of the block's duration, so the feeder
//!   keeps the device fed): `tt_audio::mixer::render` of the 10 ms block the feeder renders, 2,000 consecutive blocks
//!   of 32 voices (16 stereo at 44.1 kHz, resampled; 16 mono at 48 kHz), each with an envelope and a volume.
//! - **An import's preparation** (F-134; design note 1 §3.6): the plan's largest fixtures, a 60-minute stereo 48 kHz
//!   WAV and a 10-minute MP3 (the CC0 clip of `tests/fixtures/audio` repeated), cold (not yet decoded into the per-user
//!   cache) and warm, through `sound.asset.import` (the same preparation as `sound.import`, without a placement). Past
//!   100 ms the window shows the preparation's progress beside Cancel; the figure says how long that is.
//!
//! It writes about 2 GB of temporary files and removes them. Run:
//! `cargo run --release -p tt-executor --example c81b_budgets > c81b-budgets.json`.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_possible_truncation,
    missing_docs,
    reason = "measurement tool"
)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tt_audio::decode::Pcm;
use tt_audio::envelope::EnvPoint;
use tt_audio::mixer::{MIX_RATE, Mix, Voice, render};
use tt_audio::source::Source;
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

/// The feeder's block: 10 ms.
const BLOCK: usize = (MIX_RATE as usize) / 100;
const BLOCKS: usize = 2000;
const VOICES: usize = 32;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn quantile(v: &[f64], q: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s.get(((s.len().saturating_sub(1)) as f64 * q).round() as usize).copied().unwrap_or(f64::NAN)
}

/// A source of `seconds` of a sweep at `rate`.
fn source(seconds: usize, channels: u16, rate: u32, seed: usize) -> Arc<dyn Source> {
    let frames = seconds * rate as usize;
    let c = usize::from(channels);
    let samples = (0..frames * c).map(|i| ((((i + seed) * 7) % 2000) as f32 / 1000.0 - 1.0) * 0.1).collect();
    Arc::new(Pcm { channels, rate, samples })
}

fn mixer() -> Value {
    let voices: Vec<Voice> = (0..VOICES)
        .map(|i| {
            let (channels, rate) = if i % 2 == 0 { (2, 44_100) } else { (1, 48_000) };
            Voice {
                start_frame: 1 + (i as u32 % 4),
                stop_frame: 24 * 30,
                in_point: 0.05 * i as f64 % 1.0,
                out_point: 8.0,
                loops: 3,
                volume: (i as f64 % 20.0) - 10.0,
                envelope: vec![
                    EnvPoint { time: 0.0, left: 0.0, right: 0.0 },
                    EnvPoint { time: 0.5, left: 1.0, right: 0.8 },
                    EnvPoint { time: 7.5, left: 0.6, right: 1.0 },
                ],
                source: source(10, channels, rate, i * 131),
            }
        })
        .collect();
    let mix = Mix { fps: 24.0, voices };
    let mut out = vec![0.0f32; BLOCK * 2];
    let mut ms = Vec::with_capacity(BLOCKS);
    // FNV-1a over every sample's bits: the same figure before and after a change to the mixer's speed.
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    // From 0.25 s, past every start, for 20 s.
    let first = (MIX_RATE / 4) as u64;
    for b in 0..BLOCKS {
        let at = Instant::now();
        render(&mix, first + (b * BLOCK) as u64, &mut out);
        ms.push(at.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(&out);
        for s in &out {
            digest = (digest ^ u64::from(s.to_bits())).wrapping_mul(0x0100_0000_01b3);
        }
    }
    let block_ms = 1000.0 * BLOCK as f64 / f64::from(MIX_RATE);
    let p99 = quantile(&ms, 0.99);
    json!({
        "voices": VOICES,
        "blockMs": block_ms,
        "blocks": BLOCKS,
        "renderMs": { "p50": quantile(&ms, 0.5), "p99": p99, "max": ms.iter().copied().fold(0.0, f64::max) },
        "shareOfBlockP99": p99 / block_ms,
        "samplesDigest": format!("{digest:016x}"),
        "bound": { "shareOfBlock": 0.25 },
        "ok": p99 <= 0.25 * block_ms,
    })
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_wav(path: &Path, seconds: u64) {
    let bytes = seconds * 48_000 * 4;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    f.write_all(b"RIFF").unwrap();
    f.write_all(&u32::try_from(36 + bytes).unwrap().to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&2u16.to_le_bytes()).unwrap();
    f.write_all(&48_000u32.to_le_bytes()).unwrap();
    f.write_all(&192_000u32.to_le_bytes()).unwrap();
    f.write_all(&4u16.to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&u32::try_from(bytes).unwrap().to_le_bytes()).unwrap();
    let mut block = Vec::with_capacity(48_000 * 4);
    for s in 0..seconds {
        block.clear();
        for i in 0..48_000u64 {
            let v = ((((i * (s % 50 + 1)) % 400) as i32 - 200) * 120) as i16;
            block.extend_from_slice(&v.to_le_bytes());
            block.extend_from_slice(&(-v).to_le_bytes());
        }
        f.write_all(&block).unwrap();
    }
    f.flush().unwrap();
}

/// About `seconds` of MP3: the CC0 clip repeated (its ID3 tag, if any, left out of the copies).
fn write_mp3(h: &ExecutorHandle, dir: &Path, path: &Path, seconds: f64) -> u64 {
    let clip =
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/audio/cc0-hesternal.mp3")).unwrap();
    let body = if clip.starts_with(b"ID3") && clip.len() > 10 {
        let size = clip[6..10].iter().fold(0usize, |a, b| (a << 7) | usize::from(b & 0x7f));
        clip[10 + size..].to_vec()
    } else {
        clip
    };
    let one = dir.join("one.mp3");
    std::fs::write(&one, &body).unwrap();
    let each = ok(h, "sound.asset.probe", json!({ "path": one.to_string_lossy() }))["durationSec"].as_f64().unwrap();
    let copies = (seconds / each).ceil() as u64;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for _ in 0..copies {
        f.write_all(&body).unwrap();
    }
    f.flush().unwrap();
    copies
}

fn import_times(h: &ExecutorHandle, path: &Path) -> Value {
    let mut out = serde_json::Map::new();
    for pass in ["cold", "warm"] {
        let at = Instant::now();
        let r = ok(h, "sound.asset.import", json!({ "path": path.to_string_lossy(), "allowLarge": true }));
        let ms = at.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(r["reusedAsset"], json!(pass == "warm"), "{r}");
        out.insert(format!("{pass}Ms"), json!(ms));
    }
    out.insert("bytes".into(), json!(std::fs::metadata(path).unwrap().len()));
    Value::Object(out)
}

fn imports() -> Value {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = Folder(std::env::temp_dir().join(format!("tt-c81b-budgets-{}-{n}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(120) }).unwrap();
    ok(&h, "project.create", json!({ "name": "Budgets", "onUnsaved": "discard" }));
    let wav = dir.0.join("sixty-minutes.wav");
    write_wav(&wav, 3600);
    let wav_times = import_times(&h, &wav);
    let mp3 = dir.0.join("ten-minutes.mp3");
    let copies = write_mp3(&h, &dir.0, &mp3, 600.0);
    let mut mp3_times = import_times(&h, &mp3);
    mp3_times["copiesOfTheClip"] = json!(copies);
    let worst = [&wav_times, &mp3_times]
        .iter()
        .flat_map(|t| [t["coldMs"].as_f64().unwrap(), t["warmMs"].as_f64().unwrap()])
        .fold(0.0, f64::max);
    json!({
        "wav60MinStereo48k": wav_times,
        "mp310Min": mp3_times,
        "worstMs": worst,
        "jobBoundMs": 100,
        "progressShown": worst > 100.0,
    })
}

fn main() {
    let cores = std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned());
    eprintln!("mixer...");
    let mixer = mixer();
    // `TT_BUDGETS_ONLY=mixer` leaves the imports out (a quick check of the mixer alone).
    let imports = if std::env::var("TT_BUDGETS_ONLY").as_deref() == Ok("mixer") {
        Value::Null
    } else {
        eprintln!("imports...");
        imports()
    };
    let receipt = json!({ "cores": cores, "mixer": mixer, "imports": imports });
    println!("{}", serde_json::to_string_pretty(&receipt).unwrap());
}

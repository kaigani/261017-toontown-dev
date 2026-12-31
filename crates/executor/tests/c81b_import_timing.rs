//! M8 C8.1b (F-134; design note 1 §3.6): how long an import's preparation takes on the plan's largest fixtures, a
//! 60-minute stereo 48 kHz WAV and a 10-minute MP3, cold (not yet in the per-user PCM cache) and warm. The preparation
//! runs on the caller's thread before the document thread; past 100 ms the window shows its progress with Cancel.
//!
//! Ignored: it writes about 2 GB of temporary files (deleted at the end). Run by hand, in release:
//! `cargo test -j 6 --release -p tt-executor --features test-hooks --test c81b_import_timing -- --ignored --nocapture`
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use common::*;
use serde_json::json;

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

/// A stereo 48 kHz 16-bit WAV of `seconds`, a slow sweep (not silence: nothing is shortened by a run of zeros).
fn write_wav(path: &Path, seconds: u64) {
    let frames = seconds * 48_000;
    let bytes = frames * 4;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    f.write_all(b"RIFF").unwrap();
    f.write_all(&u32::try_from(36 + bytes).unwrap().to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    for v in [16u32.to_le_bytes().as_slice(), &1u16.to_le_bytes(), &2u16.to_le_bytes()] {
        f.write_all(v).unwrap();
    }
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

/// About `seconds` of MP3: the CC0 clip's frames repeated (an ID3 tag at its head is left out of the copies).
fn write_mp3(path: &Path, seconds: u64) -> u64 {
    let clip =
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/audio/cc0-hesternal.mp3")).unwrap();
    let body = if clip.starts_with(b"ID3") && clip.len() > 10 {
        let size = clip[6..10].iter().fold(0usize, |a, b| (a << 7) | usize::from(b & 0x7f));
        &clip[10 + size..]
    } else {
        &clip[..]
    };
    // The clip's length from a probe of it alone.
    let h = fixture();
    let dir = Folder::new("mp3probe");
    let one = dir.0.join("one.mp3");
    std::fs::write(&one, body).unwrap();
    let probe = ok(&h, "sound.asset.probe", json!({ "path": one.to_string_lossy() }));
    let each = probe["durationSec"].as_f64().unwrap();
    let copies = ((seconds as f64) / each).ceil() as u64;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    for _ in 0..copies {
        f.write_all(body).unwrap();
    }
    f.flush().unwrap();
    copies
}

fn time_import(path: &Path, what: &str) {
    let h = fixture();
    for pass in ["cold", "warm"] {
        let at = Instant::now();
        // The asset alone: the same preparation as `sound.import`, without a second hour-long placement in the scene.
        let r = ok(&h, "sound.asset.import", json!({ "path": path.to_string_lossy(), "allowLarge": true }));
        let ms = at.elapsed().as_secs_f64() * 1000.0;
        eprintln!("{what}, {pass}: {ms:.0} ms (reused: {})", r["reusedAsset"]);
    }
}

#[test]
#[ignore = "writes about 2 GB of temporary files; run by hand in release"]
fn import_preparation_on_the_largest_fixtures() {
    let dir = Folder::new("timing");
    let wav = dir.0.join("sixty-minutes.wav");
    write_wav(&wav, 3600);
    eprintln!("60-minute stereo 48 kHz WAV: {} bytes", std::fs::metadata(&wav).unwrap().len());
    time_import(&wav, "60-minute WAV");
    let mp3 = dir.0.join("ten-minutes.mp3");
    let copies = write_mp3(&mp3, 600);
    eprintln!("10-minute MP3: {} bytes, {copies} copies of the CC0 clip", std::fs::metadata(&mp3).unwrap().len());
    time_import(&mp3, "10-minute MP3");
}

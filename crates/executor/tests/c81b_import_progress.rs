//! M8 C8.1b (F-134; design note 1 §3.6): a sound import's preparation on the caller's thread can take seconds (a
//! 60-minute WAV took 4.6 s cold in release, the `c81b_budgets` example), so it tells its progress under the call's
//! `progress_key` and stops when its caller cancels: the window shows the progress beside Cancel.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::*;
use serde_json::json;
use tt_executor::{Invocation, InvokeOptions, Origin};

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

/// A stereo 48 kHz 16-bit WAV of `seconds` of a sweep.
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
    for i in 0..seconds * 48_000 {
        let v = (((i % 300) as i32 - 150) * 150) as i16;
        f.write_all(&v.to_le_bytes()).unwrap();
        f.write_all(&(-v).to_le_bytes()).unwrap();
    }
    f.flush().unwrap();
}

fn import(path: &Path, key: &str) -> Invocation {
    Invocation {
        command: "sound.asset.import".into(),
        params: json!({ "path": path.to_string_lossy() }),
        options: InvokeOptions { person: true, progress_key: Some(key.into()), ..InvokeOptions::default() },
        origin: Origin::User,
    }
}

/// Polls the progress under `key` until `stop` says so or `done` is set; answers every value seen.
fn watch(h: &tt_executor::ExecutorHandle, key: &str, done: &AtomicBool, stop: impl Fn(f64) -> bool) -> Vec<f64> {
    let mut seen = Vec::new();
    let until = Instant::now() + Duration::from_secs(120);
    while !done.load(Ordering::Acquire) && Instant::now() < until {
        if let Some(f) = h.preparation_progress(key) {
            if seen.last() != Some(&f) {
                seen.push(f);
            }
            if stop(f) {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    seen
}

#[test]
fn an_import_tells_its_preparation_progress_under_its_key_until_it_is_over() {
    let h = Arc::new(fixture());
    let dir = Folder::new("progress");
    let wav = dir.0.join("five-minutes.wav");
    write_wav(&wav, 300);
    let done = Arc::new(AtomicBool::new(false));
    let answer = Arc::new(Mutex::new(None));
    let worker = {
        let (h, done, answer, inv) = (h.clone(), done.clone(), answer.clone(), import(&wav, "w\u{1f}r1"));
        std::thread::spawn(move || {
            let env = h.invoke_served_until(inv, &|| false).0;
            *answer.lock().unwrap() = Some(env);
            done.store(true, Ordering::Release);
        })
    };
    let seen = watch(&h, "w\u{1f}r1", &done, |_| false);
    worker.join().unwrap();
    let env = answer.lock().unwrap().take().unwrap();
    assert!(env.is_ok(), "{env:?}");
    // Told as it went: several values, rising, inside 0..1; nothing once the call returned, nor under another key.
    assert!(seen.len() >= 3, "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    assert!(seen.iter().all(|f| (0.0..=1.0).contains(f)), "{seen:?}");
    assert!(seen.iter().any(|f| *f > 0.25 && *f < 1.0), "decoding is told, not only reading: {seen:?}");
    assert_eq!(h.preparation_progress("w\u{1f}r1"), None);
    assert_eq!(h.preparation_progress("w\u{1f}r2"), None);
}

#[test]
fn a_cancel_while_the_file_is_decoded_stops_the_import_and_adds_nothing() {
    let h = Arc::new(fixture());
    let dir = Folder::new("cancel");
    let wav = dir.0.join("five-minutes.wav");
    write_wav(&wav, 300);
    let count = |h: &tt_executor::ExecutorHandle| {
        ok(h, "sound.asset.list", json!({}))["assets"].as_array().map(Vec::len).unwrap_or_default()
    };
    let before = count(&h);
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let answer = Arc::new(Mutex::new(None));
    let worker = {
        let (h, cancel, done, answer, inv) =
            (h.clone(), cancel.clone(), done.clone(), answer.clone(), import(&wav, "w\u{1f}r7"));
        std::thread::spawn(move || {
            let at = Instant::now();
            let env = h.invoke_served_until(inv, &|| cancel.load(Ordering::Acquire)).0;
            *answer.lock().unwrap() = Some((env, at));
            done.store(true, Ordering::Release);
        })
    };
    // Cancelled once the decode is under way (past the read's share).
    let seen = watch(&h, "w\u{1f}r7", &done, |f| f > 0.3);
    let cancelled_at = Instant::now();
    cancel.store(true, Ordering::Release);
    worker.join().unwrap();
    let (env, _) = answer.lock().unwrap().take().unwrap();
    let stopped_in = cancelled_at.elapsed();
    assert!(seen.last().is_some_and(|f| *f > 0.3 && *f < 1.0), "cancelled mid-decode: {seen:?}");
    let e = env.error.as_ref().unwrap_or_else(|| panic!("a cancelled import answers an error: {env:?}"));
    assert_eq!(e.code, "command.timeout", "{e:?}");
    assert_eq!(e.details["reason"], "cancelled", "{e:?}");
    assert!(stopped_in < Duration::from_secs(2), "the decode stops at its next block: {stopped_in:?}");
    // Nothing added, nothing kept, nothing told.
    assert_eq!(count(&h), before, "no asset added");
    assert_eq!(h.prepared_sounds_held(), 0);
    assert_eq!(h.preparation_progress("w\u{1f}r7"), None);
    // The same file imported again afterwards is decoded whole (the cancelled decode left no cache entry).
    let r = ok(&h, "sound.asset.import", json!({ "path": wav.to_string_lossy() }));
    assert_eq!(r["reusedAsset"], false, "{r}");
    let probe = ok(&h, "sound.asset.get", json!({ "assetId": r["assetId"] }));
    assert!((probe["durationSec"].as_f64().unwrap() - 300.0).abs() < 1e-6, "{probe}");
}

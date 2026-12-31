#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tt_audio::output::CaptureOut;
use tt_executor::ExecutorHandle;

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        // Ruling H-26: Windows' clock moves in 100 ns ticks, so two folders made in one process at once had one name, and
        // one test's Drop removed the other's folder; a counter of the process's folders keeps each name its own.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let k = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!(
            "tt-r2-{}-{}-{k}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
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
fn wav(frames: usize, rate: u32) -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&(36 + frames as u32 * 2).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16_u32.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2_u16.to_le_bytes());
    b.extend_from_slice(&16_u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(frames as u32 * 2).to_le_bytes());
    for _ in 0..frames {
        b.extend_from_slice(&8192_i16.to_le_bytes());
    }
    b
}
fn setup() -> (ExecutorHandle, Folder, Value) {
    let h = fixture();
    let f = Folder::new();
    let r = ok(&h, "sound.import", json!({"path":f.file("short.wav",&wav(4800,48000)),"frame":1}));
    (h, f, r)
}

#[test]
fn twenty_four_callers_prepare_off_document_thread() {
    let h = fixture();
    let f = Folder::new();
    let path = f.file("queued.wav", &wav(4800, 48000));
    let before = h.sounds_prepared_on_document_thread();
    let workers: Vec<_> = (0..24)
        .map(|_| {
            let h = h.clone();
            let path = path.clone();
            std::thread::spawn(move || run(&h, "sound.asset.import", json!({"path":path})))
        })
        .collect();
    for worker in workers {
        assert!(worker.join().unwrap().is_ok());
    }
    assert_eq!(h.sounds_prepared_on_document_thread(), before);
    assert_eq!(h.prepared_sounds_held(), 0);
}

fn shared(root: &std::path::Path) -> ExecutorHandle {
    let h = ExecutorHandle::spawn_with_options(tt_executor::ExecutorOptions {
        config: tt_executor::ExecutorConfig { budget: Duration::from_secs(60) },
        persist: tt_executor::PersistOptions {
            user_dirs: Some(tt_persist::settings::UserDirs::under(root)),
            ..Default::default()
        },
    })
    .unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    h
}

#[test]
fn successive_projects_prune_then_rebuild_reopened_sound() {
    let f = Folder::new();
    let h = shared(&f.0.join("user"));
    let r = ok(&h, "sound.import", json!({"path":f.file("short.wav",&wav(4800,48000)),"frame":1}));
    let dir = h.set_pcm_folder_bound(1000).unwrap();
    let package = f.0.join("kept.animpkg").to_string_lossy().into_owned();
    let saved = ok(&h, "project.saveAs", json!({"path":package}));
    ok(&h, "job.wait", json!({"jobId":saved["jobId"],"timeoutMs":60000}));
    let sha = tt_persist::fsx::sha256(&wav(4800, 48000));
    for n in 0..3 {
        let options =
            tt_executor::OpenOptions { path: None, read_only: false, on_unsaved: tt_executor::UnsavedPolicy::Discard };
        assert!(
            h.open_document_with(tt_model::fixture::sample_document(1).unwrap(), options, tt_executor::Origin::User)
                .is_ok()
        );
        let bytes = wav(5000 + n, 48000);
        let keep = tt_persist::fsx::sha256(&bytes);
        ok(&h, "sound.import", json!({"path":f.file("other.wav",&bytes)}));
        let until = Instant::now() + Duration::from_secs(5);
        while dir.join(format!("{sha}.ttpcm")).exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!dir.join(format!("{sha}.ttpcm")).exists());
        assert!(dir.join(format!("{keep}.ttpcm")).exists());
    }
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    drop(h);
    let h = shared(&f.0.join("user"));
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    let opened = ok(&h, "project.open", json!({"path":package}));
    ok(&h, "job.wait", json!({"jobId":opened["jobId"],"timeoutMs":60000}));
    let w = ok(&h, "sound.waveform.get", json!({"placementId":r["placementId"],"startFrame":1,"endFrame":1}));
    assert!((w["frames"][0]["rmsDb"].as_f64().unwrap() - 20.0 * 0.25_f64.log10()).abs() < 0.001);
    assert!(dir.join(format!("{sha}.ttpcm")).exists());
}

#[test]
fn concurrent_executors_import_same_uncached_bytes_twenty_rounds() {
    use tt_audio::source::Source as _;
    let f = Folder::new();
    for round in 0..20 {
        let root = f.0.join(format!("round-{round}"));
        let a = shared(&root);
        let b = shared(&root);
        let bytes = wav(9600 + round, 48000);
        let sha = tt_persist::fsx::sha256(&bytes);
        let path = f.file("race.wav", &bytes);
        let gate = std::sync::Arc::new(std::sync::Barrier::new(2));
        let workers: Vec<_> = [a, b]
            .into_iter()
            .map(|h| {
                let gate = gate.clone();
                let path = path.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    run(&h, "sound.asset.import", json!({"path":path}))
                })
            })
            .collect();
        for worker in workers {
            assert!(worker.join().unwrap().is_ok(), "round {round}");
        }
        let cache = tt_audio::pcm_store::PcmCache::new(root.join("Cache/pcm"));
        let pcm = cache.open(&sha).unwrap();
        assert_eq!(pcm.frames(), (9600 + round) as u64);
        let mut samples = [0.0; 64];
        pcm.read(0, &mut samples);
        assert_eq!(samples, [0.25; 64]);
        assert!(cache.peaks(&sha).is_some());
        assert_eq!(
            std::fs::read_dir(cache.dir())
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| e.path().extension().is_some_and(|s| s == "ttpcm"))
                .count(),
            1
        );
    }
}
fn capture(h: &ExecutorHandle) -> CaptureOut {
    let c = CaptureOut::default();
    h.set_audio_out(Box::new(c.clone())).unwrap();
    c
}

#[test]
fn combined_set_crosses_three_neighbors_both_directions() {
    let (h, _f, r) = setup();
    let mut ids = vec![r["placementId"].clone()];
    for frame in [20, 40, 60] {
        ids.push(ok(&h,"sound.placement.add",json!({"elementId":r["elementId"],"assetId":r["assetId"],"frame":frame}))["placementId"].clone());
    }
    // Each id, including the lexical endpoints, traverses one, two and three neighbors.
    ids.sort_by_key(Value::to_string);
    for id in ids {
        let original = ok(&h, "sound.placement.get", json!({"placementId":id}));
        for destination in [80, 50, 30, 70, 10, 90] {
            let before = ok(&h, "sound.placement.list", json!({"elementId":r["elementId"]}));
            let moved = ok(
                &h,
                "sound.placement.set",
                json!({"placementId":id,"startFrame":destination,"stopFrame":destination+1,"inPoint":0.01,"volume":-23}),
            );
            assert_eq!(moved["startFrame"], destination);
            assert_eq!(moved["stopFrame"], destination + 1);
            assert_eq!(moved["volume"], -23);
            assert_eq!(moved["inPoint"], 0.01);
            let after = ok(&h, "sound.placement.list", json!({"elementId":r["elementId"]}));
            let others = |v: &Value| {
                v["placements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|p| p["placementId"] != id)
                    .cloned()
                    .collect::<Vec<_>>()
            };
            assert_eq!(others(&before), others(&after));
        }
        ok(
            &h,
            "sound.placement.set",
            json!({"placementId":id,"startFrame":original["startFrame"],"stopFrame":original["stopFrame"],"inPoint":0,"volume":0}),
        );
    }
}

#[test]
fn scrub_after_natural_loop_stop_and_silent_end() {
    for mode in 0..3 {
        let (h, _f, r) = setup();
        let c = if mode == 2 { None } else { Some(capture(&h)) };
        ok(&h, "sound.scrubbing.set", json!({"enabled":true}));
        let play = ok(&h, "sound.play", json!({"assetId":r["assetId"],"loop":mode==1}));
        h.sound_feed_now();
        if mode == 1 {
            ok(&h, "sound.stop", json!({"playbackId":play["playbackId"]}));
        }
        let c = c.unwrap_or_else(|| capture(&h));
        c.set_position(10000);
        h.sound_feed_now();
        let before = c.seen().blocks.len();
        ok(&h, "timeline.currentFrame.set", json!({"frame":2}));
        h.sound_feed_now();
        assert_eq!(c.seen().blocks.len(), before + 1, "mode {mode}");
        let seen = c.seen();
        let (at, block) = seen.blocks.last().unwrap();
        assert_eq!(*at, c.seen().position);
        assert!(block.iter().any(|v| *v > 0.2));
    }
}

#[test]
fn hour_bucket_and_per_frame_queries_release_document_thread() {
    let (h, f, r) = setup();
    let asset =
        ok(&h, "sound.asset.import", json!({"path":f.file("hour.wav",&wav(8000*3600,8000))}))["assetId"].clone();
    for params in
        [json!({"assetId":asset,"bucketSeconds":3600}), json!({"elementId":r["elementId"],"startFrame":1,"endFrame":2})]
    {
        h.hold_pictures(true);
        let worker = {
            let h = h.clone();
            std::thread::spawn(move || ok(&h, "sound.waveform.get", params))
        };
        let held = h.wait_pictures_held(1, Duration::from_secs(30));
        let start = Instant::now();
        let state = run(&h, "playback.state.get", json!({}));
        let elapsed = start.elapsed();
        h.hold_pictures(false);
        let answer = worker.join().unwrap();
        assert!(held && state.is_ok());
        assert!(elapsed < Duration::from_secs(1));
        for frame in answer["frames"].as_array().unwrap() {
            assert!((frame["rmsDb"].as_f64().unwrap() - 20.0 * 0.25_f64.log10()).abs() < 0.001);
        }
    }
}

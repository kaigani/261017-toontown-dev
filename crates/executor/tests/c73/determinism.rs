//! Every preset's simulation, number for number (design note `reviews/M7-design-particles.md` §3 and §11; G-31): at three
//! frames against the recorded hashes, which a debug and a release build on both systems compare, and the same whether a
//! frame is asked first, after a later one, at the end of a run from the first, or of the saved project opened again.
//!
//! `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --test c73_particles determinism` records the hashes again; a changed one
//! is named in the handoff with its reason.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use sha2::Digest;
use tt_executor::ExecutorHandle;

use crate::c13_support::{job_ok, spawn, tmp};
use crate::common::*;
use crate::support::*;

const TYPES: [&str; 12] = [
    "rain",
    "snow",
    "hail",
    "fog",
    "cloud",
    "eruption",
    "shatter",
    "magic",
    "explosion",
    "splash",
    "fire",
    "celestial",
];
/// The recorded frames: just begun, past the first kept state, and later still.
const FRAMES: [i64; 3] = [4, 27, 60];
/// The block's last frame, 50 after the middle one.
const LAST: i64 = 77;

/// The built-in presets of a type by name, each on an effect of its own.
fn made(h: &ExecutorHandle, ty: &str) -> Vec<(String, String)> {
    let nature = ["rain", "snow", "hail", "fog", "cloud", "eruption"].contains(&ty);
    let kind = if nature { "natureParticles" } else { "actionParticles" };
    let list = ok(h, "fx.preset.list", json!({ "particleType": ty, "source": "builtin" }))["presets"].clone();
    let one = |p: &Value| {
        let preset = p["id"].as_str().unwrap().to_owned();
        let blocks = json!([{ "type": ty, "seed": 5, "static": { "duration": LAST } }]);
        let id = effect(h, kind, json!({ "startFrame": 1, "blocks": blocks }));
        ok(h, "fx.preset.apply", json!({ "effectId": id, "presetId": preset, "frame": 1 }));
        (preset, id)
    };
    list.as_array().unwrap().iter().map(one).collect()
}

/// What the block holds at a frame, every number in full, in 16 digits.
fn hash(h: &ExecutorHandle, id: &str, frame: i64) -> String {
    let all = ok(h, "fx.particles.get", json!({ "effectId": id, "frame": frame }));
    assert_eq!(all["truncated"], json!(false), "{id} {frame}");
    let text = json!([all["count"], all["particles"]]).to_string();
    sha2::Sha256::digest(text).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

#[test]
fn every_preset_is_the_recorded_one_however_it_is_asked() {
    let update = std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1");
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/c73/snapshots.json");
    let mut now: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut alive = 0;
    for ty in TYPES {
        // Each frame asked of a simulation that has not begun: an engine for each.
        let cold: Vec<_> = FRAMES
            .iter()
            .map(|&f| {
                let h = fixture();
                let all = made(&h, ty);
                all.iter().map(|(_, id)| hash(&h, id, f)).collect::<Vec<_>>()
            })
            .collect();
        let d = tmp();
        let h = spawn(&d);
        let doc = tt_model::fixture::sample_document(1).unwrap();
        assert!(h.open_document(doc, None, false).is_ok());
        let all = made(&h, ty);
        let path = d.join(format!("{ty}.animpkg")).to_string_lossy().into_owned();
        job_ok(&h, "project.saveAs", json!({ "path": path }));
        let again = spawn(&d);
        job_ok(&again, "project.open", json!({ "path": path }));
        for (i, (preset, id)) in all.iter().enumerate() {
            let want: Vec<String> = cold.iter().map(|c| c[i].clone()).collect();
            let of = |h: &ExecutorHandle| FRAMES.map(|f| hash(h, id, f)).to_vec();
            // After the last frame, so from a kept state or from the start again.
            hash(&h, id, LAST);
            assert_eq!(of(&h), want, "{preset} after a later frame");
            // Frame by frame from the first, in the project opened again.
            for f in 1..FRAMES[2] {
                let one = hash(&again, id, f);
                if let Some(at) = FRAMES.iter().position(|&x| x == f) {
                    assert_eq!(one, want[at], "{preset} in a run, reopened, at {f}");
                }
            }
            assert_eq!(of(&again), want, "{preset} reopened");
            alive += usize::from(want.windows(2).all(|w| w[0] != w[1]));
            now.insert(preset.clone(), want);
        }
    }
    assert_eq!(now.len(), 150);
    // A hash that stood still would prove little: what moves differs from frame to frame.
    assert!(alive >= 140, "{alive}");
    if update {
        std::fs::write(&file, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
        return;
    }
    let kept = std::fs::read(&file).expect("tests/golden/c73/snapshots.json (TT_UPDATE_GOLDEN=1 records it)");
    let kept: BTreeMap<String, Vec<String>> = serde_json::from_slice(&kept).unwrap();
    let changed: Vec<_> = now.iter().filter(|(k, v)| kept.get(*k) != Some(v)).map(|(k, _)| k).collect();
    assert!(changed.is_empty() && kept.len() == now.len(), "changed: {changed:?}");
}

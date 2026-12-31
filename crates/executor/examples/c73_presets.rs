//! M7 C7.3a: every built-in particle preset at three frames, for the contact sheets of the hand script
//! `reviews/manual/M7/C7.3-particles.md` (`scripts/c73-contact-sheets.py` runs this and lays them out).
//!
//! Run: `cargo run --release -p tt-executor --example c73_presets -- <empty folder> [types]`, the
//! types with commas between them, all without. It writes
//! `<type>/<number>-<preset's name>-<frame>.png`, 320 x 180, over a grey where the preset has no sky of its own.
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used, missing_docs, reason = "measurement tool")]

use std::path::PathBuf;

use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

const FRAMES: [i64; 3] = [6, 24, 60];

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).expect("the folder to write to"));
    let wanted = std::env::args().nth(2).unwrap_or_default();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    let mut all = 0;
    // The list is a project's: its saved presets stand beside the built-in ones.
    ok(&h, "project.create", json!({ "name": "Presets", "onUnsaved": "discard" }));
    for (effect, types) in [
        ("natureParticles", ["rain", "snow", "hail", "fog", "cloud", "eruption"]),
        ("actionParticles", ["shatter", "magic", "explosion", "splash", "fire", "celestial"]),
    ] {
        for ty in types.into_iter().filter(|t| wanted.is_empty() || wanted.split(',').any(|w| w == *t)) {
            let folder = out.join(ty);
            std::fs::create_dir_all(&folder).unwrap();
            let list = ok(&h, "fx.preset.list", json!({ "particleType": ty, "source": "builtin" }))["presets"].clone();
            for (i, p) in list.as_array().unwrap().iter().enumerate() {
                ok(&h, "project.create", json!({ "name": "Presets", "onUnsaved": "discard" }));
                let blocks = json!([{ "type": ty, "seed": 5, "static": { "duration": 72 } }]);
                let made = ok(&h, "fx.create", json!({ "type": effect, "startFrame": 1, "blocks": blocks }));
                let id = &made["effectIds"][0];
                ok(&h, "fx.preset.apply", json!({ "effectId": id, "presetId": p["id"], "frame": 1 }));
                let name = p["name"].as_str().unwrap().replace('/', " ");
                for frame in FRAMES {
                    let path = folder.join(format!("{i:02}-{name}-{frame:02}.png"));
                    let picture = json!({ "frame": frame, "width": 320, "height": 180, "background": "#5C6B78FF",
                                          "output": "file", "path": path.to_string_lossy(), "onConflict": "overwrite" });
                    ok(&h, "render.frame.run", picture);
                }
                all += 1;
            }
        }
    }
    println!("{all} presets in {}", out.display());
}

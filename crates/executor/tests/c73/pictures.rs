//! Goldens of the particle types and how their batch stands in the picture (06 §3.8; G-31 conditions 5 and 8): built by
//! commands, compared byte for byte with the PNGs in `tests/golden/c73/` on every operating system. No text, no fonts.
//!
//! `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --test c73_goldens goldens` records them again; a changed golden is named
//! in the checkpoint's handoff with its reason and its changed-pixel count (plan §8.3).

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::clear;
use crate::common::*;
use crate::support::*;

/// A particle effect over frames 1 to 48 of an empty scene, one block of a type, made as a person's would be.
fn block(h: &ExecutorHandle, ty: &str, variant: Option<&str>, fixed: Value) -> (String, String) {
    const NATURE: [&str; 6] = ["rain", "snow", "hail", "fog", "cloud", "eruption"];
    let effect_type = if NATURE.contains(&ty) { "natureParticles" } else { "actionParticles" };
    let mut of = json!({ "type": ty, "seed": 1234, "static": { "duration": 48 } });
    if let Some(v) = variant {
        of["variant"] = json!(v);
    }
    let id = effect(h, effect_type, json!({ "startFrame": 1, "blocks": [of] }));
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].as_str().unwrap().to_owned();
    if fixed.as_object().is_some_and(|f| !f.is_empty()) {
        ok(h, "fx.block.set", json!({ "blockId": b, "values": fixed }));
    }
    (id, b)
}

/// The frame as a PNG, 480 pixels wide.
fn shot(h: &ExecutorHandle, frame: i64) -> Vec<u8> {
    let p = json!({ "sceneId": INTRO, "frame": frame, "width": 480, "height": 270 });
    tt_persist::b64::decode(ok(h, "render.frame.run", p)["data"].as_str().unwrap()).unwrap()
}

/// Every type with every variant.
fn kinds() -> Vec<(&'static str, Option<&'static str>)> {
    let mut out: Vec<_> =
        ["rain", "snow", "hail", "fog", "cloud", "eruption", "shatter", "splash"].map(|t| (t, None)).into();
    for (ty, names) in [
        ("magic", &["glitter", "bubbles", "radiatingStars", "spinningStars", "circlingStars"][..]),
        ("explosion", &["blast", "electricSparks", "fireworks"]),
        ("fire", &["flame", "smoke", "sparks"]),
        ("celestial", &["fireBurst", "lightBurst", "meteorRain"]),
    ] {
        out.extend(names.iter().map(|n| (ty, Some(*n))));
    }
    out
}

/// A look at every type at three frames: PNGs in the folder `TT_C73_LOOK` names. Not a check.
#[test]
fn look() {
    let Ok(out) = std::env::var("TT_C73_LOOK") else { return };
    let h = fixture();
    clear(&h);
    for f in [3, 44, 44, 100, 3, 3, 44, 1, 20] {
        let started = std::time::Instant::now();
        shot(&h, f);
        println!("nothing {f}: {:?}", started.elapsed());
    }
    if out.is_empty() {
        return;
    }
    for (ty, variant) in kinds() {
        let h = fixture();
        clear(&h);
        let background =
            if matches!(ty, "hail" | "fog" | "cloud" | "splash") { "lightSkyGradient" } else { "darkSkyGradient" };
        block(&h, ty, variant, json!({ "background": background }));
        let name = variant.map_or_else(|| ty.to_owned(), |v| format!("{ty}-{v}"));
        for f in [3, 16, 44] {
            let started = std::time::Instant::now();
            std::fs::write(format!("{out}/{name}-{f:02}.png"), shot(&h, f)).unwrap();
            println!("{name} {f}: {:?}", started.elapsed());
        }
    }
}

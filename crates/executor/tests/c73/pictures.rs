//! Goldens of the particle types and how their batch stands in the picture (06 §3.8; G-31 conditions 5 and 8): built by
//! commands, compared byte for byte with the PNGs in `tests/golden/c73/` on every operating system. No text, no fonts.
//!
//! `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --test c73_goldens goldens` records them again; a changed golden is named
//! in the checkpoint's handoff with its reason and its changed-pixel count (plan §8.3).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{clear, solids, square};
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

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/c73")
}

fn sha(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The frame as a PNG, a sixth of the scene's output size.
fn shot(h: &ExecutorHandle, frame: i64) -> Vec<u8> {
    let p = json!({ "sceneId": INTRO, "frame": frame, "width": 320, "height": 180, "background": "transparent" });
    tt_persist::b64::decode(ok(h, "render.frame.run", p)["data"].as_str().unwrap()).unwrap()
}

fn over(h: &ExecutorHandle, ty: &str, name: &str, of: &str, params: Value) -> String {
    effect(h, ty, json!({ "name": name, "childIds": [of], "startFrame": 1, "duration": 48, "params": params }))
}

/// A drawing of a filled square with a thick pencil cross over it; `turned` gives a drawing that reads as another.
fn artwork(h: &ExecutorHandle, name: &str, half: f64, turned: bool) -> String {
    let c = solids(h, 2);
    let (fill, line) = if turned { (&c[1].0, &c[0].0) } else { (&c[0].0, &c[1].0) };
    let id = square(h, name, half, fill);
    let line = |from: [f64; 2], to: [f64; 2]| {
        ok(
            h,
            "draw.stroke.add",
            json!({ "elementId": id, "frame": 1, "kind": "pencil", "fit": false, "layer": "new", "thickness": half / 5.0,
                "colourId": line, "points": [{ "x": from[0], "y": from[1] }, { "x": to[0], "y": to[1] }] }),
        );
    };
    if turned {
        line([0.0, -half], [0.0, half]);
    } else {
        line([-half, -half], [half, half]);
        line([-half, half], [half, -half]);
    }
    id
}

fn attach(h: &ExecutorHandle, effect: &str, elements: &[&str]) {
    ok(h, "fx.paramElement.add", json!({ "effectId": effect, "slot": "sprites", "elementIds": elements }));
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

type Case = (String, Box<dyn Fn(&ExecutorHandle)>, i64);

/// One frame of every type and variant, and of what stands around a batch.
fn cases() -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for (ty, variant) in kinds() {
        let name = variant.map_or_else(|| ty.to_owned(), |v| format!("{ty}-{v}"));
        let make = move |h: &ExecutorHandle| {
            // A fall that has reached the picture.
            let fixed =
                if matches!(ty, "rain" | "snow" | "hail") { json!({ "simulationStart": -90 }) } else { json!({}) };
            block(h, ty, variant, fixed);
        };
        // Bubbles rise into the picture from under it, rockets burst, smoke climbs.
        let late = matches!(variant, Some("bubbles" | "fireworks" | "meteorRain" | "smoke"));
        let frame = if late { 44 } else { 16 };
        out.push((name, Box::new(make), frame));
    }
    let mut case = |name: &str, frame: i64, make: fn(&ExecutorHandle)| {
        out.push((name.to_owned(), Box::new(make), frame));
    };
    case("on-a-dark-sky", 16, |h| {
        block(h, "snow", None, json!({ "background": "darkSkyGradient", "simulationStart": -90 }));
    });
    case("on-a-light-sky", 16, |h| {
        block(h, "hail", None, json!({ "background": "lightSkyGradient" }));
    });
    // Half of them are fading at any frame, each as one picture.
    case("fading", 24, |h| {
        block(h, "magic", Some("radiatingStars"), json!({ "fade": true, "lifetimeFrames": 12 }));
    });
    // Puffs that stand half outside the frame, under each scope.
    case("blurred-at-the-edge", 10, |h| {
        let (id, _) = block(h, "fog", None, json!({}));
        over(h, "blur", "Haze", &id, json!({ "radius": 60 }));
    });
    case("clipped-at-the-edge", 10, |h| {
        let (id, _) = block(h, "fog", None, json!({}));
        let clip = over(h, "clipping", "Pane", &id, json!({}));
        let c = solids(h, 1);
        let hole = square(h, "Hole", 300.0, &c[0].0);
        let at = json!({ "nodeIds": [hole], "target": "static", "position": { "x": 5, "y": 3 }, "rotation": 20 });
        ok(h, "anim.transform.set", at);
        ok(h, "fx.paramElement.add", json!({ "effectId": clip, "slot": "mask", "elementIds": [hole] }));
    });
    case("shadow-at-the-edge", 10, |h| {
        let (id, _) = block(h, "cloud", None, json!({}));
        let shade = over(h, "dropShadow", "Shade", &id, json!({ "colour": "#102030FF", "opacity": 70 }));
        ok(h, "fx.dropShadow.transform.set", json!({ "effectId": shade, "offset": { "x": 1.5, "y": -1 } }));
    });
    case("half-clear", 16, |h| {
        let (id, _) = block(h, "rain", None, json!({}));
        over(h, "colourTransform", "Thin", &id, json!({ "multAlpha": 0.4, "addRed": 120, "flatten": false }));
    });
    // Two drawings as the sprites of a fall.
    case("own-sprites", 16, |h| {
        let (id, _) = block(h, "hail", None, json!({}));
        let (a, b) = (artwork(h, "Tile", 30.0, false), artwork(h, "Chip", 20.0, true));
        attach(h, &id, &[&a, &b]);
    });
    case("shatter-of-a-drawing", 8, |h| {
        let (id, _) = block(h, "shatter", None, json!({ "maxParticles": 60 }));
        attach(h, &id, &[&artwork(h, "Pane", 300.0, false)]);
    });
    case("shatter-along-another-drawing", 8, |h| {
        let (id, _) = block(h, "shatter", None, json!({}));
        let pane = artwork(h, "Pane", 300.0, false);
        // Its shapes: three overlapping boxes, whose closed regions are the pieces.
        let cracks = artwork(h, "Cracks", 300.0, true);
        for (x, y) in [(-200.0, -250.0), (-40.0, -60.0)] {
            let (from, to) = (json!({ "x": x, "y": y }), json!({ "x": x + 260.0, "y": y + 230.0 }));
            let p = json!({ "elementId": cracks, "frame": 1, "from": from, "to": to, "layer": "auto" });
            ok(h, "draw.rectangle.add", p);
        }
        attach(h, &id, &[&pane, &cracks]);
    });
    out
}

/// Every golden, twice in one process, and no two of them alike.
#[test]
fn particle_goldens_match_byte_for_byte() {
    let update = std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1");
    let index_path = dir().join("index.json");
    let mut index: BTreeMap<String, Value> = if update {
        BTreeMap::new()
    } else {
        let bytes = std::fs::read(&index_path).expect("tests/golden/c73/index.json (TT_UPDATE_GOLDEN=1 records it)");
        serde_json::from_slice(&bytes).unwrap()
    };
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut mismatches = Vec::new();
    let empty = {
        let h = fixture();
        clear(&h);
        sha(&shot(&h, 16))
    };
    for (name, make, frame) in cases() {
        let h = fixture();
        clear(&h);
        make(&h);
        let png = shot(&h, frame);
        assert_eq!(sha(&shot(&h, frame)), sha(&png), "{name}: a second render");
        assert_ne!(sha(&png), empty, "{name} shows nothing");
        let other = seen.insert(sha(&png), name.clone());
        assert_eq!(other, None, "{name} is the picture of another");
        let file = dir().join(format!("{name}.png"));
        if update {
            std::fs::create_dir_all(dir()).unwrap();
            std::fs::write(&file, &png).unwrap();
            index.insert(name, json!({ "frame": frame, "sha256": sha(&png), "bytes": png.len() }));
            continue;
        }
        let want = std::fs::read(&file).unwrap_or_default();
        if want != png {
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/c73-golden-diff");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join(format!("{name}.png")), &png).unwrap();
            mismatches.push(format!("{name}: {} vs golden {}", sha(&png), sha(&want)));
        }
        assert_eq!(index[&name]["sha256"].as_str(), Some(sha(&want).as_str()), "{name}: index and file agree");
    }
    if update {
        std::fs::write(&index_path, serde_json::to_string_pretty(&index).unwrap() + "\n").unwrap();
    }
    assert!(mismatches.is_empty(), "golden mismatches (images in target/c73-golden-diff/):\n{}", mismatches.join("\n"));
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

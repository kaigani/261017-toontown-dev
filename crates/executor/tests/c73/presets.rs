//! The presets of particle blocks (06 §3.7, §3.8.5; G-31 item 11; design note §7): the coverage line by line, applying
//! one, saving one, starting a block from one, the palettes they bring, and their pictures.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c13_support::job_ok;
use crate::common::*;
use crate::support::*;

const NATURE: [&str; 6] = ["rain", "snow", "hail", "fog", "cloud", "eruption"];
const ACTION: [&str; 6] = ["shatter", "magic", "explosion", "splash", "fire", "celestial"];
/// The default preset of each type.
const DEFAULT: [&str; 12] = [
    "builtin.rain.normal",
    "builtin.snow.normal",
    "builtin.hail.normal",
    "builtin.fog.normal",
    "builtin.cloud.normal",
    "builtin.eruption.normal",
    "builtin.shatter.masonry.medium",
    "builtin.magic.glitter.normal",
    "builtin.explosion.blast.normal",
    "builtin.splash.water.medium",
    "builtin.fire.flame.normal",
    "builtin.celestial.fireBurst.normal",
];

fn listed(h: &ExecutorHandle, ty: &str, tags: &[&str]) -> Vec<Value> {
    let p = json!({ "particleType": ty, "source": "builtin", "tags": tags });
    ok(h, "fx.preset.list", p)["presets"].as_array().unwrap().clone()
}

fn preset(h: &ExecutorHandle, id: &str) -> Value {
    ok(h, "fx.preset.get", json!({ "presetId": id }))
}

fn effect_type(ty: &str) -> &'static str {
    if NATURE.contains(&ty) { "natureParticles" } else { "actionParticles" }
}

/// A particle effect over frames 5 to 28 with one block of a type.
fn made(h: &ExecutorHandle, ty: &str) -> (String, String) {
    let blocks = json!([{ "type": ty, "seed": 5, "static": { "duration": 24 } }]);
    let id = effect(h, effect_type(ty), json!({ "startFrame": 5, "blocks": blocks }));
    let b = block(h, &id)["id"].as_str().unwrap().to_owned();
    (id, b)
}

fn block(h: &ExecutorHandle, effect: &str) -> Value {
    ok(h, "fx.block.get", json!({ "effectId": effect, "frame": 5 }))
}

fn apply(h: &ExecutorHandle, effect: &str, preset: &str) -> Value {
    ok(h, "fx.preset.apply", json!({ "effectId": effect, "presetId": preset, "frame": 5 }))
}

/// What a block has beside its identity.
fn look(mut b: Value) -> Value {
    for own in ["id", "index", "seed", "presetId"] {
        b.as_object_mut().unwrap().remove(own);
    }
    b
}

fn palettes(h: &ExecutorHandle) -> Vec<(String, String)> {
    let doc = h.snapshot().unwrap().unwrap();
    doc.palettes().map(|p| (p.id().as_str().to_owned(), p.name().clone())).collect()
}

fn tagged(p: &Value, tag: &str) -> bool {
    p["tags"].as_array().unwrap().iter().any(|t| t == tag)
}

// ----- coverage (06 lines 563 to 582) -------------------------------------------------------------------------------

/// "at least 9", "its standard look in three strengths, one of which is the type's default preset".
#[test]
fn every_type_has_nine_presets_and_its_look_in_three_strengths() {
    let h = fixture();
    let mut all = 0;
    for (ty, default) in NATURE.iter().chain(&ACTION).zip(DEFAULT) {
        let list = listed(&h, ty, &[]);
        assert!(list.len() >= 9, "{ty}: {}", list.len());
        all += list.len();
        let names: BTreeSet<&str> = list.iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names.len(), list.len(), "{ty}: a name twice");
        assert!(names.iter().all(|n| (1..=60).contains(&n.chars().count())), "{ty}");
        assert_eq!(listed(&h, ty, &["default"]).iter().map(|p| &p["id"]).collect::<Vec<_>>(), [default], "{ty}");
        // The three strengths in one set and variant: more of it, or smaller pieces, each time.
        // Light Fog alone has thinner sprites of its own (G-55 item 2): `c73a_looks` measures it in the picture.
        let of = preset(&h, default);
        let amount = |strength: &str| {
            let same = |p: &Value| {
                let p = preset(&h, p["id"].as_str().unwrap());
                let set = p["spriteSetId"] == of["spriteSetId"] || p["id"] == "builtin.fog.light";
                (set && p["variant"] == of["variant"]).then_some(p)
            };
            let one = listed(&h, ty, &[strength]).iter().find_map(same).unwrap_or_else(|| panic!("{ty} {strength}"));
            let (id, _) = made(&h, ty);
            apply(&h, &id, one["id"].as_str().unwrap());
            let b = block(&h, &id);
            let intensity = b["dynamic"]["intensity"]["value"].as_f64().unwrap();
            // What can be in the region at once: by the birth rate where that bounds it, else by the cap.
            let most = b["static"]["maxParticles"].as_f64().unwrap();
            if matches!(*ty, "fog" | "cloud" | "shatter") { most } else { intensity }
        };
        let [light, normal, heavy] = ["light", "normal", "heavy"].map(amount);
        assert!(light < normal && normal < heavy, "{ty}: {light} {normal} {heavy}");
    }
    assert_eq!(all, 150);
}

/// The default preset is its type as a new block has it, but for a pre-roll.
#[test]
fn a_default_preset_is_the_types_own_look() {
    let h = fixture();
    for id in DEFAULT {
        let ty = preset(&h, id)["particleType"].as_str().unwrap().to_owned();
        let (effect, _) = made(&h, &ty);
        let mut was = look(block(&h, &effect));
        apply(&h, &effect, id);
        let mut now = look(block(&h, &effect));
        assert_eq!(block(&h, &effect)["presetId"], json!(id));
        let start = now["static"]["simulationStart"].take();
        assert!(start.as_i64().unwrap() <= 5, "{id}");
        was["static"]["simulationStart"].take();
        assert!(now["spriteSetId"].is_string(), "{id}");
        was["spriteSetId"] = now["spriteSetId"].clone();
        assert_eq!(now, was, "{id}");
    }
}

/// A block at its cap discards its births until many particles end at once, so a fall or a spray stops and comes back.
/// No built-in preset that bears all along reaches its cap: 480 frames of each. Fog, cloud and shatter are their cap: they
/// have all their particles from the first frame.
#[test]
fn no_preset_that_bears_all_along_reaches_its_cap() {
    let h = fixture();
    let mut near = Vec::new();
    for ty in NATURE.iter().chain(&ACTION).filter(|t| !matches!(**t, "fog" | "cloud" | "shatter")) {
        for p in listed(&h, ty, &[]) {
            let blocks = json!([{ "type": ty, "seed": 5, "static": { "duration": 480 } }]);
            let id = effect(&h, effect_type(ty), json!({ "startFrame": 1, "blocks": blocks }));
            ok(&h, "fx.preset.apply", json!({ "effectId": id, "presetId": p["id"], "frame": 1 }));
            let b = ok(&h, "fx.block.get", json!({ "effectId": id, "frame": 1 }));
            let cap = b["static"]["maxParticles"].as_u64().unwrap();
            let peak = job_ok(&h, "fx.simulation.run", json!({ "effectId": id, "toFrame": 480 }))["peakCount"].clone();
            if peak.as_u64().unwrap() * 100 > cap * 95 {
                near.push(format!("{}: {peak} of {cap}", p["id"]));
            }
        }
    }
    assert!(near.is_empty(), "{near:#?}");
}

/// "Natural-phenomena types MUST each also include at least 6 stylised alternatives using different sprite sets, together
/// covering": the list of line 571.
#[test]
fn every_natural_type_has_six_other_looks_and_they_cover_the_list() {
    let h = fixture();
    let mut covered: BTreeMap<&str, usize> = BTreeMap::new();
    for ty in NATURE {
        let default = preset(&h, DEFAULT[NATURE.iter().position(|t| *t == ty).unwrap()]);
        let list = listed(&h, ty, &[]);
        let sets: BTreeSet<String> = list
            .iter()
            .map(|p| preset(&h, p["id"].as_str().unwrap())["spriteSetId"].as_str().unwrap().to_owned())
            .filter(|s| default["spriteSetId"] != json!(s))
            .collect();
        assert!(sets.len() >= 6, "{ty}: {sets:?}");
        for tag in ["realistic", "cartoon", "magical", "lights", "mist", "smoke", "landscape"] {
            *covered.entry(tag).or_default() += list.iter().filter(|p| tagged(p, tag)).count();
        }
    }
    for (tag, n) in covered {
        assert!(n >= 2, "{tag}: {n}");
    }
}

/// "Action/impact types MUST cover each variant in three strengths" with the materials and the liquids of line 576.
#[test]
fn every_action_variant_comes_in_three_strengths() {
    let h = fixture();
    let strengths = ["light", "normal", "heavy"];
    for (ty, kinds) in [
        ("magic", &["glitter", "bubbles", "radiatingStars", "spinningStars", "circlingStars"][..]),
        ("explosion", &["blast", "electricSparks", "fireworks"]),
        ("fire", &["flame", "smoke", "sparks"]),
        ("celestial", &["fireBurst", "lightBurst", "meteorRain"]),
    ] {
        for kind in kinds {
            for s in strengths {
                let n = listed(&h, ty, &[s]).iter().filter(|p| p["variant"] == json!(kind)).count();
                assert_eq!(n, 1, "{ty} {kind} {s}");
            }
        }
    }
    for (ty, kinds) in [("shatter", ["masonry", "glass", "ceramic"]), ("splash", ["water", "slime", "mud"])] {
        for kind in kinds {
            for s in strengths {
                assert_eq!(listed(&h, ty, &[s, kind]).len(), 1, "{ty} {kind} {s}");
            }
        }
    }
}

/// "every preset references a built-in sprite set authored for it", "every built-in preset has a thumbnail"; and no two
/// look alike.
#[test]
fn every_preset_has_sprites_of_its_type_and_a_picture_of_its_own() {
    let h = fixture();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let (mut thin, mut alike) = (Vec::new(), Vec::new());
    for ty in NATURE.iter().chain(&ACTION) {
        let sets = ok(&h, "fx.spriteSet.list", json!({ "particleType": ty }));
        let fit: BTreeSet<&str> =
            sets["spriteSets"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
        for p in listed(&h, ty, &[]) {
            let id = p["id"].as_str().unwrap().to_owned();
            assert_eq!(p["effectType"], effect_type(ty), "{id}");
            let full = ok(&h, "fx.preset.get", json!({ "presetId": id, "includeThumbnail": true }));
            assert!(fit.contains(full["spriteSetId"].as_str().unwrap()), "{id}");
            let png = full["thumbnail"].as_str().unwrap().to_owned();
            let bytes = tt_persist::b64::decode(&png).unwrap();
            let (pixels, (w, hh)) = decoded(&bytes);
            assert_eq!((w, hh), (96, 72), "{id}");
            let painted = pixels.as_chunks::<4>().0.iter().filter(|c| **c != [0x9A, 0xA8, 0xB8, 0xFF]).count();
            thin.extend((painted < 60).then(|| format!("{id} {painted}")));
            if let Some(dir) = std::env::var_os("TT_THUMBNAILS") {
                std::fs::write(std::path::Path::new(&dir).join(format!("{id}.png")), &bytes).unwrap();
            }
            let other = seen.insert(png, id.clone());
            alike.extend(other.map(|o| format!("{id} {o}")));
        }
    }
    assert!(thin.is_empty(), "too little to see: {thin:?}");
    assert!(alike.is_empty(), "the same picture: {alike:?}");
}

fn decoded(png: &[u8]) -> (Vec<u8>, (u32, u32)) {
    let img = tt_io::image::decode(png, Some("png"), &tt_io::image::LIMITS).unwrap();
    (img.pixels, (img.width, img.height))
}

// ----- applying -----------------------------------------------------------------------------------------------------

/// 06 §3.7: the type, the variant and every value the preset's, or the type's default; the block keeps its frames and,
/// without a seed in the preset, its seed. One undo step.
#[test]
fn a_preset_makes_a_block_its_own_and_keeps_its_frames() {
    let h = fixture();
    let (id, b) = made(&h, "rain");
    ok(
        &h,
        "fx.block.set",
        json!({ "blockId": b, "values": { "areaDepth": 12, "fade": true, "background": "darkSkyGradient" } }),
    );
    ok(&h, "fx.keyframe.add", json!({ "effectId": id, "frame": 9, "values": { "intensity": 70 } }));
    let before = block(&h, &id);
    let r = one_step(&h, &|h| block(h, &id), || apply(&h, &id, "builtin.hail.storm"));
    let now = block(&h, &id);
    assert_eq!((&r["effectId"], &r["blockId"]), (&json!(id), &json!(b)));
    assert_eq!((&now["type"], &now["presetId"]), (&json!("hail"), &json!("builtin.hail.storm")));
    for same in ["id", "seed", "index"] {
        assert_eq!(now[same], before[same], "{same}");
    }
    for same in ["firstFrame", "duration"] {
        assert_eq!(now["static"][same], before["static"][same], "{same}");
    }
    // The pre-roll is counted from the block's first frame: 1 is frame 5.
    assert_eq!(preset(&h, "builtin.hail.storm")["static"]["simulationStart"], json!(-50));
    assert_eq!(now["static"]["simulationStart"], json!(-46));
    // What the preset does not name is the type's default again.
    let (fresh, _) = made(&h, "hail");
    let fresh = block(&h, &fresh);
    for own in ["areaDepth", "fade", "background", "lifetimeFrames"] {
        assert_eq!(now["static"][own], fresh["static"][own], "{own}");
    }
    assert_eq!(now["dynamic"]["intensity"], json!({ "value": 20.0 }), "no keyframe is left");
    assert_eq!(r["values"]["intensity"], json!(20.0));
    // A variant's preset sets the variant; one of the other effect type is refused.
    let (magic, _) = made(&h, "shatter");
    apply(&h, &magic, "builtin.magic.bubbles.heavy");
    assert_eq!((&block(&h, &magic)["type"], &block(&h, &magic)["variant"]), (&json!("magic"), &json!("bubbles")));
    let wrong = json!({ "effectId": id, "presetId": "builtin.magic.bubbles.heavy" });
    assert_eq!(refused(&h, "fx.preset.apply", wrong), ("fx.presetTypeMismatch".into(), "/presetId".into()));
    let wrong = json!({ "effectId": id, "presetId": "builtin.shake.small" });
    assert_eq!(refused(&h, "fx.preset.apply", wrong).0, "fx.presetTypeMismatch");
    // Of two blocks the one at the frame, or the one named.
    let add = json!({ "effectId": id, "frame": 17, "presetId": "builtin.snow.hearts" });
    let second = ok(&h, "fx.block.add", add)["blockId"].clone();
    let named = json!({ "effectId": id, "blockId": second, "presetId": "builtin.snow.coins", "frame": 5 });
    assert_eq!(ok(&h, "fx.preset.apply", named)["blockId"], second);
    assert_eq!(block(&h, &id)["presetId"], json!("builtin.hail.storm"));
    let at = json!({ "effectId": id, "presetId": "builtin.snow.leaves", "frame": 20 });
    assert_eq!(ok(&h, "fx.preset.apply", at)["blockId"], second);
}

/// "Keyframe lists longer than the target span are cropped; shorter ones end with a hold"; frames count from the block's
/// start; the curve keeps its values up to the cut.
#[test]
fn a_presets_keyframes_go_with_the_blocks_start_and_end() {
    let h = fixture();
    let keys = json!([{ "frame": 1, "value": 0 }, { "frame": 21, "value": 40 }, { "frame": 41, "value": 0 }]);
    let body = json!({ "effectType": "natureParticles", "particleType": "snow",
                       "dynamic": { "intensity": { "keyframes": keys }, "scale": { "value": 50 } } });
    let made_of = json!({ "name": "Flurry", "body": body });
    let p = ok(&h, "fx.preset.create", made_of)["presetId"].as_str().unwrap().to_owned();
    let (id, _) = made(&h, "rain");
    apply(&h, &id, &p);
    let frames = |v: &Value| -> Vec<i64> {
        v["keyframes"].as_array().unwrap().iter().map(|k| k["frame"].as_i64().unwrap()).collect()
    };
    let now = block(&h, &id)["dynamic"].clone();
    assert_eq!(frames(&now["intensity"]), [5, 25, 28], "a keyframe at the cut");
    assert_eq!(frames(&now["scale"]), [5, 25, 28], "a keyframe is of every value (G-36)");
    let at = |f: i64| values(&h, &id, f)["intensity"].as_f64().unwrap();
    assert_eq!((at(5), at(15), at(25)), (0.0, 20.0, 40.0));
    near(&json!(at(28)), 34.0, 1e-9, "on the way down");
    // A longer block holds the last value.
    ok(&h, "fx.block.set", json!({ "blockId": block(&h, &id)["id"], "values": { "duration": 60 } }));
    near(&json!(at(60)), 34.0, 1e-9, "a hold");
}

/// Saving a block and giving it to another makes the same block, its keyframes and its pre-roll included.
#[test]
fn a_saved_block_comes_back_the_same() {
    let h = fixture();
    let (id, b) = made(&h, "fire");
    apply(&h, &id, "builtin.fire.smoke.heavy");
    let fixed = json!({ "simulationStart": -20, "background": "darkSkyGradient", "areaWidth": 333 });
    ok(&h, "fx.block.set", json!({ "blockId": b, "values": fixed }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": id, "frame": 7, "values": { "directionEW": 500 } }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": id, "frame": 20, "values": { "directionEW": -500 } }));
    let save = |more: Value| {
        let mut p = json!({ "name": "Mine", "effectId": id, "onConflict": "replace" });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ok(&h, "fx.preset.create", p)["presetId"].as_str().unwrap().to_owned()
    };
    let mine = save(json!({}));
    let saved = preset(&h, &mine);
    assert_eq!((&saved["particleType"], &saved["variant"]), (&json!("fire"), &json!("smoke")));
    assert_eq!((&saved["seed"], &saved["static"]["simulationStart"]), (&Value::Null, &json!(-24)));
    let (other, _) = made(&h, "splash");
    let seed = block(&h, &other)["seed"].clone();
    apply(&h, &other, &mine);
    assert_eq!(look(block(&h, &other)), look(block(&h, &id)));
    assert_eq!(block(&h, &other)["seed"], seed);
    // With its seed the picture is the same one too.
    ok(&h, "fx.block.seed.set", json!({ "blockId": b, "seed": 4_000_000_000_u32 }));
    let mine = save(json!({ "blockId": b, "includeSeed": true }));
    apply(&h, &other, &mine);
    assert_eq!(block(&h, &other)["seed"], json!(4_000_000_000_u32));
    let parts = |e: &str| ok(&h, "fx.particles.get", json!({ "effectId": e, "frame": 12 }))["particles"].clone();
    assert!(!parts(&id).as_array().unwrap().is_empty());
    assert_eq!(parts(&id), parts(&other));
    // Names are unique within a particle type, not between two.
    let body = json!({ "effectType": "actionParticles", "particleType": "magic" });
    ok(&h, "fx.preset.create", json!({ "name": "Mine", "body": body }));
    let body = json!({ "effectType": "actionParticles", "particleType": "fire" });
    assert_eq!(
        asks(&h, "fx.preset.create", json!({ "name": "Mine", "body": body }))["consequences"]["name"],
        json!("Mine")
    );
}

/// What a body may not have, each with its place.
#[test]
fn a_particle_preset_is_checked_whole() {
    let h = fixture();
    let at = |body: Value| {
        let mut b = json!({ "effectType": "natureParticles", "particleType": "fog" });
        b.as_object_mut().unwrap().extend(body.as_object().unwrap().clone());
        refused(&h, "fx.preset.create", json!({ "name": "X", "body": b }))
    };
    let is = |code: &str, place: &str| (code.to_owned(), format!("/body{place}"));
    assert_eq!(at(json!({ "particleType": null })), is("arg.invalid", "/particleType"));
    assert_eq!(at(json!({ "particleType": "fire" })), is("fx.particleTypeInvalid", "/particleType"));
    assert_eq!(at(json!({ "variant": "blast" })), is("fx.variantInvalid", "/variant"));
    let rain = json!({ "spriteSetId": "builtin.sprites.rain.streaks" });
    assert_eq!(at(rain), is("fx.spriteSetIncompatible", "/spriteSetId"));
    assert_eq!(at(json!({ "spriteSetId": "none" })), is("fx.notFound", "/spriteSetId"));
    assert_eq!(at(json!({ "background": "pink" })), is("arg.invalid", "/background"));
    for (name, value, code) in [
        ("firstFrame", json!(3), "arg.invalid"),
        ("duration", json!(3), "arg.invalid"),
        ("background", json!("transparent"), "arg.invalid"),
        ("simulationStart", json!(2), "arg.invalid"),
        ("simulationStart", json!(-999), "arg.invalid"),
        ("areaWidth", json!(2000), "fx.valueAboveMaximum"),
        ("lifetimeFrames", json!(-2), "fx.valueBelowMinimum"),
        ("intensity", json!(3), "fx.unknownParameter"),
        ("size", json!(3), "fx.unknownParameter"),
    ] {
        assert_eq!(at(json!({ "static": { name: value } })), is(code, &format!("/static/{name}")), "{name}");
    }
    for (name, value, code, place) in [
        ("intensity", json!({ "value": 1000 }), "fx.valueAboveMaximum", ""),
        ("fade", json!({ "value": 1 }), "fx.notAnimatable", ""),
        ("size", json!({ "value": 1 }), "fx.unknownParameter", ""),
        ("scale", json!({ "keyframes": [] }), "arg.invalid", ""),
        ("scale", json!({ "keyframes": [{ "frame": 1, "value": 200 }] }), "fx.valueAboveMaximum", "/keyframes/0/value"),
        (
            "scale",
            json!({ "keyframes": [{ "frame": 1, "value": 1, "interpolation": "constant" }] }),
            "arg.invalid",
            "/keyframes/0/interpolation",
        ),
    ] {
        let found = at(json!({ "dynamic": { name: value } }));
        assert_eq!(found, is(code, &format!("/dynamic/{name}{place}")), "{name}");
    }
    // At its bounds, and a count past the type's cap is held to it.
    let body = json!({ "effectType": "natureParticles", "particleType": "fog", "seed": 4_294_967_295_u32,
                       "static": { "simulationStart": -998, "maxParticles": 3000 } });
    let p = ok(&h, "fx.preset.create", json!({ "name": "Edge", "body": body }))["presetId"].clone();
    let p = preset(&h, p.as_str().unwrap());
    assert_eq!((&p["static"]["simulationStart"], &p["static"]["maxParticles"]), (&json!(-998), &json!(50)));
    // `blockId` and `includeSeed` are an effect's.
    let shake = json!({ "name": "S", "effectId": el("Fade"), "includeSeed": true });
    assert_eq!(refused(&h, "fx.preset.create", shake), ("fx.wrongType".into(), "/includeSeed".into()));
    let body = json!({ "effectType": "natureParticles", "particleType": "fog" });
    let both = json!({ "name": "S", "body": body, "includeSeed": true });
    assert_eq!(refused(&h, "fx.preset.create", both), ("arg.invalid".into(), "/includeSeed".into()));
}

/// The user's file: out and in again, particle presets as any other.
#[test]
fn a_particle_preset_goes_through_a_file() {
    let h = fixture();
    let (id, _) = made(&h, "rain");
    apply(&h, &id, "builtin.rain.coins");
    let p = ok(&h, "fx.preset.create", json!({ "name": "Coins", "effectId": id, "includeSeed": true }));
    let p = p["presetId"].as_str().unwrap().to_owned();
    let dir = std::env::temp_dir().join(format!("tt-c73a-presets-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("coins.json");
    let path = path.to_str().unwrap();
    ok(&h, "fx.preset.export", json!({ "presetIds": [p], "path": path }));
    let was = preset(&h, &p);
    ok(&h, "fx.preset.delete", json!({ "presetId": p, "confirm": true }));
    let back = ok(&h, "fx.preset.import", json!({ "path": path }))["presetIds"][0].as_str().unwrap().to_owned();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(&dir).unwrap();
    let mut now = preset(&h, &back);
    now["id"] = was["id"].clone();
    assert_eq!(now, was);
}

// ----- starting from one --------------------------------------------------------------------------------------------

/// `fx.create` and `fx.block.add` with `presetId`: the same block as one made first and given the preset then. What the
/// call says itself stands over the preset.
#[test]
fn a_block_can_start_from_a_preset() {
    let h = fixture();
    let (then, _) = made(&h, "rain");
    apply(&h, &then, "builtin.snow.blizzard");
    let want = look(block(&h, &then));
    let p = json!({ "startFrame": 5, "duration": 24, "presetId": "builtin.snow.blizzard" });
    {
        // The palette of the sprites goes with the effect's one step.
        let h = fixture();
        one_step(&h, &|h| json!(palettes(h)), || effect(&h, "natureParticles", p.clone()));
    }
    let whole = effect(&h, "natureParticles", p);
    assert_eq!(look(block(&h, &whole)), want, "presetId of the call");
    let spec = json!({ "presetId": "builtin.snow.blizzard", "static": { "duration": 24 } });
    let blocks = effect(&h, "natureParticles", json!({ "startFrame": 5, "blocks": [spec] }));
    assert_eq!(look(block(&h, &blocks)), want, "presetId of a block");
    // Over it: a setting, a value, the seed, the sprites.
    let spec = json!({ "presetId": "builtin.snow.blizzard", "seed": 9, "spriteSetId": "builtin.sprites.falling.coins",
                       "static": { "duration": 24, "areaWidth": 500 }, "dynamic": { "scale": 33 } });
    let over = effect(&h, "natureParticles", json!({ "startFrame": 5, "blocks": [spec] }));
    let over = block(&h, &over);
    assert_eq!((&over["seed"], &over["static"]["areaWidth"]), (&json!(9), &json!(500.0)));
    assert_eq!(over["spriteSetId"], json!("builtin.sprites.falling.coins"));
    assert_eq!(over["dynamic"]["scale"], json!({ "value": 33.0 }));
    assert_eq!(over["dynamic"]["intensity"], want["dynamic"]["intensity"]);
    // A plain value stands over an animated one at every frame.
    let keys = json!([{ "frame": 1, "value": 0 }, { "frame": 11, "value": 40 }]);
    let body = json!({ "effectType": "natureParticles", "particleType": "snow",
                       "dynamic": { "intensity": { "keyframes": keys }, "scale": { "keyframes": keys } } });
    let p = ok(&h, "fx.preset.create", json!({ "name": "Both", "body": body }))["presetId"].clone();
    let made_of = json!({ "startFrame": 5, "duration": 24, "presetId": p, "params": { "scale": 60 } });
    let id = effect(&h, "natureParticles", made_of);
    for f in [5, 10, 15, 28] {
        assert_eq!(values(&h, &id, f)["scale"], json!(60.0), "frame {f}");
    }
    assert_eq!(values(&h, &id, 10)["intensity"], json!(20.0));
    // A type beside the preset must be the preset's.
    let bad = json!({ "effectId": id, "frame": 12, "type": "rain", "presetId": "builtin.snow.normal" });
    assert_eq!(refused(&h, "fx.block.add", bad), ("fx.presetTypeMismatch".into(), "/presetId".into()));
    let bad = json!([{ "type": "magic", "variant": "glitter", "presetId": "builtin.magic.bubbles.normal" }]);
    let found = refused(&h, "fx.create", json!({ "type": "actionParticles", "blocks": bad }));
    assert_eq!(found, ("fx.presetTypeMismatch".into(), "/blocks/0/presetId".into()));
    let both = json!({ "type": "natureParticles", "presetId": "builtin.snow.normal", "blocks": [{}] });
    assert_eq!(refused(&h, "fx.create", both), ("arg.invalid".into(), "/presetId".into()));
    let ill = json!([{ "spriteSetId": "builtin.sprites.fire.flames" }]);
    let found = refused(&h, "fx.create", json!({ "type": "natureParticles", "blocks": ill }));
    assert_eq!(found, ("fx.spriteSetIncompatible".into(), "/blocks/0/spriteSetId".into()));
}

// ----- palettes -----------------------------------------------------------------------------------------------------

/// 03 §11.7, G-31 item 11: the palette comes with the sprites, with the same ids in every project, in the same undo step;
/// one that is there is kept with a person's edits, and the second application adds nothing.
#[test]
fn a_preset_brings_its_palette_once_and_keeps_an_edited_one() {
    let h = fixture();
    let before = palettes(&h);
    let (id, _) = made(&h, "snow");
    let with_flakes = palettes(&h);
    assert_eq!(with_flakes.len(), before.len() + 1, "a new block's own sprites");
    one_step(&h, &|h| json!(palettes(h)), || apply(&h, &id, "builtin.snow.coins"));
    let with_coins = palettes(&h);
    assert_eq!(with_coins.len(), before.len() + 2);
    let coins = with_coins.last().unwrap().0.clone();
    // Every scene shows it in its one style, and nothing else is current.
    let doc = h.snapshot().unwrap().unwrap();
    let styles: BTreeSet<_> = doc.palettes().last().unwrap().styles().iter().map(|s| s.id().clone()).collect();
    let pal = tt_model::Id::parse(&coins).unwrap();
    assert!(doc.scenes().all(|s| s.palette_styles().get(&pal).is_some_and(|s| styles.contains(s))));
    // A person makes the coins blue: the picture follows, and the palette stays as it is under the next application.
    let shot = || {
        let p = json!({ "sceneId": INTRO, "frame": 20, "width": 320, "height": 180, "background": "transparent" });
        ok(&h, "render.frame.run", p)["data"].as_str().unwrap().to_owned()
    };
    let was = shot();
    let colours: Vec<String> =
        doc.palettes().last().unwrap().swatches().iter().map(|s| s.colour_id().as_str().to_owned()).collect();
    for c in &colours {
        ok(&h, "colour.swatch.set", json!({ "colourId": c, "kind": "solid", "rgba": "#2040FFFF" }));
    }
    let blue = shot();
    assert_ne!(blue, was);
    let (second, _) = made(&h, "snow");
    apply(&h, &second, "builtin.snow.coins");
    assert_eq!(palettes(&h), with_coins);
    one_step(&h, &|h| block(h, &id), || apply(&h, &id, "builtin.snow.normal"));
    apply(&h, &id, "builtin.snow.coins");
    assert_eq!(palettes(&h), with_coins);
    let doc = h.snapshot().unwrap().unwrap();
    let now = doc.palettes().last().unwrap().swatches()[0].clone();
    assert!(serde_json::to_string(&now).unwrap().contains("2040FF"), "a person's colour stays");
    drop(doc);
    // Deleted, the coins have the set's own colours; another edit of the block does not bring the palette back, the
    // preset does.
    ok(&h, "element.delete", json!({ "elementIds": [second] }));
    ok(&h, "colour.palette.delete", json!({ "paletteId": coins, "confirm": true }));
    assert_eq!(palettes(&h), with_flakes);
    assert_eq!(shot(), was);
    ok(&h, "fx.params.set", json!({ "effectId": id, "frame": 5, "values": { "scale": 90 } }));
    assert_eq!(palettes(&h), with_flakes);
    apply(&h, &id, "builtin.snow.coins");
    assert_eq!(palettes(&h).len(), with_coins.len());
    assert_eq!(shot(), was);
}

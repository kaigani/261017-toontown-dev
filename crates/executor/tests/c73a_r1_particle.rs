#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

#[path = "c13_support/mod.rs"]
mod c13_support;
mod c33_support;
mod common;
#[path = "c72/support.rs"]
#[allow(dead_code, clippy::panic, reason = "shared helpers")]
mod support;

use common::*;
use serde_json::{Value, json};
use std::sync::Arc;
use support::*;
use tt_executor::ExecutorHandle;
use tt_fx::{
    engine::{Block, Simulation, Values},
    types::Kind,
};
use tt_model::entities::effect::ParticleType;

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

fn category(ty: &str) -> &'static str {
    if TYPES[..6].contains(&ty) { "natureParticles" } else { "actionParticles" }
}

fn made(h: &ExecutorHandle, ty: &str, fixed: Value, dynamic: Value) -> (String, Value) {
    let mut s = json!({"duration":240});
    s.as_object_mut().unwrap().extend(fixed.as_object().unwrap().clone());
    let id = effect(
        h,
        category(ty),
        json!({"startFrame":1,"blocks":[{"type":ty,"seed":7303,"static":s,"dynamic":dynamic}]}),
    );
    let b = ok(h, "fx.block.get", json!({"effectId":id,"frame":1}));
    (id, b)
}

fn particles(h: &ExecutorHandle, id: &str, frame: i64) -> Value {
    ok(h, "fx.particles.get", json!({"effectId":id,"frame":frame}))
}

fn png(h: &ExecutorHandle, frame: i64) -> Value {
    ok(
        h,
        "render.frame.run",
        json!({"frame":frame,"width":160,"height":90,"quality":"final","background":"transparent"}),
    )["data"]
        .clone()
}

fn block(ty: ParticleType, variant: Option<&str>, rate: f64) -> Block {
    Block {
        kind: Kind::new(ty, variant).unwrap(),
        seed: 7303,
        index: 2,
        start: 1,
        max_particles: 100,
        lifetime: -1,
        fade: false,
        area: [1999.0; 3],
        floor: 0.0,
        variants: 3,
        pieces: Arc::from([]),
        values: Arc::from([Values {
            intensity: rate,
            scale: 100.0,
            bounciness: 75.0,
            speed_min: 1.0,
            speed_max: 1.0,
            direction: [0.0; 3],
        }]),
        values_from: 1,
    }
}

#[test]
fn b11_independent_mixing_and_draws() {
    fn fin(mut x: u64) -> u64 {
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    let g = 0x9e3779b97f4a7c15_u64;
    for (seed, bi, gi, birth) in [
        (73, 2, 5, 9),
        (0, 19, 7, 1001),
        (u32::MAX, 0, 2, 31),
        (8, 999, u32::MAX, 777),
        (411, 12, 0, u64::MAX),
        (19007, 1, 1, 8193),
    ] {
        let mut h = fin(u64::from(seed).wrapping_add(g));
        for x in [u64::from(bi), u64::from(gi), birth] {
            h = fin(h.wrapping_add(g).wrapping_add(x));
        }
        let mut s = [1_u64, 2, 3, 4].map(|i| fin(h.wrapping_add(i.wrapping_mul(g))));
        let mut rng = tt_fx::rng::Rng::birth(seed, bi, gi, birth);
        assert_eq!(rng.state(), s);
        for _ in 0..16 {
            let expected = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
            let shift = s[1] << 17;
            s[2] ^= s[0];
            s[3] ^= s[1];
            s[1] ^= s[2];
            s[0] ^= s[3];
            s[2] ^= shift;
            s[3] = s[3].rotate_left(45);
            assert_eq!(rng.next_u64(), expected);
            assert_eq!(rng.state(), s);
        }
    }
}

#[test]
fn b12_order_simulation_job_and_reopen() {
    let d = c13_support::tmp();
    let h = c13_support::spawn(&d);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    for ty in TYPES {
        let (id, _) = made(&h, ty, json!({}), json!({}));
        let list = ok(&h, "fx.preset.list", json!({"particleType":ty,"source":"builtin"}));
        ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":list["presets"][0]["id"]}));
        let want = particles(&h, &id, 60);
        let image = png(&h, 60);
        for f in 1..=60 {
            let _ = particles(&h, &id, f);
        }
        assert_eq!(particles(&h, &id, 60), want, "{ty} forward");
        particles(&h, &id, 200);
        assert_eq!(particles(&h, &id, 60), want, "{ty} after 200");
        assert_eq!(png(&h, 60), image);
        c13_support::job_ok(&h, "fx.simulation.run", json!({"effectId":id,"toFrame":60}));
        assert_eq!(particles(&h, &id, 60), want);
        let path = d.join(format!("{ty}.animpkg"));
        c13_support::job_ok(&h, "project.saveAs", json!({"path":path}));
        let again = c13_support::spawn(&d);
        c13_support::job_ok(&again, "project.open", json!({"path":path}));
        assert_eq!(particles(&again, &id, 60), want, "{ty} reopened");
        assert_eq!(png(&again, 60), image);
        ok(&h, "element.delete", json!({"elementIds":[id]}));
    }
}

#[test]
fn b13_hand_step_gravity_drag_and_hail_bounce() {
    for (ty, variant) in [
        (ParticleType::Rain, None),
        (ParticleType::Hail, None),
        (ParticleType::Magic, Some("bubbles")),
        (ParticleType::Explosion, Some("blast")),
    ] {
        let kind = Kind::new(ty, variant).unwrap();
        let constant = |name: &str| kind.constants().iter().find(|c| c.name == name).unwrap().value;
        let mut b = block(ty, variant, 1.0);
        b.max_particles = 1;
        b.area = [1999.0, 100.0, 1999.0];
        let mut sim = Simulation::new(Arc::new(b));
        let mut checked = 0;
        let mut bounced = false;
        for _ in 0..80 {
            let old = sim.places();
            sim.step();
            let new = sim.places();
            let Some(a) = old.first() else { continue };
            let Some(z) = new.iter().find(|p| p.group == a.group && p.number == a.number) else { continue };
            let mut expected = a.vel;
            if matches!(ty, ParticleType::Rain | ParticleType::Hail) {
                expected[1] = (expected[1] - constant("gravity")).max(-constant("terminalSpeed"));
                if a.pos[1] + expected[1] < 0.0 && a.vel[1] < -2.4 {
                    if ty == ParticleType::Hail {
                        expected[1] = -expected[1] * 0.75;
                        bounced = true;
                    } else {
                        continue;
                    }
                }
            } else if ty == ParticleType::Magic {
                expected[1] += (1.0 - expected[1]) * 0.1;
            } else if a.group == 0 {
                for v in &mut expected {
                    *v *= constant("drag");
                }
            } else {
                expected[1] -= constant("gravity");
            }
            assert!((z.vel[1] - expected[1]).abs() < 1e-10, "{ty:?}: {a:?} -> {z:?}, expected {expected:?}");
            if !bounced {
                assert!((z.pos[1] - (a.pos[1] + expected[1])).abs() < 1e-10);
            }
            assert_eq!(z.age, a.age + 1);
            checked += 1;
            if bounced {
                break;
            }
        }
        assert!(checked > 0, "{ty:?}");
        if ty == ParticleType::Hail {
            assert!(bounced);
        }
    }
}

#[test]
fn b14_fractional_emission_and_discarded_births() {
    let b = block(ParticleType::Snow, None, 0.3);
    let mut sim = Simulation::new(Arc::new(b));
    for _ in 0..10 {
        sim.step();
    }
    assert_eq!(sim.count(), 3, "0.3 births/frame x 10 frames = 3 births");
}

#[test]
fn b14_cap_preserves_first_births_and_zero_rises() {
    for ty in [ParticleType::Rain, ParticleType::Fog, ParticleType::Cloud] {
        let mut a = block(ty, None, 3.0);
        a.max_particles = 2;
        let mut b = a.clone();
        b.max_particles = 5;
        let mut small = Simulation::new(Arc::new(a));
        let mut large = Simulation::new(Arc::new(b));
        for _ in 0..10 {
            small.step();
            large.step();
            assert!(small.count() <= 2);
        }
        for p in small.places() {
            assert_eq!(Some(&p), large.places().iter().find(|q| q.group == p.group && q.number == p.number));
        }
        let mut b = block(ty, None, 0.0);
        let mut values = vec![b.values[0]; 10];
        for v in &mut values[5..] {
            v.intensity = 1.0;
        }
        b.values = values.into();
        let mut sim = Simulation::new(Arc::new(b));
        for _ in 0..5 {
            sim.step();
            assert_eq!(sim.count(), 0);
        }
        for _ in 0..5 {
            sim.step();
        }
        assert_eq!(sim.count(), 5);
    }
}

#[test]
fn b15_lifetime_zero_one_max_and_unlimited() {
    for ty in [
        ParticleType::Rain,
        ParticleType::Snow,
        ParticleType::Hail,
        ParticleType::Fog,
        ParticleType::Cloud,
        ParticleType::Magic,
        ParticleType::Explosion,
        ParticleType::Fire,
    ] {
        for life in [0, 1, 512, -1] {
            let mut b = block(ty, None, 1.0);
            b.lifetime = life;
            let mut sim = Simulation::new(Arc::new(b));
            for _ in 0..520 {
                sim.step();
                for p in sim.places() {
                    if life >= 0 {
                        assert!(i64::from(p.age) <= i64::from(life), "{ty:?}, lifetime {life}: {p:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn b15_wrap_and_collapsed_regions() {
    for ty in [ParticleType::Fog, ParticleType::Cloud] {
        for area in [[10.0; 3], [0.0, 10.0, 10.0], [10.0, 0.0, 10.0], [10.0, 10.0, 0.0], [0.0; 3]] {
            let mut b = block(ty, None, 10.0);
            b.area = area;
            b.max_particles = 7;
            let mut sim = Simulation::new(Arc::new(b));
            sim.step(); // Check after the first simulated step as well as at birth.
            for _ in 0..100 {
                sim.step();
                assert_eq!(sim.count(), 7);
                for p in sim.places() {
                    for (axis, size) in area.into_iter().enumerate() {
                        let side = if axis == 0 { size.min(320.0 + size / 2.0) } else { size / 2.0 }; // G-57 item 2
                        let (lo, hi) = if axis == 1 { (0.0, size) } else { (-side, side) };
                        assert!(p.pos[axis] >= lo - 1e-9 && p.pos[axis] <= hi + 1e-9, "{ty:?}, {area:?}: {p:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn b16_direction_strength_is_normalized_and_capped() {
    let base = block(ParticleType::Rain, None, 1.0).values[0];
    assert_eq!(base.heading(), None);
    for axis in 0..3 {
        for magnitude in [10.0, 1000.0, 2000.0] {
            let mut v = base;
            v.direction[axis] = magnitude;
            let (unit, strength) = v.heading().unwrap();
            let mut expected = [0.0; 3];
            expected[axis] = 1.0;
            assert_eq!(unit, expected);
            assert_eq!(strength, (magnitude / 1000.0).min(1.0));
        }
    }
}

#[test]
fn b18_background_without_particles_and_children() {
    let h = fixture();
    c33_support::clear(&h);
    let (id, b) = made(&h, "rain", json!({"maxParticles":0}), json!({}));
    let empty = png(&h, 12);
    for sky in ["darkSkyGradient", "lightSkyGradient"] {
        ok(&h, "fx.block.set", json!({"blockId":b["id"],"values":{"background":sky}}));
        assert_eq!(particles(&h, &id, 12)["count"], 0);
        let image = c33_support::decode(ok(
            &h,
            "render.frame.run",
            json!({"frame":12,"width":160,"height":90,"background":"transparent"}),
        ));
        assert!(image.rgba.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert_ne!(png(&h, 12), empty);
    }
}

#[test]
fn b19_custom_sprite_variants_lock_hide_delete_and_edit() {
    use std::collections::BTreeSet;
    let h = fixture();
    c33_support::clear(&h);
    let (id, _) = made(&h, "hail", json!({"simulationStart":-40}), json!({"intensity":10}));
    let colours = c33_support::solids(&h, 3);
    let mut ids = Vec::new();
    let variants = || {
        particles(&h, &id, 20)["particles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["variant"].as_u64().unwrap())
            .collect::<BTreeSet<_>>()
    };
    for (i, colour) in colours.iter().enumerate().take(3) {
        let sprite = c33_support::square(&h, &format!("Sprite{i}"), 20.0, &colour.0);
        ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[sprite]}));
        ids.push(sprite);
        assert_eq!(variants(), (0..=i as u64).collect());
    }
    let before = png(&h, 20);
    let states = particles(&h, &id, 20);
    ok(&h, "element.lock.set", json!({"elementIds":ids,"locked":true}));
    assert_eq!(png(&h, 20), before);
    assert_eq!(particles(&h, &id, 20), states);
    ok(&h, "element.lock.set", json!({"elementIds":ids,"locked":false}));
    ok(&h, "element.visibility.set", json!({"elementIds":[ids[2]],"scope":"scene","visible":false}));
    assert_eq!(variants(), BTreeSet::from([0, 1]));
    let draw = c33_support::drawing_at(&h, &ids[1], 1);
    ok(&h, "element.drawing.delete", json!({"drawingIds":[draw],"ifInUse":"clearCells"}));
    assert_eq!(variants(), BTreeSet::from([0]));
    let before = png(&h, 20);
    let states = particles(&h, &id, 20);
    ok(
        &h,
        "colour.paint.apply",
        json!({"drawingId":c33_support::drawing_at(&h,&ids[0],1),"points":[{"x":0,"y":0}],"colourId":colours[1].0}),
    );
    assert_ne!(png(&h, 20), before);
    assert_eq!(particles(&h, &id, 20), states);
}

#[test]
fn b21_all_presets_one_step_and_user_roundtrip() {
    let d = c13_support::tmp();
    let h = c13_support::spawn(&d);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let mut count = 0;
    for ty in TYPES {
        let (id, b) = made(&h, ty, json!({}), json!({}));
        let presets = ok(&h, "fx.preset.list", json!({"particleType":ty,"source":"builtin"}));
        for p in presets["presets"].as_array().unwrap() {
            // A distinct seed ensures each application is a change even for the initial default.
            ok(&h, "fx.block.set", json!({"blockId":b["id"],"values":{"areaWidth":73}}));
            let old = fx(&h, &id);
            let n = steps(&h);
            ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":p["id"]}));
            assert_eq!(steps(&h), n + 1);
            let after = fx(&h, &id);
            ok(&h, "edit.undo", json!({}));
            assert_eq!(fx(&h, &id), old);
            ok(&h, "edit.redo", json!({}));
            assert_eq!(fx(&h, &id), after);
            count += 1;
        }
        ok(&h, "element.delete", json!({"elementIds":[id]}));
    }
    assert_eq!(count, 150);
    let (id, _) = made(&h, "snow", json!({}), json!({"intensity":3,"scale":73}));
    let want = particles(&h, &id, 30)["particles"].clone();
    let p =
        ok(&h, "fx.preset.create", json!({"name":"ReviewSnow","effectId":id,"includeSeed":true}))["presetId"].clone();
    let path = d.join("review-preset.json");
    ok(&h, "fx.preset.export", json!({"presetIds":[p],"path":path}));
    ok(&h, "fx.preset.delete", json!({"presetId":p,"confirm":true}));
    let p = ok(&h, "fx.preset.import", json!({"path":path}))["presetIds"][0].clone();
    set(&h, &id, 1, json!({"scale":1}));
    ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":p}));
    assert_eq!(particles(&h, &id, 30)["particles"], want);
}

// Build a folder from committed raw JSON bytes. Neither the model serializer nor
// the package writer is used to create hostile inputs.
fn raw_bytes(value: &Value) -> Vec<u8> {
    let mut ascii = String::new();
    for c in serde_json::to_string(value).unwrap().chars() {
        if c.is_ascii() {
            ascii.push(c);
        } else {
            let mut units = [0_u16; 2];
            for unit in c.encode_utf16(&mut units) {
                ascii.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    ascii.into_bytes()
}

fn raw_folder(root: &std::path::Path) -> (std::path::PathBuf, String) {
    use std::collections::BTreeMap;
    fn read(p: &std::path::Path) -> Value {
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
    }
    fn put(root: &std::path::Path, name: &str, value: &Value) {
        let p = root.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, raw_bytes(value)).unwrap();
    }
    let source = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../model/tests/golden/sample");
    std::fs::create_dir_all(root).unwrap();
    put(
        root,
        "manifest.json",
        &json!({"format":"animpkg","formatVersion":"1.0","minReaderVersion":"1.0","documentRev":1}),
    );
    std::fs::write(root.join("mimetype"), b"application/x-animpkg+zip").unwrap();
    put(root, "project.json", &read(&source.join("project.json")));
    put(root, "library/library.json", &read(&source.join("library.json")));
    let mut banks = BTreeMap::new();
    for entry in std::fs::read_dir(source.join("banks")).unwrap() {
        let v = read(&entry.unwrap().path());
        let id = v["id"].as_str().unwrap();
        for d in v["drawings"].as_array().unwrap() {
            banks.insert(d["id"].as_str().unwrap().to_owned(), id.to_owned());
        }
        put(root, &format!("banks/{id}/bank.json"), &v);
    }
    for entry in std::fs::read_dir(source.join("drawings")).unwrap() {
        let v = read(&entry.unwrap().path());
        let id = v["id"].as_str().unwrap();
        put(root, &format!("banks/{}/{id}.json", banks[id]), &v);
    }
    for entry in std::fs::read_dir(source.join("palettes")).unwrap() {
        let v = read(&entry.unwrap().path());
        put(root, &format!("palettes/{}.json", v["id"].as_str().unwrap()), &v);
    }
    let mut snow = std::path::PathBuf::new();
    let mut snow_id = String::new();
    for entry in std::fs::read_dir(source.join("scenes")).unwrap() {
        let v = read(&entry.unwrap().path());
        let sid = v["id"].as_str().unwrap();
        let name = v["name"].as_str().unwrap();
        put(root, &format!("scenes/{sid}/scene.json"), &v);
        for entry in std::fs::read_dir(source.join("elements").join(name)).unwrap() {
            let v = read(&entry.unwrap().path());
            let id = v["id"].as_str().unwrap();
            let path = format!("scenes/{sid}/elements/{id}.json");
            put(root, &path, &v);
            if name == "Intro" && v["name"] == "Snow" {
                snow = root.join(path);
                snow_id = id.to_owned();
            }
        }
    }
    (snow, snow_id)
}

#[test]
fn b22_unknown_type_without_extra_members() {
    let d = c13_support::tmp();
    let folder = d.join("UnknownOnly.animpkg");
    let (entry, id) = raw_folder(&folder);
    let baseline = tt_persist::load(&folder, &Default::default()).unwrap();
    assert!(baseline.doc.element(&tt_model::Id::parse(&id).unwrap()).is_some());
    let mut v: Value = serde_json::from_slice(&std::fs::read(&entry).unwrap()).unwrap();
    v["blocks"][0]["particleType"] = json!("lava");
    std::fs::write(&entry, raw_bytes(&v)).unwrap();
    let h = c13_support::spawn(&d.join("user"));
    c13_support::job_ok(&h, "project.open", json!({"path":folder}));
    assert_eq!(ok(&h, "fx.block.get", json!({"effectId":id,"frame":1}))["type"], "lava");
}

#[test]
fn b22_unknown_type_preserved_and_replaced() {
    let d = c13_support::tmp();
    let folder = d.join("Unknown.animpkg");
    let (entry, id) = raw_folder(&folder);
    let baseline = tt_persist::load(&folder, &Default::default()).unwrap();
    assert!(
        baseline.doc.element(&tt_model::Id::parse(&id).unwrap()).is_some(),
        "raw fixture contains its known particle effect"
    );
    let mut v: Value = serde_json::from_slice(&std::fs::read(&entry).unwrap()).unwrap();
    v["blocks"][0]["particleType"] = json!("lava");
    v["blocks"][0]["reviewUnknown"] = json!({"keep":[1,"two",{"three":true}]});
    v["blocks"][0]["static"]["maxParticles"] = json!(17);
    std::fs::write(&entry, raw_bytes(&v)).unwrap();
    let h = c13_support::spawn(&d.join("user"));
    c13_support::job_ok(&h, "project.open", json!({"path":folder}));
    let b = ok(&h, "fx.block.get", json!({"effectId":id,"frame":1}));
    assert_eq!(b["type"], "lava");
    assert_eq!(particles(&h, &id, 1)["count"], 0);
    let _ = png(&h, 1);
    let saved = d.join("Kept.animpkg");
    c13_support::job_ok(&h, "doc.package.export", json!({"path":saved,"form":"folder"}));
    let relative = entry.strip_prefix(&folder).unwrap();
    let back: Value = serde_json::from_slice(&std::fs::read(saved.join(relative)).unwrap()).unwrap();
    assert_eq!(back["blocks"][0]["reviewUnknown"], v["blocks"][0]["reviewUnknown"]);
    ok(&h, "fx.block.type.set", json!({"blockId":b["id"],"type":"rain"}));
    assert_eq!(ok(&h, "fx.block.get", json!({"blockId":b["id"]}))["type"], "rain");
}

#[test]
fn b23_hostile_block_files_are_named_and_bounded() {
    use std::time::{Duration, Instant};
    let d = c13_support::tmp();
    let mut failures = Vec::new();
    for case in [
        "overlap",
        "hole",
        "none",
        "10000",
        "firstZero",
        "firstOverflow",
        "keyOutside",
        "huge",
        "nanText",
        "negative",
        "missingSprites",
        "seedOverflow",
    ] {
        let folder = d.join(format!("{case}.animpkg"));
        let (entry, id) = raw_folder(&folder);
        let mut v: Value = serde_json::from_slice(&std::fs::read(&entry).unwrap()).unwrap();
        match case {
            "overlap" => v["blocks"][1]["static"]["firstFrame"] = json!(24),
            "hole" => v["blocks"][1]["static"]["firstFrame"] = json!(26),
            "none" => v["blocks"] = json!([]),
            "10000" => {
                let b = v["blocks"][0].clone();
                v["blocks"] = json!(vec![b; 10000]);
            }
            "firstZero" => v["blocks"][0]["static"]["firstFrame"] = json!(0),
            "firstOverflow" => v["blocks"][0]["static"]["firstFrame"] = json!(4294967296_u64),
            "keyOutside" => v["blocks"][0]["dynamic"]["intensity"]["keyframes"][0]["frame"] = json!(100),
            "huge" => v["blocks"][0]["dynamic"]["intensity"] = json!({"value":1e308}),
            "nanText" => v["blocks"][0]["dynamic"]["intensity"] = json!({"value":"NaN"}),
            "negative" => v["blocks"][0]["dynamic"]["intensity"] = json!({"value":-1}),
            "missingSprites" => v["blocks"][0]["spriteSetId"] = json!("builtin.sprites.missing"),
            _ => v["blocks"][0]["seed"] = json!(4294967296_u64),
        }
        std::fs::write(&entry, raw_bytes(&v)).unwrap();
        let start = Instant::now();
        let result = tt_persist::load(&folder, &Default::default());
        assert!(start.elapsed() < Duration::from_secs(5), "{case}: {:?}", start.elapsed());
        match result {
            Err(e) => assert!(!e.code().is_empty() && !e.code().contains("internal"), "{case}: {e:?}"),
            Ok(loaded) => {
                let repaired = loaded.report.issues.iter().any(|issue| {
                    issue.repaired
                        && (issue.object_id.as_deref() == Some(&id)
                            || issue.entry.as_ref().is_some_and(|p| p.ends_with(&format!("{id}.json"))))
                });
                if !repaired {
                    failures.push(case);
                }
            }
        }
    }
    assert!(failures.is_empty(), "accepted without named repair: {failures:?}");
}

#[test]
fn b17_equal_depth_keeps_birth_order() {
    let h = fixture();
    let (id, _) = made(
        &h,
        "magic",
        json!({"areaDepth":0,"lifetimeFrames":512}),
        json!({"intensity":30,"speedMin":0,"speedMax":0}),
    );
    let p = particles(&h, &id, 1);
    let rows = ok(&h, "fx.renderList.get", json!({"frame":1,"includeParticles":true}));
    let rows: Vec<_> = rows["items"].as_array().unwrap().iter().filter(|r| r["elementId"] == id).skip(1).collect();
    assert_eq!(rows.len(), p["particles"].as_array().unwrap().len());
    for (row, particle) in rows.iter().zip(p["particles"].as_array().unwrap()) {
        let want = particle["pos"]["x"].as_f64().unwrap() / 100.0;
        assert!(
            (row["worldMatrix"][3].as_f64().unwrap() - want).abs() < 1e-9,
            "equal-depth order: row {row}, birth {particle}"
        );
    }
}

#[test]
fn b20_parent_effect_matches_identical_drawing() {
    for (kind, params) in [
        ("clipping", json!({})),
        ("blur", json!({"radius":2})),
        ("dropShadow", json!({})),
        ("colourTransform", json!({"multRed":0.4,"multAlpha":0.7,"flatten":false})),
        ("colourTransform", json!({"multRed":0.4,"multAlpha":0.7,"flatten":true})),
        ("shake", json!({"amplitude":0.3})),
    ] {
        let h = fixture();
        c33_support::clear(&h);
        let colour = c33_support::solids(&h, 2)[1].0.clone();
        let source = c33_support::square(&h, "Source", 40.0, &colour);
        let reference = c33_support::square(&h, "ReviewReference", 40.0, &colour);
        ok(&h, "element.visibility.set", json!({"elementIds":[reference],"scope":"scene","visible":false}));
        let (id, _) = made(
            &h,
            "hail",
            json!({"maxParticles":1,"areaWidth":0,"areaHeight":700,"areaDepth":0,"fade":false}),
            json!({"intensity":1,"speedMin":0,"speedMax":0}),
        );
        ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[source]}));
        let p = particles(&h, &id, 8)["particles"][0].clone();
        let parent = effect(&h, kind, json!({"startFrame":1,"duration":48,"childIds":[id],"params":params}));
        if kind == "clipping" {
            let mask = c33_support::square(&h, "Mask", 50.0, &colour);
            ok(&h, "fx.paramElement.add", json!({"effectId":parent,"slot":"mask","elementIds":[mask]}));
        }
        ok(&h, "element.parent.set", json!({"elementIds":[reference],"parentId":parent}));
        let pos = json!({"x":p["pos"]["x"].as_f64().unwrap()/100.0,"y":p["pos"]["y"].as_f64().unwrap()/100.0-6.0,"z":p["pos"]["z"].as_f64().unwrap()/100.0});
        ok(
            &h,
            "anim.transform.set",
            json!({"nodeIds":[reference],"target":"static","position":pos,"rotation":p["rotation"],"scale":{"x":p["size"],"y":p["size"]}}),
        );
        let actual = png(&h, 8);
        ok(&h, "element.visibility.set", json!({"elementIds":[id],"scope":"scene","visible":false}));
        ok(&h, "element.visibility.set", json!({"elementIds":[reference],"scope":"scene","visible":true}));
        assert_eq!(png(&h, 8), actual, "{kind}, {params}");
    }
}

#[test]
fn b17_square_pixel_bounds_at_depth_and_under_peg() {
    let h = fixture();
    c33_support::clear(&h);
    let colour = c33_support::solids(&h, 2)[1].0.clone();
    let source = c33_support::square(&h, "ReviewPixelSquare", 40.0, &colour);
    let (id, _) = made(
        &h,
        "hail",
        json!({"maxParticles":1,"areaWidth":0,"areaHeight":700,"areaDepth":0,"fade":false}),
        json!({"intensity":1,"speedMin":0,"speedMax":0}),
    );
    ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[source]}));
    let peg = ok(&h, "element.parentPeg.create", json!({"elementIds":[id]}))["pegId"].clone();
    for depth in [0.0, 4.0] {
        for scale in [50, 200] {
            ok(
                &h,
                "anim.transform.set",
                json!({"nodeIds":[peg],"target":"static","position":{"z":depth},"rotation":90,"scale":{"x":1.2,"y":0.8}}),
            );
            let r = ok(&h, "fx.params.set", json!({"effectId":id,"frame":8,"values":{"scale":scale},"clamp":true}));
            if scale == 200 {
                assert_eq!(r["clamped"], json!(["scale"]));
            }
            let p = particles(&h, &id, 8)["particles"][0].clone();
            let (px, py) = (p["pos"]["x"].as_f64().unwrap() / 100.0, p["pos"]["y"].as_f64().unwrap() / 100.0 - 6.0);
            let angle = p["rotation"].as_f64().unwrap().to_radians();
            let (sin, cos) = angle.sin_cos();
            let size = p["size"].as_f64().unwrap();
            let focal = 160.0 / (2.0 * 0.375);
            let projection = focal / (16.0 - depth);
            let corners = [[-0.4, -0.4], [0.4, -0.4], [0.4, 0.4], [-0.4, 0.4]].map(|[x, y]| {
                let x = px + size * (cos * x - sin * y);
                let y = py + size * (sin * x + cos * y);
                // Peg scales in its own axes, then turns counter-clockwise 90 degrees.
                [80.0 + projection * (-0.8 * y), 45.0 - projection * (1.2 * x)]
            });
            let expected = [
                corners.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
                corners.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
                corners.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
                corners.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
            ];
            let data = tt_persist::b64::decode(png(&h, 8).as_str().unwrap()).unwrap();
            let (_, _, rgba) = tt_render::decode_png(&data, 8192).unwrap();
            let mut actual = [160_i32, 90, 0, 0];
            let mut count = 0;
            for (i, p) in rgba.as_chunks::<4>().0.iter().enumerate() {
                if p[3] > 8 {
                    let x = (i % 160) as i32;
                    let y = (i / 160) as i32;
                    actual[0] = actual[0].min(x);
                    actual[1] = actual[1].min(y);
                    actual[2] = actual[2].max(x + 1);
                    actual[3] = actual[3].max(y + 1);
                    count += 1;
                }
            }
            assert!(count > 10);
            for i in 0..4 {
                assert!(
                    (f64::from(actual[i]) - expected[i]).abs() < 2.0,
                    "depth {depth}, scale {scale}: actual {actual:?}, expected {expected:?}"
                );
            }
        }
    }
}

#[test]
fn b24_worst_block_and_complex_sprite_leave_queries_responsive() {
    use std::time::{Duration, Instant};
    let d = c13_support::tmp();
    let folder = d.join("Stress.animpkg");
    let (entry, id) = raw_folder(&folder);
    let drawing = folder.join("banks/db_01K742SG0JW3TVZ32SQC03AMY1/dr_01K742SG0KKMCAP9X1E6Z5P4SW.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&drawing).unwrap()).unwrap();
    let mut node = value["nodes"][0].clone();
    let template = node["strokes"][1].clone();
    let mut strokes = Vec::new();
    for i in 0..2000 {
        let x = f64::from(i % 40) - 20.0;
        let y = f64::from(i / 40) - 25.0;
        let mut stroke = template.clone();
        stroke["id"] = json!(format!("st_0000000000000000000000{i:04}"));
        stroke["points"] = json!([[x, y, 0, 0, 0, 0], [x + 0.5, y + 0.5, 0, 0, 0, 0]]);
        strokes.push(stroke);
    }
    node["strokes"] = json!(strokes);
    value["nodes"] = json!([node]);
    std::fs::write(&drawing, raw_bytes(&value)).unwrap();
    let mut value: Value = serde_json::from_slice(&std::fs::read(&entry).unwrap()).unwrap();
    value["blocks"][0]["static"]["simulationStart"] = json!(-998);
    value["blocks"][0]["static"]["maxParticles"] = json!(3000);
    value["blocks"][0]["dynamic"]["intensity"] = json!({"value":999});
    value["blocks"][0]["dynamic"]["scale"] = json!({"value":199});
    std::fs::write(&entry, raw_bytes(&value)).unwrap();
    let h = c13_support::spawn(&d.join("user"));
    c13_support::job_ok(&h, "project.open", json!({"path":folder}));
    let doc = h.snapshot().unwrap().unwrap();
    let drawing_id = tt_model::Id::parse("dr_01K742SG0KKMCAP9X1E6Z5P4SW").unwrap();
    assert_eq!(doc.drawing(&drawing_id).unwrap().nodes()[0].strokes().as_ref().unwrap().len(), 2000);
    ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[el("Bob")]}));
    for (command, args) in [
        ("fx.particles.get", json!({"effectId":id,"frame":1})),
        ("render.frame.run", json!({"frame":1,"width":160,"height":90,"quality":"final"})),
    ] {
        let other = h.clone();
        let work = std::thread::spawn(move || other.invoke(tt_executor::Invocation::user(command, args)));
        std::thread::sleep(Duration::from_millis(20));
        let start = Instant::now();
        ok(&h, "doc.state.get", json!({}));
        assert!(start.elapsed() < Duration::from_secs(1), "{command} blocked unrelated query: {:?}", start.elapsed());
        let answer = work.join().unwrap();
        assert!(
            answer.is_ok() || answer.error.as_ref().is_some_and(|e| !e.code.is_empty() && !e.code.contains("internal")),
            "{command}: {answer:?}"
        );
    }
}

#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

#[path = "c13_support/mod.rs"]
mod c13_support;
mod c33_support;
mod common;
#[path = "../src/runs.rs"]
#[allow(dead_code, reason = "review exercises cache eviction directly")]
mod reviewed_runs;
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
        pieces: if ty == ParticleType::Shatter {
            Arc::from([[0.0, 100.0, 0.0], [0.0, 120.0, 0.0]])
        } else {
            Arc::from([])
        },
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
fn b13_zero_cap_and_intensity_pause_all_types() {
    for ty in [
        ParticleType::Rain,
        ParticleType::Snow,
        ParticleType::Hail,
        ParticleType::Fog,
        ParticleType::Cloud,
        ParticleType::Eruption,
        ParticleType::Shatter,
        ParticleType::Magic,
        ParticleType::Explosion,
        ParticleType::Splash,
        ParticleType::Fire,
        ParticleType::Celestial,
    ] {
        let mut b = block(ty, None, 12.0);
        b.max_particles = 0;
        let mut s = Simulation::new(Arc::new(b.clone()));
        for _ in 0..100 {
            s.step();
            assert_eq!(s.count(), 0, "{ty:?}");
        }
        b.max_particles = 3000;
        b.values = (0..40)
            .map(|n| Values { intensity: if (10..30).contains(&n) { 0.0 } else { 1.0 }, ..b.values[0] })
            .collect();
        let mut s = Simulation::new(Arc::new(b));
        let mut born = 0;
        for n in 0..40 {
            s.step();
            if (10..30).contains(&n) && ty != ParticleType::Explosion {
                // Secondary births can continue from rockets; the default blast has no such source.
                assert_eq!(s.born(), born, "{ty:?} emits at zero");
            }
            born = s.born();
        }
        if ty != ParticleType::Shatter {
            assert!(s.born() > born_at_pause(ty), "{ty:?}");
        }
    }
}

fn born_at_pause(ty: ParticleType) -> u64 {
    let mut s = Simulation::new(Arc::new(block(ty, None, 1.0)));
    for _ in 0..10 {
        s.step();
    }
    s.born()
}

#[test]
fn b14_remaining_lifetimes_and_collapsed_birth_axes() {
    let mut outside = Vec::new();
    for ty in [ParticleType::Eruption, ParticleType::Shatter, ParticleType::Splash, ParticleType::Celestial] {
        for life in [0, 1, -1] {
            for axis in 0..3 {
                let mut b = block(ty, None, 2.0);
                b.lifetime = life;
                b.area[axis] = 0.0;
                b.values = Arc::from([Values { speed_min: 0.0, speed_max: 0.0, ..b.values[0] }]);
                let mut s = Simulation::new(Arc::new(b));
                for _ in 0..40 {
                    s.step();
                    for p in s.places() {
                        assert!(p.pos.iter().chain(p.vel.iter()).all(|x| x.is_finite()), "{ty:?}");
                        if life >= 0 {
                            assert!(p.age <= life as u32, "{ty:?}, {life}: {p:?}");
                        }
                        if axis != 1 && p.pos[axis] != 0.0 {
                            let fault = format!("{ty:?}, lifetime {life}, axis {axis}");
                            if !outside.contains(&fault) {
                                outside.push(fault);
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(outside.is_empty(), "collapsed birth axes have nonzero positions: {outside:?}");
}

#[test]
fn b12_smoke_and_rain_xz_wind_arithmetic() {
    for (ty, variant, blend) in [(ParticleType::Rain, None, 0.1), (ParticleType::Fire, Some("smoke"), 0.04)] {
        let mut b = block(ty, variant, 1.0);
        b.max_particles = 1;
        b.values =
            Arc::from([Values { speed_min: 3.0, speed_max: 3.0, direction: [300.0, 0.0, 400.0], ..b.values[0] }]);
        let mut s = Simulation::new(Arc::new(b));
        s.step();
        let mut checks = 0;
        for _ in 0..12 {
            let old = s.places();
            s.step();
            let new = s.places();
            for a in &old {
                if let Some(z) = new.iter().find(|p| p.order == a.order) {
                    // Direction's norm is 500, strength 0.5: wind = [0.3,0,0.4].
                    for (axis, target) in [(0, 0.9), (2, 1.2)] {
                        let velocity = a.vel[axis] + (target - a.vel[axis]) * blend;
                        assert!((z.vel[axis] - velocity).abs() < 1e-10);
                        assert!((z.pos[axis] - (a.pos[axis] + velocity)).abs() < 1e-10);
                    }
                    checks += 1;
                }
            }
        }
        assert!(checks > 5);
    }
}

#[test]
fn b12_sparks_point_along_flight_and_fireworks_have_secondary_births() {
    for (ty, variant) in [(ParticleType::Fire, Some("sparks")), (ParticleType::Eruption, None)] {
        let mut b = block(ty, variant, 3.0);
        if ty == ParticleType::Eruption {
            b.kind = b.kind.flying(tt_fx::engine::Flight::Along);
        }
        let mut s = Simulation::new(Arc::new(b));
        for _ in 0..20 {
            s.step();
            for p in s.places() {
                if p.vel[0] == 0.0 && p.vel[1] == 0.0 {
                    continue;
                }
                let expected = p.vel[1].atan2(p.vel[0]).to_degrees() + 90.0;
                assert!((p.rotation - expected).abs() < 1e-6, "{p:?}: {expected}");
            }
        }
    }
    let mut b = block(ParticleType::Explosion, Some("fireworks"), 20.0);
    b.max_particles = 3000;
    b.lifetime = 512;
    let mut s = Simulation::new(Arc::new(b));
    let mut secondary = false;
    for _ in 0..60 {
        let old = s.places();
        s.step();
        for z in s.places().iter().filter(|p| p.group == 1) {
            secondary = true;
            if let Some(a) = old.iter().find(|a| a.order == z.order) {
                for axis in 0..3 {
                    let gravity = if axis == 1 { 0.16 } else { 0.0 };
                    let expected = (a.vel[axis] - gravity) * 0.93;
                    assert!((z.vel[axis] - expected).abs() < 1e-10);
                    assert!((z.pos[axis] - a.pos[axis] - expected).abs() < 1e-10);
                }
            }
        }
    }
    assert!(secondary);
}

#[test]
fn b11_simulation_job_before_snapshot() {
    for ty in TYPES {
        let h = fixture();
        let (id, _) = made(&h, ty, json!({}), json!({}));
        c13_support::job_ok(&h, "fx.simulation.run", json!({"effectId":id,"toFrame":60}));
        let after = particles(&h, &id, 60)["particles"].clone();
        let fresh = fixture();
        let (other, _) = made(&fresh, ty, json!({}), json!({}));
        assert_eq!(after, particles(&fresh, &other, 60)["particles"], "{ty}");
    }
}

#[test]
fn b20_every_preset_at_three_frames_is_finite_visible_and_uncapped() {
    fn finite(v: &Value) -> bool {
        match v {
            Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
            Value::Array(a) => a.iter().all(finite),
            Value::Object(m) => m.values().all(finite),
            _ => true,
        }
    }
    let h = fixture();
    let mut count = 0;
    for ty in TYPES {
        let (id, b) = made(&h, ty, json!({}), json!({}));
        for p in ok(&h, "fx.preset.list", json!({"particleType":ty,"source":"builtin"}))["presets"].as_array().unwrap()
        {
            ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":p["id"]}));
            let record = ok(&h, "fx.block.get", json!({"blockId":b["id"]}));
            let cap = record["static"]["maxParticles"].as_u64().unwrap();
            let mut visible = false;
            for frame in [1, 24, 60, 240] {
                let shot = particles(&h, &id, frame);
                assert!(finite(&shot), "{} frame {frame}", p["id"]);
                let alive = shot["count"].as_u64().unwrap();
                if frame == 24 || frame == 60 {
                    visible |= alive > 0;
                }
                if !["fog", "cloud", "shatter"].contains(&ty) {
                    assert!(alive < cap, "{} frame {frame}: {alive} reaches cap {cap}", p["id"]);
                }
            }
            assert!(visible, "{} invisible at both 24 and 60", p["id"]);
            count += 1;
        }
        ok(&h, "element.delete", json!({"elementIds":[id]}));
    }
    assert_eq!(count, 150);
}

#[test]
fn b15_ordinary_child_and_front_element_picture_order() {
    let h = fixture();
    c33_support::clear(&h);
    let colours = c33_support::solids(&h, 3);
    let source = c33_support::square(&h, "Sprite", 40.0, &colours[0].0);
    let child = c33_support::square(&h, "Child", 80.0, &colours[1].0);
    let (id, _) = made(
        &h,
        "hail",
        json!({"maxParticles":1,"areaWidth":0,"areaHeight":600,"areaDepth":0,"fade":false}),
        json!({"intensity":1,"speedMin":0,"speedMax":0}),
    );
    ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[source]}));
    ok(&h, "element.parent.set", json!({"elementIds":[child],"parentId":id}));
    let with_child = png(&h, 1);
    ok(&h, "element.visibility.set", json!({"elementIds":[child],"scope":"scene","visible":false}));
    let sprite_only = png(&h, 1);
    assert_ne!(with_child, sprite_only);
    ok(&h, "element.visibility.set", json!({"elementIds":[child],"scope":"scene","visible":true}));
    let front = c33_support::square(&h, "Front", 200.0, &colours[2].0);
    ok(&h, "anim.transform.set", json!({"nodeIds":[front],"target":"static","position":{"z":1}}));
    let both = png(&h, 1);
    ok(&h, "element.visibility.set", json!({"elementIds":[id],"scope":"scene","visible":false}));
    assert_eq!(png(&h, 1), both, "front square occludes child and particles");
}

#[test]
fn b10_four_block_move_and_end_stretches_keep_preroll_and_keys() {
    for key_mode in ["keep", "scale"] {
        let h = fixture();
        let (id, _) = made(&h, "rain", json!({"duration":80}), json!({}));
        for frame in [21, 41, 61] {
            ok(&h, "fx.block.add", json!({"effectId":id,"frame":frame}));
        }
        let before = fx(&h, &id)["blocks"].as_array().unwrap().clone();
        for b in &before {
            let first = b["static"]["firstFrame"].as_i64().unwrap();
            ok(&h, "fx.block.set", json!({"blockId":b["id"],"values":{"simulationStart":first-7}}));
            ok(&h, "fx.keyframe.add", json!({"effectId":id,"frame":first+2}));
            set(&h, &id, first + 17, json!({"intensity":7}));
        }
        ok(&h, "element.timing.set", json!({"elementIds":[id],"startDelta":9,"keyframes":key_mode}));
        let moved = fx(&h, &id)["blocks"].as_array().unwrap().clone();
        for (i, b) in moved.iter().enumerate() {
            let first = 10 + i as i64 * 20;
            assert_eq!(b["static"]["firstFrame"], first);
            assert_eq!(b["static"]["simulationStart"], first - 7);
            assert_eq!(b["dynamic"]["intensity"]["keyframes"][0]["frame"], first + 2);
        }
        // Right end changes only the final block; the final curve is scaled or cropped.
        ok(&h, "element.timing.set", json!({"elementIds":[id],"duration":70,"anchor":"start","keyframes":key_mode}));
        let right = fx(&h, &id)["blocks"].as_array().unwrap().clone();
        assert_eq!(&right[..3], &moved[..3]);
        assert_eq!(right[3]["static"]["duration"], 10);
        assert_eq!(right[3]["static"]["simulationStart"], 63);
        let keys = right[3]["dynamic"]["intensity"]["keyframes"].as_array().unwrap();
        assert!(keys.iter().all(|k| k["frame"].as_i64().unwrap() <= 79));
        // Left end keeps all other blocks' absolute keys and preserves seven frames of pre-roll.
        ok(&h, "element.timing.set", json!({"elementIds":[id],"duration":65,"anchor":"end","keyframes":key_mode}));
        let left = fx(&h, &id)["blocks"].as_array().unwrap().clone();
        assert_eq!(left[0]["static"]["firstFrame"], 15);
        assert_eq!(left[0]["static"]["simulationStart"], 8);
        assert_eq!(&left[1..], &right[1..]);
    }
}

#[test]
fn b16_peg_variants_fallback_and_both_shatter_forms() {
    use std::collections::BTreeSet;
    let h = fixture();
    c33_support::clear(&h);
    let colours = c33_support::solids(&h, 3);
    let (id, _) = made(&h, "hail", json!({"simulationStart":-30}), json!({"intensity":10}));
    let own = particles(&h, &id, 20)["particles"].clone();
    let a = c33_support::square(&h, "First", 40.0, &colours[1].0);
    let b = c33_support::square(&h, "Second", 20.0, &colours[2].0);
    ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[a,b]}));
    let peg = ok(&h, "element.parentPeg.create", json!({"elementIds":[a,b]}))["pegId"].clone();
    let two = particles(&h, &id, 20)["particles"].clone();
    let variants: BTreeSet<_> = two.as_array().unwrap().iter().map(|p| p["variant"].as_u64().unwrap()).collect();
    assert_eq!(variants, BTreeSet::from([0, 1]));
    let picture = png(&h, 20);
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds":[peg],"target":"static","position":{"x":100,"y":-77},"rotation":113}),
    );
    assert_eq!(png(&h, 20), picture);
    ok(&h, "element.delete", json!({"elementIds":[a,b]}));
    assert_eq!(particles(&h, &id, 20)["particles"], own);
    ok(&h, "element.delete", json!({"elementIds":[id]}));
    let source = c33_support::square(&h, "BreakMe", 80.0, &colours[1].0);
    let pieces = c33_support::square(&h, "Piece", 30.0, &colours[2].0);
    let (id, _) =
        made(&h, "shatter", json!({"maxParticles":7,"floorLevel":0}), json!({"intensity":1,"speedMin":0,"speedMax":0}));
    ok(&h, "element.visibility.set", json!({"elementIds":[pieces],"scope":"scene","visible":false}));
    ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[source]}));
    assert_eq!(particles(&h, &id, 1)["count"], 7, "one drawing makes cells");
    let one = png(&h, 1);
    ok(&h, "element.visibility.set", json!({"elementIds":[pieces],"scope":"scene","visible":true}));
    ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":[pieces]}));
    assert_eq!(particles(&h, &id, 1)["count"], 1, "second drawing's one closed square is one piece");
    assert_ne!(png(&h, 1), one, "second drawing crops the first");
}

#[test]
fn b17_palette_installed_once_edited_kept_and_neighbour_unchanged() {
    let h = fixture();
    let (id, _) = made(&h, "snow", json!({}), json!({}));
    ok(&h, "fx.block.add", json!({"effectId":id,"frame":121}));
    let neighbour = ok(&h, "fx.block.get", json!({"effectId":id,"frame":121}));
    let palettes = || {
        let d = h.snapshot().unwrap().unwrap();
        fn without_revs(v: &mut Value) {
            match v {
                Value::Object(m) => {
                    m.remove("rev");
                    for v in m.values_mut() {
                        without_revs(v);
                    }
                }
                Value::Array(a) => {
                    for v in a {
                        without_revs(v);
                    }
                }
                _ => {}
            }
        }
        d.palettes()
            .map(|p| {
                let mut v = serde_json::to_value(p).unwrap();
                without_revs(&mut v);
                v
            })
            .collect::<Vec<_>>()
    };
    let before = palettes();
    ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":"builtin.snow.coins"}));
    let added = palettes();
    assert_eq!(added.len(), before.len() + 1);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(palettes(), before);
    ok(&h, "edit.redo", json!({}));
    assert_eq!(palettes(), added);
    let colour = added.last().unwrap()["swatches"][0]["colourId"].clone();
    ok(&h, "colour.swatch.set", json!({"colourId":colour,"kind":"solid","rgba":"#123456FF"}));
    let edited = palettes();
    ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":"builtin.snow.normal"}));
    ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":"builtin.snow.coins"}));
    assert_eq!(palettes(), edited);
    assert_eq!(ok(&h, "fx.block.get", json!({"effectId":id,"frame":121})), neighbour);
}

#[test]
fn b18_nearer_particle_covers_farther_in_the_picture() {
    let h = fixture();
    c33_support::clear(&h);
    let colours = c33_support::solids(&h, 3);
    let sprites: Vec<_> =
        (1..3).map(|i| c33_support::square(&h, &format!("Cover{i}"), 1000.0, &colours[i].0)).collect();
    let (id, b) = made(
        &h,
        "hail",
        json!({"maxParticles":2,"areaWidth":0,"areaHeight":600,"areaDepth":1000,"fade":false,"lifetimeFrames":-1}),
        json!({"intensity":2,"speedMin":0,"speedMax":0}),
    );
    ok(&h, "fx.paramElement.add", json!({"effectId":id,"slot":"sprites","elementIds":sprites}));
    let mut checked = false;
    for seed in 1..=20 {
        ok(&h, "fx.block.seed.set", json!({"blockId":b["id"],"seed":seed}));
        let shot = particles(&h, &id, 1);
        let ps = shot["particles"].as_array().unwrap();
        assert_eq!(ps.len(), 2);
        if ps[0]["variant"] == ps[1]["variant"] {
            continue;
        }
        let near = ps
            .iter()
            .max_by(|a, b| a["pos"]["z"].as_f64().unwrap().total_cmp(&b["pos"]["z"].as_f64().unwrap()))
            .unwrap();
        let colour = colours[1 + near["variant"].as_u64().unwrap() as usize].1;
        let data = tt_persist::b64::decode(png(&h, 1).as_str().unwrap()).unwrap();
        let (_, _, rgba) = tt_render::decode_png(&data, 8192).unwrap();
        assert_eq!(&rgba[(45 * 160 + 80) * 4..(45 * 160 + 80) * 4 + 4], &colour);
        checked = true;
        break;
    }
    assert!(checked, "two different colours at unequal depths");
}

#[test]
fn b19_remaining_preview_metadata_rows_and_picture_changes() {
    let h = fixture();
    ok(&h, "project.properties.set", json!({"cameraWidth":64,"cameraHeight":36}));
    let pal = ok(&h, "colour.palette.list", json!({}))["palettes"][0]["id"].clone();
    let swatch = ok(&h, "colour.swatch.list", json!({"paletteId":pal}))["swatches"][0]["colourId"].clone();
    let commands = [
        ("element.colour.set", json!({"elementIds":[el("Bob")],"marker":"#336699"})),
        ("colour.palette.rename", json!({"paletteId":pal,"name":"ReviewColours"})),
        ("colour.swatch.set", json!({"colourId":swatch,"name":"ReviewName"})),
        (
            "doc.object.patch",
            json!({"targets":[h.snapshot().unwrap().unwrap().project().id().as_str()],"props":{"name":"ReviewTitle"}}),
        ),
        ("doc.object.patch", json!({"targets":["pl_01K742SG26M7NBT20KCAM2NWXK"],"props":{"volume":-6}})),
    ];
    let cached = || ok(&h, "fx.preview.frame.get", json!({"frame":1,"size":"quarter"}))["png"].clone();
    for (command, args) in commands {
        c13_support::job_ok(&h, "fx.preview.render", json!({"startFrame":1,"endFrame":1,"size":"quarter"}));
        let before = cached();
        assert!(before.is_string());
        for (command, args) in [(command, args), ("edit.undo", json!({})), ("edit.redo", json!({}))] {
            ok(&h, command, args);
            assert_eq!(cached(), before, "{command}");
            let fresh = ok(&h, "render.frame.run", json!({"frame":1,"scale":0.25,"quality":"final"}))["data"].clone();
            assert_eq!(fresh, before, "{command} retained pixels");
        }
    }
    for (command, args) in [
        ("colour.swatch.set", json!({"colourId":swatch,"kind":"solid","rgba":"#123456FF"})),
        ("project.properties.set", json!({"cameraWidth":80})),
    ] {
        c13_support::job_ok(&h, "fx.preview.render", json!({"startFrame":1,"endFrame":1}));
        ok(&h, command, args);
        assert!(cached().is_null(), "{command}");
        ok(&h, "edit.undo", json!({}));
        assert!(cached().is_null());
    }
}

#[test]
fn b19_swatch_order_keeps_preview_frames() {
    let h = fixture();
    ok(&h, "project.properties.set", json!({"cameraWidth":64,"cameraHeight":36}));
    c13_support::job_ok(&h, "fx.preview.render", json!({"startFrame":1,"endFrame":1,"size":"quarter"}));
    let cached = || ok(&h, "fx.preview.frame.get", json!({"frame":1,"size":"quarter"}))["png"].clone();
    let before = cached();
    assert!(before.is_string());
    let swatch = c33_support::colours(&h)[0].clone();
    ok(&h, "colour.swatch.move", json!({"colourId":swatch,"index":1}));
    let fresh = ok(&h, "render.frame.run", json!({"frame":1,"scale":0.25,"quality":"final"}))["data"].clone();
    assert_eq!(fresh, before, "swatch order does not change the rendered image");
    assert_eq!(cached(), before, "design note 6 section 10: swatch order preserves cached frames");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(cached(), before);
    ok(&h, "edit.redo", json!({}));
    assert_eq!(cached(), before);
}

#[test]
fn b10_actual_bar_gestures_over_four_blocks() {
    for (from, to, first, last) in [(7.02, 10.02, 10, 86), (86.98, 91.98, 7, 91), (16.5, 21.5, 12, 91)] {
        let h = fixture();
        let id = effect(
            &h,
            "natureParticles",
            json!({"startFrame":7,"blocks":[{"type":"rain","seed":7303,"static":{"duration":80}}]}),
        );
        for frame in [27, 47, 67] {
            ok(&h, "fx.block.add", json!({"effectId":id,"frame":frame}));
        }
        let blocks = fx(&h, &id)["blocks"].as_array().unwrap().clone();
        for b in &blocks {
            let frame = b["static"]["firstFrame"].as_i64().unwrap();
            ok(&h, "fx.block.set", json!({"blockId":b["id"],"values":{"simulationStart":frame-7}}));
            ok(&h, "fx.keyframe.add", json!({"effectId":id,"frame":frame+2}));
            set(&h, &id, frame + 17, json!({"intensity":7}));
        }
        let rows = ok(&h, "timeline.rows.list", json!({"sceneId":INTRO}));
        let row = rows["rows"].as_array().unwrap().iter().position(|r| r["elementId"] == id).unwrap();
        let ladder: Value =
            serde_json::from_str(include_str!("../../../desktop/src/timeline/timeline-layout.json")).unwrap();
        let z = &ladder["zoomLevels"][6];
        let per = z["cellWidth"].as_f64().unwrap() / z["framesPerCell"].as_f64().unwrap_or(1.0);
        let sample = |f: f64| json!({"x":(f-1.0)*per,"y":row as f64*22.0+11.0,"modifiers":[]});
        let layout = json!({"surface":"tracks","zoomLevel":6,"firstFrame":1,"platform":"windows"});
        let out = h.timing_replay(tt_executor::Origin::User, layout, json!([sample(from), sample(to)]), true).unwrap();
        assert_eq!(out["plan"]["commands"][0][0], "element.timing.set", "{out}");
        let blocks = fx(&h, &id)["blocks"].as_array().unwrap().clone();
        assert_eq!(blocks[0]["static"]["firstFrame"], first, "{out}");
        let end =
            blocks[3]["static"]["firstFrame"].as_i64().unwrap() + blocks[3]["static"]["duration"].as_i64().unwrap() - 1;
        assert_eq!(end, last, "{out}");
        for b in blocks {
            assert_eq!(
                b["static"]["firstFrame"].as_i64().unwrap() - b["static"]["simulationStart"].as_i64().unwrap(),
                7
            );
        }
    }
}

#[test]
fn b17_absent_preset_parameters_reset_to_type_defaults() {
    let h = fixture();
    let (id, b) = made(&h, "snow", json!({}), json!({}));
    let expected = ok(&h, "fx.block.get", json!({"blockId":b["id"]}));
    ok(
        &h,
        "fx.block.set",
        json!({"blockId":b["id"],"values":{"areaWidth":73,"areaDepth":3,"lifetimeFrames":7,"maxParticles":17}}),
    );
    set(&h, &id, 1, json!({"scale":13,"intensity":17,"speedMin":12,"speedMax":19}));
    ok(&h, "fx.preset.apply", json!({"effectId":id,"frame":1,"presetId":"builtin.snow.normal"}));
    let actual = ok(&h, "fx.block.get", json!({"blockId":b["id"]}));
    for field in ["areaWidth", "areaDepth", "lifetimeFrames", "maxParticles"] {
        assert_eq!(actual["static"][field], expected["static"][field], "{field}");
    }
    assert_eq!(actual["dynamic"], expected["dynamic"]);
}

#[test]
fn b12_snow_xz_wind_and_sway_arithmetic() {
    let mut b = block(ParticleType::Snow, None, 1.0);
    b.max_particles = 1;
    b.values = Arc::from([Values { speed_min: 3.0, speed_max: 3.0, direction: [300.0, 0.0, 400.0], ..b.values[0] }]);
    let mut rng = tt_fx::rng::Rng::birth(7303, 2, 0, 0);
    for _ in 0..7 {
        rng.unit();
    }
    let phase = rng.unit() * 360.0;
    let mut s = Simulation::new(Arc::new(b));
    s.step();
    for _ in 0..12 {
        let a = s.places()[0].clone();
        s.step();
        let z = s.places()[0].clone();
        let sway = |age: f64| (phase + 360.0 * age / 40.0).to_radians().sin();
        let delta = sway(f64::from(a.age) + 1.0) - sway(f64::from(a.age));
        for (axis, target, amplitude) in [(0, 0.9, 1.2), (2, 1.2, 0.6)] {
            let expected = a.vel[axis] + (target - a.vel[axis]) * 0.1 + amplitude * delta;
            assert!((z.vel[axis] - expected).abs() < 1e-7, "axis {axis}: {a:?} -> {z:?}, want {expected}");
            assert!((z.pos[axis] - a.pos[axis] - expected).abs() < 1e-7);
        }
    }
}

#[test]
fn b11_evicted_state_recomputes_the_identical_snapshot() {
    let runs = reviewed_runs::SharedRuns::default();
    let mut original = block(ParticleType::Snow, None, 0.7);
    original.values =
        (0..100_000).map(|n| Values { scale: 100.0 + f64::from(n) / 10000.0, ..original.values[0] }).collect();
    let old = Arc::new(original.clone());
    let want = reviewed_runs::at(&runs, &old, 60, &mut || false).unwrap().places();
    let weak = Arc::downgrade(&old);
    drop(old);
    for seed in 1..=45 {
        let mut pressure = original.clone();
        pressure.seed = seed;
        pressure.max_particles = 0;
        // Each run gets an independent sampled array as the executor produces.
        pressure.values = pressure.values.iter().copied().collect();
        reviewed_runs::at(&runs, &Arc::new(pressure), 1, &mut || false).unwrap();
    }
    assert!(weak.upgrade().is_none(), "the original run and its states were evicted");
    let again = reviewed_runs::at(&runs, &Arc::new(original), 60, &mut || false).unwrap();
    assert_eq!(again.places(), want);
    assert!(!want.is_empty());
}

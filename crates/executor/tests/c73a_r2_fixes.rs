#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

#[path = "c13_support/mod.rs"]
mod c13_support;
mod common;
#[path = "../src/runs.rs"]
#[allow(dead_code, reason = "review uses the cache's own account")]
mod reviewed_runs;
#[path = "c72/support.rs"]
#[allow(dead_code, clippy::panic, reason = "shared helpers")]
mod support;

use common::*;
use serde_json::{Value, json};
use std::sync::Arc;
use support::*;
use tt_fx::{
    engine::{Block, Simulation, Values},
    types::Kind,
};
use tt_model::entities::effect::ParticleType;

fn block(ty: ParticleType, rate: f64) -> Block {
    let kind = Kind::new(ty, None).unwrap();
    Block {
        kind,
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
fn a07_thousandths_and_resumed_fractional_births() {
    for rate in [1_u64, 100, 300, 700, 1100, 2300, 998999] {
        let mut b = block(ParticleType::Snow, rate as f64 / 1000.0);
        b.max_particles = 0; // Discarded births still count, without millions of live places.
        let mut s = Simulation::new(Arc::new(b));
        let mut resumed = None;
        for n in 1..=5000_u64 {
            s.step();
            assert_eq!(s.born(), rate * n / 1000, "rate {rate}, step {n}");
            if n == 2413 {
                resumed = Some(s.clone());
            }
            if n > 2413 {
                let r = resumed.as_mut().unwrap();
                r.step();
                assert_eq!(*r, s);
            }
        }
    }
    let mut b = block(ParticleType::Snow, 0.0);
    b.max_particles = 0;
    b.values = (0..5000).map(|n| Values { intensity: f64::from(n % 17) / 1000.0, ..b.values[0] }).collect();
    let mut s = Simulation::new(Arc::new(b));
    let mut total = 0_u64;
    for n in 0..5000_u64 {
        total += n % 17;
        s.step();
        assert_eq!(s.born(), total / 1000);
    }
}

#[test]
fn a04_many_keyed_inputs_are_released_by_the_cache() {
    let runs = reviewed_runs::SharedRuns::default();
    let mut weak = Vec::new();
    for seed in 0..45 {
        let mut b = block(ParticleType::Snow, 0.0);
        b.seed = seed;
        b.max_particles = 0;
        b.values = (0..100_000).map(|n| Values { scale: f64::from(n) / 1000.0, ..b.values[0] }).collect();
        let b = Arc::new(b);
        weak.push(Arc::downgrade(&b));
        let state = reviewed_runs::at(&runs, &b, 1, &mut || false).unwrap();
        assert_eq!(state.frame(), 1);
        drop(state);
        drop(b);
        let inputs: usize = weak.iter().filter_map(std::sync::Weak::upgrade).map(|b| b.bytes()).sum();
        assert!(inputs < 128 * 1024 * 1024, "retained inputs alone: {inputs}");
    }
    assert!(weak[0].upgrade().is_none());
    assert!(weak.last().unwrap().upgrade().is_some());
}

#[test]
fn a08_fog_width_zero_axes_repeatability_and_prefix() {
    for ty in [ParticleType::Fog, ParticleType::Cloud] {
        for width in [0.0_f64, 1.0, 10.0, 639.0, 640.0, 641.0, 1999.0] {
            for cap in [1, 2, 7, 50] {
                let mut b = block(ty, 10.0);
                b.area = [width, 0.0, 0.0];
                b.max_particles = cap;
                let mut s = Simulation::new(Arc::new(b.clone()));
                let mut again = Simulation::new(Arc::new(b.clone()));
                let mut larger = b;
                larger.max_particles = 50;
                let mut larger = Simulation::new(Arc::new(larger));
                let side = width / 2.0 + 320.0_f64.min(width / 2.0);
                for frame in 1..=240 {
                    s.step();
                    again.step();
                    larger.step();
                    assert_eq!(s, again);
                    assert_eq!(s.count(), cap as usize);
                    for p in s.places() {
                        assert!(p.pos.iter().all(|x| x.is_finite()));
                        assert!((-side..=side).contains(&p.pos[0]), "{ty:?} width {width}, frame {frame}: {p:?}");
                        assert_eq!([p.pos[1], p.pos[2]], [0.0, 0.0]);
                        assert_eq!(Some(&p), larger.places().iter().find(|q| q.number == p.number));
                    }
                    if frame == 1 && width > 0.0 && cap.is_power_of_two() {
                        let mut cells: Vec<_> = s
                            .places()
                            .iter()
                            .map(|p| ((p.pos[0] + side) / (side * 2.0) * f64::from(cap)) as u32)
                            .collect();
                        cells.sort_unstable();
                        assert_eq!(cells, (0..cap).collect::<Vec<_>>());
                    }
                }
            }
        }
    }
}

#[test]
fn a02_exact_batch_bound_warm_dry_and_rollback() {
    let h = fixture();
    let id = effect(
        &h,
        "natureParticles",
        json!({"startFrame":1,"blocks":[{"type":"snow","seed":17,
        "static":{"duration":100000,"maxParticles":1},"dynamic":{"intensity":0}}]}),
    );
    let bid = ok(&h, "fx.block.get", json!({"effectId":id,"frame":1}))["id"].clone();
    // 1000 frames x 3000 = exactly the bound; 3,000,001 = 100,000 x 30 + 1.
    ok(&h, "fx.block.set", json!({"blockId":bid,"values":{"maxParticles":3000}}));
    let allowed =
        batch(&h, json!({"label":"review","steps":[{"id":"fx.particles.get","params":{"effectId":id,"frame":1000}}]}));
    assert!(allowed.is_ok(), "{allowed:?}");
    ok(&h, "fx.block.set", json!({"blockId":bid,"values":{"maxParticles":30}}));
    let two = effect(
        &h,
        "natureParticles",
        json!({"startFrame":100000,"blocks":[{"type":"snow",
        "static":{"duration":1,"maxParticles":1},"dynamic":{"intensity":0}}]}),
    );
    for command in ["render.frame.run", "fx.renderList.get", "inspect.frame.describe", "inspect.hitTest"] {
        let params = match command {
            "render.frame.run" => json!({"frame":100000,"width":16,"height":16}),
            "fx.renderList.get" => json!({"frame":100000,"includeParticles":true}),
            "inspect.hitTest" => json!({"frame":100000,"space":"image","point":{"x":8,"y":8}}),
            _ => json!({"frame":100000,"detail":"full"}),
        };
        ok(&h, command, params.clone()); // warm; outside a batch is valid
        let before = fx(&h, &two);
        for dry in [false, true] {
            let env = batch(
                &h,
                json!({"atomic":true,"dryRun":dry,"label":"review","steps":[
                {"id":"element.rename","params":{"elementId":two,"name":"RolledBack"}},
                {"id":command,"params":params}]}),
            );
            let e = env.steps.unwrap()[1].error.clone().unwrap();
            assert_eq!(e.code, "limit.exceeded", "{command}: {e:?}");
            assert_eq!(e.details["actual"], 3_000_001);
            assert_eq!(fx(&h, &two), before);
        }
    }
}

#[test]
fn a05_render_nodes_exact_layer_budget() {
    use tt_render::scope::{Batch, ColourTransform, Node, Scope, ScopeKind, Stamp, Variant};
    use tt_render::{El, Item, Options, Paint, Rule, render_nodes};
    let path = vec![El::MoveTo(0.0, 0.0), El::LineTo(6.0, 0.0), El::LineTo(6.0, 6.0), El::LineTo(0.0, 6.0), El::Close];
    let item = Item::Fill { path: path.clone(), rule: Rule::EvenOdd, paint: Paint::Solid([255; 4]) };
    for (cut, large, nested) in
        [(false, false, false), (true, false, false), (false, true, false), (false, false, true)]
    {
        let variant = Variant { items: vec![item.clone()], cut: cut.then(|| path.clone()) };
        let stamp = Stamp {
            transform: if large { [100.0, 0.0, 0.0, 100.0, -100.0, -100.0] } else { [1.0, 0.0, 0.0, 1.0, 4.0, 4.0] },
            variant: 0,
            alpha: if cut { 1.0 } else { 0.5 },
        };
        let mut nodes = vec![Node::Batch(Batch { variants: vec![variant], places: vec![stamp] })];
        let mut need = if large { 16 * 16 * 4 } else { 8 * 8 * 4 };
        if nested {
            for tag in 0..2 {
                nodes = vec![Node::Scope(Scope {
                    kind: ScopeKind::Flatten(ColourTransform::IDENTITY),
                    bounds: [0, 0, 16, 16],
                    nodes,
                    tag,
                })];
                need += 16 * 16 * 4;
            }
        }
        let draw = |max_offscreen| {
            render_nodes((16, 16), [0; 4], &nodes, Options { max_offscreen, ..Options::default() }, &mut |_| Ok(()))
        };
        assert!(draw(need).is_ok(), "need {need}");
        assert!(draw(need - 1).is_err(), "one byte below {need}");
    }
}

#[test]
fn a03_equal_depth_list_uses_observed_birth_order_across_groups() {
    use std::collections::BTreeMap;
    for (ty, variant) in [
        ("rain", None),
        ("snow", None),
        ("hail", None),
        ("fog", None),
        ("cloud", None),
        ("eruption", None),
        ("magic", Some("glitter")),
        ("explosion", Some("blast")),
        ("explosion", Some("fireworks")),
        ("splash", None),
        ("fire", Some("sparks")),
        ("celestial", Some("fireBurst")),
    ] {
        let h = fixture();
        let nature = ["rain", "snow", "hail", "fog", "cloud", "eruption"].contains(&ty);
        let id = effect(
            &h,
            if nature { "natureParticles" } else { "actionParticles" },
            json!({"startFrame":1,
            "blocks":[{"type":ty,"variant":variant,"seed":7303,"static":{"duration":80,"areaDepth":0,"lifetimeFrames":512},
            "dynamic":{"intensity":10,"speedMin":0,"speedMax":0}}]}),
        );
        let peg = ok(&h, "element.parentPeg.create", json!({"elementIds":[id]}))["pegId"].clone();
        ok(&h, "anim.transform.set", json!({"nodeIds":[peg],"target":"static","scale":{"x":1,"y":-1}}));
        let mut first = BTreeMap::new();
        let mut last = Value::Null;
        for frame in 1..=60 {
            last = ok(&h, "fx.particles.get", json!({"effectId":id,"frame":frame,"space":"scene"}));
            for p in last["particles"].as_array().unwrap() {
                first.entry(p["index"].as_u64().unwrap()).or_insert(frame);
            }
        }
        let mut wanted = last["particles"].as_array().unwrap().clone();
        wanted.sort_by(|a, b| {
            let index = |p: &Value| p["index"].as_u64().unwrap();
            let depth = |p: &Value| p["pos"]["z"].as_f64().unwrap() + 0.0;
            depth(a).total_cmp(&depth(b)).then_with(|| {
                let (a, b) = (index(a), index(b));
                (first[&a], a % 8, a / 8).cmp(&(first[&b], b % 8, b / 8))
            })
        });
        let list = ok(&h, "fx.renderList.get", json!({"frame":60,"includeParticles":true}));
        let rows: Vec<_> = list["items"].as_array().unwrap().iter().filter(|r| r["elementId"] == id).skip(1).collect();
        assert_eq!(rows.len(), wanted.len(), "{ty} {variant:?}");
        for (r, p) in rows.iter().zip(wanted) {
            for (axis, i) in [("x", 3), ("y", 7), ("z", 11)] {
                assert!(
                    (r["worldMatrix"][i].as_f64().unwrap() - p["pos"][axis].as_f64().unwrap()).abs() < 1e-9,
                    "{ty} {variant:?}: {r} != {p}"
                );
            }
        }
    }
}

#[test]
fn a02_identical_blocks_each_count_towards_the_batch_sum() {
    let h = fixture();
    for _ in 0..2 {
        effect(
            &h,
            "natureParticles",
            json!({"startFrame":1,"blocks":[{"type":"snow","seed":17,
            "static":{"duration":1100,"maxParticles":1501},"dynamic":{"intensity":0}}]}),
        );
    }
    let params = json!({"frame":1000,"width":16,"height":16});
    ok(&h, "render.frame.run", params.clone());
    for dry in [false, true] {
        let env = batch(
            &h,
            json!({"label":"identical blocks","atomic":true,"dryRun":dry,
            "steps":[{"id":"render.frame.run","params":params}]}),
        );
        let step = &env.steps.as_ref().unwrap()[0];
        assert!(step.error.is_some(), "two distinct blocks need 1000 x 1501 x 2 = 3,002,000: {env:?}");
        let e = step.error.as_ref().unwrap();
        assert_eq!(e.code, "limit.exceeded");
        assert_eq!(e.details["actual"], 3_002_000);
    }
}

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
fn a01_unknown_blocks_survive_queries_history_and_copy() {
    for (minor, unknown_at, only) in [(false, 1, false), (true, 1, false), (false, 0, false), (false, 0, true)] {
        let d = c13_support::tmp();
        let folder = d.join("Unknown.animpkg");
        let (entry, id) = raw_folder(&folder);
        let mut v: Value = serde_json::from_slice(&std::fs::read(&entry).unwrap()).unwrap();
        let mut blocks = Vec::new();
        for i in 0..if only { 1 } else { 3 } {
            let mut b = v["blocks"][0].clone();
            b["id"] = json!(format!("pb_0000000000000000000000000{i}"));
            b["static"]["firstFrame"] = json!(1 + i * 16);
            b["static"]["simulationStart"] = json!(1 + i * 16);
            b["static"]["duration"] = json!(if only { 48 } else { 16 });
            b["dynamic"]["intensity"] = json!({"value":2});
            if i == unknown_at {
                b["particleType"] = json!("lava");
                b["reviewOne"] = json!({"hold":[1,"two",{"three":true}]});
                b["reviewTwo"] = json!([null, 0.125, false]);
            }
            blocks.push(b);
        }
        v["blocks"] = json!(blocks);
        std::fs::write(&entry, raw_bytes(&v)).unwrap();
        if minor {
            std::fs::write(
                folder.join("manifest.json"),
                raw_bytes(&json!({"format":"animpkg","formatVersion":"1.1","minReaderVersion":"1.0","documentRev":1})),
            )
            .unwrap();
        }
        let h = c13_support::spawn(&d.join("user"));
        c13_support::job_ok(&h, "project.open", json!({"path":folder}));
        let bid = blocks[unknown_at]["id"].clone();
        let frame = 1 + unknown_at * 16;
        assert_eq!(ok(&h, "fx.block.get", json!({"blockId":bid}))["type"], "lava");
        for (command, args) in [
            ("fx.block.list", json!({"effectId":id})),
            ("fx.params.get", json!({"effectId":id,"frame":frame})),
            ("fx.particles.get", json!({"effectId":id,"frame":frame})),
            ("fx.renderList.get", json!({"frame":frame,"includeParticles":true})),
            ("inspect.frame.describe", json!({"frame":frame,"detail":"full"})),
            ("inspect.hitTest", json!({"frame":frame,"space":"image","point":{"x":20,"y":20}})),
            ("render.frame.run", json!({"frame":frame,"width":32,"height":18})),
        ] {
            ok(&h, command, args);
        }
        assert_eq!(ok(&h, "fx.particles.get", json!({"effectId":id,"frame":frame}))["count"], 0);
        c13_support::job_ok(&h, "fx.preview.render", json!({"startFrame":frame,"endFrame":frame,"size":"quarter"}));
        let saved = d.join("Kept.animpkg");
        let check = || {
            c13_support::job_ok(&h, "doc.package.export", json!({"path":saved,"form":"folder","onExists":"overwrite"}));
            let back: Value =
                serde_json::from_slice(&std::fs::read(saved.join(entry.strip_prefix(&folder).unwrap())).unwrap())
                    .unwrap();
            let mut b = back["blocks"][unknown_at].clone();
            b["rev"] = blocks[unknown_at]["rev"].clone();
            assert_eq!(b, blocks[unknown_at], "all raw members retained");
        };
        check();
        ok(&h, "element.rename", json!({"elementId":id,"name":"UnknownKept"}));
        ok(&h, "edit.undo", json!({}));
        check();
        for (command, args) in [
            ("fx.block.type.set", json!({"blockId":bid,"type":"rain"})),
            ("fx.preset.apply", json!({"effectId":id,"frame":frame,"presetId":"builtin.snow.normal"})),
            ("fx.block.set", json!({"blockId":bid,"values":{"duration":15}})),
            ("fx.block.add", json!({"effectId":id,"frame":frame+4})),
        ] {
            ok(&h, command, args);
            ok(&h, "edit.undo", json!({}));
            check();
            ok(&h, "edit.redo", json!({}));
            ok(&h, "edit.undo", json!({}));
            check();
        }
        let copy = ok(&h, "element.duplicate", json!({"elementIds":[id]}))["elementIds"][0].clone();
        assert_eq!(ok(&h, "fx.block.list", json!({"effectId":copy}))["blocks"][unknown_at]["type"], "lava");
        ok(&h, "cell.clipboard.set", json!({"elementIds":[id],"wholeElements":true}));
        let copy = ok(&h, "cell.clipboard.apply", json!({"elementId":id,"frame":1}))["elementIds"][0].clone();
        assert_eq!(ok(&h, "fx.block.list", json!({"effectId":copy}))["blocks"][unknown_at]["type"], "lava");
        if !only {
            ok(&h, "fx.block.remove", json!({"blockId":bid}));
            ok(&h, "edit.undo", json!({}));
            check();
        }
        let again = c13_support::spawn(&d.join("again"));
        c13_support::job_ok(&again, "project.open", json!({"path":saved}));
        assert_eq!(ok(&again, "fx.block.get", json!({"blockId":bid}))["type"], "lava");
    }
}

#[test]
fn a09_absent_null_empty_and_zero_duration_blocks() {
    for case in ["absent", "null", "empty", "zero", "variant", "sprites"] {
        let d = c13_support::tmp();
        let folder = d.join("Repair.animpkg");
        let (entry, id) = raw_folder(&folder);
        let mut v: Value = serde_json::from_slice(&std::fs::read(&entry).unwrap()).unwrap();
        match case {
            "absent" => {
                v.as_object_mut().unwrap().remove("blocks");
            }
            "null" => v["blocks"] = Value::Null,
            "empty" => v["blocks"] = json!([]),
            "zero" => v["blocks"][0]["static"]["duration"] = json!(0),
            "variant" => v["blocks"][0]["variant"] = json!("futureVariant"),
            _ => v["blocks"][0]["spriteSetId"] = json!("futureSprites"),
        }
        std::fs::write(entry, raw_bytes(&v)).unwrap();
        let loaded = tt_persist::load(&folder, &Default::default()).unwrap();
        assert!(loaded.report.issues.iter().any(|x| x.object_id.as_deref() == Some(&id)), "{case}");
        if case != "zero" {
            let e = loaded.doc.element(&tt_model::Id::parse(&id).unwrap()).unwrap();
            let back = tt_model::object::to_json(e).unwrap();
            assert!(!back["blocks"].as_array().unwrap().is_empty());
            if case == "variant" {
                assert_eq!(back["blocks"][0]["variant"], "futureVariant");
            }
            if case == "sprites" {
                assert_eq!(back["blocks"][0]["spriteSetId"], "futureSprites");
            }
        }
    }
}

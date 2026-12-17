//! M7 C7.3a, design note 6 section 9: what particles cost, printed as one JSON receipt; run pinned both ways
//! (`scripts/pinned-receipt.ps1`, F-39), the worse compared.
//!
//! - `step`: one step of each type and variant at its greatest count, filled by the greatest birth rate.
//! - `cold`: `fx.particles.get` at frame 240 of a block nobody has asked before, from its first step.
//! - `frame`: the whole `render.frame.run` at 1920 x 1080 (the list, the simulation, the pixels and the PNG file) over an
//!   empty scene, with 3,000 rain drops, with 50 fog sprites, and with a drawing broken into 400 pieces: first when nothing
//!   is kept, then again at the same frame. `addsMs` is the median above the empty scene's.
//!
//! Run: `cargo run --release -p tt-executor --example c73_budgets > c73-budgets.json`.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs,
    reason = "measurement tool"
)]

use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
use tt_fx::engine::{Block, Simulation, Values};
use tt_fx::types::{Kind, TYPES, cap, variants};
use tt_model::entities::effect::ParticleType;

const SAMPLES: usize = 15;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

/// The median and the 95th percentile of some times.
fn of(mut ms: Vec<f64>) -> (f64, f64) {
    ms.sort_by(f64::total_cmp);
    (ms[ms.len() / 2], ms[(ms.len() * 95).div_ceil(100) - 1])
}

fn timed(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

fn row(case: &str, count: usize, ms: Vec<f64>) -> Value {
    let samples = ms.len();
    let (p50, p95) = of(ms);
    eprintln!("{case}: {count} particles, {p50:.2} ms, {p95:.2} ms");
    json!({ "case": case, "particles": count, "samples": samples, "p50Ms": p50, "p95Ms": p95 })
}

/// A step of one kind when its block is full.
fn step(kind: Kind) -> Value {
    let (d, most) = (kind.defaults(), cap(kind.ty()));
    // A grid of pieces, as many as a drawing gives.
    let pieces: Vec<[f64; 3]> =
        (0..400).map(|i| [f64::from(i % 20) * 30.0 - 300.0, f64::from(i / 20) * 30.0, 0.0]).collect();
    let shatter = kind.ty() == ParticleType::Shatter;
    let values = Values { intensity: f64::from(most.min(999)), ..d.values };
    let block = Block {
        kind,
        seed: 1234,
        index: 0,
        start: 1,
        max_particles: most,
        lifetime: d.lifetime,
        fade: d.fade,
        area: d.area,
        floor: d.floor,
        variants: 3,
        pieces: if shatter { Arc::from(pieces) } else { Arc::from([]) },
        values: Arc::from([values]),
        values_from: 1,
    };
    let mut full = Simulation::new(Arc::new(block));
    // The fullest of its first 60 frames.
    let mut best = full.clone();
    for f in 1..=60 {
        full.run_to(f, &mut || false).unwrap();
        if full.count() > best.count() {
            best = full.clone();
        }
    }
    let ms = (0..200)
        .map(|_| {
            let mut one = best.clone();
            timed(|| one.step())
        })
        .collect();
    let name = kind.variant().map_or_else(|| format!("{:?}", kind.ty()), |v| format!("{:?}, {v}", kind.ty()));
    row(&format!("step: {name}"), best.count(), ms)
}

fn steps() -> Vec<Value> {
    let kinds = TYPES.iter().flat_map(|ty| match variants(*ty) {
        [] => vec![Kind::new(*ty, None).unwrap()],
        names => names.iter().map(|v| Kind::new(*ty, Some(v)).unwrap()).collect(),
    });
    kinds.map(step).collect()
}

/// A new project with one effect over 240 frames; answers the effect and its block.
fn block(h: &ExecutorHandle, effect: &str, ty: &str, fixed: Value, values: Value) -> (String, String) {
    ok(h, "project.create", json!({ "name": "Budgets", "onUnsaved": "discard" }));
    let blocks = json!([{ "type": ty, "seed": 5, "static": { "duration": 240 } }]);
    let made = ok(h, "fx.create", json!({ "type": effect, "startFrame": 1, "blocks": blocks }));
    let id = made["effectIds"][0].as_str().unwrap().to_owned();
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].as_str().unwrap().to_owned();
    ok(h, "fx.block.set", json!({ "blockId": b, "values": fixed }));
    if values.as_object().is_some_and(|v| !v.is_empty()) {
        ok(h, "fx.params.set", json!({ "effectId": id, "frame": 1, "values": values }));
    }
    (id, b)
}

/// A filled square with two lines over it, the sprite of the block.
fn pane(h: &ExecutorHandle, effect: &str) {
    let swatches = json!([{ "value": { "rgba": "#C04020FF" } }, { "value": { "rgba": "#102010FF" } }]);
    let p = ok(h, "colour.palette.create", json!({ "styles": ["S"], "swatches": swatches }));
    let made = ok(h, "element.create", json!({ "type": "drawing", "name": "Pane" }));
    let id = made["elementIds"][0].clone();
    ok(h, "element.drawing.create", json!({ "elementId": id, "name": "1", "exposeFrom": 1, "exposeTo": 240 }));
    let corners = json!({ "elementId": id, "frame": 1, "from": { "x": -300, "y": -300 }, "to": { "x": 300, "y": 300 },
                          "layer": "new" });
    let z = ok(h, "draw.rectangle.add", corners)["zoneIds"].clone();
    ok(h, "colour.paint.apply", json!({ "objectIds": z, "colourId": p["colourIds"][0] }));
    for y in [-300, 300] {
        let points = json!([{ "x": -300, "y": y }, { "x": 300, "y": -y }]);
        let line = json!({ "elementId": id, "frame": 1, "kind": "pencil", "layer": "new", "thickness": 40,
                           "colourId": p["colourIds"][1], "points": points });
        ok(h, "draw.stroke.add", line);
    }
    ok(h, "fx.paramElement.add", json!({ "effectId": effect, "slot": "sprites", "elementIds": [id] }));
}

fn seed(h: &ExecutorHandle, block: &str, seed: usize) {
    ok(h, "fx.block.seed.set", json!({ "blockId": block, "seed": seed }));
}

fn count(h: &ExecutorHandle, id: &str, frame: i64) -> usize {
    let p = json!({ "effectId": id, "frame": frame, "limit": 1 });
    ok(h, "fx.particles.get", p)["count"].as_u64().unwrap() as usize
}

fn main() {
    let mut rows = steps();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();

    let many = json!({ "intensity": 999 });
    for (ty, most) in [("rain", 3000), ("snow", 3000), ("fog", 50)] {
        let (id, b) = block(&h, "natureParticles", ty, json!({ "maxParticles": most }), many.clone());
        let ms = (0..SAMPLES)
            .map(|i| {
                seed(&h, &b, 10 + i);
                timed(|| assert!(count(&h, &id, 240) > 0))
            })
            .collect();
        rows.push(row(&format!("cold: {ty}, frame 240"), count(&h, &id, 240), ms));
    }

    let path = std::env::temp_dir().join(format!("tt-c73-budgets-{}.png", std::process::id()));
    let picture = |frame: i64| {
        let p = json!({ "frame": frame, "width": 1920, "height": 1080, "background": "#FFFFFFFF", "output": "file",
                        "path": path.to_string_lossy(), "onConflict": "overwrite" });
        timed(|| drop(ok(&h, "render.frame.run", p)))
    };
    ok(&h, "project.create", json!({ "name": "Budgets", "onUnsaved": "discard" }));
    picture(1);
    let plain = of((0..SAMPLES).map(|_| picture(1)).collect()).0;
    for (name, effect, ty, fixed, values, frame) in [
        ("3,000 rain drops", "natureParticles", "rain", json!({ "maxParticles": 3000 }), many.clone(), 60),
        ("50 fog sprites", "natureParticles", "fog", json!({ "maxParticles": 50 }), many, 60),
        ("a drawing in 400 pieces", "actionParticles", "shatter", json!({ "maxParticles": 400 }), json!({}), 4),
    ] {
        let (id, b) = block(&h, effect, ty, fixed, values);
        if ty == "shatter" {
            pane(&h, &id);
        }
        picture(frame);
        let first = (0..SAMPLES)
            .map(|i| {
                seed(&h, &b, 10 + i);
                picture(frame)
            })
            .collect();
        let again = (0..SAMPLES).map(|_| picture(frame)).collect();
        for (how, ms) in [("nothing kept", first), ("again", again)] {
            let mut r = row(&format!("frame: {name}, {how}"), count(&h, &id, frame), ms);
            r["addsMs"] = json!(r["p50Ms"].as_f64().unwrap() - plain);
            rows.push(r);
        }
    }
    std::fs::remove_file(&path).unwrap();
    let cores = std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned());
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({ "kind": "toontown.c73.budgets", "cores": cores, "plainMs": plain, "rows": rows })
        )
        .unwrap()
    );
}

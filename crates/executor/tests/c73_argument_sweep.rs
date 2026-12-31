//! M7 C7.3a argument sweep (rulings E-21, E-29, E-33, E-38; plan §8, ruling G-8): every command of the particles and of
//! the effect preview, called with the boundary arguments of `c72/sweep.rs`; each job it starts ends with a result or a
//! structured error. A second test gives every parameter of every particle type its own boundary values, and steps and
//! draws the block after each call that is accepted. Builder-owned; in `check properties` (G-8).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    missing_docs,
    dead_code,
    reason = "test"
)]

mod common;

#[path = "c72/support.rs"]
mod support;

#[path = "c72/sweep.rs"]
mod sweep;

use std::sync::OnceLock;
use std::time::Duration;

use common::*;
use serde_json::{Value, json};
use sweep::{parameter_values, sweep};
use tt_executor::{Envelope, ExecutorHandle, Status};

/// The sample's falling snow.
const LIKELY: &str = "scene:\"Intro\"/element:\"Snow\"";
const BLUR: &str = "scene:\"Intro\"/element:\"Soft\"";
const MISSING: &str = "scene:#99";

/// Every command of the particles and of the effect preview.
fn commands() -> Vec<&'static str> {
    let registry = tt_executor::registry().unwrap();
    let mine = ["fx.block.", "fx.particles.", "fx.spriteSet.", "fx.preview.", "fx.simulation."];
    let ids: Vec<&str> =
        registry.entries().map(|e| e.spec.id).filter(|id| mine.iter().any(|p| id.starts_with(p))).collect();
    assert_eq!(ids.len(), 23, "{ids:?}");
    for id in &ids {
        let e = registry.get(id).unwrap();
        assert!(!matches!(e.status(), tt_registry::Status::NotImplemented { .. }), "{id} is implemented");
    }
    ids
}

/// The Snow effect with up to 200 particles and a second block; the ids of the sample are the same each time.
fn snowing() -> ExecutorHandle {
    let h = fixture();
    let first = block(&h);
    ok(&h, "fx.block.set", json!({ "blockId": first, "values": { "maxParticles": 200 } }));
    ok(&h, "fx.block.add", json!({ "effectId": LIKELY, "frame": 12 }));
    h
}

fn block(h: &ExecutorHandle) -> String {
    ok(h, "fx.block.get", json!({ "effectId": LIKELY, "frame": 1 }))["id"].as_str().unwrap().to_owned()
}

fn first_block() -> String {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| block(&fixture())).clone()
}

fn references() -> Vec<String> {
    let mut out: Vec<String> =
        [MISSING, "scene:#1/element:#99", LIKELY, BLUR, "builtin.snow.normal"].map(str::to_owned).into();
    out.extend(["builtin.sprites.snow.flakes", "snow", "scene:#1", "job-1"].map(str::to_owned));
    out.push(first_block());
    out
}

fn given(name: &str) -> Option<Vec<Value>> {
    Some(match name {
        "blockId" => vec![json!(first_block())],
        "spriteSetId" => vec![json!("builtin.sprites.snow.flakes")],
        "type" => vec![json!("snow"), json!("shatter")],
        "values" => vec![json!({ "maxParticles": 100 })],
        _ => return None,
    })
}

/// The job a call started ends: at once when it is short, else when it is stopped.
fn ends(h: &ExecutorHandle, env: &Envelope) {
    let Some(job) = env.result.as_ref().and_then(|r| r.get("jobId")).and_then(Value::as_str) else { return };
    if h.jobs().list(Some(job), None).is_empty() {
        return;
    }
    let (_, running) = h.jobs().wait(job, Duration::from_millis(50)).unwrap();
    if running {
        h.jobs().cancel(job).unwrap();
    }
    let (r, running) = h.jobs().wait(job, Duration::from_secs(60)).unwrap();
    assert!(!running, "stopped, it does not end: {r:?}");
    if let Some(e) = &r.error {
        assert!(!e.code.is_empty() && e.code != "internal", "{r:?}");
    }
}

#[test]
fn every_c73a_command_answers_every_boundary_call_and_the_engine_stays_alive() {
    let locked = snowing();
    let doc = locked.snapshot().unwrap().unwrap();
    let scene = doc.scenes().find(|s| s.name() == "Intro").unwrap().id().clone();
    let of_scene = doc.elements().filter(|e| doc.scene_of(e.id()) == Some(&scene));
    let all: Vec<String> = of_scene.map(|e| e.id().as_str().to_owned()).collect();
    ok(&locked, "element.lock.set", json!({ "elementIds": all, "locked": true }));
    sweep(&commands(), &[("snowing", snowing()), ("locked", locked)], &ends);
}

/// Every particle type with the effect that has it.
fn types() -> Vec<(&'static str, String)> {
    let h = fixture();
    let mut out = Vec::new();
    for ty in ["natureParticles", "actionParticles"] {
        let of = ok(&h, "fx.types.get", json!({ "effectType": ty }))["particleTypes"].clone();
        out.extend(of.as_array().unwrap().iter().map(|t| (ty, t["type"].as_str().unwrap().to_owned())));
    }
    assert_eq!(out.len(), 12, "{out:?}");
    out
}

#[test]
fn every_c73a_parameter_answers_every_boundary_value_and_the_frame_still_draws() {
    // A fixture and a thread for each type.
    let counted: Vec<(usize, usize)> = std::thread::scope(|s| {
        let all: Vec<_> = types().into_iter().map(|(effect, ty)| s.spawn(move || parameters(effect, &ty))).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let (total, accepted) = counted.iter().fold((0, 0), |a, c| (a.0 + c.0, a.1 + c.1));
    println!("{total} calls, {accepted} accepted and drawn");
}

/// Every parameter of one particle type; the calls made, and those that were accepted.
fn parameters(effect: &str, ty: &str) -> (usize, usize) {
    let h = fixture();
    let (mut total, mut accepted) = (0, 0);
    let check = |id: &str, params: &Value| -> bool {
        let env = run(&h, id, params.clone());
        if let Some(e) = &env.error {
            assert!(!e.code.is_empty() && e.code != "internal", "{id} {params}: {e:?}");
        }
        env.status == Status::Ok
    };
    let blocks = json!([{ "type": ty, "seed": 3 }]);
    let id = support::effect(
        &h,
        effect,
        json!({ "name": format!("S {ty}"), "startFrame": 1, "duration": 24, "blocks": blocks }),
    );
    let b = ok(&h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].clone();
    let described = ok(&h, "fx.types.get", json!({ "effectType": effect, "particleType": ty }));
    let schema = described["particleTypes"][0]["paramsSchema"]["properties"].clone();
    assert!(schema.as_object().unwrap().len() > 10, "{described}");
    for (name, p) in schema.as_object().unwrap() {
        let mut reached = 0;
        for v in parameter_values(p) {
            let one = json!({ name: v });
            for (command, params) in [
                ("fx.block.set", json!({ "blockId": b, "values": one })),
                ("fx.block.set", json!({ "blockId": b, "values": one, "clamp": true })),
                ("fx.params.set", json!({ "effectId": id, "frame": 2, "values": one })),
                ("fx.keyframe.add", json!({ "effectId": id, "frame": 5, "values": one })),
                ("fx.create", json!({ "type": effect, "blocks": [{ "type": ty, "static": one }] })),
                ("fx.create", json!({ "type": effect, "blocks": [{ "type": ty, "dynamic": one }] })),
            ] {
                total += 1;
                let before = support::steps(&h);
                if !check(command, &params) {
                    continue;
                }
                (accepted, reached) = (accepted + 1, reached + 1);
                if command != "fx.create" {
                    // A block whose bar the value shortened may not show the frame: a refusal, never `internal`.
                    check("fx.particles.get", &json!({ "effectId": id, "frame": 5, "limit": 3000 }));
                }
                let shot = json!({ "sceneId": support::INTRO, "frame": 5, "width": 32, "height": 18 });
                assert!(check("render.frame.run", &shot), "{command} {params}: the frame is not drawn");
                if support::steps(&h) > before {
                    ok(&h, "edit.undo", json!({}));
                }
            }
        }
        assert!(reached > 0, "no value of {ty} {name} was accepted");
    }
    assert_eq!(h.caught_panics().unwrap(), 0);
    (total, accepted)
}

//! M7 C7.2a argument sweep (rulings E-21, E-29, E-33, E-38; plan §8, ruling G-8): every implemented `fx.*` command,
//! called with boundary arguments generated from its own parameter schema by `c71_argument_sweep.rs`'s generator
//! (copied, with effect references): each member's minimum, maximum and the values just outside them; zero, negative and
//! the largest integers; one valid value for a patterned string; empty arrays; objects with every member set; missing
//! optional members; ids that do not exist; an absolute file path in a folder of the test's own. The fixtures are the
//! sample fixture with a preset of the user's, and the same with every element locked. Each call answers with a result
//! or a structured error other than `internal`, and a read after it answers.
//!
//! A schema cannot say what an effect's parameter takes, so a second test gives every parameter of every effect type
//! its own boundary values, plain and as an animation, and draws the frame after each call that is accepted.
//! Builder-owned; in `check properties` (G-8).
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

use common::*;
use serde_json::{Value, json};
use std::sync::OnceLock;
use sweep::{parameter_values, sweep};
use tt_executor::{ExecutorHandle, Status};

/// A blur: the likeliest reference a handler accepts.
const BOB: &str = "scene:\"Intro\"/element:\"Soft\"";
const LIKELY: &str = BOB;
const CLIP: &str = "scene:\"Intro\"/element:\"Clip\"";
const DRAWING: &str = "scene:\"Intro\"/element:\"Bob\"";
const MISSING: &str = "scene:#99";

/// Every implemented command of 06 §8.
const COMMANDS: &[&str] = &[
    "fx.allEffects.changed",
    "fx.allEffects.get",
    "fx.allEffects.set",
    "fx.changed",
    "fx.create",
    "fx.curve.get",
    "fx.dropShadow.transform.set",
    "fx.get",
    "fx.hitTest.run",
    "fx.keyframe.add",
    "fx.keyframe.list",
    "fx.keyframe.remove",
    "fx.list",
    "fx.paramElement.add",
    "fx.paramElement.list",
    "fx.paramElement.remove",
    "fx.paramRows.get",
    "fx.paramRows.set",
    "fx.params.get",
    "fx.params.set",
    "fx.preset.apply",
    "fx.preset.changed",
    "fx.preset.create",
    "fx.preset.delete",
    "fx.preset.export",
    "fx.preset.get",
    "fx.preset.import",
    "fx.preset.list",
    "fx.preset.rename",
    "fx.renderList.get",
    "fx.renderer.capabilities.get",
    "fx.renderer.options.changed",
    "fx.renderer.options.get",
    "fx.renderer.options.set",
    "fx.shake.displacement.get",
    "fx.timing.set",
    "fx.types.get",
    "fx.types.list",
];

fn commands() -> Vec<&'static str> {
    let registry = tt_executor::registry().unwrap();
    for id in COMMANDS {
        let e = registry.get(id).unwrap_or_else(|| panic!("{id} is registered"));
        assert!(!matches!(e.status(), tt_registry::Status::NotImplemented { .. }), "{id} is implemented");
    }
    // A command implemented later joins the sweep; those of the particles and of the effect preview are swept by
    // `c73_argument_sweep`.
    let implemented = registry.entries().filter(|e| !matches!(e.status(), tt_registry::Status::NotImplemented { .. }));
    for e in implemented.filter(|e| e.spec.id.starts_with("fx.")) {
        let c73 = ["fx.block.", "fx.particles.", "fx.spriteSet.", "fx.preview.", "fx.simulation."];
        let swept = COMMANDS.contains(&e.spec.id) || c73.iter().any(|p| e.spec.id.starts_with(p));
        assert!(swept, "{} is not swept", e.spec.id);
    }
    COMMANDS.to_vec()
}

/// An absolute path in a folder of this binary's own: a preset file once an export call has written it.
fn sweep_file() -> String {
    static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
    let d = DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("tt-c72-sweep-{}", tt_persist::fsx::random_token(6)));
        std::fs::create_dir_all(&d).unwrap();
        d
    });
    d.join("sweep.json").to_string_lossy().into_owned()
}

/// The fixture with a preset of the user's, `user.0`, a blur's.
fn with_preset() -> ExecutorHandle {
    let h = fixture();
    ok(&h, "fx.preset.create", json!({ "name": "Haze", "effectId": BOB }));
    h
}

/// The same with every element of the scene locked.
fn locked() -> ExecutorHandle {
    let h = with_preset();
    let doc = h.snapshot().unwrap().unwrap();
    let scene = doc.scenes().find(|s| s.name() == "Intro").unwrap().id().clone();
    let all: Vec<String> =
        doc.elements().filter(|e| doc.scene_of(e.id()) == Some(&scene)).map(|e| e.id().as_str().to_owned()).collect();
    ok(&h, "element.lock.set", json!({ "elementIds": all, "locked": true }));
    h
}

/// The strings every string member is given.
fn references() -> Vec<String> {
    let mut out: Vec<String> =
        [MISSING, "scene:#1/element:#99", BOB, CLIP, DRAWING, "user.0", "scene:#1"].map(str::to_owned).into();
    out.push(sweep_file());
    out
}

/// The valid values of a member by its name.
fn given(name: &str) -> Option<Vec<Value>> {
    Some(match name {
        "presetId" => vec![json!("user.0")],
        "presetIds" => vec![json!(["user.0"])],
        "viewId" => vec![json!("cameraView")],
        "path" => vec![json!(sweep_file())],
        "values" => vec![json!({ "radius": 5 })],
        _ => return None,
    })
}

#[test]
fn every_c72a_command_answers_every_boundary_call_and_the_engine_stays_alive() {
    let fixtures: Vec<(&str, ExecutorHandle)> = vec![("fixture", with_preset()), ("locked", locked())];
    // The file the import calls read, written before the sweep (an export call may later replace it).
    ok(&fixtures[0].1, "fx.preset.export", json!({ "presetIds": ["user.0"], "path": sweep_file(), "overwrite": true }));
    sweep(&commands(), &fixtures, &|_, _| {});
}

#[test]
fn every_c72a_parameter_answers_every_boundary_value_and_the_frame_still_draws() {
    let h = with_preset();
    let (mut total, mut accepted) = (0, 0);
    let check = |id: &str, params: &Value| -> bool {
        let env = run(&h, id, params.clone());
        if let Some(e) = &env.error {
            assert!(!e.code.is_empty() && e.code != "internal", "{id} {params}: {e:?}");
        }
        env.status == Status::Ok
    };
    for ty in ["colourTransform", "clipping", "dropShadow", "blur", "shake"] {
        let id = support::effect(
            &h,
            ty,
            json!({ "name": format!("S {ty}"), "childIds": [DRAWING], "startFrame": 1, "duration": 48 }),
        );
        let schema = ok(&h, "fx.types.get", json!({ "effectType": ty }))["paramsSchema"]["properties"].clone();
        for (name, p) in schema.as_object().unwrap() {
            let mut reached = 0;
            for v in parameter_values(p) {
                let one = json!({ name: v });
                for (command, params) in [
                    ("fx.params.set", json!({ "effectId": id, "frame": 2, "values": one })),
                    ("fx.params.set", json!({ "effectId": id, "frame": 2, "values": one, "clamp": true })),
                    ("fx.keyframe.add", json!({ "effectId": id, "frame": 5, "values": one })),
                    ("fx.create", json!({ "type": ty, "childIds": [DRAWING], "params": one })),
                    (
                        "fx.preset.create",
                        json!({ "name": "S", "onConflict": "replace", "body": { "effectType": ty, "static": one } }),
                    ),
                    (
                        "fx.preset.create",
                        json!({ "name": "S", "onConflict": "replace", "body": { "effectType": ty, "dynamic": one } }),
                    ),
                ] {
                    total += 1;
                    let before = support::steps(&h);
                    if !check(command, &params) {
                        continue;
                    }
                    (accepted, reached) = (accepted + 1, reached + 1);
                    if command == "fx.preset.create" {
                        continue;
                    }
                    for f in [2, 5] {
                        assert!(check("fx.params.get", &json!({ "effectId": id, "frame": f })), "{ty} {name} {one}");
                        assert!(
                            check("fx.renderList.get", &json!({ "sceneId": support::INTRO, "frame": f })),
                            "{ty} {name} {one}"
                        );
                    }
                    let shot = json!({ "sceneId": support::INTRO, "frame": 5, "width": 32, "height": 18 });
                    assert!(check("render.frame.run", &shot), "{command} {params}: the frame is not drawn");
                    // A value the effect has already makes no step.
                    if support::steps(&h) > before {
                        ok(&h, "edit.undo", json!({}));
                    }
                }
            }
            assert!(reached > 0, "no value of {ty} {name} was accepted");
        }
        ok(&h, "element.delete", json!({ "elementIds": [id] }));
    }
    assert_eq!(h.caught_panics().unwrap(), 0);
    println!("{total} calls, {accepted} accepted and drawn");
}

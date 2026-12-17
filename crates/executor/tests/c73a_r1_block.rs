#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

#[path = "c13_support/mod.rs"]
mod c13_support;
mod common;
#[path = "c72/support.rs"]
#[allow(dead_code, clippy::panic, reason = "shared helpers")]
mod support;

use common::*;
use serde_json::{Value, json};
use support::*;
use tt_executor::ExecutorHandle;

fn made(h: &ExecutorHandle) -> String {
    effect(
        h,
        "natureParticles",
        json!({"startFrame": 7, "blocks": [{"type": "rain", "seed": 73, "static": {"duration": 80}}]}),
    )
}

fn blocks(h: &ExecutorHandle, id: &str) -> Vec<Value> {
    fx(h, id)["blocks"].as_array().unwrap().clone()
}

fn snapshot(h: &ExecutorHandle, id: &str, frame: i64) -> Value {
    ok(h, "fx.particles.get", json!({"effectId": id, "frame": frame}))["particles"].clone()
}

#[test]
fn a01_creation_routes_and_categories() {
    let h = fixture();
    for (kind, default, wrong) in [("natureParticles", "rain", "fire"), ("actionParticles", "shatter", "snow")] {
        for command in ["fx.create", "element.create"] {
            if command == "element.create" {
                let kind = if kind == "natureParticles" { "particleNature" } else { "particleImpact" };
                let r = ok(&h, command, json!({"type":kind,"sceneId":INTRO}));
                let id = r["elementIds"][0].as_str().unwrap();
                let b = blocks(&h, id);
                let all = fx(&h, id);
                assert_eq!(b.len(), 1);
                assert_eq!(b[0]["type"], default);
                assert_eq!(b[0]["static"]["firstFrame"], all["startFrame"]);
                assert_eq!(b[0]["static"]["duration"], all["duration"]);
                continue;
            }
            let creation_type = if command == "fx.create" {
                kind
            } else if kind == "natureParticles" {
                "particleNature"
            } else {
                "particleImpact"
            };
            let r = ok(&h, command, json!({"type": creation_type, "sceneId": INTRO, "startFrame": 7, "duration": 19}));
            let id = r[if command == "fx.create" { "effectIds" } else { "elementIds" }][0].as_str().unwrap();
            let b = blocks(&h, id);
            assert_eq!(b.len(), 1);
            assert_eq!(b[0]["type"], default);
            assert_eq!(b[0]["static"]["firstFrame"], 7);
            assert_eq!(b[0]["static"]["duration"], 19);
            assert_eq!(
                err(&h, command, json!({"type": creation_type, "sceneId": INTRO, "blocks": [{"type": wrong}]})).code,
                "fx.particleTypeInvalid"
            );
            let r = ok(
                &h,
                command,
                json!({"type": creation_type, "sceneId": INTRO, "startFrame": 7, "blocks": [{"static": {"duration": 2}}, {"static": {"duration": 3}}]}),
            );
            let id = r[if command == "fx.create" { "effectIds" } else { "elementIds" }][0].as_str().unwrap();
            assert_eq!(blocks(&h, id)[1]["static"]["firstFrame"], 9);
        }
    }
}

#[test]
fn a02_split_boundaries_and_retained_curve() {
    for cut in [8, 39, 86, 87] {
        let h = fixture();
        let id = made(&h);
        set(&h, &id, 7, json!({"intensity": 1}));
        ok(&h, "fx.keyframe.add", json!({"effectId": id, "frame": 7}));
        set(&h, &id, 80, json!({"intensity": 9}));
        let before: Vec<_> = (7..cut.min(87)).map(|f| snapshot(&h, &id, f)).collect();
        let seed = blocks(&h, &id)[0]["seed"].clone();
        one_step(&h, &|h| fx(h, &id), || ok(&h, "fx.block.add", json!({"effectId": id, "frame": cut})));
        for (f, want) in (7..cut.min(87)).zip(before) {
            assert_eq!(snapshot(&h, &id, f), want, "cut {cut}, retained frame {f}");
        }
        let b = blocks(&h, &id);
        assert_ne!(b[1]["seed"], seed);
        assert_eq!(b[1]["static"]["duration"], if cut == 87 { 24 } else { 87 - cut });
        assert!(b[1]["dynamic"].as_object().unwrap().values().all(|v| v.get("keyframes").is_none()));
        for (frame, code) in [
            (6, "fx.frameOutsideSpan"),
            (cut, "fx.blockStartExists"),
            (if cut == 87 { 112 } else { 88 }, "fx.frameOutsideSpan"),
        ] {
            assert_eq!(err(&h, "fx.block.add", json!({"effectId": id, "frame": frame})).code, code);
        }
    }
}

#[test]
fn a03_remove_four_and_picture_warnings() {
    for gone in [0, 1, 3] {
        let h = fixture();
        let id = made(&h);
        for frame in [27, 47, 67] {
            ok(&h, "fx.block.add", json!({"effectId": id, "frame": frame}));
        }
        let before = blocks(&h, &id);
        let shots: Vec<_> = [20, 40, 60, 80].map(|f| snapshot(&h, &id, f)).into();
        let env = run(&h, "fx.block.remove", json!({"blockId": before[gone]["id"]}));
        assert!(env.is_ok(), "{env:?}");
        let after = blocks(&h, &id);
        assert_eq!(after.len(), 3);
        assert_eq!(after[0]["static"]["firstFrame"], 7);
        assert_eq!(after.iter().map(|b| b["static"]["duration"].as_i64().unwrap()).sum::<i64>(), 80);
        for i in 0..4 {
            if i == gone {
                continue;
            }
            let changed = snapshot(&h, &id, [20, 40, 60, 80][i]) != shots[i];
            let name = before[i]["id"].as_str().unwrap();
            let warned = env.warnings.iter().any(|w| {
                w.code == "fx.blockPictureChanged" && format!("{} {:?}", w.message, w.object_ids).contains(name)
            });
            assert_eq!(warned, changed, "removed {gone}, surviving {i}");
        }
        for _ in 0..2 {
            let b = blocks(&h, &id);
            ok(&h, "fx.block.remove", json!({"blockId": b[0]["id"]}));
        }
        assert_eq!(err(&h, "fx.block.remove", json!({"effectId": id, "frame": 7})).code, "fx.lastBlock");
    }
}

#[test]
fn a04_duration_shifts_keys_and_preroll() {
    let h = fixture();
    let id = made(&h);
    ok(&h, "fx.block.add", json!({"effectId": id, "frame": 47}));
    let b = blocks(&h, &id);
    ok(&h, "fx.block.set", json!({"blockId": b[1]["id"], "values": {"simulationStart": 40}}));
    ok(&h, "fx.keyframe.add", json!({"effectId": id, "frame": 60}));
    for duration in [50, 10, 1] {
        ok(&h, "fx.block.set", json!({"blockId": b[0]["id"], "values": {"duration": duration}}));
        let now = blocks(&h, &id);
        assert_eq!(now[1]["static"]["firstFrame"], 7 + duration);
        assert_eq!(now[1]["static"]["simulationStart"], duration);
        assert_eq!(now[1]["dynamic"]["intensity"]["keyframes"][0]["frame"], 20 + duration);
    }
    assert_eq!(
        err(&h, "fx.block.set", json!({"blockId": b[0]["id"], "values": {"duration": 0}})).code,
        "fx.valueBelowMinimum"
    );
    ok(&h, "fx.block.set", json!({"blockId": b[0]["id"], "values": {"simulationStart": -992}}));
    assert_eq!(
        err(&h, "fx.block.set", json!({"blockId": b[0]["id"], "values": {"simulationStart": -993}})).code,
        "fx.valueBelowMinimum"
    );
}

#[test]
fn a05_written_numeric_ranges_and_types() {
    let h = fixture();
    let id = made(&h);
    let bid = blocks(&h, &id)[0]["id"].clone();
    for (name, min, max) in [
        ("areaWidth", 0.0, 1999.0),
        ("areaHeight", 0.0, 1999.0),
        ("areaDepth", 0.0, 1999.0),
        ("floorLevel", 0.0, 1999.0),
        ("lifetimeFrames", -1.0, 512.0),
        ("intensity", 0.0, 999.0),
        ("scale", 0.0, 199.0),
        ("bounciness", 0.0, 99.0),
        ("speedMin", 0.0, 199.0),
        ("speedMax", 0.0, 199.0),
        ("directionEW", -1000.0, 1000.0),
        ("directionNS", -1000.0, 1000.0),
        ("directionFB", -1000.0, 1000.0),
    ] {
        let dynamic =
            ["intensity", "scale", "bounciness", "speedMin", "speedMax", "directionEW", "directionNS", "directionFB"]
                .contains(&name);
        let command = if dynamic { "fx.params.set" } else { "fx.block.set" };
        let args = |v: Value, clamp: bool| {
            if dynamic {
                json!({"effectId": id,"frame":7,"values":{name:v},"clamp":clamp})
            } else {
                json!({"blockId":bid,"values":{name:v},"clamp":clamp})
            }
        };
        for (bound, outside, code) in
            [(min, min - 1.0, "fx.valueBelowMinimum"), (max, max + 1.0, "fx.valueAboveMaximum")]
        {
            ok(&h, command, args(json!(bound), false));
            assert_eq!(err(&h, command, args(json!(outside), false)).code, code, "{name}");
            assert_eq!(ok(&h, command, args(json!(outside), true))["clamped"], json!([name]));
        }
        assert_eq!(err(&h, command, args(json!("12"), false)).code, "arg.invalid");
    }
    for (ty, cap) in [("rain", 3000), ("fog", 50), ("cloud", 50)] {
        ok(&h, "fx.block.type.set", json!({"blockId":bid,"type":ty}));
        for value in [cap, cap + 1] {
            ok(&h, "fx.block.set", json!({"blockId":bid,"values":{"maxParticles":value}}));
            assert_eq!(blocks(&h, &id)[0]["static"]["maxParticles"], cap);
        }
    }
    assert_eq!(err(&h, "fx.block.set", json!({"blockId":bid,"values":{"maxParticles":3.5}})).code, "arg.invalid");
}

#[test]
fn a06_type_change_restores_defaults_and_undo() {
    let h = fixture();
    let id = made(&h);
    let bid = blocks(&h, &id)[0]["id"].clone();
    set(&h, &id, 7, json!({"intensity":73,"scale":31}));
    ok(&h, "fx.block.set", json!({"blockId":bid,"values":{"areaWidth":12,"background":"darkSkyGradient"}}));
    let before = fx(&h, &id);
    ok(&h, "fx.block.type.set", json!({"blockId":bid,"type":"cloud"}));
    let fresh =
        effect(&h, "natureParticles", json!({"startFrame":7,"blocks":[{"type":"cloud","static":{"duration":80}}]}));
    let (now, other) = (blocks(&h, &id)[0].clone(), blocks(&h, &fresh)[0].clone());
    for key in ["static", "dynamic", "variant", "spriteSetId"] {
        assert_eq!(now[key], other[key], "{key}");
    }
    ok(&h, "edit.undo", json!({})); // undo fresh creation
    ok(&h, "edit.undo", json!({}));
    assert_eq!(fx(&h, &id), before);
}

#[test]
fn a07_keys_static_confirmation_and_neighbour() {
    let h = fixture();
    let id = made(&h);
    ok(&h, "fx.block.add", json!({"effectId":id,"frame":47}));
    set(&h, &id, 8, json!({"scale":50}));
    assert!(keyframes(&h, &id).is_empty());
    ok(&h, "fx.keyframe.add", json!({"effectId":id,"frame":8}));
    assert_eq!(set(&h, &id, 20, json!({"scale":150}))["keyframeCreated"], true);
    assert_eq!(values(&h, &id, 14)["scale"], 100.0);
    assert!(blocks(&h, &id)[1]["dynamic"].as_object().unwrap().values().all(|v| v.get("keyframes").is_none()));
    let args = json!({"effectId":id,"frame":20,"keyMode":"static","values":{"scale":73}});
    asks(&h, "fx.params.set", args.clone());
    let mut confirmed = args;
    confirmed["confirm"] = json!(true);
    ok(&h, "fx.params.set", confirmed);
    assert!(keyframes(&h, &id).is_empty());
    assert_eq!(values(&h, &id, 7)["scale"], 73.0);
    assert_eq!(err(&h, "fx.keyframe.add", json!({"effectId":id,"frame":87})).code, "fx.frameOutsideSpan");
}

#[test]
fn a08_noop_and_refusal_are_silent() {
    let h = fixture();
    let id = made(&h);
    let b = blocks(&h, &id)[0].clone();
    for (command, args) in [
        ("fx.block.seed.set", json!({"blockId":b["id"],"seed":b["seed"]})),
        ("fx.block.set", json!({"blockId":b["id"],"values":{"duration":80}})),
        ("fx.block.remove", json!({"blockId":b["id"]})),
    ] {
        let n = steps(&h);
        let rx = h.subscribe();
        run(&h, command, args);
        assert_eq!(steps(&h), n, "{command}");
        assert!(rx.try_iter().all(|e| e.name != "fx.changed"), "{command}");
    }
}

#[test]
fn a09_duplicate_keeps_seed_and_is_independent() {
    let h = fixture();
    let id = made(&h);
    let before = snapshot(&h, &id, 60);
    let r = ok(&h, "element.duplicate", json!({"elementIds":[id]}));
    let copy = r["elementIds"][0].as_str().unwrap();
    assert_eq!(blocks(&h, copy)[0]["seed"], 73);
    assert_eq!(snapshot(&h, copy, 60), before);
    let bid = blocks(&h, copy)[0]["id"].clone();
    ok(&h, "fx.block.seed.set", json!({"blockId":bid,"seed":74}));
    assert_ne!(snapshot(&h, copy, 60), before);
    assert_eq!(snapshot(&h, &id, 60), before);
}

#[test]
fn a09_whole_element_clipboard_keeps_seed() {
    let h = fixture();
    let id = made(&h);
    let want = snapshot(&h, &id, 60);
    ok(&h, "cell.clipboard.set", json!({"elementIds":[id],"wholeElements":true}));
    let r = ok(&h, "cell.clipboard.apply", json!({"elementId":id,"frame":7}));
    let copy = r["elementIds"][0].as_str().unwrap();
    assert_eq!(blocks(&h, copy)[0]["seed"], 73);
    assert_eq!(snapshot(&h, copy, 60), want);
    set(&h, copy, 7, json!({"scale":31}));
    assert_eq!(snapshot(&h, &id, 60), want);
}

#[test]
fn a05_keyed_speeds_push_both_directions() {
    let h = fixture();
    let id = made(&h);
    for keyed in [false, true] {
        if keyed {
            ok(&h, "fx.keyframe.add", json!({"effectId":id,"frame":7}));
        }
        set(&h, &id, 7, json!({"speedMin":3,"speedMax":8}));
        set(&h, &id, 20, json!({"speedMin":12}));
        assert_eq!(
            (values(&h, &id, 20)["speedMin"].clone(), values(&h, &id, 20)["speedMax"].clone()),
            (json!(12.0), json!(12.0))
        );
        set(&h, &id, 20, json!({"speedMax":2}));
        assert_eq!(
            (values(&h, &id, 20)["speedMin"].clone(), values(&h, &id, 20)["speedMax"].clone()),
            (json!(2.0), json!(2.0))
        );
    }
}

#[test]
fn a04_first_frame_moves_simulation_start_with_it() {
    let h = fixture();
    let id = made(&h);
    let bid = blocks(&h, &id)[0]["id"].clone();
    ok(&h, "fx.block.set", json!({"blockId":bid,"values":{"firstFrame":3}}));
    let now = blocks(&h, &id);
    assert_eq!(now[0]["static"]["firstFrame"], 3);
    assert_eq!(now[0]["static"]["simulationStart"], 3);
}

#[test]
fn a10_seeded_walk_with_reopen() {
    let d = c13_support::tmp();
    let h = c13_support::spawn(&d);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let id = made(&h);
    let mut state = 7301_u64;
    for step in 0..400 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let b = blocks(&h, &id);
        let i = (state as usize) % b.len();
        let one = &b[i];
        let first = one["static"]["firstFrame"].as_i64().unwrap();
        let duration = one["static"]["duration"].as_i64().unwrap();
        let (command, args) = match (state >> 32) % 10 {
            0 => ("fx.block.add", json!({"effectId":id,"frame":first+duration/2})),
            1 => ("fx.block.remove", json!({"blockId":one["id"]})),
            2 => ("fx.block.set", json!({"blockId":one["id"],"values":{"duration":1+state%40}})),
            3 => ("fx.block.seed.set", json!({"blockId":one["id"],"seed":state%4294967296})),
            4 => ("fx.keyframe.add", json!({"effectId":id,"frame":first})),
            5 => ("fx.params.set", json!({"effectId":id,"frame":first,"values":{"intensity":state%10}})),
            6 => ("fx.block.type.set", json!({"blockId":one["id"],"type":"snow"})),
            7 => ("fx.preset.apply", json!({"effectId":id,"frame":first,"presetId":"builtin.rain.normal"})),
            8 => ("edit.undo", json!({})),
            _ => ("edit.redo", json!({})),
        };
        let env = run(&h, command, args);
        assert!(!format!("{:?}", env.error).contains("internal"), "step {step}: {env:?}");
        let b = blocks(&h, &id);
        for pair in b.windows(2) {
            assert_eq!(
                pair[0]["static"]["firstFrame"].as_i64().unwrap() + pair[0]["static"]["duration"].as_i64().unwrap(),
                pair[1]["static"]["firstFrame"].as_i64().unwrap()
            );
        }
        if step % 100 == 99 {
            let frame = b[0]["static"]["firstFrame"].as_i64().unwrap();
            let want = snapshot(&h, &id, frame);
            let path = d.join(format!("walk-{step}.animpkg"));
            c13_support::job_ok(&h, "project.saveAs", json!({"path":path}));
            let again = c13_support::spawn(&d);
            c13_support::job_ok(&again, "project.open", json!({"path":path}));
            assert_eq!(snapshot(&again, &id, frame), want);
        }
    }
}

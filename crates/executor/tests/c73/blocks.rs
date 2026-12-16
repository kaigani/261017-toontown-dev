//! The blocks of a particle effect: made, split, joined, moved and cropped (06 §3.8.2; G-31 conditions 1 and 2).

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

/// A Nature effect over frames 1 to 48 of the Intro scene, one snow block.
fn nature(h: &ExecutorHandle) -> String {
    effect(
        h,
        "natureParticles",
        json!({ "startFrame": 1, "blocks": [{ "type": "snow", "static": { "duration": 48 } }] }),
    )
}

/// Its blocks, whole.
fn blocks(h: &ExecutorHandle, id: &str) -> Vec<Value> {
    fx(h, id)["blocks"].as_array().unwrap_or_else(|| panic!("{id} has blocks")).clone()
}

/// Each block's first frame, length and simulation start.
fn laid(h: &ExecutorHandle, id: &str) -> Vec<(i64, i64, i64)> {
    let n = |b: &Value, k: &str| b["static"][k].as_i64().unwrap();
    blocks(h, id).iter().map(|b| (n(b, "firstFrame"), n(b, "duration"), n(b, "simulationStart"))).collect()
}

fn block_id(h: &ExecutorHandle, id: &str, i: usize) -> String {
    blocks(h, id)[i]["id"].as_str().unwrap().to_owned()
}

fn warnings(h: &ExecutorHandle, id: &str, params: Value) -> Vec<Value> {
    let env = run(h, id, params.clone());
    assert_eq!(env.status, tt_executor::Status::Ok, "{id} {params}: {env:?}");
    env.warnings.iter().map(|w| json!({ "code": w.code, "details": [w.message, w.object_ids] })).collect()
}

/// The keyframed values at a frame.
fn at(h: &ExecutorHandle, id: &str, frame: i64) -> Value {
    let keyed = blocks(h, id)[0]["dynamic"].as_object().unwrap().clone();
    let all = values(h, id, frame);
    Value::Object(keyed.keys().map(|k| (k.clone(), all[k].clone())).collect())
}

#[test]
fn a_new_effect_has_one_block_over_its_bar() {
    let h = fixture();
    let id = nature(&h);
    assert_eq!(laid(&h, &id), [(1, 48, 1)]);
    let b = &blocks(&h, &id)[0];
    assert_eq!((&b["type"], &b["index"]), (&json!("snow"), &json!(0)));
    let list = ok(&h, "fx.block.list", json!({ "effectId": id }));
    assert_eq!(list["blocks"].as_array().unwrap().len(), 1);
    assert_eq!(list["blocks"][0]["id"], b["id"]);
    assert_eq!((&list["blocks"][0]["firstFrame"], &list["blocks"][0]["animated"]), (&json!(1), &json!(false)));
    // Both ways to ask for one give fx.get's record.
    let one = ok(&h, "fx.block.get", json!({ "effectId": id, "frame": 48 }));
    assert_eq!(one["id"], b["id"]);
    assert_eq!(ok(&h, "fx.block.get", json!({ "blockId": b["id"] })), one);
    assert_eq!(refused(&h, "fx.block.get", json!({ "effectId": id, "frame": 49 })).1, "/frame");
    assert_eq!(refused(&h, "fx.block.get", json!({ "effectId": id })).0, "arg.invalid");
}

/// G-31 condition 1.
#[test]
fn a_split_keeps_the_old_blocks_values_and_gives_the_new_one_defaults() {
    let h = fixture();
    let id = nature(&h);
    set(&h, &id, 1, json!({ "intensity": 10, "scale": 150 }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": id, "frame": 5 }));
    set(&h, &id, 21, json!({ "intensity": 50 }));
    set(&h, &id, 41, json!({ "intensity": 10 }));
    assert_eq!(keyframes(&h, &id), [5, 21, 41]);
    let was: Vec<Value> = (1..=30).map(|f| at(&h, &id, f)).collect();
    let particles = |f: i64| ok(&h, "fx.particles.get", json!({ "effectId": id, "frame": f }))["particles"].clone();
    let alive = [1, 12, 24, 30].map(particles);
    assert!(alive[3].as_array().is_some_and(|p| p.len() > 100));
    let seed = blocks(&h, &id)[0]["seed"].clone();

    let call = json!({ "effectId": id, "frame": 31 });
    let w = warnings(&h, "fx.block.add", call);
    let old = block_id(&h, &id, 0);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0]["code"], "fx.keyframesDropped");
    assert!(w[0].to_string().contains(&old) && w[0].to_string().contains("41"), "{w:?}");
    assert_eq!(laid(&h, &id), [(1, 30, 1), (31, 18, 31)]);
    for (f, v) in (1..=30).zip(&was) {
        assert_eq!(&at(&h, &id, f), v, "frame {f}");
    }
    assert_eq!([1, 12, 24, 30].map(particles), alive, "its picture is as it was");
    let new = blocks(&h, &id)[1].clone();
    assert_eq!(new["type"], "snow");
    assert_ne!(new["seed"], seed, "a seed of its own");
    for (name, v) in new["dynamic"].as_object().unwrap() {
        assert!(v["keyframes"].is_null(), "{name}: {v}");
    }
    assert_ne!(at(&h, &id, 31)["scale"], 150.0, "the type's default, not the old block's");
    // Where a block starts there is no second one.
    assert_eq!(
        refused(&h, "fx.block.add", json!({ "effectId": id, "frame": 31 })),
        ("fx.blockStartExists".into(), "/frame".into())
    );
    // Outside of the bar only the frame just after it is free.
    for f in [0, 50, -3] {
        assert_eq!(refused(&h, "fx.block.add", json!({ "effectId": id, "frame": f })).1, "/frame", "{f}");
    }
}

#[test]
fn a_block_is_added_after_the_last_one_and_given_what_the_call_names() {
    let h = fixture();
    let id = effect(&h, "natureParticles", json!({ "startFrame": 1, "duration": 12 }));
    let r = one_step(&h, &|h| fx(h, &id), || {
        ok(&h, "fx.block.add", json!({ "effectId": id, "frame": 13, "type": "rain", "seed": 4_294_967_295_u32 }))
    });
    assert_eq!((&r["startFrame"], &r["duration"]), (&json!(13), &json!(24)));
    let b = &blocks(&h, &id)[1];
    assert_eq!((&b["type"], &b["seed"], &b["id"]), (&json!("rain"), &json!(4_294_967_295_u32), &r["blockId"]));
    let el = ok(&h, "fx.get", json!({ "effectId": id }));
    assert_eq!((&el["startFrame"], &el["duration"]), (&json!(1), &json!(36)), "the bar is the union of its blocks");
    let no = |more: Value| {
        let mut p = json!({ "effectId": id, "frame": 5 });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        refused(&h, "fx.block.add", p)
    };
    assert_eq!(no(json!({ "type": "explosion" })), ("fx.particleTypeInvalid".into(), "/type".into()), "Impact's");
    assert_eq!(no(json!({ "variant": "sparks" })).0, "fx.variantInvalid");
    assert_eq!(no(json!({ "seed": 4_294_967_296_i64 })).1, "/seed");
    assert_eq!(no(json!({ "seed": -1 })).1, "/seed");
    assert_eq!(refused(&h, "fx.block.add", json!({ "effectId": el_blur(&h), "frame": 5 })).0, "fx.wrongType");
}

fn el_blur(h: &ExecutorHandle) -> String {
    blur(h)
}

/// G-31 condition 2: three blocks of 16 frames, the first, the middle and the last one removed.
#[test]
fn a_removed_blocks_frames_go_to_its_neighbour() {
    let h = fixture();
    let three = || {
        let id = nature(&h);
        ok(&h, "fx.block.set", json!({ "blockId": block_id(&h, &id, 0), "values": { "simulationStart": -9 } }));
        ok(&h, "fx.block.add", json!({ "effectId": id, "frame": 17 }));
        ok(&h, "fx.block.add", json!({ "effectId": id, "frame": 33 }));
        for i in 1..3 {
            let first = 1 + 16 * i as i64;
            let p = json!({ "blockId": block_id(&h, &id, i), "values": { "simulationStart": first - 5 * i as i64 } });
            ok(&h, "fx.block.set", p);
        }
        assert_eq!(laid(&h, &id), [(1, 16, -9), (17, 16, 12), (33, 16, 23)]);
        id
    };
    for (gone, want, into, changed) in [
        (0, vec![(1, 32, -4), (33, 16, 23)], 1, vec![1, 2]),
        (1, vec![(1, 32, -9), (33, 16, 23)], 0, vec![2]),
        (2, vec![(1, 16, -9), (17, 32, 12)], 1, vec![]),
    ] {
        let id = three();
        let ids: Vec<String> = (0..3).map(|i| block_id(&h, &id, i)).collect();
        let keys = at(&h, &id, 20);
        let env = run(&h, "fx.block.remove", json!({ "blockId": ids[gone] }));
        assert_eq!(env.result.unwrap(), json!({ "mergedIntoBlockId": ids[into] }), "block {gone}");
        assert_eq!(laid(&h, &id), want, "block {gone}");
        let named: Vec<&String> = ids
            .iter()
            .filter(|i| {
                env.warnings.iter().any(|w| {
                    w.code == "fx.blockPictureChanged" && json!([w.message, w.object_ids]).to_string().contains(*i)
                })
            })
            .collect();
        assert_eq!(named, changed.iter().map(|i| &ids[*i]).collect::<Vec<_>>(), "block {gone}: {:?}", env.warnings);
        if gone != 1 {
            assert_eq!(at(&h, &id, 20), keys, "block {gone}");
        }
    }
    let id = nature(&h);
    let e = err(&h, "fx.block.remove", json!({ "effectId": id, "frame": 3 }));
    assert_eq!(e.code, "fx.lastBlock");
    // Without arguments: the current element's block at the current frame.
    let id = three();
    ok(&h, "app.context.set", json!({ "elementId": id, "frame": 40 }));
    one_step(&h, &|h| fx(h, &id), || ok(&h, "fx.block.remove", json!({})));
    assert_eq!(laid(&h, &id).len(), 2);
}

/// G-31 condition 2: the pre-roll keeps its length wherever the first frame moves.
#[test]
fn frames_typed_for_a_block_move_its_neighbours() {
    let h = fixture();
    let id = nature(&h);
    ok(&h, "fx.block.add", json!({ "effectId": id, "frame": 25 }));
    let (a, b) = (block_id(&h, &id, 0), block_id(&h, &id, 1));
    let put = |b: &str, v: Value| ok(&h, "fx.block.set", json!({ "blockId": b, "values": v }));
    put(&a, json!({ "simulationStart": -20 }));
    put(&b, json!({ "simulationStart": 20 }));
    assert_eq!(laid(&h, &id), [(1, 24, -20), (25, 24, 20)]);
    put(&a, json!({ "duration": 30 }));
    assert_eq!(laid(&h, &id), [(1, 30, -20), (31, 24, 26)], "the blocks after it move");
    put(&b, json!({ "firstFrame": 21 }));
    assert_eq!(laid(&h, &id), [(1, 20, -20), (21, 34, 16)], "the end of the one before moves");
    put(&a, json!({ "firstFrame": 11 }));
    assert_eq!(laid(&h, &id), [(11, 10, -10), (21, 34, 16)], "the bar's left end");
    let e = ok(&h, "fx.get", json!({ "effectId": id }));
    assert_eq!((&e["startFrame"], &e["duration"]), (&json!(11), &json!(44)));
    // Every block keeps a frame.
    let no = |b: &str, v: Value| err(&h, "fx.block.set", json!({ "blockId": b, "values": v }));
    let e = no(&b, json!({ "firstFrame": 11 }));
    assert_eq!((e.code.as_str(), &e.details["min"]), ("fx.valueBelowMinimum", &json!(12.0)), "{e:?}");
    assert_eq!(no(&b, json!({ "firstFrame": 55 })).code, "fx.valueAboveMaximum");
    assert_eq!(no(&b, json!({ "duration": 0 })).code, "fx.valueBelowMinimum");
    // The pre-roll: 999 frames at most, and no start after the first frame.
    let start = |v: i64| json!({ "simulationStart": v });
    put(&b, start(21 - 999));
    put(&b, start(21));
    assert_eq!(no(&b, start(21 - 1000)).code, "fx.valueBelowMinimum");
    assert_eq!(no(&b, start(22)).code, "fx.valueAboveMaximum");
}

/// The bar: moved, its right end, its left end (G-31 condition 2).
#[test]
fn the_bar_moves_and_stretches_its_blocks() {
    let h = fixture();
    let id = nature(&h);
    ok(&h, "fx.block.add", json!({ "effectId": id, "frame": 25 }));
    ok(&h, "fx.block.set", json!({ "blockId": block_id(&h, &id, 0), "values": { "simulationStart": -9 } }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": id, "frame": 3 }));
    set(&h, &id, 20, json!({ "intensity": 33 }));
    one_step(&h, &|h| fx(h, &id), || {
        ok(&h, "fx.timing.set", json!({ "effectId": id, "startFrame": 5, "duration": 48 }));
    });
    assert_eq!(laid(&h, &id), [(5, 24, -5), (29, 24, 29)], "a move carries all");
    assert_eq!(keyframes(&h, &id), [7, 24]);
    ok(&h, "fx.timing.set", json!({ "effectId": id, "duration": 30 }));
    assert_eq!(laid(&h, &id), [(5, 24, -5), (29, 6, 29)], "the right end is the last block's");
}

#[test]
fn types_seeds_and_defaults_of_a_block() {
    let h = fixture();
    let id = nature(&h);
    let b = block_id(&h, &id, 0);
    ok(
        &h,
        "fx.block.set",
        json!({ "blockId": b, "values": { "simulationStart": -9, "areaWidth": 1111, "background": "darkSkyGradient" } }),
    );
    set(&h, &id, 1, json!({ "scale": 190 }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": id, "frame": 5 }));
    let seed = blocks(&h, &id)[0]["seed"].clone();

    let w = warnings(&h, "fx.block.defaults.apply", json!({ "blockId": b }));
    assert_eq!(w[0]["code"], "fx.keyframesDropped");
    let now = blocks(&h, &id)[0].clone();
    assert_eq!(laid(&h, &id), [(1, 48, -9)], "the pre-roll is kept");
    assert_eq!(now["seed"], seed);
    let fresh = nature(&h);
    let new = blocks(&h, &fresh)[0].clone();
    assert_eq!((&now["dynamic"], &now["static"]["areaWidth"]), (&new["dynamic"], &new["static"]["areaWidth"]));
    ok(&h, "fx.block.defaults.apply", json!({ "blockId": b, "keepTiming": false, "keepSeed": false }));
    assert_eq!(laid(&h, &id), [(1, 48, 1)]);
    assert_ne!(blocks(&h, &id)[0]["seed"], seed);

    let drawn = ok(&h, "fx.block.seed.set", json!({ "blockId": b }))["seed"].clone();
    assert_eq!(blocks(&h, &id)[0]["seed"], drawn);
    assert_eq!(ok(&h, "fx.block.seed.set", json!({ "blockId": b, "seed": 0 }))["seed"], 0);
    assert_eq!(refused(&h, "fx.block.seed.set", json!({ "blockId": b, "seed": 4_294_967_296_i64 })).1, "/seed");

    let r = one_step(&h, &|h| fx(h, &id), || ok(&h, "fx.block.type.set", json!({ "blockId": b, "type": "rain" })));
    assert_eq!(r["block"]["type"], "rain");
    assert_eq!(laid(&h, &id), [(1, 48, 1)]);
    assert_eq!(refused(&h, "fx.block.type.set", json!({ "blockId": b, "type": "fire" })).0, "fx.particleTypeInvalid");
    assert_eq!(refused(&h, "fx.block.type.set", json!({ "blockId": b, "type": "lava" })).0, "fx.particleTypeInvalid");
}

/// 06 §8.1: an effect made with its blocks, each whole.
#[test]
fn an_effect_is_created_with_its_blocks() {
    let h = fixture();
    let id = effect(
        &h,
        "natureParticles",
        json!({ "startFrame": 3, "blocks": [
        { "type": "rain", "seed": 9, "static": { "duration": 10, "simulationStart": -7, "maxParticles": 77 },
          "dynamic": { "intensity": { "keyframes": [{ "frame": 3, "value": 4 }, { "frame": 11, "value": 12 }] } } },
        { "type": "fog", "static": { "duration": 6 }, "dynamic": { "scale": 130 } },
    ] }),
    );
    assert_eq!(laid(&h, &id), [(3, 10, -7), (13, 6, 13)]);
    let b = blocks(&h, &id);
    assert_eq!((&b[0]["seed"], &b[0]["static"]["maxParticles"]), (&json!(9), &json!(77)));
    assert_eq!(at(&h, &id, 7)["intensity"], 8.0, "a straight line between the two");
    assert_eq!(at(&h, &id, 15)["scale"], 130.0);
    let no = |v: Value| {
        let mut p = json!({ "type": "natureParticles", "sceneId": INTRO, "startFrame": 3 });
        p.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        refused(&h, "fx.create", p)
    };
    assert_eq!(no(json!({ "blocks": [] })), ("arg.invalid".into(), "/blocks".into()));
    assert_eq!(
        no(json!({ "blocks": [{}, { "type": "fire" }] })),
        ("fx.particleTypeInvalid".into(), "/blocks/1/type".into())
    );
    assert_eq!(no(json!({ "blocks": [{ "seed": -1 }] })).1, "/blocks/0/seed");
    assert_eq!(
        no(json!({ "blocks": [{ "static": { "width": 3 } }] })),
        ("fx.unknownParameter".into(), "/blocks/0/static/width".into())
    );
    assert_eq!(no(json!({ "blocks": [{ "static": { "firstFrame": 4 } }] })).1, "/blocks/0/static/firstFrame");
    assert_eq!(
        no(json!({ "duration": 9, "blocks": [{ "static": { "duration": 8 } }] })),
        ("arg.invalid".into(), "/duration".into())
    );
    assert_eq!(no(json!({ "blocks": [{}, { "dynamic": { "scale": 1e9 } }] })).1, "/blocks/1/dynamic/scale");
    assert_eq!(no(json!({ "params": { "scale": 3 }, "blocks": [{}] })).1, "/params");
    // Bounds: 1000 blocks, and one more.
    let many = |n: usize| json!({ "blocks": vec![json!({ "static": { "duration": 1 } }); n] });
    let id = effect(&h, "natureParticles", json!({ "startFrame": 1, "blocks": many(1000)["blocks"] }));
    assert_eq!(blocks(&h, &id).len(), 1000);
    assert_eq!(refused(&h, "fx.block.add", json!({ "effectId": id, "frame": 1001 })).0, "doc.limitExceeded");
    assert_eq!(no(many(1001)).0, "doc.limitExceeded");
}

//! What an agent reads of the particles: the snapshot of a block, the frame's description and list, the hit tests, the
//! sprite sets; and what the kept simulations leave unchanged (06 §6.8, §8.2; G-31 items 7 and 9; design note §8, §9).

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

/// A particle effect in front of everything over frames 1 to 48, one block with the given settings.
fn made(h: &ExecutorHandle, ty: &str, fixed: Value) -> (String, String) {
    let effect_type = if ty == "magic" { "actionParticles" } else { "natureParticles" };
    let mut settings = json!({ "duration": 48 });
    settings.as_object_mut().unwrap().extend(fixed.as_object().unwrap().clone());
    let id =
        effect(h, effect_type, json!({ "startFrame": 1, "blocks": [{ "type": ty, "seed": 5, "static": settings }] }));
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].as_str().unwrap().to_owned();
    (id, b)
}

fn particles(h: &ExecutorHandle, id: &str, frame: i64) -> Value {
    ok(h, "fx.particles.get", json!({ "effectId": id, "frame": frame }))
}

fn described(h: &ExecutorHandle, frame: i64, detail: &str) -> Value {
    ok(h, "inspect.frame.describe", json!({ "sceneId": INTRO, "frame": frame, "detail": detail }))
}

fn of<'v>(list: &'v Value, id: &str) -> Vec<&'v Value> {
    list.as_array().unwrap().iter().filter(|e| e["elementId"] == id).collect()
}

/// The effect's hits at a place of the frame, 0..1 from the top left.
fn hit(h: &ExecutorHandle, id: &str, frame: i64, at: [f64; 2]) -> usize {
    let p = json!({ "space": "image", "sceneId": INTRO, "frame": frame, "point": { "x": at[0], "y": at[1] } });
    let hits = ok(h, "inspect.hitTest", p)["hits"].clone();
    for hit in of(&hits, id) {
        assert_eq!(hit["kind"], "particles");
        assert_eq!(hit["objectId"], json!(id));
    }
    of(&hits, id).len()
}

#[test]
fn a_snapshot_has_each_particle_with_what_was_asked() {
    let h = fixture();
    let (id, b) = made(&h, "snow", json!({ "simulationStart": -20 }));
    let all = particles(&h, &id, 10);
    let count = all["count"].as_u64().unwrap();
    assert!(count > 100, "{count}");
    assert_eq!(
        (all["blockId"].clone(), all["seed"].clone(), all["truncated"].clone()),
        (json!(b), json!(5), json!(false))
    );
    let list = all["particles"].as_array().unwrap();
    assert_eq!(list.len() as u64, count);
    let index: Vec<u64> = list.iter().map(|p| p["index"].as_u64().unwrap()).collect();
    assert!(index.windows(2).all(|w| w[0] < w[1]), "by index, each once");
    // Fewer of them, and some of their parts.
    let p = json!({ "effectId": id, "frame": 10, "limit": 3, "fields": ["age", "pos"] });
    let few = ok(&h, "fx.particles.get", p);
    assert_eq!((few["count"].clone(), few["truncated"].clone()), (json!(count), json!(true)));
    let few = few["particles"].as_array().unwrap();
    assert_eq!(few.len(), 3);
    for (a, b) in few.iter().zip(list) {
        let keys: std::collections::BTreeSet<&str> = a.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["age", "index", "pos"].into());
        assert_eq!((&a["index"], &a["pos"], &a["age"]), (&b["index"], &b["pos"], &b["age"]));
    }
    // The same particle a frame later has gone on by its speed and is a frame older.
    let next = particles(&h, &id, 11);
    let next = next["particles"].as_array().unwrap();
    let older = next.iter().find(|p| p["index"] == list[0]["index"]).expect("still falling");
    assert_eq!(older["age"].as_u64().unwrap(), list[0]["age"].as_u64().unwrap() + 1);
    // `fx.params.get` counts the same.
    assert_eq!(derived(&h, &id, 10)["liveCount"].as_u64(), Some(count));
    assert_eq!(derived(&h, &id, 10)["blockId"], json!(b));
    // A frame of the pre-roll belongs to a named block only.
    let early = ok(&h, "fx.particles.get", json!({ "effectId": id, "blockId": b, "frame": -15 }));
    assert!(early["count"].as_u64().unwrap() > 0);
    let (code, _) = refused(&h, "fx.particles.get", json!({ "effectId": id, "frame": -15 }));
    assert_eq!(code, "fx.valueBelowMinimum");
    for (frame, what) in [(-21, "before the pre-roll"), (49, "after the block")] {
        let (code, _) = refused(&h, "fx.particles.get", json!({ "effectId": id, "blockId": b, "frame": frame }));
        assert_eq!(code, "fx.frameOutsideSpan", "{what}");
    }
    for (limit, code) in [(0, "fx.valueBelowMinimum"), (3001, "fx.valueAboveMaximum")] {
        let found = refused(&h, "fx.particles.get", json!({ "effectId": id, "frame": 10, "limit": limit }));
        assert_eq!(found, (code.into(), "/limit".into()), "{limit}");
    }
    ok(&h, "fx.particles.get", json!({ "effectId": id, "frame": 10, "limit": 3000 }));
}

fn made_peg(h: &ExecutorHandle) -> Value {
    let p = json!({ "sceneId": INTRO, "type": "peg", "name": "Lift" });
    ok(h, "element.create", p)["elementIds"][0].clone()
}

#[test]
fn a_snapshot_in_the_scene_follows_the_effect() {
    let h = fixture();
    let (id, _) = made(&h, "hail", json!({}));
    let scene = |h: &ExecutorHandle| {
        let p = json!({ "effectId": id, "frame": 8, "space": "scene", "limit": 1 });
        ok(h, "fx.particles.get", p)["particles"][0].clone()
    };
    let own = particles(&h, &id, 8)["particles"][0].clone();
    let before = scene(&h);
    // 100 particle units are a field, and the region's bottom stands 6 fields under the effect's place (SI-276).
    for (axis, off) in [("x", 0.0), ("y", -6.0), ("z", 0.0)] {
        near(&before["pos"][axis], own["pos"][axis].as_f64().unwrap() / 100.0 + off, 1e-9, axis);
        near(&before["vel"][axis], own["vel"][axis].as_f64().unwrap() / 100.0, 1e-9, axis);
    }
    let peg = made_peg(&h);
    ok(&h, "element.parent.set", json!({ "elementIds": [id], "parentId": peg }));
    ok(
        &h,
        "anim.transform.set",
        json!({ "nodeIds": [peg], "target": "static", "position": { "x": 2.0, "y": 1.0, "z": 0.0 }, "rotation": 90.0 }),
    );
    let after = scene(&h);
    let (x, y) = (before["pos"]["x"].as_f64().unwrap(), before["pos"]["y"].as_f64().unwrap());
    near(&after["pos"]["x"], 2.0 - y, 1e-9, "turned and moved");
    near(&after["pos"]["y"], 1.0 + x, 1e-9, "turned and moved");
    near(&after["vel"]["x"], -before["vel"]["y"].as_f64().unwrap(), 1e-9, "turned only");
    // In its own space nothing changed.
    assert_eq!(particles(&h, &id, 8)["particles"][0], own);
}

#[test]
fn the_frame_names_a_block_once_with_its_count() {
    let h = fixture();
    let (id, b) = made(&h, "rain", json!({}));
    let d = described(&h, 20, "full");
    let e = of(&d["elements"], &id);
    assert_eq!(e.len(), 1, "once");
    let e = e[0];
    assert_eq!(e["particles"]["blockId"], json!(b));
    assert_eq!(e["particles"]["count"], particles(&h, &id, 20)["count"]);
    assert_eq!(e["kind"], "particleNature");
    assert!(e.get("drawingId").is_none());
    near(&e["opacity"], 1.0, 0.0, "opacity");
    // In front of everything: the last one.
    assert_eq!(d["elements"].as_array().unwrap().last().unwrap()["elementId"], json!(id));
    // The rain falls through the whole picture.
    let n = &e["cameraBounds"]["normalized"];
    assert!(n["y"].as_f64().unwrap() <= 0.0 && n["width"].as_f64().unwrap() > 0.8, "{n}");
    // Under a Colour Transform that lets half of it through, the opacity is the half; the effect above is named.
    let fade = effect(&h, "colourTransform", json!({ "startFrame": 1, "duration": 48 }));
    set(&h, &fade, 1, json!({ "multAlpha": 0.5 }));
    ok(&h, "element.parent.set", json!({ "elementIds": [id], "parentId": fade }));
    let d = described(&h, 20, "summary");
    let e = of(&d["elements"], &id)[0].clone();
    assert!((0.45..0.55).contains(&e["opacity"].as_f64().unwrap()), "{e}");
    assert_eq!(e["effects"][0]["effectId"], json!(fade));
    // Hidden, or with no particle at all, it is not among what is seen.
    ok(&h, "element.visibility.set", json!({ "elementIds": [id], "scope": "scene", "visible": false }));
    assert!(of(&described(&h, 20, "summary")["elements"], &id).is_empty());
    ok(&h, "element.visibility.set", json!({ "elementIds": [id], "scope": "scene", "visible": true }));
    set(&h, &id, 1, json!({ "intensity": 0 }));
    let d = described(&h, 20, "summary");
    assert!(of(&d["elements"], &id).is_empty());
    assert_eq!(of(&d["omitted"], &id)[0]["reason"], "empty");
    // One that may hold none has nothing to leave out, as an element without a drawing.
    ok(&h, "fx.block.set", json!({ "blockId": b, "values": { "maxParticles": 0 } }));
    let d = described(&h, 20, "summary");
    assert!(of(&d["elements"], &id).is_empty() && of(&d["omitted"], &id).is_empty());
    // With a sky it is the whole picture.
    ok(&h, "fx.block.set", json!({ "blockId": b, "values": { "background": "darkSkyGradient" } }));
    let d = described(&h, 20, "summary");
    let e = of(&d["elements"], &id)[0].clone();
    assert_eq!(e["cameraBounds"]["normalized"], json!({ "x": 0.0, "y": 0.0, "width": 1.0, "height": 1.0 }));
    assert_eq!(e["particles"]["count"], 0);
}

#[test]
fn a_hit_on_a_particle_is_its_effect() {
    let h = fixture();
    let (id, b) = made(&h, "fog", json!({ "areaWidth": 400, "areaHeight": 300 }));
    let d = described(&h, 10, "summary");
    let px = of(&d["elements"], &id)[0]["cameraBounds"]["pixels"].clone();
    let at = |k: &str| px[k].as_f64().unwrap();
    let middle = [at("x") + at("width") / 2.0, at("y") + at("height") / 2.0];
    let outside = [at("x") - 5.0, at("y") - 5.0];
    assert_eq!(hit(&h, &id, 10, middle), 1, "the fog, once though many puffs lie there");
    assert_eq!(hit(&h, &id, 10, outside), 0);
    // After the block there is nothing to hit.
    assert_eq!(hit(&h, &id, 49, middle), 0);
    // What is drawn behind it is still listed, after it.
    let p = json!({ "space": "image", "sceneId": INTRO, "frame": 10, "point": { "x": middle[0], "y": middle[1] } });
    let hits = ok(&h, "inspect.hitTest", p)["hits"].clone();
    assert_eq!(hits[0]["elementId"], json!(id), "the top-most");
    // The sky behind the particles is the effect's picture too.
    ok(&h, "fx.block.set", json!({ "blockId": b, "values": { "background": "lightSkyGradient" } }));
    assert_eq!(hit(&h, &id, 10, outside), 1);
    // Cut away or faded out it is not there.
    let fade = effect(&h, "colourTransform", json!({ "startFrame": 1, "duration": 48 }));
    set(&h, &fade, 1, json!({ "multAlpha": 0 }));
    ok(&h, "element.parent.set", json!({ "elementIds": [id], "parentId": fade }));
    assert_eq!(hit(&h, &id, 10, middle), 0);
    assert!(of(&described(&h, 10, "summary")["elements"], &id)[0]["opacity"] == json!(0.0));
}

#[test]
fn the_render_list_has_a_row_of_the_block_and_one_of_each_particle() {
    let h = fixture();
    let (id, _) = made(&h, "rain", json!({}));
    let list = |more: Value| {
        let mut p = json!({ "sceneId": INTRO, "frame": 20 });
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ok(&h, "fx.renderList.get", p)["items"].clone()
    };
    let plain = list(json!({}));
    let rows = of(&plain, &id);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0]["kind"].clone(), rows[0]["effectId"].clone()), (json!("particles"), json!(id)));
    let with = list(json!({ "includeParticles": true }));
    let rows = of(&with, &id);
    let count = particles(&h, &id, 20)["count"].as_u64().unwrap();
    assert_eq!(rows.len() as u64, 1 + count);
    // Farther ones first, and the rest of the list as it was.
    let depth: Vec<f64> = rows[1..].iter().map(|r| r["worldMatrix"][11].as_f64().unwrap()).collect();
    assert!(depth.windows(2).all(|w| w[0] <= w[1]), "back to front");
    let others = |v: &Value| v.as_array().unwrap().iter().filter(|r| r["kind"] != "particles").count();
    assert_eq!(others(&plain), others(&with));
}

#[test]
fn every_answer_is_the_same_whatever_was_asked_before() {
    let h = fixture();
    let (id, _) = made(&h, "snow", json!({ "simulationStart": -30 }));
    let late = particles(&h, &id, 40);
    let fresh = fixture();
    let (other, _) = made(&fresh, "snow", json!({ "simulationStart": -30 }));
    for frame in [3, 40, 12, 41] {
        let (a, b) = (particles(&h, &id, frame), particles(&fresh, &other, frame));
        assert_eq!(a["particles"], b["particles"], "{frame}");
    }
    assert_eq!(particles(&h, &id, 40), late);
    // Another seed is another simulation, and the first one is found again after an undo.
    let b = late["blockId"].clone();
    ok(&h, "fx.block.seed.set", json!({ "blockId": b, "seed": 6 }));
    assert_ne!(particles(&h, &id, 40)["particles"], late["particles"]);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(particles(&h, &id, 40)["particles"], late["particles"]);
}

#[test]
fn the_sprite_sets_are_listed_drawn_and_chosen() {
    let h = fixture();
    let all = ok(&h, "fx.spriteSet.list", json!({}))["spriteSets"].clone();
    let all = all.as_array().unwrap();
    let snow = ok(&h, "fx.spriteSet.list", json!({ "particleType": "snow" }))["spriteSets"].clone();
    let snow = snow.as_array().unwrap();
    assert!(!snow.is_empty() && snow.len() < all.len());
    for s in snow {
        assert!(s["particleTypes"].as_array().unwrap().contains(&json!("snow")), "{s}");
    }
    for s in all {
        let plain = ok(&h, "fx.spriteSet.get", json!({ "spriteSetId": s["id"] }));
        let variants = plain["variants"].as_array().unwrap();
        assert_eq!((&plain["id"], &plain["name"]), (&s["id"], &s["name"]));
        assert_eq!(variants.len() as u64, s["variantCount"].as_u64().unwrap());
        assert!(variants.iter().enumerate().all(|(i, v)| v["index"] == i && v.get("thumbnail").is_none()));
    }
    let p = json!({ "spriteSetId": snow[0]["id"], "includeThumbnails": true });
    for v in ok(&h, "fx.spriteSet.get", p)["variants"].as_array().unwrap() {
        let png = tt_persist::b64::decode(v["thumbnail"].as_str().unwrap()).unwrap();
        let (w, hi, px) = tt_render::decode_png(&png, 200).expect("a picture");
        assert_eq!((w, hi), (96, 96));
        assert!(px.iter().skip(3).step_by(4).any(|a| *a == 255), "drawn");
    }
    let (code, at) = refused(&h, "fx.spriteSet.get", json!({ "spriteSetId": "builtin.sprites.none" }));
    assert_eq!((code.as_str(), at.as_str()), ("fx.notFound", "/spriteSetId"));
    // A block takes a set of its type, and refuses another's.
    let (id, b) = made(&h, "snow", json!({}));
    let choose = |set: &Value| json!({ "blockId": b, "values": { "spriteSetId": set } });
    let other = all.iter().find(|s| !s["particleTypes"].as_array().unwrap().contains(&json!("snow"))).unwrap();
    one_step(&h, &|h| ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 })), || {
        ok(&h, "fx.block.set", choose(&snow[snow.len() - 1]["id"]))
    });
    let (_, at) = refused(&h, "fx.block.set", choose(&other["id"]));
    assert_eq!(at, "/values/spriteSetId");
}

/// G-56 item 2: a batch holds the document thread, so a step of it makes at most 3,000,000 particle steps, whatever is
/// kept; alone the same command has no such bound.
#[test]
fn a_step_of_a_batch_steps_only_so_much() {
    let h = fixture();
    let still = |most: u32| {
        let p = json!({ "startFrame": 1, "blocks": [{ "type": "snow", "seed": 5,
            "static": { "duration": 1100, "maxParticles": most }, "dynamic": { "intensity": { "value": 0.0 } } }] });
        effect(&h, "natureParticles", p)
    };
    let (one, _two) = (still(1500), still(1500));
    let picture = |frame: i64| json!({ "sceneId": INTRO, "frame": frame, "width": 64, "height": 36 });
    // Two blocks of 1,500 over 1,000 frames are the bound itself.
    let steps = |frame: i64| {
        vec![
            ("fx.particles.get", json!({ "effectId": one, "frame": frame }), frame * 1500),
            ("fx.params.get", json!({ "effectId": one, "frame": frame }), frame * 1500),
            ("render.frame.run", picture(frame), frame * 3000),
            ("inspect.frame.describe", json!({ "sceneId": INTRO, "frame": frame, "detail": "full" }), frame * 3000),
            ("fx.renderList.get", json!({ "sceneId": INTRO, "frame": frame, "includeParticles": true }), frame * 3000),
        ]
    };
    for frame in [1000, 1001] {
        for (id, params, wanted) in steps(frame) {
            // Kept by the direct call, which has no such bound.
            ok(&h, id, params.clone());
            for (atomic, dry_run) in [(true, false), (true, true), (false, false), (false, true)] {
                let req = json!({ "label": "b", "atomic": atomic, "dryRun": dry_run,
                    "steps": [{ "id": id, "params": params }, { "id": id, "params": params }] });
                let env = batch(&h, req);
                let what = format!("{id} at {frame}, atomic {atomic}, dry run {dry_run}");
                if wanted <= 3_000_000 {
                    assert!(env.is_ok(), "{what}: {env:?}");
                    continue;
                }
                let e = env.steps.unwrap()[0].error.clone().unwrap_or_else(|| panic!("{what}"));
                assert_eq!(e.code, "limit.exceeded", "{what}");
                assert!(e.message.contains("ask outside the batch"), "{}", e.message);
                let d = e.details;
                assert_eq!((&d["limit"], &d["maximum"]), (&json!("batchParticleSteps"), &json!(3_000_000)), "{what}");
                assert_eq!(d["actual"], json!(wanted), "{what}");
            }
        }
    }
    assert_eq!(ok(&h, "render.limits.get", json!({}))["maxBatchParticleSteps"], json!(3_000_000));
}

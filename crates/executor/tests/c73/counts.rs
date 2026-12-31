//! Ruling G-48: the sample document's blocks hold no particle, so these tests make a document of their own. Its snow, fog
//! and explosion draw with the counts a person's blocks have, and every way to make a block gives the type's count.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c13_support::{job_ok, spawn, tmp};
use crate::c33_support::{Img, render};
use crate::common::*;

/// Each type with the most particles a new block of it holds, written out here and not read from the product.
const COUNTS: [(&str, u64); 12] = [
    ("rain", 1500),
    ("snow", 1500),
    ("hail", 1000),
    ("fog", 30),
    ("cloud", 14),
    ("eruption", 1200),
    ("shatter", 160),
    ("magic", 600),
    ("explosion", 800),
    ("splash", 600),
    ("fire", 500),
    ("celestial", 600),
];

fn effect_type(ty: &str) -> &'static str {
    let nature = ["rain", "snow", "hail", "fog", "cloud", "eruption"].contains(&ty);
    if nature { "natureParticles" } else { "actionParticles" }
}

/// A new project with one empty scene, made by the commands a person's File menu sends; the scene.
fn new_project(d: &std::path::Path) -> (ExecutorHandle, String) {
    let h = spawn(d);
    ok(&h, "project.create", json!({ "name": "Weather" }));
    let scene = first(&h, "scene");
    (h, scene)
}

/// An effect of one block over frames 1 to 120, nothing given but its type; the block.
fn made(h: &ExecutorHandle, scene: &str, ty: &str) -> (String, Value) {
    let p = json!({ "type": effect_type(ty), "sceneId": scene, "startFrame": 1,
        "blocks": [{ "type": ty, "seed": 77, "static": { "duration": 120 } }] });
    let id = ok(h, "fx.create", p)["effectIds"][0].as_str().unwrap().to_owned();
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }));
    (id, b)
}

fn most(b: &Value) -> u64 {
    b["static"]["maxParticles"].as_u64().unwrap_or_else(|| panic!("{b}"))
}

fn shot(h: &ExecutorHandle, scene: &str) -> Img {
    render(h, json!({ "sceneId": scene, "frame": 120, "width": 320, "height": 180, "background": "transparent" }))
}

/// Pixels with something on them.
fn drawn(i: &Img) -> usize {
    i.rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 8).count()
}

/// G-48 item 2. Each of the three is on the picture by itself, and its particles are what is drawn: the same block with
/// room for none leaves the picture empty.
#[test]
fn snow_fog_and_an_explosion_are_drawn_with_their_counts() {
    let d = tmp();
    let (h, scene) = new_project(&d);
    assert_eq!(drawn(&shot(&h, &scene)), 0, "a new scene is empty");
    // The fewest pixels each covers, well under what it does: flakes are small, fog is a bank of large puffs.
    let mut all = Vec::new();
    for (ty, count, least) in [("snow", 1500, 300), ("fog", 30, 10_000), ("explosion", 800, 300)] {
        let (id, b) = made(&h, &scene, ty);
        assert_eq!(most(&b), count, "{ty}");
        let alive = ok(&h, "fx.particles.get", json!({ "effectId": id, "frame": 120 }));
        assert!(alive["particles"].as_array().is_some_and(|p| p.len() >= 10), "{ty}: {alive}");
        let on = drawn(&shot(&h, &scene));
        println!("{ty}: {on} of 57600");
        assert!(on >= least, "{ty} covers {on} pixels");
        ok(&h, "fx.block.set", json!({ "blockId": b["id"], "values": { "maxParticles": 0 } }));
        assert_eq!(drawn(&shot(&h, &scene)), 0, "{ty} with room for none");
        ok(&h, "edit.undo", json!({}));
        assert_eq!(drawn(&shot(&h, &scene)), on, "{ty} again");
        ok(&h, "element.visibility.set", json!({ "elementIds": [id], "scope": "scene", "visible": false }));
        all.push(id);
    }
    // All three in one document, opened again from its file, are the same picture.
    ok(&h, "element.visibility.set", json!({ "elementIds": all, "scope": "scene", "visible": true }));
    let together = shot(&h, &scene);
    let path = d.join("Again.animpkg").to_string_lossy().into_owned();
    job_ok(&h, "project.saveAs", json!({ "path": path }));
    let again = spawn(&d);
    job_ok(&again, "project.open", json!({ "path": path }));
    assert!(shot(&again, &scene).png == together.png, "the opened document draws what the saved one did");
}

/// G-48 item 3. In a document a person makes every route gives a block its type's own count, and so does the file it is
/// opened from.
#[test]
fn every_new_block_has_its_types_count() {
    let d = tmp();
    let (h, scene) = new_project(&d);
    let at = |h: &ExecutorHandle, id: &str, frame: i64| {
        most(&ok(h, "fx.block.get", json!({ "effectId": id, "frame": frame })))
    };
    let mut ids = Vec::new();
    for (ty, count) in COUNTS {
        // With the effect.
        let (id, b) = made(&h, &scene, ty);
        assert_eq!(most(&b), count, "{ty} made with its effect");
        // By a split, and after the last one.
        for frame in [25, 121] {
            ok(&h, "fx.block.add", json!({ "effectId": id, "frame": frame, "type": ty }));
            assert_eq!(at(&h, &id, frame), count, "{ty} added at {frame}");
        }
        // By a change of type, and by its defaults after another number.
        let same = |c: &&(&str, u64)| c.0 != ty && effect_type(c.0) == effect_type(ty);
        let other = COUNTS.iter().find(same).unwrap().0;
        ok(&h, "fx.block.type.set", json!({ "blockId": b["id"], "type": other }));
        ok(&h, "fx.block.type.set", json!({ "blockId": b["id"], "type": ty }));
        assert_eq!(at(&h, &id, 1), count, "{ty} by its type");
        ok(&h, "fx.block.set", json!({ "blockId": b["id"], "values": { "maxParticles": 3 } }));
        ok(&h, "fx.block.defaults.apply", json!({ "blockId": b["id"] }));
        assert_eq!(at(&h, &id, 1), count, "{ty} by its defaults");
        ids.push((id, ty, count));
    }
    // An effect with nothing but its type, from the two commands that make one.
    for (ty, element) in [("natureParticles", "particleNature"), ("actionParticles", "particleImpact")] {
        for (command, p) in [
            ("fx.create", json!({ "type": ty, "sceneId": scene })),
            ("element.create", json!({ "type": element, "sceneId": scene })),
        ] {
            let made = ok(&h, command, p);
            let id = made["effectIds"][0].as_str().or(made["elementIds"][0].as_str()).or(made["elementId"].as_str());
            let list = ok(&h, "fx.block.list", json!({ "effectId": id.unwrap_or_else(|| panic!("{made}")) }));
            let b = ok(&h, "fx.block.get", json!({ "blockId": list["blocks"][0]["id"] }));
            let (_, count) = *COUNTS.iter().find(|c| b["type"] == c.0).unwrap();
            assert_eq!(most(&b), count, "{command} {ty}");
        }
    }
    let path = d.join("Opened.animpkg").to_string_lossy().into_owned();
    job_ok(&h, "project.saveAs", json!({ "path": path }));
    let again = spawn(&d);
    job_ok(&again, "project.open", json!({ "path": path }));
    for (id, ty, count) in ids {
        assert_eq!([1, 25, 121].map(|f| at(&again, &id, f)), [count; 3], "{ty} opened");
    }
}

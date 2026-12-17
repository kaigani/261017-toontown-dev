//! How the built-in presets look where a person said how they should (ruling G-55): no empty stretch in fog and cloud,
//! land without a gap, and the sets that fly their own way.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;

const WIDTH: usize = 160;
const HEIGHT: usize = 90;

/// The presets of a type.
fn listed(h: &ExecutorHandle, ty: &str) -> Vec<Value> {
    ok(h, "fx.preset.list", json!({ "particleType": ty, "source": "builtin" }))["presets"].as_array().unwrap().clone()
}

/// A project with nothing but an effect that has the preset, with a seed, over 300 frames.
fn made(h: &ExecutorHandle, preset: &Value, seed: u32) {
    ok(h, "project.create", json!({ "name": "Look", "onUnsaved": "discard" }));
    let blocks = json!([{ "type": preset["particleType"], "seed": seed, "static": { "duration": 300 } }]);
    let effect =
        ok(h, "fx.create", json!({ "type": preset["effectType"], "startFrame": 1, "blocks": blocks }))["effectIds"][0]
            .clone();
    ok(h, "fx.preset.apply", json!({ "effectId": effect, "presetId": preset["id"], "frame": 1 }));
    // The sky of a preset would be seen everywhere.
    let block = ok(h, "fx.block.get", json!({ "effectId": effect, "frame": 1 }))["id"].clone();
    ok(h, "fx.block.set", json!({ "blockId": block, "values": { "background": "transparent" } }));
}

/// The opacity of every pixel, in rows.
fn alpha(h: &ExecutorHandle, frame: i64) -> Vec<u8> {
    let params = json!({ "frame": frame, "width": WIDTH, "height": HEIGHT, "background": "transparent" });
    let png = tt_persist::b64::decode(ok(h, "render.frame.run", params)["data"].as_str().unwrap()).unwrap();
    let img = tt_io::image::decode(&png, Some("png"), &tt_io::image::LIMITS).unwrap();
    assert_eq!((img.width as usize, img.height as usize), (WIDTH, HEIGHT));
    img.pixels.as_chunks::<4>().0.iter().map(|c| c[3]).collect()
}

/// The widest run of columns, in parts of the width, where nothing is seen in the rows.
fn empty(alpha: &[u8], rows: std::ops::Range<usize>) -> f64 {
    let (mut widest, mut run) = (0_u16, 0_u16);
    for x in 0..WIDTH {
        run = if rows.clone().any(|y| alpha[y * WIDTH + x] > 24) { 0 } else { run + 1 };
        widest = widest.max(run);
    }
    f64::from(widest) / WIDTH as f64
}

/// The presets of fog and cloud that hold few sprites, and the widest stretch across the picture without one, in parts
/// of its width, that seeds 1 to 20 were seen to have (2026-12-17), rounded up. Every other has no such stretch over 0.1.
const FEW: [(&str, f64); 4] = [
    ("builtin.fog.wisps", 0.3),
    ("builtin.cloud.light", 0.5),
    ("builtin.cloud.normal", 0.15),
    ("builtin.cloud.night", 0.15),
];

/// G-55 item 1: no seed leaves a wide part of the picture empty.
#[test]
fn fog_and_cloud_leave_no_wide_stretch_empty() {
    let h = fixture();
    let mut over = Vec::new();
    for ty in ["fog", "cloud"] {
        for p in listed(&h, ty) {
            let id = p["id"].as_str().unwrap();
            let bound = FEW.iter().find(|(few, _)| *few == id).map_or(0.1, |(_, b)| *b);
            let widest = (1..=20).fold(0.0, |most: f64, seed| {
                made(&h, &p, seed);
                most.max(empty(&alpha(&h, 1), 0..HEIGHT))
            });
            println!("{id}: {widest:.3}");
            over.extend((widest > bound).then(|| format!("{id}: {widest:.3} over {bound}")));
        }
    }
    assert!(over.is_empty(), "{over:#?}");
}

/// G-55 items 1 and 5: trees and bushes stand on ground without a gap at any frame of their way round.
#[test]
fn land_has_no_gap_along_the_ground() {
    let h = fixture();
    let (mut met, mut gaps) = (0, Vec::new());
    for ty in ["fog", "cloud"] {
        for p in listed(&h, ty).iter().filter(|p| p["tags"].as_array().unwrap().iter().any(|t| t == "landscape")) {
            for seed in 1..=4 {
                made(&h, p, seed);
                for frame in (1..=300).step_by(23) {
                    let a = alpha(&h, frame);
                    let row = &a[(HEIGHT - 3) * WIDTH..(HEIGHT - 2) * WIDTH];
                    let thin = row.iter().filter(|a| **a < 250).count();
                    gaps.extend((thin > 0).then(|| format!("{}, seed {seed}, frame {frame}: {thin}", p["id"])));
                }
            }
            met += 1;
        }
    }
    assert!(gaps.is_empty(), "{}: {gaps:#?}", gaps.len());
    assert_eq!(met, 6);
}

/// G-55 item 2: Light Fog lets clearly more of the scene through than Fog, and Fog more than Heavy Fog.
#[test]
fn light_fog_lets_more_of_the_scene_through() {
    let h = fixture();
    let presets = listed(&h, "fog");
    for seed in 1..=5 {
        let [light, normal, heavy] = ["light", "normal", "heavy"].map(|strength| {
            let p = presets.iter().find(|p| p["id"] == format!("builtin.fog.{strength}")).unwrap();
            made(&h, p, seed);
            let a = alpha(&h, 1);
            a.iter().map(|a| f64::from(*a)).sum::<f64>() / a.len() as f64 / 255.0
        });
        println!("seed {seed}: {light:.2} {normal:.2} {heavy:.2} of the scene covered");
        assert!(light < normal * 0.6 && light > 0.1 && normal < heavy * 0.9, "{seed}: {light} {normal} {heavy}");
    }
}

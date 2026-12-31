//! The window's corpus of form 1.12 (`docs/canvas-format.md` §25.5): a Camera view answer with a particle block, in place
//! and in a shadow, the payload of its places and that of its sprites' pictures, written by the kernel. The window's decoders read these files in
//! Vitest (`desktop/src/canvas/particles.test.ts`); this test keeps them the kernel's.
//! `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --features test-hooks --test c73b_window corpus` rewrites them.

use serde_json::{Value, json};

use crate::canonical::{answer, canonical, same};
use crate::common::*;
use crate::support::*;
use crate::swarm::*;

fn file(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/canvas/testdata").join(name)
}

#[test]
fn the_corpus_answer_its_places_and_its_pictures_are_the_kernels() {
    let h = empty();
    let sky = json!({ "background": "darkSkyGradient", "simulationStart": 0, "maxParticles": 6 });
    block(&h, "Flakes", "snow", sky);
    let fx = over(&h, "dropShadow", "Shade", &["Flakes"], json!({ "opacity": 50 }));
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "offset": { "x": 0.5, "y": -0.75 } }));
    over(&h, "colourTransform", "Pale", &["Shade"], json!({ "multAlpha": 0.5 }));
    frame(&h, 3);
    let answer = answer(&h);
    let found = swarms(&answer["scene"]);
    assert_eq!(found.len(), 2);
    let stamps: Vec<String> = found.iter().map(stamp).collect();
    let mut bytes = h.canvas_particles(request(&h, &stamps)).unwrap().to_bytes(1);
    // The opening counts what this process opened.
    bytes[16..24].copy_from_slice(&3u64.to_le_bytes());
    let mut sheet = h.canvas_sprites(sprites_request(&h, &found[0], -3, 40_000)).unwrap().to_bytes(1);
    sheet[16..24].copy_from_slice(&3u64.to_le_bytes());
    if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
        std::fs::write(
            file("scene/valid/camera-1.12-particles.json"),
            serde_json::to_string_pretty(&answer).unwrap() + "\n",
        )
        .unwrap();
        std::fs::write(file("places.ttpp"), &bytes).unwrap();
        std::fs::write(file("sheet.ttsp"), &sheet).unwrap();
        return;
    }
    let kept = std::fs::read_to_string(file("scene/valid/camera-1.12-particles.json")).unwrap();
    let kept: Value = serde_json::from_str(&kept).unwrap();
    same(&canonical(&answer), &canonical(&kept), "camera-1.12-particles.json");
    let (now, then) = (read_sheet(&sheet), read_sheet(&std::fs::read(file("sheet.ttsp")).unwrap()));
    assert_eq!((now.stamp, now.step, now.soft, now.size), (then.stamp, then.step, then.soft, then.size));
    assert_eq!(now.cells, then.cells);
    let texels = now.levels.iter().flatten().zip(then.levels.iter().flatten());
    assert!(texels.clone().count() > 1000 && texels.clone().all(|(a, b)| a.abs_diff(*b) <= 1));
    let (_, _, now) = read(&bytes);
    let (_, _, then) = read(&std::fs::read(file("places.ttpp")).unwrap());
    assert_eq!(now.len(), then.len());
    for ((_, a), (_, b)) in now.iter().zip(&then) {
        let (a, b) = (a.as_ref().unwrap(), b.as_ref().unwrap());
        assert!(a.len() == b.len() && !a.is_empty());
        for (a, b) in a.iter().zip(b) {
            assert_eq!((a.variant, a.alpha), (b.variant, b.alpha));
            let near = |(x, y): (&f32, &f32)| (x - y).abs() <= 1e-4 * (1.0 + x.abs());
            assert!(a.transform.iter().zip(&b.transform).all(near) && near((&a.nearer, &b.nearer)), "{a:?} {b:?}");
        }
    }
}

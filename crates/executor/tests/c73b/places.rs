//! The places of the particles in the Camera view (design note 7 §3; `docs/canvas-format.md` §25.1, §25.2): the final
//! renderer's own, in its order.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{project, solids, square};
use crate::common::*;
use crate::support::*;
use crate::swarm::*;

/// The place in the scene of each particle of the final renderer's list at a frame, back to front.
fn rows(h: &ExecutorHandle, frame: i64) -> Vec<[f64; 16]> {
    let p = json!({ "sceneId": INTRO, "frame": frame, "includeParticles": true });
    let list = ok(h, "fx.renderList.get", p);
    let of = list["items"].as_array().unwrap().iter().filter(|row| row["kind"] == "particles");
    // The block's own row comes first.
    of.skip(1).map(|row| std::array::from_fn(|i| row["worldMatrix"][i].as_f64().unwrap())).collect()
}

/// The sprite's plane, in drawing units, to the output pixels, by the test's own projection; `None` behind the camera.
fn expected(m: &[f64; 16], w: f64, hh: f64) -> Option<[f64; 6]> {
    let at = |x: f64, y: f64| {
        let p: [f64; 3] = std::array::from_fn(|r| m[r * 4] * x + m[r * 4 + 1] * y + m[r * 4 + 3]);
        project(p[0], p[1], p[2], w, hh)
    };
    let (o, a, b) = (at(0.0, 0.0)?, at(1.0, 0.0)?, at(0.0, 1.0)?);
    Some([(a.0 - o.0) / 100.0, (a.1 - o.1) / 100.0, (b.0 - o.0) / 100.0, (b.1 - o.1) / 100.0, o.0, o.1])
}

fn size(h: &ExecutorHandle) -> (f64, f64) {
    let s = scene(h);
    (s["camera"]["size"][0].as_f64().unwrap(), s["camera"]["size"][1].as_f64().unwrap())
}

/// Every type at three frames: each place is the list's, in the list's order, with the snapshot's opacity and variant.
#[test]
fn a_blocks_places_are_the_final_renderers_in_its_order() {
    for ty in ["rain", "snow", "hail", "fog", "cloud", "eruption", "magic", "explosion", "splash", "fire", "celestial"]
    {
        let h = empty();
        let (id, _) = block(&h, "Swarm", ty, json!({ "simulationStart": -10 }));
        lift(&h, "Swarm", "Lift");
        place(&h, "Lift", 0.7, -0.4, -1.5, 25.0);
        let (w, hh) = size(&h);
        for at in [1, 9, 30] {
            frame(&h, at);
            let made = places(&h, &only(&h));
            let rows = rows(&h, at);
            let wanted: Vec<([f64; 6], f64)> = rows.iter().filter_map(|m| Some((expected(m, w, hh)?, m[11]))).collect();
            let list = ok(&h, "fx.particles.get", json!({ "effectId": id, "frame": at, "space": "scene" }));
            let list = list["particles"].as_array().unwrap();
            let seen = |p: &&Value| p["alpha"].as_f64().unwrap() > 0.0;
            assert_eq!(made.len(), list.iter().filter(seen).count(), "{ty} {at}");
            // One whose opacity is 0 is in the list and has no place: the others follow in the list's order.
            let mut left = wanted.iter();
            for (i, p) in made.iter().enumerate() {
                let here = |(m, _): &&([f64; 6], f64)| {
                    (0..6).all(|k| (f64::from(p.transform[k]) - m[k]).abs() <= 2e-3 * (1.0 + m[k].abs() / 1e3))
                };
                let (_, z) = left.find(here).unwrap_or_else(|| panic!("{ty} {at}: place {i} is not the list's next"));
                // How much nearer than the effect's plane, 17.5 fields before the camera.
                let nearer = 17.5 / (16.0 - z);
                assert!((f64::from(p.nearer) - nearer).abs() < 1e-5, "{ty} {at} {i}: {} {nearer}", p.nearer);
            }
            // The same particles, by what the list does not say.
            let mut of: Vec<(u16, u16)> = made.iter().map(|p| (p.variant, p.alpha)).collect();
            let alpha = |p: &Value| (p["alpha"].as_f64().unwrap().min(1.0) * 65_535.0).round() as u16;
            let mut by: Vec<(u16, u16)> =
                list.iter().filter(seen).map(|p| (p["variant"].as_u64().unwrap() as u16, alpha(p))).collect();
            of.sort_unstable();
            by.sort_unstable();
            assert!(of.iter().zip(&by).all(|(a, b)| a.0 == b.0 && a.1.abs_diff(b.1) <= 1), "{ty} {at}");
            assert!(at < 30 || !made.is_empty(), "{ty}: nothing to compare");
        }
    }
}

/// A shatter's places are its pieces', each about its own middle, with the piece as the variant.
#[test]
fn a_shatters_places_are_its_pieces() {
    let h = empty();
    block(&h, "Glass", "shatter", json!({ "maxParticles": 40 }));
    let (w, hh) = size(&h);
    frame(&h, 1);
    let made = places(&h, &only(&h));
    let mut variants: Vec<u16> = made.iter().map(|p| p.variant).collect();
    variants.sort_unstable();
    assert!(made.len() > 10 && variants.windows(2).all(|p| p[0] < p[1]), "{variants:?}");
    frame(&h, 12);
    let later = places(&h, &only(&h));
    let rows = rows(&h, 12);
    assert_eq!(rows.len(), later.len());
    let mut turned = 0;
    for (p, m) in later.iter().zip(&rows) {
        let m = expected(m, w, hh).unwrap();
        assert!(p.transform.iter().zip(m).take(4).all(|(a, b)| (f64::from(*a) - b).abs() < 1e-4));
        // The turn is about the piece's middle, so the plane's origin lies elsewhere.
        turned += usize::from((f64::from(p.transform[4]) - m[4]).abs() > 0.5);
    }
    assert!(turned > later.len() / 2, "{turned} of {}", later.len());
}

/// A shadow's copy is a draw of its own: its places have gone through the shadow, it has no sky, and it names the shadow
/// with the effect's space at the depth of the particle effect.
#[test]
fn a_shadows_copy_has_its_own_places_and_the_same_artwork() {
    let h = empty();
    block(&h, "Flakes", "snow", json!({ "background": "darkSkyGradient", "simulationStart": -20 }));
    let fx = over(&h, "dropShadow", "Shade", &["Flakes"], json!({ "opacity": 50 }));
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "offset": { "x": 0.5, "y": -0.75 } }));
    let found = swarms(&scene(&h));
    let [copy, own] = &found[..] else { panic!("{found:?}") };
    assert_eq!(own["particles"]["background"], json!([[10, 16, 38, 255], [58, 78, 122, 255]]));
    assert!(copy["particles"].get("background").is_none() && own.get("copy").is_none());
    assert_eq!(copy["copy"].as_array().unwrap().len(), 1);
    assert_eq!(copy["copy"][0]["effectId"], json!(fx));
    let (w, hh) = size(&h);
    let plane: [f64; 6] = std::array::from_fn(|i| copy["copy"][0]["plane"][i].as_f64().unwrap());
    let (o, x) = (project(0.0, 0.0, 0.0, w, hh).unwrap(), project(1.0, 0.0, 0.0, w, hh).unwrap());
    assert!((plane[0] - (x.0 - o.0)).abs() < 1e-6 && (plane[4] - o.0).abs() < 1e-6);
    assert_ne!(stamp(copy), stamp(own));
    assert_eq!(artwork(copy), artwork(own));
    let both = ask(&h, &[stamp(own), stamp(copy)]).unwrap();
    let [own, copy] = &both[..] else { panic!() };
    let (own, copy) = (own.1.as_ref().unwrap(), copy.1.as_ref().unwrap());
    assert!(own.len() > 100 && own.len() == copy.len());
    let field = x.0 - o.0;
    for (a, b) in own.iter().zip(copy) {
        assert_eq!((a.transform[0], a.variant, a.alpha, a.nearer), (b.transform[0], b.variant, b.alpha, b.nearer));
        // Nearer to the camera it falls farther: by the same part of a field at its own depth.
        let moved = f64::from(b.transform[4] - a.transform[4]);
        assert!((moved - 0.5 * field * f64::from(a.nearer)).abs() < 1e-2, "{moved} {}", a.nearer);
    }
}

/// In a mask a block keeps its full opacity; elsewhere the display fades what is not selected.
#[test]
fn the_display_fades_a_block_as_it_fades_a_drawing() {
    let h = empty();
    let c = solids(&h, 1);
    square(&h, "Card", 200.0, &c[0].0);
    let (id, _) = block(&h, "Magic", "magic", json!({}));
    let opacity = |h: &ExecutorHandle| only(h)["particles"]["opacity"].as_f64().unwrap();
    assert_eq!(opacity(&h), 1.0);
    let display = |on: bool| {
        ok(&h, "drawAid.selectionDisplay.set", json!({ "boxHighlighting": on }));
    };
    display(false);
    assert!((opacity(&h) - 0.35).abs() < 1e-6);
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [id] }));
    assert_eq!(opacity(&h), 1.0, "selected");
    ok(&h, "edit.selection.set", json!({ "context": "staging", "ids": [] }));
    let clip = over(&h, "clipping", "Cut", &["Card"], json!({}));
    mask(&h, &clip, &["Magic"]);
    assert_eq!(opacity(&h), 1.0, "a mask");
}

/// The stamps say what changed: the places', the artwork's, both or neither.
#[test]
fn a_stamp_changes_with_what_it_stands_for_and_with_nothing_else() {
    let h = empty();
    let c = solids(&h, 1);
    square(&h, "Card", 50.0, &c[0].0);
    let (id, b) = block(&h, "Flakes", "snow", json!({}));
    let both = |h: &ExecutorHandle| {
        let d = only(h);
        (stamp(&d), artwork(&d))
    };
    lift(&h, "Flakes", "Lift");
    let first = both(&h);
    let set = |values: Value| {
        ok(&h, "fx.block.set", json!({ "blockId": b, "values": values }));
    };
    let check = |what: &str, places: bool, art: bool, change: &dyn Fn()| {
        let before = both(&h);
        change();
        let after = both(&h);
        assert_eq!((before.0 != after.0, before.1 != after.1), (places, art), "{what}");
    };
    check("another element", false, false, &|| place(&h, "Card", 1.0, 1.0, 0.0, 0.0));
    check("the sky", false, false, &|| set(json!({ "background": "lightSkyGradient" })));
    check("the frame", true, false, &|| frame(&h, 2));
    check("the seed", true, false, &|| {
        ok(&h, "fx.block.seed.set", json!({ "blockId": b, "seed": 77 }));
    });
    check("a setting", true, false, &|| set(json!({ "areaWidth": 900 })));
    check("a value", true, false, &|| {
        ok(&h, "fx.params.set", json!({ "effectId": id, "frame": 2, "values": { "scale": 60 } }));
    });
    check("its place", true, false, &|| place(&h, "Lift", 1.0, 0.0, 0.0, 0.0));
    check("the set", true, true, &|| set(json!({ "spriteSetId": "builtin.sprites.snow.soft" })));
    // Back to what it was at first, the same stamps: they are of the content.
    for _ in 0..6 {
        ok(&h, "edit.undo", json!({}));
    }
    frame(&h, 1);
    set(json!({ "background": "transparent" }));
    let again = both(&h);
    assert_eq!(first, again);
}

/// Drawings attached to the effect: an edit of one, and of a colour, is the artwork's alone; for a shatter the pieces
/// come from the drawing, so its places change too.
#[test]
fn attached_drawings_are_in_the_artworks_stamp() {
    for (ty, broken) in [("snow", false), ("shatter", true)] {
        let h = empty();
        let c = solids(&h, 2);
        let card = square(&h, "Card", 50.0, &c[0].0);
        let (id, _) = block(&h, "Swarm", ty, json!({}));
        let built_in = only(&h);
        ok(&h, "fx.paramElement.add", json!({ "effectId": id, "slot": "sprites", "elementIds": [card] }));
        let attached = only(&h);
        assert_ne!(artwork(&built_in), artwork(&attached), "{ty}");
        let stroke = json!({ "elementId": card, "frame": 1, "kind": "pencil", "fit": false, "thickness": 4,
            "colourId": c[1].0, "points": [{ "x": -90, "y": 0 }, { "x": 90, "y": 0 }] });
        ok(&h, "draw.stroke.add", stroke);
        let drawn = only(&h);
        assert_ne!(artwork(&attached), artwork(&drawn), "{ty}");
        assert_eq!(stamp(&attached) != stamp(&drawn), broken, "{ty}");
        assert!(!places(&h, &drawn).is_empty(), "{ty}");
    }
}

//! Design note 1 §4.5: Tint Offset (03 §4.5) and Tint Blend (03 §4.6) against hand-computed values at the range ends;
//! `dryRun` equals the commit's `changed`; textures untouched; a seeded property (256 cases): identity at zero.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;

/// A new palette with one style and these solid colours (a default name each time); returns its id.
fn palette_of(h: &ExecutorHandle, colours: &[&str]) -> String {
    let swatches: Vec<Value> = colours.iter().map(|c| json!({ "value": { "rgba": c } })).collect();
    ok(h, "colour.palette.create", json!({ "styles": ["S"], "swatches": swatches }))["paletteId"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn rgba_of(h: &ExecutorHandle, pid: &str) -> Vec<String> {
    palette(h, pid)["swatches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["values"].as_object().unwrap().values().next().unwrap()["rgba"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn rgb_offsets_add_and_saturate_at_the_range_ends() {
    let h = fixture();
    let pid = palette_of(&h, &["#10203040", "#F0E0D0C0"]);
    ok(
        &h,
        "colour.tintOffset.apply",
        json!({ "paletteId": pid, "red": 255, "green": -255, "blue": 16, "alpha": -255 }),
    );
    // 0x10 + 255 saturates at 0xFF; 0x20 − 255 at 0; 0x30 + 16 = 0x40; 0x40 − 255 at 0.
    assert_eq!(rgba_of(&h, &pid), ["#FF004000", "#FF00E000"]);
    assert_eq!(last_label(&h), "Offset Style");
    // Blending scales the offsets: half of +100 on 0x10 is 0x10 + 50 = 0x42.
    let pid = palette_of(&h, &["#10101010"]);
    ok(&h, "colour.tintOffset.apply", json!({ "paletteId": pid, "red": 100, "blending": 50 }));
    assert_eq!(rgba_of(&h, &pid), ["#42101010"]);
}

#[test]
fn hsb_offsets_turn_the_hue_and_ignore_the_rgb_offsets() {
    let h = fixture();
    let pid = palette_of(&h, &["#FF0000FF", "#FFFFFFFF", "#808080FF"]);
    ok(&h, "colour.tintOffset.apply", json!({ "paletteId": pid, "mode": "hsb", "hue": 120, "red": 255 }));
    // Red turned 120° is green; white and grey have no hue to turn.
    assert_eq!(rgba_of(&h, &pid), ["#00FF00FF", "#FFFFFFFF", "#808080FF"]);
    let pid = palette_of(&h, &["#FF0000FF", "#FFFFFFFF", "#808080FF"]);
    ok(&h, "colour.tintOffset.apply", json!({ "paletteId": pid, "mode": "hsb", "hue": -360 }));
    assert_eq!(rgba_of(&h, &pid), ["#FF0000FF", "#FFFFFFFF", "#808080FF"], "a full turn is no change");
    let pid = palette_of(&h, &["#FF0000FF", "#FFFFFFFF", "#808080FF"]);
    ok(&h, "colour.tintOffset.apply", json!({ "paletteId": pid, "mode": "hsb", "brightness": -50 }));
    // Brightness 100 − 50 = 50 % of 255 = 127.5, rounded away from zero to 128; grey (50.2 %) falls to 0.2 % = 1.
    assert_eq!(rgba_of(&h, &pid), ["#800000FF", "#808080FF", "#010101FF"]);
    let pid = palette_of(&h, &["#FF0000FF", "#808080FF"]);
    ok(&h, "colour.tintOffset.apply", json!({ "paletteId": pid, "mode": "hsb", "saturation": -100 }));
    assert_eq!(rgba_of(&h, &pid), ["#FFFFFFFF", "#808080FF"], "no saturation: the brightness as grey");
    let pid = palette_of(&h, &["#808080FF"]);
    ok(&h, "colour.tintOffset.apply", json!({ "paletteId": pid, "mode": "hsb", "saturation": 100 }));
    assert_eq!(rgba_of(&h, &pid), ["#800000FF"], "grey at full saturation takes hue 0");
}

#[test]
fn blend_mixes_towards_the_colour_by_the_percentage() {
    let h = fixture();
    let pid = palette_of(&h, &["#00000000", "#0A141E28"]);
    ok(&h, "colour.tintBlend.apply", json!({ "paletteId": pid, "colour": "#FFFFFFFF", "blending": 50 }));
    // (255 − 0) × 0.5 = 127.5 → 128; 10 + 245 × 0.5 = 132.5 → 133 = 0x85; 20 → 137.5 → 138; 30 → 142.5 → 143;
    // 40 → 147.5 → 148.
    assert_eq!(rgba_of(&h, &pid), ["#80808080", "#858A8F94"]);
    assert_eq!(last_label(&h), "Blend Style");
    let pid = palette_of(&h, &["#0A141E28"]);
    ok(&h, "colour.tintBlend.apply", json!({ "paletteId": pid, "colour": "#C80000FF", "blending": 100 }));
    assert_eq!(rgba_of(&h, &pid), ["#C80000FF"]);
}

#[test]
fn dry_run_answers_the_commits_changes_and_changes_nothing() {
    let h = fixture();
    let night = style_id(&h, MAIN, "Night");
    let params = json!({ "paletteId": MAIN, "mode": "hsb", "hue": 30, "saturation": -20 });
    let mut dry = params.clone();
    dry["dryRun"] = json!(true);
    let before = (colour_state(&h), history(&h));
    let preview = ok(&h, "colour.tintOffset.apply", dry);
    assert_eq!((colour_state(&h), history(&h)), before, "a dry run changes nothing");
    let ev = events(&h, || {
        let commit = ok(&h, "colour.tintOffset.apply", params.clone());
        assert_eq!(commit["changed"], preview["changed"]);
    });
    let ch = named(&ev, "colour.style.changed");
    assert_eq!(ch, [&json!({ "paletteId": palette_id(&h, MAIN), "styleId": night, "change": "tinted" })]);
    // Textures are left as they are.
    let fabric = colour_id(&h, &sw("Fabric"));
    let changed = preview["changed"].as_array().unwrap();
    assert!(!changed.is_empty(), "{preview}");
    assert!(changed.iter().all(|c| c["colourId"] != json!(fabric)));
    let after = palette(&h, MAIN);
    let was = &before.0["palettes"][0];
    assert_eq!(after["swatches"][3]["values"], was["swatches"][3]["values"], "Fabric untouched");
    // Only the target style changed.
    let day = style_id(&h, MAIN, "Day");
    for (a, b) in after["swatches"].as_array().unwrap().iter().zip(was["swatches"].as_array().unwrap()) {
        assert_eq!(a["values"][&day], b["values"][&day]);
    }
}

#[test]
fn offsets_outside_their_ranges_are_refused_at_the_bound_and_one_past() {
    let h = fixture();
    for (k, at, past) in [
        ("red", json!(255), json!(256)),
        ("green", json!(-255), json!(-256)),
        ("alpha", json!(255), json!(256)),
        ("hue", json!(360), json!(360.5)),
        ("saturation", json!(-100), json!(-101)),
        ("brightness", json!(100), json!(100.5)),
        ("blending", json!(100), json!(101)),
    ] {
        let mut p = json!({ "paletteId": MAIN, "dryRun": true });
        p[k] = at;
        ok(&h, "colour.tintOffset.apply", p.clone());
        p[k] = past;
        let e = err(&h, "colour.tintOffset.apply", p);
        assert_ne!(e.code, "internal", "{k}: {e:?}");
    }
    let e = err(&h, "colour.tintBlend.apply", json!({ "paletteId": MAIN, "colour": "#000000FF", "blending": -1 }));
    assert_ne!(e.code, "internal");
}

/// A small deterministic generator (the seed is the case's).
fn lcg(seed: &mut u64) -> u8 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 56) as u8
}

#[test]
fn zero_offsets_and_zero_blending_are_the_identity_over_256_seeded_colours() {
    let h = fixture();
    let mut seed = 0x7137_u64;
    let colours: Vec<String> = (0..256)
        .map(|_| format!("#{:02X}{:02X}{:02X}{:02X}", lcg(&mut seed), lcg(&mut seed), lcg(&mut seed), lcg(&mut seed)))
        .collect();
    let refs: Vec<&str> = colours.iter().map(String::as_str).collect();
    let pid = palette_of(&h, &refs);
    for params in [
        json!({ "paletteId": pid, "dryRun": true }),
        json!({ "paletteId": pid, "mode": "hsb", "dryRun": true }),
        json!({ "paletteId": pid, "red": 200, "blending": 0, "dryRun": true }),
    ] {
        let r = ok(&h, "colour.tintOffset.apply", params.clone());
        for c in r["changed"].as_array().unwrap() {
            assert_eq!(c["before"], c["after"], "{params}");
        }
    }
    let r = ok(
        &h,
        "colour.tintBlend.apply",
        json!({ "paletteId": pid, "colour": "#FF00FFFF", "blending": 0, "dryRun": true }),
    );
    for c in r["changed"].as_array().unwrap() {
        assert_eq!(c["before"], c["after"]);
    }
    // Every result is a valid colour whatever the offset (saturation, not wrap-around).
    let r = ok(
        &h,
        "colour.tintOffset.apply",
        json!({ "paletteId": pid, "mode": "hsb", "hue": 359, "saturation": 100, "brightness": 100, "alpha": 255 }),
    );
    assert!(!r["changed"].as_array().unwrap().is_empty());
    for c in rgba_of(&h, &pid) {
        assert!(c.len() == 9 && c.ends_with("FF"), "{c}");
    }
}

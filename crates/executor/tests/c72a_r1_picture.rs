#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

mod c13_support;

#[global_allocator]
static ALLOC: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;
mod c33_support;
mod common;

use c33_support::{Img, clear, render, square};
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const SCENE: &str = "scene:\"Intro\"";
fn el(n: &str) -> String {
    format!("{SCENE}/element:\"{n}\"")
}
fn fx(h: &ExecutorHandle, ty: &str, name: &str, children: &[&str], p: Value) -> String {
    let ids: Vec<String> = children.iter().map(|n| el(n)).collect();
    ok(
        h,
        "fx.create",
        json!({"type":ty,"name":name,"sceneId":SCENE,"childIds":ids,"startFrame":1,"duration":60,"params":p}),
    )["effectIds"][0]
        .as_str()
        .unwrap()
        .to_owned()
}
fn scene() -> ExecutorHandle {
    let h = fixture();
    clear(&h);
    h
}
fn paint(h: &ExecutorHandle, n: &str, half: f64, rgba: &str) -> String {
    let pal = first(h, "palette");
    let c = ok(h, "colour.swatch.create", json!({"paletteId":pal,"name":n,"kind":"solid","value":{"rgba":rgba}}));
    square(h, n, half, c["colourId"].as_str().unwrap())
}
fn shot(h: &ExecutorHandle, f: i64, w: u32) -> Img {
    if w > 2048 {
        let path = c13_support::tmp().join("frame.png");
        let result = ok(
            h,
            "render.frame.run",
            json!({"sceneId":SCENE,"frame":f,"width":w,"height":w*9/16,"background":"transparent","output":"file","path":path}),
        );
        let png = std::fs::read(path).unwrap();
        let (width, height, rgba) = tt_render::decode_png(&png, 8192).unwrap();
        return Img { w: u32::from(width), h: u32::from(height), rgba, png, result };
    }
    render(h, json!({"sceneId":SCENE,"frame":f,"width":w,"height":w*9/16,"background":"transparent"}))
}
fn at(img: &Img, x: f64, y: f64) -> [u8; 4] {
    img.at((f64::from(img.w) * (0.5 + x / 12.0)) as u32, (f64::from(img.h) / 2.0 - y * f64::from(img.w) / 12.0) as u32)
}
fn near(g: [u8; 4], e: [u8; 4]) {
    for i in 0..4 {
        if e[3] != 0 || i == 3 {
            assert!(g[i].abs_diff(e[i]) <= 2, "actual {g:?}, expected {e:?}");
        }
    }
}
fn mask(h: &ExecutorHandle, id: &str, ids: &[&str]) {
    let ids: Vec<String> = ids.iter().map(|n| el(n)).collect();
    ok(h, "fx.paramElement.add", json!({"effectId":id,"slot":"mask","elementIds":ids}));
}
fn set(h: &ExecutorHandle, id: &str, p: Value) {
    ok(h, "fx.params.set", json!({"effectId":id,"values":p}));
}
fn move_by(h: &ExecutorHandle, id: &str, p: Value) {
    ok(h, "anim.transform.set", json!({"nodeIds":[id],"target":"static","position":p}));
}

#[test]
fn case01_straight_colour_formula() {
    let transforms = [
        ([0.5, 0.75, 0.25, 1.0], [0, 0, 0, 0]),
        ([1.0; 4], [-70, -30, -10, 0]),
        ([1.0; 4], [255, 200, 100, 0]),
        ([1.0, 1.0, 1.0, 0.5], [0; 4]),
        ([1.0; 4], [0, 0, 0, 255]),
        ([0.3, 0.6, 0.9, 1.0], [23, -10, 60, 0]),
    ];
    for flatten in [false, true] {
        for alpha in [255, 128] {
            for (m, a) in transforms {
                let h = scene();
                paint(&h, "Chip", 100.0, &format!("#804020{alpha:02X}"));
                fx(
                    &h,
                    "colourTransform",
                    "Tint",
                    &["Chip"],
                    json!({"flatten":flatten,"multRed":m[0],"multGreen":m[1],"multBlue":m[2],"multAlpha":m[3],"addRed":a[0],"addGreen":a[1],"addBlue":a[2],"addAlpha":a[3]}),
                );
                let input = [128.0, 64.0, 32.0, f64::from(alpha)];
                let expected =
                    std::array::from_fn(|i| (input[i] * m[i] + f64::from(a[i])).clamp(0.0, 255.0).round() as u8);
                let img = shot(&h, 1, 320);
                near(at(&img, 0.0, 0.0), expected);
                near(at(&img, 3.0, 0.0), [0; 4]);
            }
        }
    }
}

#[test]
fn case02_flatten_overlap() {
    for flatten in [false, true] {
        let h = scene();
        paint(&h, "Back", 150.0, "#FF0000FF");
        paint(&h, "Front", 60.0, "#0000FFFF");
        fx(&h, "colourTransform", "Tint", &["Front", "Back"], json!({"flatten":flatten,"multAlpha":0.5}));
        let img = shot(&h, 1, 320);
        near(at(&img, 0.0, 0.0), if flatten { [0, 0, 255, 128] } else { [85, 0, 170, 191] });
        near(at(&img, 1.0, 0.0), [255, 0, 0, 128]);
    }
}

#[test]
fn case03_nested_no_intermediate_clamp() {
    let h = scene();
    paint(&h, "Chip", 100.0, "#804020FF");
    let inner = fx(&h, "colourTransform", "Inner", &["Chip"], json!({"addRed":200}));
    fx(&h, "colourTransform", "Outer", &["Inner"], json!({"multRed":0.5,"addRed":-10}));
    near(at(&shot(&h, 1, 320), 0.0, 0.0), [154, 64, 32, 255]);
    let d = ok(&h, "fx.params.get", json!({"effectId":inner,"frame":1}))["derived"].clone();
    assert_eq!(d["mult"], json!([0.5, 1.0, 1.0, 1.0]));
    assert_eq!(d["add"], json!([90.0, 0.0, 0.0, 0.0]));
}

#[test]
fn case04_clip_coverage_and_empty() {
    let h = scene();
    paint(&h, "Ink", 180.0, "#FF0000FF");
    paint(&h, "Matte", 60.0, "#0000FF80");
    let cut = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    ok(&h, "element.visibility.set", json!({"elementIds":[el("Matte")],"scope":"scene","visible":false}));
    near(at(&shot(&h, 1, 320), 0.0, 0.0), [0; 4]);
    mask(&h, &cut, &["Matte"]);
    ok(&h, "element.visibility.set", json!({"elementIds":[el("Matte")],"scope":"scene","visible":true}));
    let img = shot(&h, 1, 320);
    near(at(&img, 0.0, 0.0), [255, 0, 0, 128]);
    near(at(&img, 1.2, 0.0), [0; 4]);
    set(&h, &cut, json!({"inverted":true}));
    let img = shot(&h, 1, 320);
    near(at(&img, 0.0, 0.0), [255, 0, 0, 127]);
    near(at(&img, 1.2, 0.0), [255, 0, 0, 255]);
    ok(&h, "element.visibility.set", json!({"elementIds":[el("Matte")],"scope":"scene","visible":false}));
    near(at(&shot(&h, 1, 320), 0.0, 0.0), [255, 0, 0, 255]);
}

#[test]
fn case05_clip_colour_applied_once() {
    let h = scene();
    paint(&h, "Ink", 180.0, "#FF0000FF");
    paint(&h, "Matte", 60.0, "#0000FFFF");
    let cut = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &cut, &["Matte"]);
    fx(&h, "colourTransform", "Tint", &["Cut"], json!({"multAlpha":0.5}));
    let img = shot(&h, 1, 320);
    near(at(&img, 0.0, 0.0), [255, 0, 0, 128]);
    near(at(&img, 1.0, 0.0), [0; 4]);
}

#[test]
fn case11_blur_size_independence_g29() {
    for radial in [true, false] {
        let h = scene();
        paint(&h, "Chip", 200.0, "#FFFFFFFF");
        let id = fx(&h, "blur", "ReviewBlur", &["Chip"], json!({"radius":100,"radial":radial,"angle":0}));
        // The fixture's scene output is 1920 x 1080. Twice output must use a 200 pixel kernel.
        let imgs = [shot(&h, 1, 960), shot(&h, 1, 1920), shot(&h, 1, 3840)];
        // Sample the same field positions on the broad vertical edge, far from corners.
        // 3 percent of full scale = 7.65 alpha levels. Nearest-pixel centres differ at most 1/80 field.
        for x in [1.5, 1.7, 1.9, 2.1, 2.3, 2.5] {
            let a = at(&imgs[1], x, 0.0)[3];
            for img in [&imgs[0], &imgs[2]] {
                let b = at(img, x, 0.0)[3];
                assert!(a.abs_diff(b) <= 7, "radial={radial} x={x}: {a} vs {b}");
            }
        }
        set(&h, &id, json!({"radius":50}));
        let capped = shot(&h, 1, 3840);
        let difference = [1.5, 1.7, 1.9, 2.1, 2.3, 2.5]
            .into_iter()
            .map(|x| at(&imgs[2], x, 0.0)[3].abs_diff(at(&capped, x, 0.0)[3]))
            .max()
            .unwrap();
        assert!(
            difference > 28,
            "the old 100-pixel cap must fail this oracle: radial={radial}, difference={difference}"
        );
    }
}

fn peg(h: &ExecutorHandle, n: &str, child: &str, x: f64, y: f64) -> String {
    let id = ok(h, "element.create", json!({"type":"peg","name":n,"sceneId":SCENE}))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    ok(h, "element.parent.set", json!({"elementIds":[child],"parentId":id}));
    move_by(h, &id, json!({"x":x,"y":y}));
    id
}

#[test]
fn case06_mask_pegs_and_shake() {
    let h = scene();
    paint(&h, "Ink", 300.0, "#FF0000FF");
    let matte = paint(&h, "Matte", 50.0, "#0000FFFF");
    peg(&h, "MaskPeg", &matte, 1.0, 0.0);
    let cut = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &cut, &["MaskPeg"]);
    peg(&h, "WholePeg", &cut, 1.0, 0.0);
    let img = shot(&h, 1, 480);
    near(at(&img, 2.0, 0.0), [255, 0, 0, 255]);
    near(at(&img, 0.0, 0.0), [0; 4]);
    fx(&h, "shake", "Jolt", &["WholePeg"], json!({"axis":"x","amplitude":1,"waveTime":4,"decayHalfLifeFrames":6}));
    let dx = 0.5_f64.powf(1.0 / 6.0);
    let img = shot(&h, 2, 480);
    near(at(&img, 2.0 + dx, 0.0), [255, 0, 0, 255]);
    near(at(&img, 2.0, 0.0), [0; 4]);
    fx(&h, "shake", "MaskJolt", &["MaskPeg"], json!({"axis":"y","amplitude":1,"waveTime":4}));
    let img = shot(&h, 1, 480);
    near(at(&img, 2.0, 1.0), [255, 0, 0, 255]);
    near(at(&img, 2.0, 0.0), [0; 4]);
}

#[test]
fn case07_shadow_flat_alpha_and_nested() {
    let h = scene();
    paint(&h, "Back", 100.0, "#FF0000FF");
    paint(&h, "Front", 50.0, "#00FF00FF");
    let s = fx(
        &h,
        "dropShadow",
        "Shade",
        &["Front", "Back"],
        json!({"colour":"#20408001","opacity":40,"hideElements":true}),
    );
    let img = shot(&h, 1, 480);
    near(at(&img, 0.2, -0.2), [32, 64, 128, 102]);
    near(at(&img, 0.95, -0.95), [32, 64, 128, 102]);
    near(at(&img, -0.95, 0.95), [0; 4]);
    set(&h, &s, json!({"hideElements":false}));
    near(at(&shot(&h, 1, 480), 0.0, 0.0), [0, 255, 0, 255]);
    let h = scene();
    paint(&h, "Ink", 100.0, "#FFFFFFFF");
    fx(&h, "colourTransform", "Half", &["Ink"], json!({"multAlpha":0.5}));
    fx(&h, "dropShadow", "Shade", &["Half"], json!({"hideElements":true,"opacity":50}));
    near(at(&shot(&h, 1, 480), 0.2, -0.2), [0, 0, 0, 64]);
    fx(&h, "dropShadow", "Again", &["Shade"], json!({"hideElements":true,"opacity":50}));
    near(at(&shot(&h, 1, 480), 0.4, -0.4), [0, 0, 0, 32]);
}

#[test]
fn case08_shadow_parent_modes_through_peg() {
    for mode in ["drawingsOnly", "shadowOnly", "drawingsAndShadow"] {
        let h = scene();
        let ink = paint(&h, "Ink", 50.0, "#0000FFFF");
        fx(&h, "colourTransform", "Below", &["Ink"], json!({"multBlue":0,"addGreen":255}));
        let shade =
            fx(&h, "dropShadow", "Shade", &["Below"], json!({"colour":"#0000FFFF","parentColourTransformMode":mode}));
        ok(&h, "fx.dropShadow.transform.set", json!({"effectId":shade,"offset":{"x":2,"y":0}}));
        peg(&h, "Between", &shade, 0.0, 0.0);
        fx(&h, "colourTransform", "Above", &["Between"], json!({"multGreen":0,"multBlue":0,"addRed":255}));
        let img = shot(&h, 1, 480);
        near(at(&img, 0.0, 0.0), if mode == "shadowOnly" { [0, 255, 0, 255] } else { [255, 0, 0, 255] });
        near(at(&img, 2.0, 0.0), if mode == "drawingsOnly" { [0, 0, 255, 128] } else { [255, 0, 0, 128] });
        assert!(!ink.is_empty());
    }
}

#[test]
fn case09_shadow_local_transform() {
    for (rotation, scale, inside, outside) in [(90, 1.0, (0.2, 0.2), (0.2, -0.2)), (0, 2.0, (0.4, -0.4), (-0.4, 0.4))] {
        let h = scene();
        paint(&h, "Ink", 12.0, "#FFFFFFFF");
        let s = fx(&h, "dropShadow", "Shade", &["Ink"], json!({"hideElements":true}));
        let p = peg(&h, "Peggy", &s, 0.0, 0.0);
        ok(
            &h,
            "anim.transform.set",
            json!({"nodeIds":[p],"target":"static","rotation":rotation,"scale":{"x":scale,"y":scale}}),
        );
        let img = shot(&h, 1, 960);
        near(at(&img, inside.0, inside.1), [0, 0, 0, 128]);
        near(at(&img, outside.0, outside.1), [0; 4]);
    }
}

#[test]
fn case10_blur_energy_direction_and_offscreen() {
    let h = scene();
    paint(&h, "Ink", 100.0, "#FFFFFFFF");
    let plain = shot(&h, 1, 480);
    let b = fx(&h, "blur", "ReviewBlur", &["Ink"], json!({"radius":0}));
    assert_eq!(plain.rgba, shot(&h, 1, 480).rgba);
    set(&h, &b, json!({"radius":100}));
    let img = shot(&h, 1, 480);
    let sum = |im: &Img| im.rgba.as_chunks::<4>().0.iter().map(|p| u64::from(p[3])).sum::<u64>();
    assert!((sum(&img) as f64 / sum(&plain) as f64 - 1.0).abs() < 0.01);
    for d in [40, 44, 48, 52] {
        let a = img.at(240 + d, 135)[3];
        let b = img.at(240, 135 + d)[3];
        assert!(a.abs_diff(b) <= 2, "radial symmetry {d}: {a} vs {b}");
    }
    for angle in [0, 90, 45] {
        set(&h, &b, json!({"radial":false,"angle":angle}));
        let img = shot(&h, 1, 480);
        let (inside, outside) = match angle {
            0 => ((1.1, 0.0), (0.0, 1.2)),
            90 => ((0.0, 1.1), (1.2, 0.0)),
            _ => ((1.05, 1.05), (1.05, -1.05)),
        };
        assert!(at(&img, inside.0, inside.1)[3] > 0, "angle {angle}");
        near(at(&img, outside.0, outside.1), [0; 4]);
    }
    move_by(&h, &el("Ink"), json!({"x":7.1,"y":0}));
    set(&h, &b, json!({"radial":true}));
    assert!(at(&shot(&h, 1, 480), 5.95, 0.0)[3] > 0);
}

#[test]
fn case12_shake_formula_axes_keyframes_and_loops() {
    for axis in ["x", "y", "xy", "z", "xyz"] {
        for keys in [vec![], vec![(1, 2.0), (11, 1.0), (23, 3.0)], vec![(8, 2.0)]] {
            let h = scene();
            let id =
                fx(&h, "shake", "Jolt", &[], json!({"axis":axis,"amplitude":2,"waveTime":9,"decayHalfLifeFrames":7}));
            ok(&h, "fx.timing.set", json!({"effectId":id,"duration":30,"loops":2}));
            for (f, a) in &keys {
                ok(&h, "fx.keyframe.add", json!({"effectId":id,"frame":f,"values":{"amplitude":a}}));
            }
            let r = ok(&h, "fx.shake.displacement.get", json!({"effectId":id,"startFrame":1,"endFrame":60}));
            for sample in r["samples"].as_array().unwrap() {
                let local = (sample["frame"].as_i64().unwrap() - 1) % 30 + 1;
                let (k, a) = keys.iter().rev().find(|(k, _)| *k <= local).copied().unwrap_or((1, 2.0));
                let dt = (local - k) as f64;
                for (name, enabled, phase) in [
                    ("dx", axis.contains('x'), 0.0),
                    ("dy", axis.contains('y'), std::f64::consts::FRAC_PI_2),
                    ("dz", axis.contains('z'), std::f64::consts::FRAC_PI_4),
                ] {
                    let expected = if enabled {
                        a * 0.5_f64.powf(dt / 7.0) * (std::f64::consts::TAU * dt / 9.0 + phase).sin()
                    } else {
                        0.0
                    };
                    let actual = sample[name].as_f64().unwrap();
                    assert!(
                        (actual - expected).abs() < 1e-8,
                        "{axis} {keys:?} frame {local} {name}: {actual} vs {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn case13_spans_plain_outside() {
    let h = scene();
    paint(&h, "Ink", 100.0, "#FF0000FF");
    paint(&h, "Matte", 50.0, "#0000FFFF");
    let c = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &c, &["Matte"]);
    ok(&h, "fx.timing.set", json!({"effectId":c,"startFrame":5,"duration":4,"loops":2}));
    for (f, inside) in [(4, false), (5, true), (12, true), (13, false)] {
        let img = shot(&h, f, 480);
        near(at(&img, 0.8, 0.0), if inside { [0; 4] } else { [255, 0, 0, 255] });
        near(at(&img, 0.0, 0.0), [255, 0, 0, 255]);
    }
}

#[test]
fn case15_switch_final_bytes_and_undo() {
    let h = scene();
    paint(&h, "Ink", 100.0, "#FF0000FF");
    paint(&h, "Matte", 50.0, "#0000FFFF");
    let plain = shot(&h, 1, 480);
    let c = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &c, &["Matte"]);
    let final_before = shot(&h, 1, 480);
    let pos = ok(&h, "edit.history.get", json!({"limit":1}))["position"].clone();
    ok(&h, "fx.allEffects.set", json!({"enabled":false}));
    assert_eq!(pos, ok(&h, "edit.history.get", json!({"limit":1}))["position"]);
    assert_eq!(final_before.png, shot(&h, 1, 480).png);
    let draft = render(
        &h,
        json!({"sceneId":SCENE,"frame":1,"width":480,"height":270,"background":"transparent","quality":"draft"}),
    );
    assert_eq!(plain.png, draft.png);
}

#[test]
fn case16_scopes_and_own_matrix() {
    let h = scene();
    let ink = paint(&h, "Ink", 100.0, "#FF0000FF");
    paint(&h, "Matte", 200.0, "#FFFFFFFF");
    let cut = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &cut, &["Matte"]);
    let second = paint(&h, "Marker", 20.0, "#FF0000FF");
    ok(&h, "element.parent.set", json!({"elementIds":[second],"parentId":cut}));
    move_by(&h, &second, json!({"x":-0.75,"y":0.5}));
    fx(&h, "blur", "ReviewBlur", &["Cut"], json!({"radius":4}));
    fx(&h, "dropShadow", "Shade", &["ReviewBlur"], json!({}));
    fx(&h, "colourTransform", "Tint", &["Shade"], json!({"flatten":true}));
    let j = fx(&h, "shake", "Jolt", &["Tint"], json!({"axis":"x","waveTime":4,"amplitude":1,"decayHalfLifeFrames":6}));
    move_by(&h, &ink, json!({"x":0.75,"y":-0.5}));
    let rows = ok(&h, "fx.renderList.get", json!({"sceneId":SCENE,"frame":2}))["items"].as_array().unwrap().clone();
    let mut stack = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["order"], i);
        match row["kind"].as_str().unwrap() {
            "scopeBegin" => stack.push(row["effectId"].clone()),
            "scopeEnd" => assert_eq!(stack.pop().unwrap(), row["effectId"]),
            _ => {}
        }
    }
    assert!(stack.is_empty());
    let matte = ok(&h, "element.get", json!({"elementId":el("Matte")}))["id"].clone();
    for (id, x, y) in [(json!(ink), 0.75, -0.5), (json!(second), -0.75, 0.5), (matte, 0.0, 0.0)] {
        let row = rows.iter().rev().find(|r| r["elementId"] == id).unwrap();
        let expected =
            [1.0, 0.0, 0.0, x + 0.5_f64.powf(1.0 / 6.0), 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        for (got, want) in row["worldMatrix"].as_array().unwrap().iter().zip(expected) {
            assert!((got.as_f64().unwrap() - want).abs() < 1e-8);
        }
        assert_eq!(row["colourTransform"], json!({"mult":[1.0,1.0,1.0,1.0],"add":[0.0,0.0,0.0,0.0]}));
    }
    let hidden = ok(&h, "element.get", json!({"elementId":el("Background")}))["id"].clone();
    assert!(!rows.iter().any(|r| r["elementId"] == hidden));
    let row = rows.iter().rev().find(|r| r["elementId"] == ink).unwrap();
    assert!((row["worldMatrix"][3].as_f64().unwrap() - 0.75 - 0.5_f64.powf(1.0 / 6.0)).abs() < 1e-8);
    assert_eq!(row["worldMatrix"][7], -0.5);
    assert!(!j.is_empty());
}

#[test]
fn case17_hit_clip_shake_and_zero_alpha() {
    let h = scene();
    let ink = paint(&h, "Ink", 100.0, "#FF0000FF");
    paint(&h, "Matte", 50.0, "#FFFFFFFF");
    let c = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &c, &["Matte"]);
    let hits = |f, x, y| {
        ok(&h, "inspect.hitTest", json!({"space":"scene","point":{"x":x,"y":y},"sceneId":SCENE,"frame":f}))["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["elementId"] == ink)
    };
    assert!(hits(1, 0.0, 0.0));
    assert!(!hits(1, 0.8, 0.0));
    set(&h, &c, json!({"inverted":true}));
    assert!(!hits(1, 0.0, 0.0));
    assert!(hits(1, 0.8, 0.0));
    fx(&h, "shake", "Jolt", &["Cut"], json!({"axis":"x","amplitude":3,"waveTime":4,"decayHalfLifeFrames":6}));
    let dx = 3.0 * 0.5_f64.powf(1.0 / 6.0);
    assert!(hits(2, dx + 0.8, 0.0));
    assert!(!hits(2, 0.8, 0.0));
    fx(&h, "colourTransform", "Gone", &["Jolt"], json!({"multAlpha":0}));
    assert!(!hits(2, dx + 0.8, 0.0));
}

#[test]
fn case18_repeated_render_bytes() {
    let h = scene();
    paint(&h, "Ink", 100.0, "#FF8040FF");
    paint(&h, "Matte", 200.0, "#FFFFFFFF");
    let c = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &c, &["Matte"]);
    fx(&h, "blur", "ReviewBlur", &["Cut"], json!({"radius":12}));
    fx(&h, "dropShadow", "Shade", &["ReviewBlur"], json!({}));
    fx(&h, "colourTransform", "Tint", &["Shade"], json!({"flatten":true,"multAlpha":0.7}));
    fx(&h, "shake", "Jolt", &["Tint"], json!({"amplitude":1}));
    let before = shot(&h, 3, 320).png;
    assert_eq!(before, shot(&h, 3, 320).png);
    shot(&h, 12, 320);
    shot(&h, 1, 320);
    assert_eq!(before, shot(&h, 3, 320).png);
    let doc = h.snapshot().unwrap().unwrap();
    let other = tt_executor::ExecutorHandle::spawn(tt_executor::ExecutorConfig::default()).unwrap();
    let env = other.open_document(doc, None, false);
    assert!(env.is_ok(), "{env:?}");
    assert_eq!(before, shot(&other, 3, 320).png);
    let dir = c13_support::tmp();
    let path = dir.join("Repeat.animpkg");
    c13_support::job_ok(&h, "project.saveAs", json!({"path":path}));
    drop(h);
    let reopened = c13_support::spawn(&dir);
    c13_support::job_ok(&reopened, "project.open", json!({"path":path}));
    assert_eq!(before, shot(&reopened, 3, 320).png);
}

#[test]
fn case14_same_z_order_and_scope_depth() {
    let h = scene();
    paint(&h, "Back", 100.0, "#FF0000FF");
    paint(&h, "MiddleA", 100.0, "#00FF00FF");
    paint(&h, "MiddleB", 100.0, "#0000FFFF");
    paint(&h, "Front", 100.0, "#FFFF00FF");
    let f = fx(&h, "colourTransform", "Pair", &["MiddleB", "MiddleA"], json!({}));
    let plain = shot(&h, 1, 320);
    near(at(&plain, 0.0, 0.0), [255, 255, 0, 255]);
    set(&h, &f, json!({"flatten":true}));
    near(at(&shot(&h, 1, 320), 0.0, 0.0), [255, 255, 0, 255]);
    move_by(&h, &el("MiddleA"), json!({"z":5}));
    fx(&h, "blur", "GroupBlur", &["Pair"], json!({"radius":0}));
    move_by(&h, &el("Front"), json!({"z":1}));
    near(at(&shot(&h, 1, 320), 0.0, 0.0), [255, 255, 0, 255]);
}

#[test]
fn case11_shadow_and_shake_size_independence() {
    for ty in ["dropShadow", "shake"] {
        let h = scene();
        paint(&h, "Ink", 100.0, "#FF0000FF");
        fx(
            &h,
            ty,
            "Look",
            &["Ink"],
            if ty == "shake" { json!({"axis":"x","amplitude":2,"waveTime":4}) } else { json!({"hideElements":true}) },
        );
        let imgs = [shot(&h, 2, 960), shot(&h, 2, 1920), shot(&h, 2, 3840)];
        for (x, y) in [(0.0, 0.0), (1.7, 0.0), (2.5, 0.0), (0.0, -0.8), (0.0, -1.5)] {
            let a = at(&imgs[1], x, y);
            for img in [&imgs[0], &imgs[2]] {
                near(at(img, x, y), a);
            }
        }
    }
}

#[test]
fn case12_shake_render_and_z_size() {
    let h = scene();
    paint(&h, "Ink", 60.0, "#FF0000FF");
    let f = fx(&h, "shake", "Jolt", &["Ink"], json!({"axis":"x","amplitude":3,"waveTime":4,"decayHalfLifeFrames":6}));
    let dx = 3.0 * 0.5_f64.powf(1.0 / 6.0);
    let img = shot(&h, 2, 480);
    near(at(&img, dx, 0.0), [255, 0, 0, 255]);
    near(at(&img, 0.0, 0.0), [0; 4]);
    set(&h, &f, json!({"axis":"z","amplitude":8}));
    let img = shot(&h, 1, 480);
    let z = 8.0 * std::f64::consts::FRAC_1_SQRT_2;
    let edge = 0.6 * 16.0 / (16.0 - z);
    assert!(edge > 0.9);
    near(at(&img, 0.8, 0.0), [255, 0, 0, 255]);
    near(at(&img, 1.1, 0.0), [0; 4]);
}

#[test]
fn case19_twelve_shadows_bounded() {
    let h = scene();
    paint(&h, "Ink", 20.0, "#FFFFFFFF");
    let mut inner = "Ink".to_owned();
    for i in 1..=12 {
        let n = format!("Shade{i}");
        fx(&h, "dropShadow", &n, &[&inner], json!({}));
        inner = n;
    }
    let region = stats_alloc::Region::new(ALLOC);
    let start = std::time::Instant::now();
    let env = run(&h, "render.frame.run", json!({"sceneId":SCENE,"frame":1,"width":96,"height":54}));
    assert!(start.elapsed().as_secs() < 60);
    let memory = region.change();
    // Cumulative allocations upper-bound retained Rust heap from this render, even if nothing were freed.
    assert!(memory.bytes_allocated < 4_000_000_000, "{memory:?}");
    println!("twelve shadows: {:?}, {} cumulative allocated bytes", start.elapsed(), memory.bytes_allocated);
    assert!(env.is_ok() || env.error.as_ref().is_some_and(|e| e.code == "limit.exceeded"), "{env:?}");
}

#[test]
fn case04_empty_exposure_and_mask_union_observation() {
    let h = scene();
    paint(&h, "Ink", 150.0, "#FF0000FF");
    paint(&h, "MatteA", 80.0, "#0000FF80");
    paint(&h, "MatteB", 80.0, "#00FF0080");
    let cut = fx(&h, "clipping", "Cut", &["Ink"], json!({}));
    mask(&h, &cut, &["MatteA", "MatteB"]);
    // "Union" alone does not decide max-alpha versus source-over for translucent overlap.
    println!("two coincident 128-alpha masks: {:?}", at(&shot(&h, 1, 480), 0.0, 0.0));
    for n in ["MatteA", "MatteB"] {
        ok(&h, "xsheet.exposures.set", json!({"columns":[{"elementId":el(n),"from":2,"to":2,"exposures":[]}]}));
    }
    near(at(&shot(&h, 2, 480), 0.0, 0.0), [0; 4]);
    set(&h, &cut, json!({"inverted":true}));
    near(at(&shot(&h, 2, 480), 0.0, 0.0), [255, 0, 0, 255]);
}

#[test]
fn case15_range_final_and_switch_restart() {
    let dir = c13_support::tmp();
    let h = c13_support::spawn(&dir);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    clear(&h);
    paint(&h, "Ink", 100.0, "#FF0000FF");
    fx(&h, "colourTransform", "Pale", &["Ink"], json!({"multAlpha":0.5}));
    let a = c13_support::tmp();
    let before = c13_support::job_ok(
        &h,
        "render.range.run",
        json!({"from":1,"to":2,"scale":0.1,"directory":a,"quality":"final"}),
    );
    ok(&h, "fx.allEffects.set", json!({"enabled":false}));
    let b = c13_support::tmp();
    let after = c13_support::job_ok(
        &h,
        "render.range.run",
        json!({"from":1,"to":2,"scale":0.1,"directory":b,"quality":"final"}),
    );
    for (p, q) in before["files"].as_array().unwrap().iter().zip(after["files"].as_array().unwrap()) {
        if p["role"] == "frame" {
            assert_eq!(
                std::fs::read(p["path"].as_str().unwrap()).unwrap(),
                std::fs::read(q["path"].as_str().unwrap()).unwrap()
            );
        }
    }
    drop(h);
    let h = c13_support::spawn(&dir);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    assert_eq!(ok(&h, "fx.allEffects.get", json!({}))["enabled"], false);
}

#[test]
fn case15_skeleton_deformation_survives_switch() {
    let h = scene();
    c33_support::skinned(&h);
    let on = shot(&h, 1, 480);
    ok(&h, "fx.allEffects.set", json!({"enabled":false}));
    let off = render(
        &h,
        json!({"sceneId":SCENE,"frame":1,"width":480,"height":270,"background":"transparent","quality":"draft"}),
    );
    assert_eq!(on.png, off.png);
}

#[test]
fn case19_scope_depth_refusal() {
    let h = scene();
    paint(&h, "Ink", 100.0, "#FFFFFFFF");
    let mut inner = "Ink".to_owned();
    for i in 1..=32 {
        let n = format!("Layer{i}");
        fx(&h, "colourTransform", &n, &[&inner], json!({"flatten":true}));
        inner = n;
    }
    shot(&h, 1, 96);
    fx(&h, "colourTransform", "Layer33", &[&inner], json!({"flatten":true}));
    let e = err(&h, "render.frame.run", json!({"sceneId":SCENE,"frame":1,"width":96,"height":54}));
    assert_eq!(e.code, "limit.exceeded");
    assert_eq!(e.details["limit"], "effectNesting");
    assert!(e.details["effectId"].is_string());
}

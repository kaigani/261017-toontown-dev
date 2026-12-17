//! The window's corpus of form 1.11 (`docs/canvas-format.md` §24.4): Camera view answers with effects, written by the
//! kernel. The window's decoder reads these files in Vitest (`desktop/src/canvas/sceneDraws.test.ts`); this test keeps them
//! the kernel's answers. `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --test c72b_window corpus` rewrites them.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{clear, project, solids, square};
use crate::common::*;
use crate::support::*;

fn file(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/canvas/testdata/scene/valid").join(name)
}

/// The answer as the shell sends it (desktop/src-tauri/src/ipc.rs `window_value`): planed, uncut, numbered.
fn answer(h: &ExecutorHandle) -> Value {
    let (built, _) = h.canvas_scene_numbered("cameraView").unwrap();
    let mut answer = json!({ "generation": 1, "scene": built });
    tt_executor::canvas::plane_answer(&mut answer["scene"]);
    tt_executor::canvas::cut_answer(&mut answer["scene"], None);
    answer["scene"]["buildSeq"] = json!(1);
    answer
}

/// Ids are minted a run: each is named by its kind and its place among the ones seen. Stamps hash what they stand for,
/// ids included.
fn canonical(v: &Value) -> Value {
    fn walk(v: &mut Value, seen: &mut BTreeMap<String, String>) {
        match v {
            Value::String(s) if s.len() > 20 && s.as_bytes().get(2) == Some(&b'_') => {
                let n = seen.len();
                *s = seen.entry(s.clone()).or_insert_with(|| format!("{}{n}", &s[..3])).clone();
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, seen)),
            Value::Object(o) => {
                for k in ["paletteStamp", "stamp", "segmentsStamp", "pose", "rev", "documentRev"] {
                    o.remove(k);
                }
                o.remove("colours");
                o.values_mut().for_each(|x| walk(x, seen));
            }
            _ => {}
        }
    }
    let mut v = v.clone();
    walk(&mut v, &mut BTreeMap::new());
    v
}

pub(crate) fn keeps(h: &ExecutorHandle, name: &str) {
    let now = answer(h);
    if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
        std::fs::write(file(name), serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
        return;
    }
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(file(name)).unwrap()).unwrap();
    same(&canonical(&now), &canonical(&kept), name);
}

/// Equal, numbers within a billionth.
pub(crate) fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{at}: {x} {y}");
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().for_each(|(i, (x, y))| same(x, y, &format!("{at}/{i}")));
        }
        (Value::Object(x), Value::Object(y)) if x.keys().eq(y.keys()) => {
            x.iter().for_each(|(k, v)| same(v, &y[k], &format!("{at}/{k}")));
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

/// Every scope, nested, with a mask, an inverted clip, copies through two shadows and a colour without a picture.
#[test]
fn the_corpus_answer_with_every_effect_is_the_kernels() {
    let h = squares();
    let c = solids(&h, 1);
    square(&h, "Mid", 80.0, &c[0].0);
    place(&h, "Low", 0.0, 0.5, -1.0, 0.0);
    over(&h, "dropShadow", "Inner", &["Low"], json!({ "opacity": 60, "colour": "#102030" }));
    let cut = over(&h, "clipping", "Cut", &["Inner"], json!({ "inverted": true }));
    mask(&h, &cut, &["Top"]);
    over(&h, "dropShadow", "Outer", &["Cut"], json!({ "opacity": 80, "hideElements": true }));
    over(&h, "blur", "Haze", &["Outer"], json!({ "radius": 3 }));
    over(&h, "colourTransform", "Flat", &["Haze"], json!({ "multRed": 0.5, "flatten": true }));
    over(&h, "colourTransform", "Pale", &["Mid"], json!({ "multAlpha": 0.5, "addBlue": 40, "flatten": false }));
    keeps(&h, "camera-1.11-effects.json");
    // Along a line.
    over(&h, "blur", "Smear", &["Pale"], json!({ "radius": 8, "radial": false, "angle": 30 }));
    keeps(&h, "camera-1.11-blur-line.json");
}

/// A deformed skin in a shadow: its copy is drawn through its skeleton's plane, so the copy's plane is at the
/// skeleton's depth, which is not the element's.
#[test]
fn the_corpus_answer_of_a_skins_shadow_is_the_kernels() {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let sq = square(&h, "Square", 100.0, &c);
    let sk = ok(&h, "anim.skeleton.create", json!({ "name": "Body", "skinIds": [sq] }))["skeletonId"].clone();
    let bone = json!({ "skeletonId": sk, "root": { "x": -1, "y": 0 }, "tip": { "x": 1, "y": 0 } });
    let b = ok(&h, "anim.bone.create", bone)["boneId"].clone();
    ok(&h, "anim.bone.influence.set", json!({ "boneId": b, "type": "infinite" }));
    place(&h, "Body", 0.0, 0.0, 1.0, 0.0);
    place(&h, "Square", 0.0, 0.0, 0.5, 0.0);
    let fx = over(&h, "dropShadow", "Shade", &["Body"], json!({}));
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "offset": { "x": 0.5, "y": -0.75 } }));
    ok(&h, "app.context.set", json!({ "frame": 1 }));
    let s = settled(&h);
    assert_eq!(s["entries"][0]["skin"]["state"], "ready", "{}", s["entries"]);
    let pass = s["draws"].as_array().unwrap().iter().find(|d| d["scope"] == "shadowPass").unwrap();
    let m = |v: &Value| -> [f64; 6] { std::array::from_fn(|i| v[i].as_f64().unwrap()) };
    let at = |m: &[f64; 6], x: f64, y: f64| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
    let plane = m(&pass["draws"][0]["copy"][0]["plane"]);
    let (w, t) = (s["camera"]["size"][0].as_f64().unwrap(), s["camera"]["size"][1].as_f64().unwrap());
    for (x, y) in [(0.0, 0.0), (0.5, -0.75), (2.0, 1.0)] {
        let (got, want) = (at(&plane, x, y), project(x, y, 1.0, w, t).unwrap());
        assert!((got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-3, "{got:?} {want:?}");
    }
    assert_eq!(s["skeletons"][0]["plane"][0].as_f64().unwrap() * 100.0, plane[0], "the skeleton's depth");
    keeps(&h, "camera-1.11-skin-shadow.json");
}

/// The answer once the skin's weights are made.
fn settled(h: &ExecutorHandle) -> Value {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let s = scene(h);
        if s["entries"][0]["skin"]["state"] != "pending" || std::time::Instant::now() > end {
            return s;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A drawing with nothing in it, the current one, under a shadow in a clip with a colour (ruling G-46 item 2).
#[test]
fn the_corpus_answer_before_the_first_stroke_is_the_kernels() {
    let h = squares();
    let id = ok(&h, "element.create", json!({ "type": "drawing", "name": "Ink", "sceneId": INTRO }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    over(&h, "dropShadow", "Cast", &["Ink"], json!({ "opacity": 60 }));
    let cut = over(&h, "clipping", "Cut", &["Cast"], json!({}));
    mask(&h, &cut, &["Top"]);
    over(&h, "colourTransform", "Pale", &["Cut"], json!({ "multRed": 0.5 }));
    ok(&h, "app.context.set", json!({ "elementId": id, "frame": 1 }));
    keeps(&h, "camera-1.11-first-stroke.json");
}

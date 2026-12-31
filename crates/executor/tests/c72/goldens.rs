//! Golden images of the effects (design note `reviews/M7-design-render-pipeline.md` §10, ruling G-10 conditions 5 and
//! 7): one frame for each scope and how scopes combine, built by commands, compared byte for byte with the PNGs in
//! `tests/golden/c72/` on every operating system. No text and no fonts.
//!
//! The scene of every case holds a filled square, a half-clear square over it, a pencil line and a brush stroke, so each
//! picture judges fills, strokes and translucent areas.
//!
//! `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --test c72_effects goldens` records them again; a changed golden is
//! named in the checkpoint's handoff with its reason and its changed-pixel count (plan §8.3). On a mismatch the image is
//! written to `target/c72-golden-diff/`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c13_support::{job_ok, spawn, tmp};
use crate::c33_support::{clear, solids, square};
use crate::common::*;
use crate::support::*;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/c72")
}

fn sha(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The frame as a PNG, 480 pixels wide: a quarter of the scene's output size.
fn shot(h: &ExecutorHandle, frame: i64) -> Vec<u8> {
    let p = json!({ "sceneId": INTRO, "frame": frame, "width": 480, "height": 270, "background": "transparent" });
    tt_persist::b64::decode(ok(h, "render.frame.run", p)["data"].as_str().unwrap()).unwrap()
}

// ----- the scene ----------------------------------------------------------------------------------------------------

/// Back, a square 3 fields wide; Glass, a smaller half-clear one to its right, over it; Lines, a pencil zigzag and a
/// brush stroke over both.
fn base(h: &ExecutorHandle) {
    clear(h);
    let c = solids(h, 2);
    square(h, "Back", 150.0, &c[0].0);
    let half = json!({ "name": "Half", "value": { "rgba": "#2040E080" }, "makeCurrent": false });
    let half = ok(h, "colour.swatch.create", half)["colourId"].as_str().unwrap().to_owned();
    square(h, "Glass", 110.0, &half);
    ok(h, "anim.transform.set", place("Glass", 1.2, 0.4, 20.0));
    let lines = ok(h, "element.create", json!({ "type": "drawing", "name": "Lines", "sceneId": INTRO }));
    let id = lines["elementIds"][0].clone();
    ok(
        h,
        "draw.stroke.add",
        json!({ "elementId": id, "frame": 1, "kind": "pencil", "fit": false, "layer": "new", "thickness": 12,
            "colourId": c[1].0, "points": [{ "x": -260, "y": -60 }, { "x": -120, "y": 130 }, { "x": 20, "y": -80 }, { "x": 160, "y": 110 }] }),
    );
    ok(
        h,
        "draw.stroke.add",
        json!({ "elementId": id, "frame": 1, "kind": "brush", "colourId": c[0].0,
            "points": [{ "x": -220, "y": -190, "pressure": 1 }, { "x": 60, "y": -210, "pressure": 0.6 }, { "x": 260, "y": -120, "pressure": 0.2 }],
            "pen": { "tipShape": "round", "minSize": 4, "maxSize": 34, "tipAngle": 0 } }),
    );
    // Shown for the whole scene, as the squares are.
    let drawing = get(h, &crate::c33_support::drawing_at(h, id.as_str().unwrap(), 1))["name"].clone();
    let held =
        json!({ "elementId": id, "from": 1, "to": 48, "exposures": [{ "drawing": drawing, "from": 1, "to": 48 }] });
    ok(h, "xsheet.exposures.set", json!({ "columns": [held] }));
}

const ALL: [&str; 3] = ["Lines", "Glass", "Back"];

fn place(name: &str, x: f64, y: f64, rotation: f64) -> Value {
    json!({ "nodeIds": [el(name)], "target": "static", "position": { "x": x, "y": y }, "rotation": rotation })
}

fn over(h: &ExecutorHandle, ty: &str, name: &str, of: &[&str], params: Value) -> String {
    let ids: Vec<String> = of.iter().map(|n| el(n)).collect();
    effect(h, ty, json!({ "name": name, "childIds": ids, "startFrame": 1, "duration": 48, "params": params }))
}

/// A clip of everything by a turned square, partly half clear.
fn clipped(h: &ExecutorHandle, inverted: bool) {
    base(h);
    let clip = over(h, "clipping", "Cut", &ALL, json!({ "inverted": inverted }));
    let c = solids(h, 1);
    square(h, "Hole", 120.0, &c[0].0);
    ok(h, "anim.transform.set", place("Hole", -0.4, 0.0, 30.0));
    square(h, "Thin", 60.0, &c[0].0);
    ok(h, "anim.transform.set", place("Thin", 1.8, 0.3, 0.0));
    over(h, "colourTransform", "Thinner", &["Thin"], json!({ "multAlpha": 0.4, "flatten": false }));
    ok(
        h,
        "fx.paramElement.add",
        json!({ "effectId": clip, "slot": "mask", "elementIds": [el("Hole"), el("Thinner")] }),
    );
}

fn pale(h: &ExecutorHandle, flatten: bool) {
    base(h);
    over(
        h,
        "colourTransform",
        "Pale",
        &ALL,
        json!({ "multAlpha": 0.5, "multGreen": 0.7, "addRed": 40, "flatten": flatten }),
    );
}

fn blurred(h: &ExecutorHandle, params: Value) {
    base(h);
    over(h, "blur", "Haze", &ALL, params);
}

/// A shadow under a colour transform without a picture of its own, which its mode sends to one or both.
fn shadowed(h: &ExecutorHandle, mode: &str) {
    base(h);
    let params = json!({ "colour": "#102030FF", "opacity": 60, "parentColourTransformMode": mode,
        "transform": { "xAxis": { "x": 1, "y": 0 }, "yAxis": { "x": 0.4, "y": 0.8 }, "origin": { "x": 1.6, "y": -0.7 } } });
    over(h, "dropShadow", "Shade", &ALL, params);
    over(h, "colourTransform", "Warm", &["Shade"], json!({ "addRed": 120, "multAlpha": 0.8, "flatten": false }));
}

/// A shake with a second jolt at frame 13.
fn shaken(h: &ExecutorHandle) {
    base(h);
    let keys = json!([{ "frame": 1, "value": 1.5 }, { "frame": 13, "value": 2.5 }]);
    let params = json!({ "axis": "xy", "waveTime": 8, "decayHalfLifeFrames": 6, "amplitude": { "keyframes": keys } });
    over(h, "shake", "Jolt", &ALL, params);
}

/// The camera on a peg under a shake, with `of` under the shake too.
fn shaken_camera(h: &ExecutorHandle, of: &[&str]) {
    base(h);
    let camera = ok(h, "anim.camera.current.get", json!({}))["cameraId"].clone();
    let peg =
        ok(h, "element.create", json!({ "type": "peg", "name": "Tripod", "sceneId": INTRO }))["elementIds"][0].clone();
    ok(h, "element.parent.set", json!({ "elementIds": [camera], "parentId": peg }));
    let of: Vec<&str> = std::iter::once("Tripod").chain(of.iter().copied()).collect();
    over(h, "shake", "Jolt", &of, json!({ "axis": "xyz", "waveTime": 8, "amplitude": 2 }));
}

/// Every effect over the last.
fn nested(h: &ExecutorHandle) {
    clipped(h, false);
    over(h, "blur", "Haze", &["Cut"], json!({ "radius": 12 }));
    let shade = over(h, "dropShadow", "Shade", &["Haze"], json!({ "colour": "#204020FF", "opacity": 70 }));
    ok(h, "fx.dropShadow.transform.set", json!({ "effectId": shade, "offset": { "x": 1.2, "y": -0.6 } }));
    over(h, "colourTransform", "Pale", &["Shade"], json!({ "multAlpha": 0.8, "addBlue": 60, "flatten": true }));
    over(h, "shake", "Jolt", &["Pale"], json!({ "axis": "xy", "amplitude": 1.2, "waveTime": 8 }));
}

/// A clip whose mask is under a blur: a feathered edge.
fn feathered(h: &ExecutorHandle) {
    base(h);
    let clip = over(h, "clipping", "Cut", &ALL, json!({}));
    let c = solids(h, 1);
    square(h, "Hole", 110.0, &c[0].0);
    ok(h, "fx.paramElement.add", json!({ "effectId": clip, "slot": "mask", "elementIds": [el("Hole")] }));
    over(h, "blur", "Feather", &["Hole"], json!({ "radius": 60 }));
}

/// Everything moved to the frame's corner, under a clip that the corner cuts too.
fn clipped_at_the_corner(h: &ExecutorHandle) {
    clipped(h, false);
    let peg =
        ok(h, "element.create", json!({ "type": "peg", "name": "Corner", "sceneId": INTRO }))["elementIds"][0].clone();
    ok(h, "element.parent.set", json!({ "elementIds": [el("Cut")], "parentId": peg }));
    ok(h, "anim.transform.set", place("Corner", 5.2, 2.7, 0.0));
}

/// A square that ends just outside the frame's left edge, blurred into it.
fn bleeding(h: &ExecutorHandle) {
    base(h);
    over(h, "blur", "Haze", &["Back"], json!({ "radius": 100 }));
    ok(h, "anim.transform.set", place("Back", -7.55, 0.0, 0.0));
}

/// 32 scopes, the most there may be.
fn deep(h: &ExecutorHandle) {
    base(h);
    let mut inner: Vec<String> = ALL.iter().map(|s| (*s).to_owned()).collect();
    for i in 1..=32 {
        let of: Vec<&str> = inner.iter().map(String::as_str).collect();
        let name = format!("F{i}");
        over(h, "colourTransform", &name, &of, json!({ "multAlpha": 0.98, "addRed": 2, "flatten": true }));
        inner = vec![name];
    }
}

/// Alpha added to a soft edge held as a picture: the largest error an 8-bit picture can make (ruling G-24).
fn brightened(h: &ExecutorHandle) {
    blurred(h, json!({ "radius": 60 }));
    over(h, "colourTransform", "Glow", &["Haze"], json!({ "addAlpha": 64, "flatten": true }));
}

type Case = (&'static str, fn(&ExecutorHandle), i64);

fn cases() -> Vec<Case> {
    vec![
        ("base", base, 1),
        ("clip", |h| clipped(h, false), 1),
        ("clip-inverted", |h| clipped(h, true), 1),
        ("clip-feathered", feathered, 1),
        ("clip-partly-outside", clipped_at_the_corner, 1),
        ("colour-flatten", |h| pale(h, true), 1),
        ("colour-each", |h| pale(h, false), 1),
        ("colour-added-alpha", brightened, 1),
        ("blur-radius-0", |h| blurred(h, json!({ "radius": 0 })), 1),
        ("blur-radius-18", |h| blurred(h, json!({ "radius": 18 })), 1),
        ("blur-radius-100", |h| blurred(h, json!({ "radius": 100 })), 1),
        ("blur-along-30-degrees", |h| blurred(h, json!({ "radius": 100, "radial": false, "angle": 30 })), 1),
        ("blur-at-the-frames-edge", bleeding, 1),
        ("shadow-drawings-only", |h| shadowed(h, "drawingsOnly"), 1),
        ("shadow-shadow-only", |h| shadowed(h, "shadowOnly"), 1),
        ("shadow-both", |h| shadowed(h, "drawingsAndShadow"), 1),
        ("shake-at-a-jolt", shaken, 13),
        ("shake-three-frames-later", shaken, 16),
        ("shake-of-the-camera", |h| shaken_camera(h, &["Glass"]), 3),
        ("shake-of-the-camera-and-all", |h| shaken_camera(h, &ALL), 3),
        ("every-effect-nested", nested, 3),
        ("thirty-two-deep", deep, 1),
    ]
}

/// Every golden, twice in one process; and no two of them alike, so a golden that shows nothing of its effect fails here.
#[test]
fn effect_goldens_match_byte_for_byte() {
    let update = std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1");
    let index_path = dir().join("index.json");
    let mut index: BTreeMap<String, Value> = if update {
        BTreeMap::new()
    } else {
        let bytes = std::fs::read(&index_path).expect("tests/golden/c72/index.json (TT_UPDATE_GOLDEN=1 records it)");
        serde_json::from_slice(&bytes).unwrap()
    };
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut mismatches = Vec::new();
    for (name, setup, frame) in cases() {
        let h = fixture();
        setup(&h);
        let png = shot(&h, frame);
        assert_eq!(sha(&shot(&h, frame)), sha(&png), "{name}: a second render");
        if let Some(other) = seen.insert(sha(&png), name) {
            // A radius of 0 changes nothing, and a shake of the camera with all it sees moves nothing.
            assert!(
                matches!(name, "blur-radius-0" | "shake-of-the-camera-and-all"),
                "{name} is the picture of {other}"
            );
            assert_eq!(other, "base", "{name}");
        }
        let file = dir().join(format!("{name}.png"));
        if update {
            std::fs::create_dir_all(dir()).unwrap();
            std::fs::write(&file, &png).unwrap();
            index.insert(name.to_owned(), json!({ "frame": frame, "sha256": sha(&png), "bytes": png.len() }));
            continue;
        }
        let want = std::fs::read(&file).unwrap_or_default();
        if want != png {
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/c72-golden-diff");
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join(format!("{name}.png")), &png).unwrap();
            mismatches.push(format!("{name}: {} vs golden {}", sha(&png), sha(&want)));
        }
        assert_eq!(index[name]["sha256"].as_str(), Some(sha(&want).as_str()), "{name}: index and file agree");
    }
    if update {
        std::fs::write(&index_path, serde_json::to_string_pretty(&index).unwrap() + "\n").unwrap();
    }
    assert!(mismatches.is_empty(), "golden mismatches (images in target/c72-golden-diff/):\n{}", mismatches.join("\n"));
}

/// A scope that holds nothing to draw leaves the picture as it was (ruling G-10 condition 7).
#[test]
fn an_empty_scope_changes_nothing() {
    let h = fixture();
    base(&h);
    let plain = shot(&h, 1);
    // Below the frame, and with its drawing hidden.
    for (name, how) in [("Away", false), ("Hidden", true)] {
        let c = solids(&h, 1);
        square(&h, name, 40.0, &c[0].0);
        if how {
            let p = json!({ "elementIds": [el(name)], "scope": "scene", "visible": false });
            ok(&h, "element.visibility.set", p);
        } else {
            ok(&h, "anim.transform.set", place(name, 0.0, -40.0, 0.0));
        }
        for (ty, params) in [
            ("blur", json!({ "radius": 100 })),
            ("clipping", json!({ "inverted": true })),
            ("dropShadow", json!({})),
            ("colourTransform", json!({ "multAlpha": 0.5, "flatten": true })),
        ] {
            over(&h, ty, &format!("{name} {}", &ty[..4]), &[name], params);
            assert!(shot(&h, 1) == plain, "{name} under a {ty}");
            ok(&h, "edit.undo", json!({}));
        }
    }
}

/// The same document gives the same bytes after it is saved, closed and opened by another engine.
#[test]
fn a_reopened_project_draws_the_same_bytes() {
    let d = tmp();
    let h = spawn(&d);
    let doc = tt_model::fixture::sample_document(1).unwrap();
    assert!(h.open_document(doc, None, false).is_ok());
    nested(&h);
    let before: Vec<String> = [1, 3, 9].into_iter().map(|f| sha(&shot(&h, f))).collect();
    let path = d.join("Nested.animpkg").to_string_lossy().into_owned();
    job_ok(&h, "project.saveAs", json!({ "path": path }));
    drop(h);
    let again = spawn(&d);
    job_ok(&again, "project.open", json!({ "path": path }));
    let after: Vec<String> = [1, 3, 9].into_iter().map(|f| sha(&shot(&again, f))).collect();
    assert_eq!(after, before);
    assert_ne!(before[0], before[1], "the shake moves");
}

// ----- one look at every size (06 line 53; ruling G-29 item 1) ----------------------------------------------------------

/// Premultiplied RGBA, 0 to 255, of a frame `width` pixels wide.
fn premultiplied(h: &ExecutorHandle, width: u32) -> (u32, Vec<[f64; 4]>) {
    let p = json!({ "sceneId": INTRO, "frame": 1, "width": width, "height": width / 2, "background": "transparent" });
    let png = tt_persist::b64::decode(ok(h, "render.frame.run", p)["data"].as_str().unwrap()).unwrap();
    let (w, _, px) = tt_render::decode_png(&png, 4096).unwrap();
    let px = px.as_chunks::<4>().0.iter().map(|c| {
        let a = f64::from(c[3]);
        [f64::from(c[0]) * a / 255.0, f64::from(c[1]) * a / 255.0, f64::from(c[2]) * a / 255.0, a]
    });
    (u32::from(w), px.collect())
}

/// The largest difference of a channel between a picture and one twice its size, reduced by two.
fn off(small: &(u32, Vec<[f64; 4]>), big: &(u32, Vec<[f64; 4]>)) -> f64 {
    let w = small.0 as usize;
    assert_eq!(big.0 as usize, 2 * w);
    let mut worst = 0.0_f64;
    for (i, px) in small.1.iter().enumerate() {
        let (x, y) = (2 * (i % w), 2 * (i / w));
        for (c, v) in px.iter().enumerate() {
            let at = |dx: usize, dy: usize| big.1[(y + dy) * 2 * w + x + dx][c];
            worst = worst.max((v - (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4.0).abs());
        }
    }
    worst
}

/// The largest radius drawn at half, once and twice the scene's output size is one look: each picture is the next one
/// reduced by two, within 2 of 255, along a line within 6: its samples are read between pixels, which softens across the
/// line by a part of a pixel whatever the picture's size. The control is the earlier rule, a radius capped at 100 of the
/// picture's own pixels: what it drew at twice the size is the blur of half the radius, and it is refused.
#[test]
fn the_largest_blur_looks_the_same_at_every_size() {
    let line = json!({ "radius": 100, "radial": false, "angle": 30 });
    for (params, same) in [(json!({ "radius": 100 }), 2.0), (line, 6.0)] {
        let h = fixture();
        // A narrow camera, so the three sizes stay small: 320 pixels are its whole width.
        ok(&h, "project.properties.set", json!({ "cameraWidth": 320, "cameraHeight": 160 }));
        base(&h);
        let haze = over(&h, "blur", "Haze", &ALL, params.clone());
        let [half, once, twice] = [160, 320, 640].map(|w| premultiplied(&h, w));
        let (down, up) = (off(&half, &once), off(&once, &twice));
        assert!(down <= same && up <= same, "{params}: {down} at one half, {up} at twice");
        ok(&h, "fx.params.set", json!({ "effectId": haze, "values": { "radius": 50 }, "frame": 1 }));
        let wrong = off(&once, &premultiplied(&h, 640));
        assert!(wrong > 4.0 * same, "{params}: the capped blur is {wrong} away");
    }
}

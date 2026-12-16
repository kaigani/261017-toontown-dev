//! What each effect makes of a frame: the render list written out by hand, its picture, and what a click finds
//! (06 §2.4, §2.6, §3, §6.2, §6.8; design note `reviews/M7-design-render-pipeline.md` §3, §5 to §8, §13).
//!
//! Pictures are 480 pixels wide for a camera 12 fields wide: 40 pixels a field, the scene's origin at (240, 135).

use std::collections::BTreeMap;

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{Img, clear, project, render, solids, square};
use crate::common::*;
use crate::support::*;

// ----- helpers ------------------------------------------------------------------------------------------------------

/// The fixture without its own content, and two opaque squares at the origin: Low, 3 fields wide, under Top, 1 wide.
fn squares() -> (ExecutorHandle, [[u8; 4]; 2]) {
    let h = fixture();
    clear(&h);
    let c = solids(&h, 2);
    square(&h, "Low", 150.0, &c[0].0);
    square(&h, "Top", 50.0, &c[1].0);
    (h, [c[0].1, c[1].1])
}

/// An effect over elements, all of the scene long.
fn over(h: &ExecutorHandle, ty: &str, name: &str, of: &[&str], params: Value) -> String {
    let ids: Vec<String> = of.iter().map(|n| el(n)).collect();
    effect(h, ty, json!({ "name": name, "childIds": ids, "startFrame": 1, "duration": 48, "params": params }))
}

/// Puts elements in a clip's mask.
fn mask(h: &ExecutorHandle, clip: &str, of: &[&str]) {
    let ids: Vec<String> = of.iter().map(|n| el(n)).collect();
    ok(h, "fx.paramElement.add", json!({ "effectId": clip, "slot": "mask", "elementIds": ids }));
}

fn items(h: &ExecutorHandle, frame: i64, quality: &str) -> Vec<Value> {
    let p = json!({ "sceneId": INTRO, "frame": frame, "quality": quality });
    ok(h, "fx.renderList.get", p)["items"].as_array().unwrap().clone()
}

/// The render list in one line: `clip Cut{ ~Mask Content }`, `~` marking what is part of a mask.
fn line(h: &ExecutorHandle, frame: i64, quality: &str) -> String {
    let doc = h.snapshot().unwrap().unwrap();
    let name = |v: &Value| doc.element(&tt_model::Id::parse(v.as_str().unwrap()).unwrap()).unwrap().name().clone();
    let rows = items(h, frame, quality);
    let mut out = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        assert_eq!(r["order"], i);
        let mark = if r["role"] == "mask" { "~" } else { "" };
        out.push(match r["kind"].as_str().unwrap() {
            "scopeBegin" => {
                assert_eq!(r["elementId"], r["effectId"]);
                format!("{mark}{} {}{{", r["scope"].as_str().unwrap(), name(&r["effectId"]))
            }
            "scopeEnd" => "}".to_owned(),
            _ => format!("{mark}{}", name(&r["elementId"])),
        });
    }
    out.join(" ")
}

/// The row of an element, or of an effect's scope.
fn row(h: &ExecutorHandle, frame: i64, name: &str) -> Value {
    let id = ok(h, "element.get", json!({ "elementId": el(name) }))["id"].clone();
    let rows = items(h, frame, "final");
    rows.iter().find(|r| r["elementId"] == id).unwrap_or_else(|| panic!("{name} in {rows:?}")).clone()
}

fn colour(h: &ExecutorHandle, frame: i64, name: &str) -> ([f64; 4], [f64; 4]) {
    let t = row(h, frame, name)["colourTransform"].clone();
    let four = |v: &Value| std::array::from_fn(|i| v[i].as_f64().unwrap());
    (four(&t["mult"]), four(&t["add"]))
}

const NONE: ([f64; 4], [f64; 4]) = ([1.0; 4], [0.0; 4]);

/// The picture on a transparent ground.
fn picture(h: &ExecutorHandle, frame: i64) -> Img {
    render(h, json!({ "sceneId": INTRO, "frame": frame, "width": 480, "height": 270, "background": "transparent" }))
}

/// The pixel at a point of the table plane, fields.
fn at(img: &Img, x: f64, y: f64) -> [u8; 4] {
    let (px, py) = project(x, y, 0.0, 480.0, 270.0).unwrap();
    img.at(px as u32, py as u32)
}

/// A colour within `tol` levels; a clear pixel has no colour to compare.
fn is(got: [u8; 4], want: [u8; 4], tol: u8, what: &str) {
    let off = if want[3] == 0 { got[3] } else { (0..4).map(|i| got[i].abs_diff(want[i])).max().unwrap() };
    assert!(off <= tol, "{what}: {got:?} against {want:?}");
}

const CLEAR: [u8; 4] = [0; 4];

fn faded([r, g, b, _]: [u8; 4], a: u8) -> [u8; 4] {
    [r, g, b, a]
}

/// The elements a click at a point of the table plane finds, top first.
fn hits(h: &ExecutorHandle, frame: i64, x: f64, y: f64) -> Vec<String> {
    let doc = h.snapshot().unwrap().unwrap();
    let p = json!({ "space": "scene", "point": { "x": x, "y": y }, "sceneId": INTRO, "frame": frame });
    let r = ok(h, "inspect.hitTest", p);
    let mut out: Vec<String> = r["hits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| doc.element(&tt_model::Id::parse(v["elementId"].as_str().unwrap()).unwrap()).unwrap().name().clone())
        .collect();
    out.dedup();
    out
}

// ----- each effect --------------------------------------------------------------------------------------------------

/// 06 §3.3: content shows where the mask covers it, in proportion; an empty mask hides everything.
#[test]
fn a_clip_shows_what_its_mask_covers() {
    let (h, [low, _]) = squares();
    let clip = over(&h, "clipping", "Cut", &["Low"], json!({}));
    assert_eq!(line(&h, 1, "final"), "clip Cut{ Low } Top");
    ok(&h, "element.visibility.set", json!({ "elementIds": [el("Top")], "scope": "scene", "visible": false }));
    is(at(&picture(&h, 1), 0.0, 0.0), CLEAR, 0, "an empty mask hides everything");
    ok(&h, "element.visibility.set", json!({ "elementIds": [el("Top")], "scope": "scene", "visible": true }));
    mask(&h, &clip, &["Top"]);
    assert_eq!(line(&h, 1, "final"), "clip Cut{ ~Top Low }");
    let img = picture(&h, 1);
    is(at(&img, 0.0, 0.0), low, 0, "inside the mask: the content, never the mask's colour");
    is(at(&img, 1.0, 0.0), CLEAR, 0, "outside the mask");
    // A mask half clear lets half through.
    over(&h, "colourTransform", "Thin", &["Top"], json!({ "multAlpha": 0.5, "flatten": false }));
    assert_eq!(line(&h, 1, "final"), "clip Cut{ ~Top Low }");
    is(at(&picture(&h, 1), 0.0, 0.0), faded(low, 128), 1, "half covered");
    ok(&h, "fx.params.set", json!({ "effectId": clip, "values": { "inverted": true } }));
    let img = picture(&h, 1);
    is(at(&img, 0.0, 0.0), faded(low, 127), 1, "inverted: the other half");
    is(at(&img, 1.0, 0.0), low, 0, "inverted: all of it outside the mask");
}

/// 06 §3.2: with flatten the elements become one picture first; without it each is changed by itself.
#[test]
fn a_colour_transform_takes_the_elements_together_or_one_by_one() {
    let (h, [low, top]) = squares();
    let fx = over(&h, "colourTransform", "Pale", &["Top", "Low"], json!({ "multAlpha": 0.5, "flatten": true }));
    assert_eq!(line(&h, 1, "final"), "flatten Pale{ Low Top }");
    assert_eq!(colour(&h, 1, "Pale"), ([1.0, 1.0, 1.0, 0.5], [0.0; 4]));
    assert_eq!(colour(&h, 1, "Low"), NONE);
    let img = picture(&h, 1);
    is(at(&img, 0.0, 0.0), faded(top, 128), 1, "nothing shows through the front square");
    is(at(&img, 1.0, 0.0), faded(low, 128), 1, "the back square");
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "flatten": false } }));
    assert_eq!(line(&h, 1, "final"), "Low Top");
    assert_eq!(colour(&h, 1, "Low"), ([1.0, 1.0, 1.0, 0.5], [0.0; 4]));
    let got = at(&picture(&h, 1), 0.0, 0.0);
    assert!(got[3].abs_diff(191) <= 1, "one over the other: three quarters: {got:?}");
    for i in 0..3 {
        let want = (f64::from(top[i]) * 0.5 + f64::from(low[i]) * 0.25) / 0.75;
        assert!((f64::from(got[i]) - want).abs() <= 2.0, "{got:?}");
    }
}

/// 06 §3.4: one colour in the elements' shape behind them, overlaps not adding up; the elements themselves unless hidden.
#[test]
fn a_shadow_is_one_shape_behind_its_elements() {
    let (h, [low, top]) = squares();
    let params = json!({ "colour": "#FF0000FF", "opacity": 50 });
    let fx = over(&h, "dropShadow", "Shade", &["Top", "Low"], params);
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "offset": { "x": 2, "y": 0 } }));
    assert_eq!(line(&h, 1, "final"), "shadowPass Shade{ Low Top } Low Top");
    let img = picture(&h, 1);
    is(at(&img, 2.0, 0.0), [255, 0, 0, 128], 1, "both squares' shadow, once");
    is(at(&img, 3.0, 0.0), [255, 0, 0, 128], 1, "the back square's alone");
    is(at(&img, 0.0, 0.0), top, 0, "the elements are over it");
    is(at(&img, 1.0, 0.0), low, 0, "where the shadow lies under them too");
    assert_eq!(hits(&h, 1, 3.0, 0.0), Vec::<String>::new(), "a shadow is not picked");
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "hideElements": true } }));
    assert_eq!(line(&h, 1, "final"), "shadowPass Shade{ Low Top }");
    let img = picture(&h, 1);
    is(at(&img, -1.0, 0.0), CLEAR, 0, "the elements are hidden");
    is(at(&img, 1.0, 0.0), [255, 0, 0, 128], 1, "their shadow is not");
    // Flattened to a line: no shadow, and the answer says so.
    let flat = json!({ "xAxis": { "x": 1, "y": 0 }, "yAxis": { "x": 1, "y": 0 }, "origin": { "x": 0, "y": 0 } });
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "transform": flat, "hideElements": false } }));
    assert_eq!(line(&h, 1, "final"), "Low Top");
    let warnings = picture(&h, 1).result["warnings"].clone();
    assert_eq!(warnings, json!([{ "code": "fx.shadowDegenerate", "effectId": fx }]));
    // The list says so too (ruling G-35 item 6), and says nothing once the shadow has a shape again.
    let list = || run(&h, "fx.renderList.get", json!({ "sceneId": INTRO, "frame": 1 })).warnings;
    let w = list();
    assert_eq!(
        w.iter().map(|w| (w.code.as_str(), w.object_ids.clone())).collect::<Vec<_>>(),
        [("fx.shadowDegenerate", vec![fx.clone()])]
    );
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "reset": true }));
    assert_eq!(list().len(), 0);
}

/// 06 §3.5: the edge spreads; nothing is cut at a box; a radius of 0 leaves the picture as it is.
#[test]
fn a_blur_spreads_the_edge() {
    let (h, [low, _]) = squares();
    let plain = picture(&h, 1);
    let fx = over(&h, "blur", "Haze", &["Top", "Low"], json!({ "radius": 0 }));
    assert_eq!(line(&h, 1, "final"), "blur Haze{ Low Top }");
    assert!(picture(&h, 1).rgba == plain.rgba, "radius 0");
    // The radius is in pixels of the scene's output, 1920 wide: a quarter of it here.
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "radius": 80 } }));
    let img = picture(&h, 1);
    let edge = at(&img, 1.5, 0.0)[3];
    assert!((118..=137).contains(&edge), "half at the edge: {edge}");
    assert!(at(&img, 1.8, 0.0)[3] > 0 && at(&img, 1.2, 0.0)[3] < 255, "20 pixels to each side");
    is(at(&img, 2.1, 0.0), CLEAR, 0, "and no further");
    is(at(&img, 0.9, 0.9), low, 0, "the middle keeps its colour");
    // Along one direction only.
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "radial": false, "angle": 0 } }));
    let img = picture(&h, 1);
    assert!((1..255).contains(&at(&img, 1.6, 0.0)[3]), "spread across");
    is(at(&img, 0.0, 1.6), CLEAR, 0, "not upwards");
}

/// 06 §3.6: the elements move, by the displacement the commands report; what is clicked moves with them.
#[test]
fn a_shake_moves_what_is_under_it() {
    let (h, [low, _]) = squares();
    let fx = over(&h, "shake", "Jolt", &["Low"], json!({ "axis": "x", "amplitude": 3, "waveTime": 8 }));
    assert_eq!(line(&h, 3, "final"), "Low Top", "it needs no picture of its own");
    let dx = derived(&h, &fx, 3)["dx"].as_f64().unwrap();
    assert!(dx > 2.0, "{dx}");
    near(&row(&h, 3, "Low")["worldMatrix"][3], dx, 1e-9, "its place");
    near(&row(&h, 3, "Top")["worldMatrix"][3], 0.0, 0.0, "the other one's");
    let img = picture(&h, 3);
    is(at(&img, dx + 1.4, 0.0), low, 0, "drawn there");
    is(at(&img, -1.4, 0.0), CLEAR, 0, "not where it would stand still");
    assert_eq!((hits(&h, 3, dx + 1.4, 0.0), hits(&h, 3, -1.4, 0.0)), (vec!["Low".to_owned()], vec![]));
    assert_eq!(hits(&h, 1, -1.4, 0.0), ["Low"], "at rest on its first frame");
}

/// The current camera under a peg under a Shake, with `beside` under the Shake too.
fn shaken_camera(h: &ExecutorHandle, beside: &[&str], params: Value) -> String {
    let camera = ok(h, "anim.camera.current.get", json!({}))["cameraId"].clone();
    let peg =
        ok(h, "element.create", json!({ "type": "peg", "name": "Tripod", "sceneId": INTRO }))["elementIds"][0].clone();
    ok(h, "element.parent.set", json!({ "elementIds": [camera], "parentId": peg }));
    let of: Vec<&str> = std::iter::once("Tripod").chain(beside.iter().copied()).collect();
    over(h, "shake", "Jolt", &of, params)
}

fn point(h: &ExecutorHandle, command: &str, p: Value) -> [f64; 2] {
    let r = ok(h, command, p);
    let p = r.get("point").unwrap_or_else(|| &r["points"][0]);
    ["x", "y"].map(|k| p[k].as_f64().unwrap())
}

/// 06 §2.4, §3.6 (ruling G-35 item 1): a Shake moves a camera under it, through a peg, so what stands outside moves in
/// the picture, depth included; a click, a conversion and the Camera view find it where the picture shows it.
#[test]
fn a_shake_moves_the_camera_under_it() {
    let (h, [low, _]) = squares();
    let fx = shaken_camera(&h, &[], json!({ "axis": "x", "amplitude": 3, "waveTime": 8 }));
    let dx = derived(&h, &fx, 3)["dx"].as_f64().unwrap();
    assert!(dx > 2.0, "{dx}");
    near(&row(&h, 3, "Low")["worldMatrix"][3], 0.0, 0.0, "the square stands still");
    let img = picture(&h, 3);
    is(at(&img, -dx - 1.4, 0.0), low, 0, "the picture moves the other way");
    is(at(&img, 1.4, 0.0), CLEAR, 0, "nothing where it was");
    assert_eq!(hits(&h, 3, 1.4, 0.0), ["Low"], "a scene point names what stands there");
    let image = |x: f64| {
        let p =
            json!({ "space": "image", "point": { "x": 960.0 + 160.0 * x, "y": 540 }, "sceneId": INTRO, "frame": 3 });
        ok(&h, "inspect.hitTest", p)["hits"].as_array().unwrap().len()
    };
    assert_eq!((image(-dx - 1.4), image(1.4)), (1, 0), "an image point, what is seen there");

    // Each way from a drawing to the picture: the conversion, the Camera view's, and the scene it draws.
    ok(&h, "app.context.set", json!({ "elementId": el("Low"), "frame": 3 }));
    let corner = json!({ "x": 150, "y": 150 });
    let px = point(
        &h,
        "inspect.coordinates.convert",
        json!({ "from": "drawing", "to": "image", "elementId": el("Low"), "frame": 3, "points": [corner] }),
    );
    assert!((px[0] - (960.0 + 160.0 * (1.5 - dx))).abs() < 0.01, "{px:?}, {dx}");
    let in_view = |from: &str, to: &str, p: [f64; 2]| {
        let p = json!({ "viewId": "cameraView", "from": from, "to": to, "point": { "x": p[0], "y": p[1] } });
        point(&h, "view.coordinates.convert", p)
    };
    let of_scene = |h: &ExecutorHandle| {
        let s = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
        let id = ok(h, "element.get", json!({ "elementId": el("Low") }))["id"].clone();
        let m = s["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == id).unwrap()["matrix"].clone();
        let apply = |m: &Value, p: [f64; 2]| {
            let v = |i: usize| m[i].as_f64().unwrap();
            [v(0) * p[0] + v(2) * p[1] + v(4), v(1) * p[0] + v(3) * p[1] + v(5)]
        };
        apply(&s["camera"]["cameraToView"], apply(&m, [150.0, 150.0]))
    };
    let same = |a: [f64; 2], b: [f64; 2], what: &str| {
        assert!((a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6, "{what}: {a:?}, {b:?}");
    };
    let seen = in_view("drawing", "view", [150.0, 150.0]);
    same(seen, of_scene(&h), "the Camera view");
    same(in_view("view", "drawing", seen), [150.0, 150.0], "and back");
    // Without effects the views and their conversions hold still; a final picture does not.
    ok(&h, "fx.allEffects.set", json!({ "enabled": false }));
    let still = in_view("drawing", "view", [150.0, 150.0]);
    same(still, of_scene(&h), "the Camera view without effects");
    assert!((still[0] - seen[0]).abs() > 1.0, "{still:?}, {seen:?}");
    assert!(picture(&h, 3).rgba == img.rgba);

    // What the camera's own reads give is where it stands.
    let camera = ok(&h, "anim.camera.get", json!({ "frame": 3 }));
    near(&camera["worldPosition"]["x"], 0.0, 0.0, "the camera's place");
}

/// The same Shake over the camera and the drawing moves neither in the picture; along Z it changes the size of what
/// stands outside.
#[test]
fn a_shake_around_the_camera_and_the_drawing_shows_nothing() {
    let (h, [low, _]) = squares();
    let before = picture(&h, 3);
    let fx = shaken_camera(&h, &["Top", "Low"], json!({ "axis": "xyz", "amplitude": 2, "waveTime": 8 }));
    assert!(derived(&h, &fx, 3)["dz"].as_f64().unwrap() > 1.0);
    let after = picture(&h, 3);
    assert_eq!(apart(&before, &after, 0..4), (0, 0), "levels, pixels");
    ok(&h, "app.context.set", json!({ "elementId": el("Low"), "frame": 3 }));
    let p = json!({ "viewId": "cameraView", "from": "drawing", "to": "view", "point": { "x": 150, "y": 0 } });
    let seen = point(&h, "view.coordinates.convert", p.clone());
    ok(&h, "fx.allEffects.set", json!({ "enabled": false }));
    let still = point(&h, "view.coordinates.convert", p);
    assert!((seen[0] - still[0]).abs() < 1e-6 && (seen[1] - still[1]).abs() < 1e-6, "{seen:?}, {still:?}");
    let image =
        json!({ "from": "drawing", "to": "image", "elementId": el("Low"), "frame": 3, "points": [{ "x": 0, "y": 0 }] });
    let at_the_centre = point(&h, "inspect.coordinates.convert", image);
    assert!((at_the_centre[0] - 960.0).abs() < 1e-6 && (at_the_centre[1] - 540.0).abs() < 1e-6, "{at_the_centre:?}");

    let (h, _) = squares();
    let fx = shaken_camera(&h, &[], json!({ "axis": "z", "amplitude": 4, "waveTime": 8 }));
    let dz = derived(&h, &fx, 3)["dz"].as_f64().unwrap();
    // The camera stands 16 fields off: further away everything is smaller.
    let edge = 1.5 * 16.0 / (16.0 + dz);
    let img = picture(&h, 3);
    is(at(&img, edge - 0.06, 0.0), low, 0, "inside the smaller square");
    is(at(&img, edge + 0.06, 0.0), CLEAR, 0, "outside it");
}

// ----- spans, loops, the switch -------------------------------------------------------------------------------------

/// 06 §2.6: outside its span an effect does nothing, and its mask's elements are still not drawn.
#[test]
fn outside_its_span_an_effect_does_nothing() {
    for (ty, params, scope) in [
        ("clipping", json!({}), "clip Fx{ ~Mask Low }"),
        ("colourTransform", json!({ "multAlpha": 0.5, "flatten": true }), "flatten Fx{ Low }"),
        ("blur", json!({ "radius": 9 }), "blur Fx{ Low }"),
        ("dropShadow", json!({}), "shadowPass Fx{ Low } Low"),
    ] {
        let (h, _) = squares();
        ok(&h, "element.rename", json!({ "elementId": el("Top"), "name": "Mask" }));
        let call = json!({ "name": "Fx", "childIds": [el("Low")], "startFrame": 5, "duration": 4, "loops": 2, "params": params });
        let fx = effect(&h, ty, call);
        if ty == "clipping" {
            mask(&h, &fx, &["Mask"]);
        } else {
            ok(&h, "element.delete", json!({ "elementIds": [el("Mask")] }));
        }
        for (frame, inside) in [(4, false), (5, true), (8, true), (9, true), (12, true), (13, false)] {
            assert_eq!(line(&h, frame, "final"), if inside { scope } else { "Low" }, "{ty} at {frame}");
        }
    }
}

/// 06 §2.6 line 176: the second run repeats the first.
#[test]
fn a_repeated_run_reads_the_first_runs_frames() {
    let (h, _) = squares();
    let call = json!({ "name": "Fx", "childIds": [el("Low")], "startFrame": 5, "duration": 4, "loops": 2,
        "params": { "flatten": false, "multAlpha": { "keyframes": [{ "frame": 5, "value": 1 }, { "frame": 8, "value": 0.4 }] } } });
    effect(&h, "colourTransform", call);
    let alpha = |f: i64| colour(&h, f, "Low").0[3];
    let run: Vec<f64> = (5..9).map(alpha).collect();
    for (got, want) in run.iter().zip([1.0, 0.8, 0.6, 0.4]) {
        assert!((got - want).abs() < 1e-9, "{run:?}");
    }
    assert_eq!((9..13).map(alpha).collect::<Vec<_>>(), run);
    assert_eq!((alpha(4), alpha(13)), (1.0, 1.0));
}

/// 06 §2.9: the switch changes drafts only, where every effect is as if it were not there and a mask is a drawing.
#[test]
fn the_switch_leaves_effects_out_of_drafts_only() {
    let (h, _) = squares();
    let clip = over(&h, "clipping", "Cut", &["Low"], json!({}));
    mask(&h, &clip, &["Top"]);
    over(&h, "shake", "Jolt", &["Cut"], json!({ "amplitude": 3 }));
    over(&h, "colourTransform", "Pale", &["Jolt"], json!({ "multAlpha": 0.5, "flatten": true }));
    let full = "flatten Pale{ clip Cut{ ~Top Low } }";
    assert_eq!((line(&h, 3, "final").as_str(), line(&h, 3, "draft").as_str()), (full, full));
    let before = picture(&h, 3);
    ok(&h, "fx.allEffects.set", json!({ "enabled": false }));
    assert_eq!(line(&h, 3, "final"), full);
    assert_eq!(line(&h, 3, "draft"), "Low Top");
    for r in items(&h, 3, "draft") {
        assert_eq!(r["worldMatrix"][3], json!(0.0), "nothing shakes");
        assert_eq!(r["colourTransform"], json!({ "mult": [1.0, 1.0, 1.0, 1.0], "add": [0.0, 0.0, 0.0, 0.0] }));
    }
    assert!(picture(&h, 3).rgba == before.rgba, "a final render never changes");
    let draft = |h: &_| {
        let p = json!({ "sceneId": INTRO, "frame": 3, "width": 480, "height": 270, "background": "transparent", "quality": "draft" });
        render(h, p)
    };
    let off = draft(&h);
    assert!(off.rgba != before.rgba);
    is(at(&off, -1.4, 0.0), solids(&h, 1)[0].1, 0, "the whole back square, in its place");
    ok(&h, "fx.allEffects.set", json!({ "enabled": true }));
    assert!(draft(&h).rgba == before.rgba, "on again: the final picture");
    // One state with the display options.
    assert_eq!(ok(&h, "anim.display.get", json!({}))["effects"], true);
    ok(&h, "fx.allEffects.set", json!({ "enabled": false }));
    assert_eq!(ok(&h, "anim.display.get", json!({}))["effects"], false);
}

// ----- order and nesting --------------------------------------------------------------------------------------------

/// SI-257: a scope stands among its neighbours at its effect's own depth; what it holds is sorted inside it.
#[test]
fn a_scope_stands_at_its_effects_depth() {
    let (h, _) = squares();
    let c = solids(&h, 1);
    square(&h, "Mid", 80.0, &c[0].0);
    let z = |name: &str, z: f64| {
        let p = json!({ "nodeIds": [el(name)], "target": "static", "position": { "z": z } });
        ok(&h, "anim.transform.set", p);
    };
    z("Low", 2.0);
    z("Mid", 1.0);
    assert_eq!(line(&h, 1, "final"), "Top Mid Low", "by depth");
    let fx = over(&h, "colourTransform", "Pale", &["Top", "Low"], json!({ "flatten": false }));
    assert_eq!(line(&h, 1, "final"), "Top Mid Low", "no picture of its own: each by its own depth");
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "flatten": true } }));
    assert_eq!(line(&h, 1, "final"), "flatten Pale{ Top Low } Mid", "the effect stands at depth 0");
    let peg =
        ok(&h, "element.create", json!({ "type": "peg", "name": "Lift", "sceneId": INTRO }))["elementIds"][0].clone();
    ok(&h, "element.parent.set", json!({ "elementIds": [fx], "parentId": peg }));
    z("Lift", 1.5);
    assert_eq!(line(&h, 1, "final"), "Mid flatten Pale{ Top Low }", "the effect's peg lifts it");
}

/// 06 §3.2 lines 299 to 302: `mult = m2 × m1`, `add = a2 + m2 × a1`, with no clamp between; an image takes what is
/// above it as one, and a clip's mask takes nothing.
#[test]
fn nested_colour_transforms_combine() {
    let (h, _) = squares();
    let half = json!({ "multRed": 0.5, "multAlpha": 0.5, "addRed": 10, "flatten": false });
    let bright = json!({ "multRed": 0.8, "addRed": 200, "addGreen": -30, "flatten": false });
    let both = ([0.4, 1.0, 1.0, 0.5], [110.0, -30.0, 0.0, 0.0]);
    let inner = over(&h, "colourTransform", "Inner", &["Low"], bright);
    let outer = over(&h, "colourTransform", "Outer", &["Inner"], half);
    let same = |got: ([f64; 4], [f64; 4]), want: ([f64; 4], [f64; 4])| {
        for i in 0..4 {
            assert!((got.0[i] - want.0[i]).abs() < 1e-9 && (got.1[i] - want.1[i]).abs() < 1e-9, "{got:?} {want:?}");
        }
    };
    same(colour(&h, 1, "Low"), both);
    // The inner one makes a picture: it takes the outer one with its own.
    ok(&h, "fx.params.set", json!({ "effectId": inner, "values": { "flatten": true } }));
    assert_eq!(line(&h, 1, "final"), "flatten Inner{ Low } Top");
    same(colour(&h, 1, "Inner"), both);
    same(colour(&h, 1, "Low"), NONE);
    // The outer one does: the inner one's is applied to the element, the outer one's to the picture.
    ok(&h, "fx.params.set", json!({ "effectId": inner, "values": { "flatten": false } }));
    ok(&h, "fx.params.set", json!({ "effectId": outer, "values": { "flatten": true } }));
    assert_eq!(line(&h, 1, "final"), "flatten Outer{ Low } Top");
    same(colour(&h, 1, "Outer"), ([0.5, 1.0, 1.0, 0.5], [10.0, 0.0, 0.0, 0.0]));
    same(colour(&h, 1, "Low"), ([0.8, 1.0, 1.0, 1.0], [200.0, -30.0, 0.0, 0.0]));
}

#[test]
fn a_colour_transform_goes_through_a_clip_and_around_a_blur() {
    let (h, [low, _]) = squares();
    let clip = over(&h, "clipping", "Cut", &["Low"], json!({}));
    mask(&h, &clip, &["Top"]);
    let pale = over(&h, "colourTransform", "Pale", &["Cut"], json!({ "multAlpha": 0.5, "flatten": false }));
    assert_eq!(line(&h, 1, "final"), "clip Cut{ ~Top Low }");
    assert_eq!((colour(&h, 1, "Low").0[3], colour(&h, 1, "Top").0[3]), (0.5, 1.0), "the mask is not faded");
    is(at(&picture(&h, 1), 0.0, 0.0), faded(low, 128), 1, "faded once");
    ok(&h, "element.parent.set", json!({ "elementIds": [el("Low")], "parentId": pale }));
    over(&h, "blur", "Haze", &["Low"], json!({ "radius": 4 }));
    ok(&h, "element.delete", json!({ "elementIds": [clip] }));
    assert_eq!(line(&h, 1, "final"), "flatten Pale{ blur Haze{ Low } } Top", "a blur's picture is faded as one");
    assert_eq!(colour(&h, 1, "Low"), NONE);
    assert_eq!(colour(&h, 1, "Top").0[3], 0.5, "what stood in the deleted clip's mask is the transform's now");
}

/// 06 §3.4 line 341: which of the shadow and its elements a colour transform above reaches.
#[test]
fn a_shadows_mode_says_what_a_colour_transform_above_reaches() {
    let (h, _) = squares();
    let shade = over(&h, "dropShadow", "Shade", &["Low"], json!({}));
    let pale = over(&h, "colourTransform", "Pale", &["Shade"], json!({ "multAlpha": 0.5, "flatten": false }));
    for (mode, list, element) in [
        ("drawingsOnly", "shadowPass Shade{ Low } Low Top", 0.5),
        ("shadowOnly", "flatten Pale{ shadowPass Shade{ Low } } Low Top", 1.0),
        ("drawingsAndShadow", "flatten Pale{ shadowPass Shade{ Low } } Low Top", 0.5),
    ] {
        ok(&h, "fx.params.set", json!({ "effectId": shade, "values": { "parentColourTransformMode": mode } }));
        assert_eq!(line(&h, 1, "final"), list, "{mode}");
        let id = ok(&h, "element.get", json!({ "elementId": el("Low") }))["id"].clone();
        let last = items(&h, 1, "final").into_iter().rfind(|r| r["elementId"] == id).unwrap();
        assert_eq!(last["colourTransform"]["mult"][3], element, "{mode}");
        assert_eq!(derived(&h, &shade, 1)["parentColourTransformModeApplies"], true);
    }
    // SI-258: under a picture of its own the mode changes nothing, and the effect says so.
    ok(&h, "fx.params.set", json!({ "effectId": pale, "values": { "flatten": true } }));
    let pictures: Vec<Vec<u8>> = ["drawingsOnly", "shadowOnly", "drawingsAndShadow"]
        .into_iter()
        .map(|mode| {
            ok(&h, "fx.params.set", json!({ "effectId": shade, "values": { "parentColourTransformMode": mode } }));
            assert_eq!(line(&h, 1, "final"), "flatten Pale{ shadowPass Shade{ Low } Low } Top");
            picture(&h, 1).rgba
        })
        .collect();
    assert!(pictures[0] == pictures[1] && pictures[1] == pictures[2]);
    assert_eq!(derived(&h, &shade, 1)["parentColourTransformModeApplies"], false);
    // Under a blur too, whose picture holds both.
    ok(&h, "fx.params.set", json!({ "effectId": pale, "values": { "flatten": false } }));
    over(&h, "blur", "Haze", &["Shade"], json!({ "radius": 3 }));
    assert_eq!(line(&h, 1, "final"), "flatten Pale{ blur Haze{ shadowPass Shade{ Low } Low } } Top");
    assert_eq!(derived(&h, &shade, 1)["parentColourTransformModeApplies"], false);
}

/// Scopes nest 32 deep; a 33rd is refused before any pixel, naming the effect.
#[test]
fn scopes_nest_to_their_bound() {
    let (h, _) = squares();
    let mut inner = "Low".to_owned();
    let mut last = String::new();
    for i in 1..=32 {
        let name = format!("F{i}");
        last = over(&h, "colourTransform", &name, &[&inner], json!({ "flatten": true }));
        inner = name;
    }
    let shot = json!({ "sceneId": INTRO, "frame": 1, "width": 96, "height": 54 });
    ok(&h, "render.frame.run", shot.clone());
    over(&h, "colourTransform", "F33", &[&inner], json!({ "flatten": true }));
    let e = err(&h, "render.frame.run", shot);
    assert_eq!((e.code.as_str(), &e.details["limit"]), ("limit.exceeded", &json!("effectNesting")), "{e:?}");
    assert_eq!((&e.details["max"], &e.details["actual"]), (&json!(32), &json!(33)));
    let named = e.details["effectId"].as_str().unwrap();
    assert!(h.snapshot().unwrap().unwrap().element(&tt_model::Id::parse(named).unwrap()).is_some(), "{last} {named}");
}

// ----- what other reads say -----------------------------------------------------------------------------------------

/// 06 §6.8: a click finds what is seen.
#[test]
fn a_click_finds_what_is_seen() {
    let (h, _) = squares();
    let clip = over(&h, "clipping", "Cut", &["Low"], json!({}));
    assert_eq!(hits(&h, 1, 1.0, 0.0), Vec::<String>::new(), "an empty mask hides it");
    mask(&h, &clip, &["Top"]);
    assert_eq!((hits(&h, 1, 0.0, 0.0), hits(&h, 1, 1.0, 0.0)), (vec!["Low".to_owned()], vec![]));
    ok(&h, "fx.params.set", json!({ "effectId": clip, "values": { "inverted": true } }));
    assert_eq!((hits(&h, 1, 0.0, 0.0), hits(&h, 1, 1.0, 0.0)), (vec![], vec!["Low".to_owned()]));
    let pale = over(&h, "colourTransform", "Pale", &["Cut"], json!({ "multAlpha": 0.1, "flatten": true }));
    assert_eq!(hits(&h, 1, 1.0, 0.0), ["Low"], "faint, but there");
    ok(&h, "fx.params.set", json!({ "effectId": pale, "values": { "multAlpha": 0 } }));
    assert_eq!(hits(&h, 1, 1.0, 0.0), Vec::<String>::new(), "faded out");
}

/// `describe_frame` names each element's effects, the nearest first, its opacity through them, and why one is not drawn.
#[test]
fn the_frames_description_names_the_effects() {
    let (h, _) = squares();
    let clip = over(&h, "clipping", "Cut", &["Low"], json!({}));
    mask(&h, &clip, &["Top"]);
    let pale = over(&h, "colourTransform", "Pale", &["Cut"], json!({ "multAlpha": 0.5, "flatten": true }));
    let d = ok(&h, "inspect.frame.describe", json!({ "sceneId": INTRO, "frame": 1 }));
    let find = |list: &str, name: &str| {
        let all = d[list].as_array().unwrap();
        all.iter().find(|e| e["name"] == name).unwrap_or_else(|| panic!("{name} in {d}")).clone()
    };
    let low = find("elements", "Low");
    near(&low["opacity"], 0.5, 1e-9, "its opacity");
    let ids: Vec<&Value> = low["effects"].as_array().unwrap().iter().map(|e| &e["effectId"]).collect();
    assert_eq!(ids, [&json!(clip), &json!(pale)]);
    assert_eq!(find("omitted", "Top")["reason"], "mask");
}

// ----- scenes without effects, and scopes that change nothing -------------------------------------------------------

/// The top-level elements with content, front to back.
fn content(h: &ExecutorHandle) -> Vec<String> {
    let doc = h.snapshot().unwrap().unwrap();
    let scene = doc.scenes().find(|s| s.name() == "Intro").unwrap();
    let mut names = Vec::new();
    for n in scene.tree() {
        let e = doc.element(&n.id).unwrap();
        if matches!(e.element_type().as_str(), "drawing" | "image" | "peg" | "skeleton") {
            names.push(e.name().clone());
        }
    }
    names
}

/// The scene on an opaque ground, whose file holds what was rendered: a clear pixel's colour is stored divided by its
/// alpha, which is known to a few levels only.
fn solid_ground(h: &ExecutorHandle, frame: i64) -> Img {
    render(h, json!({ "sceneId": INTRO, "frame": frame, "width": 480, "height": 270, "background": "#808080FF" }))
}

/// The largest difference of two pictures over the channels `of`, and how many values differ.
fn apart(a: &Img, b: &Img, of: std::ops::Range<usize>) -> (u8, usize) {
    let pairs = a.rgba.as_chunks::<4>().0.iter().zip(b.rgba.as_chunks::<4>().0.iter());
    let all = pairs.flat_map(|(p, q)| of.clone().map(move |i| p[i].abs_diff(q[i]))).filter(|d| *d > 0);
    all.fold((0, 0), |(worst, n), d| (worst.max(d), n + 1))
}

/// Ruling G-10 condition 2: a scope's box holds everything its content draws, so a clip whose mask fills the frame and
/// a transform that changes nothing give the earlier milestones' golden scenes back, within one level.
#[test]
fn a_scope_around_a_golden_draws_it_unchanged() {
    use crate::c33_support as scenes;
    type Scene = (&'static str, fn(&ExecutorHandle), i64);
    let all: [Scene; 5] = [
        ("staging", scenes::staging, 1),
        ("skinned", scenes::skinned, 1),
        ("roll", scenes::roll, 7),
        ("moving", scenes::moving, 9),
        ("edges", edges, 1),
    ];
    let mut seen = BTreeMap::new();
    for (name, setup, frame) in all {
        for ty in ["clipping", "colourTransform"] {
            let h = fixture();
            setup(&h);
            let (plain, ground) = (picture(&h, frame), solid_ground(&h, frame));
            assert!(plain.rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0), "{name} draws something");
            let names = content(&h);
            let of: Vec<&str> = names.iter().map(String::as_str).collect();
            if ty == "clipping" {
                let clip = over(&h, ty, "Around", &of, json!({}));
                let c = solids(&h, 1);
                square(&h, "Full", 3000.0, &c[0].0);
                mask(&h, &clip, &["Full"]);
            } else {
                over(&h, ty, "Around", &of, json!({ "flatten": true }));
            }
            let list = line(&h, frame, "final");
            assert!(list.contains(" Around{") && list.ends_with('}'), "{name}: {list}");
            let colour = apart(&ground, &solid_ground(&h, frame), 0..3);
            let alpha = apart(&plain, &picture(&h, frame), 3..4);
            assert!(colour.0 <= 1 && alpha.0 <= 1, "{name} in a {ty}: {colour:?} {alpha:?}");
            seen.insert(format!("{name} {ty}"), (colour, alpha));
        }
    }
    println!("{seen:?}");
}

/// Wide strokes with sharp turns, partly outside the frame, and a turned square at its corner.
fn edges(h: &ExecutorHandle) {
    clear(h);
    let c = solids(h, 2);
    let lines = ok(h, "element.create", json!({ "type": "drawing", "name": "Wide", "sceneId": INTRO }));
    let id = lines["elementIds"][0].clone();
    for i in 0..3_usize {
        let y = 200.0 - 200.0 * i as f64;
        ok(
            h,
            "draw.stroke.add",
            json!({ "elementId": id, "frame": 1, "kind": "pencil", "fit": false, "layer": "new",
            "thickness": 60, "colourId": c[i % 2].0,
            "points": [{ "x": -650, "y": y }, { "x": -400, "y": y + 120.0 }, { "x": -380, "y": y - 60.0 }, { "x": 640, "y": y }] }),
        );
    }
    let corner = square(h, "Corner", 120.0, &c[1].0);
    let p = json!({ "nodeIds": [corner], "target": "static", "position": { "x": 5.8, "y": 3.2 }, "rotation": 33, "skew": 20 });
    ok(h, "anim.transform.set", p);
}

/// 06 §6.8 line 874 (ruling G-35 item 3): what a colour transform makes clear is not picked, by the alpha the paint has
/// at the point. Each square is asked along a line, and a click finds it exactly where the picture shows it.
#[test]
fn what_a_colour_transform_makes_clear_is_not_picked() {
    let dir = crate::c13_support::tmp();
    let file = dir.join("ramp.png");
    // The alpha falls from 255 by 4 a column; a column is narrower than a pixel of the picture, so its smoothing between
    // two columns shows nothing the texel under the point does not.
    let ramp: Vec<u8> = (0..64 * 64).flat_map(|i| [40, 120, 200, 255 - 4 * u8::try_from(i % 64).unwrap()]).collect();
    std::fs::write(&file, tt_render::encode_png(&ramp, 64, 64).unwrap()).unwrap();
    let stops = json!([{ "position": 0, "rgba": "#2060A0FF" }, { "position": 1, "rgba": "#2060A000" }]);
    let paints = [
        ("solid", json!({ "rgba": "#20406040" }), -128, 0),
        ("solid", json!({ "rgba": "#20406040" }), -63, 16),
        ("solid", json!({ "rgba": "#20406040" }), -64, 0),
        ("linearGradient", json!({ "stops": stops }), -128, 8),
        // Its end reaches the corners (SI-064): half of it is 0.71 of the half side.
        ("radialGradient", json!({ "stops": stops }), -128, 12),
        ("texture", json!({ "image": file.to_string_lossy(), "tile": false }), -130, 8),
    ];
    for (kind, value, add, seen) in paints {
        let h = fixture();
        clear(&h);
        let c = json!({ "kind": kind, "value": value, "makeCurrent": false });
        let c = ok(&h, "colour.swatch.create", c)["colourId"].as_str().unwrap().to_owned();
        square(&h, "Low", 150.0, &c);
        over(&h, "colourTransform", "Thin", &["Low"], json!({ "addAlpha": add, "flatten": false }));
        let img = picture(&h, 1);
        let mut found = 0;
        for i in 0..16 {
            // More than a pixel from each place an alpha reaches zero at, and from the square's sides.
            let x = -1.35 + 0.18 * f64::from(i);
            let shown = at(&img, x, 0.1)[3] > 0;
            assert_eq!(!hits(&h, 1, x, 0.1).is_empty(), shown, "{kind}, alpha {add}, at {x}");
            found += usize::from(shown);
        }
        assert_eq!(found, seen, "{kind}, alpha {add}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The same for a pencil line, and under a flattening transform, where the picture of all the elements counts: two thin
/// ones over each other are seen where one alone is not.
#[test]
fn a_flattened_picture_is_picked_where_it_is_seen() {
    let h = fixture();
    clear(&h);
    let c = json!({ "kind": "solid", "value": { "rgba": "#20406040" }, "makeCurrent": false });
    let c = ok(&h, "colour.swatch.create", c)["colourId"].as_str().unwrap().to_owned();
    square(&h, "Low", 150.0, &c);
    square(&h, "Top", 50.0, &c);
    let fx = over(&h, "colourTransform", "Thin", &["Top", "Low"], json!({ "addAlpha": -80, "flatten": true }));
    let img = picture(&h, 1);
    assert!(at(&img, 0.1, 0.1)[3] > 0 && at(&img, 1.1, 0.1)[3] == 0);
    assert_eq!((hits(&h, 1, 0.1, 0.1), hits(&h, 1, 1.1, 0.1)), (vec!["Top".to_owned(), "Low".to_owned()], vec![]));
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "flatten": false } }));
    assert_eq!(hits(&h, 1, 0.1, 0.1), Vec::<String>::new(), "each by itself is clear");
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "addAlpha": 0 } }));
    assert_eq!(hits(&h, 1, 1.1, 0.1), ["Low"]);

    let line = json!({ "elementId": el("Low"), "frame": 1, "kind": "pencil", "fit": false, "layer": "new",
        "thickness": 20, "colourId": c, "points": [{ "x": -250, "y": 200 }, { "x": 250, "y": 200 }] });
    ok(&h, "draw.stroke.add", line);
    assert_eq!(hits(&h, 1, 2.1, 2.0), ["Low"], "a line");
    ok(&h, "fx.params.set", json!({ "effectId": fx, "values": { "addAlpha": -64 } }));
    assert_eq!((at(&picture(&h, 1), 2.1, 2.0)[3], hits(&h, 1, 2.1, 2.0).len()), (0, 0), "a clear one");
}

/// Puts the product's bound back, also when a test fails.
struct Unbound;

impl Drop for Unbound {
    fn drop(&mut self) {
        tt_executor::hooks::set_held_texture_bound(0);
    }
}

/// Ruling G-35 item 4: the textures as read and what a colour transform makes of them are one account, checked whichever
/// comes next. Two textures, one of them transformed, are three; a byte less refuses, in both drawing orders. (The hook
/// is the process's: the other tests here hold less than this bound.)
#[test]
fn one_account_holds_the_textures_read_and_the_transformed_ones() {
    let dir = crate::c13_support::tmp();
    let _put_back = Unbound;
    let one = 64 * 64 * 4;
    for transformed in ["Low", "Top"] {
        let h = fixture();
        clear(&h);
        for (name, half, rgb) in [("Low", 150.0, [200u8, 40, 40]), ("Top", 50.0, [40, 40, 200])] {
            let file = dir.join(format!("{name}-{transformed}.png"));
            let px: Vec<u8> = (0..64 * 64).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
            std::fs::write(&file, tt_render::encode_png(&px, 64, 64).unwrap()).unwrap();
            let c = json!({ "kind": "texture", "value": { "image": file.to_string_lossy() }, "makeCurrent": false });
            let c = ok(&h, "colour.swatch.create", c)["colourId"].as_str().unwrap().to_owned();
            square(&h, name, half, &c);
        }
        over(&h, "colourTransform", "Tinted", &[transformed], json!({ "addGreen": 90, "flatten": false }));
        let call = || {
            let p = json!({ "sceneId": INTRO, "frame": 1, "width": 480, "height": 270, "quality": "final" });
            run(&h, "render.frame.run", p)
        };
        tt_executor::hooks::set_held_texture_bound(0);
        let free = call().result.unwrap()["pixelsSha256"].clone();
        tt_executor::hooks::set_held_texture_bound(3 * one);
        assert_eq!(call().result.unwrap()["pixelsSha256"], free, "{transformed}");
        tt_executor::hooks::set_held_texture_bound(3 * one - 1);
        let e = call().error.unwrap();
        let held = json!({ "limit": 3 * one - 1, "held": 2 * one, "next": one });
        assert_eq!((e.code.as_str(), &*e.details), ("limit.exceeded", &held), "{transformed}");
        tt_executor::hooks::set_held_texture_bound(0);
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Ruling G-35 items 6 and 9: under a Shake an effect's place in the list and the shadow's derived matrix are where the
/// picture has them: the matrix takes the element's place in the list to its shadow's.
#[test]
fn a_shadow_under_a_shake_reads_where_it_is_drawn() {
    let (h, _) = squares();
    let fx = over(&h, "dropShadow", "Shade", &["Low"], json!({ "colour": "#FF0000FF", "opacity": 50 }));
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "scale": { "x": 0.5, "y": 2 }, "skew": 20 }));
    over(&h, "shake", "Jolt", &["Shade"], json!({ "axis": "xy", "amplitude": 3, "waveTime": 8 }));
    let place =
        |r: &Value| -> Vec<f64> { r["worldMatrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect() };
    let mut moved = 0;
    for frame in 1..=8 {
        let rows = items(&h, frame, "final");
        let top = row(&h, frame, "Top")["elementId"].clone();
        let drawn: Vec<&Value> = rows.iter().filter(|r| r["drawingId"].is_string() && r["elementId"] != top).collect();
        assert_eq!(drawn.len(), 2, "its shadow and itself");
        let (shadow, own) = (place(drawn[0]), place(drawn[1]));
        let scope = place(rows.iter().find(|r| r["kind"] == "scopeBegin").unwrap());
        // The effect's own place has no transform: it is the displacement alone, and so is the element's.
        assert_eq!((scope[3], scope[7]), (own[3], own[7]), "frame {frame}");
        moved += usize::from(own[3].abs() + own[7].abs() > 0.05);
        let m: Vec<f64> =
            derived(&h, &fx, frame)["matrix"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        for (r, c) in (0..4).flat_map(|r| (0..4).map(move |c| (r, c))) {
            let to: f64 = (0..4).map(|k| m[4 * r + k] * own[4 * k + c]).sum();
            assert!((to - shadow[4 * r + c]).abs() < 1e-6, "frame {frame}, {r} {c}: {to} {}", shadow[4 * r + c]);
        }
    }
    assert!(moved > 2, "the shake moves them");
}

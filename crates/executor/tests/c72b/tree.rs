//! The scene answer's `draws` (form 1.11, `docs/canvas-format.md` §24) against what an agent reads of the same frame
//! (`fx.renderList.get`, quality draft), the camera's projection worked out apart from the compositor's.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{project, solids, square};
use crate::common::*;
use crate::support::*;

/// One drawing, or one end of a scope, of a picture.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// The element, in a mask, where three points of its plane stand in output pixels, its colour transform.
    Draw(String, bool, [(f64, f64); 3], [f64; 8]),
    Begin(String, String, bool, [f64; 8]),
    End,
}

const PLAIN: [f64; 8] = [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
/// Points of a drawing's plane, fields.
const POINTS: [(f64, f64); 3] = [(0.0, 0.0), (1.0, 0.25), (-0.5, 1.5)];

fn text(v: &Value) -> String {
    v.as_str().unwrap().to_owned()
}

fn colour(v: &Value) -> [f64; 8] {
    if v.is_null() {
        return PLAIN;
    }
    std::array::from_fn(|i| if i < 4 { v["mult"][i].as_f64().unwrap() } else { v["add"][i - 4].as_f64().unwrap() })
}

type M = [f64; 6];

fn m6(v: &Value) -> M {
    std::array::from_fn(|i| v[i].as_f64().unwrap())
}

fn through(m: &M, p: (f64, f64)) -> (f64, f64) {
    (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5])
}

/// The point that `m` takes to `p`.
fn back(m: &M, p: (f64, f64)) -> (f64, f64) {
    let (x, y, d) = (p.0 - m[4], p.1 - m[5], m[0] * m[3] - m[1] * m[2]);
    ((m[3] * x - m[2] * y) / d, (m[0] * y - m[1] * x) / d)
}

/// The steps of the window's answer, a copy's place worked out as the format says.
fn window(scene: &Value) -> Vec<Step> {
    fn walk(scene: &Value, draws: &Value, mask: bool, passes: &mut Vec<(String, M)>, out: &mut Vec<Step>) {
        for d in draws.as_array().unwrap() {
            if let Some(kind) = d["scope"].as_str() {
                let effect = text(&d["effectId"]);
                out.push(Step::Begin(kind.to_owned(), effect.clone(), mask, colour(&d["colour"])));
                let pass = kind == "shadowPass";
                if pass {
                    passes.push((effect, m6(&d["matrix"])));
                }
                if kind == "clip" {
                    walk(scene, &d["mask"], true, passes, out);
                }
                walk(scene, &d["draws"], mask, passes, out);
                if pass {
                    passes.pop();
                }
                out.push(Step::End);
                continue;
            }
            let e = &scene["entries"][d["entry"].as_u64().unwrap() as usize];
            let copy = d["copy"].as_array().cloned().unwrap_or_default();
            // The shadows around it, each once, the innermost first.
            let names: Vec<String> = copy.iter().map(|c| text(&c["effectId"])).collect();
            let around: Vec<String> = passes.iter().rev().map(|(id, _)| id.clone()).collect();
            assert_eq!(names, around);
            let at = POINTS.map(|(x, y)| {
                let mut p = through(&m6(&e["matrix"]), (x * 100.0, y * 100.0));
                for (c, (_, m)) in copy.iter().zip(passes.iter().rev()) {
                    let plane = m6(&c["plane"]);
                    p = through(&plane, through(m, back(&plane, p)));
                }
                p
            });
            out.push(Step::Draw(text(&e["elementId"]), mask, at, colour(&d["colour"])));
        }
    }
    let mut out = Vec::new();
    walk(scene, &scene["draws"], false, &mut Vec::new(), &mut out);
    out
}

/// The steps of the agent's read.
fn agent(h: &ExecutorHandle, frame: u32, size: (f64, f64)) -> Vec<Step> {
    let p = json!({ "sceneId": INTRO, "frame": frame, "quality": "draft" });
    let items = ok(h, "fx.renderList.get", p)["items"].as_array().unwrap().clone();
    let place = |w: &Value| {
        let w: Vec<f64> = w.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        POINTS.map(|(x, y)| {
            let at = |r: usize| w[4 * r] * x + w[4 * r + 1] * y + w[4 * r + 3];
            project(at(0), at(1), at(2), size.0, size.1).unwrap()
        })
    };
    items
        .iter()
        .map(|r| {
            let (mask, colour) = (r["role"] == "mask", colour(&r["colourTransform"]));
            match r["kind"].as_str().unwrap() {
                "scopeBegin" => Step::Begin(text(&r["scope"]), text(&r["effectId"]), mask, colour),
                "scopeEnd" => Step::End,
                _ => Step::Draw(text(&r["elementId"]), mask, place(&r["worldMatrix"]), colour),
            }
        })
        .collect()
}

/// The window's picture is the agent's: the same steps, places within a thousandth of a pixel.
fn agrees(h: &ExecutorHandle, frame: u32, what: &str) -> Value {
    ok(h, "app.context.set", json!({ "frame": frame }));
    let s = scene(h);
    let size = (s["camera"]["size"][0].as_f64().unwrap(), s["camera"]["size"][1].as_f64().unwrap());
    let (ours, theirs) = (window(&s), agent(h, frame, size));
    assert_eq!(ours.len(), theirs.len(), "{what}: {ours:?}\n{theirs:?}");
    for (a, b) in ours.iter().zip(&theirs) {
        match (a, b) {
            (Step::Draw(e1, m1, p1, c1), Step::Draw(e2, m2, p2, c2)) => {
                assert_eq!((e1, m1), (e2, m2), "{what}");
                for (p, q) in p1.iter().zip(p2) {
                    assert!((p.0 - q.0).abs() < 1e-3 && (p.1 - q.1).abs() < 1e-3, "{what}: {p:?} {q:?}");
                }
                for (i, (x, y)) in c1.iter().zip(c2).enumerate() {
                    let y = if i < 4 { *y } else { y.clamp(-255.0, 255.0) };
                    assert!((x - y).abs() < 1e-6, "{what}: {c1:?} {c2:?}");
                }
            }
            _ => assert_eq!(a, b, "{what}"),
        }
    }
    s
}

/// The names of the entries that carry `effectOnly`.
fn effect_only(h: &ExecutorHandle, s: &Value) -> Vec<String> {
    let doc = h.snapshot().unwrap().unwrap();
    let name = |v: &Value| doc.element(&tt_model::Id::parse(v.as_str().unwrap()).unwrap()).unwrap().name().clone();
    let es = s["entries"].as_array().unwrap();
    es.iter().filter(|e| e["effectOnly"] == true).map(|e| name(&e["elementId"])).collect()
}

/// Without an effect that changes the picture there is no tree, and every entry is the composition's own.
#[test]
fn a_scene_without_effects_has_no_draws() {
    let h = squares();
    let s = scene(&h);
    assert_eq!(s["sceneForm"], "1.11");
    assert!(s.get("draws").is_none() && s.get("drawsLimit").is_none(), "{s}");
    assert_eq!(s["entries"].as_array().unwrap().len(), 2);
    // A shake moves the elements, so their own matrices say all.
    over(&h, "shake", "Jolt", &["Low"], json!({ "amplitude": 2 }));
    ok(&h, "app.context.set", json!({ "frame": 4 }));
    let shaken = scene(&h);
    assert!(shaken.get("draws").is_none());
    assert_ne!(shaken["entries"][0]["matrix"], s["entries"][0]["matrix"]);
}

/// Each scope alone, its mask and its copies placed, over elements turned and at depths of their own.
#[test]
fn each_effect_is_drawn_as_the_renderer_draws_it() {
    let h = squares();
    place(&h, "Low", -0.5, 0.25, -1.0, 20.0);
    place(&h, "Top", 0.5, 0.0, 1.5, -10.0);
    let fx = over(&h, "colourTransform", "Pale", &["Low"], json!({ "multAlpha": 0.5, "addRed": 40, "flatten": false }));
    let s = agrees(&h, 1, "colour");
    assert_eq!(s["draws"].as_array().unwrap().len(), 2, "no scope: {}", s["draws"]);
    set(&h, &fx, json!({ "flatten": true }));
    agrees(&h, 1, "flatten");
    ok(&h, "element.delete", json!({ "elementIds": [fx] }));

    let fx = over(&h, "clipping", "Cut", &["Low"], json!({ "inverted": true }));
    mask(&h, &fx, &["Top"]);
    let s = agrees(&h, 1, "clip");
    assert_eq!((&s["draws"][0]["scope"], &s["draws"][0]["inverted"]), (&json!("clip"), &json!(true)));
    assert_eq!(effect_only(&h, &s), ["Top"], "the mask's element is an entry, drawn in the mask only");
    ok(&h, "element.delete", json!({ "elementIds": [fx] }));

    let fx = over(&h, "blur", "Haze", &["Low", "Top"], json!({ "radius": 12.5 }));
    let s = agrees(&h, 1, "blur");
    assert!((s["draws"][0]["radius"].as_f64().unwrap() - 12.5).abs() < 1e-9 && s["draws"][0].get("angle").is_none());
    set(&h, &fx, json!({ "radial": false, "angle": 35 }));
    assert_eq!(agrees(&h, 1, "a line's blur")["draws"][0]["angle"], 35.0);
    ok(&h, "element.delete", json!({ "elementIds": [fx] }));

    let params = json!({ "opacity": 40, "colour": "#102030", "hideElements": false });
    let fx = over(&h, "dropShadow", "Shade", &["Low", "Top"], params);
    lift(&h, "Shade", "Holder");
    place(&h, "Holder", 0.3, -0.2, 0.5, 15.0);
    let m = json!({ "xAxis": { "x": 1.1, "y": 0.2 }, "yAxis": { "x": -0.4, "y": 0.7 }, "origin": { "x": 0.5, "y": -0.75 } });
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "matrix": m }));
    let s = agrees(&h, 1, "shadow");
    let pass = s["draws"].as_array().unwrap().iter().find(|d| d["scope"] == "shadowPass").unwrap();
    assert_eq!((&pass["rgb"], &pass["opacity"]), (&json!([16, 32, 48]), &json!(0.4)));
    let planes: Vec<&Value> = pass["draws"].as_array().unwrap().iter().map(|d| &d["copy"][0]["plane"]).collect();
    assert_ne!(planes[0], planes[1], "each copy has the plane of its own depth");
    assert_eq!(effect_only(&h, &s), Vec::<String>::new());
    set(&h, &fx, json!({ "hideElements": true }));
    assert_eq!(effect_only(&h, &agrees(&h, 1, "the shadow alone")), ["Low", "Top"]);
}

/// Effects in effects, in both orders, under a peg that turns, with a shake between.
#[test]
fn nested_effects_are_drawn_as_the_renderer_draws_them() {
    let h = squares();
    let c = solids(&h, 1);
    square(&h, "Mid", 80.0, &c[0].0);
    place(&h, "Low", 0.0, 0.5, -1.0, 0.0);
    place(&h, "Mid", 0.25, 0.0, 0.75, 30.0);
    let inner = over(&h, "dropShadow", "Inner", &["Low", "Mid"], json!({ "opacity": 60 }));
    let cut = over(&h, "clipping", "Cut", &["Inner"], json!({}));
    mask(&h, &cut, &["Top"]);
    agrees(&h, 1, "a shadow in a clip");
    let outer = over(&h, "dropShadow", "Outer", &["Cut"], json!({ "opacity": 80 }));
    let skewed =
        json!({ "effectId": outer, "offset": { "x": -0.5, "y": 0.25 }, "scale": { "x": 1.25, "y": 0.5 }, "skew": 20 });
    ok(&h, "fx.dropShadow.transform.set", skewed);
    let s = agrees(&h, 1, "a clip and a shadow in a shadow");
    assert!(s["draws"].to_string().matches("\"copy\"").count() >= 5, "{}", s["draws"]);
    over(&h, "shake", "Jolt", &["Outer"], json!({ "amplitude": 3, "axis": "xyz" }));
    over(&h, "colourTransform", "Pale", &["Jolt"], json!({ "multRed": 0.5, "addGreen": 250, "flatten": false }));
    over(&h, "colourTransform", "Again", &["Pale"], json!({ "multGreen": 0.9, "addGreen": 200, "flatten": false }));
    over(&h, "blur", "Haze", &["Again"], json!({ "radius": 3 }));
    lift(&h, "Haze", "Lift");
    place(&h, "Lift", 0.5, 0.25, 0.5, 25.0);
    for frame in [1, 3, 6] {
        let s = agrees(&h, frame, "everything");
        let depth = s["draws"].to_string().matches("\"scope\"").count();
        assert!(depth >= 5, "{}", s["draws"]);
    }
    visible(&h, &inner, false);
    agrees(&h, 1, "a hidden effect hides what is under it");
}

/// Out of its span, hidden, or with the all-effects switch off, an effect leaves no scope; switched off a mask is content.
#[test]
fn an_effect_that_does_not_act_leaves_no_scope() {
    let h = squares();
    let fx = over(&h, "clipping", "Cut", &["Low"], json!({}));
    mask(&h, &fx, &["Top"]);
    assert!(scene(&h).get("draws").is_some());
    ok(&h, "fx.timing.set", json!({ "effectId": fx, "startFrame": 5, "duration": 4 }));
    let s = scene(&h);
    assert!(s.get("draws").is_none(), "{s}");
    assert_eq!(s["entries"].as_array().unwrap().len(), 1, "the mask is no content outside the span");
    ok(&h, "app.context.set", json!({ "frame": 5 }));
    assert!(scene(&h).get("draws").is_some());
    ok(&h, "fx.allEffects.set", json!({ "enabled": false }));
    let s = scene(&h);
    assert!(s.get("draws").is_none());
    assert_eq!(s["entries"].as_array().unwrap().len(), 2, "as if no effect existed");
}

/// The view shows the table around the frame, so what stands outside it is in the tree too.
#[test]
fn what_is_outside_the_frame_stays_in_the_tree() {
    let h = squares();
    over(&h, "colourTransform", "Pale", &["Low"], json!({ "multAlpha": 0.5, "flatten": true }));
    place(&h, "Low", 40.0, 0.0, 0.0, 0.0);
    let p = json!({ "sceneId": INTRO, "frame": 1, "quality": "draft" });
    assert_eq!(ok(&h, "fx.renderList.get", p)["items"].as_array().unwrap().len(), 1, "the renderer draws Top only");
    let s = scene(&h);
    let low = s["draws"].as_array().unwrap().iter().find(|d| d["scope"] == "flatten").unwrap();
    assert_eq!(low["draws"].as_array().unwrap().len(), 1);
}

/// 02 §10.5: the current drawing comes forward with the outermost part that holds it, its clip and its shadow whole.
#[test]
fn the_current_drawing_comes_forward_with_its_effects() {
    let h = squares();
    let c = solids(&h, 1);
    square(&h, "Mid", 80.0, &c[0].0);
    over(&h, "dropShadow", "Shade", &["Low"], json!({}));
    let fx = over(&h, "clipping", "Cut", &["Mid"], json!({}));
    mask(&h, &fx, &["Top"]);
    let order = |h: &ExecutorHandle| -> Vec<String> {
        let s = scene(h);
        let doc = h.snapshot().unwrap().unwrap();
        let name = |v: &Value| doc.element(&tt_model::Id::parse(v.as_str().unwrap()).unwrap()).unwrap().name().clone();
        let draws = s["draws"].as_array().unwrap().clone();
        draws
            .iter()
            .map(|d| match d["scope"].as_str() {
                Some(_) => name(&d["effectId"]),
                None => name(&s["entries"][d["entry"].as_u64().unwrap() as usize]["elementId"]),
            })
            .collect()
    };
    ok(&h, "app.context.set", json!({ "elementId": el("Low") }));
    let before = order(&h);
    assert_eq!(before.len(), 3, "{before:?}");
    ok(&h, "drawAid.currentOnTop.set", json!({ "enabled": true }));
    assert_eq!(order(&h), ["Cut", "Shade", "Low"], "from {before:?}");
    ok(&h, "app.context.set", json!({ "elementId": el("Mid") }));
    assert_eq!(order(&h), ["Shade", "Low", "Cut"]);
    ok(&h, "app.context.set", json!({ "elementId": el("Top") }));
    assert_eq!(order(&h), ["Shade", "Low", "Cut"], "a mask's element brings its clip");
}

/// A selected hidden element the view keeps visible (02 §10.7) stays in its place in the tree, and shapes no clip.
#[test]
fn a_hidden_element_kept_visible_is_in_the_tree() {
    let h = squares();
    let shade = over(&h, "dropShadow", "Shade", &["Low", "Top"], json!({}));
    visible(&h, &el("Top"), false);
    ok(&h, "drawAid.selectionDisplay.set", json!({ "keepSelectionVisible": true, "outlineOnSelection": false }));
    let drawn = |s: &Value| s["draws"].to_string().matches("\"entry\"").count();
    assert_eq!(drawn(&scene(&h)), 2, "Low and its shadow");
    ok(&h, "element.select", json!({ "elementIds": [el("Top")] }));
    let s = scene(&h);
    assert_eq!(drawn(&s), 3, "Top too, without a shadow: {}", s["draws"]);
    assert_eq!(effect_only(&h, &s), Vec::<String>::new());
    visible(&h, &shade, true);
}

/// The bounds the window's reader checks are never passed: past one the answer says so and has no tree, its entries as
/// without effects.
#[test]
fn the_tree_is_bounded() {
    let h = squares();
    let mut inner = "Low".to_owned();
    for i in 1..=32 {
        let name = format!("F{i}");
        over(&h, "colourTransform", &name, &[&inner], json!({ "flatten": true }));
        inner = name;
    }
    agrees(&h, 1, "32 deep");
    over(&h, "colourTransform", "F33", &[&inner], json!({ "flatten": true }));
    let s = scene(&h);
    assert!(s.get("draws").is_none());
    assert_eq!(s["drawsLimit"], "effectNesting");
    assert_eq!((s["entries"].as_array().unwrap().len(), effect_only(&h, &s).len()), (2, 0));

    // A shadow draws what it holds again: 15 of them, one in the other, over one drawing are 65,535 parts.
    let h = squares();
    let c = solids(&h, 1);
    square(&h, "Mid", 80.0, &c[0].0);
    let mut inner = "Low".to_owned();
    for i in 1..=15 {
        let name = format!("S{i}");
        over(&h, "dropShadow", &name, &[&inner], json!({}));
        inner = name;
    }
    visible(&h, &el("Mid"), false);
    let s = scene(&h);
    let parts = |s: &Value| {
        s["draws"].to_string().matches("\"entry\"").count() + s["draws"].to_string().matches("\"scope\"").count()
    };
    assert_eq!(parts(&s), 65_536);
    visible(&h, &el("Mid"), true);
    assert_eq!(scene(&h)["drawsLimit"], "draws");
}

/// The views' blur has the final renderer's boxes: the kernel's side of the table in
/// `desktop/src/canvas/scopes.test.ts`.
#[test]
fn the_views_boxes_are_the_renderers() {
    use tt_render::scope::Kernel;
    let of = |radius: f64| match Kernel::new(radius, None) {
        Kernel::None => (0, 0),
        Kernel::Boxes { core, end } => (core, end),
        Kernel::Line { .. } => panic!("no line"),
    };
    assert_eq!([0.1, 1.0, 2.0, 8.0, 30.0, 100.0].map(of), [(0, 0), (0, 5), (0, 22), (2, 36), (9, 122), (32, 213)]);
}

/// The kernel's own capture of the Camera view puts the current drawing on top as the view does.
#[test]
fn a_capture_has_the_current_drawing_on_top() {
    let h = squares();
    let shot = |h: &ExecutorHandle| ok(h, "inspect.screenshot", json!({ "target": "cameraView" }))["sha256"].clone();
    ok(&h, "app.context.set", json!({ "elementId": el("Low") }));
    let plain = shot(&h);
    ok(&h, "drawAid.currentOnTop.set", json!({ "enabled": true }));
    let low = shot(&h);
    assert_ne!(low, plain, "Low covers Top");
    ok(&h, "app.context.set", json!({ "elementId": el("Top") }));
    assert_eq!(shot(&h), plain, "Top is on top already");
    visible(&h, &el("Top"), false);
    assert_eq!(shot(&h), low, "Low alone");
}

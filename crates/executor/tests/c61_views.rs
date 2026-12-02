//! M6 C6.1a (builder): the Top and Side views (design note 1 §8: V-T2 to V-T6), the staging overlays and their one
//! sampling function with `anim.path.sample` (ruling F-4; design note 2 §5, T6), and the Top / Side headless picture.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn answer(h: &ExecutorHandle, view: &str) -> Value {
    serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap()
}

fn to_view(h: &ExecutorHandle, view: &str, p: [f64; 3]) -> (f64, f64) {
    let r = ok(
        h,
        "anim.view.coords.get",
        json!({"viewId": view, "points": [{"x": p[0], "y": p[1], "z": p[2]}], "from": "scene"}),
    );
    (r["points"][0]["x"].as_f64().unwrap(), r["points"][0]["y"].as_f64().unwrap())
}

fn near(a: (f64, f64), b: (f64, f64), tol: f64, what: &str) {
    assert!((a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol, "{what}: {a:?} vs {b:?}");
}

/// 4 x 4 row-major, column vectors (05 §2.1).
fn apply4(m: &Value, p: [f64; 3]) -> [f64; 3] {
    let m: Vec<f64> = m.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    [
        m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
        m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
        m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
    ]
}

/// V-T2 (05 §3.3-§3.4 lines 332, 341): Top: screen right = +X, screen up = −Z; Side: screen right = −Z, screen up = +Y;
/// the axis a view does not show leaves the point where it is (SI-227).
#[test]
fn the_axes_and_signs_are_05s() {
    let h = fixture();
    let o = to_view(&h, "topView", [0.0, 0.0, 0.0]);
    let x = to_view(&h, "topView", [1.0, 0.0, 0.0]);
    let z = to_view(&h, "topView", [0.0, 0.0, 1.0]);
    let y = to_view(&h, "topView", [0.0, 5.0, 0.0]);
    assert!(x.0 > o.0 && (x.1 - o.1).abs() < 1e-9, "Top: +X right");
    assert!(z.1 > o.1 && (z.0 - o.0).abs() < 1e-9, "Top: −Z up, so +Z down (the camera toward the bottom)");
    near(y, o, 1e-9, "Top: Y is the depth axis");
    let o = to_view(&h, "sideView", [0.0, 0.0, 0.0]);
    let z = to_view(&h, "sideView", [0.0, 0.0, 1.0]);
    let y = to_view(&h, "sideView", [0.0, 1.0, 0.0]);
    let x = to_view(&h, "sideView", [5.0, 0.0, 0.0]);
    assert!(z.0 < o.0, "Side: −Z right, so +Z left (the camera at the left)");
    assert!(y.1 < o.1, "Side: +Y up");
    near(x, o, 1e-9, "Side: X is the depth axis");
    // SI-227: at zoom 1 a field has the default camera's pixels per field at the table plane (width ÷ 12).
    let w = ok(&h, "anim.camera.get", json!({}))["resolution"]["w"].as_f64().unwrap();
    let top = answer(&h, "topView");
    assert!((top["ortho"]["pixelsPerField"].as_f64().unwrap() - w / 12.0).abs() < 1e-9);
}

/// V-T2: view points round-trip through scene points with the depth axis given.
#[test]
fn coordinates_round_trip_in_both_views() {
    let h = fixture();
    ok(&h, "view.zoom.set", json!({"viewId": "topView", "zoom": 2.0}));
    ok(&h, "view.rotation.set", json!({"viewId": "sideView", "degrees": 30}));
    for (view, axis) in [("topView", "y"), ("sideView", "x")] {
        let s = ok(
            &h,
            "anim.view.coords.get",
            json!({"viewId": view, "points": [{"x": 123.0, "y": 45.0}], "from": "view", "depth": 1.5}),
        );
        assert_eq!(s["points"][0][axis].as_f64(), Some(1.5), "{view}: depth is the {axis} axis");
        let p = &s["points"][0];
        let back = to_view(&h, view, [p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap(), p["z"].as_f64().unwrap()]);
        near(back, (123.0, 45.0), 1e-9, view);
        // view.coordinates.convert takes the visible axes' scene values (SI-227).
        let c = ok(
            &h,
            "view.coordinates.convert",
            json!({"viewId": view, "point": {"x": 10.0, "y": 20.0}, "from": "view", "to": "scene"}),
        );
        let v = ok(
            &h,
            "view.coordinates.convert",
            json!({"viewId": view, "point": c["point"], "from": "scene", "to": "view"}),
        );
        near((v["point"]["x"].as_f64().unwrap(), v["point"]["y"].as_f64().unwrap()), (10.0, 20.0), 1e-9, view);
    }
}

/// V-T3 (CV6): every segment is the element's world bounds through the view's mapping.
#[test]
fn segments_are_the_elements_world_bounds_edge_on() {
    let h = fixture();
    ok(&h, "app.frame.set", json!({"frame": 5}));
    let bob = id(&h, BOB);
    let e = ok(&h, "anim.evaluate", json!({"nodeIds": [BOB], "frames": [5], "include": ["bounds", "world"]}));
    let b = &e["frames"][0]["nodes"][0]["bounds"];
    for view in ["topView", "sideView"] {
        let a = answer(&h, view);
        let seg = a["segments"].as_array().unwrap().iter().find(|s| s["elementId"] == json!(bob)).cloned().unwrap();
        let xs: Vec<f64> = seg["outline"].as_array().unwrap().iter().map(|p| p[0].as_f64().unwrap()).collect();
        let ys: Vec<f64> = seg["outline"].as_array().unwrap().iter().map(|p| p[1].as_f64().unwrap()).collect();
        let (lo, hi) =
            (xs.iter().copied().fold(f64::INFINITY, f64::min), xs.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let z = b["z"].as_f64().unwrap();
        let (bx0, by0, bx1, by1) = (
            b["minX"].as_f64().unwrap(),
            b["minY"].as_f64().unwrap(),
            b["maxX"].as_f64().unwrap(),
            b["maxY"].as_f64().unwrap(),
        );
        if view == "topView" {
            let (p0, p1) = (to_view(&h, view, [bx0, 0.0, z]), to_view(&h, view, [bx1, 0.0, z]));
            assert!(
                (lo - p0.0.min(p1.0)).abs() < 1e-6 && (hi - p0.0.max(p1.0)).abs() < 1e-6,
                "{view}: {xs:?} vs {p0:?} {p1:?}"
            );
            assert!(
                ys.iter().all(|y| (y - p0.1).abs() < 1e-6),
                "a cel facing the camera is a horizontal line at its Z"
            );
        } else {
            let (p0, p1) = (to_view(&h, view, [0.0, by0, z]), to_view(&h, view, [0.0, by1, z]));
            let (ylo, yhi) = (
                ys.iter().copied().fold(f64::INFINITY, f64::min),
                ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            );
            assert!((ylo - p0.1.min(p1.1)).abs() < 1e-6 && (yhi - p0.1.max(p1.1)).abs() < 1e-6, "{view}");
            assert!(xs.iter().all(|x| (x - p0.0).abs() < 1e-6), "Side: a vertical line at its Z");
        }
    }
}

/// V-T4: pan and zoom move the plane mapping as the view transform says; `anim.view.get` reads them.
#[test]
fn pan_and_zoom_move_the_plane_mapping() {
    let h = fixture();
    let a = answer(&h, "topView")["ortho"]["planeToView"].clone();
    ok(&h, "view.zoom.set", json!({"viewId": "topView", "zoom": 2.0}));
    let b = answer(&h, "topView")["ortho"]["planeToView"].clone();
    assert!((b[0].as_f64().unwrap() - 2.0 * a[0].as_f64().unwrap()).abs() < 1e-9, "{a} {b}");
    ok(&h, "view.pan.set", json!({"viewId": "topView", "centre": {"x": 3.0, "y": -2.0}}));
    let v = ok(&h, "anim.view.get", json!({"viewId": "topView"}));
    assert_eq!(
        (v["pan"]["x"].as_f64(), v["pan"]["y"].as_f64(), v["zoom"].as_f64()),
        (Some(3.0), Some(-2.0), Some(2.0))
    );
    let c = to_view(&h, "topView", [3.0, 0.0, 2.0]);
    let size = ok(&h, "view.list", json!({}));
    let w = size.as_array().unwrap().iter().find(|w| w["viewId"] == "topView").cloned().unwrap();
    near(
        c,
        (w["size"]["width"].as_f64().unwrap() / 2.0, w["size"]["height"].as_f64().unwrap() / 2.0),
        1e-9,
        "the pan centre is the view's centre",
    );
}

/// The cameras of a Top / Side view (05 lines 335, 343): the current one flagged, its wedge drawn.
#[test]
fn the_camera_and_its_wedge_are_drawn() {
    let h = fixture();
    let cam = ok(&h, "anim.camera.current.get", json!({}))["cameraId"].clone();
    for view in ["topView", "sideView"] {
        let a = answer(&h, view);
        let c = a["cameras"].as_array().unwrap().iter().find(|c| c["elementId"] == cam).cloned().unwrap();
        assert_eq!(c["current"], json!(true));
        let p = (c["position"][0].as_f64().unwrap(), c["position"][1].as_f64().unwrap());
        let cp = ok(&h, "anim.camera.get", json!({"cameraId": cam}))["worldPosition"].clone();
        let at = to_view(&h, view, [cp["x"].as_f64().unwrap(), cp["y"].as_f64().unwrap(), cp["z"].as_f64().unwrap()]);
        near(p, at, 1e-6, view);
        // The wedge opens toward −Z: up the Top view, right in the Side view.
        let e = (c["wedge"][0][0].as_f64().unwrap(), c["wedge"][0][1].as_f64().unwrap());
        if view == "topView" {
            assert!(e.1 < p.1, "Top: the wedge opens up the screen");
        } else {
            assert!(e.0 > p.0, "Side: the wedge opens to the right");
        }
    }
}

/// The Top and Side views render headless (design note 1 §3): deterministic, and the headless screenshot is the same
/// picture.
#[test]
fn a_top_view_renders_and_its_screenshot_is_the_render() {
    let h = fixture();
    for view in ["topView", "sideView"] {
        ok(&h, "view.active.set", json!({"viewId": view}));
        let a = c33_support::render(&h, json!({"composition": "activeView"}));
        let b = c33_support::render(&h, json!({"composition": "activeView"}));
        assert_eq!(a.png, b.png, "{view}: deterministic");
        let shot = c33_support::decode(ok(&h, "inspect.screenshot", json!({"target": view})));
        assert_eq!((shot.w, shot.h), (a.w, a.h));
        assert_eq!(shot.rgba, a.rgba, "{view}: the screenshot is the render");
        assert!(a.rgba.chunks(4).any(|p| p != [255, 255, 255, 255]), "{view}: something is drawn");
    }
}

/// T6 (ruling F-4): the answer's frame markers are `anim.path.sample`'s samples (parent space, through the parent's
/// world matrix at the frame shown), and a peg's ghost is its child's world samples.
#[test]
fn markers_and_ghosts_are_the_sampling_commands_points() {
    let h = fixture();
    let bob = id(&h, BOB);
    ok(&h, "app.frame.set", json!({"frame": 5}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    for view in ["topView", "sideView", "cameraView"] {
        let a = answer(&h, view);
        let parent = ok(&h, "anim.evaluate", json!({"nodeIds": [PEG], "frames": [5], "include": ["world"]}))["frames"]
            [0]["nodes"][0]["world"]["matrix"]
            .clone();
        let samples = ok(&h, "anim.path.sample", json!({"nodeId": BOB, "space": "parent"}))["samples"].clone();
        let markers: Vec<&Value> =
            a["staging"]["markers"].as_array().unwrap().iter().filter(|m| m["nodeId"] == json!(bob)).collect();
        assert!(!markers.is_empty(), "{view}: frame markers are on by default (05 §4)");
        for m in markers {
            let f = m["frame"].as_f64().unwrap();
            let s = samples.as_array().unwrap().iter().find(|s| s["frame"].as_f64() == Some(f)).unwrap();
            let w = apply4(&parent, [s["x"].as_f64().unwrap(), s["y"].as_f64().unwrap(), s["z"].as_f64().unwrap()]);
            let want = if view == "cameraView" {
                let p = ok(&h, "anim.projection.get", json!({"points": [{"x": w[0], "y": w[1], "z": w[2]}]}));
                (p["points"][0]["x"].as_f64().unwrap(), p["points"][0]["y"].as_f64().unwrap())
            } else {
                to_view(&h, view, w)
            };
            near(
                (m["at"][0].as_f64().unwrap(), m["at"][1].as_f64().unwrap()),
                want,
                1e-6,
                &format!("{view} frame {f}"),
            );
        }
    }
    // Ghosts: the peg displayed (selected), its attached element's origin per frame in world space (05 line 373).
    ok(&h, "anim.display.pegGhosts.set", json!({"enabled": true}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [PEG]}));
    let a = answer(&h, "topView");
    let g = a["staging"]["ghosts"].as_array().unwrap().iter().find(|g| g["elementId"] == json!(bob)).cloned().unwrap();
    let world = ok(&h, "anim.path.sample", json!({"nodeId": BOB, "space": "world"}))["samples"].clone();
    let first = &world.as_array().unwrap()[0];
    let at = to_view(
        &h,
        "topView",
        [first["x"].as_f64().unwrap(), first["y"].as_f64().unwrap(), first["z"].as_f64().unwrap()],
    );
    near((g["points"][0][0].as_f64().unwrap(), g["points"][0][1].as_f64().unwrap()), at, 1e-6, "ghost");
}

/// 05 §4: the display options decide what is drawn: no markers when off, every peg's path with Show all pegs.
#[test]
fn the_display_options_decide_the_overlays() {
    let h = fixture();
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [BOB]}));
    assert!(!answer(&h, "topView")["staging"]["markers"].as_array().unwrap().is_empty());
    ok(&h, "anim.display.frameMarkers.set", json!({"enabled": false}));
    assert!(answer(&h, "topView")["staging"]["markers"].as_array().unwrap().is_empty());
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": []}));
    assert!(answer(&h, "topView")["staging"]["paths"].as_array().unwrap().is_empty(), "nothing displayed");
    ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [BOB], "visible": true}));
    assert_eq!(
        answer(&h, "topView")["staging"]["paths"].as_array().unwrap().len(),
        1,
        "the node's own switch (SI-229)"
    );
}

/// V-T6: what needs a drawing plane refuses in a Top or Side view, naming the view type; no M6 C6.1 refusal remains.
#[test]
fn the_remaining_refusals_name_the_view_type() {
    let h = fixture();
    for view in ["topView", "sideView"] {
        let e = err(&h, "draw.viewMapping.get", json!({"view": view}));
        assert_eq!(e.code, "arg.invalid");
        assert!(e.details["viewType"].is_string());
        assert!(!e.message.contains("M6 C6.1"));
    }
}

/// The oracle of the scene views' caches (design note 2 §5, ruling F-14): the staging overlays' samples kept per node
/// and per revision, the shared render list, and the current-frame indicators. After each step of a sequence of
/// commands (keys, control points, static values, a rename, a new peg, a parent change, a frame change, undo and redo,
/// the display options), the Top and Camera answers of an engine that answered every step before equal those of a fresh
/// engine (empty caches: a new document thread) that replays the same steps and answers once.
#[test]
fn the_cached_answers_equal_a_fresh_engines() {
    let key24 = "scene:\"Intro\"/element:\"Bob\"/channel:\"position\"/key:\"24\"";
    let steps: Vec<(&str, Value)> = vec![
        ("anim.display.allPegs.set", json!({"enabled": true})),
        ("anim.display.pegGhosts.set", json!({"enabled": true})),
        ("anim.display.pivotPath.set", json!({"enabled": true})),
        ("edit.selection.set", json!({"context": "staging", "ids": [BOB]})),
        ("anim.key.add", json!({"nodeIds": [PEG], "frame": 6})),
        ("anim.transform.set", json!({"nodeIds": [PEG], "target": "key", "frame": 12, "position": {"x": 2, "y": 1}})),
        ("anim.path.point.set", json!({"pointIds": [key24], "x": 5, "tension": 0.5})),
        ("app.context.set", json!({"frame": 9})),
        ("anim.transform.set", json!({"nodeIds": [BOB], "target": "static", "position": {"x": 1.5}})),
        ("element.rename", json!({"elementId": BOB, "name": "Robert"})),
        ("anim.peg.create", json!({"wrapIds": [PEG]})),
        ("edit.undo", json!({})),
        ("edit.redo", json!({})),
        ("app.context.set", json!({"frame": 3})),
        ("anim.display.frameMarkers.set", json!({"enabled": false})),
        ("anim.key.remove", json!({"nodeIds": [PEG], "frame": 6})),
        // A peg whose pivot comes from its only child's drawing (05 §8.2): a change to the child moves the peg's path.
        ("anim.display.frameMarkers.set", json!({"enabled": true})),
        ("anim.node.options.set", json!({"nodeIds": [PEG], "useChildDrawingPivot": true})),
        ("anim.transform.set", json!({"nodeIds": [PEG], "target": "key", "frame": 4, "rotation": 30})),
        // (Bob is "Robert" since the rename above.)
        (
            "anim.transform.set",
            json!({"nodeIds": ["scene:\"Intro\"/element:\"Robert\""], "target": "static", "scalePivot": {"x": 3, "y": -2}}),
        ),
    ];
    let staging = |h: &ExecutorHandle, view: &str| {
        let a = answer(h, view);
        (a["staging"].clone(), a["segments"].clone(), a["entries"].clone())
    };
    let warm = fixture();
    let mut seen = [0usize; 3];
    for (n, (command, params)) in steps.iter().enumerate() {
        ok(&warm, command, params.clone());
        let top = answer(&warm, "topView");
        for (i, k) in ["paths", "markers", "ghosts"].iter().enumerate() {
            seen[i] += top["staging"][k].as_array().map_or(0, Vec::len);
        }
        let fresh = fixture();
        for (c, p) in &steps[..=n] {
            ok(&fresh, c, p.clone());
        }
        for view in ["topView", "cameraView"] {
            assert_eq!(staging(&warm, view), staging(&fresh, view), "step {n} ({command}), {view}");
        }
    }
    assert!(seen.iter().all(|c| *c > 0), "paths, markers and ghosts were all compared: {seen:?}");
}

/// C61A-R1S-04 (ruling F-19 item 4): a project closed without saving and opened again reaches the same revision with
/// other content; the scene views' caches (keyed by the project's opening as well as its revision) answer the new
/// content, as a fresh engine does.
#[test]
fn the_caches_answer_the_new_content_after_a_reopen_at_the_same_revision() {
    let path = std::env::temp_dir().join(format!("tt-c61-reopen-{}.animpkg", std::process::id()));
    let p = path.to_string_lossy().into_owned();
    let wait = |h: &ExecutorHandle, v: Value| {
        if let Some(job) = v.get("jobId").and_then(Value::as_str) {
            ok(h, "job.wait", json!({"jobId": job, "timeoutMs": 60_000}));
        }
    };
    let warm = fixture();
    for (c, v) in [
        ("anim.display.allPegs.set", json!({"enabled": true})),
        ("edit.selection.set", json!({"context": "staging", "ids": [PEG]})),
        ("anim.transform.set", json!({"nodeIds": [PEG], "target": "key", "frame": 12, "position": {"x": 2, "y": 1}})),
    ] {
        ok(&warm, c, v);
    }
    let saved = ok(&warm, "project.saveAs", json!({"path": p, "onExists": "overwrite"}));
    wait(&warm, saved);
    let staging = |h: &ExecutorHandle, view: &str| {
        let a = answer(h, view);
        (a["documentRev"].clone(), a["staging"].clone(), a["segments"].clone(), a["entries"].clone())
    };
    let edit = |h: &ExecutorHandle, x: f64| {
        ok(h, "anim.transform.set", json!({"nodeIds": [PEG], "target": "static", "position": {"x": x}}));
    };
    let reopen = |h: &ExecutorHandle| {
        ok(h, "project.close", json!({"onUnsaved": "discard"}));
        let opened = ok(h, "project.open", json!({"path": p, "onUnsaved": "fail"}));
        wait(h, opened);
        for (c, v) in [
            ("anim.display.allPegs.set", json!({"enabled": true})),
            ("edit.selection.set", json!({"context": "staging", "ids": [PEG]})),
        ] {
            ok(h, c, v);
        }
    };
    // The warm engine answers with X = 1, is closed without saving, reopened, and given X = 2: the same revision.
    reopen(&warm);
    edit(&warm, 1.0);
    let first = [staging(&warm, "topView"), staging(&warm, "cameraView")];
    reopen(&warm);
    edit(&warm, 2.0);
    let second = [staging(&warm, "topView"), staging(&warm, "cameraView")];
    assert_eq!(first[0].0, second[0].0, "the same revision number after the reopen");
    assert_ne!(first[0].1, second[0].1, "other content");
    // A fresh engine (empty caches) opened on the saved project, given X = 2.
    let fresh = fixture();
    reopen(&fresh);
    edit(&fresh, 2.0);
    assert_eq!(second, [staging(&fresh, "topView"), staging(&fresh, "cameraView")]);
    ok(&warm, "project.close", json!({"onUnsaved": "discard"}));
    ok(&fresh, "project.close", json!({"onUnsaved": "discard"}));
    let _ = std::fs::remove_file(&path);
}

/// C61A-R1S-05 (ruling F-19 item 5; 05 line 375): the frame ticks. Two pegs keyed at frames 1, 2 and 9999 over a
/// 9,999-frame scene, the current frame 2: each path keeps its ticks at its keys and at the current frame; any other
/// tick kept lies more than 2 view pixels from the one kept before it on its path; every tick lies in the view; and
/// the press picks from the same kept ticks.
#[test]
fn frame_ticks_keep_keys_and_the_current_frame_and_space_the_rest_two_pixels_apart() {
    let h = fixture();
    let long = ok(&h, "element.create", json!({"type": "drawing", "name": "Long"}))["elementIds"][0].clone();
    ok(&h, "element.drawing.create", json!({"elementId": long, "name": "1", "exposeFrom": 1, "exposeTo": 9999}));
    let pegs: Vec<Value> = (0..2)
        .map(|i| {
            let p =
                ok(&h, "element.create", json!({"type": "peg", "name": format!("Long{i}")}))["elementIds"][0].clone();
            let y = 0.5 * f64::from(i);
            for (f, x) in [(1, -2.0), (2, -1.99), (9999, 2.0)] {
                ok(
                    &h,
                    "anim.transform.set",
                    json!({"nodeIds": [p], "target": "key", "frame": f, "position": {"x": x, "y": y, "z": y}}),
                );
            }
            p
        })
        .collect();
    ok(&h, "anim.display.frameMarkers.set", json!({"enabled": true}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": pegs}));
    ok(&h, "app.context.set", json!({"frame": 2}));
    let a = answer(&h, "topView");
    let size = ok(&h, "anim.view.get", json!({"viewId": "topView"}));
    let (w, ht) = (
        size["size"]["width"].as_f64().unwrap_or(f64::INFINITY),
        size["size"]["height"].as_f64().unwrap_or(f64::INFINITY),
    );
    let markers = a["staging"]["markers"].as_array().unwrap().clone();
    for p in &pegs {
        let mine: Vec<&Value> = markers.iter().filter(|m| m["nodeId"] == *p).collect();
        let frames: Vec<u64> = mine.iter().map(|m| m["frame"].as_u64().unwrap()).collect();
        for must in [1, 2, 9999] {
            assert!(
                frames.contains(&must),
                "{p}: the tick at frame {must} (a key; 2 is also the current frame): {frames:?}"
            );
        }
        assert!(frames.windows(2).all(|f| f[0] < f[1]), "in frame order");
        for pair in mine.windows(2) {
            let (a0, a1) = (&pair[0]["at"], &pair[1]["at"]);
            let d = (a0[0].as_f64().unwrap() - a1[0].as_f64().unwrap())
                .hypot(a0[1].as_f64().unwrap() - a1[1].as_f64().unwrap());
            let f1 = pair[1]["frame"].as_u64().unwrap();
            assert!(
                d > 2.0 || [1, 2, 9999].contains(&f1),
                "{p}: frame {f1} kept within 2 px of the tick before it ({d})"
            );
        }
        for m in &mine {
            let (x, y) = (m["at"][0].as_f64().unwrap(), m["at"][1].as_f64().unwrap());
            assert!((0.0..=w).contains(&x) && (0.0..=ht).contains(&y), "{p}: a tick outside the view: {m}");
        }
        assert!(frames.len() > 3, "{p}: the path's other ticks are drawn too: {}", frames.len());
    }
    assert!(a["staging"]["thinned"] == true, "ticks within 2 px were left out");
    assert_eq!(a["staging"]["capped"], false, "the ceiling did not cut");
    // The press picks a kept tick: frame 9999's (the current frame's is never picked, 05 line 375).
    let t = markers.iter().find(|m| m["nodeId"] == pegs[0] && m["frame"] == 9999).unwrap();
    let at = (t["at"][0].as_f64().unwrap(), t["at"][1].as_f64().unwrap());
    let env = h.pointer(tt_executor::Origin::User, json!({"view": "topView", "events": [{"type": "down", "x": at.0, "y": at.1}, {"type": "up", "x": at.0, "y": at.1}]}));
    let cmds = env.result.unwrap()["commands"].clone();
    assert_eq!(cmds[0]["commandId"], "timeline.currentFrame.set", "{cmds}");
    assert_eq!(cmds[0]["params"]["frame"], 9999);
}

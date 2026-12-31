//! What the selected nodes carry along (`docs/canvas-format.md` §25.8; ruling G-58 condition 4): the elements under them,
//! by the way that their depth gives each, checked against where a release puts them; and the shadow of particles alone.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{solids, square};
use crate::canonical::{answer, canonical, same};
use crate::common::*;
use crate::support::*;
use crate::swarm::*;

type Map = [f64; 6];

fn map(v: &Value) -> Map {
    serde_json::from_value(v.clone()).unwrap()
}

/// `a` after `b`.
fn after(a: &Map, b: &Map) -> Map {
    let of = |x: f64, y: f64| (a[0] * x + a[2] * y, a[1] * x + a[3] * y);
    let ((p, q), (r, s), (t, u)) = (of(b[0], b[1]), of(b[2], b[3]), of(b[4], b[5]));
    [p, q, r, s, t + a[4], u + a[5]]
}

fn back(m: &Map) -> Map {
    let d = m[0] * m[3] - m[1] * m[2];
    let [a, b, c, e] = [m[3] / d, -m[1] / d, -m[2] / d, m[0] / d];
    [a, b, c, e, -(a * m[4] + c * m[5]), -(b * m[4] + e * m[5])]
}

fn select(h: &ExecutorHandle, names: &[&str]) {
    let ids: Vec<String> = names.iter().map(|n| id_of(h, n)).collect();
    ok(h, "edit.selection.set", json!({ "context": "staging", "ids": ids }));
}

fn id_of(h: &ExecutorHandle, name: &str) -> String {
    get(h, &el(name))["id"].as_str().unwrap().to_owned()
}

fn carried(h: &ExecutorHandle) -> Vec<Value> {
    scene(h)["staging"]["carried"].as_array().cloned().unwrap_or_default()
}

/// Three drawings, and a swarm a peg further down, under a mirrored peg, one drawing at the peg's own depth.
fn hung() -> ExecutorHandle {
    let h = empty();
    let c = solids(&h, 1);
    for (name, x, y, z) in [("Level", 0.5, 1.0, 0.0), ("Near", -1.0, 0.4, 4.0), ("Far", 2.0, -0.7, -5.0)] {
        square(&h, name, 80.0, &c[0].0);
        place(&h, name, x, y, z, 12.0);
    }
    block(&h, "Flakes", "snow", json!({}));
    // An effect has no place of its own: a peg between gives it the near one's depth.
    lift(&h, "Flakes", "Deep");
    place(&h, "Deep", 0.0, 0.0, 4.0, 0.0);
    lift(&h, "Near", "Over");
    for name in ["Level", "Far", "Deep"] {
        ok(&h, "element.parent.set", json!({ "elementIds": [el(name)], "parentId": el("Over") }));
    }
    // The near and the far one are still at their own depths below the peg, which stands behind the scene's plane.
    ok(
        &h,
        "anim.transform.set",
        json!({ "nodeIds": [el("Over")], "target": "static", "position": { "x": 0.3, "y": 0.2, "z": -2.0 },
                "scale": { "x": -1.3, "y": 0.8 } }),
    );
    ok(&h, "app.context.set", json!({ "elementId": id_of(&h, "Level"), "frame": 3 }));
    h
}

/// Every element goes where the rule of §25.8 puts it: the peg is moved, turned and scaled, the drawing at its depth
/// tells what that is on the screen, and the others are there by their own way. The near and the far one by the level
/// one's way would not be.
#[test]
fn each_goes_by_its_own_way() {
    let h = hung();
    select(&h, &["Over"]);
    let was = scene(&h);
    let carried = carried(&h);
    assert_eq!(carried.len(), 1);
    assert_eq!(carried[0]["nodeId"], json!(id_of(&h, "Over")));
    let nearer = |name: &str| {
        let id = json!(id_of(&h, name));
        let all = carried[0]["elements"].as_array().unwrap();
        assert_eq!(all.len(), 4);
        all.iter().find(|e| e["elementId"] == id).unwrap()["nearer"].as_f64().unwrap()
    };
    assert!((nearer("Level") - 1.0).abs() < 1e-9);
    assert!((nearer("Near") - nearer("Flakes")).abs() < 1e-9, "one depth, one factor");
    assert!(nearer("Near") > 1.2 && nearer("Far") < 0.8, "{} {}", nearer("Near"), nearer("Far"));
    ok(
        &h,
        "anim.transform.set",
        json!({ "nodeIds": [el("Over")], "target": "static", "position": { "x": 1.6, "y": -0.9 }, "rotation": 23.0,
                "scale": { "x": -0.9, "y": 1.1 } }),
    );
    let now = scene(&h);
    let matrix = |s: &Value, name: &str| {
        let id = json!(id_of(&h, name));
        let all = s["entries"].as_array().unwrap();
        map(&all.iter().find(|e| e["elementId"] == id && e["outline"] != json!(true)).unwrap()["matrix"])
    };
    let held = after(&matrix(&now, "Level"), &back(&matrix(&was, "Level")));
    let size = map(&json!([was["camera"]["size"][0], was["camera"]["size"][1], 0, 0, 0, 0]));
    let (x, y) = (size[0] / 2.0, size[1] / 2.0);
    let (tx, ty) = (held[0] * x + held[2] * y + held[4] - x, held[1] * x + held[3] * y + held[5] - y);
    assert!(tx.hypot(ty) > 50.0);
    for name in ["Near", "Far"] {
        let more = nearer(name) - 1.0;
        let own = [held[0], held[1], held[2], held[3], held[4] + more * tx, held[5] + more * ty];
        let (want, got) = (matrix(&now, name), after(&own, &matrix(&was, name)));
        let off = |m: &Map| (m[4] - want[4]).hypot(m[5] - want[5]);
        assert!(off(&got) < 1e-6, "{name}: {got:?} {want:?}");
        assert!(want.iter().zip(&got).all(|(a, b)| (a - b).abs() < 1e-6));
        assert!(off(&after(&held, &matrix(&was, name))) > 10.0, "{name}: one way for all");
    }
}

/// The pivot is the node's in view pixels, two nodes have each their own, and what is hidden or carries the camera has
/// no part.
#[test]
fn only_what_a_drag_moves_is_there() {
    let h = hung();
    assert_eq!(carried(&h), [] as [Value; 0], "nothing selected");
    select(&h, &["Level"]);
    assert!(scene(&h)["staging"].get("carried").is_none(), "nothing under it");
    ok(&h, "element.create", json!({ "type": "peg", "name": "Empty", "sceneId": INTRO }));
    select(&h, &["Over", "Empty"]);
    assert_eq!(carried(&h).len(), 1);
    ok(&h, "element.visibility.set", json!({ "elementIds": [id_of(&h, "Far")], "scope": "scene", "visible": false }));
    assert_eq!(carried(&h)[0]["elements"].as_array().unwrap().len(), 3, "a hidden one is not drawn");
    // The pivot: that of a drawing with the peg's place, by the overlays.
    let pivot = map(&json!([carried(&h)[0]["pivot"][0], carried(&h)[0]["pivot"][1], 0, 0, 0, 0]));
    ok(
        &h,
        "anim.transform.set",
        json!({ "nodeIds": [el("Level")], "target": "static", "position": { "x": 0, "y": 0, "z": 0 }, "rotation": 0 }),
    );
    select(&h, &["Level"]);
    let s = scene(&h);
    let (p, to_view) = (&s["overlays"]["pivots"][0], map(&s["camera"]["cameraToView"]));
    let p = after(&to_view, &[1.0, 0.0, 0.0, 1.0, p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]);
    assert!((p[4] - pivot[0]).hypot(p[5] - pivot[1]) < 1e-6, "{p:?} {pivot:?}");
    // A locked peg is not dragged.
    select(&h, &["Over"]);
    assert_eq!(carried(&h).len(), 1);
    ok(&h, "element.lock.set", json!({ "elementIds": [id_of(&h, "Over")], "locked": true }));
    assert_eq!(carried(&h), [] as [Value; 0], "locked");
    ok(&h, "edit.undo", json!({}));
    // With the camera under it the picture does not move as the rule says.
    let camera = scene(&h)["camera"]["elementId"].clone();
    ok(&h, "element.parent.set", json!({ "elementIds": [camera], "parentId": el("Over") }));
    assert_eq!(carried(&h), [] as [Value; 0], "the camera goes with it");
}

/// A shadow of particles alone has handles: its box is the frame, as particles have none. With a drawing the box is the
/// drawing's, as before.
#[test]
fn a_shadow_of_particles_alone_has_the_frame_for_its_box() {
    let h = hung();
    let fx = over(&h, "dropShadow", "Shade", &["Flakes"], json!({ "opacity": 50 }));
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "offset": { "x": 0, "y": 0 } }));
    ok(&h, "app.context.set", json!({ "elementId": fx, "frame": 3 }));
    ok(&h, "anim.tool.set", json!({ "tool": "transform" }));
    let corners = || {
        let s = scene(&h);
        let to_view = map(&s["camera"]["cameraToView"]);
        let (w, t) = (s["camera"]["size"][0].as_f64().unwrap(), s["camera"]["size"][1].as_f64().unwrap());
        let frame: Vec<[f64; 2]> = [(0.0, 0.0), (w, 0.0), (w, t), (0.0, t)]
            .iter()
            .map(|(x, y)| {
                let p = after(&to_view, &[1.0, 0.0, 0.0, 1.0, *x, *y]);
                [p[4], p[5]]
            })
            .collect();
        let c: Vec<[f64; 2]> = serde_json::from_value(s["staging"]["shadow"]["corners"].clone()).unwrap();
        (c, frame, s["staging"]["shadow"]["handles"].as_array().unwrap().len())
    };
    let (c, frame, handles) = corners();
    assert_eq!(handles, 10);
    // Corner for corner the frame's, in the shadow's own order.
    for p in &frame {
        assert!(c.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6), "{c:?} {frame:?}");
    }
    ok(&h, "element.parent.set", json!({ "elementIds": [id_of(&h, "Level")], "parentId": fx }));
    let (c, frame, _) = corners();
    assert!(!frame.iter().any(|p| c.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 50.0)), "{c:?}");
}

/// The window's example of R37, which the kernel writes (`corpus.rs` says how).
#[test]
fn the_corpus_answer_is_the_kernels() {
    let h = hung();
    select(&h, &["Over"]);
    let answer = answer(&h);
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../desktop/src/canvas/testdata/scene/valid/camera-1.12-carried.json");
    if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
        std::fs::write(file, serde_json::to_string_pretty(&answer).unwrap() + "\n").unwrap();
        return;
    }
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    same(&canonical(&answer), &canonical(&kept), "camera-1.12-carried.json");
}

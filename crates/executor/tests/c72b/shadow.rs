//! The Drop Shadow's handles in the Camera view (06 §3.4; design note `reviews/M7-design-effects-window.md` §6; rulings
//! G-30 conditions 3 and 4): each is judged by where the shadow's corners are after the release.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::common::*;
use crate::support::*;

type P = (f64, f64);

/// Squares under a Drop Shadow, which is the current element, with the Transform tool; `matrix` is the shadow's.
fn ready(matrix: Option<&Value>) -> (ExecutorHandle, String) {
    let h = squares();
    let fx = over(&h, "dropShadow", "Fx", &["Top", "Low"], json!({}));
    if let Some(m) = matrix {
        ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "matrix": m }));
    }
    ok(&h, "element.current.set", json!({ "elementId": fx }));
    ok(&h, "anim.tool.set", json!({ "tool": "transform" }));
    (h, fx)
}

fn slanted() -> Value {
    json!({ "xAxis": { "x": 1.1, "y": 0.2 }, "yAxis": { "x": 0.5, "y": -0.8 }, "origin": { "x": 0.7, "y": -0.4 } })
}

fn shadow(h: &ExecutorHandle) -> Value {
    scene(h)["staging"]["shadow"].clone()
}

fn point(v: &Value) -> P {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

/// The corners in view pixels: top-left, top-right, bottom-right, bottom-left.
fn corners(h: &ExecutorHandle) -> [P; 4] {
    let s = shadow(h);
    [0, 1, 2, 3].map(|i| point(&s["corners"][i]))
}

fn mid(a: P, b: P) -> P {
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

fn add(a: P, b: P) -> P {
    (a.0 + b.0, a.1 + b.1)
}

/// Where a handle is; `inside` is a place in the box away from every handle.
fn handle(h: &ExecutorHandle, kind: &str, index: usize) -> P {
    if kind == "inside" {
        let c = corners(h);
        return mid(mid(c[0], c[2]), mid(mid(c[0], c[1]), c[0]));
    }
    let s = shadow(h);
    let found =
        s["handles"].as_array().unwrap().iter().find(|x| x["kind"] == json!(kind) && x["index"] == json!(index));
    point(&found.unwrap_or_else(|| panic!("{kind} {index}: {s}"))["at"])
}

fn events(points: &[P], mods: &[&str]) -> Value {
    let last = points.len() - 1;
    let ty = |i: usize| match i {
        0 => "down",
        i if i == last => "up",
        _ => "move",
    };
    let ev = points.iter().enumerate().map(|(i, p)| json!({ "type": ty(i), "x": p.0, "y": p.1, "modifiers": mods }));
    json!({ "view": "cameraView", "events": ev.collect::<Vec<_>>() })
}

fn drag(h: &ExecutorHandle, from: P, by: P, mods: &[&str]) -> Vec<Value> {
    let to = add(from, by);
    let env = h.pointer(Origin::User, events(&[from, mid(from, to), to], mods));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().unwrap().clone()
}

fn steps(h: &ExecutorHandle) -> usize {
    ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len()
}

fn near(a: P, b: P, what: &str) {
    assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3, "{what}: {a:?} {b:?}");
}

const HANDLES: [(&str, usize); 11] = [
    ("inside", 0),
    ("corner", 0),
    ("corner", 1),
    ("corner", 2),
    ("corner", 3),
    ("side", 0),
    ("side", 1),
    ("side", 2),
    ("side", 3),
    ("skew", 0),
    ("skew", 1),
];

fn named<'a>(cmds: &'a [Value], id: &str) -> Vec<&'a Value> {
    cmds.iter().filter(|c| c["commandId"] == json!(id)).collect()
}

#[test]
fn each_handle_moves_its_part_and_leaves_the_opposite_one() {
    for (start, matrix) in [("plain", None), ("slanted", Some(slanted()))] {
        for (kind, i) in HANDLES {
            let what = format!("{start} {kind} {i}");
            let (h, fx) = ready(matrix.as_ref());
            let (was, n) = (corners(&h), steps(&h));
            let by = (31.0, -18.0);
            let cmds = drag(&h, handle(&h, kind, i), by, &[]);
            let sent = named(&cmds, "fx.dropShadow.transform.set");
            assert_eq!((cmds.len(), sent.len()), (1, 1), "{what}: {cmds:?}");
            assert_eq!(steps(&h), n + 1, "{what}: one step");
            let now = corners(&h);
            match kind {
                "inside" => (0..4).for_each(|k| near(now[k], add(was[k], by), &what)),
                "corner" => {
                    near(now[i], add(was[i], by), &what);
                    near(now[(i + 2) % 4], was[(i + 2) % 4], &what);
                }
                // Both ends of a side move by the same way, along the side's own axis for a scale.
                "side" | "skew" => {
                    let (a, b) = (i, (i + 1) % 4);
                    let (c, d) = ((i + 2) % 4, (i + 3) % 4);
                    near(now[c], was[c], &what);
                    near(now[d], was[d], &what);
                    let moved = sub(now[a], was[a]);
                    near(moved, sub(now[b], was[b]), &what);
                    assert!(moved.0.hypot(moved.1) > 5.0, "{what}: {moved:?}");
                    // A scale goes along the box's other side, a slant along this one.
                    let along = if kind == "side" { sub(was[a], was[d]) } else { sub(was[b], was[a]) };
                    let cross = (moved.0 * along.1 - moved.1 * along.0) / along.0.hypot(along.1);
                    assert!(cross.abs() < 1e-3, "{what}: {moved:?} along {along:?}");
                    // The rest of the pointer's way is along the axis that does not count.
                    let rest = sub(by, moved);
                    let other = if kind == "side" { sub(was[b], was[a]) } else { sub(was[a], was[d]) };
                    let cross = (rest.0 * other.1 - rest.1 * other.0) / other.0.hypot(other.1);
                    assert!(cross.abs() < 1e-3, "{what}: {rest:?} along {other:?}");
                }
                _ => unreachable!(),
            }
            ok(&h, "edit.undo", json!({}));
            corners(&h).iter().zip(&was).for_each(|(a, b)| near(*a, *b, &what));
            assert_eq!(shadow(&h)["effectId"], get(&h, &fx)["id"], "{what}");
        }
    }
}

#[test]
fn a_constrained_drag_keeps_one_axis_or_the_shape() {
    for matrix in [None, Some(slanted())] {
        // Inside: the longer way of the two, in the effect's own space, here the view's axes.
        for (by, want) in [((40.0, -12.0), (40.0, 0.0)), ((9.0, 33.0), (0.0, 33.0))] {
            let (h, _) = ready(matrix.as_ref());
            let was = corners(&h);
            drag(&h, handle(&h, "inside", 0), by, &["shift"]);
            corners(&h).iter().zip(&was).for_each(|(a, b)| near(*a, add(*b, want), "inside"));
        }
        for i in 0..4 {
            let (h, _) = ready(matrix.as_ref());
            let was = corners(&h);
            drag(&h, handle(&h, "corner", i), (25.0, -7.0), &["shift"]);
            let now = corners(&h);
            let fixed = (i + 2) % 4;
            near(now[fixed], was[fixed], "the opposite corner");
            // Every corner's way from the fixed one is the old one times one factor.
            let k = (now[i].0 - now[fixed].0) / (was[i].0 - was[fixed].0);
            assert!((k - 1.0).abs() > 0.01, "corner {i}: {k}");
            for c in 0..4 {
                let (a, b) = (sub(now[c], now[fixed]), sub(was[c], was[fixed]));
                near(a, (b.0 * k, b.1 * k), &format!("corner {i}, point {c}"));
            }
        }
    }
}

/// The handles are where the pointer goes also under a turned and scaled peg.
#[test]
fn the_handles_follow_the_pointer_under_a_peg() {
    let (h, fx) = ready(None);
    lift(&h, "Fx", "Turn");
    let t = json!({ "nodeIds": [el("Turn")], "target": "static", "position": { "x": 0.5, "y": 0.3, "z": 0 },
                    "rotation": 35, "scale": { "x": 1.4, "y": 0.7 } });
    ok(&h, "anim.transform.set", t);
    ok(&h, "element.current.set", json!({ "elementId": fx }));
    for (kind, i) in [("inside", 0), ("corner", 1), ("corner", 3)] {
        let was = corners(&h);
        drag(&h, handle(&h, kind, i), (-14.0, 22.0), &[]);
        near(corners(&h)[i], add(was[i], (-14.0, 22.0)), kind);
    }
}

/// An axis stops at a hundredth, so the shadow keeps handles; a drag past the opposite side turns it over.
#[test]
fn a_scale_stops_at_a_hundredth_and_turns_over_past_it() {
    let axes = |h: &ExecutorHandle| {
        let m = shadow(h)["matrix"].clone();
        let v = |i: usize| m[i].as_f64().unwrap();
        (v(0), v(3), v(1), v(2))
    };
    for (kind, i) in [("corner", 2), ("side", 1), ("side", 2)] {
        let (h, _) = ready(None);
        let (c, at) = (corners(&h), handle(&h, kind, i));
        let onto = match (kind, i) {
            ("corner", _) => c[0],
            (_, 1) => mid(c[0], c[3]),
            _ => mid(c[0], c[1]),
        };
        drag(&h, at, sub(onto, at), &[]);
        let (x, y, b, a) = axes(&h);
        let want = match (kind, i) {
            ("corner", _) => (0.01, 0.01),
            (_, 1) => (0.01, 1.0),
            _ => (1.0, 0.01),
        };
        assert!((x - want.0).abs() < 1e-6 && (y - want.1).abs() < 1e-6, "{kind} {i}: {x} {y}");
        assert_eq!((a, b), (0.0, 0.0));
        assert!(!shadow(&h).is_null(), "the handles are still there");
    }
    let (h, _) = ready(None);
    let c = corners(&h);
    let width = c[1].0 - c[0].0;
    drag(&h, handle(&h, "side", 1), (-2.0 * width, 0.0), &[]);
    assert!((axes(&h).0 + 1.0).abs() < 1e-6, "{:?}", axes(&h));
}

/// A click inside the shadow's box picks what is seen there, as inside the transform box (G-30 condition 4).
#[test]
fn a_click_inside_the_box_picks_the_content() {
    let (h, fx) = ready(None);
    let c = corners(&h);
    let at = mid(c[0], c[2]);
    let mut picked = Vec::new();
    for (current, tool) in [(fx.clone(), "transform"), (el("Low"), "select")] {
        ok(&h, "element.current.set", json!({ "elementId": current }));
        ok(&h, "anim.tool.set", json!({ "tool": tool }));
        assert_eq!(shadow(&h).is_null(), tool == "select");
        let env = h.pointer(Origin::User, events(&[at, at], &[]));
        let cmds = env.result.unwrap()["commands"].as_array().unwrap().clone();
        assert!(named(&cmds, "fx.dropShadow.transform.set").is_empty(), "{cmds:?}");
        let ids = named(&cmds, "element.select")[0]["params"]["elementIds"].clone();
        picked.push(get(&h, ids[0].as_str().unwrap())["name"].clone());
    }
    assert_eq!(picked, [json!("Top"), json!("Top")]);
}

/// Only an unlocked Drop Shadow that is the current element, with the Transform tool, where it acts.
#[test]
fn the_handles_show_for_the_current_unlocked_shadow_only() {
    let (h, fx) = ready(None);
    let s = scene(&h)["staging"].clone();
    assert!(!s["shadow"].is_null() && s["furniture"].is_null(), "{s}");
    let gone = |why: &str| assert!(shadow(&h).is_null(), "{why}: {}", shadow(&h));
    ok(&h, "anim.tool.set", json!({ "tool": "rotate" }));
    gone("another tool");
    ok(&h, "anim.tool.set", json!({ "tool": "transform" }));
    ok(&h, "element.current.set", json!({ "elementId": el("Top") }));
    gone("another element");
    ok(&h, "element.current.set", json!({ "elementId": fx }));
    assert!(!shadow(&h).is_null());
    ok(&h, "element.lock.set", json!({ "elementIds": [fx], "locked": true }));
    gone("locked");
    ok(&h, "element.lock.set", json!({ "elementIds": [fx], "locked": false }));
    ok(&h, "element.timing.set", json!({ "elementIds": [fx], "start": 10, "duration": 5 }));
    ok(&h, "app.context.set", json!({ "frame": 1 }));
    gone("outside its bar");
    ok(&h, "app.context.set", json!({ "frame": 12 }));
    assert!(!shadow(&h).is_null(), "inside its bar");
    for view in ["topView", "sideView"] {
        let a = serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap();
        assert!(a["staging"]["shadow"].is_null(), "{view}");
    }
}

/// A shadow changed by someone else during the drag is refused at the release, and nothing is sent.
#[test]
fn a_change_during_the_drag_is_refused() {
    let (h, fx) = ready(None);
    let at = handle(&h, "corner", 1);
    let press = h.scene_press(json!({ "view": "cameraView", "x": at.0, "y": at.1 })).unwrap();
    assert_eq!(press["grab"]["kind"], json!("shadow"), "{press}");
    assert_eq!(
        (&press["grab"]["handle"], &press["grab"]["index"], &press["grab"]["effectId"]),
        (&json!("corner"), &json!(1), &get(&h, &fx)["id"])
    );
    ok(&h, "fx.dropShadow.transform.set", json!({ "effectId": fx, "offset": { "x": 2, "y": 0 } }));
    let (before, n) = (get(&h, &fx), steps(&h));
    let grab = press["grabId"].as_u64();
    let env = h.pointer_in_window_grab(Origin::User, events(&[at, add(at, (20.0, 20.0))], &[]), grab);
    assert_eq!(env.error.expect("refused").code.as_str(), "gesture.targetChanged");
    assert_eq!((get(&h, &fx), steps(&h)), (before, n));
}

/// Coordinates at the bound give a transform or a named refusal, never a stop, and leave a shadow the view can show.
#[test]
fn far_coordinates_are_a_transform_or_a_refusal() {
    for (kind, i) in HANDLES {
        for far in [1e5, 1e6, 1e9, 1e300] {
            for mods in [&[][..], &["shift"][..]] {
                let (h, fx) = ready(None);
                let from = handle(&h, kind, i);
                let env = h.pointer(Origin::User, events(&[from, (far, -far)], mods));
                if let Some(e) = &env.error {
                    assert!(!e.code.as_str().starts_with("internal"), "{kind} {i} {far}: {e:?}");
                }
                get(&h, &fx);
                scene(&h);
            }
        }
    }
}

/// The window draws a held shadow with its own copy of the drag's map (`desktop/src/canvas/shadowDrag.ts`). The cases it is
/// held to in Vitest (`shadowDrag.test.ts`) are written here: the answer before a drag, the drag, and the transform and the
/// handles the release left. `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor --test c72b_window shadow` rewrites them.
#[test]
fn the_windows_cases_of_a_drag_are_the_kernels() {
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/canvas/testdata/shadow-drag.json");
    let mut starts = Vec::new();
    for (start, matrix) in [("plain", None), ("slanted", Some(slanted()))] {
        let (h, fx) = ready(matrix.as_ref());
        let answer = scene(&h);
        let before = shadow(&h);
        if start == "slanted" {
            crate::c72b_corpus::keeps(&h, "camera-1.11-shadow-handles.json");
        }
        let mut cases = Vec::new();
        for (kind, i) in HANDLES {
            let from = handle(&h, kind, i);
            let c = corners(&h);
            // Onto the opposite side or corner, where a scale stops; inside, some way off.
            let onto = match kind {
                "corner" => sub(c[(i + 2) % 4], from),
                "side" => sub(mid(c[(i + 2) % 4], c[(i + 3) % 4]), from),
                _ => (60.0, 4.0),
            };
            for (by, mods) in [((31.0, -18.0), &[][..]), ((-9.0, 26.0), &["shift"][..]), (onto, &[][..])] {
                drag(&h, from, by, mods);
                let now = shadow(&h);
                assert!(!now.is_null(), "{start} {kind} {i} {by:?}");
                let to = add(from, by);
                cases.push(json!({
                    "handle": kind, "index": i, "from": [from.0, from.1], "to": [to.0, to.1],
                    "constrain": !mods.is_empty(), "matrix": now["matrix"], "corners": now["corners"], "handles": now["handles"],
                }));
                ok(&h, "edit.undo", json!({}));
            }
        }
        let mut s = before.clone();
        s["effectId"] = json!("fx");
        assert_eq!(before["effectId"], get(&h, &fx)["id"]);
        starts.push(
            json!({ "start": start, "cameraToView": answer["camera"]["cameraToView"], "shadow": s, "cases": cases }),
        );
    }
    let now = json!(starts);
    if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
        std::fs::write(&file, serde_json::to_string(&now).unwrap() + "\n").unwrap();
        return;
    }
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    crate::c72b_corpus::same(&now, &kept, "shadow-drag.json");
}

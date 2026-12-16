//! Ruling G-40 item 1: output pixels are the picture's. `anim.projection.get` and the screen part of `anim.evaluate`
//! stand an element, and the camera, where the Shakes above each have them, as `inspect.coordinates.convert` does; the
//! world answers, the camera's own values and its path are without them.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::c33_support::{clear, square};
use crate::common::*;

const FRAMES: [i64; 4] = [1, 2, 3, 5];

struct Stage {
    h: ExecutorHandle,
    camera: String,
    /// A drawing outside every Shake, one under the camera's Shake, one under a Shake of its own.
    drawings: [String; 3],
}

fn made(r: &Value, list: &str) -> String {
    r[list][0].as_str().unwrap().to_owned()
}

fn still() -> Stage {
    let h = fixture();
    clear(&h);
    let solid = json!({ "kind": "solid", "value": { "rgba": "#0000FFFF" } });
    let c = ok(&h, "colour.swatch.create", solid)["colourId"].as_str().unwrap().to_owned();
    let drawings = ["Free", "Same", "Own"].map(|n| square(&h, n, 50.0, &c));
    // Away from the origin and at three depths, so that a camera's move along any axis shows in both coordinates.
    for (d, at) in drawings.iter().zip([[1.5, -0.5, 0.0], [-2.0, 1.0, 1.0], [0.5, 1.5, -3.0]]) {
        let at = json!({ "x": at[0], "y": at[1], "z": at[2] });
        ok(&h, "anim.transform.set", json!({ "nodeIds": [d], "target": "static", "position": at }));
    }
    let camera = ok(&h, "anim.camera.current.get", json!({}))["cameraId"].as_str().unwrap().to_owned();
    Stage { h, camera, drawings }
}

fn shake(s: &Stage, children: &[&str], axis: &str, amplitude: f64) {
    let params = json!({ "axis": axis, "amplitude": amplitude, "waveTime": 8, "decayHalfLifeFrames": 6 });
    let p = json!({ "type": "shake", "childIds": children, "startFrame": 1, "duration": 40, "params": params });
    ok(&s.h, "fx.create", p);
}

/// One Shake above the camera and the second drawing, another above the third.
fn shaken(axis: &str) -> Stage {
    let s = still();
    let peg = made(&ok(&s.h, "element.create", json!({ "type": "peg", "name": "Tripod" })), "elementIds");
    ok(&s.h, "element.parent.set", json!({ "elementIds": [s.camera, s.drawings[1]], "parentId": peg }));
    shake(&s, &[&peg], axis, 2.0);
    shake(&s, &[&s.drawings[2]], axis, 1.25);
    s
}

fn evaluated(s: &Stage, id: &str, frame: i64) -> Value {
    ok(&s.h, "anim.evaluate", json!({ "nodeIds": [id], "frames": [frame] }))["frames"][0]["nodes"][0].clone()
}

fn converted(s: &Stage, id: &str, frame: i64, points: &[Value]) -> Vec<[f64; 2]> {
    let p = json!({ "elementId": id, "frame": frame, "from": "drawing", "to": "image", "points": points });
    let r = ok(&s.h, "inspect.coordinates.convert", p);
    r["points"].as_array().unwrap().iter().map(|p| [n(&p["x"]), n(&p["y"])]).collect()
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("{v} is no number"))
}

/// The box the converter gives the drawing's content: the corners of its world bounds, read back as drawing units.
fn box_of(s: &Stage, id: &str, frame: i64, eval: &Value) -> [f64; 4] {
    let (b, o) = (&eval["bounds"], &eval["world"]["position"]);
    let du = |v: &str, axis: &str| (n(&b[v]) - n(&o[axis])) * 100.0;
    let (x0, x1, y0, y1) = (du("minX", "x"), du("maxX", "x"), du("minY", "y"), du("maxY", "y"));
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| json!({ "x": x, "y": y }));
    let p = converted(s, id, frame, &corners);
    let least = |i: usize| p.iter().map(|q| q[i]).fold(f64::INFINITY, f64::min);
    let most = |i: usize| p.iter().map(|q| q[i]).fold(f64::NEG_INFINITY, f64::max);
    [least(0), least(1), most(0), most(1)]
}

fn agree(bbox: &Value, want: [f64; 4], what: &str) {
    let (x, y) = (n(&bbox["x"]), n(&bbox["y"]));
    let got = [x, y, x + n(&bbox["width"]), y + n(&bbox["height"])];
    for (a, b) in got.iter().zip(want) {
        assert!((a - b).abs() <= 0.001, "{what}: {got:?} against {want:?}");
    }
}

#[test]
fn both_readers_give_the_pictures_pixels_under_a_shake_of_each_axis() {
    let plain = still();
    for axis in ["x", "y", "z"] {
        let s = shaken(axis);
        let mut moves = [0; 3];
        for frame in FRAMES {
            for (i, id) in s.drawings.iter().enumerate() {
                let what = format!("axis {axis}, frame {frame}, drawing {i}");
                let eval = evaluated(&s, id, frame);
                let want = box_of(&s, id, frame, &eval);
                agree(&eval["screen"]["bbox"], want, &what);
                let p = ok(&s.h, "anim.projection.get", json!({ "frame": frame, "nodeIds": [id] }));
                agree(&p["nodes"][0]["bbox"], want, &what);
                assert_eq!(p["nodes"][0]["visible"], eval["screen"]["visible"], "{what}");
                // The world part, the bounds and the local part are the ones of a scene without a Shake.
                let without = evaluated(&plain, &plain.drawings[i], frame);
                for part in ["world", "bounds", "local", "static", "animated"] {
                    assert_eq!(eval[part], without[part], "{what}: {part}");
                }
                let gone = |v: &str| (n(&eval["screen"]["bbox"][v]) - n(&without["screen"]["bbox"][v])).abs();
                moves[i] += i32::from(gone("x") + gone("y") > 0.1);
            }
        }
        // A control, or the agreement above says nothing: the Shakes do move the drawings of the first and the third
        // case in the picture, while the one under the camera's own Shake moves with the camera.
        assert!(moves[0] >= 2 && moves[2] >= 2 && moves[1] == 0, "axis {axis}: {moves:?}");
    }
}

#[test]
fn a_given_point_is_the_scenes_and_the_camera_the_pictures() {
    for axis in ["x", "y", "z"] {
        let s = shaken(axis);
        for frame in FRAMES {
            // The free drawing's origin, as a point of the scene: nothing above it moves it, only the camera moves.
            let at = json!({ "x": 1.5, "y": -0.5, "z": 0 });
            let p = ok(&s.h, "anim.projection.get", json!({ "frame": frame, "points": [at] }));
            let want = converted(&s, &s.drawings[0], frame, &[json!({ "x": 0, "y": 0 })])[0];
            for (got, want) in [(&p["points"][0]["x"], want[0]), (&p["points"][0]["y"], want[1])] {
                assert!((n(got) - want).abs() <= 0.001, "axis {axis}, frame {frame}: {got} against {want}");
            }
        }
    }
}

#[test]
fn the_cameras_own_values_and_path_stay_without_the_shake() {
    let plain = still();
    for axis in ["x", "y", "z"] {
        let s = shaken(axis);
        for frame in FRAMES {
            let read = |s: &Stage| {
                let eval = evaluated(s, &s.camera, frame);
                let c = ok(&s.h, "anim.camera.get", json!({ "frame": frame }));
                let path = json!({ "nodeId": s.camera, "from": frame, "to": frame });
                let path = ok(&s.h, "anim.path.sample", path);
                json!([eval["world"], eval["local"], c["position"], c["fov"], path])
            };
            assert_eq!(read(&s), read(&plain), "axis {axis}, frame {frame}");
        }
    }
}

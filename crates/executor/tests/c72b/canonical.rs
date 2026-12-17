//! The Camera view's answer as the window gets it, and two of them compared whatever ids their runs gave.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

/// The answer as the shell sends it (desktop/src-tauri/src/ipc.rs `window_value`): planed, uncut, numbered.
pub fn answer(h: &ExecutorHandle) -> Value {
    let (built, _) = h.canvas_scene_numbered("cameraView").unwrap();
    let mut answer = json!({ "generation": 1, "scene": built });
    tt_executor::canvas::plane_answer(&mut answer["scene"]);
    tt_executor::canvas::cut_answer(&mut answer["scene"], None);
    answer["scene"]["buildSeq"] = json!(1);
    answer
}

/// Ids are minted a run: each is named by its kind and its place among the ones seen. Stamps hash what they stand for,
/// ids included.
pub fn canonical(v: &Value) -> Value {
    fn walk(v: &mut Value, seen: &mut BTreeMap<String, String>) {
        match v {
            Value::String(s) if s.len() > 20 && s.as_bytes().get(2) == Some(&b'_') => {
                let n = seen.len();
                *s = seen.entry(s.clone()).or_insert_with(|| format!("{}{n}", &s[..3])).clone();
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, seen)),
            Value::Object(o) => {
                for k in ["paletteStamp", "stamp", "sprites", "segmentsStamp", "pose", "rev", "documentRev"] {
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

/// Equal, numbers within a billionth.
pub fn same(a: &Value, b: &Value, at: &str) {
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

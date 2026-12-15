//! Shared helpers of the C7.2a tests: effects made by command, their state as the reads give it, and events.

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;

pub const INTRO: &str = "scene:\"Intro\"";

/// An element of the Intro scene by name.
pub fn el(name: &str) -> String {
    format!("scene:\"Intro\"/element:\"{name}\"")
}

/// A new effect of the Intro scene; `more` are further members of the call.
pub fn effect(h: &ExecutorHandle, ty: &str, more: Value) -> String {
    let mut p = json!({ "type": ty, "sceneId": INTRO });
    p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    ok(h, "fx.create", p)["effectIds"][0].as_str().unwrap().to_owned()
}

/// A Blur over frames 1 to 24, its radius and angle constant.
pub fn blur(h: &ExecutorHandle) -> String {
    effect(h, "blur", json!({ "startFrame": 1, "duration": 24, "params": { "radius": 2, "angle": 30 } }))
}

pub fn set(h: &ExecutorHandle, id: &str, frame: i64, values: Value) -> Value {
    ok(h, "fx.params.set", json!({ "effectId": id, "frame": frame, "values": values }))
}

/// The values at a frame.
pub fn values(h: &ExecutorHandle, id: &str, frame: i64) -> Value {
    ok(h, "fx.params.get", json!({ "effectId": id, "frame": frame }))["values"].clone()
}

/// What the values lead to at a frame.
pub fn derived(h: &ExecutorHandle, id: &str, frame: i64) -> Value {
    ok(h, "fx.params.get", json!({ "effectId": id, "frame": frame }))["derived"].clone()
}

/// Everything `fx.get` answers but the revisions, which an undo moves on.
pub fn fx(h: &ExecutorHandle, id: &str) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(strip),
            Value::Object(m) => {
                m.remove("rev");
                m.values_mut().for_each(strip);
            }
            _ => {}
        }
    }
    let mut v = ok(h, "fx.get", json!({ "effectId": id, "includeCurves": true }));
    strip(&mut v);
    v
}

/// The frames of its keyframes.
pub fn keyframes(h: &ExecutorHandle, id: &str) -> Vec<i64> {
    let r = ok(h, "fx.keyframe.list", json!({ "effectId": id }));
    r["keyframes"].as_array().unwrap().iter().map(|k| k["frame"].as_i64().unwrap()).collect()
}

/// The events `f` raises, in order.
pub fn events(h: &ExecutorHandle, f: impl FnOnce()) -> Vec<(String, Value)> {
    let rx = h.subscribe();
    f();
    rx.try_iter().map(|e| (e.name, e.payload)).collect()
}

/// The payloads of one event.
pub fn named(e: &[(String, Value)], name: &str) -> Vec<Value> {
    e.iter().filter(|(n, _)| n == name).map(|(_, p)| p.clone()).collect()
}

/// The number of undoable steps.
pub fn steps(h: &ExecutorHandle) -> u64 {
    ok(h, "edit.history.get", json!({ "limit": 1 }))["position"].as_u64().unwrap()
}

/// Runs `f`, which must make one undo step; undoing it gives `read`'s answer back, and redoing it the new one.
pub fn one_step<T>(h: &ExecutorHandle, read: &dyn Fn(&ExecutorHandle) -> Value, f: impl FnOnce() -> T) -> T {
    let (before, n) = (read(h), steps(h));
    let out = f();
    assert_eq!(steps(h), n + 1, "one undo step");
    let after = read(h);
    assert_ne!(before, after, "the call changed nothing that is read");
    ok(h, "edit.undo", json!({}));
    assert_eq!(read(h), before, "undone");
    ok(h, "edit.redo", json!({}));
    assert_eq!(read(h), after, "redone");
    out
}

/// A refused call: its code, and where in the call.
pub fn refused(h: &ExecutorHandle, id: &str, params: Value) -> (String, String) {
    let e = err(h, id, params);
    (e.code.clone(), e.details["pointer"].as_str().unwrap_or_default().to_owned())
}

/// A call that asks first: its answer, which names the change it would make. Nothing has changed yet.
pub fn asks(h: &ExecutorHandle, id: &str, params: Value) -> Value {
    let before = rev(h);
    let env = run(h, id, params.clone());
    assert_eq!(env.status, tt_executor::Status::NeedsConfirmation, "{id} {params}: {env:?}");
    assert_eq!(rev(h), before);
    let r = env.result.unwrap();
    assert_eq!(r["code"], "fx.needsConfirmation");
    r
}

pub fn near(a: &Value, b: f64, tol: f64, what: &str) {
    let a = a.as_f64().unwrap_or_else(|| panic!("{what}: {a} is no number"));
    assert!((a - b).abs() <= tol, "{what}: {a} against {b}");
}

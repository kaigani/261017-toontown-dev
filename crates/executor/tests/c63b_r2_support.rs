#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
#![allow(dead_code, reason = "shared review helpers")]
use serde_json::{Value, json};
use std::time::Duration;
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
pub fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(110) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    for el in ["scene:\"Intro\"/element:\"Bob\"", "scene:\"Intro\"/element:\"Background\""] {
        ok(&h, "element.visibility.set", json!({"elementIds":[el],"scope":"scene","visible":false}));
    }
    ok(&h, "app.context.set", json!({"frame":1}));
    h
}
pub fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let e = h.invoke(Invocation::user(c, p));
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
pub fn create(h: &ExecutorHandle, kind: &str, name: &str) -> Value {
    ok(h, "element.create", json!({"type":kind,"name":name}))["elementIds"][0].clone()
}
pub fn skeleton(h: &ExecutorHandle, es: Value) -> Value {
    ok(h, "anim.skeleton.create", json!({"skinIds":es}))["skeletonId"].clone()
}
pub fn bone(h: &ExecutorHandle, s: &Value, x: f64, y: f64) -> Value {
    ok(h, "anim.bone.create", json!({"skeletonId":s,"root":{"x":x,"y":y},"tip":{"x":x+1.0,"y":y}}))["boneId"].clone()
}
pub fn chain(h: &ExecutorHandle, s: &Value) -> Vec<Value> {
    let mut bs: Vec<Value> = vec![];
    for i in 0..3 {
        let mut p = json!({"skeletonId":s,"tip":{"x":-1+2*i,"y":0}});
        if i == 0 {
            p["root"] = json!({"x":-3,"y":0});
        } else {
            p["parentBoneId"] = bs[i as usize - 1].clone();
        }
        bs.push(ok(h, "anim.bone.create", p)["boneId"].clone());
    }
    bs
}
pub fn colour(h: &ExecutorHandle) -> String {
    h.snapshot().unwrap().unwrap().palettes().find(|p| p.name() == "Main").unwrap().swatches()[0]
        .colour_id()
        .as_str()
        .to_owned()
}
pub fn drawing(h: &ExecutorHandle, e: &Value) -> String {
    let d = h.snapshot().unwrap().unwrap();
    d.element(&tt_model::Id::parse(e.as_str().unwrap()).unwrap()).unwrap().exposure().as_ref().unwrap()[0]
        .0
        .as_ref()
        .unwrap()
        .as_str()
        .to_owned()
}
pub fn rectangle(h: &ExecutorHandle, w: f64, ht: f64, fill: bool) -> Value {
    let e = create(h, "drawing", "Review shape");
    ok(
        h,
        "draw.rectangle.add",
        json!({"elementId":e,"frame":1,"from":{"x":-w/2.0,"y":-ht/2.0},"to":{"x":w/2.0,"y":ht/2.0},"layer":"new"}),
    );
    if fill {
        ok(h, "colour.paint.apply", json!({"drawingId":drawing(h,&e),"points":[{"x":0,"y":0}],"colourId":colour(h)}));
    }
    e
}
pub fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}
pub fn entry(h: &ExecutorHandle, e: &Value) -> Value {
    scene(h)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["elementId"] == *e && v["outline"] != true)
        .unwrap()
        .clone()
}
pub fn payload(h: &ExecutorHandle, e: &Value) -> Vec<u8> {
    let en = entry(h, e);
    let stamp = en["skin"]["stamp"].as_str().unwrap();
    match h.canvas_skin("cameraView", e.as_str().unwrap(), stamp, 0) {
        Ok(b) => b,
        Err(err) => {
            assert_eq!(err.code, "canvas.pending", "{err:?}");
            let r = h.jobs().wait(err.details["jobId"].as_str().unwrap(), Duration::from_secs(110)).unwrap().0;
            assert_eq!(r.state, tt_executor::JobState::Succeeded, "{r:?}");
            h.canvas_skin("cameraView", e.as_str().unwrap(), stamp, 0).unwrap()
        }
    }
}
pub fn render(h: &ExecutorHandle) -> (usize, usize, Vec<u8>, Value) {
    let r = ok(h, "render.frame.run", json!({"frame":1,"scale":0.25}));
    let b = tt_persist::b64::decode(r["data"].as_str().unwrap()).unwrap();
    let (w, ht, p) = tt_render::decode_png(&b, 8192).unwrap();
    (usize::from(w), usize::from(ht), p, r)
}
pub fn tree(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "anim.hierarchy.get", json!({}))["nodes"].as_array().unwrap().clone()
}
pub fn place(ns: &[Value], id: &Value) -> (Value, usize) {
    let p = ns.iter().find(|n| n["id"] == *id).unwrap()["parentId"].clone();
    let sib = if p.is_null() {
        ns.iter().filter(|n| n["parentId"].is_null()).map(|n| n["id"].clone()).collect::<Vec<_>>()
    } else {
        ns.iter().find(|n| n["id"] == p).unwrap()["childIds"].as_array().unwrap().clone()
    };
    (p, sib.iter().position(|v| v == id).unwrap())
}
pub fn near(a: f64, b: f64, t: f64) {
    assert!((a - b).abs() <= t, "{a} expected {b}, tolerance {t}");
}

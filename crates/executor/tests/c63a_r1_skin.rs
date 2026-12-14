#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    h
}
fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let e = h.invoke(Invocation::user(c, p));
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "got {a}, expected {b}");
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}
fn setup() -> (ExecutorHandle, Value) {
    let h = fixture();
    let s = ok(&h, "anim.skeleton.create", json!({"name":"Review"}))["skeletonId"].clone();
    (h, s)
}
fn make(h: &ExecutorHandle, s: &Value, parent: Option<&Value>, x: f64, y: f64, angle: f64, len: f64) -> Value {
    let mut p = json!({"skeletonId":s,"tip":{"x":x+len*angle.to_radians().cos(),"y":y+len*angle.to_radians().sin()}});
    if let Some(b) = parent {
        p["parentBoneId"] = b.clone();
    } else {
        p["root"] = json!({"x":x,"y":y});
    }
    ok(h, "anim.bone.create", p)["boneId"].clone()
}

fn deform(h: &ExecutorHandle, s: &Value, points: Value) -> Value {
    ok(h, "anim.skeleton.deform.get", json!({"skeletonId":s,"frame":1,"points":points}))["points"].clone()
}
fn w(p: &Value, id: &Value) -> f64 {
    p["weights"].as_array().unwrap().iter().find(|v| v["boneId"] == *id).map_or(0.0, |v| num(&v["w"]))
}
#[test]
fn case_14_clamped_segment_weights() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let b = make(&h, &s, None, 3.0, 0.0, 0.0, 2.0);
    for (x, y) in [(1f64, 1f64), (2.5, 0.0), (-1.0, 0.0), (6.0, 2.0)] {
        let raw = |lo: f64, hi: f64| {
            let dx = x - x.clamp(lo, hi);
            1.0 / (dx * dx + y * y + 0.01).powi(2)
        };
        let (u, v) = (raw(0.0, 2.0), raw(3.0, 5.0));
        let p = deform(&h, &s, json!([{"x":x,"y":y}]));
        near(w(&p[0], &a), u / (u + v));
        near(w(&p[0], &b), v / (u + v));
    }
}
#[test]
fn case_15_ellipse_boundary_and_zero_rigid() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 4.0);
    ok(&h, "anim.bone.influence.set", json!({"boneId":a,"type":"elliptical"}));
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":a,"rotation":90}]}));
    for (x, y, q) in [(2.0, 0.0, 0.0), (3.5, 0.0, 0.5), (2.0, 0.7, 0.5), (5.0, 0.0, 1.0), (2.0, 2.0, 2.0 / 1.4)] {
        let p = deform(&h, &s, json!([{"x":x,"y":y}]));
        let raw = if q < 1.0 { (1f64 - q).powi(2) } else { 0.0 };
        near(w(&p[0], &a), if raw > 0.0 { 1.0 } else { 0.0 });
        let (ex, ey) = if raw > 0.0 { (-y, x) } else { (x, y) };
        near(num(&p[0]["x"]), ex);
        near(num(&p[0]["y"]), ey);
    }
    ok(&h, "anim.transform.set", json!({"nodeIds":[s],"target":"static","position":{"x":7,"y":-3,"z":0}}));
    let p = deform(&h, &s, json!([{"x":2,"y":2}]));
    near(num(&p[0]["x"]), 9.0);
    near(num(&p[0]["y"]), -1.0);
}
#[test]
fn case_16_region_replaces_ellipse() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 4.0);
    let b = make(&h, &s, None, 0.0, 3.0, 0.0, 4.0);
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId":a,"type":"elliptical","regionPath":[{"x":0,"y":-1},{"x":1,"y":-1},{"x":1,"y":1},{"x":0,"y":1}]}),
    );
    for (x, y, inside) in [(0.5f64, 0.5f64, true), (2.0, 0.0, false)] {
        let p = deform(&h, &s, json!([{"x":x,"y":y}]));
        let raw = 1.0 / (y * y + 0.01).powi(2);
        let other = 1.0 / ((y - 3.0).powi(2) + 0.01).powi(2);
        near(w(&p[0], &a), if inside { raw / (raw + other) } else { 0.0 });
        near(w(&p[0], &b), if inside { other / (raw + other) } else { 1.0 });
    }
}
#[test]
fn case_17_stretch_and_blend() {
    let (h, s) = setup();
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":a,"rotation":90,"length":4}]}));
    let points = json!([{"x":2,"y":0},{"x":1,"y":0.5}]);
    let p = deform(&h, &s, points.clone());
    for (i, (x, y)) in [(0.0, 4.0), (-0.5, 2.0)].iter().enumerate() {
        near(num(&p[i]["x"]), *x);
        near(num(&p[i]["y"]), *y);
    }
    let _b = make(&h, &s, None, 0.0, 2.0, 0.0, 2.0);
    let p = deform(&h, &s, points);
    for (i, (x, y)) in [(2f64, 0f64), (1.0, 0.5)].iter().enumerate() {
        let u = 1.0 / (y * y + 0.01).powi(2);
        let v = 1.0 / ((y - 2.0).powi(2) + 0.01).powi(2);
        near(num(&p[i]["x"]), (-y * u + x * v) / (u + v));
        near(num(&p[i]["y"]), (2.0 * x * u + y * v) / (u + v));
    }
}

fn render(h: &ExecutorHandle, frame: u32) -> Value {
    ok(h, "render.frame.run", json!({"frame":frame,"scale":0.25}))
}
fn square(h: &ExecutorHandle) -> Value {
    for id in ["scene:\"Intro\"/element:\"Bob\"", "scene:\"Intro\"/element:\"Background\""] {
        ok(h, "element.visibility.set", json!({"elementIds":[id],"scope":"scene","visible":false}));
    }
    let id = ok(h, "element.create", json!({"type":"drawing","name":"ReviewSquare"}))["elementIds"][0].clone();
    ok(
        h,
        "draw.rectangle.add",
        json!({"elementId":id,"frame":1,"from":{"x":-40,"y":-40},"to":{"x":40,"y":40},"layer":"new"}),
    );
    let doc = h.snapshot().unwrap().unwrap();
    let e = doc.element(&tt_model::Id::parse(id.as_str().unwrap()).unwrap()).unwrap();
    let drawing = e.exposure().as_ref().unwrap()[0].0.as_ref().unwrap();
    let colour = doc
        .palettes()
        .flat_map(|p| p.swatches())
        .find(|s| s.values().values().any(|v| matches!(v, tt_model::entities::palette::SwatchValue::Solid(_))))
        .unwrap()
        .colour_id();
    ok(h, "colour.paint.apply", json!({"drawingId":drawing,"points":[{"x":0,"y":0}],"colourId":colour}));
    id
}
#[test]
fn case_18_rigid_flags_render() {
    let (h, s) = setup();
    let sq = square(&h);
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[sq]}));
    let a = make(&h, &s, None, 0.0, 0.0, 0.0, 2.0);
    let before = render(&h, 1);
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":a,"rotation":70,"x":1}]}));
    let posed = render(&h, 1);
    assert_ne!(posed["data"], before["data"]);
    ok(&h, "element.properties.set", json!({"elementId":sq,"deformable":false}));
    rigid_pixels(&render(&h, 1), &before);
    ok(&h, "element.properties.set", json!({"elementId":sq,"deformable":true}));
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"deformationEnabled":false}));
    rigid_pixels(&render(&h, 1), &before);
}

fn rigid_pixels(a: &Value, b: &Value) {
    let decode = |v: &Value| {
        let bytes = tt_persist::b64::decode(v["data"].as_str().unwrap()).unwrap();
        tt_render::decode_png(&bytes, 8192).unwrap().2
    };
    let (a, b) = (decode(a), decode(b));
    for (x, y) in
        [(240usize, 135usize), (230, 130), (250, 140), (215, 135), (265, 135), (240, 110), (240, 160), (280, 135)]
    {
        let k = (y * 480 + x) * 4;
        assert_eq!(&a[k..k + 4], &b[k..k + 4], "rigid interior/background ({x},{y})");
    }
}

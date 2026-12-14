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
    assert!((a - b).abs() < 1e-8, "got {a}, expected {b}");
}
fn keys(h: &ExecutorHandle, b: &Value, c: &str) -> Value {
    ok(h, "anim.function.get", json!({"nodeId":b,"channel":c}))["keys"].clone()
}
fn chain() -> (ExecutorHandle, Value, Vec<Value>) {
    let h = fixture();
    let s = ok(&h, "anim.skeleton.create", json!({"name":"Review"}))["skeletonId"].clone();
    let mut bs: Vec<Value> = Vec::new();
    for i in 0..3 {
        let mut p = json!({"skeletonId":s,"tip":{"x":i+1,"y":0}});
        if i == 0 {
            p["root"] = json!({"x":0,"y":0});
        } else {
            p["parentBoneId"] = bs[i - 1].clone();
        }
        bs.push(ok(&h, "anim.bone.create", p)["boneId"].clone());
    }
    (h, s, bs)
}
#[test]
fn case12_square_payload_samples() {
    let (h, s, _) = chain();
    let el = ok(&h, "element.create", json!({"type":"drawing","name":"Square"}))["elementIds"][0].clone();
    ok(
        &h,
        "draw.rectangle.add",
        json!({"elementId":el,"frame":1,"from":{"x":-75,"y":-75},"to":{"x":75,"y":75},"layer":"new"}),
    );
    let d = h.snapshot().unwrap().unwrap();
    let e = d.element(&tt_model::Id::parse(el.as_str().unwrap()).unwrap()).unwrap();
    let drawing = e.exposure().as_ref().unwrap()[0].0.as_ref().unwrap();
    let colour = d
        .palettes()
        .flat_map(|p| p.swatches())
        .find(|s| s.values().values().any(|v| matches!(v, tt_model::entities::palette::SwatchValue::Solid(_))))
        .unwrap()
        .colour_id();
    ok(&h, "colour.paint.apply", json!({"drawingId":drawing,"points":[{"x":0,"y":0}],"colourId":colour}));
    ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[el]}));
    for (quality, n) in [("low", 4), ("medium", 8), ("high", 16), ("highest", 32)] {
        ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"vectorQuality":quality}));
        let err = h.canvas_skin("cameraView", el.as_str().unwrap(), "0000000000000000", 0).unwrap_err();
        let stamp = err.details["stamp"].as_str().unwrap();
        let data = h.canvas_skin("cameraView", el.as_str().unwrap(), stamp, 0).unwrap();
        let payload = tt_render::skin::decode_skin(&data).unwrap();
        let fill: Vec<[f64; 2]> = payload
            .records
            .iter()
            .filter_map(|r| match r {
                tt_render::canvas::Record::Solid { vertices, .. }
                | tt_render::canvas::Record::Gradient { vertices, .. }
                    if vertices.iter().all(|v| v.flags & tt_render::canvas::VERTEX_STROKE == 0) =>
                {
                    Some(vertices.iter().map(|v| [f64::from(v.x), f64::from(v.y)]).collect::<Vec<_>>())
                }
                _ => None,
            })
            .flatten()
            .collect();
        // Ruling F-141: every ring sample (each side's t = k / n) is a fill vertex, and every fill vertex lies inside
        // the square or on its sides (the fill grid adds its cells' vertices).
        let corners = [[-75.0, -75.0], [75.0, -75.0], [75.0, 75.0], [-75.0, 75.0]];
        for (i, a) in corners.iter().enumerate() {
            let b: [f64; 2] = corners[(i + 1) % 4];
            for k in 0..n {
                let t = k as f64 / n as f64;
                let q = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                assert!(
                    fill.iter().any(|v| (v[0] - q[0]).hypot(v[1] - q[1]) < 1e-3),
                    "{quality}: the ring sample {q:?} is a fill vertex"
                );
            }
        }
        assert!(
            fill.iter().all(|v| v[0].abs() <= 75.0 + 1e-3 && v[1].abs() <= 75.0 + 1e-3),
            "{quality}: every fill vertex inside the square or on its sides"
        );
    }
}
#[test]
fn case13_exposed_drawing_translation() {
    let h = fixture();
    for el in ["scene:\"Intro\"/element:\"Bob\"", "scene:\"Intro\"/element:\"Background\""] {
        ok(&h, "element.visibility.set", json!({"elementIds":[el],"scope":"scene","visible":false}));
    }
    let el = ok(&h, "element.create", json!({"type":"drawing","name":"Exposures"}))["elementIds"][0].clone();
    for (name, from, to, x) in [("1", 1, 5, -75), ("2", 6, 10, 75)] {
        ok(&h, "element.drawing.create", json!({"elementId":el,"name":name,"exposeFrom":from,"exposeTo":to}));
        ok(
            &h,
            "draw.stroke.add",
            json!({"elementId":el,"frame":from,"kind":"pencil","points":[{"x":x,"y":-60},{"x":x,"y":60}],"thickness":12}),
        );
    }
    let s = ok(&h, "anim.skeleton.create", json!({"name":"ExposureRig","skinIds":[el]}))["skeletonId"].clone();
    let b =
        ok(&h, "anim.bone.create", json!({"skeletonId":s,"root":{"x":0,"y":0},"tip":{"x":2,"y":0}}))["boneId"].clone();
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":b,"x":0.75}]}));
    // D=T(.75,0): input x=-.75,+.75 fields -> output 0,1.5 fields.
    // Camera at quarter scale: origin 240,135, 40 pixels/field -> 240,300.
    for (frame, ink, empty) in [(3, 240usize, 300usize), (8, 300, 240)] {
        let r = ok(&h, "render.frame.run", json!({"frame":frame,"scale":0.25}));
        let bytes = tt_persist::b64::decode(r["data"].as_str().unwrap()).unwrap();
        let (w, _, pixels) = tt_render::decode_png(&bytes, 8192).unwrap();
        assert_eq!(w, 480);
        let at = |x| &pixels[(135 * 480 + x) * 4..(135 * 480 + x) * 4 + 4];
        assert_ne!(at(ink), [255; 4], "frame {frame} ink");
        assert_eq!(at(empty), [255; 4], "frame {frame} empty");
    }
}
#[test]
fn case14_rest_pose_per_channel() {
    let (h, s, bs) = chain();
    ok(&h, "anim.bone.rest.set", json!({"boneId":bs[0],"x":2,"y":3,"rotation":90,"length":2}));
    ok(&h, "anim.function.key.add", json!({"nodeId":bs[0],"channel":"rotation","frame":5,"value":10}));
    ok(&h, "anim.skeleton.restPose.apply", json!({"skeletonId":s,"frame":7}));
    for (i, b) in bs.iter().enumerate() {
        let listed = ok(&h, "anim.key.list", json!({"nodeId":b,"from":7,"to":7}));
        let channels = listed["keys"][0]["channels"].as_array().unwrap();
        for c in ["bone.x", "bone.y", "rotation", "bone.length"] {
            assert_eq!(channels.contains(&json!(c)), i == 0 || c == "rotation" || c == "bone.length");
        }
        for (c, v) in if i == 0 {
            vec![("bone.x", 2.), ("bone.y", 3.), ("rotation", 90.), ("bone.length", 2.)]
        } else {
            vec![("rotation", 0.), ("bone.length", 1.)]
        } {
            let ks = keys(&h, b, c);
            let k = ks.as_array().unwrap().iter().find(|k| k["frame"].as_f64() == Some(7.)).unwrap();
            near(k["value"].as_f64().unwrap(), v);
        }
        if i > 0 {
            assert_eq!(keys(&h, b, "bone.x"), json!([]));
            assert_eq!(keys(&h, b, "bone.y"), json!([]));
        }
    }
}

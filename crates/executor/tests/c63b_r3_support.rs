#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
#![allow(dead_code, reason = "shared review helpers")]
#![allow(clippy::print_stdout, reason = "review measurements")]
use serde_json::{Value, json};
use std::time::Duration;
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
pub type Point = [f64; 2];
pub fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let e = h.invoke(Invocation::user(c, p));
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
pub fn fixture() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(110) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    for el in ["scene:\"Intro\"/element:\"Bob\"", "scene:\"Intro\"/element:\"Background\""] {
        ok(&h, "element.visibility.set", json!({"elementIds":[el],"scope":"scene","visible":false}));
    }
    ok(&h, "app.context.set", json!({"frame":1}));
    h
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
pub fn colour(h: &ExecutorHandle) -> String {
    h.snapshot().unwrap().unwrap().palettes().find(|p| p.name() == "Main").unwrap().swatches()[0]
        .colour_id()
        .as_str()
        .to_owned()
}
pub fn shape(h: &ExecutorHandle, kind: &str) -> Value {
    let e = ok(h, "element.create", json!({"type":"drawing","name":"Review shape"}))["elementIds"][0].clone();
    let (cmd, y) = if kind == "ellipse" {
        ("draw.ellipse.add", 80.0)
    } else if kind == "ring" {
        ("draw.rectangle.add", 100.0)
    } else {
        ("draw.rectangle.add", 30.0)
    };
    ok(
        h,
        cmd,
        json!({"elementId":e,"frame":1,"from":{"x":-300,"y":-y},"to":{"x":300,"y":y},"thickness":0.1,"layer":"new"}),
    );
    if kind == "ellipse" {
        direct_fill(h, &e, &colour(h));
        return e;
    }
    if kind == "ring" {
        let d = ok(h, "draw.drawing.get", json!({"drawingId":drawing(h,&e)}));
        ok(
            h,
            "draw.rectangle.add",
            json!({"drawingId":drawing(h,&e),"from":{"x":-220,"y":-50},"to":{"x":220,"y":50},"thickness":0.1,"layer":d["nodes"][0]["id"]}),
        );
    }
    if kind != "stroke" {
        ok(
            h,
            "colour.paint.apply",
            json!({"drawingId":drawing(h,&e),"points":[{"x":-270,"y":0}],"colourId":colour(h)}),
        );
    }
    e
}
pub fn direct_fill(h: &ExecutorHandle, e: &Value, colour_id: &str) {
    // Turn the stored closed cubic into a directly filled brush outline.
    // This avoids using the planar paint map's separately flattened zone rings as the oracle.
    let doc = h.snapshot().unwrap().unwrap();
    let id = tt_model::Id::parse(&drawing(h, e)).unwrap();
    let ops = [("kind", json!("brush")), ("lineStyle", json!(null)), ("colourId", json!(colour_id))]
        .into_iter()
        .map(|(field, value)| tt_model::change::PatchOp {
            op: "replace",
            from: None,
            path: format!("/nodes/0/strokes/0/{field}"),
            range: None,
            value: Some(value),
            old_value: None,
            elided: false,
        })
        .collect();
    let (doc, _) = doc.with_patched_entries(&[(tt_model::document::EntryKey::Drawing(id), ops)]).unwrap();
    let opened = h.open_document_with(
        doc,
        tt_executor::OpenOptions { path: None, read_only: false, on_unsaved: tt_executor::UnsavedPolicy::Discard },
        tt_executor::Origin::User,
    );
    assert!(opened.is_ok(), "{opened:?}");
}
pub fn rig(h: &ExecutorHandle, e: &Value, quality: &str) -> (Value, Vec<Value>) {
    let s = ok(h, "anim.skeleton.create", json!({"skinIds":[e]}))["skeletonId"].clone();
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
    bs.push(
        ok(h, "anim.bone.create", json!({"skeletonId":s,"root":{"x":0,"y":-1.3},"tip":{"x":0,"y":-0.5}}))["boneId"]
            .clone(),
    );
    ok(h, "anim.skeleton.set", json!({"skeletonId":s,"vectorQuality":quality}));
    (s, bs)
}
pub fn pose(h: &ExecutorHandle, b: &Value, angle: f64) {
    ok(h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":b,"rotation":angle}]}));
}
pub fn payload(h: &ExecutorHandle, e: &Value) -> Vec<u8> {
    let sc = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    let en = sc["entries"].as_array().unwrap().iter().find(|v| v["elementId"] == *e && v["outline"] != true).unwrap();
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
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    pub encoded: String,
}
pub fn render(h: &ExecutorHandle) -> Image {
    let r = ok(h, "render.frame.run", json!({"frame":1,"scale":0.5}));
    let encoded = r["data"].as_str().unwrap().to_owned();
    let b = tt_persist::b64::decode(&encoded).unwrap();
    let (w, ht, px) = tt_render::decode_png(&b, 8192).unwrap();
    Image { w: usize::from(w), h: usize::from(ht), px, encoded }
}
pub fn deform(h: &ExecutorHandle, s: &Value, ps: &[Point]) -> Vec<Point> {
    let points: Vec<_> = ps.iter().map(|p| json!({"x":p[0]/100.0,"y":p[1]/100.0})).collect();
    ok(h, "anim.skeleton.deform.get", json!({"skeletonId":s,"frame":1,"points":points}))["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| [480.0 + 80.0 * p["x"].as_f64().unwrap(), 270.0 - 80.0 * p["y"].as_f64().unwrap()])
        .collect()
}
pub fn paths(h: &ExecutorHandle, e: &Value) -> Vec<tt_vector::path::Path> {
    let d = h.snapshot().unwrap().unwrap();
    let dr = d.drawing(&tt_model::Id::parse(&drawing(h, e)).unwrap()).unwrap();
    dr.nodes()
        .iter()
        .filter_map(|n| n.strokes().as_ref())
        .flatten()
        .map(|st| tt_vector::path::Path::from_points(st.points(), *st.closed()))
        .collect()
}
pub fn sample(path: &tt_vector::path::Path, n: u32, cell: Option<f64>) -> Vec<Point> {
    let mut out = vec![];
    for c in path.segments() {
        let bez = |t: f64| {
            let u = 1.0 - t;
            [
                u.powi(3) * c.p0.x + 3.0 * u * u * t * c.p1.x + 3.0 * u * t * t * c.p2.x + t.powi(3) * c.p3.x,
                u.powi(3) * c.p0.y + 3.0 * u * u * t * c.p1.y + 3.0 * u * t * t * c.p2.y + t.powi(3) * c.p3.y,
            ]
        };
        for i in 0..n {
            let a = bez(f64::from(i) / f64::from(n));
            let b = bez(f64::from(i + 1) / f64::from(n));
            out.push(a);
            if let Some(side) = cell {
                let mut ts = vec![];
                for k in 0..2 {
                    for m in (a[k].min(b[k]) / side).ceil() as i32..=(a[k].max(b[k]) / side).floor() as i32 {
                        let t = (f64::from(m) * side - a[k]) / (b[k] - a[k]);
                        if t > 1e-9 && t < 1.0 - 1e-9 {
                            ts.push(t);
                        }
                    }
                }
                ts.sort_by(f64::total_cmp);
                ts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                out.extend(ts.iter().map(|t| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]));
            }
        }
    }
    out
}
pub fn rings(h: &ExecutorHandle, e: &Value, s: &Value, n: u32) -> Vec<Vec<Point>> {
    paths(h, e).iter().map(|p| deform(h, s, &sample(p, n, Some(600.0 / f64::from(2 * n))))).collect()
}
pub fn segment(p: Point, a: Point, b: Point) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let den = d[0] * d[0] + d[1] * d[1];
    let t = if den == 0.0 { 0.0 } else { ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / den }.clamp(0.0, 1.0);
    (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
}
pub fn distance(r: &[Point], p: Point) -> f64 {
    r.iter().enumerate().map(|(i, a)| segment(p, *a, r[(i + 1) % r.len()])).fold(f64::INFINITY, f64::min)
}
pub fn winding(r: &[Point], p: Point) -> i32 {
    let mut w = 0;
    for (i, a) in r.iter().enumerate() {
        let b = r[(i + 1) % r.len()];
        let z = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
        if a[1] <= p[1] && b[1] > p[1] && z > 0.0 {
            w += 1;
        } else if a[1] > p[1] && b[1] <= p[1] && z < 0.0 {
            w -= 1;
        }
    }
    w
}
pub fn inside(rs: &[Vec<Point>], p: Point) -> bool {
    rs.iter().filter(|r| winding(r, p) != 0).count() % 2 == 1
}
pub fn tint(h: ExecutorHandle, rgba: &str) -> ExecutorHandle {
    let doc = h.snapshot().unwrap().unwrap();
    let p = doc.palettes().find(|p| p.name() == "Main").unwrap();
    let ops = p
        .styles()
        .iter()
        .map(|s| tt_model::change::PatchOp {
            op: "replace",
            from: None,
            path: format!("/swatches/0/values/{}/rgba", s.id()),
            range: None,
            value: Some(json!(rgba)),
            old_value: None,
            elided: false,
        })
        .collect();
    let (doc, _) = doc.with_patched_entries(&[(tt_model::document::EntryKey::Palette(p.id().clone()), ops)]).unwrap();
    let out = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(110) }).unwrap();
    assert!(out.open_document(doc, None, false).is_ok());
    out
}
pub fn check(img: &Image, rs: &[Vec<Point>], expected: Option<[u8; 3]>, fold: bool) -> (usize, usize, usize, u8, f64) {
    let mut counts = (0, 0, 0, 0u8, 0.0f64);
    let mut first = None;
    for y in 0..img.h {
        for x in 0..img.w {
            let p = [x as f64 + 0.5, y as f64 + 0.5];
            let d = rs.iter().map(|r| distance(r, p)).fold(f64::INFINITY, f64::min);
            if d <= 2.0 {
                continue;
            }
            let ins = inside(rs, p);
            let px = &img.px[(y * img.w + x) * 4..(y * img.w + x) * 4 + 3];
            let want = if ins { expected.unwrap_or([32, 80, 160]) } else { [255; 3] };
            let err = px.iter().zip(want).map(|(a, b)| a.abs_diff(b)).max().unwrap();
            if ins {
                counts.0 += 1;
                counts.3 = counts.3.max(err);
            } else {
                counts.1 += 1;
            }
            let bad = if ins {
                if expected.is_some() { err > 2 } else { px.iter().all(|c| *c > 240) }
            } else {
                !fold && err > 111
            };
            if bad {
                counts.2 += 1;
                counts.4 = counts.4.max(d);
                if first.is_none() {
                    first = Some((x, y, px.to_vec(), ins, d));
                }
            }
        }
    }
    assert!(counts.0 > 100 && counts.1 > 100, "non-vacuous judgement {counts:?}");
    if counts.2 > 0 {
        println!("first mismatch {first:?}");
    }
    counts
}

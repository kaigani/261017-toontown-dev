#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod c63b_r2_support;
use c63b_r2_support::*;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
fn patch(path: String, value: Value) -> tt_model::change::PatchOp {
    tt_model::change::PatchOp {
        op: "replace",
        from: None,
        path,
        range: None,
        value: Some(value),
        old_value: None,
        elided: false,
    }
}
fn translucent() -> ExecutorHandle {
    let h = fixture();
    let doc = h.snapshot().unwrap().unwrap();
    let p = doc.palettes().find(|p| p.name() == "Main").unwrap();
    let ops =
        p.styles().iter().map(|s| patch(format!("/swatches/0/values/{}/rgba", s.id()), json!("#2050A080"))).collect();
    let (doc, _) = doc.with_patched_entries(&[(tt_model::document::EntryKey::Palette(p.id().clone()), ops)]).unwrap();
    let out = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(110) }).unwrap();
    assert!(out.open_document(doc, None, false).is_ok());
    out
}
fn fold(h: &ExecutorHandle, hole: bool, angle: f64) -> Value {
    let e = rectangle(h, 200.0, 200.0, false);
    if hole {
        let d = ok(h, "draw.drawing.get", json!({"drawingId":drawing(h,&e)}));
        let layer = d["nodes"][0]["id"].clone();
        ok(
            h,
            "draw.rectangle.add",
            json!({"drawingId":drawing(h,&e),"from":{"x":-35,"y":-75},"to":{"x":35,"y":-25},"layer":layer}),
        );
    }
    ok(h, "colour.paint.apply", json!({"drawingId":drawing(h,&e),"points":[{"x":70,"y":-70}],"colourId":colour(h)}));
    let s = skeleton(h, json!([e]));
    let a =
        ok(h, "anim.bone.create", json!({"skeletonId":s,"root":{"x":0,"y":-1},"tip":{"x":0,"y":0}}))["boneId"].clone();
    let b = ok(h, "anim.bone.create", json!({"skeletonId":s,"parentBoneId":a,"tip":{"x":0,"y":1}}))["boneId"].clone();
    for bone in [&a, &b] {
        ok(
            h,
            "anim.bone.influence.set",
            json!({"boneId":bone,"type":"elliptical","lengthRadius":1.6,"widthRadius":1.6}),
        );
    }
    ok(h, "anim.skeleton.set", json!({"skeletonId":s,"vectorQuality":"highest"}));
    ok(h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":b,"rotation":angle}]}));
    s
}
fn fold_point(p: [f64; 2], angle: f64) -> [f64; 2] {
    let weights = [-0.5, 0.5].map(|y| {
        let q = p[0].hypot(p[1] - y) / 1.6;
        if q < 1.0 { (1.0 - q).powi(2) } else { 0.0 }
    });
    let w = weights[1] / (weights[0] + weights[1]);
    let (si, co) = angle.to_radians().sin_cos();
    // Child rest direction is 90 degrees; its new local rotation is angle.
    [p[0] * (1.0 - w) + w * (co * p[0] - si * p[1]), p[1] * (1.0 - w) + w * (si * p[0] + co * p[1])]
}
fn pixel(img: &(usize, usize, Vec<u8>, Value), p: [f64; 2]) -> [u8; 3] {
    let x = (240.0 + 40.0 * p[0]).floor() as usize;
    let y = (135.0 - 40.0 * p[1]).floor() as usize;
    img.2[(y * img.0 + x) * 4..(y * img.0 + x) * 4 + 3].try_into().unwrap()
}
#[test]
fn case06_translucent_overlap_and_single_coverage_match() {
    let h = translucent();
    fold(&h, false, 130.0);
    let img = render(&h);
    let ps: Vec<[f64; 2]> =
        (0..33).flat_map(|i| (0..33).map(move |j| [-0.8 + 0.05 * f64::from(i), -0.8 + 0.05 * f64::from(j)])).collect();
    let moved: Vec<_> = ps.iter().map(|p| fold_point(*p, 130.0)).collect();
    let edge: Vec<_> = (0..=400)
        .flat_map(|i| {
            let t = -1.0 + f64::from(i) / 200.0;
            [[t, -1.0], [t, 1.0], [-1.0, t], [1.0, t]]
        })
        .map(|p| fold_point(p, 130.0))
        .collect();
    let mut counts = [0; 2];
    let mut max_error = 0.0f64;
    for (i, p) in moved.iter().enumerate() {
        if edge.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 0.09) {
            continue;
        }
        let overlap = moved.iter().enumerate().any(|(j, q)| {
            (ps[i][0] - ps[j][0]).hypot(ps[i][1] - ps[j][1]) > 0.3 && (p[0] - q[0]).hypot(p[1] - q[1]) < 0.025
        });
        let px = pixel(&img, *p);
        let expected = [32., 80., 160.].map(|v| (v * 128.0 + 255.0 * 127.0) / 255.0);
        let err = (0..3).map(|k| (f64::from(px[k]) - expected[k]).abs()).fold(0.0, f64::max);
        // Reject edge samples; only a full 3 by 3 interior neighbourhood is judged.
        if (-1..=1)
            .all(|dx| (-1..=1).all(|dy| pixel(&img, [p[0] + f64::from(dx) / 40.0, p[1] + f64::from(dy) / 40.0]) == px))
        {
            counts[usize::from(overlap)] += 1;
            max_error = max_error.max(err);
        }
    }
    println!("interior single/overlap {counts:?}, max channel error {max_error}");
    assert!(counts.iter().all(|n| *n >= 20));
    assert!(max_error <= 2.0);
}
#[test]
fn case07_hole_remains_paper() {
    let h = fixture();
    fold(&h, true, 90.0);
    let img = render(&h);
    for x in [-0.1, 0.0, 0.1] {
        for y in [-0.55, -0.5, -0.45] {
            assert_eq!(pixel(&img, fold_point([x, y], 90.0)), [255; 3]);
        }
    }
    assert_ne!(pixel(&img, fold_point([0.7, -0.6], 90.0)), [255; 3]);
}
#[test]
fn case08_mirrored_skeleton_mirrors_export() {
    let h = fixture();
    let s = fold(&h, false, 130.0);
    let a = render(&h);
    ok(&h, "anim.transform.set", json!({"nodeIds":[s],"frame":1,"scale":{"x":-1,"y":1}}));
    let b = render(&h);
    let mut ink = 0;
    for y in 1..a.1 - 1 {
        for x in 1..a.0 - 1 {
            let i = (y * a.0 + x) * 4;
            let j = (y * b.0 + (a.0 - 1 - x)) * 4;
            if a.2[i..i + 3] != [255; 3] {
                ink += 1;
            }
            // Exact interiors; at edges accept one neighbouring pixel.
            assert!(
                (-1isize..=1).any(|dy| (-1isize..=1).any(|dx| {
                    let k = ((y as isize + dy) as usize * b.0 + (a.0 as isize - 1 - x as isize + dx) as usize) * 4;
                    b.2[k..k + 3].iter().zip(&a.2[i..i + 3]).all(|(u, v)| u.abs_diff(*v) <= 2)
                })),
                "mirror mismatch {x},{y}, index {j}"
            );
        }
    }
    assert!(ink > 500);
}
fn outline(h: &ExecutorHandle, e: &Value) -> Value {
    scene(h)["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["elementId"] == *e && v["outline"] == true)
        .unwrap()
        .clone()
}
fn distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}
fn rectangle_point(p: [f64; 2]) -> [f64; 2] {
    let raw = [-3.0, -1.0, 1.0].map(|x| {
        let dx = (p[0] - x).clamp(0.0, 2.0) + x - p[0];
        1.0 / (dx * dx + p[1] * p[1] + 0.01).powi(2)
    });
    let w = (raw[1] + raw[2]) / raw.iter().sum::<f64>();
    let (si, co) = 60f64.to_radians().sin_cos();
    [
        p[0] * (1.0 - w) + w * (co * (p[0] + 1.0) - si * p[1] - 1.0),
        p[1] * (1.0 - w) + w * (si * (p[0] + 1.0) + co * p[1]),
    ]
}
#[expect(clippy::print_stdout, reason = "review measurements")]
fn check_outline(filled: bool, samples: u32) {
    let h = fixture();
    let e = rectangle(&h, 600.0, 60.0, filled);
    let s = skeleton(&h, json!([e]));
    let bs = chain(&h, &s);
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"vectorQuality":if samples==32{"highest"}else{"medium"}}));
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":bs[1],"rotation":60}]}));
    ok(&h, "edit.selection.set", json!({"context":"staging","ids":[e]}));
    ok(&h, "drawAid.selectionDisplay.set", json!({"outlineOnSelection":true,"boxHighlighting":true}));
    payload(&h, &e);
    let en = outline(&h, &e);
    let pose = en["skinOutline"]["pose"].as_str().unwrap();
    let data = h.canvas_skin_outline("cameraView", e.as_str().unwrap(), pose, 8, 0).unwrap();
    let out = tt_render::canvas::decode(&data).unwrap();
    assert_eq!(out.flags & 1, 1);
    // Independently sample the actual stored cubic segments, including the closing side.
    let doc = h.snapshot().unwrap().unwrap();
    let dr = doc.drawing(&tt_model::Id::parse(&drawing(&h, &e)).unwrap()).unwrap();
    let stroke = dr.nodes().iter().filter_map(|n| n.strokes().as_ref()).flatten().next().unwrap();
    let path = tt_vector::path::Path::from_points(stroke.points(), *stroke.closed());
    let mut rest = vec![];
    let mut expected = vec![];
    // Ruling F-141 (case 09b): a filled skin's outline also passes through the rest ring's crossings of the fill grid's
    // lines (the multiples of the larger side of the fill's rest bounds over 2 x samples), in order along the ring.
    let cell = 600.0 / f64::from(2 * samples);
    for c in path.segments() {
        let mut last: Option<[f64; 2]> = None;
        for i in 0..=samples {
            let t = f64::from(i) / f64::from(samples);
            let u = 1.0 - t;
            let p = [
                u * u * u * c.p0.x + 3.0 * u * u * t * c.p1.x + 3.0 * u * t * t * c.p2.x + t * t * t * c.p3.x,
                u * u * u * c.p0.y + 3.0 * u * u * t * c.p1.y + 3.0 * u * t * t * c.p2.y + t * t * t * c.p3.y,
            ];
            if let Some(a) = last.filter(|_| filled) {
                let mut ts = vec![];
                for k in 0..2 {
                    let mut m = (a[k].min(p[k]) / cell).ceil();
                    while m * cell <= a[k].max(p[k]) {
                        let t = (m * cell - a[k]) / (p[k] - a[k]);
                        if t > 1e-9 && t < 1.0 - 1e-9 {
                            ts.push(t);
                        }
                        m += 1.0;
                    }
                }
                ts.sort_by(f64::total_cmp);
                for t in ts {
                    let x = [a[0] + (p[0] - a[0]) * t, a[1] + (p[1] - a[1]) * t];
                    rest.push(json!({"x":x[0]/100.0,"y":x[1]/100.0}));
                    let q = rectangle_point([x[0] / 100.0, x[1] / 100.0]);
                    expected.push([100.0 * q[0], 100.0 * q[1]]);
                }
            }
            last = Some(p);
            rest.push(json!({"x":p[0]/100.0,"y":p[1]/100.0}));
            let q = rectangle_point([p[0] / 100.0, p[1] / 100.0]);
            expected.push([100.0 * q[0], 100.0 * q[1]]);
        }
    }
    let deformed = ok(&h, "anim.skeleton.deform.get", json!({"skeletonId":s,"frame":1,"points":rest}));
    for (q, p) in deformed["points"].as_array().unwrap().iter().zip(&expected) {
        near(q["x"].as_f64().unwrap() * 100.0, p[0], 1e-4);
        near(q["y"].as_f64().unwrap() * 100.0, p[1], 1e-4);
    }
    let vertices: Vec<_> = out
        .records
        .iter()
        .flat_map(|r| match r {
            tt_render::canvas::Record::Solid { vertices, .. } => {
                vertices.iter().map(|v| [f64::from(v.x), f64::from(v.y)]).collect::<Vec<_>>()
            }
            _ => vec![],
        })
        .collect();
    assert!(!vertices.is_empty());
    let slack = tt_render::canvas::tolerance(8) * 2.0 + 1e-4;
    let max = vertices
        .iter()
        .map(|p| expected.windows(2).map(|q| distance(*p, q[0], q[1])).fold(f64::INFINITY, f64::min))
        .fold(0.0, f64::max);
    println!(
        "filled {filled}, {} outline vertices, maximum distance {max} du; width allowance {slack}",
        vertices.len()
    );
    let triangles: Vec<[[f64; 2]; 3]> = out
        .records
        .iter()
        .flat_map(|r| match r {
            tt_render::canvas::Record::Solid { vertices, indices } => indices
                .as_chunks::<3>()
                .0
                .iter()
                .copied()
                .map(|is: [u32; 3]| is.map(|i| [f64::from(vertices[i as usize].x), f64::from(vertices[i as usize].y)]))
                .collect::<Vec<_>>(),
            _ => vec![],
        })
        .collect();
    let center_gap = expected
        .iter()
        .map(|p| {
            triangles
                .iter()
                .map(|tri| {
                    let cross =
                        |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
                    let signs = [cross(tri[0], tri[1]), cross(tri[1], tri[2]), cross(tri[2], tri[0])];
                    if signs.iter().all(|v| *v >= 0.0) || signs.iter().all(|v| *v <= 0.0) {
                        0.0
                    } else {
                        (0..3).map(|i| distance(*p, tri[i], tri[(i + 1) % 3])).fold(f64::INFINITY, f64::min)
                    }
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max);
    println!("quality samples {samples}, expected-centre to payload gap {center_gap} du");
    // Finish stale/off checks even if the geometric assertion fails.
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":bs[1],"rotation":20}]}));
    assert_eq!(h.canvas_skin_outline("cameraView", e.as_str().unwrap(), pose, 8, 0).unwrap_err().code, "canvas.stale");
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"deformationEnabled":false}));
    assert!(outline(&h, &e).get("skinOutline").is_none());
    assert!(center_gap <= 1e-4, "expected centre absent from outline: {center_gap} du");
    assert!(max <= slack, "outline payload is {max} du away from spec sum; allowance {slack}");
}
#[test]
fn case09_outline_stale_and_off() {
    check_outline(false, 8);
    check_outline(false, 32);
}
#[test]
fn case09b_filled_rectangle_outline() {
    check_outline(true, 8);
    check_outline(true, 32);
}
fn dense(h: &ExecutorHandle, n: u32) -> Value {
    let e = create(h, "drawing", &format!("Preparation {}", tree(h).len()));
    let ps: Vec<_> = (0..n)
        .map(|i| {
            let t = f64::from(i) / f64::from(n - 1);
            json!({"x":-300.0+600.0*t,"y":50.0*(23.0*t).sin()})
        })
        .collect();
    ok(
        h,
        "draw.stroke.add",
        json!({"elementId":e,"frame":1,"kind":"pencil","points":ps,"fit":false,"thickness":6,"colourId":colour(h)}),
    );
    e
}
#[test]
fn case10_preparation_is_async_and_blocks_drawing_edits() {
    let h = fixture();
    let e = dense(&h, 1600);
    let s = skeleton(&h, json!([e]));
    bone(&h, &s, -3.0, 0.0);
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"vectorQuality":"highest"}));
    let start = Instant::now();
    let en = entry(&h, &e);
    assert!(start.elapsed().as_secs_f64() < 2.0);
    assert_eq!(en["skin"]["state"], "pending");
    let err = h
        .invoke(Invocation::user(
            "draw.stroke.add",
            json!({"elementId":e,"frame":1,"kind":"pencil","points":[{"x":0,"y":0},{"x":10,"y":10}],"thickness":6}),
        ))
        .error
        .unwrap();
    assert_eq!(err.code, "anim.busyDeforming");
    payload(&h, &e);
    assert_eq!(entry(&h, &e)["skin"]["state"], "ready");
}
#[test]
fn case11_seventeen_cancelled_keys_are_retained() {
    let h = fixture();
    let s = skeleton(&h, json!([]));
    let b = bone(&h, &s, -3.0, 0.0);
    let mut es = vec![];
    for _ in 0..17 {
        let e = dense(&h, 800);
        ok(&h, "anim.skeleton.skin.add", json!({"skeletonId":s,"elementIds":[e]}));
        let en = entry(&h, &e);
        assert_eq!(en["skin"]["state"], "pending");
        let err =
            h.canvas_skin("cameraView", e.as_str().unwrap(), en["skin"]["stamp"].as_str().unwrap(), 0).unwrap_err();
        assert_eq!(err.code, "canvas.pending");
        let job = err.details["jobId"].as_str().unwrap();
        h.jobs().cancel(job).unwrap();
        let rec = h.jobs().wait(job, Duration::from_secs(110)).unwrap().0;
        assert_eq!(rec.state, tt_executor::JobState::Cancelled);
        ok(&h, "element.visibility.set", json!({"elementIds":[e],"scope":"scene","visible":false}));
        es.push(e);
    }
    ok(&h, "element.visibility.set", json!({"elementIds":[es[0]],"scope":"scene","visible":true}));
    assert_eq!(entry(&h, &es[0])["skin"]["state"], "cancelled");
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":b,"rotation":30}]}));
    assert_eq!(entry(&h, &es[0])["skin"]["state"], "cancelled");
    ok(
        &h,
        "draw.stroke.add",
        json!({"elementId":es[0],"frame":1,"kind":"pencil","points":[{"x":0,"y":0},{"x":10,"y":10}],"thickness":6}),
    );
    assert_eq!(entry(&h, &es[0])["skin"]["state"], "pending");
    for j in h.jobs().list(None, None) {
        if !matches!(
            j.state,
            tt_executor::JobState::Cancelled | tt_executor::JobState::Succeeded | tt_executor::JobState::Failed
        ) {
            h.jobs().cancel(&j.job_id).unwrap();
            h.jobs().wait(&j.job_id, Duration::from_secs(110)).unwrap();
        }
    }
}

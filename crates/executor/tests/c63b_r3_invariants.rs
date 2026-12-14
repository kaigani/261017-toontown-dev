#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
#![allow(clippy::print_stdout, reason = "review measurements")]
mod c63b_r3_support;
use c63b_r3_support::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use tt_render::canvas::{Record, VERTEX_STROKE};

fn setup(kind: &str, q: &str, alpha: bool) -> (tt_executor::ExecutorHandle, Value, Value, Vec<Value>) {
    let h = tint(fixture(), if alpha { "#2050A080" } else { "#2050A0FF" });
    let e = shape(&h, kind);
    let (s, bs) = rig(&h, &e, q);
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId":bs[3],"type":"elliptical","lengthRadius":0.01,"widthRadius":0.01}),
    );
    (h, e, s, bs)
}
#[test]
fn case08_opaque_interiors_have_no_grid_seams() {
    let mut failures = vec![];
    for kind in ["bar", "ellipse"] {
        for (q, n) in [("medium", 8), ("highest", 32)] {
            for angle in [0.0, 60.0] {
                let (h, e, s, bs) = setup(kind, q, false);
                pose(&h, &bs[1], angle);
                let r = check(&render(&h), &rings(&h, &e, &s, n), Some([32, 80, 160]), false);
                println!("case08 {kind} {q} {angle}: {r:?}");
                if r.3 > 1 {
                    failures.push((kind, q, angle, r));
                }
            }
        }
    }
    assert!(failures.is_empty(), "interior seam/colour errors {failures:?}");
}
#[test]
fn case09_translucent_single_coverage() {
    let expected = [32u16, 80, 160].map(|v| ((v * 128 + 255 * 127 + 127) / 255) as u8);
    let mut failures = vec![];
    for kind in ["bar", "ellipse"] {
        for (q, n) in [("medium", 8), ("highest", 32)] {
            for angle in [30.0, 60.0] {
                let (h, e, s, bs) = setup(kind, q, true);
                pose(&h, &bs[1], angle);
                let r = check(&render(&h), &rings(&h, &e, &s, n), Some(expected), false);
                println!("case09 {kind} {q} {angle}: expected {expected:?}, {r:?}");
                if r.3 > 2 {
                    failures.push((kind, q, angle, r));
                }
            }
        }
    }
    assert!(failures.is_empty(), "single-coverage errors {failures:?}");
}
fn area(r: &[Point]) -> f64 {
    r.iter()
        .enumerate()
        .map(|(i, a)| {
            let b = r[(i + 1) % r.len()];
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}
#[test]
fn case10_rest_triangles_cell_area_and_nondegeneracy() {
    let mut failures = vec![];
    for kind in ["bar", "ring", "ellipse"] {
        for (q, n) in [("medium", 8), ("highest", 32)] {
            let (h, e, _, _) = setup(kind, q, false);
            let p = tt_render::skin::decode_skin(&payload(&h, &e)).unwrap();
            let side = 600.0 / f64::from(2 * n);
            let mut total = 0.0;
            let mut count = 0;
            let mut min_area = f64::INFINITY;
            let mut degenerate = 0;
            for r in &p.records {
                if let Record::Solid { vertices, indices } = r {
                    if vertices.iter().any(|v| v.flags & VERTEX_STROKE != 0) {
                        continue;
                    }
                    for t in indices.as_chunks::<3>().0.iter() {
                        let tri: Vec<_> = t
                            .iter()
                            .map(|i| [f64::from(vertices[*i as usize].x), f64::from(vertices[*i as usize].y)])
                            .collect();
                        let a = area(&tri);
                        min_area = min_area.min(a);
                        if a == 0.0 {
                            degenerate += 1;
                        }
                        total += a;
                        count += 1;
                        for k in 0..2 {
                            let lo = tri.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
                            let hi = tri.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
                            let cell = ((lo + hi) / 2.0 / side).floor();
                            assert!(
                                lo >= cell * side - 1e-3 && hi <= (cell + 1.0) * side + 1e-3,
                                "triangle spans cells {tri:?}, side {side}"
                            );
                        }
                    }
                }
            }
            let mut polys: Vec<_> = paths(&h, &e).iter().map(|p| area(&sample(p, n, None))).collect();
            polys.sort_by(|a, b| b.total_cmp(a));
            let expected = polys[0] - polys.iter().skip(1).sum::<f64>();
            let rel = (total - expected).abs() / expected;
            println!(
                "case10 {kind} {q}: {count} triangles, {degenerate} degenerate, min area {min_area}, area {total}, expected {expected}, relative error {rel}"
            );
            if count == 0 || rel > 0.001 || degenerate > 0 {
                failures.push((kind, q, degenerate, rel));
            }
        }
    }
    assert!(failures.is_empty(), "case10 failures: {failures:?}");
}
#[test]
fn case11_shared_places_have_equal_weights() {
    for kind in ["bar", "ring", "ellipse"] {
        for q in ["medium", "highest"] {
            let (h, e, _, _) = setup(kind, q, false);
            let p = tt_render::skin::decode_skin(&payload(&h, &e)).unwrap();
            let mut known = HashMap::new();
            let mut at = 0;
            let mut duplicate = 0;
            let mut fill_count = 0;
            for r in &p.records {
                if let Record::Solid { vertices, .. } | Record::Gradient { vertices, .. } = r {
                    for v in vertices {
                        let (bs, ws) = p.weights.vertex(at);
                        if v.flags & VERTEX_STROKE == 0 {
                            fill_count += 1;
                            let key = ((v.x + 0.0).to_bits(), (v.y + 0.0).to_bits());
                            let value = (bs.to_vec(), ws.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
                            if let Some(old) = known.insert(key, value.clone()) {
                                assert_eq!(old, value);
                                duplicate += 1;
                            }
                        }
                        at += 1;
                    }
                }
            }
            println!("case11 {kind} {q}: {fill_count} fill vertices, duplicates {duplicate}, distinct {}", known.len());
            assert!(fill_count > 50);
            assert_eq!(duplicate, 0);
        }
    }
}
fn triangles(records: &[Record], only_fill: bool) -> Vec<[Point; 3]> {
    records
        .iter()
        .flat_map(|r| match r {
            Record::Solid { vertices, indices } | Record::Gradient { vertices, indices, .. } => {
                if only_fill && vertices.iter().any(|v| v.flags & VERTEX_STROKE != 0) {
                    return vec![];
                }
                indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|is| {
                        std::array::from_fn(|k| {
                            let v = vertices[is[k] as usize];
                            [f64::from(v.x), f64::from(v.y)]
                        })
                    })
                    .collect()
            }
            _ => vec![],
        })
        .collect()
}
fn in_triangle(t: &[Point; 3], p: Point) -> bool {
    let mut s = [0.0; 3];
    for k in 0..3 {
        let a = t[k];
        let b = t[(k + 1) % 3];
        s[k] = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    }
    s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
}
#[test]
fn case12_outline_and_stroke_share_sampled_points() {
    for filled in [false, true] {
        for (q, n) in [("medium", 8), ("highest", 32)] {
            let (h, e, s, bs) = setup(if filled { "bar" } else { "stroke" }, q, false);
            pose(&h, &bs[1], 60.0);
            let data = payload(&h, &e);
            let skin = tt_render::skin::decode_skin(&data).unwrap();
            ok(&h, "edit.selection.set", json!({"context":"staging","ids":[e]}));
            ok(&h, "drawAid.selectionDisplay.set", json!({"outlineOnSelection":true,"boxHighlighting":true}));
            let sc = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
            let en =
                sc["entries"].as_array().unwrap().iter().find(|v| v["elementId"] == e && v["outline"] == true).unwrap();
            let pose = en["skinOutline"]["pose"].as_str().unwrap();
            let out = tt_render::canvas::decode(
                &h.canvas_skin_outline("cameraView", e.as_str().unwrap(), pose, 8, 0).unwrap(),
            )
            .unwrap();
            let expected = deform(
                &h,
                &s,
                &sample(&paths(&h, &e)[0], n, if filled { Some(600.0 / f64::from(2 * n)) } else { None }),
            );
            // Convert exported pixel positions back to skeleton drawing units (identity plane here).
            let expected: Vec<_> = expected.iter().map(|p| [(p[0] - 480.0) / 0.8, (270.0 - p[1]) / 0.8]).collect();
            let tris = triangles(&out.records, false);
            let mut gap = 0.0f64;
            let mut offset = 0.0f64;
            for p in &expected {
                gap = gap.max(
                    tris.iter()
                        .map(|t| if in_triangle(t, *p) { 0.0 } else { distance(t, *p) })
                        .fold(f64::INFINITY, f64::min),
                );
            }
            for t in &tris {
                for p in t {
                    offset = offset.max(distance(&expected, *p));
                }
            }
            // The visible outline has finite hairline width; its centre includes each exact sum.
            assert!(gap < 1e-4 && offset <= tt_render::canvas::tolerance(8) * 2.0 + 1e-4, "gap {gap}, offset {offset}");
            // Every expected centre point lies in the deformed stroke mesh (within f32 rounding).
            let stroke: Vec<_> = skin
                .records
                .iter()
                .filter(|r| match r {
                    Record::Solid { vertices, .. } => vertices.iter().any(|v| v.flags & VERTEX_STROKE != 0),
                    _ => false,
                })
                .cloned()
                .collect();
            let rest_tris = triangles(&stroke, false);
            let all: Vec<_> = rest_tris.iter().flatten().copied().collect();
            let moved = deform(&h, &s, &all);
            let mut stroke_gap = 0.0f64;
            for p in &expected {
                let p = [480.0 + 0.8 * p[0], 270.0 - 0.8 * p[1]];
                stroke_gap = stroke_gap.max(
                    moved
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|t| {
                            let tri = [t[0], t[1], t[2]];
                            if in_triangle(&tri, p) { 0.0 } else { distance(&tri, p) }
                        })
                        .fold(f64::INFINITY, f64::min),
                );
            }
            println!(
                "case12 fill {filled} {q}: expected {}, outline gap {gap} du, offset {offset} du, stroke gap {stroke_gap} px",
                expected.len()
            );
            assert!(stroke_gap < 1e-4);
        }
    }
}
#[test]
fn case13_payload_union_matches_export() {
    for kind in ["bar", "ring"] {
        for (q, n) in [("medium", 8), ("highest", 32)] {
            for angle in [60.0, 130.0] {
                let (h, e, s, bs) = setup(kind, q, false);
                pose(&h, &bs[1], angle);
                let p = tt_render::skin::decode_skin(&payload(&h, &e)).unwrap();
                let sc = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
                let sk = sc["skeletons"].as_array().unwrap().iter().find(|v| v["id"] == s).unwrap();
                let ds = sk["d"].as_array().unwrap();
                let mut at = 0;
                let mut moved_tris = vec![];
                for r in &p.records {
                    if let Record::Solid { vertices, indices } = r {
                        let moved: Vec<Point> = vertices
                            .iter()
                            .enumerate()
                            .map(|(i, v)| {
                                let (bi, ws) = p.weights.vertex(at + i);
                                let mut q = [0.0; 2];
                                for (b, w) in bi.iter().zip(ws) {
                                    let d = ds[*b as usize].as_array().unwrap();
                                    let d: Vec<_> = d.iter().map(|v| v.as_f64().unwrap()).collect();
                                    q[0] += f64::from(*w) * (d[0] * f64::from(v.x) + d[2] * f64::from(v.y) + d[4]);
                                    q[1] += f64::from(*w) * (d[1] * f64::from(v.x) + d[3] * f64::from(v.y) + d[5]);
                                }
                                if bi.is_empty() {
                                    q = [f64::from(v.x), f64::from(v.y)];
                                }
                                [480.0 + 0.8 * q[0], 270.0 - 0.8 * q[1]]
                            })
                            .collect();
                        if vertices.iter().all(|v| v.flags & VERTEX_STROKE == 0) {
                            moved_tris.extend(
                                indices
                                    .as_chunks::<3>()
                                    .0
                                    .iter()
                                    .map(|t| [moved[t[0] as usize], moved[t[1] as usize], moved[t[2] as usize]]),
                            );
                        }
                        at += vertices.len();
                    }
                }
                let img = render(&h);
                let rs = rings(&h, &e, &s, n);
                let (mut judged, mut wrong, mut union_inside) = (0, 0, 0);
                for y in (1..img.h).step_by(3) {
                    for x in (1..img.w).step_by(3) {
                        let pos = [x as f64 + 0.5, y as f64 + 0.5];
                        if rs.iter().any(|r| distance(r, pos) < 3.0) {
                            continue;
                        }
                        let cover = moved_tris.iter().any(|t| in_triangle(t, pos));
                        let i = (y * img.w + x) * 4;
                        let ink = img.px[i] < 144;
                        judged += 1;
                        if cover {
                            union_inside += 1;
                        }
                        if cover != ink {
                            wrong += 1;
                        }
                    }
                }
                println!(
                    "case13 {kind} {q} {angle}: {judged} samples, union interior {union_inside}, disagreements {wrong}"
                );
                assert!(union_inside > 100);
                assert_eq!(wrong, 0);
            }
        }
    }
}

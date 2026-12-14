#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
#![allow(clippy::print_stdout, reason = "review measurements")]
mod c63b_r3_support;
use c63b_r3_support::*;
use serde_json::json;

fn run(
    kind: &str,
    quality: &str,
    angle: f64,
    joint: usize,
    transform: Option<serde_json::Value>,
    stretch: bool,
) -> (usize, usize, usize, u8, f64) {
    let h = tint(fixture(), "#2050A0FF");
    let e = shape(&h, kind);
    let (s, bs) = rig(&h, &e, quality);
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId":bs[3],"type":"elliptical","lengthRadius":0.01,"widthRadius":0.01}),
    );
    pose(&h, &bs[joint], angle);
    if stretch {
        ok(
            &h,
            "anim.bone.pose.set",
            json!({"frame":1,"bones":[{"boneId":bs[1],"length":3},{"boneId":bs[0],"x":-2.5,"y":-0.4}]}),
        );
    }
    if let Some(mut v) = transform {
        v["nodeIds"] = json!([s]);
        v["frame"] = json!(1);
        ok(&h, "anim.transform.set", v);
    }
    let n = if quality == "medium" { 8 } else { 32 };
    let rs = rings(&h, &e, &s, n);
    let img = render(&h);
    let result = check(&img, &rs, None, false);
    println!(
        "{kind} {quality} angle {angle} joint {joint} stretch {stretch}: inside/outside/wrong/channel/distance {result:?}"
    );
    result
}
#[test]
fn case01_bar_polygon_and_dense_chord_error() {
    for (quality, n) in [("medium", 8), ("highest", 32)] {
        let h = tint(fixture(), "#2050A0FF");
        let e = shape(&h, "bar");
        let (s, bs) = rig(&h, &e, quality);
        pose(&h, &bs[1], 60.0);
        let path = paths(&h, &e).remove(0);
        let rest = sample(&path, n, Some(600.0 / f64::from(2 * n)));
        let rs = deform(&h, &s, &rest);
        // Independent four-bone infinite-weight sum, including the unmoved free bone.
        let mut sum_error = 0.0f64;
        for (p, q) in rest.iter().zip(&rs) {
            let p = p.map(|v| v / 100.0);
            let mut w: Vec<f64> = [(-3.0, -1.0), (-1.0, 1.0), (1.0, 3.0)]
                .iter()
                .map(|(lo, hi)| 1.0 / ((p[0] - p[0].clamp(*lo, *hi)).powi(2) + p[1] * p[1] + 0.01).powi(2))
                .collect();
            w.push(1.0 / (p[0] * p[0] + (p[1] - p[1].clamp(-1.3, -0.5)).powi(2) + 0.01).powi(2));
            let moving = (w[1] + w[2]) / w.iter().sum::<f64>();
            let (si, co) = 60f64.to_radians().sin_cos();
            let ex = [
                p[0] * (1.0 - moving) + moving * (co * (p[0] + 1.0) - si * p[1] - 1.0),
                p[1] * (1.0 - moving) + moving * (si * (p[0] + 1.0) + co * p[1]),
            ];
            sum_error = sum_error.max((q[0] - 480.0 - 80.0 * ex[0]).hypot(q[1] - 270.0 + 80.0 * ex[1]));
        }
        assert!(sum_error < 1e-7, "independent sum error {sum_error}");
        let mut dense_rest = vec![];
        for i in 0..300 {
            dense_rest.push([-300.0 + 2.0 * f64::from(i), -30.0]);
        }
        for i in 0..30 {
            dense_rest.push([300.0, -30.0 + 2.0 * f64::from(i)]);
        }
        for i in 0..300 {
            dense_rest.push([300.0 - 2.0 * f64::from(i), 30.0]);
        }
        for i in 0..30 {
            dense_rest.push([-300.0, 30.0 - 2.0 * f64::from(i)]);
        }
        let dense = deform(&h, &s, &dense_rest);
        let mut haus = dense.iter().map(|p| distance(&rs, *p)).fold(0.0, f64::max);
        for (i, a) in rs.iter().enumerate() {
            let b = rs[(i + 1) % rs.len()];
            for k in 0..100 {
                let t = f64::from(k) / 100.0;
                haus = haus.max(distance(&dense, [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]));
            }
        }
        let img = render(&h);
        let result = check(&img, &[rs], None, false);
        println!(
            "case01 {quality}: dense-to-polygon symmetric distance {haus:.6} px = {:.9} fields at 80 px/field; sum error {sum_error}; raster {result:?}",
            haus / 80.0
        );
        assert_eq!(result.2, 0, "export differs more than 2 pixels from expected polygon");
    }
}
#[test]
fn case02_other_bends_and_first_joint() {
    for angle in [30.0, 90.0, 130.0] {
        for joint in [0, 1] {
            let r = run("bar", "medium", angle, joint, None, false);
            assert_eq!(r.2, 0);
        }
    }
}
#[test]
fn case03_stretch_and_root_move() {
    assert_eq!(run("bar", "highest", 60.0, 1, None, true).2, 0);
}
#[test]
fn case04_bent_ring_hole_and_band() {
    for q in ["medium", "highest"] {
        assert_eq!(run("ring", q, 60.0, 1, None, false).2, 0);
    }
}
#[test]
fn case05_curved_shape() {
    for q in ["medium", "highest"] {
        assert_eq!(run("ellipse", q, 60.0, 1, None, false).2, 0);
    }
}
#[test]
fn case06_two_fills_painter_order() {
    let h = tint(fixture(), "#2050A0FF");
    let e = shape(&h, "bar");
    let second = h.snapshot().unwrap().unwrap().palettes().find(|p| p.name() == "Main").unwrap().swatches()[4]
        .colour_id()
        .as_str()
        .to_owned();
    ok(
        &h,
        "draw.rectangle.add",
        json!({"drawingId":drawing(&h,&e),"from":{"x":-180,"y":-20},"to":{"x":180,"y":60},"layer":"new","thickness":2}),
    );
    ok(&h, "colour.paint.apply", json!({"drawingId":drawing(&h,&e),"points":[{"x":0,"y":50}],"colourId":second}));
    let (s, bs) = rig(&h, &e, "highest");
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId":bs[3],"type":"elliptical","lengthRadius":0.01,"widthRadius":0.01}),
    );
    pose(&h, &bs[1], 60.0);
    let img = render(&h);
    let rs = rings(&h, &e, &s, 32);
    let refp = deform(&h, &s, &[[0.0, 50.0]])[0];
    let idx = (refp[1] as usize * img.w + refp[0] as usize) * 4;
    // The sample document active Night Ink swatch is #101010FF.
    let expected: &[u8] = &[16, 16, 16];
    assert_eq!(&img.px[idx..idx + 3], expected);
    assert_ne!(expected, &[32, 80, 160]);
    let ps: Vec<_> = (-12..=12).flat_map(|x| [-10.0, 0.0, 10.0].map(move |y| [f64::from(x) * 10.0, y])).collect();
    let mut judged = 0;
    let mut worst = 0;
    for p in deform(&h, &s, &ps) {
        if rs.iter().any(|r| distance(r, p) < 3.0) {
            continue;
        }
        let i = (p[1] as usize * img.w + p[0] as usize) * 4;
        worst = worst.max(img.px[i..i + 3].iter().zip(expected).map(|(a, b)| a.abs_diff(*b)).max().unwrap());
        judged += 1;
    }
    println!("case06 upper fill {expected:?}, overlap points {judged}, worst {worst}");
    assert!(judged > 20);
    assert!(worst <= 2);
}
#[test]
fn case07_mirror_and_skew() {
    for v in [json!({"scale":{"x":-1,"y":1}}), json!({"skew":20})] {
        assert_eq!(run("bar", "highest", 60.0, 1, Some(v), false).2, 0);
    }
}

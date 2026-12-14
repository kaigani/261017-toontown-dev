#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
mod c63b_r2_support;
use c63b_r2_support::*;
use serde_json::json;
use std::time::Instant;
fn u16at(b: &[u8], o: usize) -> usize {
    usize::from(u16::from_le_bytes(b[o..o + 2].try_into().unwrap()))
}
fn u32at(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize
}
fn f32at(b: &[u8], o: usize) -> f64 {
    f64::from(f32::from_le_bytes(b[o..o + 4].try_into().unwrap()))
}
type Vertex = ([f64; 2], Vec<(usize, f64)>);
// Independent section 18 reader, including its record and sparse-weight rules.
fn decode(b: &[u8]) -> (usize, Vec<Vertex>) {
    assert_eq!(&b[..4], b"TTSK");
    assert_eq!(u16at(b, 4), 2);
    assert_eq!(u16at(b, 6), 0);
    assert_eq!(u16at(b, 8), 152);
    assert!(b[10] <= 3);
    let bones = u32at(b, 64);
    assert!(bones > 0);
    for start in [32, 88, 116] {
        assert!(b[start..start + 26].iter().all(|c| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c)));
    }
    for o in (72..88).step_by(4) {
        assert!(f32at(b, o).is_finite());
    }
    let colours = u32at(b, 12);
    let mut o = 152;
    for _ in 0..colours {
        let len = u16at(b, o);
        assert!(b[o + 2] <= 2);
        o += (8 + len + 3) & !3;
    }
    let mut vs = vec![];
    for _ in 0..u32at(b, 60) {
        let kind = u16at(b, o);
        assert!(kind == 1 || kind == 2);
        let len = u32at(b, o + 4);
        let mesh = if kind == 1 { o + 8 } else { o + 36 + 8 * usize::from(b[o + 9]) };
        let n = u32at(b, mesh);
        let ni = u32at(b, mesh + 4);
        assert_eq!(ni % 3, 0);
        assert_eq!(mesh + 8 + 12 * n + 4 * ni, o + len);
        for i in 0..n {
            let k = mesh + 8 + 12 * i;
            let p = [f32at(b, k), f32at(b, k + 4)];
            assert!(p.iter().all(|v| v.is_finite()));
            assert!(u16at(b, k + 8) < colours);
            vs.push((p, vec![]));
        }
        for i in 0..ni {
            assert!(u32at(b, mesh + 8 + 12 * n + 4 * i) < n);
        }
        o += len;
    }
    assert_eq!(vs.len(), u32at(b, 68));
    let mut total = 0;
    for (_, ws) in &mut vs {
        let n = u32at(b, o);
        o += 4;
        assert!(n <= bones);
        total += n;
        assert!(total <= 8_388_608);
        for _ in 0..n {
            let i = u32at(b, o);
            let w = f32at(b, o + 4);
            o += 8;
            assert!(i < bones);
            assert!(w > 0.0 && w <= 1.0 && w.is_finite());
            if let Some(&(last, _)) = ws.last() {
                assert!(i > last);
            }
            ws.push((i, w));
        }
        if n > 0 {
            near(ws.iter().map(|p| p.1).sum(), 1.0, 1e-5);
        }
    }
    assert_eq!(o, b.len());
    (bones, vs)
}
fn raw(p: [f64; 2]) -> [f64; 3] {
    let d = |x: f64| {
        let dx = (p[0] - x).clamp(0.0, 1.0) + x - p[0];
        dx * dx + p[1] * p[1]
    };
    let q = (((p[0] - 0.5) / 1.2).powi(2) + (p[1] / 0.6).powi(2)).sqrt();
    [
        1.0 / (d(-1.0) + 0.01).powi(2),
        if q < 1.0 { (1.0 - q).powi(2) } else { 0.0 },
        if p[0] > 0.1 && p[0] < 1.8 && p[1] > -0.8 && p[1] < 0.8 { 1.0 / (d(1.0) + 0.01).powi(2) } else { 0.0 },
    ]
}
#[test]
fn case01_and_03_spec_weights_and_payload_rules() {
    let h = fixture();
    let e = rectangle(&h, 400.0, 100.0, true);
    let s = skeleton(&h, json!([e]));
    bone(&h, &s, -1.0, 0.0);
    let b = bone(&h, &s, 0.0, 0.0);
    let c = bone(&h, &s, 1.0, 0.0);
    ok(&h, "anim.bone.influence.set", json!({"boneId":b,"type":"elliptical","lengthRadius":1.2,"widthRadius":0.6}));
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId":c,"type":"elliptical","regionPath":[{"x":0.1,"y":-0.8},{"x":1.8,"y":-0.8},{"x":1.8,"y":0.8},{"x":0.1,"y":0.8}]}),
    );
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"vectorQuality":"highest"}));
    let (n, vs) = decode(&payload(&h, &e));
    assert_eq!(n, 3);
    assert!(vs.len() >= 20);
    let mut positive = [0; 3];
    let mut zero = [0; 3];
    for (p, ws) in &vs {
        let raw = raw([p[0] / 100.0, p[1] / 100.0]);
        let sum: f64 = raw.iter().sum();
        for i in 0..3 {
            let w = raw[i] / sum;
            if w == 0.0 {
                zero[i] += 1;
                assert!(!ws.iter().any(|q| q.0 == i));
            } else {
                positive[i] += 1;
                near(ws.iter().find(|q| q.0 == i).unwrap().1, w, 1e-5);
            }
        }
    }
    assert!(positive.iter().all(|n| *n >= 20));
    assert!(zero[1] > 0 && zero[2] > 0);
    println!("{} vertices, positive {positive:?}, zero {zero:?}", vs.len());
}
#[test]
fn case02_unreached_vertex_stays_at_rest_in_export() {
    let h = fixture();
    let e = rectangle(&h, 100.0, 80.0, true);
    let s = skeleton(&h, json!([e]));
    let b = bone(&h, &s, 4.0, 4.0);
    ok(&h, "anim.bone.influence.set", json!({"boneId":b,"type":"elliptical","lengthRadius":0.1,"widthRadius":0.1}));
    let (_, vs) = decode(&payload(&h, &e));
    assert!(vs.iter().all(|v| v.1.is_empty()));
    let rest = render(&h).2;
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":b,"x":-4,"rotation":130}]}));
    assert_eq!(render(&h).2, rest);
}
#[test]
fn case04_and_05_adjacent_bone_counts_at_bound() {
    let start = Instant::now();
    let h = fixture();
    let e = create(&h, "drawing", "Dense line");
    let ps: Vec<_> = (0..600)
        .map(|i| {
            let t = f64::from(i) / 599.0;
            json!({"x":-250.0+500.0*t,"y":20.0*(t*23.0).sin()})
        })
        .collect();
    ok(
        &h,
        "draw.stroke.add",
        json!({"elementId":e,"frame":1,"kind":"pencil","points":ps,"fit":false,"thickness":6,"colourId":colour(&h)}),
    );
    let s = skeleton(&h, json!([e]));
    let mut bs = vec![bone(&h, &s, -3.0, 0.0)];
    let (_, vs) = decode(&payload(&h, &e));
    let n = vs.len();
    drop(vs);
    let under = 8_388_608 / n;
    assert!(under > 0 && under < 1000);
    while bs.len() < under / 4 {
        bs.push(bone(&h, &s, -3.0, 0.0));
    }
    let (_, vs) = decode(&payload(&h, &e));
    let poses: Vec<_> = bs.iter().map(|b| json!({"boneId":b,"y":1})).collect();
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":poses}));
    let deformed = render(&h);
    assert!(!deformed.3["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "render.skinTooLarge"));
    let far = vs.iter().max_by(|a, b| a.0[0].total_cmp(&b.0[0])).unwrap().0;
    let x = (240.0 + far[0] * 0.4).floor() as usize;
    let y = (135.0 - (far[1] + 100.0) * 0.4).floor() as usize;
    assert!((y.saturating_sub(2)..=y + 2).any(|yy| {
        (x.saturating_sub(2)..=x + 2)
            .any(|xx| deformed.2[(yy * deformed.0 + xx) * 4..(yy * deformed.0 + xx) * 4 + 3] != [255; 3])
    }));
    drop(vs);
    while bs.len() < under {
        bs.push(bone(&h, &s, -3.0, 0.0));
    }
    let (_, vs) = decode(&payload(&h, &e));
    let total: usize = vs.iter().map(|v| v.1.len()).sum();
    assert_eq!(total, n * under);
    assert!(total <= 8_388_608 && n * (under + 1) > 8_388_608);
    drop(vs);

    let extra = bone(&h, &s, -3.0, 0.0);
    ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":[{"boneId":extra,"y":1}]}));
    let en = entry(&h, &e);
    let stamp = en["skin"]["stamp"].as_str().unwrap();
    if en["skin"]["state"] == "pending" {
        let err = h.canvas_skin("cameraView", e.as_str().unwrap(), stamp, 0).unwrap_err();
        if err.code == "canvas.pending" {
            h.jobs().wait(err.details["jobId"].as_str().unwrap(), std::time::Duration::from_secs(110)).unwrap();
        }
    }
    assert_eq!(entry(&h, &e)["skin"]["state"], "tooLarge");
    for _ in 0..2 {
        let err = h.canvas_skin("cameraView", e.as_str().unwrap(), stamp, 0).unwrap_err();
        assert_eq!(err.code, "canvas.tooLarge");
        assert_eq!(err.details["limit"], 8_388_608);
    }
    let mut over = render(&h);
    for _ in 0..under {
        if over.3["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "render.skinTooLarge") {
            break;
        }
        bone(&h, &s, -3.0, 0.0);
        over = render(&h);
    }
    assert!(over.3["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "render.skinTooLarge"));
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"deformationEnabled":false}));
    assert_eq!(over.2, render(&h).2);
    // Locate the export's adjacent passing/failing bone counts independently of
    // the payload boundary: the two render paths have different point sets.
    ok(&h, "anim.skeleton.set", json!({"skeletonId":s,"deformationEnabled":true}));
    bs.push(extra);
    let resize = |bs: &mut Vec<serde_json::Value>, target: usize| {
        if bs.len() > target {
            let gone = bs.split_off(target);
            ok(&h, "anim.bone.delete", json!({"boneIds":gone}));
        }
        while bs.len() < target {
            bs.push(bone(&h, &s, -3.0, 0.0));
        }
        let poses: Vec<_> = bs.iter().map(|b| json!({"boneId":b,"y":1})).collect();
        ok(&h, "anim.bone.pose.set", json!({"frame":1,"bones":poses}));
    };
    let warned =
        |r: &serde_json::Value| r["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "render.skinTooLarge");
    let (mut low, mut high) = (under / 4, bs.len());
    while low + 1 < high {
        let mid = (low + high) / 2;
        resize(&mut bs, mid);
        if warned(&render(&h).3) {
            high = mid;
        } else {
            low = mid;
        }
    }
    resize(&mut bs, low);
    let last = render(&h);
    assert!(!warned(&last.3));
    assert!((y.saturating_sub(2)..=y + 2).any(|yy| {
        (x.saturating_sub(2)..=x + 2).any(|xx| last.2[(yy * last.0 + xx) * 4..(yy * last.0 + xx) * 4 + 3] != [255; 3])
    }));
    resize(&mut bs, high);
    assert!(warned(&render(&h).3));
    println!("export adjacent boundary: {low} bones deformed, {high} bones refused");
    // Ruling F-143: the peak memory read and its bound run on Windows only, where they were measured (a workstation
    // check); on other systems the case runs every other assertion.
    if cfg!(windows) {
        let memory = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", &format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id())])
            .output()
            .unwrap();
        let peak = String::from_utf8(memory.stdout).unwrap().trim().parse::<u64>().unwrap();
        assert!(peak < 2_000_000_000);
        println!("peak bytes {peak}");
    }
    println!("vertices {n}, under bones {under}, weights {total}, elapsed {:?}", start.elapsed());
    assert!(start.elapsed().as_secs_f64() < 120.0);
}

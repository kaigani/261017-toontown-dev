#![allow(clippy::unwrap_used, missing_docs, reason = "review")]
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};
fn ok(h: &ExecutorHandle, c: &str, p: Value) -> Value {
    let t = Instant::now();
    let e = h.invoke(Invocation::user(c, p));
    assert!(t.elapsed() < Duration::from_secs(60), "hang {c}");
    assert!(e.is_ok(), "{c}: {e:?}");
    e.result.unwrap()
}
fn pal(h: &ExecutorHandle, id: &Value) -> Value {
    ok(h, "colour.palette.get", json!({"paletteId":id}))
}
fn rgba(s: &str) -> [f64; 4] {
    std::array::from_fn(|i| f64::from(u8::from_str_radix(&s[1 + 2 * i..3 + 2 * i], 16).unwrap()))
}
fn fixture() -> (ExecutorHandle, Value, Value) {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: Duration::from_secs(60) }).unwrap();
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let mut ss = vec![];
    for r in [0, 85, 170, 255] {
        for g in [0, 85, 170, 255] {
            for b in [0, 85, 170, 255] {
                ss.push(json!({"value":{"rgba":format!("#{r:02X}{g:02X}{b:02X}{:02X}",(r+2*g+3*b)%256)}}));
            }
        }
    }
    for kind in ["linearGradient", "radialGradient"] {
        ss.push(json!({"kind":kind,"value":{"stops":[{"position":0,"rgba":"#173B5F83"},{"position":0.37,"rgba":"#FBD7B38F"},{"position":1,"rgba":"#00FF8000"}]}}));
    }
    let id =
        ok(&h, "colour.palette.create", json!({"name":"Oracle","styles":["A","B"],"swatches":ss}))["paletteId"].clone();
    let p = pal(&h, &id);
    (h, id, p)
}
fn each(v: &Value, mut f: impl FnMut(&str)) {
    if let Some(s) = v["rgba"].as_str() {
        f(s);
    } else {
        for s in v["stops"].as_array().unwrap() {
            f(s["rgba"].as_str().unwrap());
        }
    }
}
fn check(
    h: &ExecutorHandle,
    id: &Value,
    base: &Value,
    cmd: &str,
    mut args: Value,
    oracle: impl Fn([f64; 4]) -> [f64; 4],
    loose: bool,
) {
    args["paletteId"] = id.clone();
    args["dryRun"] = json!(true);
    let result = ok(h, cmd, args.clone());
    let sid = base["styles"][0]["id"].as_str().unwrap();
    for sw in base["swatches"].as_array().unwrap() {
        let before = &sw["values"][sid];
        let change = result["changed"].as_array().unwrap().iter().find(|c| c["colourId"] == sw["colourId"]);
        let after = change.map_or(before, |c| {
            assert_eq!(c["before"], *before);
            &c["after"]
        });
        let mut expected = vec![];
        each(before, |s| expected.push(oracle(rgba(s))));
        let mut actual = vec![];
        each(after, |s| actual.push(rgba(s)));
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.iter().zip(expected) {
            for i in 0..4 {
                let tolerance = if cmd == "colour.tintBlend.apply" { 1e-9 } else { 0.01 };
                let neighbours = loose || ((e[i].fract() - 0.5).abs() < tolerance);
                assert!(
                    a[i] == e[i].round() || (neighbours && (a[i] == e[i].floor() || a[i] == e[i].ceil())),
                    "{cmd} {args} colour {} channel {i}: real {} actual {}",
                    sw["name"],
                    e[i],
                    a[i]
                );
            }
        }
    }
}
fn hsv(c: [f64; 4], dh: f64, ds: f64, db: f64, da: f64, k: f64) -> [f64; 4] {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    let hue = if d == 0.0 {
        0.0
    } else if max == c[0] {
        60.0 * ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if max == c[1] {
        60.0 * ((c[2] - c[0]) / d + 2.0)
    } else {
        60.0 * ((c[0] - c[1]) / d + 4.0)
    };
    let h = (hue + k * dh).rem_euclid(360.0) / 60.0;
    let s = (if max == 0.0 { 0.0 } else { 100.0 * d / max } + k * ds).clamp(0.0, 100.0) / 100.0;
    let v = (max / 255.0 * 100.0 + k * db).clamp(0.0, 100.0) / 100.0;
    let chroma = v * s;
    let x = chroma * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let m = v - chroma;
    let rgb = if h < 1.0 {
        [chroma, x, 0.0]
    } else if h < 2.0 {
        [x, chroma, 0.0]
    } else if h < 3.0 {
        [0.0, chroma, x]
    } else if h < 4.0 {
        [0.0, x, chroma]
    } else if h < 5.0 {
        [x, 0.0, chroma]
    } else {
        [chroma, 0.0, x]
    };
    [(rgb[0] + m) * 255.0, (rgb[1] + m) * 255.0, (rgb[2] + m) * 255.0, (c[3] + k * da).clamp(0.0, 255.0)]
}
#[test]
fn case14_rgb_cube_and_gradient_stops() {
    let (h, id, p) = fixture();
    for d in [-255, -128, -1, 0, 1, 128, 255] {
        for blend in [0, 50, 100] {
            let k = f64::from(blend) / 100.0;
            check(
                &h,
                &id,
                &p,
                "colour.tintOffset.apply",
                json!({"mode":"rgb","red":d,"green":-d,"blue":d,"alpha":-d,"blending":blend,"hue":180,"saturation":100,"brightness":100}),
                |c| {
                    [
                        (c[0] + k * f64::from(d)).clamp(0.0, 255.0),
                        (c[1] - k * f64::from(d)).clamp(0.0, 255.0),
                        (c[2] + k * f64::from(d)).clamp(0.0, 255.0),
                        (c[3] - k * f64::from(d)).clamp(0.0, 255.0),
                    ]
                },
                true,
            );
        }
    }
    let main = pal(&h, &json!("palette:\"Main\""));
    ok(&h, "colour.tintOffset.apply", json!({"paletteId":main["id"],"red":255,"alpha":-255}));
    assert_eq!(pal(&h, &main["id"])["swatches"][3]["values"], main["swatches"][3]["values"]);
}
#[test]
fn case15_hsb_independent_real_oracle() {
    let (h, id, p) = fixture();
    for dh in [-360, -180, -30, 0, 30, 180, 360] {
        for ds in [-100, -50, 0, 50, 100] {
            for db in [-100, -50, 0, 50, 100] {
                for blend in [0, 50, 100] {
                    let k = f64::from(blend) / 100.0;
                    check(
                        &h,
                        &id,
                        &p,
                        "colour.tintOffset.apply",
                        json!({"mode":"hsb","hue":dh,"saturation":ds,"brightness":db,"red":255,"green":-255,"blue":128,"blending":blend}),
                        |c| hsv(c, f64::from(dh), f64::from(ds), f64::from(db), 0.0, k),
                        false,
                    );
                }
            }
        }
    }
    for dh in [-360, 0, 360] {
        let r = ok(&h, "colour.tintOffset.apply", json!({"paletteId":id,"mode":"hsb","hue":dh}));
        for c in r["changed"].as_array().unwrap() {
            assert_eq!(c["before"], c["after"]);
        }
        assert_eq!(clean(pal(&h, &id))["swatches"], clean(p.clone())["swatches"]);
    }
}
#[test]
fn case16_blend_rgba_oracle() {
    let (h, id, p) = fixture();
    for colour in ["#00000000", "#FFFFFFFF", "#1F73C9A5"] {
        let target = rgba(colour);
        for blend in [0, 1, 25, 50, 99, 100] {
            let t = f64::from(blend) / 100.0;
            check(
                &h,
                &id,
                &p,
                "colour.tintBlend.apply",
                json!({"colour":colour,"blending":blend}),
                |c| std::array::from_fn(|i| c[i] + (target[i] - c[i]) * t),
                false,
            );
        }
    }
}
fn clean(mut v: Value) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.remove("rev");
                for v in m.values_mut() {
                    strip(v);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v);
    v
}
#[test]
fn case17_dry_run_commit_undo_exact() {
    let (h, id, p) = fixture();
    for (cmd, params, label) in [
        (
            "colour.tintOffset.apply",
            json!({"paletteId":id,"red":255,"green":-255,"blue":128,"alpha":-255}),
            "Offset Style",
        ),
        ("colour.tintBlend.apply", json!({"paletteId":id,"colour":"#C37B3500","blending":99}), "Blend Style"),
    ] {
        let hist = ok(&h, "edit.history.get", json!({}));
        let rx = h.subscribe();
        let mut dry = params.clone();
        dry["dryRun"] = json!(true);
        let r = ok(&h, cmd, dry);
        assert_eq!(clean(pal(&h, &id)), clean(p.clone()));
        assert_eq!(ok(&h, "edit.history.get", json!({})), hist);
        assert!(!rx.try_iter().any(|e| e.name.starts_with("colour.")));
        let commit = ok(&h, cmd, params);
        assert_eq!(r["changed"], commit["changed"]);
        let hs = ok(&h, "edit.history.get", json!({}));
        assert_eq!(hs["position"], hist["position"].as_u64().unwrap() + 1);
        assert_eq!(hs["entries"].as_array().unwrap().last().unwrap()["label"], label);
        ok(&h, "edit.undo", json!({}));
        assert_eq!(clean(pal(&h, &id))["swatches"], clean(p.clone())["swatches"]);
    }
}
#[test]
fn case18_target_style_only() {
    let (h, id, p) = fixture();
    let a = p["styles"][0]["id"].as_str().unwrap();
    let b = p["styles"][1]["id"].as_str().unwrap();
    ok(&h, "colour.tintBlend.apply", json!({"paletteId":id,"colour":"#01030507","blending":100}));
    let after = pal(&h, &id);
    for (sw, old) in after["swatches"].as_array().unwrap().iter().zip(p["swatches"].as_array().unwrap()) {
        assert_eq!(sw["values"][b], old["values"][b]);
        each(&sw["values"][a], |s| assert_eq!(s, "#01030507"));
    }
    ok(&h, "colour.tintBlend.apply", json!({"paletteId":id,"styleId":b,"colour":"#F1D3B597","blending":100}));
    for (sw, old) in pal(&h, &id)["swatches"].as_array().unwrap().iter().zip(after["swatches"].as_array().unwrap()) {
        assert_eq!(sw["values"][a], old["values"][a]);
        each(&sw["values"][b], |s| assert_eq!(s, "#F1D3B597"));
    }
}

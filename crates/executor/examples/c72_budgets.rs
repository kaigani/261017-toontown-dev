//! M7 C7.2a, design note 3 section 11: what each effect adds to one frame, at 1920 x 1080 and 3840 x 2160, printed as one
//! JSON receipt; run pinned both ways (`scripts/pinned-receipt.ps1`, F-39), the worse compared.
//!
//! The scene: a square that covers the frame, a half-clear one over half of it and 24 brush strokes, so every scope is as
//! large as the frame. Each case is the whole `render.frame.run` (the list, the geometry, the pixels and the PNG file);
//! `plain` is the same frame without an effect, and `addsMs` the median above it. The two blurs have the largest radius.
//!
//! Run: `cargo run --release -p tt-executor --example c72_budgets > c72-budgets.json`.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs,
    reason = "measurement tool"
)]

use std::time::Instant;

use serde_json::{Value, json};
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

const SAMPLES: usize = 15;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

/// A drawing element with a drawing over the whole scene, which `draw` fills.
fn element(h: &ExecutorHandle, name: &str, draw: impl FnOnce(&ExecutorHandle, &str)) -> String {
    let made = ok(h, "element.create", json!({ "type": "drawing", "name": name }));
    let id = made["elementIds"][0].as_str().unwrap().to_owned();
    ok(h, "element.drawing.create", json!({ "elementId": id, "name": "1", "exposeFrom": 1, "exposeTo": 24 }));
    draw(h, &id);
    id
}

fn rectangle(h: &ExecutorHandle, id: &str, (x0, y0, x1, y1): (f64, f64, f64, f64), colour: &str) {
    let corners = json!({ "elementId": id, "frame": 1, "from": { "x": x0, "y": y0 }, "to": { "x": x1, "y": y1 },
                          "layer": "new" });
    let z = ok(h, "draw.rectangle.add", corners)["zoneIds"].clone();
    ok(h, "colour.paint.apply", json!({ "objectIds": z, "colourId": colour }));
}

/// The scene; answers its three elements and an opaque colour.
fn scene(h: &ExecutorHandle) -> (Vec<String>, String) {
    ok(h, "project.create", json!({ "name": "Budgets", "onUnsaved": "discard" }));
    let swatches = json!([{ "value": { "rgba": "#C04020FF" } }, { "value": { "rgba": "#2040E080" } },
                          { "value": { "rgba": "#102010FF" } }]);
    let p = ok(h, "colour.palette.create", json!({ "styles": ["S"], "swatches": swatches }));
    let c: Vec<String> = p["colourIds"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect();
    let elements = vec![
        element(h, "Back", |h, id| rectangle(h, id, (-900.0, -600.0, 900.0, 600.0), &c[0])),
        element(h, "Glass", |h, id| rectangle(h, id, (-900.0, -600.0, 0.0, 600.0), &c[1])),
        element(h, "Lines", |h, id| {
            for i in 0..24 {
                let x = f64::from(i) * 48.0 - 552.0;
                let points = json!([{ "x": x, "y": -320, "pressure": 1 }, { "x": x + 60.0, "y": 0, "pressure": 0.4 },
                                    { "x": x - 20.0, "y": 320, "pressure": 1 }]);
                ok(
                    h,
                    "draw.stroke.add",
                    json!({ "elementId": id, "frame": 1, "kind": "brush", "colourId": c[2], "points": points,
                            "pen": { "tipShape": "round", "minSize": 4, "maxSize": 26, "tipAngle": 0 } }),
                );
            }
        }),
    ];
    (elements, c[0].clone())
}

/// An effect over `of`; answers its id.
fn over(h: &ExecutorHandle, ty: &str, of: &[String], params: Value) -> String {
    let p = json!({ "type": ty, "childIds": of, "startFrame": 1, "duration": 24, "params": params });
    ok(h, "fx.create", p)["effectIds"][0].as_str().unwrap().to_owned()
}

fn clip(h: &ExecutorHandle, of: &[String], colour: &str) -> String {
    let id = over(h, "clipping", of, json!({}));
    let mask = element(h, "Mask", |h, id| rectangle(h, id, (-640.0, -380.0, 560.0, 380.0), colour));
    ok(h, "fx.paramElement.add", json!({ "effectId": id, "slot": "mask", "elementIds": [mask] }));
    id
}

type Build = fn(&ExecutorHandle, &[String], &str);

const CASES: [(&str, Build); 8] = [
    ("plain", |_, _, _| ()),
    ("clip", |h, e, c| drop(clip(h, e, c))),
    ("colour, no flatten", |h, e, _| {
        over(h, "colourTransform", e, json!({ "multAlpha": 0.5, "addRed": 40, "flatten": false }));
    }),
    ("flatten", |h, e, _| {
        over(h, "colourTransform", e, json!({ "multAlpha": 0.5, "addRed": 40, "flatten": true }));
    }),
    ("drop shadow", |h, e, _| {
        over(h, "dropShadow", e, json!({ "colour": "#102030FF", "opacity": 60 }));
    }),
    ("blur, all directions, radius 100", |h, e, _| {
        over(h, "blur", e, json!({ "radius": 100 }));
    }),
    ("blur along 30 degrees, radius 100", |h, e, _| {
        over(h, "blur", e, json!({ "radius": 100, "radial": false, "angle": 30 }));
    }),
    ("every effect nested", |h, e, c| {
        let a = clip(h, e, c);
        let a = over(h, "blur", &[a], json!({ "radius": 12 }));
        let a = over(h, "dropShadow", &[a], json!({ "colour": "#204020FF", "opacity": 70 }));
        let a = over(h, "colourTransform", &[a], json!({ "multAlpha": 0.8, "addBlue": 60, "flatten": true }));
        over(h, "shake", &[a], json!({ "axis": "xy", "amplitude": 1.2, "waveTime": 8 }));
    }),
];

fn main() {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    let mut rows = Vec::new();
    // A file, for an inline answer stops at 2,048 pixels.
    let path = std::env::temp_dir().join(format!("tt-c72-budgets-{}.png", std::process::id()));
    let file = path.to_string_lossy().into_owned();
    for (width, height) in [(1_920, 1_080), (3_840, 2_160)] {
        let mut plain = 0.0;
        for (name, build) in CASES {
            let (elements, colour) = scene(&h);
            build(&h, &elements, &colour);
            let frame = json!({ "frame": 4, "width": width, "height": height, "background": "#FFFFFFFF",
                                "output": "file", "path": file, "onConflict": "overwrite" });
            let mut ms: Vec<f64> = (0..=SAMPLES)
                .map(|_| {
                    let t = Instant::now();
                    ok(&h, "render.frame.run", frame.clone());
                    t.elapsed().as_secs_f64() * 1e3
                })
                .skip(1)
                .collect();
            ms.sort_by(f64::total_cmp);
            let p50 = ms[SAMPLES / 2];
            if name == "plain" {
                plain = p50;
            }
            eprintln!("{width} x {height} {name}: {p50:.0} ms");
            rows.push(json!({ "case": name, "size": [width, height], "samples": SAMPLES, "p50Ms": p50,
                              "p95Ms": ms[(SAMPLES * 95).div_ceil(100) - 1], "addsMs": p50 - plain }));
        }
    }
    std::fs::remove_file(&path).unwrap();
    let cores = std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned());
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({ "kind": "toontown.c72.budgets", "cores": cores, "rows": rows })).unwrap()
    );
}

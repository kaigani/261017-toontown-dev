//! M7 ruling G-31 (question Q15): how long each command that draws pixels takes at its worst input, and how long
//! another caller waits for a query meanwhile. One JSON receipt; run pinned both ways (`scripts/pinned-receipt.ps1`,
//! F-39), the worse compared.
//!
//! `inPlaceMs` is the command as a step of a batch, which draws on the document thread: what a caller waited for before
//! the split. `callMs` is the command through the handle. `othersWaitMs` is the longest of the queries another caller
//! makes while it runs (bound 100 ms).
//!
//! Run: `cargo run --release -p tt-executor --example c72_pictures > c72-pictures.json`.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs,
    reason = "measurement tool"
)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use serde_json::{Value, json};
use tt_executor::{BatchRequest, ExecutorConfig, ExecutorHandle, Invocation, Origin};

const SAMPLES: usize = 3;
/// Drawings of the element whose thumbnails are listed.
const DRAWINGS: usize = 200;
/// Strokes of each, and of the one that is drawn large.
const STROKES: usize = 12;
const MANY_STROKES: usize = 1_200;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    let shown: String = params.to_string().chars().take(300).collect();
    assert!(env.error.is_none(), "{command} {shown}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn ms(t: Instant) -> f64 {
    (t.elapsed().as_secs_f64() * 1e4).round() / 10.0
}

/// A pseudo-random sequence, the same at each run.
fn noise(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 40) as f64 / f64::from(1u32 << 24)
}

fn strokes(h: &ExecutorHandle, id: &str, frame: usize, n: usize, colour: &str, seed: &mut u64) {
    for _ in 0..n {
        let mut at = || (noise(seed) * 1100.0 - 550.0, noise(seed) * 800.0 - 400.0);
        let (a, b, c) = (at(), at(), at());
        let points = json!([{ "x": a.0, "y": a.1, "pressure": 1 }, { "x": b.0, "y": b.1, "pressure": 0.4 },
                            { "x": c.0, "y": c.1, "pressure": 1 }]);
        ok(
            h,
            "draw.stroke.add",
            json!({ "elementId": id, "frame": frame, "kind": "brush", "colourId": colour, "points": points,
                    "pen": { "tipShape": "round", "minSize": 2, "maxSize": 12, "tipAngle": 0 } }),
        );
    }
}

fn element(h: &ExecutorHandle, name: &str) -> String {
    let made = ok(h, "element.create", json!({ "type": "drawing", "name": name }));
    made["elementIds"][0].as_str().unwrap().to_owned()
}

fn drawing(h: &ExecutorHandle, element: &str, name: &str, from: usize, to: usize) -> String {
    let p = json!({ "elementId": element, "name": name, "exposeFrom": from, "exposeTo": to });
    let made = ok(h, "element.drawing.create", p);
    made["drawingId"].as_str().or_else(|| made["drawingIds"][0].as_str()).unwrap().to_owned()
}

/// A picture of noise: the encoder's and the tracer's worst.
fn noise_png(side: u32, path: &std::path::Path) -> String {
    let mut seed = 7;
    let pixels: Vec<u8> = (0..side * side)
        .flat_map(|_| {
            let v = (noise(&mut seed) * 255.0) as u8;
            [v, v.wrapping_mul(3), v.wrapping_add(90), 255]
        })
        .collect();
    std::fs::write(path, tt_render::encode_png(&pixels, side, side).unwrap()).unwrap();
    path.to_string_lossy().into_owned()
}

fn measure(h: &ExecutorHandle, name: &str, command: &str, params: &Value) -> Value {
    measure_fresh(h, name, command, params, &|| ())
}

/// The command in place, through the handle, and the longest wait of another caller's query meanwhile; `fresh` runs
/// before each (a case whose pictures are cached).
fn measure_fresh(h: &ExecutorHandle, name: &str, command: &str, params: &Value, fresh: &dyn Fn()) -> Value {
    let (mut in_place, mut call, mut waits) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..SAMPLES {
        fresh();
        let t = Instant::now();
        let req: BatchRequest =
            serde_json::from_value(json!({ "label": "One", "steps": [{ "id": command, "params": params }] })).unwrap();
        let env = h.batch(req, Origin::User);
        in_place.push(ms(t));
        assert!(env.error.is_none(), "{name}: {:?}", env.error);
        fresh();
        let done = AtomicBool::new(false);
        std::thread::scope(|s| {
            let others = s.spawn(|| {
                let mut worst = 0.0_f64;
                while !done.load(Ordering::Acquire) {
                    let t = Instant::now();
                    ok(h, "doc.state.get", json!({}));
                    worst = worst.max(ms(t));
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                worst
            });
            let t = Instant::now();
            ok(h, command, params.clone());
            call.push(ms(t));
            done.store(true, Ordering::Release);
            waits.push(others.join().unwrap());
        });
    }
    let worst = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
    eprintln!(
        "{name}: in place {:.1}, call {:.1}, others wait {:.1} ms",
        worst(&in_place),
        worst(&call),
        worst(&waits)
    );
    json!({ "case": name, "command": command, "samples": SAMPLES, "inPlaceMs": worst(&in_place),
            "callMs": worst(&call), "othersWaitMs": worst(&waits) })
}

fn main() {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    let dir = std::env::temp_dir().join(format!("tt-c72-pictures-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("picture.png").to_string_lossy().into_owned();
    ok(&h, "project.create", json!({ "name": "Pictures", "onUnsaved": "discard" }));
    let swatches: Vec<Value> = (0..1_024)
        .map(|i| json!({ "value": { "rgba": format!("#{:02X}{:02X}20FF", i % 256, (i * 7) % 256) } }))
        .collect();
    let p = ok(&h, "colour.palette.create", json!({ "styles": ["S"], "swatches": swatches }));
    let palette = p["paletteId"].as_str().unwrap().to_owned();
    let colour = p["colourIds"][0].as_str().unwrap().to_owned();
    let mut seed = 1;
    let big = noise_png(4_096, &dir.join("big.png"));
    let small = noise_png(256, &dir.join("small.png"));
    let texture =
        json!({ "paletteId": palette, "name": "Noise", "kind": "texture", "value": { "image": big, "tile": true } });
    let texture = ok(&h, "colour.swatch.create", texture)["colourId"].as_str().unwrap().to_owned();

    let sheet = element(&h, "Many");
    for i in 1..=DRAWINGS {
        drawing(&h, &sheet, &i.to_string(), i, i);
        strokes(&h, &sheet, i, STROKES, &colour, &mut seed);
    }
    let heavy = element(&h, "Heavy");
    let heavy_drawing = drawing(&h, &heavy, "1", 1, DRAWINGS);
    strokes(&h, &heavy, 1, MANY_STROKES, &colour, &mut seed);
    let refs: Vec<String> = ok(&h, "element.drawing.list", json!({ "elementId": sheet }))["drawings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap().to_owned())
        .collect();
    let over = |ty: &str, of: &[&String], params: Value| -> String {
        let p = json!({ "type": ty, "childIds": of, "startFrame": 1, "duration": DRAWINGS, "params": params });
        ok(&h, "fx.create", p)["effectIds"][0].as_str().unwrap().to_owned()
    };

    let frame = json!({ "frame": 1, "width": 3_840, "height": 2_160, "output": "file", "path": file,
                        "onConflict": "overwrite" });
    let mut frame8 = frame.clone();
    (frame8["width"], frame8["height"]) = (json!(8_192), json!(8_192));
    let cells: Vec<usize> = (1..=24).collect();
    let mut rows = vec![
        measure(&h, "a frame of 3840 x 2160", "render.frame.run", &frame),
        measure(&h, "a frame of 8192 x 8192", "render.frame.run", &frame8),
        measure(
            &h,
            "24 frames of 240 pixels, 1,212 strokes each",
            "inspect.contactSheet.render",
            &json!({ "frames": cells, "columns": 6, "cellWidth": 240 }),
        ),
        measure(
            &h,
            "a drawing of 1,200 strokes at 8192 x 8192",
            "draw.drawing.render",
            &json!({ "drawingId": heavy_drawing, "width": 8_192, "height": 8_192, "path": file }),
        ),
        measure(
            &h,
            "a picture of noise, 256 x 256",
            "draw.vectorize.preview",
            &json!({ "file": small, "width": 2_048 }),
        ),
        measure(
            &h,
            "200 thumbnails of 512 pixels",
            "element.drawing.list",
            &json!({ "elementId": sheet, "thumbnails": 512 }),
        ),
        measure(
            &h,
            "200 thumbnails of 64 pixels",
            "xsheet.exposures.get",
            &json!({ "from": 1, "to": DRAWINGS, "include": ["thumbnails"] }),
        ),
        measure(
            &h,
            "200 derived thumbnails",
            "doc.object.get",
            &json!({ "refs": refs, "include": ["derived"], "fields": ["thumbnail"] }),
        ),
        measure(
            &h,
            "1,024 swatches of 256 pixels",
            "colour.palette.get",
            &json!({ "paletteId": palette, "thumbnails": true, "thumbnailSize": 250 }),
        ),
        measure(
            &h,
            "a texture of 4096 x 4096 at 512 pixels",
            "colour.swatch.get",
            &json!({ "colourId": texture, "thumbnail": true, "thumbnailSize": 512 }),
        ),
        measure(
            &h,
            "a built-in preset's picture",
            "fx.preset.get",
            &json!({ "presetId": "builtin.shake.medium", "includeThumbnail": true }),
        ),
        measure(
            &h,
            "a point of 1,200 strokes, no clip",
            "inspect.hitTest",
            &json!({ "space": "camera", "point": { "x": 0, "y": 0 }, "frame": 1 }),
        ),
    ];
    // Effects over the heavy element: a clip whose mask is the heavy drawing, blurred; a motion blur over all.
    let masked = element(&h, "Masked");
    drawing(&h, &masked, "1", 1, DRAWINGS);
    strokes(&h, &masked, 1, 200, &colour, &mut seed);
    let blurred = over("blur", &[&heavy], json!({ "radius": 100 }));
    let clip = over("clipping", &[&masked], json!({}));
    ok(&h, "fx.paramElement.add", json!({ "effectId": clip, "slot": "mask", "elementIds": [blurred] }));
    rows.push(measure(
        &h,
        "a point under a clip, its mask 1,200 blurred strokes",
        "inspect.hitTest",
        &json!({ "space": "camera", "point": { "x": 0, "y": 0 }, "frame": 1 }),
    ));
    over("blur", &[&sheet, &clip], json!({ "radius": 100, "radial": false, "angle": 30 }));
    rows.push(measure(&h, "a frame of 3840 x 2160 with a motion blur", "render.frame.run", &frame));
    std::fs::remove_dir_all(&dir).unwrap();
    let cores = std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned());
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({ "kind": "toontown.c72.pictures", "cores": cores, "rows": rows }))
            .unwrap()
    );
}

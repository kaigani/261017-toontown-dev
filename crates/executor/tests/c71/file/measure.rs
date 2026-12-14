//! The palette file's durations (F-134: work that can pass 100 ms is a job). A measurement, not a check: ignored, and
//! run by hand on a release build with `TT_MEASURE=1`. It prints the medians of five runs each of export and import:
//! the 10,000-swatch palette of G-6, the 65,536-swatch bound, and one 4,096-square texture.

use std::time::Instant;

use serde_json::{Value, json};

use super::support::*;
use crate::common::*;

fn big(n: usize) -> Value {
    let sw: Vec<Value> = (0..n)
        .map(|i| json!({ "name": format!("C{i}"), "kind": "solid", "values": {
            "sty_01K7XXXXXXXXXXXXXXXXXXXXX1": { "rgba": "#336699FF" }, "sty_01K7XXXXXXXXXXXXXXXXXXXXX2": { "rgba": "#996633FF" } } }))
        .collect();
    json!({ "format": "animpal", "formatVersion": 1, "palettes": [{ "name": "Big", "styles": [
        { "id": "sty_01K7XXXXXXXXXXXXXXXXXXXXX1", "name": "Day" }, { "id": "sty_01K7XXXXXXXXXXXXXXXXXXXXX2", "name": "Night" }],
        "swatches": sw }] })
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[test]
#[ignore = "a measurement: TT_MEASURE=1 on a release build"]
fn palette_file_durations() {
    if std::env::var("TT_MEASURE").is_err() {
        return;
    }
    let d = dir();
    let mut cases: Vec<(String, std::path::PathBuf)> = Vec::new();
    for n in [10_000usize, 65_536] {
        let p = d.join(format!("big-{n}.animpal"));
        archive(&p, &big(n), &[]);
        cases.push((format!("{n} swatches"), p));
    }
    let tex = d.join("tex.animpal");
    let mut m = main_manifest();
    let values: serde_json::Map<String, Value> = m["palettes"][0]["styles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|st| (st["id"].as_str().unwrap().to_owned(), json!({ "image": "textures/big.png" })))
        .collect();
    m["palettes"][0]["swatches"] = json!([{ "name": "Big", "kind": "texture", "values": values }]);
    m["palettes"][0].as_object_mut().unwrap().remove("id");
    let noise: Vec<u8> =
        (0..4096u32 * 4096).flat_map(|i| [(i % 251) as u8, (i % 241) as u8, (i % 239) as u8, 255]).collect();
    archive(&tex, &m, &[("textures/big.png", &tt_render::encode_png(&noise, 4096, 4096).unwrap())]);
    cases.push(("one 4,096-square texture".into(), tex));
    // Ruling G-11: where the import's time goes. The parse and the value checks need no document; the rest (ids, names,
    // the staged patch and the commit) does.
    for n in [10_000usize] {
        let text = serde_json::to_vec(&big(n)).unwrap();
        let (mut parse, mut check) = (Vec::new(), Vec::new());
        for _ in 0..5 {
            let t = Instant::now();
            let v: Value = serde_json::from_slice(&text).unwrap();
            parse.push(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            for (i, p) in v["palettes"].as_array().unwrap().iter().enumerate() {
                tt_colour::value::palette(p, &format!("/palettes/{i}")).unwrap();
            }
            check.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!(
            "measure: {n} swatches: parse median {:.1} ms, value checks median {:.1} ms",
            median(parse),
            median(check)
        );
    }
    for (name, file) in &cases {
        let (mut imports, mut exports) = (Vec::new(), Vec::new());
        for _ in 0..5 {
            let h = fixture();
            let t = Instant::now();
            let r = ok(&h, "colour.palette.import", json!({ "path": s(file) }));
            imports.push(t.elapsed().as_secs_f64() * 1e3);
            let out = d.join("out.animpal");
            let t = Instant::now();
            ok(
                &h,
                "colour.palette.export",
                json!({ "paletteIds": [r["paletteIds"][0]], "path": s(&out), "overwrite": true }),
            );
            exports.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!("measure: {name}: import median {:.1} ms, export median {:.1} ms", median(imports), median(exports));
    }
    let _ = std::fs::remove_dir_all(&d);
}

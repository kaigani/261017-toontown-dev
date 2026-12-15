//! M7 C7.1a, plan §6: the colour kernel's budgets on the workstation (30 samples each), printed as one JSON receipt;
//! run pinned both ways (`scripts/pinned-receipt.ps1`, F-39), the worse compared.
//!
//! - **Tint offset and tint blend** on a palette of 1,000 solid swatches in one style (bound p95 <= 100 ms, else a job,
//!   F-134): the commit, each sample undone before the next, and the dialog's preview (`dryRun`);
//! - **`colour.usage.list`** over a scene of the plan's size (bound p95 <= 100 ms, else a job): 1,000 drawing elements,
//!   each with one drawing of 10 rectangles painted from 20 colours (10,000 painted zones and their 10,000 lines), the
//!   whole scene and one colour's uses, each after the first call (reported on its own: it counts every drawing, later
//!   calls only those changed since); and the sample fixture beside it.
//!
//! - **`colour.swatch.set`** (one swatch's commit and its dry run) in palettes of 3, 1,000 and 10,000 swatches (M7 C7.1b,
//!   ruling G-6; `swatchSet` as the argument runs this part alone);
//! - **undo and redo** of one swatch edit, a swatch move and a tint offset in a 10,000-swatch palette (ruling G-20 item
//!   1, bound p95 <= 100 ms; `replay`);
//! - **a swatch's delete** with 0, 1,000 and 10,000 drawings, whose recovery walk reads every drawing (ruling G-20 item
//!   3 (b); `removalWalk`);
//! - **a palette's order reversed** (`colour.palette.set`, replace) with 1,000 and 10,000 swatches: a reorder that one
//!   move does not explain, which keeps the model's quadratic walk (ruling G-22 item 7; a known limit, few samples;
//!   `reversal`).
//!
//! The palette file's import and export are measured by `c71_palette_file::c71a_file::measure` (SI-256).
//!
//! Run: `cargo run --release -p tt-executor --example c71_budgets > c71-budgets.json`.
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

const SAMPLES: usize = 30;
const SWATCHES: usize = 1_000;
const ELEMENTS: usize = 1_000;
const RECTS: usize = 10;
const COLOURS: usize = 20;
/// The palettes of the replay measure: the default palette's size, the sizes about which one commit passes 100 ms on the
/// efficiency cores (ruling G-21 item 3), and ruling G-6's.
const REPLAY_SIZES: [usize; 6] = [120, 1_000, 2_000, 3_000, 4_000, 10_000];
/// Drawings an element holds in the removal walk's fixture.
const WALK_PER_ELEMENT: usize = 100;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn summary(mut ms: Vec<f64>, bound: f64) -> Value {
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms[((ms.len() as f64 - 1.0) * q).round() as usize];
    let p95 = at(0.95);
    json!({ "samples": ms.len(), "p50Ms": at(0.5), "p95Ms": p95, "maxMs": ms[ms.len() - 1], "boundP95Ms": bound,
            "withinBound": p95 <= bound })
}

fn time(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

fn session() -> ExecutorHandle {
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    ok(&h, "project.create", json!({"name": "Budgets"}));
    h
}

/// A palette of `n` solid swatches in one style, distinct colours; answers its id and its colour ids.
fn palette(h: &ExecutorHandle, n: usize) -> (String, Vec<String>) {
    let swatches: Vec<Value> = (0..n)
        .map(|i| {
            let rgba = format!("#{:02X}{:02X}{:02X}FF", (i * 37) % 256, (i * 91) % 256, (i * 53) % 256);
            json!({ "value": { "rgba": rgba } })
        })
        .collect();
    let r = ok(h, "colour.palette.create", json!({ "styles": ["S"], "swatches": swatches }));
    let ids = r["colourIds"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect();
    (r["paletteId"].as_str().unwrap().to_owned(), ids)
}

fn tint(h: &ExecutorHandle, pid: &str) -> Value {
    let offset = json!({ "paletteId": pid, "mode": "hsb", "hue": 40, "saturation": -20, "brightness": 10,
                         "blending": 75 });
    let blend = json!({ "paletteId": pid, "colour": "#3366CCFF", "blending": 40 });
    let mut out = serde_json::Map::new();
    for (name, command, params) in
        [("tintOffset", "colour.tintOffset.apply", offset), ("tintBlend", "colour.tintBlend.apply", blend)]
    {
        let (mut commit, mut preview) = (Vec::new(), Vec::new());
        for _ in 0..SAMPLES {
            let mut dry = params.clone();
            dry["dryRun"] = json!(true);
            preview.push(time(|| {
                ok(h, command, dry);
            }));
            commit.push(time(|| {
                ok(h, command, params.clone());
            }));
            ok(h, "edit.undo", json!({}));
        }
        out.insert(name.to_owned(), json!({ "commit": summary(commit, 100.0), "preview": summary(preview, 100.0) }));
    }
    Value::Object(out)
}

/// One swatch's commit (`colour.swatch.set`) in palettes of 3, 1,000 and 10,000 swatches (ruling G-6: the Colour panel's
/// commit with 10,000 swatches; work over 100 ms is a job), each sample a new value, and its dry run.
fn swatch_set() -> Value {
    let mut out = serde_json::Map::new();
    for n in [3, 1_000, 10_000] {
        let h = session();
        let (_, ids) = palette(&h, n);
        let target = ids[n / 2].clone();
        let (mut commit, mut preview) = (Vec::new(), Vec::new());
        for i in 0..SAMPLES {
            let params = json!({ "colourId": target, "rgba": format!("#{:02X}4080FF", (i * 7) % 256) });
            let mut dry = Invocation::user("colour.swatch.set", params.clone());
            dry.options.dry_run = true;
            preview.push(time(|| {
                assert!(h.invoke(dry).error.is_none());
            }));
            commit.push(time(|| {
                ok(&h, "colour.swatch.set", params);
            }));
        }
        out.insert(n.to_string(), json!({ "commit": summary(commit, 100.0), "preview": summary(preview, 100.0) }));
    }
    Value::Object(out)
}

/// Rulings G-20 item 1 and G-21 item 3: the commit, the undo and the redo of one swatch edit, of a swatch move and of a
/// tint offset in palettes of `REPLAY_SIZES` swatches (bound p95 <= 100 ms, as the tint commit). The move takes the
/// middle swatch to the front. A palette's colour events on undo and redo are derived from the two palettes
/// (`colour_model::replay_events`), linear in the swatches.
fn replay() -> Value {
    let mut out = serde_json::Map::new();
    for n in REPLAY_SIZES {
        let h = session();
        let (pid, ids) = palette(&h, n);
        let target = ids[n / 2].clone();
        let steps: [(&str, &str, Value); 3] = [
            ("swatchEdit", "colour.swatch.set", json!({ "colourId": target, "rgba": "#123456FF" })),
            ("swatchMove", "colour.swatch.move", json!({ "colourId": target, "index": 0 })),
            (
                "tintOffset",
                "colour.tintOffset.apply",
                json!({ "paletteId": pid, "mode": "hsb", "hue": 40, "saturation": -20, "brightness": 10,
                        "blending": 75 }),
            ),
        ];
        let mut sized = serde_json::Map::new();
        for (name, command, params) in steps {
            let (mut commit, mut undo, mut redo) = (Vec::new(), Vec::new(), Vec::new());
            for _ in 0..SAMPLES {
                commit.push(time(|| {
                    ok(&h, command, params.clone());
                }));
                undo.push(time(|| {
                    ok(&h, "edit.undo", json!({}));
                }));
                redo.push(time(|| {
                    ok(&h, "edit.redo", json!({}));
                }));
                ok(&h, "edit.undo", json!({}));
            }
            sized.insert(
                name.to_owned(),
                json!({ "commit": summary(commit, 100.0), "undo": summary(undo, 100.0), "redo": summary(redo, 100.0) }),
            );
        }
        out.insert(n.to_string(), Value::Object(sized));
    }
    Value::Object(out)
}

/// Ruling G-22 item 7: the commit, undo and redo of a palette whose swatches are put in the reverse order.
fn reversal() -> Value {
    let mut out = serde_json::Map::new();
    for n in [1_000, 10_000] {
        let h = session();
        let (pid, _) = palette(&h, n);
        let mut object = ok(&h, "colour.palette.get", json!({ "paletteId": pid }));
        object["swatches"].as_array_mut().unwrap().reverse();
        let params = json!({ "paletteId": pid, "palette": object, "mode": "replace" });
        let (mut commit, mut undo, mut redo) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..3 {
            commit.push(time(|| {
                ok(&h, "colour.palette.set", params.clone());
            }));
            undo.push(time(|| {
                ok(&h, "edit.undo", json!({}));
            }));
            redo.push(time(|| {
                ok(&h, "edit.redo", json!({}));
            }));
            ok(&h, "edit.undo", json!({}));
        }
        out.insert(
            n.to_string(),
            json!({ "commit": summary(commit, 100.0), "undo": summary(undo, 100.0), "redo": summary(redo, 100.0) }),
        );
    }
    Value::Object(out)
}

/// Ruling G-20 item 3 (b): a swatch's delete walks every drawing of the project for its recovery copies
/// (`colour_recovery::keep_removed`). The delete's commit (each undone before the next) with `n` drawings, each one
/// painted rectangle, one of them using the deleted swatch; beside it the same delete with no drawing.
fn removal_walk() -> Value {
    let mut out = serde_json::Map::new();
    for n in [0, 1_000, 10_000] {
        let built = Instant::now();
        let h = session();
        let (_, colours) = palette(&h, 2);
        // 100 drawings an element: a commit rewrites the element list and the element's drawing list, so one element a
        // drawing (or one element for all) makes the fixture's build quadratic.
        let mut first = true;
        for block in 0..n / WALK_PER_ELEMENT {
            let made = ok(&h, "element.create", json!({"type": "drawing", "count": 1, "name": format!("W{block}")}));
            for k in 0..WALK_PER_ELEMENT {
                let d = ok(
                    &h,
                    "element.drawing.create",
                    json!({"elementId": made["elementIds"][0], "name": (k + 1).to_string()}),
                );
                let did = &d["drawingId"];
                let rect = ok(
                    &h,
                    "draw.rectangle.add",
                    json!({"drawingId": did, "from": {"x": 0, "y": 0}, "to": {"x": 40, "y": 30}}),
                );
                let colour = &colours[usize::from(first)];
                first = false;
                ok(
                    &h,
                    "colour.paint.apply",
                    json!({"drawingId": did, "objectIds": rect["zoneIds"], "colourId": colour}),
                );
            }
        }
        let build_s = built.elapsed().as_secs_f64();
        let mut delete = Vec::new();
        for _ in 0..SAMPLES {
            delete.push(time(|| {
                ok(&h, "colour.swatch.delete", json!({ "colourId": colours[1] }));
            }));
            ok(&h, "edit.undo", json!({}));
        }
        out.insert(n.to_string(), json!({ "drawings": n, "buildSeconds": build_s, "delete": summary(delete, 100.0) }));
    }
    Value::Object(out)
}

fn usage(h: &ExecutorHandle, colour: &str) -> Value {
    // The first call counts every drawing; later calls count only the drawings changed since (the kept uses).
    let first = time(|| {
        ok(h, "colour.usage.list", json!({}));
    });
    let (mut all, mut one) = (Vec::new(), Vec::new());
    let mut uses = 0;
    for _ in 0..SAMPLES {
        all.push(time(|| {
            uses = ok(h, "colour.usage.list", json!({}))["uses"].as_array().map_or(0, Vec::len);
        }));
        one.push(time(|| {
            ok(h, "colour.usage.list", json!({ "colourId": colour }));
        }));
    }
    json!({ "uses": uses, "firstCallMs": first, "wholeScene": summary(all, 100.0), "oneColour": summary(one, 100.0) })
}

fn main() {
    // `swatchSet` alone: the swatch commit's figures without the usage scene's build.
    let part = std::env::args().nth(1);
    if let Some(part) = part.as_deref() {
        let cores = std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned());
        let figures = match part {
            "swatchSet" => swatch_set(),
            "replay" => replay(),
            "removalWalk" => removal_walk(),
            "reversal" => reversal(),
            other => {
                eprintln!("unknown part {other}: swatchSet, replay, removalWalk or reversal");
                return;
            }
        };
        let out = json!({ "tool": "c71_budgets", "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
                          "cores": cores, part: figures });
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
        return;
    }
    let built = Instant::now();
    let h = session();
    let (pid, _) = palette(&h, SWATCHES);
    let tinted = tint(&h, &pid);

    // The usage scene: 1,000 drawing elements, each with one drawing of 10 painted rectangles.
    let (_, colours) = palette(&h, COLOURS);
    let mut elements = Vec::new();
    while elements.len() < ELEMENTS {
        let n = (ELEMENTS - elements.len()).min(99);
        let made =
            ok(&h, "element.create", json!({"type": "drawing", "count": n, "name": format!("D{}", elements.len())}));
        elements.extend(made["elementIds"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()));
    }
    for (i, el) in elements.iter().enumerate() {
        let d = ok(&h, "element.drawing.create", json!({"elementId": el, "name": "1", "exposeFrom": 1, "exposeTo": 1}));
        let did = d["drawingId"].as_str().unwrap().to_owned();
        for r in 0..RECTS {
            let x = -500.0 + 100.0 * r as f64;
            let rect = ok(
                &h,
                "draw.rectangle.add",
                json!({"drawingId": did, "from": {"x": x, "y": 0}, "to": {"x": x + 80.0, "y": 60}, "layer": "auto"}),
            );
            let colour = &colours[(i * RECTS + r) % COLOURS];
            ok(&h, "colour.paint.apply", json!({"drawingId": did, "objectIds": rect["zoneIds"], "colourId": colour}));
        }
        if i % 100 == 99 {
            eprintln!("stage: {} elements painted at {:.0} s", i + 1, built.elapsed().as_secs_f64());
        }
    }
    let build_s = built.elapsed().as_secs_f64();
    let scene = usage(&h, &colours[0]);

    let sample = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    assert!(sample.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    let first = ok(&sample, "colour.usage.list", json!({}))["uses"][0]["colourId"].as_str().unwrap().to_owned();
    let fixture = usage(&sample, &first);

    let out = json!({
        "tool": "c71_budgets",
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        // The core type the run was pinned to (ruling F-39: `scripts/pinned-receipt.ps1` sets it), else `unpinned`.
        "cores": std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned()),
        "tint": { "swatches": SWATCHES, "styles": 1, "results": tinted },
        "swatchSet": swatch_set(),
        "replay": replay(),
        "removalWalk": removal_walk(),
        "reversal": reversal(),
        "usage": {
            "scene": { "elements": ELEMENTS, "paintedZones": ELEMENTS * RECTS, "colours": COLOURS,
                       "buildSeconds": build_s, "results": scene },
            "sampleFixture": fixture,
        },
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

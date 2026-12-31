//! M6 C6.1a, plan §11 and ruling F-10: the scene views' kernel budgets on the workstation (release or debug, 30 samples
//! each), printed as one JSON receipt. The scene is M5's plan §6.2 scene (1,000 rows over 9,999 frames, 200 pegs keyed
//! every 4 frames over frames 1-400; built as `c51b_budgets.rs` builds it), measured beside the sample fixture:
//!
//! - the Camera view's scene answer with effects over 500 of the drawings (M7 C7.2b; bound: p95 <= 25 ms);
//! - the Top view's scene answer and the Camera view's, with Show all pegs and frame markers (bound: p95 <= 20 ms);
//! - a press in the Top view (the pick, design note 2 §3; bound: p95 <= 2 ms);
//! - release to the committed state (bound: p95 <= 50 ms): a Top-view move of a peg through the gesture kernel, a keyed
//!   Camera-view rotation, a flip, a depth nudge and a peg creation, each undone before the next sample.
//!
//! Run: `cargo run --release -p tt-executor --example c61_budgets > c61-budgets.json` (`TT_BUDGETS_SCENE=<package>`
//! keeps the built scene for reruns, as in `c51b_budgets.rs`).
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
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation, Origin};

const SAMPLES: usize = 30;

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

/// A command that may answer with a job (`project.save`, `.saveAs`, `.open`): its job waited for.
fn ok_waited(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let out = ok(h, command, params);
    match out.get("jobId").and_then(Value::as_str) {
        Some(job) => ok(h, "job.wait", json!({"jobId": job, "timeoutMs": 600_000})),
        None => out,
    }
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

fn main() {
    let built = Instant::now();
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    ok(&h, "project.create", json!({"name": "Budgets"}));
    // Saved and opened again now and then while it is built: each build step is an undo step holding the curves as
    // they were, so 2,500 key additions in one history grow with their square (20 GB before this). Opening the saved
    // project starts a new history; the document is the same.
    // `TT_BUDGETS_SCENE=<package>`: the scene is opened from there when it exists, else built and kept there (a rerun
    // skips the build); without it, built in a temporary package removed at the end.
    let kept = std::env::var_os("TT_BUDGETS_SCENE").map(std::path::PathBuf::from);
    let package = kept
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join(format!("tt-c61-budgets-{}.animpkg", std::process::id())));
    let path = package.to_string_lossy().into_owned();
    let reuse = kept.is_some() && package.exists();
    if reuse {
        ok(&h, "project.close", json!({"onUnsaved": "discard"}));
        ok_waited(&h, "project.open", json!({"path": path, "onUnsaved": "fail"}));
    } else {
        ok_waited(&h, "project.saveAs", json!({"path": path, "onExists": "overwrite"}));
    }
    // Saved, the save's job waited for, then opened (an open that saves first reads the file before its own save:
    // merge note §5).
    let reopen = || {
        ok_waited(&h, "project.save", json!({}));
        // Closed first: an open of the project's own path finds its lock held and opens it read-only.
        ok(&h, "project.close", json!({"onUnsaved": "fail"}));
        ok_waited(&h, "project.open", json!({"path": path, "onUnsaved": "fail"}));
    };
    if !reuse {
        // 800 drawings exposed over the whole scene (the first anchors its 9,999 frames), then 200 pegs.
        let mut drawings = Vec::new();
        for batch in 0..9 {
            let n = if batch == 8 { 8 } else { 99 };
            let made = ok(&h, "element.create", json!({"type": "drawing", "count": n, "name": format!("D{batch}")}));
            drawings.extend(made["elementIds"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()));
        }
        for (i, id) in drawings.iter().enumerate() {
            let to = if i == 0 { 9999 } else { 200 + (i % 40) * 5 };
            ok(&h, "element.drawing.create", json!({"elementId": id, "name": "1", "exposeFrom": 1, "exposeTo": to}));
        }
        reopen();
        // 200 pegs keyed every 4 frames where the measured views can show keys: frames 1-400 (a 120-frame window, and the
        // frames in view at the zoom levels the window budgets step through). Keys beyond them change neither read: building
        // them through the command path costs an undo step per frame that holds every curve (quadratic: 20 GB at 9,999 frames,
        // and duplicating a keyed peg took minutes each). The scene stays 1,000 rows over 9,999 frames.
        eprintln!("stage: drawings exposed at {:.0} s", built.elapsed().as_secs_f64());
        let mut pegs = Vec::new();
        for batch in 0..3 {
            let n = if batch == 2 { 2 } else { 99 };
            let made = ok(&h, "element.create", json!({"type": "peg", "count": n, "name": format!("P{batch}")}));
            pegs.extend(made["elementIds"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()));
        }
        for (k, f) in (1..=400).step_by(4).enumerate() {
            ok(&h, "anim.key.add", json!({"nodeIds": pegs, "frame": f}));
            if k % 25 == 24 {
                eprintln!("stage: {} key frames at {:.0} s", k + 1, built.elapsed().as_secs_f64());
                reopen();
            }
        }
        reopen();
    }
    // The scene's drawings (D0, the 9,999-frame anchor, first) and pegs, by name.
    let listed = ok(&h, "element.list", json!({}))["elements"].as_array().unwrap().clone();
    let named = |prefix: char| -> Vec<(String, String)> {
        listed
            .iter()
            .filter_map(|e| {
                let name = e["name"].as_str()?;
                let mut chars = name.chars();
                (chars.next() == Some(prefix) && chars.next().is_some_and(|c| c.is_ascii_digit()))
                    .then(|| (name.to_owned(), e["id"].as_str().unwrap_or_default().to_owned()))
            })
            .collect()
    };
    let mut drawing_names = named('D');
    drawing_names.sort_by_key(|(n, _)| n != "D0");
    let drawings: Vec<String> = drawing_names.into_iter().map(|(_, id)| id).collect();
    let pegs: Vec<String> = named('P').into_iter().map(|(_, id)| id).collect();
    assert_eq!((drawings.len(), pegs.len()), (800, 200), "the scene's drawings and pegs");
    let rows = ok(&h, "timeline.rows.list", json!({"from": 1, "to": 1}))["sceneLength"].clone();
    let build_s = built.elapsed().as_secs_f64();
    let mut big = measure(&h, &pegs, &drawings);
    big["effectsAnswer"] = effects(&h, &drawings);
    ok(&h, "project.close", json!({"onUnsaved": "discard"}));
    if kept.is_none() {
        let _ = std::fs::remove_dir_all(&package).or_else(|_| std::fs::remove_file(&package));
    }
    // The sample fixture: its peg and its drawing element.
    let small = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    let doc = tt_model::fixture::sample_document(1).unwrap();
    assert!(small.open_document(doc, None, false).is_ok());
    let fixture = measure(
        &small,
        &["scene:\"Intro\"/element:\"Bob-P\"".to_owned()],
        &["scene:\"Intro\"/element:\"Bob\"".to_owned()],
    );
    let out = json!({
        "tool": "c61_budgets",
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        // The core type the run was pinned to (ruling F-39: `scripts/pinned-receipt.ps1` sets it), else `unpinned`.
        "cores": std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned()),
        "scene": { "sceneLength": rows, "pegs": pegs.len(), "drawings": drawings.len(), "buildSeconds": build_s },
        "plan62Scene": big,
        "sampleFixture": fixture,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

/// M7 C7.2b, design note 5 §7.6: the Camera view's answer with its tree of draws (today's bound plus 5 ms). 500 of the
/// drawings stand under an effect, 100 under each type; a shadow over all five doubles what it holds.
fn effects(h: &ExecutorHandle, drawings: &[String]) -> Value {
    let camera = || (0..SAMPLES).map(|_| time(|| drop(h.canvas_scene("cameraView").unwrap()))).collect::<Vec<f64>>();
    let count = |draws: &Value| -> usize {
        fn all(v: &Value) -> usize {
            match v {
                Value::Array(a) => a.iter().map(all).sum(),
                Value::Object(o) => 1 + o.values().map(all).sum::<usize>(),
                _ => 0,
            }
        }
        all(draws)
    };
    let without = summary(camera(), 20.0);
    let over = |ty: &str, children: &[String]| -> String {
        let p = json!({ "type": ty, "childIds": children, "startFrame": 1, "duration": 200 });
        ok(h, "fx.create", p)["effectIds"][0].as_str().unwrap().to_owned()
    };
    let types = ["colourTransform", "clipping", "dropShadow", "blur", "shake"];
    let inner: Vec<String> = types.iter().zip(drawings[1..].chunks(100)).map(|(ty, of)| over(ty, of)).collect();
    over("dropShadow", &inner);
    let mut with = summary(camera(), 25.0);
    let a = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    with["treeObjects"] = json!(count(&a["draws"]));
    json!({ "without": without, "with": with })
}

/// The answers, the press and the commits of one open project.
fn measure(h: &ExecutorHandle, pegs: &[String], drawings: &[String]) -> Value {
    let peg = pegs[pegs.len().min(10) - 1].clone();
    let el = drawings[drawings.len().min(5) - 1].clone();
    // The plan's §6.2 scene exposes empty drawings, which have no bounds and so no Top-view segment (canvas format
    // §12.1): the first 100 get one stroke each, at spread X, so the Top view draws what a staged scene would.
    let top = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
    if top["segments"].as_array().is_none_or(Vec::is_empty) {
        for (i, id) in drawings.iter().take(100).enumerate() {
            let x = -400.0 + 8.0 * i as f64;
            ok(
                h,
                "draw.stroke.add",
                json!({"elementId": id, "frame": 9, "kind": "pencil", "points": [{"x": x, "y": -40}, {"x": x + 120.0, "y": 40}]}),
            );
        }
    }
    ok(h, "app.context.set", json!({"elementId": el, "frame": 9}));
    ok(h, "anim.display.allPegs.set", json!({"enabled": true}));
    ok(h, "anim.display.frameMarkers.set", json!({"enabled": true}));
    ok(h, "edit.selection.set", json!({"context": "staging", "ids": [peg]}));
    let mut answers = serde_json::Map::new();
    for view in ["topView", "cameraView"] {
        let ms: Vec<f64> = (0..SAMPLES).map(|_| time(|| drop(h.canvas_scene(view).unwrap()))).collect();
        let a = serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap();
        let markers = a["staging"]["markers"].as_array().map_or(0, Vec::len);
        let paths = a["staging"]["paths"].as_array().map_or(0, Vec::len);
        let mut s = summary(ms, 20.0);
        s["paths"] = json!(paths);
        s["markers"] = json!(markers);
        answers.insert(view.to_owned(), s);
    }
    // The press and the Top-view move act on the drawing element (a childless peg has no box to grab).
    // The element is one the Top view draws (its segment): the first whose selection gives the furniture a box.
    ok(h, "anim.tool.set", json!({"tool": "transform"}));
    let top = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
    let segs: Vec<String> = top["segments"]
        .as_array()
        .map_or_else(Vec::new, |v| v.iter().filter_map(|s| s["elementId"].as_str().map(str::to_owned)).collect());
    let mut picked = None;
    for id in segs.iter().chain(std::iter::once(&el)) {
        ok(h, "edit.selection.set", json!({"context": "staging", "ids": [id]}));
        let a = serde_json::to_value(h.canvas_scene("topView").unwrap()).unwrap();
        if a["staging"]["furniture"]["box"].is_array() {
            picked = Some((id.clone(), a));
            break;
        }
    }
    let Some((el, a)) = picked else {
        eprintln!("no element of the Top view has furniture ({} segments)", segs.len());
        std::process::exit(2);
    };
    ok(h, "app.context.set", json!({"elementId": el, "frame": 9}));
    let b = &a["staging"]["furniture"]["box"];
    let c = (
        (b[0].as_f64().unwrap() + b[2].as_f64().unwrap()) / 2.0,
        (b[1].as_f64().unwrap() + b[3].as_f64().unwrap()) / 2.0,
    );
    let press: Vec<f64> = (0..SAMPLES)
        .map(|_| {
            time(|| {
                let p = h.scene_press(json!({"view": "topView", "x": c.0, "y": c.1})).unwrap();
                h.scene_abort(p["grabId"].as_u64().unwrap()).unwrap();
            })
        })
        .collect();
    let events = |pts: &[(f64, f64)]| -> Value {
        let n = pts.len();
        json!(pts.iter().enumerate().map(|(i, p)| json!({"type": if i == 0 { "down" } else if i + 1 == n { "up" } else { "move" }, "x": p.0, "y": p.1})).collect::<Vec<_>>())
    };
    let commit = |f: &dyn Fn()| -> Value {
        let ms: Vec<f64> = (0..SAMPLES)
            .map(|_| {
                let t = time(f);
                ok(h, "edit.undo", json!({}));
                t
            })
            .collect();
        summary(ms, 50.0)
    };
    ok(h, "anim.tool.set", json!({"tool": "transform"}));
    let top_move_of_an_element = commit(&|| {
        let env = h.pointer(
            Origin::User,
            json!({"view": "topView", "events": events(&[c, (c.0 + 10.0, c.1), (c.0 + 30.0, c.1 + 8.0)])}),
        );
        assert!(env.is_ok(), "{env:?}");
    });
    ok(h, "edit.selection.set", json!({"context": "staging", "ids": [peg]}));
    let keyed_rotation = commit(&|| {
        ok(
            h,
            "anim.transform.set",
            json!({"nodeIds": [peg], "target": "key", "frame": 9, "rotation": 12.5, "relative": true}),
        );
    });
    let flip = commit(&|| {
        ok(h, "anim.flip.apply", json!({"nodeIds": [el], "axis": "horizontal"}));
    });
    let depth = commit(&|| {
        ok(h, "anim.depth.move", json!({"nodeIds": [el], "direction": "forward"}));
    });
    let peg_create = commit(&|| {
        ok(h, "anim.peg.create", json!({"aboveId": el}));
    });
    // The baseline: a commit no C6.1 code takes part in (an element's rename), on the same scene.
    let rename = commit(&|| {
        ok(h, "element.rename", json!({"elementId": el, "name": "Renamed"}));
    });
    // The first answer after a commit (the overlay's samples cached by revision are missed): the commit and its undo
    // untimed, the answer timed.
    let mut cold = serde_json::Map::new();
    for view in ["topView", "cameraView"] {
        let ms: Vec<f64> = (0..SAMPLES)
            .map(|_| {
                ok(h, "element.rename", json!({"elementId": el, "name": "Renamed"}));
                let t = time(|| drop(h.canvas_scene(view).unwrap()));
                ok(h, "edit.undo", json!({}));
                t
            })
            .collect();
        cold.insert(view.to_owned(), summary(ms, 20.0));
    }
    // After a commit that changes a displayed peg (its key at frame 9: one node re-sampled), and at a new frame each
    // time (playback: every current-frame indicator evaluated again; the commit and the frame change untimed).
    let mut keyed = serde_json::Map::new();
    let mut moving = serde_json::Map::new();
    for view in ["topView", "cameraView"] {
        let ms: Vec<f64> = (0..SAMPLES)
            .map(|_| {
                ok(
                    h,
                    "anim.transform.set",
                    json!({"nodeIds": [peg], "target": "key", "frame": 9, "rotation": 5.0, "relative": true}),
                );
                let t = time(|| drop(h.canvas_scene(view).unwrap()));
                ok(h, "edit.undo", json!({}));
                t
            })
            .collect();
        keyed.insert(view.to_owned(), summary(ms, 20.0));
        let ms: Vec<f64> = (0..SAMPLES)
            .map(|i| {
                ok(h, "app.context.set", json!({"frame": 10 + i}));
                time(|| drop(h.canvas_scene(view).unwrap()))
            })
            .collect();
        moving.insert(view.to_owned(), summary(ms, 20.0));
    }
    ok(h, "app.context.set", json!({"frame": 9}));
    json!({
        "answers": answers,
        "answersAfterACommit": cold,
        "answersAfterAKeyOfADisplayedPeg": keyed,
        "answersAtANewFrame": moving,
        "pressTopView": summary(press, 2.0),
        "releaseToCommit": {
            "topViewMoveOfAnElement": top_move_of_an_element,
            "keyedRotation": keyed_rotation,
            "flip": flip,
            "depthNudge": depth,
            "pegCreate": peg_create,
        },
        "baselineCommitRename": rename,
    })
}

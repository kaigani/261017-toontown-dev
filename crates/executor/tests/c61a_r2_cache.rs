#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
fn wait(h: &ExecutorHandle, v: Value) {
    if let Some(j) = v["jobId"].as_str() {
        ok(h, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
    }
}
fn answer(h: &ExecutorHandle, v: &str) -> Value {
    let a = serde_json::to_value(h.canvas_scene(v).unwrap()).unwrap();
    json!([a["staging"], a["segments"], a["entries"]])
}
// Brief step 6 / handoff 3.5: warm answers equal fresh after every mixed step,
// including ten seeded random discard/reopens from the last save.
#[test]
fn mixed_120_steps_with_ten_random_discard_reopens_match_fresh() {
    let h = fixture();
    let b = get(&h, "scene:\"Intro\"/element:\"Bob\"")["id"].clone();
    let p = get(&h, "scene:\"Intro\"/element:\"Bob-P\"")["id"].clone();
    let path = std::env::temp_dir()
        .join(format!("c61a-r2-mixed-{}.animpkg", std::process::id()))
        .to_string_lossy()
        .into_owned();
    let toggles = [
        "allPegs",
        "pivotPath",
        "pegGhosts",
        "arms",
        "frameMarkers",
        "envelopes",
        "smoothPaths",
        "antialiasToolOverlays",
    ];
    let mut seed = 0xc61a2026u64;
    let mut points = Vec::new();
    for block in 0..10 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        points.push(block * 12 + 3 + (seed as usize % 9));
    }
    for step in 0..120 {
        if step % 12 == 0 {
            wait(&h, ok(&h, "project.saveAs", json!({"path":path,"onExists":"overwrite"})));
        }
        if points.contains(&step) {
            ok(&h, "project.close", json!({"onUnsaved":"discard"}));
            wait(&h, ok(&h, "project.open", json!({"path":path,"onUnsaved":"fail"})));
        }
        let (cmd, args) = match step % 8 {
            0 => (
                "anim.transform.set".to_owned(),
                json!({"nodeIds":[b],"target":"static","position":{"x":step as f64/100.0}}),
            ),
            1 => (
                "anim.transform.set".to_owned(),
                json!({"nodeIds":[p],"target":"key","frame":1+step%24,"rotation":step}),
            ),
            2 => (
                "anim.transform.set".to_owned(),
                json!({"nodeIds":[p],"target":"static","scale":{"x":1.0+step as f64/200.0,"y":1.0}}),
            ),
            3 => ("app.frame.set".to_owned(), json!({"frame":1+step%24})),
            4 => ("element.rename".to_owned(), json!({"elementId":b,"name":format!("Review {step}")})),
            5 => (format!("anim.display.{}.set", toggles[(step / 8) % 8]), json!({"enabled":step%16<8})),
            6 => (
                "anim.transform.set".to_owned(),
                json!({"nodeIds":[p],"target":"static","pivot":{"x":step as f64/200.0,"y":0}}),
            ),
            _ => ("edit.selection.set".to_owned(), json!({"context":"staging","ids":[p,b]})),
        };
        ok(&h, &cmd, args);
        let fresh = fixture();
        ok(&fresh, "project.close", json!({"onUnsaved":"discard"}));
        let loaded = fresh.open_document(h.snapshot().unwrap().unwrap(), None, false);
        assert!(loaded.is_ok(), "{loaded:?} step {step}");
        let selection = ok(&h, "edit.selection.get", json!({"context":"staging"}));
        ok(&fresh, "edit.selection.set", json!({"context":"staging","ids":selection["ids"]}));
        let display = ok(&h, "anim.display.get", json!({}));
        for t in toggles {
            ok(&fresh, &format!("anim.display.{t}.set"), json!({"enabled":display[t]}));
        }
        ok(&fresh, "app.frame.set", json!({"frame":ok(&h,"app.state.get",json!({}))["frame"]}));
        for v in ["topView", "sideView", "cameraView"] {
            assert_eq!(answer(&h, v), answer(&fresh, v), "step {step} {cmd} {v}, reopen points {points:?}");
        }
    }
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    let _ = std::fs::remove_file(path);
}

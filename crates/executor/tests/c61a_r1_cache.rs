#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;
fn answer(h: &ExecutorHandle, v: &str) -> Value {
    let a = serde_json::to_value(h.canvas_scene(v).unwrap()).unwrap();
    json!([a["staging"], a["segments"], a["entries"]])
}
// Handoff 3.5: warm staging, segments and entries equal a fresh engine's answers after every change.
#[test]
fn mixed_168_steps_match_fresh_opened_documents() {
    let warm = fixture();
    let b = get(&warm, "scene:\"Intro\"/element:\"Bob\"")["id"].clone();
    let p = get(&warm, "scene:\"Intro\"/element:\"Bob-P\"")["id"].clone();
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
    let path = std::env::temp_dir()
        .join(format!("c61a-r1-cache-{}.animpkg", std::process::id()))
        .to_string_lossy()
        .into_owned();
    for step in 0..168 {
        let round = step / 24;
        let enabled = round % 2 == 0;
        let (cmd, args) = match step % 24 {
            0 => (
                "anim.transform.set".to_owned(),
                json!({"nodeIds":[b],"target":"key","frame":6+round*2,"rotation":round*9}),
            ),
            1 => (
                "anim.key.move".to_owned(),
                json!({"nodeId":b,"fromFrame":6+round*2,"toFrame":7+round*2,"channels":["rotation"]}),
            ),
            2 => (
                "anim.transform.set".to_owned(),
                json!({"nodeIds":[p],"target":"static","position":{"x":round as f64*0.2}}),
            ),
            3 => ("element.rename".to_owned(), json!({"elementId":b,"name":format!("Review Bob {round}")})),
            4 => ("anim.hierarchy.detach".to_owned(), json!({"nodeIds":[b]})),
            5 => ("anim.hierarchy.attach".to_owned(), json!({"childIds":[b],"parentId":p})),
            6 => ("element.delete".to_owned(), json!({"elementIds":[b]})),
            7 => ("edit.undo".to_owned(), json!({})),
            8 => ("element.timing.set".to_owned(), json!({"elementIds":[p],"duration":48+round})),
            9 => ("anim.loop.set".to_owned(), json!({"nodeId":p,"loops":2})),
            10 => ("app.frame.set".to_owned(), json!({"frame":1+round})),
            11..=18 => (format!("anim.display.{}.set", toggles[step % 24 - 11]), json!({"enabled":enabled})),
            19 => ("anim.pegOnlyMode.set".to_owned(), json!({"enabled":enabled})),
            20 | 21 => ("edit.undo".to_owned(), json!({})),
            _ => ("edit.redo".to_owned(), json!({})),
        };
        ok(&warm, &cmd, args);
        let saved = ok(&warm, "project.saveAs", json!({"path":path,"onExists":"overwrite"}));
        if let Some(j) = saved["jobId"].as_str() {
            ok(&warm, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
        }
        let fresh = fixture();
        let opened = ok(&fresh, "project.open", json!({"path":path,"onUnsaved":"discard"}));
        if let Some(j) = opened["jobId"].as_str() {
            ok(&fresh, "job.wait", json!({"jobId":j,"timeoutMs":60000}));
        }
        let display = ok(&warm, "anim.display.get", json!({}));
        for t in toggles {
            ok(&fresh, &format!("anim.display.{t}.set"), json!({"enabled":display[t]}));
        }
        ok(
            &fresh,
            "anim.pegOnlyMode.set",
            json!({"enabled":enabled && step%24>=19 || round>0 && (round-1)%2==0 && step%24<19}),
        );
        ok(&fresh, "app.frame.set", json!({"frame":ok(&warm,"app.state.get",json!({}))["frame"]}));
        for v in ["topView", "sideView", "cameraView"] {
            assert_eq!(answer(&warm, v), answer(&fresh, v), "step {step}: {cmd}, {v}");
        }
    }
    let _ = std::fs::remove_file(path);
}

//! M6 C6.1p (ruling F-13): one commit on the plan's §6.2 scene, timed whole, for the commit path's design note. Opens
//! the package `TT_BUDGETS_SCENE` (kept by `c61_budgets`), then commits a rename and a keyed rotation 30 times each,
//! each undone, and prints each call's wall time; with `TT_PROF` set in a build that carries the temporary phase
//! timings, the phases are printed between the `CASE` markers on standard error.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::unwrap_used,
    clippy::expect_used,
    missing_docs,
    reason = "measurement tool"
)]
use serde_json::{Value, json};
use std::time::Instant;
use tt_executor::{ExecutorConfig, ExecutorHandle, Invocation};

fn ok(h: &ExecutorHandle, command: &str, params: Value) -> Value {
    let env = h.invoke(Invocation::user(command, params.clone()));
    assert!(env.error.is_none(), "{command} {params}: {:?}", env.error);
    env.result.unwrap_or(Value::Null)
}

fn main() {
    let Ok(path) = std::env::var("TT_BUDGETS_SCENE") else {
        eprintln!("TT_BUDGETS_SCENE: the package c61_budgets kept");
        std::process::exit(2);
    };
    let h = ExecutorHandle::spawn(ExecutorConfig { budget: std::time::Duration::from_secs(600) }).unwrap();
    let opened = ok(&h, "project.open", json!({"path": path, "onUnsaved": "fail"}));
    if let Some(job) = opened.get("jobId").and_then(Value::as_str) {
        ok(&h, "job.wait", json!({"jobId": job, "timeoutMs": 600_000}));
    }
    let list = ok(&h, "element.list", json!({}));
    let els = list["elements"].as_array().unwrap();
    let id_of = |prefix: char| {
        els.iter()
            .find(|e| e["name"].as_str().is_some_and(|n| n.starts_with(prefix)) && e["type"] == "peg")
            .or_else(|| els.iter().find(|e| e["type"] == "peg"))
            .map(|e| e["id"].as_str().unwrap().to_owned())
            .unwrap()
    };
    let peg = id_of('P');
    let drawing = els.iter().find(|e| e["type"] == "drawing").map(|e| e["id"].as_str().unwrap().to_owned()).unwrap();
    let mut out = serde_json::Map::new();
    for (case, command, params) in [
        ("rename", "element.rename", json!({"elementId": drawing, "name": "Renamed"})),
        (
            "keyedRotation",
            "anim.transform.set",
            json!({"nodeIds": [peg], "target": "key", "frame": 9, "rotation": 5.0, "relative": true}),
        ),
    ] {
        eprintln!("CASE {case}");
        let mut ms = Vec::new();
        for _ in 0..30 {
            let t = Instant::now();
            ok(&h, command, params.clone());
            ms.push(t.elapsed().as_secs_f64() * 1e3);
            eprintln!("CASE-UNDO");
            ok(&h, "edit.undo", json!({}));
            eprintln!("CASE {case}");
        }
        ms.sort_by(f64::total_cmp);
        out.insert(case.to_owned(), json!({"p50Ms": ms[15], "p95Ms": ms[28], "maxMs": ms[29]}));
    }
    eprintln!("CASE end");
    // The core type the run was pinned to (ruling F-39: `scripts/pinned-receipt.ps1` sets it), else `unpinned`.
    out.insert("cores".to_owned(), json!(std::env::var("TT_CORES").unwrap_or_else(|_| "unpinned".to_owned())));
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

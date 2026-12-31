#![allow(clippy::unwrap_used, missing_docs, reason = "review")]

#[path = "c13_support/mod.rs"]
mod c13_support;
mod common;
#[path = "c72/support.rs"]
#[allow(dead_code, clippy::panic, reason = "shared helpers")]
mod support;

use common::*;
use serde_json::{Value, json};
use std::time::Duration;
use support::*;
use tt_executor::{ExecutorHandle, JobRecord, JobState};

const WAIT: Duration = Duration::from_secs(60);

fn small() -> (ExecutorHandle, String) {
    let h = fixture();
    ok(&h, "project.properties.set", json!({"cameraWidth":128,"cameraHeight":72}));
    let id = effect(
        &h,
        "natureParticles",
        json!({"startFrame":1,"blocks":[{"type":"snow","seed":7311,"static":{"duration":48,"simulationStart":-40,"maxParticles":30}}]}),
    );
    (h, id)
}
fn start(h: &ExecutorHandle, args: Value) -> String {
    ok(h, "fx.preview.render", args)["jobId"].as_str().unwrap().to_owned()
}
fn end(h: &ExecutorHandle, id: &str) -> JobRecord {
    let (r, t) = h.jobs().wait(id, WAIT).unwrap();
    assert!(!t, "{r:?}");
    r
}
fn render(h: &ExecutorHandle, args: Value) -> JobRecord {
    let r = end(h, &start(h, args));
    assert_eq!(r.state, JobState::Succeeded, "{r:?}");
    r
}
fn frames(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "fx.preview.status.get", json!({}))["cachedFrames"].as_array().unwrap().clone()
}
fn png(h: &ExecutorHandle, frame: i64, size: &str) -> Option<String> {
    ok(h, "fx.preview.frame.get", json!({"frame":frame,"size":size}))["png"].as_str().map(str::to_owned)
}
fn fresh(h: &ExecutorHandle, frame: i64, size: &str) -> String {
    let scale = match size {
        "quarter" => 0.25,
        "half" => 0.5,
        _ => 1.0,
    };
    ok(h, "render.frame.run", json!({"frame":frame,"scale":scale,"quality":"final"}))["data"]
        .as_str()
        .unwrap()
        .to_owned()
}
fn current_equal(h: &ExecutorHandle) {
    for f in frames(h) {
        let frame = f["frame"].as_i64().unwrap();
        let size = f["size"].as_str().unwrap();
        assert_eq!(png(h, frame, size), Some(fresh(h, frame, size)), "frame {frame}, {size}");
    }
}

#[test]
fn c25_ranges_and_all_sizes_match_final_png_bytes() {
    let (h, _) = small();
    ok(&h, "timeline.currentFrame.set", json!({"frame":9}));
    render(&h, json!({"range":"single"}));
    assert_eq!(frames(&h), vec![json!({"frame":9,"size":"quarter"})]);
    current_equal(&h);
    ok(&h, "fx.preview.cache.delete", json!({}));
    let end_frame = ok(&h, "timeline.playbackRange.get", json!({}))["end"].as_i64().unwrap();
    render(&h, json!({"range":"fromCurrent"}));
    assert_eq!(frames(&h), (9..=end_frame).map(|frame| json!({"frame":frame,"size":"quarter"})).collect::<Vec<_>>());
    current_equal(&h);
    ok(&h, "timeline.playbackRange.set", json!({"mode":"free","start":7,"end":11}));
    for size in ["quarter", "half", "full"] {
        ok(&h, "fx.preview.cache.delete", json!({}));
        render(&h, json!({"range":"playbackRange","size":size}));
        assert_eq!(frames(&h), (7..=11).map(|frame| json!({"frame":frame,"size":size})).collect::<Vec<_>>());
        current_equal(&h);
        ok(&h, "fx.preview.cache.delete", json!({}));
        render(&h, json!({"range":"fromCurrent","size":size}));
        assert_eq!(frames(&h), (9..=11).map(|frame| json!({"frame":frame,"size":size})).collect::<Vec<_>>());
        current_equal(&h);
    }
}

#[test]
fn c26_seeded_edit_walk_never_keeps_stale_frames() {
    let (h, id) = small();
    let bid = ok(&h, "fx.block.get", json!({"effectId":id,"frame":1}))["id"].clone();
    let floor = steps(&h);
    let mut seed = 7313_u64;
    for n in 0..150 {
        render(&h, json!({"startFrame":1,"endFrame":12}));
        assert_eq!(frames(&h).len(), 12);
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let (command, args) = match (seed >> 32) % 8 {
            0 => ("fx.params.set", json!({"effectId":id,"frame":1,"values":{"scale":seed%199}})),
            1 => ("fx.block.seed.set", json!({"blockId":bid,"seed":seed%4294967296})),
            2 => ("fx.block.set", json!({"blockId":bid,"values":{"areaWidth":seed%1999}})),
            3 => ("element.rename", json!({"elementId":id,"name":format!("Review{n}")})),
            4 => ("element.note.set", json!({"elementId":id,"text":format!("Review note {n}")})),
            5 => ("element.lock.set", json!({"elementIds":[id],"locked":n%2==0})),
            6 => ("edit.undo", json!({})),
            _ => ("edit.redo", json!({})),
        };
        if command == "edit.undo" && steps(&h) <= floor {
            ok(&h, "element.note.set", json!({"elementId":id,"text":format!("Undo guard {n}")}));
        }
        let env = run(&h, command, args);
        assert!(!format!("{:?}", env.error).contains("internal"));
        current_equal(&h);
        // Keep the edit walk usable after a lock; unlocking cannot change pixels.
        ok(&h, "element.lock.set", json!({"elementIds":[id],"locked":false}));
    }
}

#[test]
fn c26_names_locks_notes_keep_frames_both_ways() {
    let (h, id) = small();
    render(&h, json!({"startFrame":3,"endFrame":14}));
    let kept = frames(&h);
    for (command, args) in [
        ("element.rename", json!({"elementId":id,"name":"RainNotes"})),
        ("element.lock.set", json!({"elementIds":[id],"locked":true})),
        ("element.note.set", json!({"elementId":id,"text":"Picture unchanged"})),
    ] {
        ok(&h, command, args);
        assert_eq!(frames(&h), kept, "{command}");
        current_equal(&h);
        ok(&h, "edit.undo", json!({}));
        assert_eq!(frames(&h), kept);
        current_equal(&h);
        ok(&h, "edit.redo", json!({}));
        assert_eq!(frames(&h), kept);
        current_equal(&h);
        if command == "element.lock.set" {
            ok(&h, "element.lock.set", json!({"elementIds":[id],"locked":false}));
        }
    }
}

#[test]
fn c27_edits_and_undo_during_job_restart_current_frame() {
    for undo in [false, true] {
        let (h, id) = small();
        set(&h, &id, 1, json!({"scale":50}));
        render(&h, json!({"startFrame":1,"endFrame":2}));
        h.hold_preview(true);
        let job = start(&h, json!({"startFrame":1,"endFrame":12}));
        assert!(h.wait_preview_begun(WAIT));
        if undo {
            ok(&h, "edit.undo", json!({}));
        } else {
            set(&h, &id, 1, json!({"scale":150}));
        }
        assert!(frames(&h).is_empty());
        h.hold_preview(false);
        assert_eq!(end(&h, &job).state, JobState::Succeeded);
        assert_eq!(frames(&h).len(), 10);
        current_equal(&h);
    }
}

#[test]
fn c27_stop_replacement_and_close() {
    let (h, _) = small();
    render(&h, json!({"startFrame":1,"endFrame":2}));
    h.hold_preview(true);
    let first = start(&h, json!({"startFrame":3,"endFrame":20}));
    assert!(h.wait_preview_begun(WAIT));
    ok(&h, "fx.preview.stop", json!({"jobId":first}));
    assert_eq!(end(&h, &first).state, JobState::Cancelled);
    assert_eq!(frames(&h).len(), 2);
    let first = start(&h, json!({"startFrame":3,"endFrame":20}));
    assert!(h.wait_preview_begun(WAIT));
    let second = start(&h, json!({"startFrame":5,"endFrame":7}));
    assert_eq!(end(&h, &first).state, JobState::Cancelled);
    h.hold_preview(false);
    assert_eq!(end(&h, &second).state, JobState::Succeeded);
    current_equal(&h);
    h.hold_preview(true);
    let third = start(&h, json!({"startFrame":9,"endFrame":20}));
    assert!(h.wait_preview_begun(WAIT));
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    let r = end(&h, &third);
    assert_eq!(r.state, JobState::Failed);
    assert_eq!(r.error.unwrap().code, "project.none");
}

#[test]
fn c28_budget_lru_lowering_and_clear() {
    let h = fixture();
    ok(&h, "project.properties.set", json!({"cameraWidth":2048,"cameraHeight":1600}));
    ok(&h, "fx.renderer.options.set", json!({"values":{"previewCacheMB":50}}));
    render(&h, json!({"startFrame":1,"endFrame":4,"size":"full"}));
    let status = || ok(&h, "fx.preview.status.get", json!({}));
    assert_eq!(status()["cacheUsedMB"], 50.0);
    assert_eq!(status()["usedPercent"], 100.0);
    assert!(png(&h, 2, "full").is_some());
    render(&h, json!({"startFrame":5,"endFrame":5,"size":"full"}));
    assert!(png(&h, 1, "full").is_none());
    assert!(png(&h, 2, "full").is_some());
    assert!(status()["cacheUsedMB"].as_f64().unwrap() <= 50.0);
    ok(&h, "fx.renderer.options.set", json!({"values":{"previewCacheMB":100}}));
    render(&h, json!({"startFrame":6,"endFrame":8,"size":"full"}));
    assert_eq!(status()["cacheUsedMB"], 87.5);
    ok(&h, "fx.renderer.options.set", json!({"values":{"previewCacheMB":50}}));
    assert_eq!(status()["cacheUsedMB"], 50.0);
    assert_eq!(frames(&h).len(), 4);
    assert_eq!(ok(&h, "fx.preview.cache.delete", json!({}))["freedMB"], 50.0);
    assert_eq!(status()["cacheUsedMB"], 0.0);
    assert!(frames(&h).is_empty());
}

#[test]
fn c29_events_progress_and_persisted_options() {
    let d = c13_support::tmp();
    let h = c13_support::spawn(&d);
    assert!(h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false).is_ok());
    ok(&h, "project.properties.set", json!({"cameraWidth":128,"cameraHeight":72}));
    let choices = json!({"size":"half","defaultRange":"fromCurrent","followCurrentFrame":false});
    ok(&h, "fx.preview.options.set", choices.clone());
    let rx = h.subscribe();
    let job = start(&h, json!({"startFrame":6,"endFrame":10}));
    assert_eq!(end(&h, &job).state, JobState::Succeeded);
    let events: Vec<_> = rx.try_iter().collect();
    let rendered: Vec<_> =
        events.iter().filter(|e| e.name == "fx.preview.frameRendered").map(|e| e.payload.clone()).collect();
    assert_eq!(rendered, (6..=10).map(|frame| json!({"frame":frame,"size":"half","jobId":job})).collect::<Vec<_>>());
    let last = events.iter().rposition(|e| e.name == "fx.preview.frameRendered").unwrap();
    let finished = events.iter().position(|e| e.name == "job.finished" && e.payload["jobId"] == job).unwrap();
    assert!(last < finished);
    for n in 1..=5 {
        assert!(
            events
                .iter()
                .any(|e| e.name == "job.progress" && e.payload.to_string().contains(&format!("frame {n} of 5"))),
            "progress {n}: {events:?}"
        );
    }
    ok(&h, "project.close", json!({"onUnsaved":"discard"}));
    drop(h);
    let again = c13_support::spawn(&d);
    assert!(again.open_document(tt_model::fixture::sample_document(2).unwrap(), None, false).is_ok());
    assert_eq!(ok(&again, "fx.preview.options.get", json!({})), choices);
}

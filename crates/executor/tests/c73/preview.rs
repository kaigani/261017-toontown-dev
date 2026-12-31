//! `fx.preview.*` (06 §5.2, §8.3; design note §10): what is rendered, how much is kept, stopping, and edits meanwhile.

use std::time::Duration;

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, InvokeOptions, JobRecord, JobState, OpenOptions, Origin, UnsavedPolicy};

use crate::common::*;
use crate::support::*;

const LONG: Duration = Duration::from_secs(120);

pub fn start(h: &ExecutorHandle, params: Value) -> String {
    ok(h, "fx.preview.render", params)["jobId"].as_str().unwrap().to_owned()
}

pub fn ended(h: &ExecutorHandle, job: &str) -> JobRecord {
    let (r, timed_out) = h.jobs().wait(job, LONG).unwrap();
    assert!(!timed_out, "{r:?}");
    r
}

/// Renders and waits; the number of frames.
pub fn rendered(h: &ExecutorHandle, params: Value) -> u64 {
    let r = ended(h, &start(h, params));
    assert_eq!(r.state, JobState::Succeeded, "{r:?}");
    r.result.unwrap()["framesRendered"].as_u64().unwrap()
}

/// A kept frame's size and pixels; `None` when it is not kept.
pub fn kept(h: &ExecutorHandle, frame: i64, size: &str) -> Option<(u16, u16, Vec<u8>)> {
    let r = ok(h, "fx.preview.frame.get", json!({ "frame": frame, "size": size }));
    assert_eq!(r["cached"].as_bool().unwrap(), r.get("png").is_some());
    let png = tt_persist::b64::decode(r.get("png")?.as_str().unwrap()).unwrap();
    let (w, hgt, px) = tt_render::decode_png(&png, 8192).unwrap();
    assert_eq!((json!(w), json!(hgt)), (r["width"].clone(), r["height"].clone()));
    Some((w, hgt, px))
}

/// The frame as an export has it.
pub fn exported(h: &ExecutorHandle, frame: i64, scale: f64) -> (u16, u16, Vec<u8>) {
    let r = ok(h, "render.frame.run", json!({ "frame": frame, "scale": scale, "quality": "final" }));
    let png = tt_persist::b64::decode(r["data"].as_str().unwrap()).unwrap();
    tt_render::decode_png(&png, 8192).unwrap()
}

fn status(h: &ExecutorHandle) -> Value {
    ok(h, "fx.preview.status.get", json!({}))
}

/// The kept frames: size and frame.
fn cached(h: &ExecutorHandle) -> Vec<(String, i64)> {
    let s = status(h);
    s["cachedFrames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["size"].as_str().unwrap().to_owned(), c["frame"].as_i64().unwrap()))
        .collect()
}

fn quarter(frames: impl IntoIterator<Item = i64>) -> Vec<(String, i64)> {
    frames.into_iter().map(|f| ("quarter".to_owned(), f)).collect()
}

/// The fixture with falling snow over its scene.
fn snowy() -> ExecutorHandle {
    let h = fixture();
    let blocks = json!([{ "type": "snow", "seed": 5, "static": { "duration": 48 } }]);
    effect(&h, "natureParticles", json!({ "startFrame": 1, "blocks": blocks }));
    h
}

/// The pixels are the export's in each size; what is kept is not rendered again; the events name each frame and its job.
#[test]
fn a_kept_frame_is_the_exports() {
    let h = snowy();
    assert_eq!(kept(&h, 3, "quarter"), None);
    let rx = h.subscribe();
    let job = start(&h, json!({ "startFrame": 2, "endFrame": 4, "size": "quarter" }));
    let r = ended(&h, &job);
    assert_eq!((r.state, r.result), (JobState::Succeeded, Some(json!({ "framesRendered": 3 }))));
    let events: Vec<Value> =
        rx.try_iter().filter(|e| e.name == "fx.preview.frameRendered").map(|e| e.payload).collect();
    let expected: Vec<Value> = (2..=4).map(|f| json!({ "frame": f, "size": "quarter", "jobId": job })).collect();
    assert_eq!(events, expected);
    for f in 2..=4 {
        assert_eq!(kept(&h, f, "quarter"), Some(exported(&h, f, 0.25)), "frame {f}");
    }
    assert_ne!(kept(&h, 2, "quarter"), kept(&h, 4, "quarter"), "the snow falls");
    assert_eq!(rendered(&h, json!({ "startFrame": 1, "endFrame": 4, "size": "quarter" })), 1, "frame 1 only");
    assert_eq!(kept(&h, 2, "half"), None, "another size is another picture");
    assert_eq!(rendered(&h, json!({ "startFrame": 2, "endFrame": 2, "size": "half" })), 1);
    assert_eq!(kept(&h, 2, "half"), Some(exported(&h, 2, 0.5)));

    let s = status(&h);
    let mut all = quarter(1..=4);
    all.push(("half".into(), 2));
    assert_eq!(cached(&h), all);
    let (q, f) = (kept(&h, 2, "quarter").unwrap(), kept(&h, 2, "half").unwrap());
    let mb = (4 * q.2.len() + f.2.len()) as f64 / f64::from(1 << 20);
    assert!((s["cacheUsedMB"].as_f64().unwrap() - mb).abs() < 0.001, "{s} {mb}");
    assert!((s["usedPercent"].as_f64().unwrap() - mb / 2.0).abs() < 0.06, "{s}");
    assert_eq!((&s["rendering"], s.get("jobId"), &s["cacheBudgetMB"]), (&json!(false), None, &json!(200)));
    // Cleared: what it held, once.
    let freed = ok(&h, "fx.preview.cache.delete", json!({}))["freedMB"].as_f64().unwrap();
    assert!((freed - mb).abs() < 0.001);
    assert_eq!(cached(&h), []);
    assert_eq!(ok(&h, "fx.preview.cache.delete", json!({}))["freedMB"], json!(0.0));
}

#[test]
fn a_range_is_the_current_frame_the_playback_range_or_the_rest_of_it() {
    let h = fixture();
    let of = |params: Value| {
        ok(&h, "fx.preview.cache.delete", json!({}));
        let n = rendered(&h, params);
        let frames: Vec<i64> = cached(&h).into_iter().map(|c| c.1).collect();
        assert_eq!(n, frames.len() as u64);
        (frames[0], frames[frames.len() - 1], frames.len())
    };
    let length = ok(&h, "timeline.playbackRange.get", json!({}))["end"].as_i64().unwrap();
    assert!(length > 6, "{length}");
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 3 }));
    assert_eq!(of(json!({})), (3, 3, 1), "the settings' range is the current frame");
    // Without a free range it is the scene's.
    assert_eq!(of(json!({ "range": "fromCurrent" })), (3, length, length as usize - 2));
    ok(&h, "timeline.playbackRange.set", json!({ "mode": "free", "start": 2, "end": 5 }));
    assert_eq!(of(json!({ "range": "playbackRange" })), (2, 5, 4));
    assert_eq!(of(json!({ "range": "fromCurrent" })), (3, 5, 3));
    ok(&h, "timeline.currentFrame.set", json!({ "frame": 6 }));
    assert_eq!(of(json!({ "range": "fromCurrent" })), (6, 6, 1), "past the range's end: the current frame");
    // The settings name the range of a call without one.
    ok(&h, "fx.preview.options.set", json!({ "defaultRange": "playbackRange" }));
    assert_eq!(of(json!({})), (2, 5, 4));
    // A frame given takes the place of the range's.
    assert_eq!(of(json!({ "startFrame": 4 })), (4, 5, 2));
    assert_eq!(of(json!({ "endFrame": 3 })), (2, 3, 2));
    assert_eq!(of(json!({ "endFrame": 1 })), (1, 1, 1), "an end before the range's start");
    assert_eq!(of(json!({ "startFrame": 7 })), (7, 7, 1), "a start after its end");
    for (params, code, at) in [
        (json!({ "startFrame": 0 }), "fx.valueBelowMinimum", "/startFrame"),
        (json!({ "startFrame": 100_001 }), "fx.valueAboveMaximum", "/startFrame"),
        (json!({ "endFrame": 100_001 }), "fx.valueAboveMaximum", "/endFrame"),
        (json!({ "startFrame": 5, "endFrame": 4 }), "fx.valueBelowMinimum", "/endFrame"),
    ] {
        assert_eq!(refused(&h, "fx.preview.render", params.clone()), (code.into(), at.into()), "{params}");
    }
    assert_eq!(of(json!({ "startFrame": 100_000, "endFrame": 100_000 })), (100_000, 100_000, 1));
    for (frame, code) in [(0, "fx.valueBelowMinimum"), (100_001, "fx.valueAboveMaximum")] {
        assert_eq!(refused(&h, "fx.preview.frame.get", json!({ "frame": frame })), (code.into(), "/frame".into()));
    }
}

fn dry(h: &ExecutorHandle, id: &str, params: Value) -> tt_executor::Envelope {
    with(h, id, params, InvokeOptions { dry_run: true, ..Default::default() })
}

/// A size whose one picture is larger than the cache is refused, at the bound it is not; the cache keeps its budget and
/// says which frames went.
#[test]
fn the_cache_keeps_to_its_budget() {
    let h = fixture();
    ok(&h, "fx.renderer.options.set", json!({ "values": { "previewCacheMB": 50 } }));
    // 4 x 4096 x 3200 bytes are 50 MB.
    ok(&h, "project.properties.set", json!({ "cameraWidth": 4096, "cameraHeight": 3200 }));
    assert!(dry(&h, "fx.preview.render", json!({ "size": "full" })).is_ok());
    ok(&h, "project.properties.set", json!({ "cameraWidth": 4096, "cameraHeight": 3201 }));
    let e = err(&h, "fx.preview.render", json!({ "size": "full" }));
    assert_eq!((e.code.as_str(), &e.details["pointer"]), ("fx.previewSizeUnavailable", &json!("/size")));
    assert_eq!(e.details["bytes"], json!(4 * 4096 * 3201));
    assert!(dry(&h, "fx.preview.render", json!({ "size": "half" })).is_ok());

    // A picture of 12.5 MB: four fit.
    ok(&h, "project.properties.set", json!({ "cameraWidth": 2048, "cameraHeight": 1600 }));
    ok(&h, "fx.preview.options.set", json!({ "size": "full" }));
    assert_eq!(rendered(&h, json!({ "startFrame": 1, "endFrame": 4 })), 4);
    assert_eq!(status(&h)["usedPercent"], json!(100.0));
    let full = |frames: &[i64]| frames.iter().map(|f| ("full".to_owned(), *f)).collect::<Vec<_>>();
    assert_eq!(cached(&h), full(&[1, 2, 3, 4]));
    // Frame 1 is asked for again, so frame 2 is the one used least recently.
    assert!(kept(&h, 1, "full").is_some());
    let said = events(&h, || assert_eq!(rendered(&h, json!({ "startFrame": 5, "endFrame": 5 })), 1));
    assert_eq!(named(&said, "fx.preview.invalidated"), [json!({ "frames": [2] })]);
    assert_eq!(cached(&h), full(&[1, 3, 4, 5]));
    // A larger budget keeps them; back to the smaller one, and with the options' other members, nothing goes.
    ok(&h, "fx.renderer.options.set", json!({ "values": { "previewCacheMB": 200 } }));
    assert_eq!(rendered(&h, json!({ "startFrame": 2, "endFrame": 2 })), 1);
    assert_eq!(cached(&h).len(), 5);
    let said = events(&h, || {
        let smaller = json!({ "values": { "previewCacheMB": 50 } });
        assert!(dry(&h, "fx.renderer.options.set", smaller.clone()).is_ok());
        assert_eq!(cached(&h).len(), 5, "a dry run drops nothing");
        ok(&h, "fx.renderer.options.set", smaller);
    });
    assert_eq!(named(&said, "fx.preview.invalidated").len(), 1);
    assert_eq!(cached(&h).len(), 4);
}

/// Stopping: the job ends at once with what it did, announces nothing more, and what it rendered stays. A new render
/// stops the one before it.
#[test]
fn a_stopped_render_keeps_what_it_did() {
    let h = fixture();
    assert_eq!(ok(&h, "fx.preview.stop", json!({})), json!({ "stopped": false }));
    assert_eq!(rendered(&h, json!({ "startFrame": 1, "endFrame": 2 })), 2);
    h.hold_preview(true);
    let job = start(&h, json!({ "startFrame": 1, "endFrame": 9 }));
    assert!(h.wait_preview_begun(LONG));
    let s = status(&h);
    assert_eq!((&s["rendering"], &s["jobId"]), (&json!(true), &json!(job)));
    assert_eq!(ok(&h, "fx.preview.stop", json!({ "jobId": "job-0" })), json!({ "stopped": false }));
    assert_eq!(dry(&h, "fx.preview.stop", json!({})).result, Some(json!({ "stopped": true })));
    assert_eq!(status(&h)["rendering"], json!(true), "a dry run stops nothing");
    let said = events(&h, || {
        assert_eq!(ok(&h, "fx.preview.stop", json!({ "jobId": job })), json!({ "stopped": true }));
        let r = ended(&h, &job);
        assert_eq!((r.state, r.result), (JobState::Cancelled, Some(json!({ "framesRendered": 0 }))));
    });
    assert!(named(&said, "fx.preview.frameRendered").is_empty());
    assert_eq!(status(&h)["rendering"], json!(false));
    assert_eq!(cached(&h), quarter(1..=2));

    let first = start(&h, json!({ "startFrame": 3, "endFrame": 9 }));
    assert!(h.wait_preview_begun(LONG));
    let second = start(&h, json!({ "startFrame": 4, "endFrame": 5 }));
    assert_eq!(ended(&h, &first).state, JobState::Cancelled);
    assert_eq!(status(&h)["jobId"], json!(second));
    h.hold_preview(false);
    let r = ended(&h, &second);
    assert_eq!((r.state, r.result), (JobState::Succeeded, Some(json!({ "framesRendered": 2 }))));
    assert_eq!(cached(&h), quarter([1, 2, 4, 5]));
}

/// An edit during a render drops the frame being made and those before it; every frame kept afterwards shows the edit.
#[test]
fn an_edit_during_a_render_is_in_every_frame_after_it() {
    let h = snowy();
    let before = exported(&h, 2, 0.25);
    h.hold_preview(true);
    assert_eq!(cached(&h), []);
    let job = start(&h, json!({ "startFrame": 2, "endFrame": 4 }));
    assert!(h.wait_preview_begun(LONG));
    ok(&h, "element.visibility.set", json!({ "elementIds": [el("Bob")], "scope": "scene", "visible": false }));
    assert_ne!(exported(&h, 2, 0.25), before, "the edit is seen");
    h.hold_preview(false);
    assert_eq!(ended(&h, &job).result, Some(json!({ "framesRendered": 3 })), "frame 2 was begun again");
    for f in 2..=4 {
        assert_eq!(kept(&h, f, "quarter"), Some(exported(&h, f, 0.25)), "frame {f}");
    }
    // After it: the frames go, with one event, and an undo is an edit too.
    for id in ["element.visibility.set", "edit.undo"] {
        let p = if id == "edit.undo" {
            json!({})
        } else {
            json!({ "elementIds": [el("Bob")], "scope": "scene", "visible": true })
        };
        let said = events(&h, || drop(ok(&h, id, p)));
        assert_eq!(named(&said, "fx.preview.invalidated"), [json!({ "frames": "all" })], "{id}");
        assert_eq!(cached(&h), [], "{id}");
        assert_eq!(rendered(&h, json!({ "startFrame": 2, "endFrame": 2 })), 1);
    }
}

/// Another scene's frames are its own, and an edit there leaves these.
#[test]
fn a_scene_has_its_own_frames() {
    let h = fixture();
    assert_eq!(rendered(&h, json!({ "startFrame": 1, "endFrame": 2 })), 2);
    let frames = cached(&h);
    // A deleted project's frames go with it.
    ok(&h, "project.close", json!({ "onUnsaved": "discard" }));
    assert_eq!(err(&h, "fx.preview.status.get", json!({})).code, "project.none");
    let doc = tt_model::fixture::sample_document(1).unwrap();
    assert!(h.open_document(doc, None, false).is_ok());
    assert_eq!(cached(&h), []);
    assert_eq!(status(&h)["cacheUsedMB"], json!(0.0));
    assert_eq!(rendered(&h, json!({ "startFrame": 1, "endFrame": 2 })), 2);
    assert_eq!(cached(&h), frames);
}

/// A job whose project is closed ends with that as its reason.
#[test]
fn a_render_ends_with_its_project() {
    let h = fixture();
    h.hold_preview(true);
    let job = start(&h, json!({ "startFrame": 1, "endFrame": 9 }));
    assert!(h.wait_preview_begun(LONG));
    ok(&h, "project.close", json!({ "onUnsaved": "discard" }));
    let r = ended(&h, &job);
    assert_eq!((r.state, r.error.unwrap().code.as_str()), (JobState::Failed, "project.none"));
}

/// G-56 item 6: a read that began in a project closed since answers nothing of the one that is open, and takes nothing
/// from it: neither its frames nor the one being rendered.
#[test]
fn a_late_read_leaves_the_open_projects_frames() {
    let h = fixture();
    assert_eq!(rendered(&h, json!({ "startFrame": 1, "endFrame": 1, "size": "quarter" })), 1);
    h.hold_pictures(true);
    let late = {
        let h = h.clone();
        std::thread::spawn(move || run(&h, "fx.preview.frame.get", json!({ "frame": 1, "size": "quarter" })))
    };
    assert!(h.wait_pictures_held(1, LONG));
    let options = OpenOptions { path: None, read_only: false, on_unsaved: UnsavedPolicy::Discard };
    let doc = tt_model::fixture::sample_document(1).unwrap();
    assert!(h.open_document_with(doc, options, Origin::User).is_ok());
    assert_eq!(cached(&h), [], "another opening has none of them");
    assert_eq!(rendered(&h, json!({ "startFrame": 2, "endFrame": 3, "size": "quarter" })), 2);
    h.hold_preview(true);
    let job = start(&h, json!({ "startFrame": 4, "endFrame": 4, "size": "quarter" }));
    assert!(h.wait_preview_begun(LONG));
    h.let_one_picture();
    // Read again for the open project (G-46 item 4), which has not rendered frame 1.
    assert!(h.wait_pictures_held(1, LONG));
    h.hold_pictures(false);
    assert_eq!(late.join().unwrap().result.unwrap()["cached"], json!(false));
    assert_eq!(cached(&h), quarter(2..=3));
    h.hold_preview(false);
    assert_eq!(ended(&h, &job).state, JobState::Succeeded);
    assert_eq!(cached(&h), quarter(2..=4));
}

#[test]
fn the_settings_and_the_panel_are_the_kernels() {
    let h = fixture();
    let defaults = json!({ "size": "quarter", "followCurrentFrame": true, "defaultRange": "single" });
    assert_eq!(ok(&h, "fx.preview.options.get", json!({})), defaults);
    let now = json!({ "size": "half", "followCurrentFrame": false, "defaultRange": "fromCurrent" });
    assert_eq!(ok(&h, "fx.preview.options.set", now.clone()), now);
    assert_eq!(ok(&h, "fx.preview.options.get", json!({})), now);
    assert_eq!(ok(&h, "fx.preview.options.set", json!({ "size": "full" }))["defaultRange"], "fromCurrent");
    let r = ok(&h, "fx.preview.frame.get", json!({}));
    let camera = ok(&h, "project.properties.get", json!({}));
    assert_eq!((&r["width"], &r["height"]), (&camera["cameraWidth"], &camera["cameraHeight"]), "the size asked for");

    let shown = || {
        let panels = ok(&h, "window.panel.list", json!({}));
        let of = |p: &&Value| p["panelId"] == "effectPreview";
        panels.as_array().unwrap().iter().find(of).expect("a panel of the window")["visible"] == true
    };
    assert!(!shown());
    assert_eq!(ok(&h, "fx.preview.open", json!({})), json!({ "panelId": "effectPreview" }));
    assert!(shown());
    assert_eq!(ok(&h, "fx.preview.close", json!({})), json!({}));
    assert!(!shown());
}

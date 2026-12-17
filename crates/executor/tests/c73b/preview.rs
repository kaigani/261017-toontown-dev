//! What the Effect preview panel reads (design note 7 §8): the kept pictures unencoded, the job's step and whether a
//! stopped one has ended, the sizes in pixels, and the notice of changed settings.

use std::time::Duration;

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, KeptPicture, KeptRequest};

use crate::common::*;
use crate::support::squares;

const LONG: Duration = Duration::from_secs(120);

fn kept(h: &ExecutorHandle, frame: i64, size: &str) -> Result<KeptPicture, tt_registry::CommandError> {
    let request: KeptRequest = serde_json::from_value(json!({ "frame": frame, "size": size })).unwrap();
    h.preview_picture(request)
}

fn status(h: &ExecutorHandle) -> Value {
    ok(h, "fx.preview.status.get", json!({}))
}

fn start(h: &ExecutorHandle, params: Value) -> String {
    ok(h, "fx.preview.render", params)["jobId"].as_str().unwrap().to_owned()
}

/// The panel's picture is the one an agent reads, pixel for pixel, in each size; a frame that is not kept is named with
/// the size it would have, and nothing is rendered for it.
#[test]
fn the_panels_picture_is_the_agents() {
    let h = squares();
    let job = start(&h, json!({ "startFrame": 1, "endFrame": 2, "size": "quarter" }));
    h.jobs().wait(&job, LONG).unwrap();
    for frame in [1, 2] {
        let p = kept(&h, frame, "quarter").unwrap();
        let r = ok(&h, "fx.preview.frame.get", json!({ "frame": frame, "size": "quarter" }));
        let png = tt_persist::b64::decode(r["png"].as_str().unwrap()).unwrap();
        let (w, ht, px) = tt_render::decode_png(&png, 8192).unwrap();
        assert_eq!((p.width, p.height), (u32::from(w), u32::from(ht)));
        assert!(**p.pixels.as_ref().unwrap() == px, "frame {frame}");
        let bytes = p.to_bytes(7);
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let rev = ok(&h, "doc.state.get", json!({}))["documentRev"].as_u64().unwrap();
        assert_eq!((&bytes[..4], word(4), word(8), word(12)), (b"TTPX".as_slice(), 1, 7, 0));
        assert_eq!(u64::from_le_bytes(bytes[16..24].try_into().unwrap()), rev);
        assert_eq!([24, 28, 32, 36].map(word), [frame as u32, p.width, p.height, 1]);
        assert!(bytes[40..] == px[..]);
    }
    let none = kept(&h, 3, "half").unwrap();
    assert!(none.pixels.is_none());
    let bytes = none.to_bytes(7);
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!((bytes.len(), [24, 28, 32, 36].map(word)), (40, [3, none.width, none.height, 2]));
    assert_eq!(status(&h)["cachedFrames"].as_array().unwrap().len(), 2, "nothing was rendered for it");
    // An edit drops the scene's pictures, so the panel's is never an old one.
    ok(&h, "element.rename", json!({ "elementId": crate::support::el("Top"), "name": "Peak" }));
    assert!(kept(&h, 1, "quarter").unwrap().pixels.is_some(), "a name is not seen");
    crate::support::place(&h, "Peak", 1.0, 0.0, 0.0, 0.0);
    assert!(kept(&h, 1, "quarter").unwrap().pixels.is_none());
}

#[test]
fn a_frame_past_its_range_and_a_request_of_another_form_are_refused() {
    let h = squares();
    for (frame, code) in [(0, "fx.valueBelowMinimum"), (-5, "fx.valueBelowMinimum"), (100_001, "fx.valueAboveMaximum")]
    {
        assert_eq!(kept(&h, frame, "quarter").unwrap_err().code, code, "{frame}");
    }
    assert!(kept(&h, 1, "quarter").is_ok());
    assert!(kept(&h, 100_000, "full").is_ok());
    for bad in [
        json!({ "frame": 1 }),
        json!({ "frame": 1, "size": "eighth" }),
        json!({ "frame": 1.5, "size": "half" }),
        json!({ "frame": 1, "size": "half", "more": 1 }),
    ] {
        assert!(serde_json::from_value::<KeptRequest>(bad.clone()).is_err(), "{bad}");
    }
    ok(&h, "project.close", json!({ "onUnsaved": "discard" }));
    assert_eq!(kept(&h, 1, "quarter").unwrap_err().code, "project.none");
}

/// The sizes are the camera's, and one whose picture cannot be made or kept is not among them.
#[test]
fn the_sizes_are_the_cameras_in_pixels() {
    let h = squares();
    let sizes = |h: &ExecutorHandle| -> Vec<(String, u64, u64)> {
        let s = status(h);
        s["sizes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (p["size"].as_str().unwrap().to_owned(), p["width"].as_u64().unwrap(), p["height"].as_u64().unwrap())
            })
            .collect()
    };
    let of = |names: &[&str]| -> Vec<(String, u64, u64)> {
        names
            .iter()
            .map(|s| {
                let p = kept(&h, 1, s).unwrap();
                ((*s).to_owned(), u64::from(p.width), u64::from(p.height))
            })
            .collect()
    };
    assert_eq!(sizes(&h), of(&["quarter", "half", "full"]));
    ok(&h, "project.properties.set", json!({ "cameraWidth": 4096, "cameraHeight": 4096 }));
    assert_eq!(sizes(&h)[2], ("full".to_owned(), 4096, 4096));
    // 64 MB a picture: the smallest cache cannot hold one.
    ok(&h, "fx.renderer.options.set", json!({ "values": { "previewCacheMB": 50 } }));
    assert_eq!(sizes(&h), of(&["quarter", "half"]));
    let e = kept(&h, 1, "full").unwrap_err();
    assert_eq!(e.code, "fx.previewSizeUnavailable");
    assert_eq!(e.code, err(&h, "fx.preview.render", json!({ "size": "full" })).code);
}

/// What the button says: the job's step while it renders, that it is stopping until it has ended, then nothing.
#[test]
fn the_status_tells_the_step_and_a_stop_that_is_not_over() {
    let h = squares();
    let idle = status(&h);
    assert_eq!((&idle["rendering"], &idle["stopping"]), (&json!(false), &json!(false)));
    assert_eq!((idle.get("step"), idle.get("progress"), idle.get("jobId")), (None, None, None));
    h.hold_preview(true);
    let job = start(&h, json!({ "startFrame": 1, "endFrame": 4, "size": "quarter" }));
    let began = std::time::Instant::now();
    let s = loop {
        let s = status(&h);
        if s.get("step").is_some() || began.elapsed() > LONG {
            break s;
        }
        std::thread::yield_now();
    };
    assert_eq!((&s["rendering"], &s["stopping"], &s["jobId"]), (&json!(true), &json!(false), &json!(job)));
    assert_eq!((&s["step"], &s["progress"]), (&json!("frame 1 of 4"), &json!(0.0)));
    // A job list gives this only to the session that started the job; the status gives it to all.
    assert_eq!(ok(&h, "fx.preview.stop", json!({}))["stopped"], json!(true));
    let (r, late) = h.jobs().wait(&job, LONG).unwrap();
    assert!(!late, "{r:?}");
    let s = status(&h);
    assert_eq!((&s["rendering"], &s["stopping"], s.get("jobId")), (&json!(false), &json!(false), None));
    h.hold_preview(false);

    // A job that takes its time after the stop: it renders no more, and the panel does not offer a new render yet.
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let slow = h.jobs().submit("fx.preview.render", "user", move |_| Ok(json!(wait.recv().is_ok()))).unwrap();
    assert_eq!(status(&h)["jobId"], json!(slow));
    assert_eq!(ok(&h, "fx.preview.stop", json!({}))["stopped"], json!(true));
    let s = status(&h);
    assert_eq!((&s["rendering"], &s["stopping"], s.get("step")), (&json!(false), &json!(true), None));
    go.send(()).unwrap();
    h.jobs().wait(&slow, LONG).unwrap();
    assert_eq!(status(&h)["stopping"], json!(false));
}

/// Closing the panel stops no render (G-58, condition 9): its job goes on, the list of jobs shows it, and its frames are
/// kept for the next opening.
#[test]
fn a_render_goes_on_when_the_panel_is_closed() {
    let h = squares();
    ok(&h, "fx.preview.open", json!({}));
    h.hold_preview(true);
    let job = start(&h, json!({ "startFrame": 1, "endFrame": 3, "size": "quarter" }));
    ok(&h, "fx.preview.close", json!({}));
    let s = status(&h);
    assert_eq!((&s["rendering"], &s["stopping"], &s["jobId"]), (&json!(true), &json!(false), &json!(job)));
    let jobs = ok(&h, "job.list", json!({}));
    assert!(jobs.to_string().contains(&job), "the jobs: {jobs}");
    h.hold_preview(false);
    let (r, late) = h.jobs().wait(&job, LONG).unwrap();
    assert!(!late, "{r:?}");
    for frame in 1..=3 {
        assert!(kept(&h, frame, "quarter").is_ok(), "frame {frame} is kept");
    }
}

/// A change by any caller is told to the window once; one that changes nothing is not told. The declared events do not
/// say it, so an agent is sent nothing it has no name for (the server sends no notice of the shell).
#[test]
fn a_change_of_the_settings_is_told_once() {
    let h = squares();
    let rx = h.subscribe();
    let told =
        || -> Vec<Value> { rx.try_iter().filter(|e| e.name == "shell.effectPreview").map(|e| e.payload).collect() };
    let now = ok(&h, "fx.preview.options.set", json!({ "size": "half", "followCurrentFrame": false }));
    assert_eq!(told(), std::slice::from_ref(&now));
    assert_eq!(now, json!({ "size": "half", "followCurrentFrame": false, "defaultRange": "single" }));
    ok(&h, "fx.preview.options.set", json!({ "size": "half" }));
    ok(&h, "fx.preview.options.set", json!({}));
    assert_eq!(told(), [] as [Value; 0]);
    let agent = with(
        &h,
        "fx.preview.options.set",
        json!({ "defaultRange": "fromCurrent" }),
        tt_executor::InvokeOptions::default(),
    );
    assert!(agent.error.is_none(), "{:?}", agent.error);
    assert_eq!(told().len(), 1);
}

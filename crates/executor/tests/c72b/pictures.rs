//! Pictures are made off the document thread (ruling G-31, question Q15; design note 5 §7.7): other callers are
//! answered while one is made, and the watchdog, the cancellation, the refusals and the pixels are as they were.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tt_executor::{Envelope, ExecutorConfig, ExecutorHandle, Invocation, OpenOptions, Origin, UnsavedPolicy};

use crate::c33_support::{clear, solids, square};
use crate::common::*;
use crate::support::*;

const LONG: Duration = Duration::from_secs(20);

fn line_art() -> String {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = root.parent().and_then(|p| p.parent()).unwrap();
    repo.join("tests/fixtures/vectorize/e2-lineart.png").to_string_lossy().into_owned()
}

/// One call of each command whose picture is made off the document thread.
fn pictures(h: &ExecutorHandle) -> Vec<(&'static str, Value)> {
    let low = get(h, &el("Low"))["id"].as_str().unwrap().to_owned();
    let d = crate::c33_support::drawing_at(h, &low, 1);
    vec![
        ("render.frame.run", json!({ "frame": 1, "scale": 0.1 })),
        ("render.frame.run", json!({ "frame": 1, "scale": 0.1, "composition": "xsheet" })),
        ("render.frame.run", json!({ "composition": "element", "drawingId": d, "width": 64 })),
        ("render.frame.run", json!({ "frame": 1, "width": 64, "format": "jpeg" })),
        ("inspect.contactSheet.render", json!({ "frames": [1, 2], "cellWidth": 40 })),
        ("draw.drawing.render", json!({ "drawingId": d, "width": 64, "showSelection": true, "showStrokes": true })),
        ("draw.vectorize.preview", json!({ "file": line_art(), "width": 64 })),
        ("element.drawing.list", json!({ "elementId": low, "thumbnails": 32 })),
        ("xsheet.exposures.get", json!({ "elementIds": [low], "include": ["notes", "thumbnails"] })),
        ("doc.object.get", json!({ "refs": [d, low], "include": ["derived"] })),
        ("inspect.hitTest", json!({ "space": "camera", "point": { "x": 0, "y": 0 }, "frame": 1 })),
        ("colour.palette.get", json!({ "paletteId": "palette:\"Main\"", "thumbnails": true, "thumbnailSize": 16 })),
        (
            "colour.swatch.get",
            json!({ "colourId": "palette:\"Main\"/swatch:\"Sky\"", "thumbnail": true, "thumbnailSize": 16 }),
        ),
    ]
}

/// A picture's answer without its time.
fn picture(mut v: Value) -> Value {
    if let Some(m) = v.as_object_mut() {
        m.remove("renderMs");
    }
    v
}

fn call(h: &ExecutorHandle, command: &str, params: &Value) -> std::thread::JoinHandle<Envelope> {
    let (h, inv) = (h.clone(), Invocation::user(command, params.clone()));
    std::thread::spawn(move || h.invoke(inv))
}

/// While a picture is being made, a query and an edit of other callers are answered; the picture is of the document as
/// it was asked for and says its revision.
#[test]
fn others_are_answered_while_a_picture_is_made() {
    let h = squares();
    for (i, (command, params)) in pictures(&h).into_iter().enumerate() {
        let before = picture(ok(&h, command, params.clone()));
        let rev_before = rev(&h);
        h.hold_pictures(true);
        let making = call(&h, command, &params);
        assert!(h.wait_pictures_held(1, LONG), "{command}: its picture is not made off the document thread");
        let t = Instant::now();
        ok(&h, "doc.state.get", json!({}));
        ok(&h, "element.visibility.set", json!({ "elementIds": [el("Top")], "scope": "scene", "visible": i % 2 == 1 }));
        let took = t.elapsed();
        // The picture is still held: the two answers did not wait for it, whatever the machine.
        assert!(!making.is_finished(), "{command}");
        if std::env::var("TT_BUDGET_RECEIPT").is_ok_and(|v| v == "1") {
            assert!(took < Duration::from_millis(100), "{command}: a query and an edit took {took:?}");
        }
        h.hold_pictures(false);
        let env = making.join().unwrap();
        assert!(env.is_ok(), "{command}: {env:?}");
        assert_eq!(picture(env.result.unwrap()), before, "{command}: the picture is of the document asked for");
        assert!(rev(&h) > rev_before && env.document_rev == Some(rev(&h)));
        if let Some(r) = before.get("documentRevision") {
            assert_eq!(r, rev_before, "{command}");
        }
    }
}

/// The same parameters answer the same picture, or the same refusal, whether the call goes through the handle or runs in
/// place as a step of a batch.
#[test]
fn a_batch_step_and_a_call_agree() {
    let h = squares();
    let mut calls = pictures(&h);
    calls.extend([
        ("render.frame.run", json!({ "frame": 1, "scale": 99.0 })),
        ("render.frame.run", json!({ "frame": 0 })),
        ("render.frame.run", json!({ "output": "file" })),
        ("render.frame.run", json!({ "output": "file", "path": "relative.png" })),
        ("render.frame.run", json!({ "width": 8192, "height": 8192 })),
        ("render.frame.run", json!({ "composition": "element" })),
        ("render.frame.run", json!({ "composition": "element", "elementIds": ["nobody"] })),
        ("render.frame.run", json!({ "sceneId": "nowhere" })),
        ("inspect.contactSheet.render", json!({ "frames": [] })),
        ("inspect.contactSheet.render", json!({ "frames": [1], "cellWidth": 2048, "include": ["nobody"] })),
        ("draw.drawing.render", json!({ "width": 0 })),
        ("draw.drawing.render", json!({ "width": 64, "drawingId": "nothing" })),
        ("draw.vectorize.preview", json!({ "file": "Z:/nothing here.png" })),
        ("draw.vectorize.preview", json!({})),
        ("element.drawing.list", json!({ "elementId": "nobody", "thumbnails": 32 })),
        ("element.drawing.list", json!({ "elementId": el("Low"), "thumbnails": 8 })),
        ("xsheet.exposures.get", json!({ "from": 9, "to": 2, "include": ["thumbnails"] })),
        ("doc.object.get", json!({ "include": ["derived"] })),
        ("colour.palette.get", json!({ "paletteId": "none", "thumbnails": true })),
        ("colour.swatch.get", json!({ "colourId": "none", "thumbnail": true })),
        ("draw.vectorize.preview", json!({ "file": line_art(), "width": 4097 })),
    ]);
    for (command, params) in calls {
        let direct = run(&h, command, params.clone());
        let all = batch(&h, json!({ "label": "A picture", "steps": [{ "id": command, "params": params }] }));
        let step = all.steps.as_ref().and_then(|s| s.first()).cloned().unwrap_or(all);
        assert_eq!(direct.error, step.error, "{command} {params}");
        assert_eq!(direct.result.map(picture), step.result.map(picture), "{command} {params}");
        assert_eq!(direct.warnings, step.warnings, "{command} {params}");
    }
}

/// A caller that cancels is answered at once, the work stops, and nothing is remembered under its `requestId`.
#[test]
fn a_cancelled_picture_is_answered_at_once_and_not_remembered() {
    let h = squares();
    for (command, params) in pictures(&h) {
        h.hold_pictures(true);
        let mut inv = Invocation::user(command, params);
        inv.options.request_id = Some(format!("cancelled {command} {}", inv.params));
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let (handle, asked, flag) = (h.clone(), inv.clone(), cancel.clone());
        let making = std::thread::spawn(move || handle.invoke_served_until(asked, &|| flag.load(Ordering::Acquire)).0);
        assert!(h.wait_pictures_held(1, LONG), "{command}");
        cancel.store(true, Ordering::Release);
        // Still held: the answer does not wait for the work.
        let env = making.join().unwrap();
        let e = env.error.unwrap();
        assert_eq!((e.code.as_str(), &e.details["reason"]), ("command.timeout", &json!("cancelled")), "{command}");
        assert!(e.hint.as_deref().is_some_and(|t| t.contains("cancelled the request")), "{e:?}");
        h.hold_pictures(false);
        let (again, cached) = h.invoke_served(inv);
        assert!(again.is_ok() && !cached, "{command}: {again:?}");
    }
}

/// The watchdog answers at the call's budget; the engine and the next picture go on.
#[test]
fn the_watchdog_answers_at_the_budget() {
    let h = fixture_with(ExecutorConfig { budget: Duration::from_millis(1500) });
    let params = json!({ "frame": 1, "scale": 0.05 });
    ok(&h, "render.frame.run", params.clone());
    h.hold_pictures(true);
    let t = Instant::now();
    let env = run(&h, "render.frame.run", params.clone());
    let e = env.error.unwrap();
    assert_eq!((e.code.as_str(), &e.details["budgetMs"]), ("command.timeout", &json!(1500)), "{e:?}");
    assert!(t.elapsed() >= Duration::from_millis(1500));
    ok(&h, "doc.state.get", json!({}));
    h.hold_pictures(false);
    ok(&h, "render.frame.run", params);
}

/// At most two large pictures are made at once; a third waits for one, and its waiting can be cancelled. A list's small
/// pictures do not wait for them.
#[test]
fn a_third_picture_waits_for_one_of_two() {
    let h = squares();
    let params = json!({ "frame": 1, "scale": 0.1 });
    h.hold_pictures(true);
    let two: Vec<_> = (0..2).map(|_| call(&h, "render.frame.run", &params)).collect();
    assert!(h.wait_pictures_held(2, LONG));
    let third = call(&h, "render.frame.run", &params);
    assert!(!h.wait_pictures_held(3, Duration::from_millis(200)), "a third picture began");
    let env = h.invoke_served_until(Invocation::user("render.frame.run", params), &|| true).0;
    assert_eq!(env.error.unwrap().details["reason"], "cancelled");
    ok(&h, "doc.state.get", json!({}));
    let list = call(&h, "element.drawing.list", &json!({ "elementId": el("Low"), "thumbnails": 32 }));
    assert!(h.wait_pictures_held(3, LONG), "a list waits for two frames");
    h.hold_pictures(false);
    assert!(list.join().unwrap().is_ok());
    for made in two.into_iter().chain([third]) {
        let env = made.join().unwrap();
        assert!(env.is_ok(), "{env:?}");
    }
}

/// A retry with the same `requestId` is answered from memory, its picture not made again.
#[test]
fn a_retry_makes_no_second_picture() {
    let h = squares();
    let mut inv = Invocation::user("render.frame.run", json!({ "frame": 1, "scale": 0.1 }));
    inv.options.request_id = Some("once".to_owned());
    let (first, cached) = h.invoke_served(inv.clone());
    assert!(first.is_ok() && !cached);
    h.hold_pictures(true);
    let (second, cached) = h.invoke_served(inv);
    assert!(cached && second == first);
    h.hold_pictures(false);
}

/// A panic in the work is the handler's (ruling E-29): the call answers `internal`, the engine goes on.
#[test]
fn a_panic_in_the_work_is_contained() {
    let h = squares();
    h.panic_next_picture();
    let params = json!({ "frame": 1, "scale": 0.1 });
    let e = run(&h, "render.frame.run", params.clone()).error.unwrap();
    assert_eq!((e.code.as_str(), &e.details["reason"]), ("internal", &json!("handlerPanicked")), "{e:?}");
    assert_eq!(h.caught_panics().unwrap(), 1);
    ok(&h, "render.frame.run", params);
    assert!(!h.degraded());
}

/// A picture of a project closed meanwhile is not answered for the next one's. The next one's is made as the first was
/// (ruling G-46 item 4): while it is held at the gate the document thread answers another caller.
#[test]
fn a_picture_of_another_project_is_made_again() {
    let h = squares();
    let params = json!({ "frame": 1, "width": 96 });
    let other = |name: &str| {
        let next = fixture();
        clear(&next);
        square(&next, name, 90.0, &solids(&next, 1)[0].0);
        let doc = next.snapshot().unwrap().unwrap();
        let discard = OpenOptions { path: None, read_only: false, on_unsaved: UnsavedPolicy::Discard };
        assert!(h.open_document_with(doc, discard, Origin::User).is_ok());
    };
    h.hold_pictures(true);
    let mut inv = Invocation::user("render.frame.run", params.clone());
    inv.options.request_id = Some("over two projects".to_owned());
    let (handle, again) = (h.clone(), inv.clone());
    let making = std::thread::spawn(move || handle.invoke(inv));
    assert!(h.wait_pictures_held(1, LONG));
    for name in ["Other", "Third"] {
        other(name);
        h.let_one_picture();
        assert!(h.wait_pictures_held(1, LONG), "{name}: its picture is made off the document thread");
        let t = Instant::now();
        ok(&h, "doc.state.get", json!({}));
        assert!(t.elapsed() < Duration::from_secs(5), "{name}: {:?}", t.elapsed());
        assert!(!making.is_finished(), "{name}");
    }
    h.hold_pictures(false);
    let env = making.join().unwrap();
    let now = ok(&h, "render.frame.run", params);
    assert_eq!(picture(env.result.clone().unwrap()), picture(now));
    // One call to its caller, remembered once.
    assert_eq!(h.invoke_served(again), (env, true));
}

/// Made again within the call's one budget: the watchdog counts from the call.
#[test]
fn a_picture_made_again_has_no_second_budget() {
    let h = fixture_with(ExecutorConfig { budget: Duration::from_millis(1500) });
    let params = json!({ "frame": 1, "scale": 0.05 });
    h.hold_pictures(true);
    let t = Instant::now();
    let making = call(&h, "render.frame.run", &params);
    assert!(h.wait_pictures_held(1, LONG));
    let doc = fixture().snapshot().unwrap().unwrap();
    let discard = OpenOptions { path: None, read_only: false, on_unsaved: UnsavedPolicy::Discard };
    assert!(h.open_document_with(doc, discard, Origin::User).is_ok());
    h.let_one_picture();
    let e = making.join().unwrap().error.unwrap();
    assert_eq!(e.code, "command.timeout", "{e:?}");
    let took = t.elapsed();
    assert!(took >= Duration::from_millis(1500) && took < Duration::from_millis(2900), "{took:?}");
    h.hold_pictures(false);
}

//! Ruling G-47 item 1 (finding C72B-R1L-01; `docs/canvas-format.md` §24.8): the number of a project's opening, which a
//! canvas orders its answers by, and why no revision and no id can stand for it.

use std::path::Path;

use serde_json::json;
use tt_executor::ExecutorHandle;
use tt_executor::canvas::PayloadOptions;

use crate::c13_support::{job_ok, spawn, tmp};
use crate::c33_support::drawing_at;
use crate::common::*;
use crate::support::*;

const VIEWS: [&str; 4] = ["cameraView", "drawingView", "topView", "sideView"];

/// An executor with its own user folders and the sample project open, as `fixture` has it.
fn opened(dir: &Path) -> ExecutorHandle {
    let h = spawn(dir);
    let env = h.open_document(tt_model::fixture::sample_document(1).unwrap(), None, false);
    assert!(env.is_ok(), "{env:?}");
    h
}

/// The opening and the revision every view's answer carries.
fn stamps(h: &ExecutorHandle) -> (u64, u64) {
    let all = VIEWS.map(|v| {
        let s = h.canvas_scene(v).unwrap();
        (s.opening, s.document_rev)
    });
    assert_eq!(all, [all[0]; 4], "each view tells the same");
    all[0]
}

/// A drawing called Other with one square, made in the same steps whatever its size.
fn other(h: &ExecutorHandle, half: f64) -> String {
    let id = ok(h, "element.create", json!({ "type": "drawing", "name": "Other", "sceneId": INTRO }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        h,
        "draw.rectangle.add",
        json!({ "elementId": id, "frame": 1, "from": {"x": -half, "y": -half}, "to": {"x": half, "y": half}, "layer": "new" }),
    );
    drawing_at(h, &id, 1)
}

/// The finding's steps: saved, changed, saved elsewhere, the first opened again. Then the same steps with another square:
/// the same drawing, at the same revision of it and of the project, with another picture. The opening alone tells them apart.
#[test]
fn a_file_opened_again_is_another_opening_at_revisions_and_ids_seen_before() {
    let dir = tmp();
    let h = opened(&dir);
    let [a, b] = ["A.animpkg", "B.animpkg"].map(|n| dir.join(n).to_string_lossy().into_owned());
    job_ok(&h, "project.saveAs", json!({ "path": a }));
    let (first, saved_at) = stamps(&h);
    let d = other(&h, 40.0);
    let was = h.canvas_drawing(Some(&d), 1, 0, PayloadOptions::default()).unwrap();
    job_ok(&h, "project.saveAs", json!({ "path": b }));
    let (still, changed_at) = stamps(&h);
    assert_eq!(still, first, "a save opens nothing");
    assert!(changed_at > saved_at);

    job_ok(&h, "project.open", json!({ "path": a }));
    let (second, at) = stamps(&h);
    assert!(second > first, "{second} after {first}");
    assert_eq!(at, saved_at, "the file's own revision, below the one shown before");
    assert_eq!(other(&h, 90.0), d, "the same steps at the same revision make the same id");
    let now = h.canvas_drawing(Some(&d), 1, 0, PayloadOptions::default()).unwrap();
    assert_eq!(now.rev, was.rev, "at the same revision");
    assert_ne!(now.bytes, was.bytes, "with another picture");
    assert_eq!(stamps(&h).0, second);

    ok(&h, "project.close", json!({ "onUnsaved": "discard" }));
    job_ok(&h, "project.open", json!({ "path": b }));
    assert!(stamps(&h).0 > second);
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}

/// A new project in place of the one open, and a checkpoint restored: the first is another opening, the second is the
/// same one at a higher revision.
#[test]
fn a_new_project_is_another_opening_and_a_restored_checkpoint_is_not() {
    let dir = tmp();
    let h = opened(&dir);
    let (first, before) = stamps(&h);
    ok(&h, "checkpoint.create", json!({ "name": "before" }));
    other(&h, 40.0);
    let (_, changed) = stamps(&h);
    ok(&h, "checkpoint.restore", json!({ "name": "before" }));
    let (opening, restored) = stamps(&h);
    assert_eq!(opening, first);
    assert!(before < changed && changed < restored, "{before} {changed} {restored}");
    ok(&h, "project.create", json!({ "name": "Next", "onUnsaved": "discard" }));
    let (next, _) = stamps(&h);
    assert!(next > first);
    drop(h);
    let _ = std::fs::remove_dir_all(dir);
}

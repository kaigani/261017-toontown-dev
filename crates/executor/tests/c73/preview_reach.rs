//! Which commits drop the preview's frames (design note §10; ruling G-31 condition 10): the list of those that keep
//! them, and every implemented command's example, both ways.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Invocation};

use crate::c73a_preview::{exported, kept, rendered};
use crate::common::*;
use crate::examples::{agent_placeholders, clipboard_for, map_tmp, prepared, prepared_with_files, with_files};
use crate::support::*;

const FRAMES: [i64; 2] = [1, 7];

type Pictures = Vec<Option<(u16, u16, Vec<u8>)>>;

/// Both frames rendered, as they are.
fn pictures(h: &ExecutorHandle) -> Pictures {
    for f in FRAMES {
        rendered(h, json!({ "startFrame": f, "endFrame": f, "size": "quarter" }));
    }
    held(h)
}

fn held(h: &ExecutorHandle) -> Pictures {
    FRAMES.iter().map(|f| kept(h, *f, "quarter")).collect()
}

/// What each frame is when it is rendered now.
fn fresh(h: &ExecutorHandle) -> Pictures {
    FRAMES.iter().map(|f| Some(exported(h, *f, 0.25))).collect()
}

/// The changes that reach no picture keep the frames, undone and done again too, and a fresh render agrees.
#[test]
fn what_no_renderer_reads_keeps_the_frames() {
    let h = fixture();
    let bob = el("Bob");
    let palette = ok(&h, "colour.palette.list", json!({}))["palettes"][0]["id"].clone();
    let swatch = ok(&h, "colour.swatch.list", json!({ "paletteId": palette }))["swatches"][0]["colourId"].clone();
    let was = pictures(&h);
    assert!(was.iter().all(Option::is_some));
    let mut checked = 0;
    for (id, params) in [
        ("element.rename", json!({ "elementId": bob, "name": "Robert" })),
        ("element.note.set", json!({ "elementId": el("Robert"), "text": "a note" })),
        ("element.lock.set", json!({ "elementIds": [el("Robert")], "locked": true })),
        ("element.lock.set", json!({ "elementIds": [el("Robert")], "locked": false })),
        ("element.colour.set", json!({ "elementIds": [el("Robert")], "marker": "#336699" })),
        ("colour.palette.rename", json!({ "paletteId": palette, "name": "Paints" })),
        ("colour.swatch.set", json!({ "colourId": swatch, "name": "Sea" })),
        ("doc.object.patch", json!({ "targets": [INTRO], "props": { "meta": { "shot": 4 } } })),
    ] {
        for step in [Some((id, params.clone())), Some(("edit.undo", json!({}))), Some(("edit.redo", json!({})))]
            .into_iter()
            .flatten()
        {
            let said = events(&h, || drop(ok(&h, step.0, step.1)));
            assert!(!named(&said, "doc.changed").is_empty(), "{id}: {} commits", step.0);
            assert!(named(&said, "fx.preview.invalidated").is_empty(), "{id}, {}", step.0);
            assert_eq!(held(&h), was, "{id}, {}", step.0);
        }
        assert_eq!(fresh(&h), was, "{id}");
        checked += 1;
    }
    assert_eq!(checked, 8);
}

/// Every implemented command that commits, run on its example: its frames went, or they are what a fresh render gives.
#[test]
fn every_command_drops_the_frames_or_leaves_them_true() {
    let registry = tt_executor::registry().unwrap();
    let (mut dropped, mut left, mut wrong, mut ended) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for e in registry.entries() {
        let Some(c) = e.command else { continue };
        let commits = !matches!(e.spec.kind, tt_registry::Kind::Query | tt_registry::Kind::Event);
        if !commits || matches!(e.status(), tt_registry::Status::NotImplemented { .. }) {
            continue;
        }
        // These open or end projects, sessions and jobs: there is no frame of the same document after them.
        if ["project.open", "project.create", "project.close", "project.backup.open", "project.recovery.open", "job."]
            .iter()
            .any(|p| e.id().starts_with(p))
        {
            continue;
        }
        for ex in c.decl.examples {
            let dir = std::env::temp_dir().join(format!("tt-c73-{}", tt_persist::fsx::random_token(6)));
            let files = with_files(e.id());
            let h = if files {
                std::fs::create_dir_all(&dir).unwrap();
                prepared_with_files(e.id(), &dir)
            } else {
                prepared()
            };
            clipboard_for(&h, e.id());
            let mut params: Value = serde_json::from_str(ex.params).unwrap();
            if files {
                map_tmp(&mut params, &dir);
            }
            if e.id().starts_with("agent.") {
                agent_placeholders(&h, &dir, &mut params);
            }
            let was = pictures(&h);
            let from = rev(&h);
            let env = h.invoke(Invocation::user(e.id(), params));
            if let Some(job) = env.result.as_ref().and_then(|r| r.get("jobId")).and_then(Value::as_str) {
                let _ = h.jobs().wait(job, std::time::Duration::from_secs(60));
            }
            let name = format!("{} `{}`", e.id(), ex.title);
            // Another scene, another agent's project or none: the frames of this one are not to be asked for.
            if run(&h, "fx.preview.status.get", json!({})).error.is_some() {
                ended.push(name);
                continue;
            }
            let now = held(&h);
            if rev(&h) != from || now != was {
                if now.iter().all(Option::is_none) {
                    dropped.push(name);
                } else if now == was && fresh(&h) == was {
                    left.push(name);
                } else {
                    wrong.push(name);
                }
            }
            drop(h);
            if files {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    println!("no project after: {ended:?}");
    println!("{} drop the frames, {} leave them:\n{}", dropped.len(), left.len(), left.join("\n"));
    assert!(wrong.is_empty(), "frames left that a fresh render does not give:\n{}", wrong.join("\n"));
    assert!(dropped.len() > 200, "{} commands that commit", dropped.len());
    assert!(!left.is_empty());
}

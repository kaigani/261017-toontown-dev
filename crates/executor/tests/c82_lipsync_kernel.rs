//! M8 C8.2a: the lip-sync commands that need no detection (07 §10.2-§10.10, §15.2; design note 4,
//! `reviews/M8-design-lipsync-kernel.md`). The sample's `Dialogue` holds one placement at frames 1-8 whose detected
//! track reads `XABBCDEX` (frames 3-4 manual, frame 1 labelled `rest`), made for its timing at 23.976 fps. Its stored
//! mapping onto `Bob` maps A to drawing `2`, X to drawing `10` and every other shape to nothing, with auto re-apply on.
//! Bob's cells: `1` at 1-6, blank at 7-8, `2` at 9-20, `1` at 21-44; its bank holds `1`, `2` (shape A) and `10`
//! (shape X).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const SOUND: &str = "scene:\"Intro\"/element:\"Dialogue\"";
const P1: &str = "scene:\"Intro\"/element:\"Dialogue\"/placement:#1";
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const D1: &str = "dr_01K742SG0KKMCAP9X1E6Z5P4SW";
const D2: &str = "dr_01K742SG0M5J3BAJSW8241WA87";
const D10: &str = "dr_01K742SG0NG5HTFZRD7238FZXJ";
const INITIAL: &str = "1x6 .x2 2x12 1x24";

/// Run-length cells of an element: `1x6 .x2 2x12 1x24`.
fn runs(h: &ExecutorHandle, element: &str) -> String {
    get(h, element)["exposure"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let label = r[0].as_str().map_or(".".to_owned(), |d| get(h, d)["name"].as_str().unwrap().to_owned());
            format!("{label}x{}", r[1])
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn placement(h: &ExecutorHandle) -> Value {
    ok(h, "doc.object.get", json!({ "ref": SOUND, "depth": -1 }))["object"]["placements"][0].clone()
}

fn mouths(h: &ExecutorHandle) -> Value {
    placement(h)["mouthTrack"]["mouths"].clone()
}

fn id_of(h: &ExecutorHandle, r: &str) -> String {
    ok(h, "doc.object.resolve", json!({ "refs": [r] }))["items"][0]["id"].as_str().unwrap().to_owned()
}

fn names(rx: &std::sync::mpsc::Receiver<tt_executor::Event>) -> Vec<(String, Value)> {
    rx.try_iter()
        .filter(|e| e.name.starts_with("sound.") || e.name.starts_with("lipsync."))
        .map(|e| (e.name.clone(), e.payload.clone()))
        .collect()
}

#[test]
fn tracks_read_as_frames_or_letters_and_clip() {
    let h = fixture();
    let pl = id_of(&h, P1);
    let t = ok(&h, "lipsync.track.get", json!({ "placementId": P1 }))["tracks"][0].clone();
    assert_eq!(
        (t["placementId"].as_str(), t["fps"].as_f64(), t["startFrame"].as_u64(), t["source"].as_str()),
        (Some(pl.as_str()), Some(23.976), Some(1), Some("detected"))
    );
    assert_eq!(t["stale"], false);
    assert_eq!(t["frames"].as_array().unwrap().len(), 8);
    assert_eq!(t["frames"][0], json!({ "frame": 1, "mouth": "X", "manual": false, "label": "rest" }));
    assert_eq!(t["frames"][2], json!({ "frame": 3, "mouth": "B", "manual": true, "label": null }));
    assert!(t.get("segments").is_none(), "segments only on request");
    let s =
        ok(&h, "lipsync.track.get", json!({ "elementId": SOUND, "startFrame": 2, "endFrame": 5, "format": "string" }));
    assert_eq!((s["tracks"][0]["mouths"].as_str(), s["tracks"][0]["startFrame"].as_u64()), (Some("ABBC"), Some(2)));
    let g = ok(&h, "lipsync.track.get", json!({ "placementId": P1, "includeSegments": true }));
    assert_eq!(g["tracks"][0]["segments"], json!([]), "none are stored (SI-292)");
    let out = ok(&h, "lipsync.track.get", json!({ "elementId": SOUND, "startFrame": 20 }));
    assert_eq!(out["tracks"], json!([]), "clipped out");
    assert_eq!(err(&h, "lipsync.track.get", json!({ "elementId": BOB })).code, "sound.notSoundElement");
    assert_eq!(err(&h, "lipsync.track.get", json!({})).code, "arg.invalid");
    assert_eq!(
        err(&h, "lipsync.track.get", json!({ "elementId": SOUND, "startFrame": 5, "endFrame": 4 })).code,
        "arg.invalid"
    );
}

#[test]
fn a_track_write_marks_manual_and_re_applies_in_one_step() {
    let h = fixture();
    let r = ok(&h, "lipsync.track.set", json!({ "placementId": P1, "startFrame": 2, "mouths": "AAXX" }));
    assert_eq!(r["framesWritten"], 4);
    assert_eq!(r["track"]["source"], "detected", "an edited track keeps its source");
    assert_eq!(r["track"]["stale"], false);
    assert_eq!(mouths(&h), "XAAXXDEX");
    assert_eq!(placement(&h)["mouthTrack"]["manual"], json!([{ "from": 2, "to": 5 }]));
    // The stored mapping onto Bob has auto re-apply: X -> 10, A -> 2, D and E -> empty.
    assert_eq!(runs(&h, BOB), "10x1 2x2 10x2 .x2 10x1 2x12 1x24");
    ok(&h, "edit.undo", json!({}));
    assert_eq!((mouths(&h), runs(&h, BOB)), (json!("XABBCDEX"), INITIAL.to_owned()));
    // A list of shapes, unmarked.
    ok(&h, "lipsync.track.set", json!({ "placementId": P1, "startFrame": 8, "mouths": ["G"], "markManual": false }));
    assert_eq!(mouths(&h), "XABBCDEG");
    assert_eq!(placement(&h)["mouthTrack"]["manual"], json!([{ "from": 3, "to": 4 }]));
    // Out of the placement, too long, not shapes.
    let e = err(&h, "lipsync.track.set", json!({ "placementId": P1, "startFrame": 7, "mouths": "ABC" }));
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/startFrame")));
    assert_eq!(e.details["allowed"], json!({ "startFrame": 1, "stopFrame": 8 }));
    let e = err(&h, "lipsync.track.set", json!({ "placementId": P1, "mouths": "ABCDEFGXA" }));
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("arg.invalid", Some("/mouths")));
    assert_eq!(err(&h, "lipsync.track.set", json!({ "placementId": P1, "mouths": "ab" })).code, "arg.invalid");
    assert_eq!(err(&h, "lipsync.track.set", json!({ "placementId": P1, "mouths": "" })).code, "arg.invalid");
}

#[test]
fn a_placement_without_a_track_gets_an_explicit_one() {
    let h = fixture();
    ok(&h, "lipsync.track.clear", json!({ "placementId": P1 }));
    assert_eq!(placement(&h)["mouthTrack"], Value::Null);
    assert_eq!(runs(&h, BOB), INITIAL, "clearing re-applies nothing");
    assert_eq!(err(&h, "lipsync.track.get", json!({ "elementId": SOUND })).code, "lipsync.noTrack");
    let e = err(&h, "lipsync.mouth.set", json!({ "elementId": SOUND, "startFrame": 2, "mouth": "A" }));
    assert_eq!(e.code, "lipsync.noTrack");
    let e =
        err(&h, "lipsync.apply", json!({ "soundElementId": SOUND, "drawingElementId": BOB, "overwrite": "replace" }));
    assert_eq!((e.code.as_str(), e.details["detectIfMissing"].as_bool()), ("lipsync.noTrack", Some(true)));
    let r = ok(&h, "lipsync.track.set", json!({ "placementId": P1, "startFrame": 7, "mouths": "AB" }));
    assert_eq!((r["track"]["source"].as_str(), r["track"]["stale"].as_bool()), (Some("explicit"), Some(false)));
    assert_eq!(mouths(&h), "XXXXXXAB");
    assert_eq!(placement(&h)["mouthTrack"]["manual"], json!([{ "from": 7, "to": 8 }]));
    assert_eq!(placement(&h)["mouthTrack"]["producedFor"]["stopFrame"], 8);
    // With nothing named, the current element when it is a sound element.
    assert_eq!(err(&h, "lipsync.track.clear", json!({})).code, "arg.invalid");
    ok(&h, "app.context.set", json!({ "elementId": SOUND, "frame": 1 }));
    ok(&h, "lipsync.track.clear", json!({}));
    assert_eq!(placement(&h)["mouthTrack"], Value::Null);
    ok(&h, "edit.undo", json!({}));
    // Clearing twice changes nothing; clearing by element.
    ok(&h, "lipsync.track.clear", json!({ "elementId": SOUND }));
    ok(&h, "lipsync.track.clear", json!({ "elementId": SOUND }));
    assert_eq!(placement(&h)["mouthTrack"], Value::Null);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(mouths(&h), "XXXXXXAB");
}

#[test]
fn set_mouth_writes_the_frames_inside_tracks() {
    let h = fixture();
    let r = ok(&h, "lipsync.mouth.set", json!({ "elementId": SOUND, "startFrame": 3, "endFrame": 10, "mouth": "E" }));
    assert_eq!(r["framesWritten"], 6, "frames 9-10 lie in no placement");
    assert_eq!(mouths(&h), "XAEEEEEE");
    assert_eq!(placement(&h)["mouthTrack"]["manual"], json!([{ "from": 3, "to": 8 }]));
    assert_eq!(runs(&h, BOB), "10x1 2x1 .x6 2x12 1x24", "E is unmapped: empty cells");
    ok(&h, "edit.undo", json!({}));
    assert_eq!((mouths(&h), runs(&h, BOB)), (json!("XABBCDEX"), INITIAL.to_owned()));
    let e = err(&h, "lipsync.mouth.set", json!({ "elementId": SOUND, "startFrame": 9, "mouth": "E" }));
    assert_eq!(e.code, "lipsync.noTrack");
    let e = err(&h, "lipsync.mouth.set", json!({ "elementId": SOUND, "startFrame": 4, "endFrame": 3, "mouth": "E" }));
    assert_eq!(e.code, "arg.invalid");
}

#[test]
fn the_stored_mapping_and_the_automatic_rules() {
    let h = fixture();
    let m = ok(&h, "lipsync.mapping.get", json!({ "soundElementId": SOUND, "drawingElementId": BOB }));
    assert_eq!(m["mapping"]["A"], json!({ "drawingId": D2, "drawingName": "2", "rule": "stored" }));
    assert_eq!(m["mapping"]["B"], json!({ "rule": "stored" }), "a stored null is a shape left empty");
    assert_eq!(m["mapping"]["X"], json!({ "drawingId": D10, "drawingName": "10", "rule": "stored" }));
    assert_eq!((m["complete"].as_bool(), m["autoReapply"].as_bool()), (Some(false), Some(true)));
    // A new mouth element: drawing `a` by name, `7` tagged C, the rest by order.
    let mouth = ok(&h, "element.create", json!({ "type": "drawing", "name": "Mouth" }))["elementIds"][0]
        .as_str()
        .unwrap()
        .to_owned();
    for n in ["a", "7", "8"] {
        ok(&h, "element.drawing.create", json!({ "elementId": mouth, "name": n }));
    }
    let seven = id_of(&h, "scene:\"Intro\"/element:\"Mouth\"/drawing:\"7\"");
    ok(&h, "doc.object.patch", json!({ "targets": [seven], "props": { "mouthShape": "C" } }));
    let pair = json!({ "soundElementId": SOUND, "drawingElementId": mouth });
    let m = ok(&h, "lipsync.mapping.get", pair.clone());
    assert_eq!(
        (m["mapping"]["A"]["drawingName"].as_str(), m["mapping"]["A"]["rule"].as_str()),
        (Some("a"), Some("name"))
    );
    assert_eq!(
        (m["mapping"]["C"]["drawingId"].as_str(), m["mapping"]["C"]["rule"].as_str()),
        (Some(seven.as_str()), Some("property"))
    );
    assert_eq!(m["mapping"]["B"]["rule"], "order");
    assert_eq!(m["mapping"]["X"], json!({ "rule": "none" }));
    assert_eq!((m["complete"].as_bool(), m["autoReapply"].as_bool()), (Some(false), Some(false)));
    let mut stored = pair.clone();
    stored["resolve"] = json!("stored");
    let s = ok(&h, "lipsync.mapping.get", stored.clone());
    assert!(s["mapping"].as_object().unwrap().values().all(|v| *v == json!({ "rule": "none" })));
    // Storing: names, null, a name that matches nothing, a drawing of another element.
    let mut set = pair.clone();
    set["mapping"] = json!({ "A": "7", "B": null, "C": "nothing" });
    let e = err(&h, "lipsync.mapping.set", set.clone());
    assert_eq!((e.code.as_str(), e.details["pointer"].as_str()), ("drawing.notFound", Some("/mapping/C")));
    set["mapping"] = json!({ "A": D1 });
    assert_eq!(err(&h, "lipsync.mapping.set", set.clone()).code, "drawing.notFound");
    set["mapping"] = json!({ "A": "7", "B": null });
    let r = ok(&h, "lipsync.mapping.set", set);
    assert_eq!(r["mapping"]["A"], json!({ "drawingId": seven, "drawingName": "7", "rule": "stored" }));
    assert_eq!(r["mapping"]["B"], json!({ "rule": "stored" }));
    assert_eq!(r["mapping"]["C"]["drawingName"], "7", "the resolved drawing is kept");
    assert_eq!(ok(&h, "lipsync.mapping.get", stored)["mapping"], r["mapping"]);
    assert_eq!(get(&h, SOUND)["lipSyncMappings"].as_array().unwrap().len(), 2);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(get(&h, SOUND)["lipSyncMappings"].as_array().unwrap().len(), 1);
    // Not a drawing element.
    for other in ["scene:\"Intro\"/element:\"Background\"", SOUND] {
        let e = err(&h, "lipsync.mapping.get", json!({ "soundElementId": SOUND, "drawingElementId": other }));
        assert_eq!(e.code, "lipsync.notDrawingElement", "{other}");
    }
}

#[test]
fn one_shape_by_drawing_or_step() {
    let h = fixture();
    let call = |extra: Value| {
        let mut p = json!({ "soundElementId": SOUND, "drawingElementId": BOB, "mouth": "B" });
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        p
    };
    let name = |r: Value| r["drawingName"].as_str().map(str::to_owned);
    // B is stored empty: next starts at the first drawing; the order is 1, 2, 10, wrapping.
    assert_eq!(name(ok(&h, "lipsync.mapping.mouth.set", call(json!({ "step": "next" })))), Some("1".into()));
    assert_eq!(name(ok(&h, "lipsync.mapping.mouth.set", call(json!({ "step": "next" })))), Some("2".into()));
    assert_eq!(name(ok(&h, "lipsync.mapping.mouth.set", call(json!({ "step": "previous" })))), Some("1".into()));
    assert_eq!(name(ok(&h, "lipsync.mapping.mouth.set", call(json!({ "step": "previous" })))), Some("10".into()));
    let r = ok(&h, "lipsync.mapping.mouth.set", call(json!({ "drawing": null })));
    assert_eq!(r, json!({ "mouth": "B", "drawingId": null, "drawingName": null }));
    let r = ok(&h, "lipsync.mapping.mouth.set", call(json!({ "drawing": "1" })));
    assert_eq!(r["drawingId"], D1);
    let m = ok(&h, "lipsync.mapping.get", json!({ "soundElementId": SOUND, "drawingElementId": BOB }));
    assert_eq!((m["mapping"]["B"]["drawingId"].as_str(), m["autoReapply"].as_bool()), (Some(D1), Some(true)));
    assert_eq!(
        err(&h, "lipsync.mapping.mouth.set", call(json!({ "drawing": "1", "step": "next" }))).code,
        "arg.invalid"
    );
    assert_eq!(err(&h, "lipsync.mapping.mouth.set", call(json!({}))).code, "arg.invalid");
}

fn apply(h: &ExecutorHandle, extra: Value) -> Value {
    let mut p = json!({ "soundElementId": SOUND, "drawingElementId": BOB, "overwrite": "replace" });
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    ok(h, "lipsync.apply", p)
}

#[test]
fn apply_writes_the_mapped_drawings_in_one_step() {
    let h = fixture();
    let r = apply(&h, json!({}));
    assert_eq!(
        r,
        json!({
            "drawingElementId": id_of(&h, BOB), "span": { "startFrame": 1, "endFrame": 8 },
            "exposures": [
                { "startFrame": 1, "length": 1, "drawing": "10" }, { "startFrame": 2, "length": 1, "drawing": "2" },
                { "startFrame": 3, "length": 5, "drawing": null }, { "startFrame": 8, "length": 1, "drawing": "10" }
            ],
            "framesWritten": 8, "framesSkipped": [], "conflicts": [], "unmappedMouths": ["B", "C", "D", "E"],
            "elementExtended": false, "dryRun": false
        })
    );
    assert_eq!(runs(&h, BOB), "10x1 2x1 .x5 10x1 2x12 1x24");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(runs(&h, BOB), INITIAL);
    // Unmapped shapes: the rest drawing, or the cell kept.
    apply(&h, json!({ "unmapped": "rest" }));
    assert_eq!(runs(&h, BOB), "10x1 2x1 10x6 2x12 1x24");
    ok(&h, "edit.undo", json!({}));
    let r = apply(&h, json!({ "unmapped": "keep" }));
    assert_eq!(r["framesWritten"], 3);
    assert_eq!(runs(&h, BOB), "10x1 2x1 1x4 .x1 10x1 2x12 1x24");
    ok(&h, "edit.undo", json!({}));
    // A mapping given for the call is stored with it, unless asked not to.
    apply(&h, json!({ "mapping": { "B": "1" }, "storeMapping": false }));
    assert_eq!(runs(&h, BOB), "10x1 2x1 1x2 .x3 10x1 2x12 1x24");
    let pair = json!({ "soundElementId": SOUND, "drawingElementId": BOB });
    assert_eq!(ok(&h, "lipsync.mapping.get", pair.clone())["mapping"]["B"], json!({ "rule": "stored" }));
    apply(&h, json!({ "mapping": { "B": "1" } }));
    assert_eq!(ok(&h, "lipsync.mapping.get", pair)["mapping"]["B"]["drawingId"], D1);
}

#[test]
fn apply_policies_dry_runs_clips_and_extension() {
    let h = fixture();
    let rev0 = rev(&h);
    let r = apply(&h, json!({ "overwrite": "emptyOnly", "dryRun": true }));
    assert_eq!(r["framesSkipped"], json!([1, 2, 3, 4, 5, 6]));
    assert_eq!((r["framesWritten"].as_u64(), r["dryRun"].as_bool()), (Some(2), Some(true)));
    assert_eq!(
        r["exposures"],
        json!([{ "startFrame": 7, "length": 1, "drawing": null }, { "startFrame": 8, "length": 1, "drawing": "10" }])
    );
    assert_eq!((runs(&h, BOB), rev(&h)), (INITIAL.to_owned(), rev0), "a dry run changes nothing");
    apply(&h, json!({ "overwrite": "emptyOnly" }));
    assert_eq!(runs(&h, BOB), "1x6 .x1 10x1 2x12 1x24");
    ok(&h, "edit.undo", json!({}));
    let mut p = json!({ "soundElementId": SOUND, "drawingElementId": BOB, "overwrite": "failIfOccupied" });
    let e = err(&h, "lipsync.apply", p.clone());
    assert_eq!((e.code.as_str(), e.details["frames"].clone()), ("lipsync.conflict", json!([1, 2, 3, 4, 5, 6])));
    p["dryRun"] = json!(true);
    let r = ok(&h, "lipsync.apply", p);
    assert_eq!((r["conflicts"].clone(), r["framesWritten"].as_u64()), (json!([1, 2, 3, 4, 5, 6]), Some(0)));
    // A clip.
    let r = apply(&h, json!({ "startFrame": 3, "endFrame": 4, "placementId": P1 }));
    assert_eq!((r["span"].clone(), r["framesWritten"].as_u64()), (json!({ "startFrame": 3, "endFrame": 4 }), Some(2)));
    assert_eq!(runs(&h, BOB), "1x2 .x2 1x2 .x2 2x12 1x24");
    ok(&h, "edit.undo", json!({}));
    let e = err(
        &h,
        "lipsync.apply",
        json!({ "soundElementId": SOUND, "drawingElementId": BOB, "overwrite": "replace", "startFrame": 20 }),
    );
    assert_eq!(e.code, "lipsync.noTrack");
    // Past the element's end: it is extended.
    ok(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": 50 }));
    let r = apply(&h, json!({}));
    assert_eq!(
        (r["span"].clone(), r["elementExtended"].as_bool()),
        (json!({ "startFrame": 50, "endFrame": 57 }), Some(true))
    );
    assert_eq!(runs(&h, BOB), "1x6 .x2 2x12 1x24 .x5 10x1 2x1 .x5 10x1");
    // Neither the sound nor a placement; not a drawing element.
    let e = err(&h, "lipsync.apply", json!({ "drawingElementId": BOB, "overwrite": "replace" }));
    assert_eq!(e.code, "arg.invalid");
    let e =
        err(&h, "lipsync.apply", json!({ "soundElementId": SOUND, "drawingElementId": SOUND, "overwrite": "replace" }));
    assert_eq!(e.code, "lipsync.notDrawingElement");
}

#[test]
fn commits_derive_the_sound_and_track_events() {
    let h = fixture();
    let pl = id_of(&h, P1);
    let element = id_of(&h, SOUND);
    let rx = h.subscribe();
    ok(&h, "lipsync.track.set", json!({ "placementId": P1, "mouths": "A" }));
    let es = names(&rx);
    assert!(
        es.contains(&("sound.element.changed".into(), json!({ "elementId": element, "placementIds": [pl] }))),
        "{es:?}"
    );
    assert!(es.contains(&(
        "lipsync.track.changed".into(),
        json!({ "placementId": pl, "elementId": element, "source": "detected" })
    )));
    assert!(!es.iter().any(|(n, _)| n == "lipsync.track.stale"));
    // A trim resizes the track and makes it stale; its undo makes it fresh again (no stale event).
    let rx = h.subscribe();
    ok(&h, "sound.placement.trim", json!({ "placementId": P1, "stopFrame": 6 }));
    let es = names(&rx);
    assert!(es.contains(&("lipsync.track.stale".into(), json!({ "placementId": pl }))), "{es:?}");
    assert!(es.iter().any(|(n, _)| n == "lipsync.track.changed"));
    let rx = h.subscribe();
    ok(&h, "edit.undo", json!({}));
    let es = names(&rx);
    assert!(
        es.iter().any(|(n, _)| n == "lipsync.track.changed") && es.iter().any(|(n, _)| n == "sound.element.changed")
    );
    assert!(!es.iter().any(|(n, _)| n == "lipsync.track.stale"));
    // A move keeps the track's content and freshness.
    let rx = h.subscribe();
    ok(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": 3 }));
    let es = names(&rx);
    assert_eq!(es.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), vec!["sound.element.changed"]);
    // A mapping is no change of the placements.
    let rx = h.subscribe();
    ok(
        &h,
        "lipsync.mapping.mouth.set",
        json!({ "soundElementId": SOUND, "drawingElementId": BOB, "mouth": "C", "drawing": "1" }),
    );
    assert_eq!(names(&rx), vec![]);
    // A new frame rate makes every fresh track stale.
    let rx = h.subscribe();
    ok(&h, "project.properties.set", json!({ "frameRate": 24 }));
    assert_eq!(names(&rx), vec![("lipsync.track.stale".to_owned(), json!({ "placementId": pl }))]);
}

#[test]
fn the_editor_s_copy_takes_track_edits_until_it_commits() {
    let h = fixture();
    ok(&h, "sound.editor.open", json!({ "elementId": SOUND }));
    ok(&h, "lipsync.mouth.set", json!({ "elementId": SOUND, "startFrame": 2, "mouth": "G" }));
    assert_eq!(mouths(&h), "XABBCDEX", "the document is untouched");
    let s = ok(&h, "lipsync.track.get", json!({ "elementId": SOUND, "format": "string" }));
    assert_eq!(s["tracks"][0]["mouths"], "XGBBCDEX");
    assert_eq!(runs(&h, BOB), INITIAL, "no re-apply from the working copy");
    ok(&h, "sound.editor.close", json!({ "commit": true }));
    assert_eq!(mouths(&h), "XGBBCDEX");
}

#[test]
fn locked_sound_elements_keep_their_tracks() {
    let h = fixture();
    ok(&h, "element.lock.set", json!({ "elementIds": [SOUND], "locked": true }));
    for (id, p) in [
        ("lipsync.track.set", json!({ "placementId": P1, "mouths": "A" })),
        ("lipsync.track.clear", json!({ "elementId": SOUND })),
        ("lipsync.mouth.set", json!({ "elementId": SOUND, "startFrame": 1, "mouth": "A" })),
    ] {
        assert_eq!(err(&h, id, p).code, "element.locked", "{id}");
    }
    ok(&h, "lipsync.track.get", json!({ "elementId": SOUND }));
    apply(&h, json!({}));
    assert_eq!(runs(&h, BOB), "10x1 2x1 .x5 10x1 2x12 1x24", "the mouth element is not locked");
}

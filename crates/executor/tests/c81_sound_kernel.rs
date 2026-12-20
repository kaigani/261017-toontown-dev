//! M8 C8.1a: the sound commands that edit and read placements without decoding audio (07 §15.2; design note 2,
//! `reviews/M8-design-sound-kernel.md`). The sample's `Dialogue` holds one placement: frames 1-8 of `line1.wav`, in 0 s,
//! out 2.5 s, one loop, volume -3, a two-point envelope and a detected mouth track made for that timing at 23.976 fps,
//! so its natural end is frame ceil(2.5 x 23.976) = 60 and its stop frame 8 truncates it. The asset's file has not
//! been read in a test (no decode before design note 1 is approved), so it is `missing` and its out-point cannot grow.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const SOUND: &str = "scene:\"Intro\"/element:\"Dialogue\"";
const P1: &str = "scene:\"Intro\"/element:\"Dialogue\"/placement:#1";
const RATE: f64 = 23.976;

fn placements(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "doc.object.get", json!({ "ref": SOUND, "depth": -1 }))["object"]["placements"].as_array().unwrap().clone()
}

fn frames(h: &ExecutorHandle) -> Vec<(u64, u64)> {
    placements(h).iter().map(|p| (p["startFrame"].as_u64().unwrap(), p["stopFrame"].as_u64().unwrap())).collect()
}

#[test]
fn list_and_get_answer_07s_placement_shape() {
    let h = fixture();
    let list = ok(&h, "sound.placement.list", json!({}))["placements"].as_array().unwrap().clone();
    assert_eq!(list.len(), 1, "one sound element with one placement in the current scene");
    let p = ok(&h, "sound.placement.get", json!({ "placementId": P1 }));
    assert_eq!(p, list[0]);
    assert_eq!(p["elementId"], json!(first_id(&h, SOUND)));
    assert_eq!(p["assetName"], "line1.wav");
    assert_eq!((p["startFrame"].as_u64(), p["stopFrame"].as_u64()), (Some(1), Some(8)));
    assert_eq!(p["naturalEndFrame"], 60);
    assert_eq!((p["volume"].as_i64(), p["loops"].as_u64()), (Some(-3), Some(1)));
    assert_eq!((p["hasLipSync"].as_bool(), p["lipSyncStale"].as_bool()), (Some(true), Some(false)));
    assert_eq!(p["missing"], true, "the file has not been read in this session");
    assert!((p["durationSec"].as_f64().unwrap() - 2.5).abs() < 1e-12);
    // One element, by reference; not a sound element; no such placement.
    assert_eq!(
        ok(&h, "sound.placement.list", json!({ "elementId": SOUND }))["placements"].as_array().unwrap().len(),
        1
    );
    let e = err(&h, "sound.placement.list", json!({ "elementId": "scene:\"Intro\"/element:\"Bob\"" }));
    assert_eq!(e.code, "sound.notSoundElement");
    let e =
        err(&h, "sound.placement.get", json!({ "placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#9" }));
    assert_eq!(e.code, "sound.placementNotFound");
}

fn first_id(h: &ExecutorHandle, r: &str) -> String {
    ok(h, "doc.object.resolve", json!({ "refs": [r] }))["items"][0]["id"].as_str().unwrap().to_owned()
}

#[test]
fn a_move_keeps_length_and_a_fresh_track_and_undoes_in_one_step() {
    let h = fixture();
    let r = ok(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": 13 }));
    assert_eq!(r, json!({ "startFrame": 13, "stopFrame": 20 }));
    let p = ok(&h, "sound.placement.get", json!({ "placementId": P1 }));
    assert_eq!(p["lipSyncStale"], false, "07 line 493: a move keeps the mouth track's timing");
    assert_eq!(placements(&h)[0]["mouthTrack"]["producedFor"]["stopFrame"], 20);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(frames(&h), vec![(1, 8)]);
    let e = err(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": 0 }));
    assert_eq!(e.code, "arg.invalid", "the schema's minimum");
}

#[test]
fn trims_follow_07s_stop_frame_rules() {
    let h = fixture();
    // Truncate at frame 6; the mouth track keeps its first frames and goes stale.
    let r = ok(&h, "sound.placement.trim", json!({ "placementId": P1, "stopFrame": 6 }));
    assert_eq!(
        (r["stopFrame"].as_u64(), r["naturalEndFrame"].as_u64(), r["clamped"].as_bool()),
        (Some(6), Some(60), Some(false))
    );
    let p = &placements(&h)[0];
    assert_eq!(p["mouthTrack"]["mouths"], "XABBCD");
    assert_eq!(ok(&h, "sound.placement.get", json!({ "placementId": P1 }))["lipSyncStale"], true);
    // Past the natural end: refused with the allowed range.
    let e = err(&h, "sound.placement.trim", json!({ "placementId": P1, "stopFrame": 61 }));
    assert_eq!((e.code.as_str(), e.details["allowed"]["maximum"].as_u64()), ("sound.outOfRange", Some(60)));
    // "natural" runs to the natural end.
    let r = ok(&h, "sound.placement.trim", json!({ "placementId": P1, "stopFrame": "natural" }));
    assert_eq!(r["stopFrame"], 60);
    // At the natural end, a later in-point moves the stop with the new natural end: 2.25 s is 54 frames.
    let r = ok(&h, "sound.placement.trim", json!({ "placementId": P1, "inPoint": 0.25 }));
    assert_eq!((r["stopFrame"].as_u64(), r["naturalEndFrame"].as_u64()), (Some(54), Some(54)));
    // A missing asset's out-point cannot grow past what the placement holds (07 §9.8).
    let e = err(&h, "sound.placement.trim", json!({ "placementId": P1, "outPoint": 3.0 }));
    assert_eq!(e.code, "sound.outOfRange");
    let e = err(&h, "sound.placement.trim", json!({ "placementId": P1, "inPoint": 2.5 }));
    assert_eq!(e.code, "sound.outOfRange", "in must come before out");
}

#[test]
fn set_loops_volume_and_start_in_one_step() {
    let h = fixture();
    ok(&h, "sound.placement.trim", json!({ "placementId": P1, "stopFrame": "natural" }));
    let p = ok(&h, "sound.placement.set", json!({ "placementId": P1, "loops": 2, "volume": -20, "startFrame": 5 }));
    assert_eq!((p["loops"].as_u64(), p["volume"].as_i64(), p["startFrame"].as_u64()), (Some(2), Some(-20), Some(5)));
    // At its natural end, the stop follows the new natural end: two loops of 2.5 s from frame 5.
    assert_eq!(p["stopFrame"], 5 + (5.0f64 * RATE).ceil() as u64 - 1);
    let e = err(&h, "sound.placement.set", json!({ "placementId": P1, "volume": 51 }));
    assert_eq!(e.code, "arg.invalid");
    ok(&h, "edit.undo", json!({}));
    assert_eq!(frames(&h), vec![(1, 60)]);
}

#[test]
fn split_delete_frames_and_remove() {
    let h = fixture();
    let id = placements(&h)[0]["id"].as_str().unwrap().to_owned();
    let r = ok(&h, "sound.placement.split", json!({ "placementId": P1, "frame": 5 }));
    assert_eq!(r["firstPlacementId"], json!(id), "the first part keeps the id");
    assert!(r.get("alsoCreated").is_none());
    assert_eq!(frames(&h), vec![(1, 4), (5, 8)]);
    let ps = placements(&h);
    assert!((ps[1]["inPoint"].as_f64().unwrap() - 4.0 / RATE).abs() < 1e-9);
    assert_eq!(ps[1]["envelope"], ps[0]["envelope"], "the envelope is copied");
    assert_eq!(
        (ps[0]["mouthTrack"]["mouths"].as_str(), ps[1]["mouthTrack"]["mouths"].as_str()),
        (Some("XABB"), Some("CDEX"))
    );
    let e = err(&h, "sound.placement.split", json!({ "placementId": P1, "frame": 1 }));
    assert_eq!(e.code, "sound.outOfRange");
    ok(&h, "edit.undo", json!({}));
    // Delete frames 3-4: the part before keeps its id, the part after plays the same audio at the same frames.
    let r = ok(&h, "sound.range.delete", json!({ "elementId": SOUND, "startFrame": 3, "endFrame": 4 }));
    assert_eq!(r["removedPlacementIds"], json!([]));
    assert_eq!(r["createdPlacementIds"].as_array().unwrap().len(), 1);
    assert_eq!(frames(&h), vec![(1, 2), (5, 8)]);
    ok(&h, "edit.undo", json!({}));
    let r =
        ok(&h, "sound.range.delete", json!({ "elementId": SOUND, "startFrame": 1, "endFrame": 4, "closeGap": true }));
    assert_eq!(r["removedPlacementIds"], json!([id]));
    assert_eq!(frames(&h), vec![(1, 4)]);
    ok(&h, "edit.undo", json!({}));
    ok(&h, "sound.placement.remove", json!({ "placementId": P1 }));
    assert!(placements(&h).is_empty());
}

#[test]
fn sound_clip_extents_select_the_placements_frames() {
    let h = fixture();
    let r = ok(&h, "sound.range.select", json!({ "placementId": P1, "frame": 5 }));
    assert_eq!((r["startFrame"].as_u64(), r["endFrame"].as_u64()), (Some(1), Some(8)));
    let r = ok(&h, "sound.range.select", json!({ "placementId": P1, "mode": "toEnd", "frame": 5 }));
    assert_eq!((r["startFrame"].as_u64(), r["endFrame"].as_u64()), (Some(5), Some(8)));
    // cell.select's sound extents are the same rule (closing the refusal owned by M8 C8.1).
    let sel = |extent: &str| {
        let r = ok(&h, "cell.select", json!({ "elementIds": [SOUND], "from": 5, "to": 5, "extent": extent }));
        (r["from"].as_u64().unwrap(), r["to"].as_u64().unwrap())
    };
    assert_eq!(sel("soundClip"), (1, 8));
    assert_eq!(sel("soundClipToStart"), (1, 5));
    assert_eq!(sel("soundClipToEnd"), (5, 8));
    let e = err(&h, "cell.select", json!({ "elementIds": [SOUND], "from": 30, "to": 30, "extent": "soundClip" }));
    assert_eq!(e.code, "sound.placementNotFound");
    let e = err(
        &h,
        "cell.select",
        json!({ "elementIds": ["scene:\"Intro\"/element:\"Bob\""], "from": 1, "to": 1, "extent": "soundClip" }),
    );
    assert_eq!(e.code, "cell.notApplicable");
}

#[test]
fn envelope_points_and_fades() {
    let h = fixture();
    let pts = |r: &Value| -> Vec<(f64, f64)> {
        r["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["time"].as_f64().unwrap(), p["left"].as_f64().unwrap()))
            .collect()
    };
    let r = ok(&h, "sound.envelope.get", json!({ "placementId": P1 }));
    assert_eq!(pts(&r), vec![(0.0, 0.0), (0.5, 1.0)]);
    // A new point takes the envelope's value at its time unless given one.
    let r = ok(&h, "sound.envelope.point.add", json!({ "placementId": P1, "time": 0.25 }));
    assert_eq!((r["index"].as_u64(), pts(&r)[1]), (Some(1), (0.25, 0.5)));
    // A move is clamped between the neighbours.
    let r = ok(&h, "sound.envelope.point.move", json!({ "placementId": P1, "index": 1, "time": 9.0, "level": 0.2 }));
    assert_eq!(pts(&r)[1], (0.5, 0.2));
    let r = ok(&h, "sound.envelope.point.remove", json!({ "placementId": P1, "index": 0 }));
    assert_eq!(pts(&r).len(), 2);
    let e = err(&h, "sound.envelope.point.remove", json!({ "placementId": P1, "index": 5 }));
    assert_eq!(e.code, "sound.outOfRange");
    ok(&h, "sound.envelope.clear", json!({ "placementId": P1 }));
    assert_eq!(placements(&h)[0]["envelope"], json!([]));
    let r = ok(
        &h,
        "sound.fade.apply",
        json!({ "placementId": P1, "type": "inOut", "inDuration": 0.5, "outDuration": 0.5 }),
    );
    assert_eq!(pts(&r), vec![(0.0, 0.0), (0.5, 1.0), (2.0, 1.0), (2.5, 0.0)]);
    let e = err(&h, "sound.envelope.set", json!({ "placementId": P1, "points": [{ "time": 3.0, "level": 1 }] }));
    assert_eq!(e.code, "sound.outOfRange", "past the sound");
    let e = err(&h, "sound.envelope.set", json!({ "placementId": P1, "points": [{ "time": 1.0, "level": 1.5 }] }));
    assert_eq!(e.code, "sound.outOfRange");
    // Five edits, five steps.
    ok(&h, "edit.undo", json!({ "steps": 5 }));
    assert_eq!(pts(&ok(&h, "sound.envelope.get", json!({ "placementId": P1 }))), vec![(0.0, 0.0), (0.5, 1.0)]);
}

#[test]
fn locked_sound_elements_play_but_cannot_be_edited() {
    let h = fixture();
    ok(&h, "element.lock.set", json!({ "elementIds": [SOUND], "locked": true }));
    let before = rev(&h);
    for (id, params) in [
        ("sound.placement.move", json!({ "placementId": P1, "startFrame": 3 })),
        ("sound.placement.trim", json!({ "placementId": P1, "stopFrame": 4 })),
        ("sound.range.delete", json!({ "elementId": SOUND, "startFrame": 1, "endFrame": 2 })),
        ("sound.envelope.clear", json!({ "placementId": P1 })),
        ("sound.element.streamed.set", json!({ "elementId": SOUND, "enabled": true })),
    ] {
        assert_eq!(err(&h, id, params).code, "element.locked", "{id}");
    }
    assert_eq!(rev(&h), before);
    // Reads still answer.
    ok(&h, "sound.placement.get", json!({ "placementId": P1 }));
}

#[test]
fn adding_needs_a_read_duration() {
    // A placement's natural end needs the sound's duration, read from its file by the audio engine (design note 1):
    // the sample's file is missing, so the sound cannot be placed again until it is relinked.
    let h = fixture();
    let e =
        err(&h, "sound.placement.add", json!({ "elementId": SOUND, "assetId": "asset:\"line1.wav\"", "frame": 20 }));
    assert_eq!(e.code, "sound.assetMissing");
}

#[test]
fn the_switches_are_one_per_user_state() {
    let h = fixture();
    let s = ok(&h, "sound.settings.get", json!({}));
    assert_eq!(
        (s["playback"].as_bool(), s["scrubbing"].as_bool(), s["waveforms"].as_bool()),
        (Some(true), Some(false), Some(true))
    );
    // Waveform Display and the Timeline's Sound Waveforms are one state (E-4).
    ok(&h, "timeline.soundWaveforms.set", json!({ "enabled": false }));
    assert_eq!(ok(&h, "sound.settings.get", json!({}))["waveforms"], false);
    ok(&h, "sound.waveforms.set", json!({ "enabled": true }));
    assert_eq!(ok(&h, "sound.settings.get", json!({}))["waveforms"], true);
    // Scrubbing is effective only while playback is on.
    ok(&h, "sound.playback.set", json!({ "enabled": false }));
    let r = ok(&h, "sound.scrubbing.set", json!({ "enabled": true }));
    assert_eq!((r["enabled"].as_bool(), r["effective"].as_bool()), (Some(true), Some(false)));
    ok(&h, "sound.playback.set", json!({ "enabled": true }));
    assert_eq!(ok(&h, "sound.scrubbing.set", json!({ "enabled": true }))["effective"], true);
    // The switches are not document edits.
    assert_eq!(ok(&h, "edit.history.get", json!({}))["total"], 0);
    let streamed = ok(&h, "sound.element.streamed.set", json!({ "elementId": SOUND, "enabled": true }));
    assert_eq!(streamed["enabled"], true);
    assert_eq!(get(&h, SOUND)["streamed"], true);
    assert_eq!(ok(&h, "sound.recent.list", json!({}))["items"], json!([]));
}

#[test]
fn the_editor_works_on_a_copy_committed_as_one_step() {
    let h = fixture();
    assert_eq!(ok(&h, "sound.editor.state.get", json!({}))["open"], false);
    let e = err(&h, "sound.editor.close", json!({ "commit": true }));
    assert_eq!(e.code, "sound.editorNotOpen");
    let id = ok(&h, "sound.editor.open", json!({ "elementId": SOUND }))["editorId"].clone();
    let s = ok(&h, "sound.editor.state.get", json!({}));
    assert_eq!(
        (s["open"].as_bool(), s["dirty"].as_bool(), s["currentFrame"].as_u64()),
        (Some(true), Some(false), Some(1))
    );
    // Opening the same element again answers the same editor.
    assert_eq!(ok(&h, "sound.editor.open", json!({ "elementId": SOUND }))["editorId"], id);
    let before = rev(&h);
    ok(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": 11 }));
    ok(&h, "sound.fade.apply", json!({ "placementId": P1, "type": "out" }));
    assert_eq!(rev(&h), before, "edits in the editor stay in its working copy");
    assert_eq!(frames(&h), vec![(1, 8)]);
    assert_eq!(ok(&h, "sound.placement.get", json!({ "placementId": P1 }))["startFrame"], 11, "reads see the copy");
    assert_eq!(ok(&h, "sound.editor.state.get", json!({}))["dirty"], true);
    let s = ok(&h, "sound.editor.state.set", json!({ "currentFrame": 12, "zoom": 80, "loop": true }));
    assert_eq!((s["currentFrame"].as_u64(), s["zoom"].as_u64(), s["loop"].as_bool()), (Some(12), Some(80), Some(true)));
    // A second element while dirty needs a confirmation.
    ok(&h, "element.create", json!({ "type": "sound", "name": "Music", "sceneId": "scene:\"Intro\"" }));
    let e = err(&h, "sound.editor.open", json!({ "elementId": "scene:\"Intro\"/element:\"Music\"" }));
    assert_eq!(
        (e.code.as_str(), e.details["needs_confirmation"]["reason"].as_str()),
        ("sound.editorDirty", Some("sound.editorDirty"))
    );
    let history = |h: &ExecutorHandle| ok(h, "edit.history.get", json!({}))["total"].as_u64().unwrap();
    let steps = history(&h);
    assert_eq!(ok(&h, "sound.editor.close", json!({ "commit": true }))["committed"], true);
    assert_eq!(history(&h), steps + 1, "one Edit Sound step");
    assert_eq!(frames(&h), vec![(11, 18)]);
    ok(&h, "edit.undo", json!({}));
    assert_eq!(frames(&h), vec![(1, 8)]);
    // Cancel discards.
    ok(&h, "sound.editor.open", json!({ "elementId": SOUND }));
    ok(&h, "sound.placement.remove", json!({ "placementId": P1 }));
    assert_eq!(ok(&h, "sound.editor.close", json!({ "commit": false }))["committed"], false);
    assert_eq!(frames(&h), vec![(1, 8)]);
}

#[test]
fn an_insertion_inside_a_sound_splits_it() {
    let h = fixture();
    ok(&h, "cell.blank.add", json!({ "elementIds": [SOUND], "frame": 4, "count": 2 }));
    assert_eq!(frames(&h), vec![(1, 3), (6, 10)]);
    let ps = placements(&h);
    assert_eq!(
        (ps[0]["mouthTrack"]["mouths"].as_str(), ps[1]["mouthTrack"]["mouths"].as_str()),
        (Some("XAB"), Some("BCDEX"))
    );
    // allElements splits too (SI-088).
    ok(&h, "edit.undo", json!({}));
    ok(&h, "cell.range.add", json!({ "allElements": true, "frame": 4, "count": 1, "position": "before" }));
    assert_eq!(frames(&h), vec![(1, 3), (5, 9)]);
}

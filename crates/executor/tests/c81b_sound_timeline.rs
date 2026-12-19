//! M8 C8.1b part 1 (design note 5, `reviews/M8-design-sound-timeline.md`): sound rows' clips in `timeline.rows.list`
//! and the timing-gesture interpreter's sound clip targets: a click selects the placement's frames, a drag moves it, a
//! drag of its end sets its stop frame, bounded by the next placement. The sample's `Dialogue` holds one placement at
//! frames 1-8; at zoom level 6 a cell is 16 px wide and a row 22 px high.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const SOUND: &str = "scene:\"Intro\"/element:\"Dialogue\"";
const P1: &str = "scene:\"Intro\"/element:\"Dialogue\"/placement:#1";
const RH: f64 = 22.0;
const CW: f64 = 16.0;

fn layout() -> Value {
    json!({"surface": "tracks", "zoomLevel": 6, "firstFrame": 1, "scrollTop": 0, "platform": "windows"})
}

fn s(x: f64, y: f64) -> Value {
    json!({"x": x, "y": y, "modifiers": []})
}

fn id_of(h: &ExecutorHandle, r: &str) -> String {
    ok(h, "doc.object.resolve", json!({ "refs": [r] }))["items"][0]["id"].as_str().unwrap().to_owned()
}

/// The Dialogue row: its index and its answer.
fn dialogue(h: &ExecutorHandle) -> (usize, Value) {
    let rows = ok(h, "timeline.rows.list", json!({}))["rows"].as_array().unwrap().clone();
    let i = rows.iter().position(|r| r["name"] == "Dialogue").unwrap();
    (i, rows[i].clone())
}

fn plan(h: &ExecutorHandle, samples: Value) -> Value {
    h.timing_replay(Origin::User, layout(), samples, false).unwrap()["plan"].clone()
}

/// Press and release through the window's path; the envelopes.
fn commit(h: &ExecutorHandle, samples: Value) -> Vec<Value> {
    let press =
        h.timing_gesture(Origin::User, json!({"phase": "press", "layout": layout(), "sample": samples[0]})).unwrap();
    let out = h
        .timing_gesture(Origin::User, json!({"phase": "release", "grabId": press["grabId"], "samples": samples}))
        .unwrap();
    out["envelopes"].as_array().cloned().unwrap_or_default()
}

fn spans(h: &ExecutorHandle) -> Vec<(u64, u64)> {
    dialogue(h).1["clips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["from"].as_u64().unwrap(), c["to"].as_u64().unwrap()))
        .collect()
}

fn one(command: &str, params: Value) -> Value {
    json!({"kind": "commands", "commands": [[command, params]]})
}

#[test]
fn sound_rows_list_their_placements_as_clips() {
    let h = fixture();
    let (_, row) = dialogue(&h);
    assert_eq!(row["clips"], json!([{ "clipId": id_of(&h, P1), "file": "line1.wav", "from": 1, "to": 8 }]));
    let rows = ok(&h, "timeline.rows.list", json!({}))["rows"].as_array().unwrap().clone();
    assert!(rows.iter().filter(|r| r["type"] != "sound").all(|r| r.get("clips").is_none()));
    ok(&h, "sound.placement.split", json!({ "placementId": P1, "frame": 5 }));
    assert_eq!(spans(&h), vec![(1, 4), (5, 8)]);
}

#[test]
fn a_click_selects_the_placement_and_a_drag_moves_it() {
    let h = fixture();
    let (r, row) = dialogue(&h);
    let (pl, el) = (id_of(&h, P1), row["elementId"].as_str().unwrap().to_owned());
    let y = r as f64 * RH + 11.0;
    let click = json!({"kind": "commands", "commands": [
        ["element.select", { "elementIds": [el], "mode": "replace" }],
        ["element.current.set", { "elementId": el }],
        ["sound.range.select", { "placementId": pl, "mode": "whole", "frame": 3 }],
    ]});
    assert_eq!(plan(&h, json!([s(40.0, y), s(41.0, y)])), click);
    for e in commit(&h, json!([s(40.0, y), s(41.0, y)])) {
        assert_eq!(e["status"], "ok", "{e}");
    }
    let cells = ok(&h, "app.state.get", json!({}));
    assert!(cells.to_string().contains(&el), "the placement's element is selected");
    // Four cells to the right: start frame 5.
    let drag = json!([s(40.0, y), s(40.0 + 4.0 * CW, y)]);
    assert_eq!(plan(&h, drag.clone()), one("sound.placement.move", json!({ "placementId": pl, "startFrame": 5 })));
    commit(&h, drag);
    assert_eq!(spans(&h), vec![(5, 12)]);
    // Back past frame 1: it stops at frame 1.
    let x = 4.0 * CW + 40.0;
    assert_eq!(
        plan(&h, json!([s(x, y), s(0.0, y)])),
        one("sound.placement.move", json!({ "placementId": pl, "startFrame": 1 }))
    );
}

#[test]
fn an_end_drag_sets_the_stop_frame_up_to_the_next_placement() {
    let h = fixture();
    ok(&h, "sound.placement.split", json!({ "placementId": P1, "frame": 5 }));
    let second = format!("{SOUND}/placement:#2");
    ok(&h, "sound.placement.move", json!({ "placementId": second, "startFrame": 13 }));
    assert_eq!(spans(&h), vec![(1, 4), (13, 16)]);
    let (r, _) = dialogue(&h);
    let y = r as f64 * RH + 11.0;
    let pl = id_of(&h, P1);
    // The first clip's end edge is at 4 x 16 = 64 px; three cells left: stop frame 1... at least its start.
    let shorter = json!([s(64.0, y), s(64.0 - 2.0 * CW, y)]);
    assert_eq!(plan(&h, shorter), one("sound.placement.trim", json!({ "placementId": pl, "stopFrame": 2 })));
    let longest = json!([s(64.0, y), s(64.0 + 20.0 * CW, y)]);
    assert_eq!(plan(&h, longest), one("sound.placement.trim", json!({ "placementId": pl, "stopFrame": 12 })));
    let past = json!([s(64.0, y), s(0.0, y)]);
    assert_eq!(plan(&h, past), one("sound.placement.trim", json!({ "placementId": pl, "stopFrame": 1 })));
    // A move onto the second placement is planned and refused by the kernel: nothing changes.
    let onto = json!([s(20.0, y), s(20.0 + 10.0 * CW, y)]);
    assert_eq!(plan(&h, onto.clone()), one("sound.placement.move", json!({ "placementId": pl, "startFrame": 11 })));
    let env = commit(&h, onto);
    assert_eq!(env[0]["error"]["code"], "sound.overlap", "{env:?}");
    assert_eq!(spans(&h), vec![(1, 4), (13, 16)]);
    // The press is classified with the bounds the window's preview draws.
    let t =
        h.timing_gesture(Origin::User, json!({"phase": "press", "layout": layout(), "sample": s(20.0, y)})).unwrap();
    assert_eq!(
        (t["target"]["kind"].as_str(), t["target"]["minStart"].as_u64(), t["target"]["maxStart"].as_u64()),
        (Some("soundClip"), Some(1), Some(9))
    );
    let t =
        h.timing_gesture(Origin::User, json!({"phase": "press", "layout": layout(), "sample": s(64.0, y)})).unwrap();
    assert_eq!((t["target"]["kind"].as_str(), t["target"]["maxStop"].as_u64()), (Some("soundClipEnd"), Some(12)));
}

#[test]
fn a_locked_sound_element_refuses_the_drags() {
    let h = fixture();
    ok(&h, "element.lock.set", json!({ "elementIds": [SOUND], "locked": true }));
    let (r, _) = dialogue(&h);
    let y = r as f64 * RH + 11.0;
    let env = commit(&h, json!([s(40.0, y), s(40.0 + 4.0 * CW, y)]));
    assert_eq!(env[0]["error"]["code"], "element.locked", "{env:?}");
    assert_eq!(spans(&h), vec![(1, 8)]);
}

/// Design note 6 section 1: opening the editor shows and focuses its panel and announces `shell.soundEditor`; a close
/// announces `{open: false}`; `sound.placement.list {elementId}` carries the streamed flag the editor's field shows.
#[test]
fn the_editor_announces_itself_and_shows_its_panel() {
    let h = fixture();
    let events = h.subscribe();
    let opened = ok(&h, "sound.editor.open", json!({ "elementId": SOUND, "placementId": P1 }));
    let notices: Vec<Value> =
        events.try_iter().filter(|e| e.name == "shell.soundEditor").map(|e| e.payload.clone()).collect();
    let el = id_of(&h, SOUND);
    assert_eq!(notices, vec![json!({ "open": true, "elementId": el, "editorId": opened["editorId"] })]);
    let panels = ok(&h, "window.panel.list", json!({}));
    let shown = panels.as_array().unwrap().iter().find(|p| p["panelId"] == "soundEditor").unwrap().clone();
    assert_eq!(shown["visible"], true, "{shown}");
    assert_eq!(ok(&h, "sound.placement.list", json!({ "elementId": SOUND }))["streamed"], false);
    ok(&h, "sound.element.streamed.set", json!({ "elementId": SOUND, "enabled": true }));
    assert_eq!(ok(&h, "sound.placement.list", json!({ "elementId": SOUND }))["streamed"], true);
    assert!(ok(&h, "sound.placement.list", json!({})).get("streamed").is_none());
    let _ = events.try_iter().count();
    ok(&h, "sound.editor.close", json!({ "commit": false }));
    let notices: Vec<Value> =
        events.try_iter().filter(|e| e.name == "shell.soundEditor").map(|e| e.payload.clone()).collect();
    assert_eq!(notices, vec![json!({ "open": false })]);
}

/// Design note 6 section 1: a change of the open editor's working copy or of its own state announces
/// `shell.soundEditor` again (the window reads the editor afresh, whoever changed it), without moving the panel; a dry
/// run and a refused change announce nothing.
#[test]
fn the_editor_announces_each_change() {
    let h = fixture();
    let opened = ok(&h, "sound.editor.open", json!({ "elementId": SOUND, "placementId": P1 }));
    let open = json!({ "open": true, "elementId": id_of(&h, SOUND), "editorId": opened["editorId"] });
    ok(&h, "window.panel.set", json!({ "panelId": "soundEditor", "visible": false }));
    let events = h.subscribe();
    let notices = |events: &std::sync::mpsc::Receiver<tt_executor::Event>| -> Vec<Value> {
        events.try_iter().filter(|e| e.name == "shell.soundEditor").map(|e| e.payload.clone()).collect()
    };
    ok(&h, "sound.editor.state.set", json!({ "currentFrame": 5 }));
    assert_eq!(notices(&events), vec![open.clone()], "state.set");
    ok(&h, "sound.placement.move", json!({ "placementId": P1, "startFrame": 3 }));
    assert_eq!(notices(&events), vec![open.clone()], "a working-copy edit");
    ok(&h, "sound.envelope.point.add", json!({ "placementId": P1, "time": 0.5, "left": 0.5, "right": 0.5 }));
    assert_eq!(notices(&events), vec![open.clone()], "an envelope edit");
    let env = with(
        &h,
        "sound.editor.state.set",
        json!({ "currentFrame": 7 }),
        tt_executor::InvokeOptions { dry_run: true, ..Default::default() },
    );
    assert_eq!(env.status, tt_executor::Status::Ok, "{env:?}");
    assert_eq!(notices(&events), Vec::<Value>::new(), "a dry run");
    err(&h, "sound.editor.state.set", json!({ "zoom": 101 }));
    assert_eq!(notices(&events), Vec::<Value>::new(), "a refusal");
    let panels = ok(&h, "window.panel.list", json!({}));
    let panel = panels.as_array().unwrap().iter().find(|p| p["panelId"] == "soundEditor").unwrap().clone();
    assert_eq!(panel["visible"], false, "{panel}");
}

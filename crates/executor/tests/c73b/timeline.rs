//! A particle effect's blocks on the Timeline (design note 7 §7): what its row says, the line between two blocks
//! dragged by the window, by a replay of the window's samples and by the command, and a block's keyframe moved.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::common::*;
use crate::swarm::*;

/// Snow over frames 1 to 12, hail with keyframes at 15, 20 and 30 over 13 to 36, rain over 37 to 48.
fn three() -> (ExecutorHandle, String, Vec<String>) {
    let h = empty();
    let (fx, first) = block(&h, "Flakes", "snow", json!({}));
    let mut ids = vec![first];
    for (frame, ty) in [(37, "rain"), (13, "hail")] {
        let b = ok(&h, "fx.block.add", json!({ "effectId": fx, "frame": frame, "type": ty, "seed": frame }));
        ids.insert(1, b["blockId"].as_str().unwrap().to_owned());
    }
    ok(&h, "fx.keyframe.add", json!({ "effectId": fx, "frame": 15 }));
    ok(&h, "fx.params.set", json!({ "effectId": fx, "frame": 20, "values": { "scale": 150 } }));
    ok(&h, "fx.params.set", json!({ "effectId": fx, "frame": 30, "values": { "scale": 90 } }));
    (h, fx, ids)
}

fn rows(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "timeline.rows.list", json!({}))["rows"].as_array().unwrap().clone()
}

fn row(h: &ExecutorHandle, fx: &str) -> (usize, Value) {
    rows(h).into_iter().enumerate().find(|(_, r)| r["elementId"] == fx).unwrap()
}

/// `[first, last]` of each block.
fn spans(h: &ExecutorHandle, fx: &str) -> Vec<(i64, i64)> {
    let n = |v: &Value| v.as_i64().unwrap();
    row(h, fx).1["blocks"].as_array().unwrap().iter().map(|b| (n(&b["start"]), n(&b["end"]))).collect()
}

fn layout(zoom: u32) -> Value {
    json!({ "surface": "tracks", "zoomLevel": zoom, "firstFrame": 1, "scrollTop": 0, "platform": "windows" })
}

/// Pixels of a frame at the zoom levels with a cell a frame.
fn cell(zoom: u32) -> f64 {
    f64::from([1, 2, 4, 6, 8, 12, 16, 24, 32, 48][zoom as usize])
}

fn at(h: &ExecutorHandle, fx: &str, x: f64) -> Value {
    json!({ "x": x, "y": (row(h, fx).0 as f64 + 0.7) * 22.0, "modifiers": [] })
}

fn press(h: &ExecutorHandle, zoom: u32, sample: &Value) -> Value {
    h.timing_gesture(Origin::User, json!({ "phase": "press", "layout": layout(zoom), "sample": sample })).unwrap()
}

fn release(h: &ExecutorHandle, grab: &Value, samples: &Value) -> Value {
    h.timing_gesture(Origin::User, json!({ "phase": "release", "grabId": grab["grabId"], "samples": samples })).unwrap()
}

fn abort(h: &ExecutorHandle, grab: &Value) {
    h.timing_gesture(Origin::User, json!({ "phase": "abort", "grabId": grab["grabId"] })).unwrap();
}

#[test]
fn a_row_names_its_blocks_and_their_keyframes() {
    let (h, fx, ids) = three();
    let r = row(&h, &fx).1;
    assert_eq!(
        r["blocks"],
        json!([
            { "blockId": ids[0], "start": 1, "end": 12, "type": "snow" },
            { "blockId": ids[1], "start": 13, "end": 36, "type": "hail" },
            { "blockId": ids[2], "start": 37, "end": 48, "type": "rain" },
        ])
    );
    let keys: Vec<(i64, &str)> = r["keyframes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| (k["frame"].as_i64().unwrap(), k["segmentAfter"].as_str().unwrap()))
        .collect();
    // The last one of a block leads to nothing: no line into the next block.
    assert_eq!(keys, [(15, "interpolated"), (20, "interpolated"), (30, "constant")]);
    // The window asks for a part of the scene: the blocks are whole, the keyframes those of the part.
    let part = ok(&h, "timeline.rows.list", json!({ "from": 18, "to": 25 }))["rows"][row(&h, &fx).0].clone();
    assert_eq!((&part["blocks"], part["keyframes"].as_array().unwrap().len()), (&r["blocks"], 1));
    // Nothing else has blocks.
    for other in rows(&h) {
        let particles = other["type"].as_str().unwrap().starts_with("particle");
        assert_eq!(other.get("blocks").is_some(), particles, "{other}");
    }
    // On a peg the keyframes of the effect show as its child's.
    let peg = ok(&h, "element.create", json!({ "type": "peg", "name": "Over" }))["elementIds"][0].clone();
    ok(&h, "element.parent.set", json!({ "elementIds": [fx], "parentId": peg }));
    let over = rows(&h).into_iter().find(|r| r["elementId"] == peg).unwrap();
    assert_eq!(over["childKeyframeFrames"], json!([15, 20, 30]));
}

/// The window's press and release, the replay of its samples on a scene of its own, and the command are one change.
#[test]
fn a_line_dragged_is_the_command() {
    let cw = cell(6);
    for (line, by, to) in [(1, 4, 17), (1, -5, 8), (1, -40, 2), (1, 40, 36), (2, -10, 27), (2, 5, 42)] {
        let (window, fx, ids) = three();
        let first = spans(&window, &fx)[line].0;
        let edge = (first - 1) as f64 * cw;
        let samples = json!([at(&window, &fx, edge), at(&window, &fx, edge + f64::from(by) * cw)]);
        let before = ok(&window, "edit.history.get", json!({}))["position"].as_i64().unwrap();
        let grab = press(&window, 6, &samples[0]);
        assert_eq!(
            grab["target"],
            json!({ "kind": "blockEdge", "row": row(&window, &fx).0, "element": fx, "block": ids[line], "frame": first })
        );
        let out = release(&window, &grab, &samples);
        assert_eq!(
            out["plan"]["commands"],
            json!([["fx.block.set", { "blockId": ids[line], "values": { "firstFrame": to } }]])
        );
        assert_eq!(out["envelopes"][0]["status"], "ok", "{out}");
        assert_eq!(ok(&window, "edit.history.get", json!({}))["position"], before + 1, "one step");
        assert_eq!(spans(&window, &fx)[line].0, to);
        assert_eq!(spans(&window, &fx)[line - 1].1, to - 1);

        let (replay, fx2, ids2) = three();
        replay.timing_replay(Origin::User, layout(6), samples, true).unwrap();
        let (direct, fx3, ids3) = three();
        ok(&direct, "fx.block.set", json!({ "blockId": ids3[line], "values": { "firstFrame": to } }));
        let state = |h: &ExecutorHandle, fx: &str, ids: &[String]| {
            let blocks: Vec<Value> = ids
                .iter()
                .map(|b| {
                    let mut b = ok(h, "fx.block.get", json!({ "blockId": b }));
                    b["id"] = Value::Null;
                    b
                })
                .collect();
            (spans(h, fx), blocks, row(h, fx).1["keyframes"].clone())
        };
        assert_eq!(state(&window, &fx, &ids), state(&replay, &fx2, &ids2));
        assert_eq!(state(&window, &fx, &ids), state(&direct, &fx3, &ids3));
        // The keyframes that went are named, as the command names them.
        let warned =
            out["envelopes"][0]["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "fx.keyframesDropped");
        assert_eq!(warned, (line, to) == (1, 17) || (line, to) == (1, 36) || (line, to) == (2, 27), "{line} {to}");
    }
}

/// A click on a line is a click on the bar, and a line not moved is no step.
#[test]
fn a_line_pressed_and_let_go_changes_nothing() {
    let (h, fx, _) = three();
    let edge = 12.0 * cell(6);
    let before = ok(&h, "edit.history.get", json!({}))["position"].clone();
    for dx in [0.0, 1.0, 6.0] {
        let samples = json!([at(&h, &fx, edge + 4.0), at(&h, &fx, edge + 4.0 + dx)]);
        let grab = press(&h, 6, &samples[0]);
        assert_eq!(grab["target"]["kind"], "blockEdge");
        let out = release(&h, &grab, &samples);
        if dx < 4.0 {
            assert_eq!(out["plan"]["commands"][1], json!(["xsheet.currentCell.set", { "elementId": fx, "frame": 13 }]));
        } else {
            assert_eq!(out["plan"]["kind"], "nothing", "{out}");
        }
    }
    assert_eq!(ok(&h, "edit.history.get", json!({}))["position"], before);
}

/// The line is the block that was pressed (E-23): whatever changed the blocks meanwhile, nothing is done and the line says
/// why.
#[test]
fn blocks_changed_under_the_drag_cancel_it() {
    /// The parameters of a change, from the effect and its blocks.
    type Params = fn(&str, &[String]) -> Value;
    let changes: [(&str, Params); 5] = [
        ("fx.block.remove", |fx, _| json!({ "effectId": fx, "frame": 20 })),
        ("fx.block.remove", |fx, _| json!({ "effectId": fx, "frame": 1 })),
        ("fx.block.set", |_, ids| json!({ "blockId": ids[2], "values": { "firstFrame": 30 } })),
        ("fx.keyframe.add", |fx, _| json!({ "effectId": fx, "frame": 25 })),
        ("element.delete", |fx, _| json!({ "elementIds": [fx] })),
    ];
    for (command, params) in changes {
        let (h, fx, ids) = three();
        let edge = 12.0 * cell(6);
        let samples = json!([at(&h, &fx, edge), at(&h, &fx, edge + 64.0)]);
        let grab = press(&h, 6, &samples[0]);
        ok(&h, command, params(&fx, &ids));
        let before = ok(&h, "edit.history.get", json!({}))["position"].clone();
        let out = release(&h, &grab, &samples);
        assert_eq!(out["error"]["code"], "timeline.targetChanged", "{command}: {out}");
        assert_eq!(ok(&h, "edit.history.get", json!({}))["position"], before);
    }
    // What has nothing to do with the blocks does not cancel it.
    let (h, fx, _) = three();
    let edge = 12.0 * cell(6);
    let samples = json!([at(&h, &fx, edge), at(&h, &fx, edge + 64.0)]);
    let grab = press(&h, 6, &samples[0]);
    ok(&h, "element.rename", json!({ "elementId": fx, "name": "Fall" }));
    assert_eq!(release(&h, &grab, &samples)["envelopes"][0]["status"], "ok");
}

/// Ruling G-58 condition 8: where the blocks are too short to aim between, the bar is moved and sized as any other, and
/// where they are not, their lines are there again.
#[test]
fn a_bar_of_forty_short_blocks_is_moved_and_sized() {
    let h = empty();
    let (fx, first) = block(&h, "Flakes", "snow", json!({}));
    ok(&h, "fx.block.set", json!({ "blockId": first, "values": { "duration": 120 } }));
    for k in (1..40).rev() {
        ok(&h, "fx.block.add", json!({ "effectId": fx, "frame": 1 + 3 * k }));
    }
    assert_eq!(spans(&h, &fx).len(), 40);
    // Three frames of 2 px: under 8. Every point between the bar's two handles is its body.
    let end = 120.0 * cell(2) / 2.0;
    for px in 6..(end as i64 - 6) {
        let grab = press(&h, 2, &at(&h, &fx, px as f64));
        assert_eq!(grab["target"]["kind"], "barBody", "{px}");
        abort(&h, &grab);
    }
    let ends = [(0.0, "barStart"), (end, "barEnd")];
    for (x, kind) in ends {
        let grab = press(&h, 2, &json!({ "x": x, "y": (row(&h, &fx).0 as f64 + 0.7) * 22.0 }));
        assert_eq!(grab["target"]["kind"], kind);
        abort(&h, &grab);
    }
    let samples = json!([at(&h, &fx, end / 2.0), at(&h, &fx, end / 2.0 + 20.0)]);
    let grab = press(&h, 2, &samples[0]);
    assert_eq!(release(&h, &grab, &samples)["envelopes"][0]["status"], "ok");
    assert_eq!((spans(&h, &fx)[0], spans(&h, &fx)[39]), ((11, 13), (128, 130)), "moved by ten frames");
    // At 16 px a frame a block has 48: its line is there, and half of it at least is still the bar's.
    let cw = cell(6);
    let kinds: Vec<String> = (0..48)
        .map(|dx| {
            let grab = press(&h, 6, &at(&h, &fx, 13.0 * cw + f64::from(dx)));
            abort(&h, &grab);
            grab["target"]["kind"].as_str().unwrap().to_owned()
        })
        .collect();
    let count = |kind: &str| kinds.iter().filter(|k| *k == kind).count();
    assert_eq!((count("blockEdge"), count("barBody")), (13, 35), "{kinds:?}");
}

/// A block's keyframe moves with all its values, by the rules of every other, and not out of its block.
#[test]
fn a_blocks_keyframe_moves() {
    let (h, fx, ids) = three();
    let scale =
        |h: &ExecutorHandle, b: &str| ok(h, "fx.block.get", json!({ "blockId": b }))["dynamic"]["scale"].clone();
    let was = scale(&h, &ids[1]);
    let cw = cell(6);
    // By the window: the symbol wins over the line beside it.
    let x = |f: f64| (f - 0.5) * cw;
    let samples = json!([at(&h, &fx, x(20.0)), at(&h, &fx, x(24.0))]);
    let grab = press(&h, 6, &samples[0]);
    assert_eq!(grab["target"]["kind"], "keyframe");
    let out = release(&h, &grab, &samples);
    assert_eq!(out["envelopes"][0]["status"], "ok", "{out}");
    let mut want = was.clone();
    want["keyframes"][1]["frame"] = json!(24);
    assert_eq!(scale(&h, &ids[1]), want);
    let b = ok(&h, "fx.block.get", json!({ "blockId": ids[1] }));
    for (name, p) in b["dynamic"].as_object().unwrap() {
        let frames: Vec<&Value> = p["keyframes"].as_array().unwrap().iter().map(|k| &k["frame"]).collect();
        assert_eq!(frames, [15, 24, 30], "{name}");
    }
    ok(&h, "edit.undo", json!({}));
    assert_eq!(scale(&h, &ids[1]), was);
    for (from, to, code) in [
        (20, 30, "anim.keyExists"),
        (20, 31, "anim.frameInvalid"),
        (20, 14, "anim.frameInvalid"),
        (15, 12, "anim.frameInvalid"),
        (30, 37, "anim.frameInvalid"),
        (21, 22, "anim.frameInvalid"),
        (0, 5, "anim.frameInvalid"),
        (i64::MIN, i64::MAX, "anim.frameInvalid"),
        (20, i64::MAX, "anim.frameInvalid"),
    ] {
        let p = json!({ "nodeId": fx, "fromFrame": from, "toFrame": to });
        assert_eq!(err(&h, "anim.key.move", p).code, code, "{from} to {to}");
    }
    let one = json!({ "nodeId": fx, "fromFrame": 20, "toFrame": 22, "channels": ["scale"] });
    assert_eq!(err(&h, "anim.key.move", one).code, "anim.channelUnsupported");
    assert_eq!(scale(&h, &ids[1]), was);
    ok(&h, "anim.key.move", json!({ "nodeId": fx, "fromFrame": 20, "toFrame": 20 }));
    assert_eq!(scale(&h, &ids[1]), was);
}

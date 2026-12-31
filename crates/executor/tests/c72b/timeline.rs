//! The Timeline with effects (06 §2.7, §8.1 item 4; 04 lines 202 to 209; design note 5 §4): the rows' keyframe markers,
//! and the drops into and out of a mask, which use the parameter elements' commands.

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

use crate::common::*;
use crate::support::*;

fn rows(h: &ExecutorHandle) -> Vec<Value> {
    ok(h, "timeline.rows.list", json!({ "sceneId": INTRO }))["rows"].as_array().cloned().unwrap()
}

fn id_of(h: &ExecutorHandle, name: &str) -> String {
    ok(h, "element.get", json!({ "elementId": el(name) }))["id"].as_str().unwrap().to_owned()
}

fn parent(h: &ExecutorHandle, id: &str) -> Value {
    ok(h, "element.get", json!({ "elementId": id }))["parentId"].clone()
}

/// The row of `id` dragged to `part` of the height of `to`'s row: the plan's commands, and the commit's envelope status.
fn drag(h: &ExecutorHandle, id: &str, to: &str, part: f64) -> (Value, Value) {
    ok(h, "element.select", json!({ "elementIds": [id], "mode": "replace" }));
    let at = |x: &str| rows(h).iter().position(|r| r["elementId"] == x).unwrap() as f64 * 22.0;
    let layout = json!({ "surface": "layers", "zoomLevel": 6, "firstFrame": 1, "scrollTop": 0, "platform": "windows" });
    let press = json!({ "x": 40.0, "y": at(id) + 11.0, "modifiers": [] });
    let drop = json!({ "x": 40.0, "y": at(to) + 22.0 * part, "modifiers": [] });
    let out = h.timing_replay(Origin::User, layout, json!([press, drop]), true).unwrap();
    (out["plan"]["commands"].clone(), out)
}

/// A clip over Top; its mask's id.
fn clip(h: &ExecutorHandle) -> (String, String) {
    let clip = over(h, "clipping", "Pane", &["Top"], json!({}));
    let mask = ok(h, "fx.get", json!({ "effectId": clip }))["slots"][0]["elementId"].as_str().unwrap().to_owned();
    (clip, mask)
}

#[test]
fn an_effects_keyframes_are_markers_of_its_row_and_of_its_parents() {
    let h = squares();
    let blur = over(&h, "blur", "Haze", &["Top"], json!({ "radius": 4 }));
    ok(&h, "element.timing.set", json!({ "elementIds": [blur], "start": 3, "duration": 20 }));
    lift(&h, "Haze", "Raise");
    let row = |h: &ExecutorHandle, id: &str| rows(h).into_iter().find(|r| r["elementId"] == id).unwrap();
    assert_eq!(row(&h, &blur)["keyframes"], json!([]));
    for (frame, radius) in [(5, 0), (12, 9)] {
        if frame == 5 {
            ok(&h, "fx.keyframe.add", json!({ "effectId": blur, "frame": frame }));
        }
        ok(&h, "fx.params.set", json!({ "effectId": blur, "frame": frame, "values": { "radius": radius } }));
    }
    let keys = row(&h, &blur)["keyframes"].as_array().cloned().unwrap();
    let frames: Vec<&Value> = keys.iter().map(|k| &k["frame"]).collect();
    // The kernel's own list of the effect's keyframes, in scene frames.
    let got = ok(&h, "fx.get", json!({ "effectId": blur }));
    let want: Vec<&Value> =
        got["dynamic"]["radius"]["keyframes"].as_array().unwrap().iter().map(|k| &k["frame"]).collect();
    assert_eq!(frames, want, "{keys:?}");
    assert!(keys.iter().all(|k| k["channels"] == json!([])), "{keys:?}");
    let peg = id_of(&h, "Raise");
    assert_eq!(row(&h, &peg)["childKeyframeFrames"], json!(want));
}

#[test]
fn a_keyframe_of_an_effect_dragged_in_the_tracks_moves_every_parameter() {
    let h = squares();
    let blur = over(&h, "blur", "Haze", &["Top"], json!({ "radius": 4, "radial": false, "angle": 10 }));
    ok(&h, "fx.keyframe.add", json!({ "effectId": blur, "frame": 5 }));
    let at = rows(&h).iter().position(|r| r["elementId"] == json!(blur)).unwrap() as f64;
    let z =
        serde_json::from_str::<Value>(include_str!("../../../../desktop/src/timeline/timeline-layout.json")).unwrap();
    let zoom = &z["zoomLevels"][6];
    let per = zoom["cellWidth"].as_f64().unwrap() / zoom["framesPerCell"].as_f64().unwrap_or(1.0);
    let layout = json!({ "surface": "tracks", "zoomLevel": 6, "firstFrame": 1, "scrollTop": 0, "platform": "windows" });
    let x = |frame: f64| (frame - 0.5) * per;
    let y = at * 22.0 + 11.0;
    let samples = json!([{ "x": x(5.0), "y": y, "modifiers": [] }, { "x": x(9.0), "y": y, "modifiers": [] }]);
    let out = h.timing_replay(Origin::User, layout, samples, true).unwrap();
    assert_eq!(out["plan"]["commands"][0][0], "anim.key.move", "{out}");
    let got = ok(&h, "fx.get", json!({ "effectId": blur }));
    for p in ["radius", "angle"] {
        assert_eq!(got["dynamic"][p]["keyframes"][0]["frame"], 9, "{p}: {got}");
        assert_eq!(got["dynamic"][p]["keyframes"].as_array().unwrap().len(), 1, "{p}: {got}");
    }
}

#[test]
fn a_row_dropped_on_a_mask_goes_into_it_and_one_dragged_out_leaves_it() {
    let h = squares();
    let (window, mask) = clip(&h);
    let low = id_of(&h, "Low");
    let (plan, _) = drag(&h, &low, &mask, 0.5);
    assert_eq!(plan, json!([["fx.paramElement.add", { "effectId": window, "slot": "mask", "elementIds": [low] }]]));
    assert_eq!(parent(&h, &low), json!(mask));
    // Directly above the effect: what the command does without a parent.
    let (plan, _) = drag(&h, &low, &window, 0.1);
    assert_eq!(plan, json!([["fx.paramElement.remove", { "effectId": window, "slot": "mask", "elementIds": [low] }]]));
    assert_eq!(parent(&h, &low), Value::Null);
    let order: Vec<Value> = rows(&h).iter().map(|r| r["elementId"].clone()).collect();
    let place = |id: &str| order.iter().position(|x| x == id).unwrap();
    assert_eq!(place(&low) + 1, place(&window), "{order:?}");
    // Onto a peg: the command names it.
    ok(&h, "element.create", json!({ "type": "peg", "name": "Upper", "sceneId": INTRO }));
    let arm = id_of(&h, "Upper");
    drag(&h, &low, &mask, 0.5);
    let (plan, _) = drag(&h, &low, &arm, 0.5);
    let want = json!({ "effectId": window, "slot": "mask", "elementIds": [low], "newParentId": arm });
    assert_eq!(plan, json!([["fx.paramElement.remove", want]]));
    assert_eq!(parent(&h, &low), json!(arm));
}

#[test]
fn a_drop_between_a_masks_rows_takes_that_place() {
    let h = squares();
    let (window, mask_id) = clip(&h);
    ok(&h, "element.create", json!({ "type": "peg", "name": "Upper", "sceneId": INTRO }));
    ok(&h, "element.create", json!({ "type": "peg", "name": "Lower", "sceneId": INTRO }));
    mask(&h, &window, &["Upper", "Lower"]);
    let (low, leg) = (id_of(&h, "Low"), id_of(&h, "Lower"));
    let (plan, _) = drag(&h, &low, &leg, 0.1);
    let want = json!({ "effectId": window, "slot": "mask", "elementIds": [low], "index": 1 });
    assert_eq!(plan, json!([["fx.paramElement.add", want]]));
    let slots = ok(&h, "fx.get", json!({ "effectId": window }))["slots"].clone();
    assert_eq!(slots[0]["attachedIds"], json!([id_of(&h, "Upper"), low, leg]), "{slots}");
    assert_eq!(parent(&h, &low), json!(mask_id));
}

#[test]
fn a_sound_dropped_on_a_mask_is_refused_with_the_reason_and_nothing_moves() {
    let h = squares();
    let (_, mask) = clip(&h);
    ok(&h, "element.create", json!({ "type": "sound", "name": "Walking", "sceneId": INTRO }));
    let steps = id_of(&h, "Walking");
    let steps_now = || ok(&h, "edit.history.get", json!({}))["position"].clone();
    let before = steps_now();
    let (plan, out) = drag(&h, &steps, &mask, 0.5);
    assert_eq!(plan[0][0], "fx.paramElement.add");
    assert!(out.to_string().contains("fx.invalidAttachment"), "{out}");
    assert_eq!(steps_now(), before);
    assert_eq!(parent(&h, &steps), Value::Null);
}

/// An effect's row says when it acts and why it does not (06 §2.7; design note 5 §4, ruling G-43), and the picture agrees.
#[test]
fn an_effects_row_says_when_it_acts() {
    let h = squares();
    let (clip, mask) = clip(&h);
    ok(&h, "element.timing.set", json!({ "elementIds": [clip], "start": 5, "duration": 8 }));
    let says = |frame: i64| {
        ok(&h, "timeline.currentFrame.set", json!({ "frame": frame }));
        let r = rows(&h).into_iter().find(|r| r["elementId"] == json!(clip)).unwrap();
        r["effect"].clone()
    };
    let span = json!({ "start": 5, "end": 12 });
    for (frame, active) in [(4, false), (5, true), (12, true), (13, false)] {
        let why = if active { Value::Null } else { json!("outsideItsFrames") };
        assert_eq!(says(frame), json!({ "active": active, "frames": span, "why": why }), "{frame}");
        let d = ok(&h, "fx.params.get", json!({ "effectId": clip, "frame": frame }))["derived"]["active"].clone();
        assert_eq!(d, json!(active), "fx.params.get at {frame}");
    }
    let never = |why: &str| json!({ "active": false, "frames": null, "why": why });
    let show = |id: &str, on: bool| {
        let p = json!({ "elementIds": [id], "scope": "scene", "visible": on });
        ok(&h, "element.visibility.set", p);
    };
    show(&mask, false);
    assert_eq!(says(6), never("parametersHidden"));
    // Also while the parameter rows are not listed.
    ok(&h, "timeline.effectParameterRows.set", json!({ "visible": false }));
    assert!(rows(&h).iter().all(|r| r["elementId"] != json!(mask)));
    assert_eq!(says(6), never("parametersHidden"));
    show(&clip, false);
    assert_eq!(says(6), never("hidden"));
    show(&mask, true);
    show(&clip, true);
    let told = h.subscribe();
    ok(&h, "fx.allEffects.set", json!({ "enabled": false }));
    let told = told.try_iter().any(|e| e.name == "anim.display.changed" && e.payload["option"] == "effects");
    assert!(told, "the window reads the rows again at this");
    assert_eq!(says(6), never("switchedOff"));
    ok(&h, "fx.allEffects.set", json!({ "enabled": true }));
    assert_eq!(says(6)["active"], json!(true));
    // Under a hidden parent.
    let peg = ok(&h, "element.create", json!({ "sceneId": INTRO, "type": "peg", "name": "Over" }));
    let peg = peg["elementIds"][0].as_str().unwrap().to_owned();
    ok(&h, "element.parent.set", json!({ "elementIds": [clip], "parentId": peg }));
    show(&peg, false);
    assert_eq!(says(6), never("hidden"));
    // Nothing but an effect has it.
    assert!(
        rows(&h).iter().filter(|r| r["type"] == "drawing" || r["type"] == "peg").all(|r| r.get("effect").is_none())
    );
}

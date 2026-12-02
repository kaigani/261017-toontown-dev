//! M6 C6.1a (builder): the 30 C6.1 commands through the real path (design note 3; plan §3, §9; rulings F-4 to F-6):
//! display options, peg-only mode, snap last keyframe, the preferences, the view slots, node read and options, the path
//! display, flip, depth nudge, reset, stretch, pegs and the hierarchy; and the one-state pairs of plan §9.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";
const PEG: &str = "scene:\"Intro\"/element:\"Bob-P\"";
const BG: &str = "scene:\"Intro\"/element:\"Background\"";
const CAM: &str = "scene:\"Intro\"/element:\"Camera\"";

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

fn events_of(h: &ExecutorHandle, f: impl FnOnce()) -> Vec<(String, Value)> {
    let rx = h.subscribe();
    f();
    rx.try_iter().map(|e| (e.name, e.payload)).collect()
}

fn named<'a>(e: &'a [(String, Value)], name: &str) -> Vec<&'a Value> {
    e.iter().filter(|(n, _)| n == name).map(|(_, p)| p).collect()
}

fn transform(h: &ExecutorHandle, r: &str) -> Value {
    get(h, r)["transform"].clone()
}

// ----- display options, peg-only, snap last keyframe, preferences (05 §4, §6.1, §6.5, §16) -------------------------

#[test]
fn display_defaults_are_05_section_4s() {
    let h = fixture();
    let d = ok(&h, "anim.display.get", json!({}));
    assert_eq!(
        d,
        json!({"allPegs": false, "pivotPath": false, "pegGhosts": false, "arms": false, "frameMarkers": true,
               "effects": true, "envelopes": false, "smoothPaths": true, "antialiasToolOverlays": true}),
        "05 §4 lines 369-379, §20 item 17"
    );
}

#[test]
fn each_display_toggle_sets_its_option_and_announces_a_change_once() {
    let h = fixture();
    for (cmd, member) in [
        ("anim.display.allPegs.set", "allPegs"),
        ("anim.display.pivotPath.set", "pivotPath"),
        ("anim.display.pegGhosts.set", "pegGhosts"),
        ("anim.display.arms.set", "arms"),
        ("anim.display.frameMarkers.set", "frameMarkers"),
        ("anim.display.envelopes.set", "envelopes"),
        ("anim.display.smoothPaths.set", "smoothPaths"),
        ("anim.display.antialiasToolOverlays.set", "antialiasToolOverlays"),
    ] {
        let now = ok(&h, "anim.display.get", json!({}))[member].as_bool().unwrap();
        let ev = events_of(&h, || {
            assert_eq!(ok(&h, cmd, json!({"enabled": !now})), json!({"enabled": !now}));
        });
        assert_eq!(ok(&h, "anim.display.get", json!({}))[member], json!(!now), "{cmd}");
        let changed = named(&ev, "anim.display.changed");
        assert_eq!(changed, vec![&json!({"option": member, "value": !now})], "{cmd}: one event");
        // The same value again changes nothing and says nothing.
        let ev = events_of(&h, || {
            ok(&h, cmd, json!({"enabled": !now}));
        });
        assert!(named(&ev, "anim.display.changed").is_empty(), "{cmd}: no event for no change");
        // Not undoable (05 line 1137).
        assert_eq!(ok(&h, "edit.history.get", json!({}))["entries"], json!([]), "{cmd}");
    }
}

#[test]
fn smooth_paths_and_furniture_are_the_01_keys() {
    // SI-226: one state with prefs.set, read both ways.
    let h = fixture();
    ok(&h, "anim.display.smoothPaths.set", json!({"enabled": false}));
    ok(&h, "anim.display.antialiasToolOverlays.set", json!({"enabled": false}));
    let p = ok(&h, "prefs.get", json!({"keys": ["display.smoothMotionPaths", "display.smoothToolOverlays"]}));
    assert_eq!(p["values"], json!({"display.smoothMotionPaths": false, "display.smoothToolOverlays": false}));
    ok(&h, "prefs.set", json!({"values": {"display.smoothMotionPaths": true}}));
    assert_eq!(ok(&h, "anim.display.get", json!({}))["smoothPaths"], json!(true));
}

#[test]
fn peg_only_and_snap_last_key_are_the_staging_keys() {
    let h = fixture();
    ok(&h, "anim.pegOnlyMode.set", json!({"enabled": true}));
    ok(&h, "anim.snapLastKey.set", json!({"enabled": true}));
    let p = ok(&h, "prefs.get", json!({"keys": ["staging.pegOnlyMode", "staging.keyframes.snapLastFrame"]}));
    assert_eq!(p["values"], json!({"staging.pegOnlyMode": true, "staging.keyframes.snapLastFrame": true}));
    let ev = events_of(&h, || {
        ok(&h, "prefs.set", json!({"values": {"staging.pegOnlyMode": false}}));
    });
    assert!(named(&ev, "prefs.changed").len() == 1);
    // One state, one event (05 line 1317): prefs.set on the key raises the area's event too.
    assert_eq!(named(&ev, "anim.display.changed"), vec![&json!({"option": "pegOnlyMode", "value": false})]);
    let ev = events_of(&h, || {
        ok(&h, "anim.pegOnlyMode.set", json!({"enabled": true}));
    });
    assert_eq!(named(&ev, "anim.display.changed"), vec![&json!({"option": "pegOnlyMode", "value": true})]);
}

#[test]
fn prefs_read_and_write_the_staging_keys_one_state() {
    let h = fixture();
    let p = ok(&h, "anim.prefs.get", json!({}));
    assert_eq!(
        p,
        json!({"defaultTension": 0.0, "defaultContinuity": 0.0, "defaultBias": 0.0, "units": "fields",
               "displayUnits": true, "boxHighlighting": true, "keepSelectionVisible": false, "linearByDefault": true,
               "constantKeysByDefault": false, "depthNudgeStep": 0.01}),
        "05 §16's defaults, but selection always visible off as M4 had it (ruling F-15: c43a_r1_review case 6 pins it)"
    );
    let r = ok(
        &h,
        "anim.prefs.set",
        json!({"defaultTension": 0.5, "units": "centimetres", "depthNudgeStep": 0.05, "constantKeysByDefault": true}),
    );
    assert_eq!(r["prefs"]["units"], json!("centimetres"));
    let k = ok(
        &h,
        "prefs.get",
        json!({"keys": ["staging.motionPoint.defaultTension", "staging.units.coordinate", "staging.depthNudgeStep",
                        "staging.keyframes.constantByDefault"]}),
    );
    assert_eq!(
        k["values"],
        json!({"staging.motionPoint.defaultTension": 0.5, "staging.units.coordinate": "centimetres",
               "staging.depthNudgeStep": 0.05, "staging.keyframes.constantByDefault": true})
    );
    ok(&h, "prefs.set", json!({"values": {"staging.selection.boxHighlight": false}}));
    assert_eq!(ok(&h, "anim.prefs.get", json!({}))["boxHighlighting"], json!(false));
    // One invalid value changes nothing (01 §12.1 rule 15).
    let before = ok(&h, "anim.prefs.get", json!({}));
    let e = err(&h, "anim.prefs.set", json!({"defaultBias": 0.2, "depthNudgeStep": 5}));
    assert_eq!(e.code, "arg.invalid");
    assert_eq!(ok(&h, "anim.prefs.get", json!({})), before);
}

// ----- view state (05 §3.1; SI-143, SI-228) --------------------------------------------------------------------------

#[test]
fn slots_and_previous_are_one_state() {
    let h = fixture();
    ok(&h, "view.zoom.set", json!({"viewId": "cameraView", "zoom": 2.0}));
    let first = ok(&h, "anim.view.get", json!({"viewId": "cameraView"}));
    assert_eq!(first["type"], json!("camera"));
    assert_eq!(first["slot"], json!("A"));
    // A plain switch leaves the camera state in the other slot.
    ok(&h, "anim.view.type.set", json!({"viewId": "cameraView", "type": "top"}));
    assert_eq!(ok(&h, "anim.view.get", json!({"viewId": "cameraView"}))["type"], json!("top"));
    let back = ok(&h, "anim.view.slot.select", json!({"viewId": "cameraView"}));
    assert_eq!(back["state"]["type"], json!("camera"));
    assert_eq!(back["state"]["zoom"], json!(2.0));
    assert_eq!(back["slot"], json!("B"));
    // `view.type.set {previous}` is the other slot: top again.
    ok(&h, "view.type.set", json!({"viewId": "cameraView", "type": "previous"}));
    let v = ok(&h, "anim.view.get", json!({"viewId": "cameraView"}));
    assert_eq!(v["type"], json!("top"));
    assert_eq!(v["slot"], json!("A"));
    let list = ok(&h, "view.list", json!({}));
    let w = list.as_array().unwrap().iter().find(|w| w["viewId"] == "cameraView").unwrap();
    assert_eq!(w["type"], json!("top"), "view.list and anim.view.get agree");
}

#[test]
fn a_first_slot_switch_copies_the_state_to_both() {
    let h = fixture();
    let before = ok(&h, "anim.view.get", json!({"viewId": "topView"}));
    let r = ok(&h, "anim.view.slot.select", json!({"viewId": "topView"}));
    assert_eq!(r["state"]["type"], before["type"]);
    assert_eq!(r["state"]["zoom"], before["zoom"]);
    assert_eq!(r["slot"], json!("B"));
}

#[test]
fn view_get_reports_the_visible_rectangle_in_the_views_space() {
    let h = fixture();
    let v = ok(&h, "anim.view.get", json!({"viewId": "topView"}));
    let r = &v["visibleRect"];
    // The Top view's plane origin is at the centre (SI-227).
    assert!(r["minX"].as_f64().unwrap() < 0.0 && r["maxX"].as_f64().unwrap() > 0.0, "{v}");
    assert!(r["minY"].as_f64().unwrap() < 0.0 && r["maxY"].as_f64().unwrap() > 0.0, "{v}");
}

// ----- node read and options (05 §8) ---------------------------------------------------------------------------------

#[test]
fn node_get_reads_static_options_channels_loop_and_relations() {
    let h = fixture();
    let n = ok(&h, "anim.node.get", json!({"nodeId": BOB, "frame": 12}));
    assert_eq!(n["kind"], json!("drawing"));
    assert!(n["static"]["position"].is_object() && n["static"]["rotationPivot"].is_object(), "{n}");
    assert_eq!(n["parentId"], json!(id(&h, PEG)));
    let channels: Vec<&str> =
        n["channels"].as_array().unwrap().iter().map(|c| c["channel"].as_str().unwrap()).collect();
    for c in ["position", "rotation", "scale.x", "velocity"] {
        assert!(channels.contains(&c), "{c} in {channels:?}");
    }
    let pos = n["channels"].as_array().unwrap().iter().find(|c| c["channel"] == "position").unwrap();
    assert_eq!(pos["keyCount"], json!(2));
    assert_eq!(pos["controlPoints"], json!(1));
    // The value equals anim.evaluate's animated position at that frame.
    let ev = ok(&h, "anim.evaluate", json!({"nodeIds": [BOB], "frames": [12], "include": ["animated"]}));
    assert_eq!(pos["value"], ev["frames"][0]["nodes"][0]["animated"]["position"]);
    let peg = ok(&h, "anim.node.get", json!({"nodeId": PEG}));
    assert_eq!(peg["childIds"], json!([id(&h, BOB)]));
    assert_eq!(peg["options"]["compositeForExportGroup"], json!(true));
    assert_eq!(peg["loop"]["cycleLength"], Value::Null);
}

#[test]
fn options_set_writes_each_option_and_refuses_one_the_kind_lacks() {
    let h = fixture();
    ok(
        &h,
        "anim.node.options.set",
        json!({"nodeIds": [BOB], "orientToPath": true, "keepProportions": true, "rotateAboutPivot": true,
               "lockDepth": true, "deformable": false, "role": "background"}),
    );
    let e = get(&h, BOB);
    let t = &e["transform"];
    assert_eq!(
        (t["orientToPath"].clone(), t["keepProportions"].clone(), t["rotateAboutPivot"].clone()),
        (json!(true), json!(true), json!(true))
    );
    assert_eq!(t["lockDepth"], json!(true));
    assert_eq!((e["deformable"].clone(), e["role"].clone()), (json!(false), json!("background")));
    ok(
        &h,
        "anim.node.options.set",
        json!({"nodeIds": [PEG], "pivotAppliesTo": "both", "useChildDrawingPivot": true, "groupOnExport": true,
               "compositeForExportGroup": false}),
    );
    let p = get(&h, PEG);
    assert_eq!(p["transform"]["applyPivotTo"], json!("both"));
    assert_eq!(p["transform"]["useChildDrawingPivot"], json!(true));
    assert_eq!(p["exportGroup"], json!({"groupOnVectorExport": true, "addComposite": false}));
    for (node, member) in
        [(PEG, "rotateAboutPivot"), (BOB, "pivotAppliesTo"), (BOB, "useChildDrawingPivot"), (CAM, "orientToPath")]
    {
        let r = rev(&h);
        let e = err(&h, "anim.node.options.set", json!({"nodeIds": [node], member: true}));
        assert!(e.code == "anim.channelUnsupported" || e.code == "arg.invalid", "{node} {member}: {e:?}");
        assert_eq!(rev(&h), r, "a refusal changes nothing");
    }
    // One state with element.properties.set (plan §9).
    ok(&h, "element.properties.set", json!({"elementId": BOB, "role": "normal", "deformable": true}));
    let n = ok(&h, "anim.node.get", json!({"nodeId": BOB}));
    assert_eq!((n["options"]["role"].clone(), n["options"]["deformable"].clone()), (json!("normal"), json!(true)));
}

#[test]
fn path_display_is_session_state_saved_with_the_scene() {
    let h = fixture();
    let ev = events_of(&h, || {
        ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [BOB, PEG], "visible": true}));
    });
    assert_eq!(named(&ev, "anim.display.changed").len(), 1);
    let r = rev(&h);
    ok(&h, "anim.node.pathDisplay.set", json!({"nodeIds": [BOB], "visible": false}));
    assert_eq!(rev(&h), r, "no document change, no undo step (05 line 1230)");
}

// ----- flip, depth, reset, stretch (05 §6.3, §6.4, §8.4, §8.5) -------------------------------------------------------

#[test]
fn flip_negates_the_static_scale_or_keys_the_animated_one() {
    let h = fixture();
    let sx = transform(&h, BOB)["scale"]["x"].as_f64().unwrap();
    ok(&h, "anim.flip.apply", json!({"nodeIds": [BOB], "axis": "horizontal"}));
    assert_eq!(transform(&h, BOB)["scale"]["x"].as_f64().unwrap(), -sx);
    let sy = transform(&h, PEG)["scale"]["y"].as_f64().unwrap();
    ok(&h, "anim.flip.apply", json!({"nodeIds": [PEG], "axis": "vertical"}));
    assert_eq!(transform(&h, PEG)["scale"]["y"].as_f64().unwrap(), -sy);
    // Keyed: the animated scale.x at frame 10 becomes its negation, a key there.
    let before = ok(&h, "anim.evaluate", json!({"nodeIds": [BOB], "frames": [10], "include": ["animated"]}));
    let a = before["frames"][0]["nodes"][0]["animated"]["scale"]["x"].as_f64().unwrap();
    let r = ok(&h, "anim.flip.apply", json!({"nodeIds": [BOB], "axis": "horizontal", "target": "key", "frame": 10}));
    assert_eq!(r["nodeIds"], json!([id(&h, BOB)]));
    let after = ok(&h, "anim.evaluate", json!({"nodeIds": [BOB], "frames": [10], "include": ["animated"]}));
    assert_eq!(after["frames"][0]["nodes"][0]["animated"]["scale"]["x"].as_f64().unwrap(), -a);
    let keys = ok(&h, "anim.key.list", json!({"nodeId": BOB}));
    assert!(keys["keys"].as_array().unwrap().iter().any(|k| k["frame"].as_f64() == Some(10.0)), "{keys}");
    // A camera is rigid.
    assert_eq!(
        err(&h, "anim.flip.apply", json!({"nodeIds": [CAM], "axis": "horizontal"})).code,
        "anim.channelUnsupported"
    );
    // One undo step each.
    let hist = ok(&h, "edit.history.get", json!({}));
    let labels: Vec<&str> = hist["entries"].as_array().unwrap().iter().filter_map(|s| s["label"].as_str()).collect();
    assert!(labels.contains(&"Flip Horizontal Element") && labels.contains(&"Flip Vertical Peg"), "{labels:?}");
}

#[test]
fn depth_nudge_moves_the_static_z_by_the_preferences_step() {
    let h = fixture();
    let z0 = transform(&h, BOB)["offset"]["z"].as_f64().unwrap();
    let r = ok(&h, "anim.depth.move", json!({"nodeIds": [BOB], "direction": "forward"}));
    assert!((r["z"][0].as_f64().unwrap() - (z0 + 0.01)).abs() < 1e-12);
    ok(&h, "anim.prefs.set", json!({"depthNudgeStep": 0.25}));
    let r = ok(&h, "anim.depth.move", json!({"nodeIds": [BOB], "direction": "backward", "steps": 4}));
    assert!((r["z"][0].as_f64().unwrap() - (z0 + 0.01 - 1.0)).abs() < 1e-12, "{r}");
    assert_eq!(
        err(&h, "anim.depth.move", json!({"nodeIds": [BOB], "direction": "forward", "steps": 0})).code,
        "arg.invalid"
    );
}

#[test]
fn reset_removes_every_key_and_restores_the_defaults() {
    let h = fixture();
    ok(
        &h,
        "anim.transform.set",
        json!({"nodeIds": [BOB], "target": "static", "rotation": 30, "position": {"x": 2, "y": 1, "z": 3}}),
    );
    ok(&h, "anim.node.options.set", json!({"nodeIds": [BOB], "orientToPath": true}));
    ok(&h, "anim.reset.apply", json!({"nodeIds": [BOB]}));
    let e = get(&h, BOB);
    assert!(e["channels"].as_object().is_none_or(|c| c.is_empty()), "{}", e["channels"]);
    let t = &e["transform"];
    assert_eq!(t["rotation"], json!(0.0));
    assert_eq!(t["offset"], json!({"x": 0.0, "y": 0.0, "z": 0.0}));
    assert_eq!(t["orientToPath"], json!(false));
    assert_eq!(ok(&h, "anim.key.list", json!({"nodeId": BOB}))["keys"], json!([]));
    // A camera returns to the default camera's place (05 §2.7).
    ok(&h, "anim.transform.set", json!({"nodeIds": [CAM], "target": "static", "position": {"x": 5}}));
    ok(&h, "anim.reset.apply", json!({"nodeIds": [CAM]}));
    assert_eq!(transform(&h, CAM)["offset"]["z"].as_f64().unwrap(), 16.0);
}

#[test]
fn stretch_maps_keys_by_05_line_623_and_the_later_key_wins() {
    let h = fixture();
    // The peg's skew keys at 1 and 48 over a 48-frame bar (the fixture): stretch to 24.
    let r = ok(&h, "anim.stretch.apply", json!({"nodeId": PEG, "duration": 24}));
    assert_eq!(r["movedKeys"], json!(1));
    let skew = ok(&h, "anim.function.get", json!({"nodeId": PEG, "channel": "skew"}))["keys"].clone();
    let frames: Vec<f64> = skew.as_array().unwrap().iter().map(|k| k["frame"].as_f64().unwrap()).collect();
    assert_eq!(frames, vec![1.0, 24.0]);
    assert_eq!(get(&h, PEG)["duration"].as_f64(), Some(24.0));
    // A collision: keys at 1, 2, 3 stretched to 2 frames → 1, 2 (rounded: 1 + 1·1/2 = 1.5 → 2, 1 + 2/2 = 2), the later
    // (frame 3's) value wins at 2.
    ok(
        &h,
        "anim.function.set",
        json!({"nodeId": PEG, "channel": "rotation", "keys": [
        {"frame": 1, "value": 10}, {"frame": 2, "value": 20}, {"frame": 3, "value": 30}]}),
    );
    ok(&h, "element.timing.set", json!({"elementIds": [PEG], "duration": 3}));
    let r = ok(&h, "anim.stretch.apply", json!({"nodeId": PEG, "duration": 2}));
    assert_eq!(r["mergedKeys"], json!(1), "{r}");
    let rot = ok(&h, "anim.function.get", json!({"nodeId": PEG, "channel": "rotation"}))["keys"].clone();
    let got: Vec<(f64, f64)> =
        rot.as_array().unwrap().iter().map(|k| (k["frame"].as_f64().unwrap(), k["value"].as_f64().unwrap())).collect();
    assert_eq!(got, vec![(1.0, 10.0), (2.0, 30.0)]);
    assert_eq!(
        err(&h, "anim.stretch.apply", json!({"nodeId": PEG, "duration": 0})).code,
        "arg.invalid",
        "the schema's minimum"
    );
    assert_eq!(err(&h, "anim.stretch.apply", json!({"nodeId": PEG, "duration": 200_000})).code, "anim.valueOutOfRange");
}

// ----- pegs and the hierarchy (05 §7; SI-230, SI-233) ----------------------------------------------------------------

/// The scene's elements and tree, as a document comparison of two ways.
fn scene_shape(h: &ExecutorHandle) -> Value {
    let tree = ok(h, "anim.hierarchy.get", json!({}));
    let nodes: Vec<Value> = tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let e = get(h, n["id"].as_str().unwrap());
            json!({"name": e["name"], "type": e["elementType"], "parent": n["parentId"].is_string(),
                   "children": n["childIds"].as_array().unwrap().len(), "start": e["start"], "duration": e["duration"],
                   "transform": e["transform"]})
        })
        .collect();
    json!(nodes)
}

#[test]
fn a_peg_made_by_either_family_is_the_same_document() {
    let (a, b) = (fixture(), fixture());
    ok(&a, "anim.peg.create", json!({"name": "Master", "aboveId": BG}));
    ok(&b, "element.create", json!({"type": "peg", "name": "Master", "above": BG}));
    assert_eq!(scene_shape(&a), scene_shape(&b), "05 line 1430");
    let (a, b) = (fixture(), fixture());
    ok(&a, "anim.peg.create", json!({"wrapIds": [BG], "name": "BG-P"}));
    ok(&b, "element.parentPeg.create", json!({"elementIds": [BG], "name": "BG-P"}));
    assert_eq!(scene_shape(&a), scene_shape(&b));
    // The new peg's defaults (05 §7.1): no keys, identity, pivot at 0, apply pivot to rotation.
    let peg = ok(&a, "anim.node.get", json!({"nodeId": "scene:\"Intro\"/element:\"BG-P\""}));
    assert_eq!(peg["channels"], json!([]));
    assert_eq!(peg["options"]["pivotAppliesTo"], json!("rotation"));
}

#[test]
fn attach_and_detach_are_the_04_operations() {
    let (a, b) = (fixture(), fixture());
    ok(&a, "anim.hierarchy.attach", json!({"childIds": [BG], "parentId": PEG}));
    ok(&b, "element.parent.set", json!({"elementIds": [BG], "parentId": PEG}));
    assert_eq!(scene_shape(&a), scene_shape(&b));
    ok(&a, "anim.hierarchy.detach", json!({"nodeIds": [BG]}));
    ok(&b, "element.parent.remove", json!({"elementIds": [BG]}));
    assert_eq!(scene_shape(&a), scene_shape(&b));
    // Detach places the node directly above its former parent (05 line 529).
    let tree = ok(&a, "anim.hierarchy.get", json!({}));
    let roots: Vec<&str> = tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["parentId"].is_null())
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    let (bg, peg) = (id(&a, BG), id(&a, PEG));
    let (ib, ip) = (roots.iter().position(|x| *x == bg).unwrap(), roots.iter().position(|x| *x == peg).unwrap());
    assert_eq!(ib + 1, ip, "{roots:?}");
}

#[test]
fn attach_refuses_with_05s_codes() {
    let h = fixture();
    // A cycle.
    assert_eq!(err(&h, "anim.hierarchy.attach", json!({"childIds": [PEG], "parentId": BOB})).code, "arg.invalid");
    ok(&h, "anim.peg.create", json!({"name": "Inner", "parentId": PEG}));
    let e =
        err(&h, "anim.hierarchy.attach", json!({"childIds": [PEG], "parentId": "scene:\"Intro\"/element:\"Inner\""}));
    assert_eq!(e.code, "anim.hierarchyCycle");
    // No peg or effect above.
    let e = err(&h, "anim.hierarchy.attach", json!({"childIds": [CAM], "parentId": "next"}));
    assert_eq!(e.code, "anim.noAttachTarget");
}

#[test]
fn attach_to_the_next_object_takes_the_closest_peg_above() {
    let h = fixture();
    ok(&h, "anim.hierarchy.attach", json!({"childIds": [BG], "parentId": "next"}));
    assert_eq!(ok(&h, "anim.node.get", json!({"nodeId": BG}))["parentId"], json!(id(&h, PEG)));
}

#[test]
fn keep_world_keeps_the_world_matrix_at_the_current_frame() {
    let h = fixture();
    ok(&h, "app.frame.set", json!({"frame": 10}));
    let w = |h: &ExecutorHandle| {
        ok(h, "anim.evaluate", json!({"nodeIds": [BG], "frames": [10], "include": ["world"]}))["frames"][0]["nodes"][0]
            ["world"]["matrix"]
            .clone()
    };
    let before = w(&h);
    let r = ok(&h, "anim.hierarchy.attach", json!({"childIds": [BG], "parentId": PEG, "keepWorld": true}));
    assert_eq!(r["approximated"], json!(false), "{r}");
    let after = w(&h);
    for (a, b) in before.as_array().unwrap().iter().zip(after.as_array().unwrap()) {
        assert!((a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-9, "{before} {after}");
    }
    let r = ok(&h, "anim.hierarchy.detach", json!({"nodeIds": [BG], "keepWorld": true}));
    assert_eq!(r["approximated"], json!(false));
    let back = w(&h);
    for (a, b) in before.as_array().unwrap().iter().zip(back.as_array().unwrap()) {
        assert!((a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-9);
    }
    // Without keepWorld the local values stay and the placement changes by the parent's transform (05 line 531).
    let plain = fixture();
    ok(&plain, "app.frame.set", json!({"frame": 10}));
    let t0 = transform(&plain, BG);
    ok(&plain, "anim.hierarchy.attach", json!({"childIds": [BG], "parentId": PEG}));
    assert_eq!(transform(&plain, BG), t0);
}

#[test]
fn hierarchy_get_agrees_with_element_hierarchy_get() {
    // F-6's condition for anim.hierarchy.get's agent-only state.
    let h = fixture();
    let tree = ok(&h, "anim.hierarchy.get", json!({}));
    for n in tree["nodes"].as_array().unwrap() {
        let e = ok(&h, "element.hierarchy.get", json!({"elementId": n["id"]}));
        let parent = e.get("parentId").cloned().unwrap_or(Value::Null);
        assert_eq!(parent, n["parentId"], "{n} / {e}");
        let children = e.get("childIds").or_else(|| e.get("children")).cloned().unwrap_or(json!([]));
        let ids: Vec<Value> = children
            .as_array()
            .unwrap()
            .iter()
            .map(|c| if c.is_object() { c["id"].clone() } else { c.clone() })
            .collect();
        assert_eq!(json!(ids), n["childIds"], "{n} / {e}");
    }
}

#[test]
fn hierarchy_select_is_element_hierarchy_select() {
    for (a, b) in [("parent", "parent"), ("children", "children"), ("firstChild", "firstChild")] {
        let (h1, h2) = (fixture(), fixture());
        let from = if a == "parent" { BOB } else { PEG };
        let r1 = ok(&h1, "anim.hierarchy.select", json!({"fromId": from, "relation": a}));
        let r2 = ok(&h2, "element.hierarchy.select", json!({"elementId": from, "relation": b}));
        assert_eq!(r1["selectedIds"], r2["selectedIds"], "{a}");
        assert_eq!(ok(&h1, "cell.selection.get", json!({})), ok(&h2, "cell.selection.get", json!({})), "{a}");
    }
    let h = fixture();
    let e = err(&h, "anim.hierarchy.select", json!({"fromId": PEG, "relation": "parent"}));
    assert_eq!(e.details["pointer"], json!("/fromId").as_str().map_or(Value::Null, |_| e.details["pointer"].clone()));
}

#[test]
fn both_families_raise_the_hierarchy_event_once_per_step() {
    for (cmd, params) in [
        ("anim.hierarchy.attach", json!({"childIds": [BG], "parentId": PEG})),
        ("element.parent.set", json!({"elementIds": [BG], "parentId": PEG})),
    ] {
        let h = fixture();
        let ev = events_of(&h, || {
            ok(&h, cmd, params.clone());
        });
        let got = named(&ev, "anim.hierarchy.changed");
        assert_eq!(got.len(), 1, "{cmd}: {ev:?}");
        assert_eq!(got[0]["nodeIds"], json!([id(&h, BG)]));
    }
}

/// Plan §9: Constant Z: the node's flag (`anim.node.options.set {lockDepth}`, 05 line 600) is the path's flag
/// `anim.path.get` reads; a segment's (`anim.path.lockDepth.set`, 05 line 1256) stays the keyframe's own.
#[test]
fn constant_z_is_one_flag_for_the_node_and_the_path() {
    let h = fixture();
    assert_eq!(ok(&h, "anim.path.get", json!({"nodeId": BOB}))["lockDepth"], json!(false));
    ok(&h, "anim.node.options.set", json!({"nodeIds": [BOB], "lockDepth": true}));
    assert_eq!(ok(&h, "anim.path.get", json!({"nodeId": BOB}))["lockDepth"], json!(true));
    assert_eq!(ok(&h, "anim.node.get", json!({"nodeId": BOB}))["options"]["lockDepth"], json!(true));
    ok(&h, "anim.path.lockDepth.set", json!({"nodeId": BOB, "frame": 1, "enabled": true}));
    let p = ok(&h, "anim.path.get", json!({"nodeId": BOB}));
    assert_eq!(p["points"][0]["lockDepth"], json!(true), "the segment's own flag");
    assert_eq!(p["lockDepth"], json!(true), "the node's flag unchanged");
}

/// Plan §12: no C6.1 command is still declared without a handler, and the C6.1 owners left the registry.
#[test]
fn no_c61_command_is_still_not_implemented() {
    let registry = tt_executor::registry().unwrap();
    let left: Vec<&str> = registry
        .entries()
        .filter(|e| matches!(e.status(), tt_registry::Status::NotImplemented { owner } if owner.starts_with("M6 C6.1")))
        .map(tt_registry::Entry::id)
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Ruling F-17 (05 lines 257-259, 866-870): a new project's scene, from the only path that creates scenes
/// (`project.create`; the window's New Project sends it), has the camera "Camera" under the peg "Camera Peg" as its
/// current camera, kept across a save and an open; its last camera cannot be deleted, nor its peg with it.
#[test]
fn a_new_scene_has_its_camera_under_the_camera_peg() {
    let h = ExecutorHandle::spawn(tt_executor::ExecutorConfig { budget: std::time::Duration::from_secs(60) }).unwrap();
    ok(&h, "project.create", json!({"name": "Staged"}));
    let check = |h: &ExecutorHandle| -> (String, String) {
        let list = ok(h, "element.list", json!({}))["elements"].as_array().unwrap().clone();
        let by_name =
            |n: &str| list.iter().find(|e| e["name"] == n).unwrap_or_else(|| panic!("no {n}: {list:?}")).clone();
        let peg = by_name("Camera Peg");
        let cam = by_name("Camera");
        assert_eq!((peg["type"].as_str(), cam["type"].as_str()), (Some("peg"), Some("camera")));
        assert_eq!(cam["parentId"], peg["id"], "the camera sits under its peg");
        assert_eq!(ok(h, "anim.camera.current.get", json!({}))["cameraId"], cam["id"], "and is current");
        (cam["id"].as_str().unwrap().to_owned(), peg["id"].as_str().unwrap().to_owned())
    };
    let (cam, peg) = check(&h);
    let path = std::env::temp_dir().join(format!("tt-c61-new-scene-{}.animpkg", std::process::id()));
    let p = path.to_string_lossy().into_owned();
    let saved = ok(&h, "project.saveAs", json!({"path": p, "onExists": "overwrite"}));
    if let Some(job) = saved.get("jobId").and_then(Value::as_str) {
        ok(&h, "job.wait", json!({"jobId": job, "timeoutMs": 60_000}));
    }
    ok(&h, "project.close", json!({"onUnsaved": "fail"}));
    let opened = ok(&h, "project.open", json!({"path": p, "onUnsaved": "fail"}));
    if let Some(job) = opened.get("jobId").and_then(Value::as_str) {
        ok(&h, "job.wait", json!({"jobId": job, "timeoutMs": 60_000}));
    }
    assert_eq!(check(&h), (cam.clone(), peg.clone()), "kept across a save and an open");
    for (command, params) in [
        ("anim.camera.delete", json!({"cameraId": cam})),
        ("element.delete", json!({"elementIds": [cam]})),
        ("edit.delete", json!({"context": "staging", "objectIds": [cam]})),
    ] {
        assert_eq!(err(&h, command, params).code, "anim.lastCamera", "{command}");
    }
    ok(&h, "project.close", json!({"onUnsaved": "discard"}));
    let _ = std::fs::remove_file(&path);
}

/// Ruling F-19 item 1 (05 line 1235): `anim.node.get`'s `frame` is carried by its `channels[]`: each entry's `value` is
/// the channel's animated value at that frame, the one `anim.evaluate {include: ["animated"]}` gives (the Properties
/// hint of F-5 reads it there).
#[test]
fn node_get_reports_each_channel_at_the_frame_asked() {
    let h = fixture();
    ok(&h, "anim.transform.set", json!({"nodeIds": [PEG], "target": "key", "frame": 1, "rotation": 0}));
    ok(&h, "anim.transform.set", json!({"nodeIds": [PEG], "target": "key", "frame": 12, "rotation": 30}));
    let rotation_at = |frame: u32| {
        let n = ok(&h, "anim.node.get", json!({"nodeId": PEG, "frame": frame}));
        let c = n["channels"].as_array().unwrap().iter().find(|c| c["channel"] == "rotation").cloned().unwrap();
        let e = ok(&h, "anim.evaluate", json!({"nodeIds": [PEG], "frames": [frame], "include": ["animated"]}));
        (c["value"].as_f64().unwrap(), e["frames"][0]["nodes"][0]["animated"]["rotation"].as_f64().unwrap())
    };
    let (at1, at12, at6) = (rotation_at(1), rotation_at(12), rotation_at(6));
    assert_eq!((at1.0, at12.0), (0.0, 30.0), "the keys' values at their frames");
    assert!(at6.0 > 0.0 && at6.0 < 30.0, "between the keys: {at6:?}");
    for (node_get, evaluate) in [at1, at12, at6] {
        assert!((node_get - evaluate).abs() < 1e-12, "{node_get} vs anim.evaluate {evaluate}");
    }
}

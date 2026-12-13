//! M6 C6.3b (design note 13 §4, "one state, one answer"): the fixtures the window's Vitest deformation check reads
//! (`desktop/src/canvas/testdata/skin/deform-check/`). A painted square of half-side 100 du (±1 field) at the origin,
//! skinned to two chained bones, (−1, 0) → (0, 0) → (1, 0), each elliptical. Two poses at frame 1: a sharp bend (the
//! second bone turned 130°) and a stretched bone (the first bone's length 1 → 2). For each: the payload `canvas_skin`
//! answers (the same at both poses: a pose keeps the stamp), the scene answer's D_i for the skeleton, and
//! `anim.skeleton.deform.get` at a spread of the payload's vertices (fields). `skin.test.ts` deforms the payload's
//! vertices with the D_i and compares them with the kernel's points.
//!
//! The fixtures hold generated ids, so the check here is semantic: the committed payload's geometry and weights, the
//! D_i and the points equal what the kernel answers now. Recording: `TT_UPDATE_GOLDEN=1 cargo test -p tt-executor
//! --test c63b_window_fixtures`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use tt_executor::{ExecutorHandle, Origin};

const DU_PER_FIELD: f64 = 100.0;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../desktop/src/canvas/testdata/skin/deform-check")
}

/// The square skinned to two chained elliptical bones: (handle, square, skeleton, first bone, second bone).
fn rig() -> (ExecutorHandle, String, String, String, String) {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let sq = square(&h, "Square", 100.0, &c);
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let a = ok(&h, "anim.bone.create", json!({"skeletonId": sk, "root": {"x": -1, "y": 0}, "tip": {"x": 0, "y": 0}}))
        ["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    let b = ok(&h, "anim.bone.create", json!({"skeletonId": sk, "parentBoneId": a, "tip": {"x": 1, "y": 0}}))["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    for bone in [&a, &b] {
        ok(
            &h,
            "anim.bone.influence.set",
            json!({"boneId": bone, "type": "elliptical", "lengthRadius": 1.5, "widthRadius": 1.5}),
        );
    }
    ok(&h, "app.context.set", json!({"frame": 1}));
    (h, sq, sk, a, b)
}

fn stamp_of(h: &ExecutorHandle, element: &str) -> String {
    let e = h.canvas_skin("cameraView", element, "0000000000000000", 0).unwrap_err();
    assert_eq!(e.code, "canvas.stale", "{e:?}");
    e.details["stamp"].as_str().unwrap().to_owned()
}

/// The scene answer's D_i for `sk`, and `deform.get` at a spread of `pos` (vertex index, fields).
fn pose_fixture(h: &ExecutorHandle, sk: &str, pos: &[[f32; 2]]) -> Value {
    let scene = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
    let k = scene["skeletons"].as_array().unwrap().iter().find(|k| k["id"] == sk).unwrap().clone();
    let step = (pos.len() / 24).max(1);
    let picked: Vec<usize> = (0..pos.len()).step_by(step).collect();
    let points: Vec<Value> = picked
        .iter()
        .map(|&i| json!({"x": f64::from(pos[i][0]) / DU_PER_FIELD, "y": f64::from(pos[i][1]) / DU_PER_FIELD}))
        .collect();
    let got = ok(h, "anim.skeleton.deform.get", json!({"skeletonId": sk, "frame": 1, "points": points}));
    let out: Vec<Value> = picked
        .iter()
        .zip(got["points"].as_array().unwrap())
        .map(|(&i, p)| json!({"vertex": i, "x": p["x"], "y": p["y"]}))
        .collect();
    json!({ "duPerField": DU_PER_FIELD, "d": k["d"], "points": out })
}

fn close(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs()), "{path}: {x} against {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: lengths");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}/{i}"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{path}: keys");
            for (k, p) in x {
                close(p, &y[k], &format!("{path}/{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

/// Design note 13 §4: the fixtures of the window's deformation check, at a bend ≥ 120° and a stretched bone.
#[test]
fn the_window_deformation_check_fixtures_are_the_kernels() {
    let (h, sq, sk, a, b) = rig();
    let stamp = stamp_of(&h, &sq);
    let bytes = h.canvas_skin("cameraView", &sq, &stamp, 0).unwrap();
    let skin = tt_render::skin::decode_skin(&bytes).unwrap();
    assert_eq!(skin.bone_count, 2);
    let pos = tt_render::skin::positions(&skin.records);
    // Both bones reach the square, so the weights vary across it (a bend folds it).
    assert!(skin.weights.dense(2).chunks(2).any(|w| w[0] > 0.2 && w[1] > 0.2), "a vertex shared by both bones");

    // The bend: the second bone turned 130° from the first (≥ 120°, F-92's row).
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": b, "rotation": 130}]}));
    assert_eq!(stamp_of(&h, &sq), stamp, "a pose keeps the stamp");
    let bend = pose_fixture(&h, &sk, &pos);
    // The stretch: the bend undone, the first bone's length doubled.
    ok(
        &h,
        "anim.bone.pose.set",
        json!({"frame": 1, "bones": [{"boneId": b, "rotation": 0}, {"boneId": a, "length": 2}]}),
    );
    let stretch = pose_fixture(&h, &sk, &pos);

    let write = |name: &str, v: &Value| {
        std::fs::write(dir().join(name), format!("{}\n", serde_json::to_string_pretty(v).unwrap())).unwrap();
    };
    if std::env::var("TT_UPDATE_GOLDEN").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(dir()).unwrap();
        std::fs::write(dir().join("payload.ttsk"), &bytes).unwrap();
        write("bend.json", &bend);
        write("stretch.json", &stretch);
        return;
    }
    // The committed payload holds the same geometry and weights (its ids and stamp are another run's).
    let committed = tt_render::skin::decode_skin(&std::fs::read(dir().join("payload.ttsk")).unwrap()).unwrap();
    assert_eq!(tt_render::skin::positions(&committed.records), pos, "rest positions");
    assert_eq!(committed.weights, skin.weights, "weights");
    for (name, now) in [("bend.json", &bend), ("stretch.json", &stretch)] {
        let was: Value = serde_json::from_str(&std::fs::read_to_string(dir().join(name)).unwrap()).unwrap();
        close(&was, now, name);
    }
}

/// Design note 13 §5: the pages' one read. `anim.skeleton.get` answers the skeleton's own fields (05 §13.6) beside its
/// bones, and takes one of its bones in place of the skeleton (the bone page reads by the bone).
#[test]
fn the_skeleton_read_serves_both_pages() {
    let (h, sq, sk, a, _) = rig();
    ok(
        &h,
        "anim.skeleton.set",
        json!({"skeletonId": sk, "boneColour": "#112233", "showInfluence": true, "vectorQuality": "high"}),
    );
    let by_skeleton = ok(&h, "anim.skeleton.get", json!({"skeletonId": sk}));
    assert_eq!(by_skeleton["boneColour"], "#112233FF");
    assert_eq!(by_skeleton["showInfluence"], true);
    assert_eq!(by_skeleton["showRoot"], true);
    assert_eq!(by_skeleton["vectorQuality"], "high");
    assert_eq!(by_skeleton["deformationEnabled"], true);
    let by_bone = ok(&h, "anim.skeleton.get", json!({"skeletonId": a}));
    assert_eq!(by_bone, by_skeleton);
    let e = err(&h, "anim.skeleton.get", json!({"skeletonId": sq}));
    assert_eq!(e.code, "anim.notFound", "a skin element is neither a skeleton nor a bone: {e:?}");
}

/// Design note 13 §7: the Animation menu's items act on the current element. Select Skeleton Root
/// (`anim.skeleton.root.select`) and the Element menu's (`element.hierarchy.select {relation: skeletonRoot}`) select the
/// same skeleton from a bone and from a skin element; Copy Rest Pose without a skeleton keys the current element's
/// skeleton.
#[test]
fn the_animation_menu_items_act_on_the_current_elements_skeleton() {
    let (h, sq, sk, a, b) = rig();
    let selected = |h: &ExecutorHandle| ok(h, "edit.selection.get", json!({"context": "staging"}))["ids"].clone();
    for from in [&a, &sq] {
        ok(&h, "app.context.set", json!({"elementId": from, "frame": 1}));
        ok(&h, "anim.skeleton.root.select", json!({}));
        let by_animation = selected(&h);
        ok(&h, "element.hierarchy.select", json!({"relation": "skeletonRoot"}));
        assert_eq!(selected(&h), by_animation, "from {from}");
        assert_eq!(by_animation, json!([sk]), "from {from}");
    }
    // Copy Rest Pose to Current Frame, from the bone: every bone keyed at frame 1 with its rest values.
    ok(&h, "anim.bone.pose.set", json!({"frame": 1, "bones": [{"boneId": b, "rotation": 90}]}));
    ok(&h, "app.context.set", json!({"elementId": a, "frame": 1}));
    let r = ok(&h, "anim.skeleton.restPose.apply", json!({"scope": "frame"}));
    assert_eq!(r["frames"], json!([1]), "{r}");
    let got = ok(&h, "anim.skeleton.get", json!({"skeletonId": sk, "frame": 1}));
    let second = got["bones"].as_array().unwrap().iter().find(|x| x["id"] == json!(b)).unwrap().clone();
    assert_eq!(second["current"]["rotation"], second["rest"]["rotation"], "{second}");
    // An element with no skeleton above it: refused.
    let bob = ok(&h, "element.get", json!({"elementId": "scene:\"Intro\"/element:\"Bob\""}))["id"].clone();
    ok(&h, "app.context.set", json!({"elementId": bob, "frame": 1}));
    assert_eq!(err(&h, "anim.skeleton.restPose.apply", json!({})).code, "anim.notFound");
}

/// The Timeline's shown row of `id` (a collapsed row's descendants are not shown).
fn shown_index(h: &ExecutorHandle, id: &str) -> usize {
    let rows = ok(h, "timeline.rows.list", json!({}))["rows"].as_array().cloned().unwrap();
    let mut hidden_under: Option<u64> = None;
    rows.iter()
        .filter(|r| {
            let depth = r["depth"].as_u64().unwrap();
            if hidden_under.is_some_and(|d| depth > d) {
                return false;
            }
            hidden_under = (r["collapsed"] == true).then_some(depth);
            true
        })
        .position(|r| r["elementId"] == id)
        .unwrap_or_else(|| panic!("{id} is not a shown row"))
}

/// A row of the layers dragged onto the middle of row `to` (or below the last row), committed: the plan's first command.
fn drag_row(h: &ExecutorHandle, id: &str, to: Option<&str>) -> Value {
    ok(h, "element.select", json!({"elementIds": [id], "mode": "replace"}));
    let layout = json!({"surface": "layers", "zoomLevel": 6, "firstFrame": 1, "scrollTop": 0, "platform": "windows"});
    let y = |row: usize| row as f64 * 22.0 + 11.0;
    let press = json!({"x": 40.0, "y": y(shown_index(h, id)), "modifiers": []});
    let at = to.map_or(2000.0, |t| y(shown_index(h, t)));
    let drop = json!({"x": 40.0, "y": at, "modifiers": []});
    let out = h.timing_replay(Origin::User, layout, json!([press, drop]), true).unwrap();
    out["plan"]["commands"][0].clone()
}

/// Design note 13 §6 (05 §13.1): the Timeline's drops into and out of a skeleton use its own commands: a bone onto the
/// bone group (a root bone) or onto a bone (`anim.bone.parent.set`), an element into the skin group
/// (`anim.skeleton.skin.add`), a skin element out of it (`anim.skeleton.skin.remove`); each commits.
#[test]
fn timeline_drops_into_and_out_of_a_skeleton_use_its_commands() {
    let (h, sq, sk, a, b) = rig();
    let got = ok(&h, "anim.skeleton.get", json!({"skeletonId": sk}));
    let (bones, skin) =
        (got["boneGroupId"].as_str().unwrap().to_owned(), got["skinGroupId"].as_str().unwrap().to_owned());
    let parent = |id: &str| ok(&h, "element.get", json!({"elementId": id}))["parentId"].clone();
    // The chained bone onto the bone group: a root bone.
    assert_eq!(drag_row(&h, &b, Some(&bones)), json!(["anim.bone.parent.set", {"boneId": b, "parentBoneId": null}]));
    assert_eq!(parent(&b), json!(bones));
    // And back onto the first bone.
    assert_eq!(drag_row(&h, &b, Some(&a)), json!(["anim.bone.parent.set", {"boneId": b, "parentBoneId": a}]));
    assert_eq!(parent(&b), json!(a));
    // A drawing into the skin group.
    let bob = ok(&h, "element.get", json!({"elementId": "scene:\"Intro\"/element:\"Bob\""}))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        drag_row(&h, &bob, Some(&skin)),
        json!(["anim.skeleton.skin.add", {"skeletonId": sk, "elementIds": [bob]}])
    );
    assert_eq!(parent(&bob), json!(skin));
    // The square out of it, below the last row (the root level).
    assert_eq!(drag_row(&h, &sq, None), json!(["anim.skeleton.skin.remove", {"skeletonId": sk, "elementIds": [sq]}]));
    assert_ne!(parent(&sq), json!(skin));
}

/// Design note 13 §6 (05 §13.1 lines 917-918): the bone group lists one row per bone, a chain nested child under
/// parent, freestanding bones directly under the group, bones created earlier first.
#[test]
fn the_bone_group_lists_its_bones_in_creation_order_chains_nested() {
    let (h, _sq, sk, a, b) = rig();
    let bone = |p: Value| ok(&h, "anim.bone.create", p)["boneId"].as_str().unwrap().to_owned();
    let c = bone(json!({"skeletonId": sk, "root": {"x": 0, "y": 1}, "tip": {"x": 0, "y": 2}}));
    let d = bone(json!({"skeletonId": sk, "parentBoneId": c, "tip": {"x": 0, "y": 3}}));
    let e = bone(json!({"skeletonId": sk, "parentBoneId": a, "tip": {"x": -1, "y": 1}}));
    let group = ok(&h, "anim.skeleton.get", json!({"skeletonId": sk}))["boneGroupId"].as_str().unwrap().to_owned();
    let rows = ok(&h, "timeline.rows.list", json!({}))["rows"].as_array().cloned().unwrap();
    let at = rows.iter().position(|r| r["elementId"] == group).unwrap();
    let base = rows[at]["depth"].as_u64().unwrap();
    let under: Vec<(String, u64)> = rows[at + 1..]
        .iter()
        .take_while(|r| r["depth"].as_u64().unwrap() > base)
        .map(|r| (r["elementId"].as_str().unwrap().to_owned(), r["depth"].as_u64().unwrap() - base))
        .collect();
    assert_eq!(under, vec![(a, 1), (b, 2), (e, 2), (c, 1), (d, 2)]);
}

/// Design note 13 §6 (05 line 973): a skeleton's row carries its bones' keys as child keys (the window draws them on
/// the row when it is collapsed, as on a peg's), and so does the bone group's.
#[test]
fn a_skeleton_row_carries_its_bones_keys_as_child_keys() {
    let (h, _sq, sk, a, b) = rig();
    ok(&h, "anim.bone.pose.set", json!({"frame": 7, "bones": [{"boneId": a, "rotation": 20}]}));
    ok(&h, "anim.bone.pose.set", json!({"frame": 11, "bones": [{"boneId": b, "rotation": -15}]}));
    let group = ok(&h, "anim.skeleton.get", json!({"skeletonId": sk}))["boneGroupId"].as_str().unwrap().to_owned();
    let rows = ok(&h, "timeline.rows.list", json!({}))["rows"].as_array().cloned().unwrap();
    for id in [&sk, &group] {
        let row = rows.iter().find(|r| r["elementId"] == **id).unwrap();
        let frames = row["childKeyframeFrames"].as_array().unwrap();
        for f in [7, 11] {
            assert!(frames.contains(&json!(f)), "{f} on {id}'s row: {row}");
        }
    }
}

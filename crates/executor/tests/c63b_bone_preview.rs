//! M6 C6.3 fix pass (builder), ruling F-131 item 1 (C63B-R1A-05; design note 13 §11): a bone tool's drag previews
//! through `scene_bone_preview`, the release's own commands as one dry run, read from the staged document. Each check
//! compares the preview at a point with the scene answer after a real release at the same point: the overlay and the
//! furniture equal, and for a pose drag the skin's stamp kept and its matrices equal. A rest drag changes the stamp. The
//! preview commits nothing and starts no skin job; a refused dry run answers its code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod c33_support;
mod common;

use std::time::Duration;

use c33_support::*;
use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

type V = (f64, f64);

fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}

/// A bone's root and tip in view pixels, from the overlay and the answer's `cameraToView`.
fn bone_view(h: &ExecutorHandle, bone: &str) -> (V, V) {
    let sc = scene(h);
    let m: Vec<f64> = sc["camera"]["cameraToView"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    let to_view = |p: &Value| {
        let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    };
    let b = sc["staging"]["bones"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["bones"].as_array().unwrap().clone())
        .find(|b| b["boneId"] == bone)
        .unwrap();
    (to_view(&b["root"]), to_view(&b["tip"]))
}

fn history(h: &ExecutorHandle) -> (usize, Value) {
    let n = ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len();
    (n, scene(h)["documentRev"].clone())
}

/// A drag in the Camera view from `a` to `b` in eight steps, released for real.
fn drag(h: &ExecutorHandle, a: V, b: V) {
    let events: Vec<Value> = (0..=8)
        .map(|k| {
            let t = f64::from(k) / 8.0;
            let ty = match k {
                0 => "down",
                8 => "up",
                _ => "move",
            };
            json!({"type": ty, "x": a.0 + (b.0 - a.0) * t, "y": a.1 + (b.1 - a.1) * t, "modifiers": []})
        })
        .collect();
    let env = h.pointer(Origin::User, json!({"view": "cameraView", "events": events}));
    assert!(env.is_ok(), "{env:?}");
}

/// The preview of a drag from `a` to `b`: a press at `a`, the preview at `b`, the press aborted.
fn preview(h: &ExecutorHandle, a: V, b: V) -> Result<Value, tt_registry::CommandError> {
    let grab = h.scene_press(json!({"view": "cameraView", "x": a.0, "y": a.1})).unwrap()["grabId"].as_u64().unwrap();
    let out = h.scene_bone_preview(json!({"view": "cameraView", "grabId": grab, "x": b.0, "y": b.1, "modifiers": []}));
    h.scene_abort(grab).unwrap();
    out
}

fn skin_of<'a>(v: &'a Value, element: &str) -> &'a Value {
    v.as_array().unwrap().iter().find(|s| s["elementId"] == element).unwrap()
}

fn same_matrices(a: &Value, b: &Value, what: &str) {
    let (a, b) = (a.as_array().unwrap(), b.as_array().unwrap());
    assert_eq!(a.len(), b.len(), "{what}");
    for (x, y) in a.iter().zip(b) {
        for (p, q) in x.as_array().unwrap().iter().zip(y.as_array().unwrap()) {
            assert!((p.as_f64().unwrap() - q.as_f64().unwrap()).abs() < 1e-9, "{what}: {x} against {y}");
        }
    }
}

/// The square skinned to one bone from (−1, 0) to (1, 0), and a child chained at its tip: (handle, square, skeleton,
/// bone, child).
fn rig() -> (ExecutorHandle, String, String, String, String) {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let sq = square(&h, "Square", 100.0, &c);
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [sq]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let bone = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": sk, "root": {"x": -1, "y": 0}, "tip": {"x": 1, "y": 0}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    let child = ok(
        &h,
        "anim.bone.create",
        json!({"skeletonId": sk, "parentBoneId": bone, "tip": {"x": 1.5, "y": 0.5}}),
    )["boneId"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": bone, "type": "elliptical", "lengthRadius": 1.5, "widthRadius": 1.5, "regionPath": []}),
    );
    ok(
        &h,
        "anim.bone.influence.set",
        json!({"boneId": child, "type": "elliptical", "lengthRadius": 0.5, "widthRadius": 0.3, "regionPath": []}),
    );
    ok(&h, "app.context.set", json!({"frame": 1}));
    (h, sq, sk, bone, child)
}

fn ready(tool: &str, bone: &str) -> (ExecutorHandle, String, String, String, String) {
    let (h, sq, sk, b, child) = rig();
    ok(&h, "anim.tool.set", json!({"tool": tool}));
    let sel = if bone == "child" { &child } else { &b };
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [sel]}));
    (h, sq, sk, b, child)
}

/// The preview of every bone tool's drag equals the scene answer after a release at the same point: the bone overlay,
/// the furniture and the skeletons' matrices. The preview commits nothing.
#[test]
fn the_preview_is_what_the_release_shows() {
    // (tool, the selected bone, where the press is, the drag's offset in view pixels)
    let cases: &[(&str, &str, &str, V)] = &[
        ("boneManipulate", "bone", "tip", (0.0, -60.0)),
        ("boneManipulate", "bone", "body", (0.0, 40.0)),
        ("boneSetup", "bone", "tip", (20.0, -50.0)),
        ("boneInverse", "child", "childTip", (-30.0, -40.0)),
        ("boneForward", "bone", "body", (0.0, -50.0)),
        ("boneParent", "child", "childBody", (300.0, 200.0)),
        ("boneCreate", "child", "empty", (80.0, -60.0)),
        ("scale", "bone", "tip", (30.0, 0.0)),
    ];
    let (mut compared, mut furnished) = (0, 0);
    for &(tool, sel, at, off) in cases {
        let (h, sq, sk, bone, child) = ready(tool, sel);
        let (root, tip) = bone_view(&h, &bone);
        let (croot, ctip) = bone_view(&h, &child);
        let a = match at {
            "tip" => tip,
            "body" => ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0),
            "childTip" => ctip,
            "childBody" => ((croot.0 + ctip.0) / 2.0, (croot.1 + ctip.1) / 2.0),
            _ => (tip.0 + 150.0, tip.1 - 150.0),
        };
        let b = (a.0 + off.0, a.1 + off.1);
        let before = history(&h);
        let p = preview(&h, a, b).unwrap_or_else(|e| panic!("{tool}: {e:?}"));
        assert_eq!(history(&h), before, "{tool}: the preview commits nothing");
        drag(&h, a, b);
        assert_ne!(history(&h), before, "{tool}: the release commits");
        let sc = scene(&h);
        assert_eq!(p["bones"], sc["staging"]["bones"], "{tool}: the overlay is the release's");
        let bone_furniture = p["furniture"].clone();
        if !bone_furniture.is_null() {
            assert_eq!(bone_furniture, sc["staging"]["furniture"], "{tool}: the furniture is the release's");
            furnished += 1;
        }
        let stamp = &skin_of(&p["skins"], &sq)["stamp"];
        let entry = sc["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == sq).unwrap();
        assert_eq!(*stamp, entry["skin"]["stamp"], "{tool}: the stamp is the release's");
        if entry["skin"]["state"] == "ready" {
            let k = |v: &Value| v.as_array().unwrap().iter().find(|k| k["id"] == sk).unwrap().clone();
            let (pk, sk_) = (k(&p["skeletons"]), k(&sc["skeletons"]));
            same_matrices(&pk["d"], &sk_["d"], tool);
            same_matrices(&json!([pk["plane"]]), &json!([sk_["plane"]]), tool);
            compared += 1;
        }
    }
    // The pose drags keep a ready payload (the skin is small enough to be weighed inline), so their matrices were
    // compared; Bone setup, the manipulator and Scale have furniture (the other tools here have none).
    assert!(compared >= 4, "matrices compared in {compared} cases");
    assert!(furnished >= 4, "furniture compared in {furnished} cases");
}

/// A pose drag keeps the skin's stamp (the window redraws the payload it holds with the preview's matrices, which
/// change); a rest drag changes it (the window keeps the skin as the last answer drew it).
#[test]
fn a_pose_drag_keeps_the_stamp_and_a_rest_drag_changes_it() {
    for (tool, kept) in [("boneManipulate", true), ("boneInverse", true), ("scale", true), ("boneSetup", false)] {
        let (h, sq, sk, bone, _) = ready(tool, "bone");
        let (_, tip) = bone_view(&h, &bone);
        let sc = scene(&h);
        let entry = sc["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == sq).unwrap().clone();
        let p = preview(&h, tip, (tip.0 + 25.0, tip.1 - 45.0)).unwrap();
        let s = skin_of(&p["skins"], &sq);
        assert_eq!(s["skeletonId"], sk);
        assert_eq!(s["stamp"] == entry["skin"]["stamp"], kept, "{tool}: {s} against {}", entry["skin"]);
        let k = p["skeletons"].as_array().unwrap().iter().find(|k| k["id"] == sk).unwrap();
        assert_ne!(k["d"][0], json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), "{tool}: the bone moved in the preview");
    }
}

/// A drag that would send nothing (a Bone parent release on the dragged bone itself) answers the view as it is; a
/// refused dry run answers its code; a press that is no bone drag refuses `arg.invalid`; an unknown grab,
/// `gesture.targetChanged`.
#[test]
fn the_preview_s_refusals() {
    let (h, _, _, bone, child) = ready("boneParent", "bone");
    let (root, tip) = bone_view(&h, &bone);
    let body = ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0);
    let same = preview(&h, body, (body.0 + 2.0, body.1)).unwrap();
    assert_eq!(same["bones"], scene(&h)["staging"]["bones"], "nothing sent: the view as it is");
    // The bone dropped onto its own child: the command refuses the cycle.
    let (_, ctip) = bone_view(&h, &child);
    let e = preview(&h, body, ctip).unwrap_err();
    assert_eq!(e.code, "anim.hierarchyCycle", "{e:?}");
    // The Select tool's press is no bone drag.
    ok(&h, "anim.tool.set", json!({"tool": "select"}));
    let e = preview(&h, body, (body.0 + 30.0, body.1)).unwrap_err();
    assert_eq!(e.code, "arg.invalid", "{e:?}");
    let e = h.scene_bone_preview(json!({"view": "cameraView", "grabId": 987_654, "x": 1.0, "y": 1.0})).unwrap_err();
    assert_eq!(e.code, "gesture.targetChanged", "{e:?}");
    assert_eq!(e.details["reason"], "unknownGrab");
}

/// A long pencil line under 60 bones (a skin whose weights are a job, as `c63a_skin_jobs.rs` builds it).
fn heavy() -> (ExecutorHandle, String, String) {
    let h = fixture();
    clear(&h);
    let (c, _) = solids(&h, 1)[0].clone();
    let line = ok(&h, "element.create", json!({ "type": "drawing", "name": "Line", "sceneId": INTRO }))["elementIds"]
        [0]
    .as_str()
    .unwrap()
    .to_owned();
    let points: Vec<_> = (0..1200)
        .map(|i| {
            let t = f64::from(i) / 1199.0;
            json!({"x": -150.0 + 300.0 * t, "y": 40.0 * (t * 37.0).sin()})
        })
        .collect();
    ok(
        &h,
        "draw.stroke.add",
        json!({ "elementId": line, "frame": 1, "kind": "pencil", "points": points, "fit": false, "thickness": 6, "colourId": c }),
    );
    let d = drawing_at(&h, &line, 1);
    let name = get(&h, &d)["name"].as_str().unwrap().to_owned();
    ok(
        &h,
        "xsheet.exposures.set",
        json!({ "columns": [{ "elementId": line, "from": 1, "to": 48, "exposures": [{ "drawing": name, "from": 1, "to": 48 }] }] }),
    );
    let sk = ok(&h, "anim.skeleton.create", json!({"name": "Body", "skinIds": [line]}))["skeletonId"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut first = String::new();
    for i in 0..60 {
        let x = -1.5 + 0.05 * f64::from(i);
        let b = ok(
            &h,
            "anim.bone.create",
            json!({"skeletonId": sk, "root": {"x": x, "y": 0}, "tip": {"x": x + 0.04, "y": 0}}),
        )["boneId"]
            .as_str()
            .unwrap()
            .to_owned();
        if i == 30 {
            first = b;
        }
    }
    ok(&h, "app.context.set", json!({"frame": 1}));
    (h, line, first)
}

/// The preview of a rest drag starts no skin job (its stamp is new; only a scene answer asks a skin state), while the
/// scene answer after the release does start one.
#[test]
fn the_preview_starts_no_skin_job() {
    let (h, line, bone) = heavy();
    ok(&h, "anim.tool.set", json!({"tool": "boneSetup"}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bone]}));
    // The first answer starts the payload's job; wait for it.
    scene(&h);
    for j in h.jobs().list(None, None) {
        h.jobs().wait(&j.job_id, Duration::from_secs(600)).unwrap();
    }
    let jobs = h.jobs().list(None, None).len();
    let (_, tip) = bone_view(&h, &bone);
    let to = (tip.0 + 10.0, tip.1 - 30.0);
    let p = preview(&h, tip, to).unwrap();
    assert!(skin_of(&p["skins"], &line)["stamp"].is_string());
    assert_eq!(h.jobs().list(None, None).len(), jobs, "the preview starts no job");
    drag(&h, tip, to);
    scene(&h);
    assert_eq!(h.jobs().list(None, None).len(), jobs + 1, "the release's scene answer does (the check can see one)");
}

/// A real stroke through `pts` in the Camera view: a press at the first, moves, a release at the last.
fn stroke(h: &ExecutorHandle, pts: &[V]) {
    let n = pts.len() - 1;
    let events: Vec<Value> = pts
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let ty = if k == 0 {
                "down"
            } else if k == n {
                "up"
            } else {
                "move"
            };
            json!({"type": ty, "x": p.0, "y": p.1, "modifiers": []})
        })
        .collect();
    let env = h.pointer(Origin::User, json!({"view": "cameraView", "events": events}));
    assert!(env.is_ok(), "{env:?}");
}

/// The preview at the stroke's last point, with the stroke's points as `samples`; the press aborted.
fn preview_stroke(h: &ExecutorHandle, pts: &[V]) -> Value {
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let grab = h.scene_press(json!({"view": "cameraView", "x": a.0, "y": a.1})).unwrap()["grabId"].as_u64().unwrap();
    let samples: Vec<Value> = pts.iter().map(|p| json!([p.0, p.1])).collect();
    let out = h.scene_bone_preview(
        json!({"view": "cameraView", "grabId": grab, "x": b.0, "y": b.1, "modifiers": [], "samples": samples}),
    );
    h.scene_abort(grab).unwrap();
    out.unwrap()
}

/// Ruling F-137 item 4 (C63B-R2S-04; design note 13 §11): the preview takes the release's own click rule over the
/// stroke so far. The manipulator's root handle on a root bone, released 2 view pixels from the press: a stroke that
/// stays within the click distance previews nothing (the view as it is) and its release makes no step; a stroke that
/// crossed the distance and came back is a drag in both, and the release shows exactly the preview.
#[test]
fn the_preview_tells_a_click_from_a_drag_by_the_release_s_rule() {
    let (h, _, _, bone, _) = ready("boneManipulate", "bone");
    let (root, _) = bone_view(&h, &bone);
    let end = (root.0 + 2.0, root.1);
    // Within the click distance all the way.
    let click = [root, (root.0 + 1.0, root.1 + 1.0), (root.0 + 2.5, root.1), end];
    let still = preview_stroke(&h, &click);
    assert_eq!(still["bones"], scene(&h)["staging"]["bones"], "a click previews the view as it is");
    let before = history(&h);
    stroke(&h, &click);
    assert_eq!(history(&h), before, "the release of a click makes no step");
    assert_eq!(scene(&h)["staging"]["bones"], still["bones"], "and shows what the preview showed");
    // Out past the click distance and back to the same end point.
    let back = [root, (root.0 + 6.0, root.1), (root.0 + 12.0, root.1 + 4.0), end];
    let moved = preview_stroke(&h, &back);
    assert_ne!(moved["bones"], still["bones"], "a stroke that crossed the distance previews the drag");
    let before = history(&h);
    stroke(&h, &back);
    assert_ne!(history(&h), before, "its release commits");
    assert_eq!(scene(&h)["staging"]["bones"], moved["bones"], "the release shows the preview");
    // Without `samples` the rule reads the press and the point alone: 2 pixels is a click.
    let grab =
        h.scene_press(json!({"view": "cameraView", "x": end.0, "y": end.1})).unwrap()["grabId"].as_u64().unwrap();
    let alone =
        h.scene_bone_preview(json!({"view": "cameraView", "grabId": grab, "x": end.0 + 2.0, "y": end.1})).unwrap();
    h.scene_abort(grab).unwrap();
    assert_eq!(alone["bones"], scene(&h)["staging"]["bones"]);
}

/// `samples` is checked as a release's events are: an array of `[x, y]` points, finite, within ±10,000,000 view pixels,
/// at most 10,000.
#[test]
fn the_preview_s_samples_are_checked() {
    let (h, _, _, bone, _) = ready("boneManipulate", "bone");
    let (_, tip) = bone_view(&h, &bone);
    let grab =
        h.scene_press(json!({"view": "cameraView", "x": tip.0, "y": tip.1})).unwrap()["grabId"].as_u64().unwrap();
    let ask = |samples: Value| {
        h.scene_bone_preview(
            json!({"view": "cameraView", "grabId": grab, "x": tip.0 + 30.0, "y": tip.1, "samples": samples}),
        )
    };
    let e = ask(json!({"x": 1})).unwrap_err();
    assert_eq!((e.code.as_str(), &e.details["pointer"]), ("arg.invalid", &json!("/samples")), "{e:?}");
    let e = ask(json!([[1.0, 2.0], [1.0]])).unwrap_err();
    assert_eq!((e.code.as_str(), &e.details["pointer"]), ("arg.invalid", &json!("/samples/1")), "{e:?}");
    let e = ask(json!([[1.0, 2.0], [1.0, 2.0e7]])).unwrap_err();
    assert_eq!(e.details["pointer"], "/samples/1", "{e:?}");
    let many: Vec<Value> = (0..10_001).map(|_| json!([tip.0, tip.1])).collect();
    let e = ask(Value::Array(many)).unwrap_err();
    assert_eq!(
        (e.details["limit"].as_str(), e.details["max"].as_u64()),
        (Some("pointerEvents"), Some(10_000)),
        "{e:?}"
    );
    assert!(ask(json!([[tip.0, tip.1], [tip.0 + 30.0, tip.1]])).is_ok());
    h.scene_abort(grab).unwrap();
}

/// Ruling F-145 item 1 (C63B-R3L-02; design note 13 §12): with the skin selected and its outline and box shown, a pose
/// drag's preview answers the selection's boxes and union and the skin's outline pose as the scene answer after the
/// release at the same point gives them, and the outline loaded at the previewed pose before the release is, byte for
/// byte, the one loaded at the committed pose after it. A pose no preview kept stays `canvas.stale`.
#[test]
fn the_preview_s_outline_and_box_are_the_release_s() {
    for (tool, sel, at, off) in
        [("boneManipulate", "bone", "body", (0.0, 40.0)), ("boneInverse", "child", "childTip", (-30.0, -40.0))]
    {
        let (h, sq, _, bone, child) = ready(tool, sel);
        let picked = if sel == "child" { &child } else { &bone };
        ok(&h, "drawAid.selectionDisplay.set", json!({"outlineOnSelection": true, "boxHighlighting": true}));
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [picked, &sq]}));
        let (root, tip) = bone_view(&h, &bone);
        let (_, ctip) = bone_view(&h, &child);
        let a = if at == "body" { ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0) } else { ctip };
        let b = (a.0 + off.0, a.1 + off.1);
        let rest = scene(&h);
        let outline = |sc: &Value| {
            sc["entries"].as_array().unwrap().iter().find(|e| e["elementId"] == sq && e["outline"] == true).cloned()
        };
        let rest_pose = outline(&rest).unwrap_or_else(|| panic!("{tool}: an outline entry"))["skinOutline"]["pose"]
            .as_str()
            .unwrap_or_else(|| panic!("{tool}: the skin is ready"))
            .to_owned();
        let p = preview(&h, a, b).unwrap();
        let o = p["outlines"].as_array().unwrap();
        assert_eq!(o.len(), 1, "{tool}: {o:?}");
        assert_eq!(o[0]["elementId"], sq);
        let pose = o[0]["pose"].as_str().unwrap().to_owned();
        assert_ne!(pose, rest_pose, "{tool}: the preview's pose is the drag's");
        assert_ne!(p["selectionBoxes"], rest["overlays"]["selectionBoxes"], "{tool}: the box moved with the skin");
        // The outline at the previewed pose, loaded before the release (the committed pose is still the rest's).
        let held = h.canvas_skin_outline("cameraView", &sq, &pose, 0, 0).unwrap();
        let e = h.canvas_skin_outline("cameraView", &sq, "0123456789abcdef", 0, 0).unwrap_err();
        assert_eq!((e.code.as_str(), e.details["pose"].as_str()), ("canvas.stale", Some(rest_pose.as_str())));
        drag(&h, a, b);
        let sc = scene(&h);
        assert_eq!(p["selectionBoxes"], sc["overlays"]["selectionBoxes"], "{tool}: the boxes are the release's");
        assert_eq!(p["selectionUnion"], sc["overlays"]["selectionUnion"], "{tool}: the union is the release's");
        let committed = outline(&sc).unwrap_or_else(|| panic!("{tool}: still outlined after the release"));
        assert_eq!(committed["skinOutline"]["pose"], pose, "{tool}: the release's pose is the preview's");
        let released = h.canvas_skin_outline("cameraView", &sq, &pose, 0, 0).unwrap();
        assert_eq!(held, released, "{tool}: the held outline is the released one");
    }
}

/// Without the outline shown (Show outline on selection off) the preview names no outline pose; the boxes are still
/// answered.
#[test]
fn no_outline_pose_without_the_outline_shown() {
    let (h, sq, _, bone, _) = ready("boneManipulate", "bone");
    ok(&h, "drawAid.selectionDisplay.set", json!({"outlineOnSelection": false, "boxHighlighting": true}));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [&bone, &sq]}));
    let (root, tip) = bone_view(&h, &bone);
    let a = ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0);
    let p = preview(&h, a, (a.0, a.1 + 40.0)).unwrap();
    assert_eq!(p["outlines"], json!([]));
    assert_eq!(p["selectionBoxes"].as_array().unwrap().len(), 1, "{p}");
}

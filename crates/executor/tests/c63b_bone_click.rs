//! M6 C6.3 fix pass (builder), ruling F-131 item 2 (C63B-R1A-02): a click with a bone tool selects the bone under it,
//! as the scene tools' click selects content (05 line 397): the staging selection replaced, or with the extend modifier
//! the bone toggled; a click in empty space clears the selection, or with the extend modifier changes nothing. A
//! selection is no undo step. Every bone tool, the Bone creator included (a click creates nothing), and the Scale tool
//! on a bone's tip.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, Origin};

const ARM: &str = "scene:\"Intro\"/element:\"Arm\"";
const BOB: &str = "scene:\"Intro\"/element:\"Bob\"";

type V = (f64, f64);

fn scene(h: &ExecutorHandle) -> Value {
    serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()
}

fn id(h: &ExecutorHandle, r: &str) -> String {
    get(h, r)["id"].as_str().unwrap().to_owned()
}

/// A bone's root and tip in view pixels.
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

/// A click (press and release at one point) in the Camera view; the commands it sent.
fn click(h: &ExecutorHandle, at: V, mods: &[&str]) -> Vec<Value> {
    let events = json!([
        {"type": "down", "x": at.0, "y": at.1, "modifiers": mods},
        {"type": "up", "x": at.0, "y": at.1, "modifiers": mods},
    ]);
    let env = h.pointer(Origin::User, json!({"view": "cameraView", "events": events}));
    assert!(env.is_ok(), "{env:?}");
    env.result.unwrap()["commands"].as_array().cloned().unwrap_or_default()
}

fn selection(h: &ExecutorHandle) -> Vec<String> {
    ok(h, "edit.selection.get", json!({"context": "staging"}))["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

fn steps(h: &ExecutorHandle) -> usize {
    ok(h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len()
}

fn ready(tool: &str) -> (ExecutorHandle, String, String) {
    let h = fixture();
    ok(&h, "app.context.set", json!({"frame": 1}));
    ok(&h, "anim.tool.set", json!({"tool": tool}));
    let (arm, bob) = (id(&h, ARM), id(&h, BOB));
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bob]}));
    (h, arm, bob)
}

#[test]
fn a_click_with_any_bone_tool_selects_the_bone() {
    for tool in
        ["boneCreate", "boneSetup", "boneManipulate", "boneInverse", "boneForward", "boneInfluence", "boneParent"]
    {
        let (h, arm, bob) = ready(tool);
        let (root, tip) = bone_view(&h, &arm);
        let body = ((root.0 + tip.0) / 2.0, (root.1 + tip.1) / 2.0);
        let before = steps(&h);
        let tree = ok(&h, "anim.hierarchy.get", json!({}));
        let sent = click(&h, body, &[]);
        assert_eq!(sent.len(), 1, "{tool}: {sent:?}");
        assert_eq!(sent[0]["commandId"], "edit.selection.set", "{tool}: {sent:?}");
        assert_eq!(selection(&h), std::slice::from_ref(&arm), "{tool}: the click replaces the selection with the bone");
        assert_eq!(steps(&h), before, "{tool}: a selection is no undo step");
        assert_eq!(ok(&h, "anim.hierarchy.get", json!({})), tree, "{tool}: nothing created");
        // The extend modifier toggles: Bob added back, then the Arm taken out.
        ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [bob]}));
        click(&h, body, &["shift"]);
        let mut both = selection(&h);
        both.sort();
        let mut want = vec![arm.clone(), bob.clone()];
        want.sort();
        assert_eq!(both, want, "{tool}: the extend modifier adds the bone");
        click(&h, tip, &["shift"]);
        assert_eq!(
            selection(&h),
            std::slice::from_ref(&bob),
            "{tool}: the extend modifier on a selected bone removes it"
        );
        // Empty space: with the extend modifier nothing; without it, the selection cleared.
        let far = (5.0, 5.0);
        assert!(click(&h, far, &["shift"]).is_empty(), "{tool}: an extended click in empty space sends nothing");
        assert_eq!(selection(&h), std::slice::from_ref(&bob), "{tool}");
        click(&h, far, &[]);
        assert!(selection(&h).is_empty(), "{tool}: a click in empty space clears the selection");
        assert_eq!(steps(&h), before, "{tool}: still no undo step");
    }
}

/// The Scale tool grabs only the selected bone's tip (05 line 440); its click there is a selection click too: with
/// the extend modifier it takes the bone out (a press that grabbed nothing would leave it selected).
#[test]
fn the_scale_tool_s_click_on_a_bone_tip_selects_it() {
    let (h, arm, bob) = ready("scale");
    ok(&h, "edit.selection.set", json!({"context": "staging", "ids": [arm, bob]}));
    let (_, tip) = bone_view(&h, &arm);
    let before = steps(&h);
    let sent = click(&h, tip, &["shift"]);
    assert_eq!(sent[0]["commandId"], "edit.selection.set", "{sent:?}");
    assert_eq!(selection(&h), [bob], "the extended click toggles the bone out");
    assert_eq!(steps(&h), before);
}

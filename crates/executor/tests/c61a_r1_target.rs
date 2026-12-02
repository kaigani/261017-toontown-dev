#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;
use tt_executor::Origin;
// Handoff 3.3: fixed press targets; changed target refuses without a gesture commit.
#[test]
fn reparent_delete_lock_during_grab() {
    for (cmd, args) in [
        ("anim.hierarchy.detach", json!({"nodeIds":["scene:\"Intro\"/element:\"Bob\""]})),
        ("element.delete", json!({"elementIds":["scene:\"Intro\"/element:\"Bob\""]})),
        ("element.lock.set", json!({"elementIds":["scene:\"Intro\"/element:\"Bob\""],"locked":true})),
    ] {
        let h = fixture();
        let b = "scene:\"Intro\"/element:\"Bob\"";
        ok(&h, "app.context.set", json!({"elementId":b,"frame":1}));
        ok(&h, "anim.tool.set", json!({"tool":"transform"}));
        ok(&h, "edit.selection.set", json!({"context":"staging","ids":[b]}));
        let f = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap();
        let bb = &f["staging"]["furniture"]["box"];
        let x = (bb[0].as_f64().unwrap() + bb[2].as_f64().unwrap()) / 2.;
        let y = (bb[1].as_f64().unwrap() + bb[3].as_f64().unwrap()) / 2.;
        let p = h.scene_press(json!({"view":"cameraView","x":x,"y":y})).unwrap();
        ok(&h, cmd, args);
        let before = h.snapshot().unwrap().unwrap();
        let hist = ok(&h, "edit.history.get", json!({}));
        let e=h.pointer_in_window_grab(Origin::User,json!({"view":"cameraView","events":[{"type":"down","x":x,"y":y},{"type":"move","x":x+20.,"y":y},{"type":"up","x":x+40.,"y":y}]}),p["grabId"].as_u64());
        assert_eq!(e.error.as_ref().map(|e| e.code.as_str()), Some("gesture.targetChanged"), "{cmd}: {e:?}");
        let after = h.snapshot().unwrap().unwrap();
        for k in before.entry_keys() {
            assert_eq!(before.entry_raw_json(&k).unwrap(), after.entry_raw_json(&k).unwrap(), "{cmd}: {k:?}");
        }
        assert_eq!(ok(&h, "edit.history.get", json!({})), hist);
    }
}

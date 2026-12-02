#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "review")]
mod common;
use common::*;
use serde_json::json;
use tt_executor::Origin;
// 05 lines 399-400: changed channels only; one history step per committed drag.
#[test]
fn each_drag_keys_only_its_channels() {
    for (tool, channels) in
        [("rotate", json!(["rotation"])), ("scale", json!(["scale.x", "scale.y"])), ("skew", json!(["skew"]))]
    {
        let h = fixture();
        let b = "scene:\"Intro\"/element:\"Bob\"";
        ok(&h, "app.context.set", json!({"elementId":b,"frame":1}));
        ok(&h, "anim.tool.set", json!({"tool":tool}));
        ok(&h, "edit.selection.set", json!({"context":"staging","ids":[b]}));
        let f = serde_json::to_value(h.canvas_scene("cameraView").unwrap()).unwrap()["staging"]["furniture"].clone();
        let bbox = &f["box"];
        let n = |i: usize| bbox[i].as_f64().unwrap();
        let (x, y, tx, ty) = if tool == "rotate" {
            let c = &f["circle"]["centre"];
            let x = c[0].as_f64().unwrap();
            let y = c[1].as_f64().unwrap();
            let r = f["circle"]["radius"].as_f64().unwrap();
            (x + r, y, x, y - r)
        } else if tool == "scale" {
            (n(2), n(3), n(2) + 30., n(3) + 20.)
        } else {
            ((n(0) + n(2)) / 2., n(1), (n(0) + n(2)) / 2. + 20., n(1))
        };
        let history = ok(&h, "edit.history.get", json!({}));
        let before = get(&h, b);
        let press = h.scene_press(json!({"view":"cameraView","x":x,"y":y})).unwrap();
        // gesture runner cancels a sequence still pressed at its end (D-7c).
        let aborted=h.pointer_in_window_grab(Origin::User,json!({"view":"cameraView","events":[{"type":"down","x":x,"y":y},{"type":"move","x":(x+tx)/2.,"y":(y+ty)/2.},{"type":"move","x":tx,"y":ty}]}),press["grabId"].as_u64());
        assert!(aborted.error.is_none(), "{aborted:?}");
        h.scene_abort(press["grabId"].as_u64().unwrap()).unwrap();
        // 05 line 400: abort restores state/history after moves.
        assert_eq!(get(&h, b), before);
        assert_eq!(ok(&h, "edit.history.get", json!({})), history);
        let env=h.pointer(Origin::User,json!({"view":"cameraView","events":[{"type":"down","x":x,"y":y},{"type":"move","x":(x+tx)/2.,"y":(y+ty)/2.},{"type":"up","x":tx,"y":ty}]}));
        let r = env.result.unwrap();
        let cmds = r["commands"].as_array().unwrap();
        let last = cmds.last().unwrap();
        assert_eq!(last["envelope"]["result"]["keyedChannels"], channels, "{tool}: {r}");
        assert_eq!(
            ok(&h, "edit.history.get", json!({}))["entries"].as_array().unwrap().len(),
            history["entries"].as_array().unwrap().len() + 1
        );
    }
}

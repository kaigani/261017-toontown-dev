//! What the page of a particle effect reads (design note 7 §6.1), against the three commands whose facts it joins; and a
//! slider's held value of a block's settings (§6.4).

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tt_executor::{Envelope, ExecutorHandle, Invocation, InvokeOptions, Origin};

use crate::common::*;
use crate::support::*;
use crate::swarm::*;

fn page(h: &ExecutorHandle, effect: &str, frame: i64) -> Value {
    h.effect_page(json!({ "effectId": effect, "frame": frame })).unwrap()
}

/// Snow over frames 1 to 12, hail with two keyframes over 13 to 36, snow over 37 to 48.
fn three() -> (ExecutorHandle, String, Vec<String>) {
    let h = empty();
    let (fx, first) = block(&h, "Flakes", "snow", json!({}));
    let mut ids = vec![first];
    for (frame, ty) in [(37, "snow"), (13, "hail")] {
        let b = ok(&h, "fx.block.add", json!({ "effectId": fx, "frame": frame, "type": ty, "seed": frame }));
        ids.insert(1, b["blockId"].as_str().unwrap().to_owned());
    }
    ok(&h, "fx.keyframe.add", json!({ "effectId": fx, "frame": 15 }));
    ok(&h, "fx.params.set", json!({ "effectId": fx, "frame": 30, "values": { "scale": 150 } }));
    (h, fx, ids)
}

/// Every fact that a command has too is that command's, inside every block, at its ends, at a keyframe and between.
#[test]
fn the_page_says_what_the_commands_say() {
    let (h, fx, ids) = three();
    for (frame, at) in [(1, 0), (12, 0), (13, 1), (15, 1), (22, 1), (30, 1), (36, 1), (37, 2), (48, 2)] {
        ok(&h, "app.context.set", json!({ "frame": frame }));
        let p = page(&h, &fx, frame);
        let b = ok(&h, "fx.block.get", json!({ "effectId": fx, "frame": frame }));
        assert_eq!((&p["block"], &b["id"]), (&b, &json!(ids[at])), "{frame}");
        let v = ok(&h, "fx.params.get", json!({ "effectId": fx, "frame": frame }));
        assert_eq!((&p["values"], &p["isKeyframe"]), (&v["values"], &v["isKeyframe"]), "{frame}");
        // The commands stepped it: the count is there now.
        let p = page(&h, &fx, frame);
        assert_eq!((&p["liveCount"], &p["inside"]), (&v["derived"]["liveCount"], &json!(true)), "{frame}");
        let keys = ok(&h, "fx.keyframe.list", json!({ "effectId": fx }))["keyframes"].clone();
        let keys: Vec<i64> = keys.as_array().unwrap().iter().map(|k| k["frame"].as_i64().unwrap()).collect();
        assert_eq!((keys.is_empty(), &p["animated"]), (at != 1, &json!(at == 1)), "{frame}");
        // The keyframes are those of the whole effect, whichever block is shown.
        let all = [15, 30];
        let beside = (all.iter().rev().find(|k| **k < frame), all.iter().find(|k| **k > frame));
        assert_eq!((&p["previousKey"], &p["nextKey"]), (&json!(beside.0), &json!(beside.1)), "{frame}");
        let starts = [1, 13, 37];
        assert_eq!(p["previousBlock"], json!(at.checked_sub(1).map(|i| starts[i])), "{frame}");
        assert_eq!(p["nextBlock"], json!(starts.get(at + 1)), "{frame}");
        let whole = json!([frame, frame, 1, 48, 3, true, at == 1, 0]);
        let of = ["asked", "frame", "first", "last", "count", "known", "bounces", "drawings"].map(|k| p[k].clone());
        assert_eq!(json!(of), whole, "{frame}");
    }
}

/// Outside its blocks the page is the nearest one's, at its nearest frame, and says so; the reading changes nothing and
/// steps nothing.
#[test]
fn outside_the_blocks_it_is_the_nearest() {
    let (h, fx, ids) = three();
    ok(&h, "fx.timing.set", json!({ "effectId": fx, "startFrame": 5 }));
    let history = ok(&h, "edit.history.get", json!({}));
    for (frame, at, shown) in [(2, 0, 5), (60, 2, 52)] {
        let p = page(&h, &fx, frame);
        assert_eq!((&p["block"]["id"], &p["frame"]), (&json!(ids[at]), &json!(shown)));
        assert_eq!((&p["inside"], &p["isKeyframe"], &p["liveCount"]), (&json!(false), &json!(false), &json!(0)));
    }
    let p = page(&h, &fx, 20);
    assert_eq!((&p["inside"], &p["liveCount"]), (&json!(true), &Value::Null), "nobody has simulated it");
    assert_eq!(page(&h, &fx, 20), p);
    assert_eq!(ok(&h, "edit.history.get", json!({})), history);
    for (request, code) in [
        (json!({ "effectId": fx, "frame": 0 }), "anim.frameInvalid"),
        (json!({ "effectId": fx, "frames": 3 }), "arg.invalid"),
        (json!({ "frame": 3 }), "arg.invalid"),
        (json!({ "effectId": el("Nobody") }), "fx.notFound"),
    ] {
        assert_eq!(h.effect_page(request.clone()).unwrap_err().code, code, "{request}");
    }
}

/// The page is the window's read: no command has its name, and an agent's way to the facts is the three commands.
#[test]
fn no_command_is_the_page() {
    let registry = tt_executor::registry().unwrap();
    let named = |id: &str| id.contains("effectPage") || id.contains("effect_page");
    assert!(registry.entries().all(|e| !named(e.id())));
}

/// A slow simulation does not hold the page up: forty frames of the longest pre-roll are not stepped by it.
#[test]
fn it_waits_for_no_simulation() {
    let h = empty();
    let (fx, _) = block(&h, "Flakes", "snow", json!({ "simulationStart": -998, "maxParticles": 3000 }));
    ok(&h, "fx.params.set", json!({ "effectId": fx, "frame": 1, "values": { "intensity": 999 } }));
    let t = Instant::now();
    for frame in 1..=40 {
        assert_eq!(page(&h, &fx, frame)["liveCount"], Value::Null);
    }
    // One of these simulations alone takes longer than this on the fastest machine.
    assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
}

fn press(h: &ExecutorHandle, effect: &str) -> u64 {
    h.fx_preview(json!({ "effectId": effect, "frame": 1, "press": true })).unwrap()["press"].as_u64().unwrap()
}

fn release(h: &ExecutorHandle, n: u64, block: &str, values: Value) -> Envelope {
    let options = InvokeOptions { person: true, effect_press: Some(n), ..InvokeOptions::default() };
    let params = json!({ "blockId": block, "values": values });
    h.invoke(Invocation { command: "fx.block.set".to_owned(), params, origin: Origin::User, options })
}

/// A held setting of a block is what the Camera view shows and what the release commits, as one undo step; the document
/// keeps the old one meanwhile.
#[test]
fn a_held_setting_is_the_released_one() {
    let h = empty();
    let (fx, b) = block(&h, "Flakes", "snow", json!({}));
    let history = ok(&h, "edit.history.get", json!({}))["position"].clone();
    let before = stamp(&only(&h));
    let n = press(&h, &fx);
    for v in [400, 200] {
        let r = h.fx_preview(
            json!({ "effectId": fx, "frame": 1, "settings": { "blockId": b, "values": { "areaWidth": v } } }),
        );
        assert_eq!(r.unwrap(), json!({ "held": true }));
    }
    let held = stamp(&only(&h));
    assert_ne!(held, before);
    assert_eq!(ok(&h, "fx.block.get", json!({ "blockId": b }))["static"]["areaWidth"], json!(1600.0));
    let env = release(&h, n, &b, json!({ "areaWidth": 200 }));
    assert!(env.is_ok(), "{:?}", env.error);
    assert_eq!(stamp(&only(&h)), held);
    ok(&h, "edit.undo", json!({}));
    assert_eq!((ok(&h, "edit.history.get", json!({}))["position"].clone(), stamp(&only(&h))), (history, before));
}

/// The press knows the effect's blocks (E-23): a change of any of them by someone else refuses the release, a change and
/// its undo do not; and a setting of another effect's block is neither held nor released.
#[test]
fn a_release_over_another_change_of_a_block_is_refused() {
    let (h, fx, ids) = three();
    let width = |v: i64| json!({ "areaWidth": v });
    for other in &ids {
        let n = press(&h, &fx);
        ok(&h, "fx.block.set", json!({ "blockId": other, "values": { "areaDepth": 50 } }));
        let e = release(&h, n, &ids[0], width(300)).error.unwrap();
        assert_eq!((e.code.as_str(), &e.details["reason"]), ("gesture.targetChanged", &json!("value")));
        ok(&h, "edit.undo", json!({}));
    }
    let n = press(&h, &fx);
    ok(&h, "fx.block.seed.set", json!({ "blockId": ids[2], "seed": 9 }));
    ok(&h, "edit.undo", json!({}));
    assert!(release(&h, n, &ids[0], width(300)).is_ok());

    let (_, foreign) = block(&h, "Others", "rain", json!({}));
    let ask =
        |of: &str| json!({ "effectId": fx, "frame": 1, "settings": { "blockId": of, "values": { "areaWidth": 9 } } });
    let e = h.fx_preview(ask(&foreign)).unwrap_err();
    assert_eq!((e.code.as_str(), &e.details["pointer"]), ("arg.invalid", &json!("/settings/blockId")));
    let n = press(&h, &fx);
    let e = release(&h, n, &foreign, width(300)).error.unwrap();
    assert_eq!(e.details["reason"], json!("unknownPress"));
    // What the release would be refused for is refused while it is held.
    let mut none = ask(&ids[0]);
    none["settings"]["values"] = json!({ "areaWidth": 4000 });
    assert_eq!(h.fx_preview(none).unwrap_err().code, "fx.valueAboveMaximum");
    let mut two = ask(&ids[0]);
    two["values"] = json!({ "scale": 5 });
    assert_eq!(h.fx_preview(two).unwrap_err().code, "arg.invalid");
}

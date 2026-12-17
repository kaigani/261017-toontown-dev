//! What a request for places may ask for and how far an answer reaches (design note 7 §2, §3.2): its bounds, the last two
//! answers of a view, the project it is of, and the newest request of a view.

use std::time::Duration;

use serde_json::json;
use tt_executor::PlacesRequest;

use crate::common::*;
use crate::support::*;
use crate::swarm::*;

/// A block shows in the answer where the final renderer draws it, and nowhere else; a scene without one has no tree.
#[test]
fn a_block_is_in_the_answer_where_it_shows() {
    let h = empty();
    let (id, _) = block(&h, "Flakes", "snow", json!({}));
    let draws = |h: &_| scene(h)["draws"].clone();
    assert_eq!(draws(&h).as_array().unwrap().len(), 1, "alone in its scene");
    for (at, shown) in [(48, 1), (49, 0), (1, 1)] {
        frame(&h, at);
        assert_eq!(swarms(&scene(&h)).len(), shown, "frame {at}");
        assert_eq!(draws(&h).is_null(), shown == 0, "frame {at}");
    }
    ok(&h, "element.visibility.set", json!({ "elementIds": [id], "scope": "scene", "visible": false }));
    assert!(draws(&h).is_null(), "hidden");
    ok(&h, "edit.undo", json!({}));
    ok(&h, "fx.allEffects.set", json!({ "enabled": false }));
    assert!(draws(&h).is_null(), "effects off");
    ok(&h, "fx.allEffects.set", json!({ "enabled": true }));
    assert_eq!(swarms(&scene(&h)).len(), 1);
}

/// 64 blocks and no more; a stamp is sixteen digits.
#[test]
fn a_request_is_checked() {
    let h = empty();
    block(&h, "Fire", "fire", json!({}));
    let s = stamp(&only(&h));
    assert_eq!(ask(&h, &vec![s.clone(); 64]).unwrap().len(), 64);
    assert_eq!(ask(&h, &[]).unwrap(), []);
    assert_eq!(ask(&h, &vec![s.clone(); 65]).unwrap_err().code, "arg.invalid");
    let upper = s.to_uppercase();
    for bad in ["", "12", "+000000000000001", "zzzzzzzzzzzzzzzz", "00000000000000001", &upper] {
        if *bad == *s {
            continue;
        }
        assert_eq!(ask(&h, &[bad.to_owned()]).unwrap_err().code, "arg.invalid", "{bad}");
    }
    let other = |view: &str, opening: u64| {
        h.canvas_particles(PlacesRequest { view_id: view.to_owned(), stamps: vec![s.clone()], opening })
            .unwrap_err()
            .code
    };
    let opening = request(&h, &[]).opening;
    assert_eq!(other("nobody", opening), "canvas.stale");
    assert_eq!(other("cameraView", opening + 1), "canvas.stale");
}

/// 65,536 places and no more: 21 full blocks in one answer, and the 22nd is past it.
#[test]
fn an_answer_holds_the_places_of_twenty_one_full_blocks() {
    let h = empty();
    for i in 0..22 {
        // Every one full from its first frame.
        let full = json!({ "simulationStart": -20, "maxParticles": 3000, "lifetimeFrames": -1 });
        let (id, _) = block(&h, &format!("Rain {i}"), "rain", full);
        ok(&h, "fx.params.set", json!({ "effectId": id, "frame": 1, "values": { "intensity": 999 } }));
    }
    let stamps: Vec<String> = swarms(&scene(&h)).iter().map(stamp).collect();
    assert_eq!(stamps.len(), 22);
    let made = ask(&h, &stamps[..1]).unwrap();
    let full = made[0].1.as_ref().unwrap().len();
    let fits = 65_536 / full;
    assert!((21..22).contains(&fits), "{full} places a block");
    assert_eq!(ask(&h, &stamps[..fits]).unwrap().len(), fits);
    let e = ask(&h, &stamps[..=fits]).unwrap_err();
    assert_eq!((e.code.as_str(), &e.details["maximum"]), ("limit.exceeded", &json!(65_536)));
}

/// The places of a view's last answer and of the one before it can be asked for, whatever was edited since; not those of
/// an earlier one. An answer that shows the same places is no new one.
#[test]
fn the_last_two_answers_of_a_view_can_be_asked_for() {
    let h = empty();
    let (id, _) = block(&h, "Flakes", "snow", json!({ "simulationStart": -10 }));
    let at = |n: i64| {
        frame(&h, n);
        stamp(&only(&h))
    };
    let (one, two) = (at(1), at(2));
    let kept = ask(&h, std::slice::from_ref(&one)).unwrap();
    for _ in 0..3 {
        scene(&h);
    }
    assert_eq!(ask(&h, std::slice::from_ref(&one)).unwrap(), kept, "read again");
    // The effect gone from the document, its places are still the ones it had.
    ok(&h, "element.delete", json!({ "elementIds": [id] }));
    assert_eq!(ask(&h, &[one.clone(), two.clone()]).unwrap()[0], kept[0]);
    assert!(scene(&h)["draws"].is_null());
    assert_eq!(ask(&h, std::slice::from_ref(&one)).unwrap_err().code, "canvas.stale", "two answers ago");
    ask(&h, &[two]).unwrap();
}

/// Another project's answers hold nothing of this one, and a file opened again is another opening of it.
#[test]
fn a_project_left_leaves_no_places() {
    let h = empty();
    block(&h, "Flakes", "snow", json!({}));
    let s = stamp(&only(&h));
    let old = request(&h, std::slice::from_ref(&s));
    h.canvas_particles(old.clone()).unwrap();
    ok(&h, "project.create", json!({ "name": "Next", "onUnsaved": "discard" }));
    assert_eq!(h.canvas_particles(old).unwrap_err().code, "canvas.stale");
    assert_eq!(ask(&h, &[s]).unwrap_err().code, "canvas.stale");
}

/// A newer request of the view ends an older one; other callers are answered meanwhile, and the view's picture is no
/// request of its places.
#[test]
fn the_newest_request_is_the_one_answered() {
    let h = empty();
    block(&h, "Flakes", "snow", json!({}));
    let s = stamp(&only(&h));
    let of = request(&h, &[s]);
    h.hold_pictures(true);
    let held = |n: usize| {
        let (handle, of) = (h.clone(), of.clone());
        let asked = std::thread::spawn(move || handle.canvas_particles(of));
        assert!(h.wait_pictures_held(n, Duration::from_secs(20)));
        asked
    };
    let first = held(1);
    ok(&h, "doc.state.get", json!({}));
    let second = held(2);
    assert_eq!(first.join().unwrap().unwrap_err().code, "canvas.stale");
    let picture = {
        let h = h.clone();
        let of = tt_executor::PictureRequest { view_id: "cameraView".into(), width: 64, height: 36, scale: 1.0 };
        std::thread::spawn(move || h.canvas_picture(of))
    };
    assert!(h.wait_pictures_held(2, Duration::from_secs(20)));
    h.hold_pictures(false);
    second.join().unwrap().unwrap();
    picture.join().unwrap().unwrap();
}

//! The document thread never steps a block and never waits for one (ruling G-31 item 7; design note 6 §9): while a call
//! that needs a block's particles works, a query and an edit of other callers are answered, and the call then answers
//! whole, of the document it was asked for.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tt_executor::{Envelope, ExecutorHandle, Invocation};

use crate::common::*;
use crate::support::*;

const LONG: Duration = Duration::from_secs(20);

fn call(h: &ExecutorHandle, command: &str, params: &Value) -> std::thread::JoinHandle<Envelope> {
    let (h, inv) = (h.clone(), Invocation::user(command, params.clone()));
    std::thread::spawn(move || h.invoke(inv))
}

/// An answer without its time.
fn plain(mut v: Value) -> Value {
    if let Some(m) = v.as_object_mut() {
        m.remove("renderMs");
    }
    v
}

#[test]
fn others_are_answered_while_a_block_is_stepped() {
    let h = fixture();
    let blocks = json!([{ "type": "snow", "seed": 5, "static": { "duration": 48, "simulationStart": -60 } }]);
    let id = effect(&h, "natureParticles", json!({ "startFrame": 1, "blocks": blocks }));
    let b = ok(&h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].clone();
    // The view's hit test is at the current frame.
    ok(&h, "app.context.set", json!({ "elementId": id, "frame": 40 }));
    let mut differ = 0;
    let calls = [
        ("fx.particles.get", json!({ "effectId": id, "frame": 40 })),
        ("fx.renderList.get", json!({ "sceneId": INTRO, "frame": 40, "includeParticles": true })),
        ("fx.params.get", json!({ "effectId": id, "frame": 40 })),
        ("fx.hitTest.run", json!({ "viewId": "cameraView", "x": 400, "y": 300 })),
        ("inspect.frame.describe", json!({ "sceneId": INTRO, "frame": 40, "detail": "full" })),
        (
            "inspect.hitTest",
            json!({ "space": "image", "sceneId": INTRO, "frame": 40, "point": { "x": 0.5, "y": 0.5 } }),
        ),
        ("render.frame.run", json!({ "sceneId": INTRO, "frame": 40, "width": 320, "height": 180 })),
        ("inspect.contactSheet.render", json!({ "sceneId": INTRO, "frames": [20, 40], "cellWidth": 80 })),
    ];
    for (i, (command, params)) in calls.into_iter().enumerate() {
        let before = plain(ok(&h, command, params.clone()));
        let asked = rev(&h);
        h.hold_pictures(true);
        let working = call(&h, command, &params);
        assert!(h.wait_pictures_held(1, LONG), "{command}: the block is stepped on the document thread");
        let t = Instant::now();
        ok(&h, "doc.state.get", json!({}));
        // The edit is one of the block itself: a late answer of the new document would show it.
        ok(&h, "fx.block.seed.set", json!({ "blockId": b, "seed": 100 + i }));
        let took = t.elapsed();
        // Still held: the two answers did not wait for it, whatever the machine.
        assert!(!working.is_finished(), "{command}");
        if std::env::var("TT_BUDGET_RECEIPT").is_ok_and(|v| v == "1") {
            assert!(took < Duration::from_millis(100), "{command}: a query and an edit took {took:?}");
        }
        h.hold_pictures(false);
        let env = working.join().unwrap();
        assert!(env.is_ok(), "{command}: {env:?}");
        assert_eq!(plain(env.result.unwrap()), before, "{command}: of the document it was asked for");
        assert!(rev(&h) > asked);
        differ += usize::from(plain(ok(&h, command, params)) != before);
    }
    // The particles' own answers and the pictures are others with another seed, so equal ones above say something.
    assert!(differ >= 4, "{differ}");
}

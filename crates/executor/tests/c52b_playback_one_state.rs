//! M5 C5.2b round 2, ruling E-86 item 3 (the live closure's step 10): one state, one answer. During playback
//! `app.state.get`'s `playback.playing` reported false while `playback.state.get` reported true: the member was a
//! placeholder from M1, left behind when M5 C5.1a made playback. Both read the playback clock's state, while it plays
//! and after it stops.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

use common::*;
use serde_json::json;
use tt_executor::ExecutorHandle;

fn both(h: &ExecutorHandle) -> (bool, bool) {
    let app = ok(h, "app.state.get", json!({}))["playback"]["playing"].as_bool().unwrap();
    let clock = ok(h, "playback.state.get", json!({}))["playing"].as_bool().unwrap();
    (app, clock)
}

#[test]
fn app_state_and_playback_state_answer_the_same_while_playing_and_after_stop() {
    let h = fixture();
    assert_eq!(both(&h), (false, false), "before playback");
    ok(&h, "playback.loop.set", json!({"enabled": true}));
    ok(&h, "playback.start", json!({}));
    assert_eq!(both(&h), (true, true), "while playing");
    // A few ticks later (the clock runs on its own thread): still one answer.
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert_eq!(both(&h), (true, true), "while playing, after ticks");
    ok(&h, "playback.stop", json!({}));
    assert_eq!(both(&h), (false, false), "after stop");
}

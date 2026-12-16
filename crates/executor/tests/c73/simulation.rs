//! `fx.simulation.run` (06 §8.3; G-31 condition 7; design note §9).

use std::time::Duration;

use serde_json::{Value, json};
use tt_executor::{ExecutorHandle, JobState};

use crate::common::*;
use crate::support::*;

fn snow(h: &ExecutorHandle, fixed: Value) -> (String, String) {
    let blocks = json!([{ "type": "snow", "seed": 5, "static": fixed }]);
    let id = effect(h, "natureParticles", json!({ "startFrame": 1, "blocks": blocks }));
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].as_str().unwrap().to_owned();
    (id, b)
}

fn finished(h: &ExecutorHandle, params: Value) -> Value {
    let job = ok(h, "fx.simulation.run", params)["jobId"].as_str().unwrap().to_owned();
    let (r, timed_out) = h.jobs().wait(&job, Duration::from_secs(60)).unwrap();
    assert!(!timed_out && r.state == JobState::Succeeded, "{r:?}");
    r.result.unwrap()
}

/// The steps from the pre-roll's first frame and the most particles of any of them, the same whatever was kept before.
#[test]
fn it_counts_its_steps_and_its_peak() {
    let h = fixture();
    let (id, b) = snow(&h, json!({ "duration": 48, "simulationStart": -20 }));
    let first = finished(&h, json!({ "effectId": id, "toFrame": 30 }));
    let count = |frame: i64| {
        let p = json!({ "effectId": id, "blockId": b, "frame": frame, "limit": 1 });
        ok(&h, "fx.particles.get", p)["count"].as_u64().unwrap()
    };
    let peak = (-20..=30).map(count).max().unwrap();
    assert!(peak > 0);
    assert_eq!(first, json!({ "framesSimulated": 51, "peakCount": peak }));
    assert_eq!(finished(&h, json!({ "effectId": id, "toFrame": 30 })), first, "again, with every state kept");
    // A frame of the pre-roll belongs to a named block only, as `fx.particles.get` has it.
    let early = finished(&h, json!({ "effectId": id, "blockId": b, "toFrame": -20 }));
    assert_eq!(early, json!({ "framesSimulated": 1, "peakCount": count(-20) }));
}

#[test]
fn it_refuses_what_is_no_frame_of_a_block() {
    let h = fixture();
    let (id, b) = snow(&h, json!({ "duration": 48, "simulationStart": -20 }));
    let blur = blur(&h);
    for (params, code, at) in [
        (json!({ "effectId": id, "toFrame": 0 }), "fx.valueBelowMinimum", "/toFrame"),
        (json!({ "effectId": id, "toFrame": 100_001 }), "fx.valueAboveMaximum", "/toFrame"),
        (json!({ "effectId": id, "toFrame": 49 }), "fx.frameOutsideSpan", "/toFrame"),
        (json!({ "effectId": id, "blockId": b, "toFrame": -21 }), "fx.frameOutsideSpan", "/toFrame"),
        (json!({ "effectId": id, "blockId": b, "toFrame": 49 }), "fx.frameOutsideSpan", "/toFrame"),
        (json!({ "effectId": id, "blockId": "scene:#9", "toFrame": 1 }), "fx.notFound", "/blockId"),
        (json!({ "effectId": blur, "toFrame": 1 }), "fx.wrongType", "/effectId"),
    ] {
        assert_eq!(refused(&h, "fx.simulation.run", params.clone()), (code.into(), at.into()), "{params}");
    }
    let dry = with(
        &h,
        "fx.simulation.run",
        json!({ "effectId": id, "toFrame": 10 }),
        tt_executor::InvokeOptions { dry_run: true, ..Default::default() },
    );
    assert_eq!(dry.result.unwrap()["jobId"], "dryRun");
}

/// A long simulation holds nobody up and stops when it is cancelled, with what it did.
#[test]
fn it_runs_beside_other_callers_and_stops() {
    let h = fixture();
    let (id, _) = snow(&h, json!({ "duration": 20_000, "maxParticles": 3000 }));
    let job = ok(&h, "fx.simulation.run", json!({ "effectId": id, "toFrame": 20_000 }))["jobId"].clone();
    // An edit and a query are answered while it runs.
    ok(&h, "element.rename", json!({ "elementId": id, "name": "Blizzard" }));
    ok(&h, "doc.state.get", json!({}));
    let job = job.as_str().unwrap();
    assert!(h.jobs().list(Some(job), None).iter().all(|r| !r.state.is_final()), "still running");
    ok(&h, "job.cancel", json!({ "jobId": job }));
    let (r, timed_out) = h.jobs().wait(job, Duration::from_secs(30)).unwrap();
    assert!(!timed_out && r.state == JobState::Cancelled, "{r:?}");
    let done = r.result.unwrap()["framesSimulated"].as_u64().unwrap();
    assert!(done < 20_000, "{done}");
}

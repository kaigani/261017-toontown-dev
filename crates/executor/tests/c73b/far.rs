//! Particle frames that are far away (design note 7 §3.3; ruling G-58 condition 1): what a request steps itself, the job
//! a view has for the rest, whose it is and when it ends, and what a played frame finds ready.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tt_executor::ExecutorHandle;

use crate::common::*;
use crate::support::*;
use crate::swarm::*;

/// The fixture's scene with nothing in it and the Camera view open.
fn viewed() -> ExecutorHandle {
    let h = empty();
    // Not in the centre, so that it can be closed.
    ok(&h, "window.panel.move", json!({ "panelId": "drawingView", "area": "central" }));
    ok(&h, "window.panel.set", json!({ "panelId": "cameraView", "visible": true }));
    h
}

/// A block of 3,000 flakes over 2,000 frames from frame 1.
fn long(h: &ExecutorHandle, name: &str, seed: u32) -> (String, String) {
    let of = json!({ "type": "snow", "seed": seed, "static": { "duration": 2000, "maxParticles": 3000 } });
    let made = json!({ "type": "natureParticles", "sceneId": INTRO, "name": name, "startFrame": 1, "blocks": [of] });
    let id = ok(h, "fx.create", made)["effectIds"][0].as_str().unwrap().to_owned();
    let b = ok(h, "fx.block.get", json!({ "effectId": id, "frame": 1 }))["id"].as_str().unwrap().to_owned();
    (id, b)
}

#[derive(Debug, PartialEq)]
enum State {
    Places(usize),
    Refused,
    Pending(String),
    Cancelled,
}

/// Each block's state, by the description of the payload alone (`docs/canvas-format.md` §25.3).
fn states(h: &ExecutorHandle, stamps: &[String]) -> Vec<State> {
    let bytes = h.canvas_particles(request(h, stamps)).unwrap().to_bytes(1);
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    (0..stamps.len())
        .map(|i| {
            let at = 40 + i * 24;
            let (state, n) = (u32_at(at + 8), u32_at(at + 12) as usize);
            let from = u64::from_le_bytes(bytes[at + 16..at + 24].try_into().unwrap()) as usize;
            match state {
                0 => State::Places(n),
                1 => State::Refused,
                2 => State::Pending(String::from_utf8(bytes[from..from + n].to_vec()).unwrap()),
                3 => {
                    assert_eq!((n, from), (0, bytes.len()));
                    State::Cancelled
                }
                other => panic!("state {other}"),
            }
        })
        .collect()
}

/// What the view answers at its frame now.
fn now(h: &ExecutorHandle) -> State {
    let stamps = [stamp(&only(h))];
    states(h, &stamps).remove(0)
}

fn job_of(s: State) -> String {
    let State::Pending(job) = s else { panic!("{s:?}") };
    job
}

/// The simulations among the jobs.
fn jobs(h: &ExecutorHandle) -> Vec<Value> {
    let all = ok(h, "job.list", json!({ "all": true }));
    let all = all.as_array().cloned().unwrap_or_else(|| all["jobs"].as_array().unwrap().clone());
    all.into_iter().filter(|j| j["commandId"] == json!("fx.simulation.run")).collect()
}

fn ended(h: &ExecutorHandle, job: &str) -> Value {
    let done = ok(h, "job.wait", json!({ "jobId": job, "timeoutMs": 60_000 }));
    let of = if done.get("job").is_some() { done["job"].clone() } else { done };
    assert!(["succeeded", "cancelled", "failed"].contains(&of["state"].as_str().unwrap()), "{of}");
    of
}

/// 750,000 steps of a particle are made while the caller waits, and one frame more is a job.
#[test]
fn a_frame_of_750_000_steps_is_stepped_at_once_and_a_further_one_by_a_job() {
    let h = viewed();
    long(&h, "Near", 1);
    frame(&h, 250);
    assert!(matches!(now(&h), State::Places(n) if n > 1000));
    assert_eq!(jobs(&h), Vec::<Value>::new());
    let h = viewed();
    long(&h, "Far", 1);
    frame(&h, 251);
    let job = job_of(now(&h));
    let of = ended(&h, &job);
    assert_eq!(of["state"], "succeeded", "{of}");
    assert_eq!(of["result"]["framesSimulated"], 251);
    assert!(of["result"]["peakCount"].as_u64().unwrap() > 1000);
    assert!(matches!(now(&h), State::Places(n) if n > 1000));
    // From what is kept, the next 250 are near again.
    frame(&h, 500);
    assert!(matches!(now(&h), State::Places(_)));
    assert_eq!(jobs(&h).len(), 1);
}

/// The frame a job reached is held for the view past the bound of the states kept, counted, and let go of with the
/// view's need; the requests in between step nothing (ruling G-63 item 1).
#[test]
fn a_frame_a_job_reached_is_held_until_no_view_needs_it() {
    let h = viewed();
    long(&h, "Far", 3);
    frame(&h, 400);
    assert_eq!(h.particle_states_held(), 0);
    let job = job_of(now(&h));
    assert_eq!(ended(&h, &job)["state"], "succeeded");
    for _ in 0..3 {
        assert!(matches!(now(&h), State::Places(n) if n > 1000));
    }
    assert!(h.particle_states_held() > 0, "held and counted");
    frame(&h, 3);
    assert!(matches!(now(&h), State::Places(_)));
    assert_eq!(h.particle_states_held(), 0, "let go of");
    assert_eq!(jobs(&h).len(), 1, "no job again");
}

/// The job is the view's: no step to undo, no action of anybody's, and the places it leads to are the final renderer's.
#[test]
fn a_views_job_is_no_action_of_the_persons() {
    let h = viewed();
    let (id, _) = long(&h, "Far", 2);
    frame(&h, 900);
    let before = (ok(&h, "edit.history.get", json!({})), ok(&h, "doc.state.get", json!({})));
    let log = |h: &ExecutorHandle| {
        let all = ok(h, "agent.activity.list", json!({}));
        all.to_string().matches("fx.simulation.run").count()
    };
    assert_eq!(log(&h), 0);
    h.hold_particle_jobs(true);
    let job = job_of(now(&h));
    let of = jobs(&h);
    assert_eq!((of.len(), &of[0]["jobId"], &of[0]["cancellable"]), (1, &json!(job), &json!(true)));
    assert_eq!((ok(&h, "edit.history.get", json!({})), ok(&h, "doc.state.get", json!({}))), before);
    assert_eq!(log(&h), 0, "in nobody's activity");
    h.hold_particle_jobs(false);
    ended(&h, &job);
    let State::Places(n) = now(&h) else { panic!() };
    let list = ok(&h, "fx.particles.get", json!({ "effectId": id, "frame": 900, "space": "scene" }));
    let seen = list["particles"].as_array().unwrap().iter().filter(|p| p["alpha"].as_f64().unwrap() > 0.0).count();
    assert_eq!(n, seen);
}

/// A frame the running job passes waits for it, also one it has to go a little further for; another block ends it. A view
/// has one job.
#[test]
fn a_view_has_one_job() {
    let h = viewed();
    long(&h, "One", 3);
    h.hold_particle_jobs(true);
    frame(&h, 900);
    let job = job_of(now(&h));
    assert_eq!(job_of(now(&h)), job, "asked again");
    for at in [600, 899, 901, 1200] {
        frame(&h, at);
        assert_eq!(job_of(now(&h)), job, "frame {at}");
    }
    // Two blocks that are both far are one job's.
    long(&h, "Two", 4);
    let stamps: Vec<String> = swarms(&scene(&h)).iter().map(stamp).collect();
    let both = states(&h, &stamps);
    let [State::Pending(a), State::Pending(b)] = &*both else { panic!("{both:?}") };
    assert!(a == b && *a != job);
    assert_eq!(ended(&h, &job)["state"], "cancelled", "the first has no view any more");
    h.hold_particle_jobs(false);
    let of = ended(&h, a);
    assert_eq!(of["state"], "succeeded");
    // What the first job made was kept for the second, but for the frames it never came to.
    assert!(of["result"]["framesSimulated"].as_u64().unwrap() <= 2400, "{of}");
    assert!(states(&h, &stamps).iter().all(|s| matches!(s, State::Places(_))));
    assert_eq!(jobs(&h).len(), 2);
}

/// Cancelled by the person, a frame is not simulated again until the view needs another one.
#[test]
fn a_cancelled_frame_stays_so_until_the_view_needs_another() {
    let h = viewed();
    let (id, _) = long(&h, "Far", 5);
    h.hold_particle_jobs(true);
    frame(&h, 900);
    let job = job_of(now(&h));
    ok(&h, "job.cancel", json!({ "jobId": job }));
    assert_eq!(ended(&h, &job)["state"], "cancelled");
    let wait = Instant::now();
    while now(&h) != State::Cancelled {
        assert!(wait.elapsed() < Duration::from_secs(20));
    }
    // Asked again for the same, also after an edit that changes nothing of the simulation.
    ok(&h, "element.rename", json!({ "elementId": id, "name": "Other" }));
    assert_eq!(now(&h), State::Cancelled);
    assert_eq!(jobs(&h).len(), 1);
    // A frame near a kept state is stepped as ever, and the frame before is then a new need.
    frame(&h, 10);
    assert!(matches!(now(&h), State::Places(_)));
    frame(&h, 900);
    assert_ne!(job_of(now(&h)), job);
    // The same block with another seed is another need too.
    let second = job_of(now(&h));
    ok(&h, "job.cancel", json!({ "jobId": second }));
    ended(&h, &second);
    ok(&h, "fx.block.seed.set", json!({ "blockId": b_of(&h, &id), "seed": 77 }));
    assert_ne!(job_of(now(&h)), second);
    h.hold_particle_jobs(false);
}

fn b_of(h: &ExecutorHandle, effect: &str) -> String {
    ok(h, "fx.block.get", json!({ "effectId": effect, "frame": 1 }))["id"].as_str().unwrap().to_owned()
}

/// Every way a job loses its view ends it: another frame near by, the effect deleted or hidden, the effects off, the
/// project left.
#[test]
fn a_job_ends_with_what_needs_it() {
    type Leave = fn(&ExecutorHandle, &str);
    let ways: [(&str, Leave); 8] = [
        ("a near frame", |h, _| {
            frame(h, 5);
            assert!(matches!(now(h), State::Places(_)));
        }),
        ("a frame without the block", |h, _| {
            ok(h, "fx.block.set", json!({ "blockId": b_of(h, &effect_of(h)), "values": { "duration": 20 } }));
            scene(h);
        }),
        ("deleted", |h, id| {
            ok(h, "element.delete", json!({ "elementIds": [id] }));
            scene(h);
        }),
        ("hidden", |h, id| {
            ok(h, "element.visibility.set", json!({ "elementIds": [id], "scope": "scene", "visible": false }));
            scene(h);
        }),
        ("effects off", |h, _| {
            ok(h, "fx.allEffects.set", json!({ "enabled": false }));
            scene(h);
        }),
        ("the view closed", |h, _| {
            ok(h, "window.panel.set", json!({ "panelId": "cameraView", "visible": false }));
        }),
        ("another view in its window", |h, _| {
            ok(h, "view.type.set", json!({ "viewId": "cameraView", "type": "side" }));
        }),
        ("the project left", |h, _| {
            ok(h, "project.create", json!({ "name": "Next", "onUnsaved": "discard" }));
        }),
    ];
    for (way, leave) in ways {
        let h = viewed();
        let (id, _) = long(&h, "Far", 6);
        h.hold_particle_jobs(true);
        frame(&h, 900);
        let job = job_of(now(&h));
        // A dry run that would leave it leaves it as it is.
        let steps = json!([
            { "id": "element.delete", "params": { "elementIds": [id] } },
            { "id": "window.panel.set", "params": { "panelId": "cameraView", "visible": false } },
        ]);
        for atomic in [true, false] {
            let dry = json!({ "label": "Leave", "dryRun": true, "atomic": atomic, "steps": steps });
            let env = batch(&h, dry);
            assert!(env.is_ok(), "{way}: {env:?}");
        }
        assert_eq!(job_of(now(&h)), job, "{way}: after a dry run");
        leave(&h, &id);
        assert_eq!(ended(&h, &job)["state"], "cancelled", "{way}");
        assert_eq!(jobs(&h).len(), 1, "{way}");
    }
}

fn effect_of(h: &ExecutorHandle) -> String {
    only(h)["particles"]["effectId"].as_str().unwrap().to_owned()
}

/// A second view that needs the same waits for the same job, which lives as long as one of them does.
#[test]
fn one_job_serves_two_views() {
    let h = viewed();
    long(&h, "Far", 7);
    h.hold_particle_jobs(true);
    frame(&h, 900);
    let job = job_of(now(&h));
    let other = "topView".to_owned();
    ok(&h, "view.type.set", json!({ "viewId": other, "type": "camera" }));
    ok(&h, "window.panel.set", json!({ "panelId": other, "visible": true }));
    let ask = |view: &str| {
        let shown = serde_json::to_value(h.canvas_scene(view).unwrap()).unwrap();
        let stamps = vec![stamp(&swarms(&shown)[0])];
        let of = tt_executor::PlacesRequest { view_id: view.to_owned(), ..request(&h, &stamps) };
        h.canvas_particles(of).unwrap().to_bytes(1)
    };
    assert!(ask(&other).ends_with(job.as_bytes()));
    assert_eq!(jobs(&h).len(), 1);
    // Closed, it leaves the first view's job alone; so does the first when the other still needs it.
    ok(&h, "window.panel.set", json!({ "panelId": other, "visible": false }));
    assert_eq!(job_of(now(&h)), job);
    assert_eq!(jobs(&h)[0]["state"], "running");
    h.hold_particle_jobs(false);
    assert_eq!(ended(&h, &job)["state"], "succeeded");
}

/// While it plays, a view's answer has the next frame stepped, and the first frame of a block that begins soon.
#[test]
fn a_played_frame_finds_its_particles_ready() {
    let h = viewed();
    let (id, first) = block(&h, "Flakes", "snow", json!({}));
    ok(&h, "fx.block.add", json!({ "effectId": id, "frame": 25 }));
    let second = ok(&h, "fx.block.get", json!({ "effectId": id, "frame": 25 }))["id"].as_str().unwrap().to_owned();
    assert_ne!(first, second);
    ok(&h, "fx.block.set", json!({ "blockId": second, "values": { "simulationStart": -200 } }));
    let wait = |what: &str, is: &dyn Fn() -> bool| {
        let from = Instant::now();
        while !is() {
            assert!(from.elapsed() < Duration::from_secs(30), "{what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    // Standing still prepares nothing.
    frame(&h, 3);
    now(&h);
    std::thread::sleep(Duration::from_millis(100));
    assert!(h.particles_stepped(&id, 3) && !h.particles_stepped(&id, 4) && !h.particles_stepped(&id, 25));
    ok(&h, "playback.range.set", json!({ "start": 2, "end": 40 }));
    ok(&h, "playback.start", json!({ "fromFrame": 3 }));
    // It plays by its own clock: what is ready is ahead of it, whatever the frame is.
    wait("the next frames", &|| {
        scene(&h);
        h.particles_stepped(&id, 25) && (4..24).any(|f| h.particles_stepped(&id, f))
    });
    ok(&h, "playback.stop", json!({}));
}

/// An agent that captures the window is told what the view says beside the picture.
#[test]
fn a_capture_says_that_particles_are_missing() {
    use std::sync::Arc;

    #[derive(Debug)]
    struct Io;
    impl tt_executor::AttachedIo for Io {
        fn route_pointer(
            &self,
            _: &str,
            _: &tt_executor::Origin,
            _: &Value,
            _: Duration,
        ) -> Option<tt_executor::Envelope> {
            None
        }
        fn capture(
            &self,
            view: &str,
            _: Option<[f64; 4]>,
            _: u32,
            _: Duration,
        ) -> Result<tt_executor::CapturedPng, tt_executor::CommandError> {
            Ok(tt_executor::CapturedPng { png: vec![1, 2, 3], width: 1, height: 1, view_id: view.into() })
        }
    }
    let h = viewed();
    h.set_attached_io(Some(Arc::new(Io)));
    let says = |text: Option<&str>| {
        let notice = text.map(|t| json!({ "role": "text", "id": "cameraView.particlesNotice", "label": t }));
        let canvas =
            json!({ "role": "canvas", "id": "cameraView.canvas", "children": notice.into_iter().collect::<Vec<_>>() });
        let tree = json!({ "role": "window", "id": "main", "children": [canvas] });
        h.report_shell(tt_executor::host::ShellReport {
            attached: Some(true),
            ui_tree: Some(tree),
            ..Default::default()
        });
        ["window", "cameraView", "timeline"].map(|target| {
            let env = run(&h, "inspect.screenshot", json!({ "target": target }));
            assert!(env.is_ok(), "{env:?}");
            env.warnings.into_iter().map(|w| (w.code, w.message)).collect::<Vec<_>>()
        })
    };
    let text = "cameraView: Particles: frame 900 is being simulated".to_owned();
    let told = vec![("view.particlesPending".to_owned(), text)];
    assert_eq!(says(Some("Particles: frame 900 is being simulated")), [told.clone(), told, vec![]]);
    assert_eq!(says(None), [vec![], vec![], vec![]]);
}

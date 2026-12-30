//! M8 C8.1b: the output device on a workstation (CI runners have none; `--ignored` runs it). It plays silence only:
//! the position advances with the wall clock, never backwards, the lead stays within the ring and the device's buffer,
//! and a stop closes the stream so a second start opens it again.
#![cfg(any(windows, target_os = "macos"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

use std::time::{Duration, Instant};

use tt_audio::output::AudioOut;
use tt_desktop::audio::DeviceOut;

#[test]
#[ignore = "needs an output device (workstation only)"]
fn the_device_position_follows_the_wall_clock() {
    let mut out = DeviceOut::default();
    out.start(48_000).expect("an output device");
    println!("device {:?} at {:?} Hz", out.name(), out.device_rate());
    std::thread::sleep(Duration::from_millis(300));
    let t0 = Instant::now();
    let p0 = out.position();
    let mut last = p0;
    let mut worst_lead = 0;
    let silence = vec![0.0f32; 2 * 480];
    let mut leads = Vec::new();
    while t0.elapsed() < Duration::from_secs(2) {
        let p = out.position();
        assert!(p >= last, "the position went back: {last} then {p}");
        last = p;
        let lead = out.lead();
        worst_lead = worst_lead.max(lead);
        leads.push(lead);
        out.push(p + lead, &silence);
        std::thread::sleep(Duration::from_millis(3));
    }
    let played = last - p0;
    let elapsed = t0.elapsed().as_secs_f64();
    let drift_ms = (played as f64 / 48.0) - elapsed * 1000.0;
    println!(
        "played {played} frames in {elapsed:.3} s (drift {drift_ms:.1} ms); worst lead {worst_lead} frames; underruns {}",
        out.underruns()
    );
    leads.sort_unstable();
    let (request, latency) = out.callback_figures();
    println!(
        "lead min {} median {} p95 {} max {}; last request {request} frames; latency {:.1} ms",
        leads[0],
        leads[leads.len() / 2],
        leads[leads.len() * 95 / 100],
        leads[leads.len() - 1],
        latency as f64 / 1e6
    );
    assert!(drift_ms.abs() < 30.0, "drift {drift_ms} ms");
    assert!(worst_lead < 48 * 100, "lead {worst_lead} frames");
    assert!(!out.lost());
    out.stop();
    assert_eq!(out.position(), 0);
    out.start(48_000).expect("opens again");
    std::thread::sleep(Duration::from_millis(200));
    assert!(out.position() > 0);
    out.stop();
}

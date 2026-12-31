//! The output device (design note 1 §6): the system's default output device in shared mode, 32-bit float samples, at the
//! device's own rate.
//!
//! Three threads take part. The feeder (the executor's) queues 48 kHz blocks by stream frame into a [`Staging`]; a pump
//! thread converts what is due to the device's rate and keeps a lock-free ring (`rtrb`) a few milliseconds ahead of the
//! device; the device's callback only copies from the ring and counts frames, so it never waits on a lock. An empty ring
//! plays silence and is counted. The ring stays fed with silence while nothing plays, so the device's frame count and
//! the stream's frames advance together.
//!
//! The position is the callback's frame count, interpolated by the monotonic clock between callbacks and less the
//! latency the library reports ([`heard_frame`]), never moving backwards.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use tt_audio::output::{AudioOut, Unavailable};
use tt_audio::staging::{Staging, heard_frame};

/// The ring's capacity.
const RING_MS: u64 = 100;
/// The ring is kept at least this far ahead of the callback (more when the device asks for more at a time): the pump's
/// turn is not 2 ms but up to 3.8 ms at p99 and 8 ms at p99.9 on the reference machine, so one and a half small requests
/// alone run dry (C81B-R1S-04, H-23: at 128-frame requests, 1.5 x the request underran where the floor did not; the
/// figures are in design note 1 §12 and SI-285, the measurement `small_requests_need_the_floor`).
const FILL_MS: u64 = 10;
/// The pump's period.
const PUMP_PERIOD: Duration = Duration::from_millis(2);
/// How long opening the device may take.
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// Reads of the callback's figures before the last known position is answered.
const READ_TRIES: u32 = 64;

/// What the callback writes and the other threads read.
#[derive(Debug)]
struct Shared {
    epoch: Instant,
    rate: u32,
    /// A sequence lock over the last callback's figures: odd while they are written.
    seq: AtomicU64,
    /// The first device frame the last callback handed over.
    start: AtomicU64,
    /// Frames it handed over from the ring.
    len: AtomicU64,
    /// When its first frame is heard, in nanoseconds since `epoch`.
    first_ns: AtomicU64,
    /// The frames the last callback asked for (the first may ask for the device's whole buffer; later ones ask for one
    /// period).
    request: AtomicU64,
    /// The output latency the library reported last.
    latency_ns: AtomicU64,
    /// The position answered last (it never moves backwards).
    heard: AtomicU64,
    /// Callbacks that found the ring short, and underruns the library reported.
    underruns: AtomicU64,
    /// The device was lost (unplugged, or its stream failed).
    lost: AtomicBool,
    /// The pump stops.
    stop: AtomicBool,
}

impl Shared {
    fn new(rate: u32) -> Self {
        Self {
            epoch: Instant::now(),
            rate,
            seq: AtomicU64::new(0),
            start: AtomicU64::new(0),
            len: AtomicU64::new(0),
            first_ns: AtomicU64::new(0),
            request: AtomicU64::new(0),
            latency_ns: AtomicU64::new(0),
            heard: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
            lost: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        }
    }

    fn now_ns(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }

    /// The callback's record of what it handed over (never blocks).
    fn record(&self, start: u64, len: u64, first_ns: u64) {
        self.seq.fetch_add(1, Ordering::AcqRel);
        self.start.store(start, Ordering::Release);
        self.len.store(len, Ordering::Release);
        self.first_ns.store(first_ns, Ordering::Release);
        self.seq.fetch_add(1, Ordering::AcqRel);
    }

    /// The device frame heard now.
    fn heard(&self) -> u64 {
        for _ in 0..READ_TRIES {
            let a = self.seq.load(Ordering::Acquire);
            if a % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let start = self.start.load(Ordering::Acquire);
            let len = self.len.load(Ordering::Acquire);
            let first = self.first_ns.load(Ordering::Acquire);
            if self.seq.load(Ordering::Acquire) != a {
                continue;
            }
            let h = if first == 0 { 0 } else { heard_frame(start, len, first, self.now_ns(), self.rate) };
            return self.heard.fetch_max(h, Ordering::AcqRel).max(h);
        }
        self.heard.load(Ordering::Acquire)
    }
}

/// The feeder's side of the ring.
struct Pump {
    staging: Staging,
    ring: rtrb::Producer<f32>,
    scratch: Vec<f32>,
}

impl Pump {
    /// Tops the ring up from the staging: one and a half of the device's requests, at least 10 ms; silence for what is
    /// not queued in time (nothing plays, or the feeder is late).
    fn fill(&mut self, shared: &Shared) {
        let rate = u64::from(shared.rate);
        let capacity = self.ring.buffer().capacity() / 2;
        let held = capacity.saturating_sub(self.ring.slots() / 2);
        let request = usize::try_from(shared.request.load(Ordering::Acquire)).unwrap_or(0);
        let target = fill_target(rate, request, capacity, FILL_MS);
        if held >= target {
            return;
        }
        self.scratch.clear();
        let want = target - held;
        let got = self.staging.produce(&mut self.scratch, want);
        if got < want {
            self.staging.pad(&mut self.scratch, want - got);
        }
        let _ = self.ring.push_partial_slice(&self.scratch);
    }
}

/// The frames the pump keeps queued: one and a half of the device's requests, at least `floor_ms` of the device's rate,
/// at most half the ring.
fn fill_target(rate: u64, request: usize, capacity: usize, floor_ms: u64) -> usize {
    let least = usize::try_from(rate * floor_ms / 1000).unwrap_or(0);
    least.max(request + request / 2).min(capacity / 2)
}

/// An open stream.
struct Live {
    shared: Arc<Shared>,
    pump: Arc<Mutex<Pump>>,
    /// Dropped to close the stream.
    close: Option<mpsc::Sender<()>>,
    threads: Vec<JoinHandle<()>>,
}

/// What the stream thread answers once the stream plays.
struct Opened {
    name: Option<String>,
    shared: Arc<Shared>,
    ring: rtrb::Producer<f32>,
}

/// The system's default output device.
#[derive(Default)]
pub struct DeviceOut {
    live: Option<Live>,
    name: Option<String>,
}

impl std::fmt::Debug for DeviceOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceOut").field("name", &self.name).field("open", &self.live.is_some()).finish()
    }
}

impl DeviceOut {
    fn pump(&self) -> Option<MutexGuard<'_, Pump>> {
        self.live.as_ref().map(|l| l.pump.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The frames the last callback asked for, and the latency the library last reported (diagnostics for the receipt).
    #[must_use]
    pub fn callback_figures(&self) -> (u64, u64) {
        self.live
            .as_ref()
            .map_or((0, 0), |l| (l.shared.request.load(Ordering::Acquire), l.shared.latency_ns.load(Ordering::Acquire)))
    }

    /// The device's rate while open.
    #[must_use]
    pub fn device_rate(&self) -> Option<u32> {
        self.live.as_ref().map(|l| l.shared.rate)
    }
}

impl Drop for DeviceOut {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The device's stream configuration: its default, or 32-bit float at its default rate when the default is another
/// sample format.
fn config_of(device: &cpal::Device) -> Result<cpal::StreamConfig, Unavailable> {
    let fail = |e: cpal::Error| Unavailable(format!("the output device cannot play: {e}"));
    let default = device.default_output_config().map_err(fail)?;
    if default.sample_format() == cpal::SampleFormat::F32 {
        return Ok(default.config());
    }
    let rate = default.sample_rate();
    device
        .supported_output_configs()
        .map_err(fail)?
        .filter(|c| c.sample_format() == cpal::SampleFormat::F32)
        .find_map(|c| c.try_with_sample_rate(rate))
        .map(|c| c.config())
        .ok_or_else(|| Unavailable("the output device does not take 32-bit float samples".to_owned()))
}

/// Opens the default output device and plays its stream until `close` is dropped (on its own thread: the stream need
/// not be sendable).
fn run_stream(answer: &mpsc::Sender<Result<Opened, Unavailable>>, close: &mpsc::Receiver<()>) {
    let host = cpal::default_host();
    let Some(device) = host.default_output_device() else {
        let _ = answer.send(Err(Unavailable("no audio output device".to_owned())));
        return;
    };
    let config = match config_of(&device) {
        Ok(c) => c,
        Err(e) => {
            let _ = answer.send(Err(e));
            return;
        }
    };
    let name = device.description().ok().map(|d| d.name().to_owned());
    let rate = config.sample_rate;
    let channels = usize::from(config.channels.max(1));
    let shared = Arc::new(Shared::new(rate));
    let capacity = usize::try_from(u64::from(rate) * RING_MS / 1000).unwrap_or(4_800) * 2;
    let (ring, mut from) = rtrb::RingBuffer::<f32>::new(capacity);
    let cb = Arc::clone(&shared);
    let mut handed = 0u64;
    let mut first_call = true;
    let data = move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
        let frames = out.len() / channels;
        let ts = info.timestamp();
        let latency = ts.playback.saturating_duration_since(ts.callback);
        cb.latency_ns.store(u64::try_from(latency.as_nanos()).unwrap_or(0), Ordering::Release);
        let first = cb.now_ns().saturating_add(u64::try_from(latency.as_nanos()).unwrap_or(0)).max(1);
        let take = (from.slots() / 2).min(frames);
        let mut frame = out.chunks_exact_mut(channels);
        if let Ok(chunk) = from.read_chunk(take * 2) {
            let (a, b) = chunk.as_slices();
            let mut samples = a.iter().chain(b.iter()).copied();
            for slot in frame.by_ref().take(take) {
                let l = samples.next().unwrap_or(0.0);
                let r = samples.next().unwrap_or(0.0);
                match slot {
                    [m] => *m = 0.5 * (l + r),
                    [sl, sr, rest @ ..] => {
                        *sl = l;
                        *sr = r;
                        rest.fill(0.0);
                    }
                    [] => {}
                }
            }
            chunk.commit_all();
        }
        for slot in frame {
            slot.fill(0.0);
        }
        // The first callback may ask for the device's whole buffer before the ring has seen its size.
        if take < frames && !first_call {
            cb.underruns.fetch_add(1, Ordering::AcqRel);
        }
        first_call = false;
        cb.request.store(frames as u64, Ordering::Release);
        cb.record(handed, take as u64, first);
        handed += take as u64;
    };
    let errors = Arc::clone(&shared);
    let error = move |e: cpal::Error| match e.kind() {
        cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::HostUnavailable | cpal::ErrorKind::StreamInvalidated => {
            errors.lost.store(true, Ordering::Release);
        }
        cpal::ErrorKind::Xrun => {
            errors.underruns.fetch_add(1, Ordering::AcqRel);
        }
        _ => {}
    };
    let stream = match device.build_output_stream::<f32, _, _>(config, data, error, None) {
        Ok(s) => s,
        Err(e) => {
            let _ = answer.send(Err(Unavailable(format!("the output device cannot play: {e}"))));
            return;
        }
    };
    if let Err(e) = stream.play() {
        let _ = answer.send(Err(Unavailable(format!("the output device cannot play: {e}"))));
        return;
    }
    if answer.send(Ok(Opened { name, shared, ring })).is_err() {
        return;
    }
    // Plays until the sender is dropped.
    let _ = close.recv();
    drop(stream);
}

impl AudioOut for DeviceOut {
    fn name(&self) -> Option<String> {
        self.name.clone()
    }

    fn start(&mut self, _rate: u32) -> Result<(), Unavailable> {
        self.stop();
        let (answer, opened) = mpsc::channel();
        let (close, closed) = mpsc::channel();
        let stream = std::thread::Builder::new()
            .name("tt-audio-device".to_owned())
            .spawn(move || run_stream(&answer, &closed))
            .map_err(|e| Unavailable(format!("the output device's thread cannot start: {e}")))?;
        let o = match opened.recv_timeout(OPEN_TIMEOUT) {
            Ok(Ok(o)) => o,
            Ok(Err(e)) => {
                let _ = stream.join();
                return Err(e);
            }
            // The stream thread ends once it sees the channel closed.
            Err(_) => return Err(Unavailable("the output device did not open in time".to_owned())),
        };
        let staging = Staging::new(o.shared.rate);
        let pump = Arc::new(Mutex::new(Pump { staging, ring: o.ring, scratch: Vec::new() }));
        let (p, sh) = (Arc::clone(&pump), Arc::clone(&o.shared));
        let pumping = std::thread::Builder::new().name("tt-audio-pump".to_owned()).spawn(move || {
            while !sh.stop.load(Ordering::Acquire) {
                p.lock().unwrap_or_else(PoisonError::into_inner).fill(&sh);
                std::thread::sleep(PUMP_PERIOD);
            }
        });
        let mut threads = vec![stream];
        match pumping {
            Ok(t) => threads.push(t),
            Err(e) => {
                drop(close);
                for t in threads {
                    let _ = t.join();
                }
                return Err(Unavailable(format!("the output device's thread cannot start: {e}")));
            }
        }
        self.name = o.name;
        self.live = Some(Live { shared: o.shared, pump, close: Some(close), threads });
        Ok(())
    }

    fn position(&self) -> u64 {
        let Some(l) = self.live.as_ref() else { return 0 };
        let d = l.shared.heard();
        self.pump().map_or(0, |p| p.staging.stream_frame(d))
    }

    fn lead(&self) -> u64 {
        let pos = self.position();
        self.pump().map_or(0, |p| p.staging.next_stream_frame().saturating_sub(pos))
    }

    fn push(&mut self, at: u64, block: &[f32]) {
        if let Some(mut p) = self.pump() {
            p.staging.push(at, block);
        }
    }

    fn flush_after(&mut self, at: u64) {
        if let Some(mut p) = self.pump() {
            p.staging.flush_after(at);
        }
    }

    fn lost(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.shared.lost.load(Ordering::Acquire))
    }

    /// Callbacks that found the ring short since the stream opened, and underruns the library reported.
    fn underruns(&self) -> u64 {
        self.live.as_ref().map_or(0, |l| l.shared.underruns.load(Ordering::Acquire))
    }

    fn stop(&mut self) {
        let Some(mut l) = self.live.take() else { return };
        l.shared.stop.store(true, Ordering::Release);
        drop(l.close.take());
        for t in l.threads.drain(..) {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_is_one_and_a_half_requests_with_a_ten_ms_floor() {
        let capacity = 4_800;
        // 48 kHz: the floor is 480 frames; a 128-frame request keeps the floor, a 480-frame one 720, a 960-frame one 1,440.
        assert_eq!(fill_target(48_000, 128, capacity, FILL_MS), 480);
        assert_eq!(fill_target(48_000, 480, capacity, FILL_MS), 720);
        assert_eq!(fill_target(48_000, 960, capacity, FILL_MS), 1_440);
        // Never more than half the ring.
        assert_eq!(fill_target(48_000, 4_000, capacity, FILL_MS), 2_400);
        // Without the floor: one and a half requests.
        assert_eq!(fill_target(48_000, 128, capacity, 0), 192);
    }

    /// The pump's real loop (`fill`, then `PUMP_PERIOD` asleep) against a device that takes `request` frames every
    /// period, timed by spinning on the monotonic clock: the callbacks that found the ring short.
    fn underruns(request: usize, floor_ms: u64, seconds: f64) -> (u64, u64) {
        let rate = 48_000_u32;
        let shared = Arc::new(Shared::new(rate));
        let capacity = usize::try_from(u64::from(rate) * RING_MS / 1000).unwrap_or(4_800) * 2;
        let (ring, mut from) = rtrb::RingBuffer::<f32>::new(capacity);
        let mut pump = Pump { staging: Staging::new(rate), ring, scratch: Vec::new() };
        shared.request.store(request as u64, Ordering::Release);
        let sh = Arc::clone(&shared);
        let pumping = std::thread::spawn(move || {
            while !sh.stop.load(Ordering::Acquire) {
                let rate = u64::from(sh.rate);
                let capacity = pump.ring.buffer().capacity() / 2;
                let held = capacity.saturating_sub(pump.ring.slots() / 2);
                let r = usize::try_from(sh.request.load(Ordering::Acquire)).unwrap_or(0);
                let target = fill_target(rate, r, capacity, floor_ms);
                if held < target {
                    pump.scratch.clear();
                    let want = target - held;
                    let got = pump.staging.produce(&mut pump.scratch, want);
                    if got < want {
                        pump.staging.pad(&mut pump.scratch, want - got);
                    }
                    let _ = pump.ring.push_partial_slice(&pump.scratch);
                }
                std::thread::sleep(PUMP_PERIOD);
            }
        });
        let period = Duration::from_secs_f64(request as f64 / f64::from(rate));
        let start = Instant::now();
        let mut next = start + period * 4;
        let (mut calls, mut short) = (0_u64, 0_u64);
        while start.elapsed().as_secs_f64() < seconds {
            while Instant::now() < next {
                std::hint::spin_loop();
            }
            next += period;
            let take = (from.slots() / 2).min(request);
            if let Ok(chunk) = from.read_chunk(take * 2) {
                chunk.commit_all();
            }
            calls += 1;
            if take < request {
                short += 1;
            }
        }
        shared.stop.store(true, Ordering::Release);
        assert!(pumping.join().is_ok(), "the pump thread ended cleanly");
        (short, calls)
    }

    /// C81B-R1S-04 (H-23): the measured reason for the 10 ms floor. A workstation measurement (timing; `--ignored`):
    /// at 128-frame requests at 48 kHz (2.7 ms), one and a half requests (4 ms) run dry when a pump turn is late, and
    /// the floor does not.
    #[test]
    #[ignore = "workstation timing measurement (C81B-R1S-04)"]
    fn small_requests_need_the_floor() {
        for request in [128_usize, 256, 480] {
            let (bare, calls) = underruns(request, 0, 20.0);
            let (floored, calls_f) = underruns(request, FILL_MS, 20.0);
            println!(
                "request {request} frames: 1.5 x the request: {bare} of {calls} callbacks short; with the 10 ms floor: \
                 {floored} of {calls_f}"
            );
            // At 128 frames (the requests the floor is for) one and a half requests run dry often (a quarter of the
            // callbacks on the reference machine) and the floor rarely; at larger requests both are rare (a pump turn
            // past 10 ms, max 14.8 ms there), and the figures are reported.
            if request == 128 {
                assert!(bare >= calls / 20, "{request}: 1.5 x the request alone ran dry in {bare} of {calls}");
                assert!(floored * 10 <= bare, "{request}: the floor keeps the ring fed: {floored} against {bare}");
            }
        }
    }
}

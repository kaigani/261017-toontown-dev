//! The executor's side of the audio output (design note 1 §6-§8): the output the host gives (`NullOut` without one),
//! the feeder that renders ahead of the device's position, the run's audio master clock, frame scrubbing and the
//! one-shot playbacks of `sound.play`.
//!
//! The session says what should sound (a playback run, a one-shot, nothing); [`settle`] brings the engine to it after
//! every call, tick and window report, so a call that fails (its session state rolled back) never leaves a sound
//! started or stopped. The engine maps frames of the output stream to samples of a mix at 48 kHz:
//! stream frame `origin + e` plays mix sample `base + e`, wrapped into `[lo, hi)` when the program loops.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use serde_json::Value;
use tt_audio::envelope::EnvPoint;
use tt_audio::mixer::{MIX_RATE, Mix, Voice, render};
use tt_audio::output::AudioOut;
use tt_audio::scrub::{FADE, fade_table, frame_slice, frame_span, window_slice};
use tt_model::document::EntryKey;
use tt_model::entities::element::ElementType;
use tt_model::id::Id;

use crate::commands::playback::{Heard, Rate, effective_fps};
use crate::commands::sound_model::{asset_of, span_of};
use crate::session::Session;

/// At most this much is queued ahead of the device (150 ms).
pub(crate) const AHEAD: u64 = (MIX_RATE as u64) * 3 / 20;
/// A commit during playback is heard from this far past the device's position (40 ms).
pub(crate) const COMMIT_LEAD: u64 = (MIX_RATE as u64) / 25;
/// Frames rendered per pushed block (10 ms).
const BLOCK: u64 = (MIX_RATE as u64) / 100;
/// The feeder's wake period while a program sounds.
const FEED_PERIOD: Duration = Duration::from_millis(5);
/// The feeder's wake period while idle.
const IDLE_PERIOD: Duration = Duration::from_millis(100);

/// What a program plays for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    /// Playback run `generation` (09 §2.3) with sound.
    Run(u64),
    /// One-shot playback `n` (`sound.play`).
    OneShot(u64),
}

/// What the session wants heard, with what the mix was built from.
#[derive(Debug, Clone)]
pub(crate) struct Wanted {
    /// For what.
    pub key: Key,
    /// The mix.
    pub mix: Arc<Mix>,
    /// The first mix sample of the program (inclusive).
    pub lo: u64,
    /// The last mix sample (exclusive).
    pub hi: u64,
    /// The mix sample the program begins at.
    pub base: u64,
    /// Wraps from `hi` to `lo`.
    pub looping: bool,
}

/// A program the engine plays.
#[derive(Debug, Clone)]
struct Program {
    key: Key,
    mix: Arc<Mix>,
    /// Stream frame where `base` plays.
    origin: u64,
    base: u64,
    lo: u64,
    hi: u64,
    looping: bool,
    /// Stream frame of the program's time 0 (the run's clock; a re-position moves `origin`, never this).
    zero: u64,
    /// A fade-in begins at this stream frame (after a re-position).
    fade_in: Option<u64>,
    /// The program has rendered its last sample (no loop).
    ended: bool,
    /// What the mix was built from (`settle` rebuilds it when this changes).
    built: u64,
}

impl Program {
    /// The mix sample heard at stream frame `d`; `None` before the origin or past the end.
    fn mix_at(&self, d: u64) -> Option<u64> {
        let e = d.checked_sub(self.origin)?;
        let p = self.base.saturating_add(e);
        if p < self.hi {
            return Some(p);
        }
        let n = self.hi.saturating_sub(self.lo);
        if !self.looping || n == 0 {
            return None;
        }
        Some(self.lo + (p - self.lo) % n)
    }
}

/// The engine's state, under one lock.
struct State {
    out: Box<dyn AudioOut>,
    /// The stream is open.
    open: bool,
    /// The output refused to open: not tried again until a command asks (`playback.start`, `sound.play`) or the
    /// output is replaced, so a missing device costs nothing per tick.
    refused: bool,
    program: Option<Program>,
    /// Stream frames queued so far (exclusive end).
    queued: u64,
    /// The last scrub slice, `[from, to)` in stream frames.
    slice: Option<(u64, u64)>,
}

/// The output and its feeder; shared by the document thread and the feeder thread.
pub(crate) struct Engine {
    state: Mutex<State>,
    wake: Condvar,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Engine")
    }
}

impl Engine {
    /// An engine on `out`, with its feeder thread (which ends once the engine is dropped).
    pub(crate) fn start(out: Box<dyn AudioOut>) -> Arc<Self> {
        let engine = Arc::new(Self {
            state: Mutex::new(State { out, open: false, refused: false, program: None, queued: 0, slice: None }),
            wake: Condvar::new(),
        });
        let weak = Arc::downgrade(&engine);
        // A feeder that cannot start leaves the engine fed by the document thread alone (each settle feeds).
        let _ = std::thread::Builder::new().name("tt-sound-feed".to_owned()).spawn(move || feeder(&weak));
        engine
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the output (the host's device, or a test's capture); what played stops.
    pub(crate) fn set_out(&self, out: Box<dyn AudioOut>) {
        let mut st = self.lock();
        if st.open {
            st.out.stop();
        }
        *st = State { out, open: false, refused: false, program: None, queued: 0, slice: None };
    }

    /// The output's name.
    pub(crate) fn name(&self) -> Option<String> {
        self.lock().out.name()
    }

    /// Opens the stream when it is not open (once after a refusal unless `retry`); whether it is.
    pub(crate) fn ensure_open(&self, retry: bool) -> bool {
        let mut st = self.lock();
        if !st.open && (retry || !st.refused) {
            st.open = st.out.start(MIX_RATE).is_ok();
            st.refused = !st.open;
            st.queued = st.out.position();
        }
        st.open
    }

    /// Whether the program of `key` has sounded to its end: rendered to its last sample, and the device has played
    /// everything queued (so ending it now cuts nothing).
    fn done(&self, key: Key) -> bool {
        let st = self.lock();
        st.program.as_ref().is_some_and(|p| p.key == key && p.ended && st.out.position() >= st.queued)
    }

    /// What plays now: its key, whether it ended, and what it was built from.
    fn playing(&self) -> Option<(Key, bool, u64)> {
        self.lock().program.as_ref().map(|p| (p.key, p.ended, p.built))
    }

    /// The stream was lost (the device unplugged, or its stream failed): it is closed and what played is forgotten, so
    /// the run goes on on its thread's clock and nothing more is rendered; the output is not tried again until a command
    /// asks. Whether that happened now.
    pub(crate) fn take_lost(&self) -> bool {
        let mut st = self.lock();
        if !st.open || !st.out.lost() {
            return false;
        }
        st.out.stop();
        st.open = false;
        st.refused = true;
        st.program = None;
        st.slice = None;
        true
    }

    /// Starts a program where the device can still be changed (its position plus its lead; what was queued after that
    /// is dropped). The run's clock reads zero until the program is heard, so the picture waits for the sound.
    fn begin(&self, w: &Wanted, built: u64) {
        let mut st = self.lock();
        if !st.open {
            return;
        }
        let pos = st.out.position() + st.out.lead();
        st.out.flush_after(pos);
        st.queued = pos;
        st.slice = None;
        let base = w.base.clamp(w.lo, w.hi.max(w.lo));
        st.program = Some(Program {
            key: w.key,
            mix: w.mix.clone(),
            origin: pos,
            base,
            lo: w.lo,
            hi: w.hi,
            looping: w.looping,
            zero: pos,
            fade_in: None,
            ended: false,
            built,
        });
        feed(&mut st);
        drop(st);
        self.wake.notify_all();
    }

    /// Stops what plays (what was queued is dropped).
    fn end(&self) {
        let mut st = self.lock();
        if st.program.take().is_some() && st.open {
            let pos = st.out.position();
            st.out.flush_after(pos);
            st.queued = pos;
        }
    }

    /// A commit during playback (design note 1 §6): the new mix is heard from `position + 40 ms`, without a gap.
    fn replace_mix(&self, mix: Arc<Mix>, built: u64) {
        let mut st = self.lock();
        let pos = st.out.position();
        let cut = pos + COMMIT_LEAD.max(st.out.lead());
        let Some(p) = st.program.as_mut() else { return };
        p.mix = mix;
        p.built = built;
        p.ended = false;
        if st.queued > cut {
            st.out.flush_after(cut);
            st.queued = cut;
        }
        feed(&mut st);
    }

    /// Re-positions the audio to mix sample `at`, the time of the frame shown now (frame-based playback behind the
    /// picture, line 327): the old sound fades out over 5 ms from `position + 40 ms`, the new one fades in after it from
    /// where the picture will be then.
    fn reposition(&self, at: u64) {
        let mut st = self.lock();
        let pos = st.out.position();
        let cut = pos + COMMIT_LEAD.max(st.out.lead());
        let Some(p) = st.program.clone() else { return };
        if st.queued > cut {
            st.out.flush_after(cut);
        }
        // The old mapping's last 5 ms, faded out.
        let fade = FADE as u64;
        let mut tail = vec![0.0f32; 2 * FADE];
        render_mapped(&p, cut, &mut tail);
        let table = fade_table();
        for (i, fr) in tail.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let w = table.get(FADE - 1 - i).copied().unwrap_or(0.0);
            fr[0] *= w;
            fr[1] *= w;
        }
        st.out.push(cut, &tail);
        if let Some(q) = st.program.as_mut() {
            q.origin = cut + fade;
            // Where the picture will be when the new sound begins.
            q.base = (at + (cut + fade - pos)).clamp(q.lo, q.hi.max(q.lo));
            q.fade_in = Some(cut + fade);
            q.ended = false;
        }
        st.queued = cut + fade;
        feed(&mut st);
    }

    /// What the output reports now, read without the document thread (the sync receipt, SI-281).
    pub(crate) fn heard_now(&self) -> crate::SoundHeard {
        let st = self.lock();
        let position = st.out.position();
        let program = st.program.as_ref();
        crate::SoundHeard {
            open: st.open,
            position,
            lead: st.out.lead(),
            mix_sample: program.and_then(|p| p.mix_at(position)),
            run: program.is_some_and(|p| matches!(p.key, Key::Run(_))),
            underruns: st.out.underruns(),
            program_start: program.map(|p| p.zero),
            slice_start: st.slice.map(|(a, _)| a),
        }
    }

    /// The mix sample heard now of program `key` (`None` while another plays, before its first sample or past its end).
    fn heard_of(&self, key: Key) -> Option<u64> {
        let st = self.lock();
        let pos = st.out.position();
        st.program.as_ref().filter(|p| p.key == key).and_then(|p| p.mix_at(pos))
    }

    /// The mix sample heard now, when a program plays.
    fn heard(&self) -> Option<u64> {
        let st = self.lock();
        let pos = st.out.position();
        st.program.as_ref().and_then(|p| p.mix_at(pos))
    }

    /// Where the program `key` is, as a frame at `fps` (SI-281): before its start, the frame sounding, or past its end.
    /// Between a re-position's cut and its new sound the frame is the new mapping's, counted back (where the picture is).
    fn heard_frame(&self, key: Key, fps: f64) -> Option<Heard> {
        let st = self.lock();
        let p = st.program.as_ref().filter(|p| p.key == key)?;
        let pos = st.out.position();
        if pos < p.zero {
            return Some(Heard::Before);
        }
        let mix = if pos < p.origin { Some(p.base.saturating_sub(p.origin - pos)) } else { p.mix_at(pos) };
        Some(mix.map_or(Heard::After, |m| Heard::At(frame_of(m, fps))))
    }

    /// The run's time in milliseconds from the device's position, while `key` plays (the audio master clock).
    fn clock_ms(&self, key: Key) -> Option<f64> {
        let st = self.lock();
        let p = st.program.as_ref().filter(|p| p.key == key)?;
        let pos = st.out.position();
        Some(pos.saturating_sub(p.zero) as f64 * 1000.0 / f64::from(MIX_RATE))
    }

    /// One scrub slice (design note 1 §8): a slice not yet started is replaced; one sounding plays out first.
    fn slice(&self, from_slice: (u64, Vec<f32>)) {
        let mut st = self.lock();
        if !st.open || st.program.is_some() {
            return;
        }
        let pos = st.out.position();
        let at = match st.slice {
            Some((a, _)) if pos < a => a,
            Some((a, b)) if pos >= a && pos < b => b,
            _ => pos + st.out.lead(),
        };
        st.out.flush_after(at);
        let block = from_slice.1;
        let n = (block.len() / 2) as u64;
        st.out.push(at, &block);
        st.slice = Some((at, at + n));
        st.queued = at + n;
    }

    /// Feeds now (the feeder does this every 5 ms; tests call it to see the blocks without waiting).
    #[cfg(feature = "test-hooks")]
    pub(crate) fn feed_now(&self) {
        feed(&mut self.lock());
    }
}

/// Renders stream frames `[at, at + out.len()/2)` of a program's mapping (silence where it has none).
fn render_mapped(p: &Program, at: u64, out: &mut [f32]) {
    let n = (out.len() / 2) as u64;
    let mut done = 0u64;
    while done < n {
        let d = at + done;
        let Some(m) = p.mix_at(d) else {
            break;
        };
        let run = (n - done).min(p.hi.saturating_sub(m)).max(1);
        let a = usize::try_from(2 * done).unwrap_or(0);
        let b = usize::try_from(2 * (done + run)).unwrap_or(0);
        if let Some(chunk) = out.get_mut(a..b) {
            render(&p.mix, m, chunk);
        }
        done += run;
    }
}

/// Renders ahead of the device: at most [`AHEAD`] queued; never past a program's end; whether a program sounds.
fn feed(st: &mut State) -> bool {
    if !st.open {
        return false;
    }
    let pos = st.out.position();
    let Some(p) = st.program.as_mut() else { return false };
    if p.ended {
        return false;
    }
    // An underrun: what was due is gone; render from the position.
    if st.queued < pos {
        st.queued = pos.max(p.origin.min(pos));
    }
    let target = pos + AHEAD;
    while st.queued < target {
        let d = st.queued.max(p.origin);
        if d > st.queued {
            st.queued = d;
            continue;
        }
        let Some(m) = p.mix_at(d) else {
            p.ended = true;
            break;
        };
        let run = (target - d).min(BLOCK).min(p.hi.saturating_sub(m)).max(1);
        let mut block = vec![0.0f32; 2 * usize::try_from(run).unwrap_or(0)];
        render(&p.mix, m, &mut block);
        if let Some(f) = p.fade_in {
            let table = fade_table();
            for (i, fr) in block.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let k = (d + i as u64).saturating_sub(f);
                if let Some(w) = usize::try_from(k).ok().and_then(|k| table.get(k)) {
                    fr[0] *= *w;
                    fr[1] *= *w;
                }
            }
            if d + run >= f + FADE as u64 {
                p.fade_in = None;
            }
        }
        st.out.push(d, &block);
        st.queued = d + run;
    }
    !p.ended
}

/// The feeder thread: feeds every 5 ms while a program sounds; ends when the engine is dropped.
fn feeder(weak: &Weak<Engine>) {
    loop {
        let Some(engine) = weak.upgrade() else { return };
        let mut st = engine.lock();
        let active = feed(&mut st);
        let wait = if active { FEED_PERIOD } else { IDLE_PERIOD };
        let _ = engine.wake.wait_timeout(st, wait).map(drop);
    }
}

// ----- mixes from the session ---------------------------------------------------------------------------------------

/// What a mix is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Subject {
    /// One placement of an element.
    Placement { element: Id, id: String },
    /// One element's placements.
    Element(Id),
    /// A scene's audible sound elements (D11).
    Scene(Id),
    /// An asset on its own, from its start.
    Asset(String),
}

/// The placements of an element as the session reads them (the editor's working copy while open on it).
fn placements(s: &Session, element: &Id) -> Vec<Value> {
    if let Some(ed) = s.audio.editor.as_ref().filter(|e| e.element == element.as_str()) {
        return ed.placements.clone();
    }
    let Some(p) = &s.project else { return Vec::new() };
    p.doc
        .entry_raw_json(&EntryKey::Element(element.clone()))
        .ok()
        .and_then(|j| j.get("placements").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

/// The decoded source of an asset, when it is ready.
fn source_of(s: &Session, asset: &str) -> Option<Arc<dyn tt_audio::source::Source>> {
    let p = s.project.as_ref()?;
    let a = p.doc.project().assets().iter().find(|x| x.id().as_str() == asset)?;
    // Silent while the document does not hold the bytes (C81A-R2-01): the decoded sound is found by content only.
    if !crate::commands::sound_asset::holds_bytes(s, a) {
        return None;
    }
    let l = s.audio.loaded.get(a.sha256())?;
    Some(l.source.clone())
}

/// A placement's voice; `None` when its sound is not decoded yet or missing (silent until it is).
fn voice(s: &Session, p: &Value) -> Option<Voice> {
    let source = source_of(s, &asset_of(p))?;
    let sp = span_of(p);
    let envelope = p
        .get("envelope")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|e| EnvPoint {
            time: e.get("time").and_then(Value::as_f64).unwrap_or(0.0),
            left: e.get("left").and_then(Value::as_f64).unwrap_or(1.0),
            right: e.get("right").and_then(Value::as_f64).unwrap_or(1.0),
        })
        .collect();
    Some(Voice {
        start_frame: sp.start,
        stop_frame: sp.stop,
        in_point: sp.in_point,
        out_point: sp.out_point,
        loops: sp.loops,
        volume: p.get("volume").and_then(Value::as_f64).unwrap_or(0.0),
        envelope,
        source,
    })
}

/// The sound elements of a scene that are heard (D11), in column order.
pub(crate) fn audible(s: &Session, scene: &Id) -> Vec<Id> {
    let Some(p) = &s.project else { return Vec::new() };
    let doc = &p.doc;
    doc.scene(scene)
        .map(|sc| {
            sc.column_order()
                .iter()
                .filter(|e| {
                    doc.element(e).is_some_and(|x| {
                        *x.element_type() == ElementType::Sound
                            && *x.visible_in_scene()
                            && *x.visible_in_xsheet() != Some(false)
                    })
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The scene frame rate.
fn scene_fps(s: &Session) -> f64 {
    s.project.as_ref().map_or(24.0, |p| *p.doc.project().frame_rate())
}

/// The mix of a subject from what is decoded now.
pub(crate) fn mix_of(s: &Session, subject: &Subject) -> Mix {
    let fps = scene_fps(s);
    let list: Vec<Value> = match subject {
        Subject::Placement { element, id } => placements(s, element)
            .into_iter()
            .filter(|p| p.get("id").and_then(Value::as_str) == Some(id.as_str()))
            .collect(),
        Subject::Element(e) => placements(s, e),
        Subject::Scene(sc) => audible(s, sc).iter().flat_map(|e| placements(s, e)).collect(),
        Subject::Asset(a) => {
            let voices = source_of(s, a)
                .map(|source| {
                    let duration = source.frames() as f64 / f64::from(source.rate().max(1));
                    let frames = asset_frames(duration, fps);
                    vec![Voice {
                        start_frame: 1,
                        stop_frame: frames,
                        in_point: 0.0,
                        out_point: duration,
                        loops: 1,
                        volume: 0.0,
                        envelope: Vec::new(),
                        source,
                    }]
                })
                .unwrap_or_default();
            return Mix { fps, voices };
        }
    };
    Mix { fps, voices: list.iter().filter_map(|p| voice(s, p)).collect() }
}

/// The scene frames an asset of `duration` seconds covers from frame 1.
pub(crate) fn asset_frames(duration: f64, fps: f64) -> u32 {
    let f = (duration * fps).ceil();
    if f.is_finite() && f >= 1.0 { u32::try_from(f as u64).unwrap_or(u32::MAX) } else { 1 }
}

/// What the mixes of the session's programs depend on: the open project, its revision, the editor's working copy and
/// the decoded sounds.
fn built_key(s: &Session) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Some(p) = &s.project {
        p.generation.hash(&mut h);
        p.doc.document_rev().hash(&mut h);
    }
    if let Some(ed) = &s.audio.editor {
        ed.serial.hash(&mut h);
        serde_json::to_string(&ed.placements).unwrap_or_default().hash(&mut h);
    }
    s.audio.loaded.len().hash(&mut h);
    h.finish()
}

// ----- the session's side ---------------------------------------------------------------------------------------------

/// A one-shot playback the session wants (`sound.play`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OneShot {
    /// Its number (`playbackId` `sound-playback-<n>`).
    pub serial: u64,
    /// What it plays.
    pub subject: Subject,
    /// First scene frame.
    pub from: u32,
    /// Last scene frame (inclusive).
    pub to: u32,
    /// Loops.
    pub looping: bool,
}

/// Whether the current run plays with sound: playback on, sound playback on and the effective rate the scene rate
/// (D4; design note 1 §6's mute cases). The device is checked by the caller.
pub(crate) fn run_has_sound(s: &Session) -> bool {
    let pb = &s.timeline.playback;
    if !pb.playing || !s.audio.playback {
        return false;
    }
    let fps = scene_fps(s);
    match pb.rate {
        Rate::Project => true,
        Rate::Fps(f) => (effective_fps(Rate::Fps(f), fps) - fps).abs() < 1e-9,
    }
}

/// The mix samples of scene frames `[from, to]`.
fn frames_to_samples(from: u32, to: u32, fps: f64) -> (u64, u64) {
    let (lo, _) = frame_span(from.max(1), fps);
    let (a, n) = frame_span(to.max(from).max(1), fps);
    (lo, a + n as u64)
}

/// What the session wants heard now.
fn wanted(s: &Session) -> Option<Wanted> {
    let fps = scene_fps(s);
    if run_has_sound(s) {
        let scene = s.app.scene.clone()?;
        let p = s.project.as_ref()?;
        let len = crate::commands::timeline::length_of(&p.doc, &scene);
        let (_, lo_f, hi_f) = crate::commands::timeline::effective_range(&s.timeline.ranges, &scene, len);
        let (lo, hi) = frames_to_samples(lo_f, hi_f, fps);
        let start = s.timeline.playback.run.start_frame;
        let (base, _) = frame_span(start.max(1), fps);
        return Some(Wanted {
            key: Key::Run(s.timeline.playback.generation),
            mix: Arc::new(mix_of(s, &Subject::Scene(scene))),
            lo,
            hi,
            base,
            looping: s.timeline.playback.loop_on,
        });
    }
    let o = s.audio.oneshot.as_ref()?;
    let (lo, hi) = frames_to_samples(o.from, o.to, fps);
    Some(Wanted {
        key: Key::OneShot(o.serial),
        mix: Arc::new(mix_of(s, &o.subject)),
        lo,
        hi,
        base: lo,
        looping: o.looping,
    })
}

/// The key the session wants heard, without building a mix.
fn wanted_key(s: &Session) -> Option<Key> {
    if run_has_sound(s) {
        return Some(Key::Run(s.timeline.playback.generation));
    }
    s.audio.oneshot.as_ref().map(|o| Key::OneShot(o.serial))
}

/// Brings the engine to what the session wants (after every call, tick and window report): starts, stops or rebuilds
/// the program; re-positions frame-based playback behind the picture; plays a scrub slice for `scrub` (a current-frame
/// change not made by playback).
pub(crate) fn settle(s: &mut Session, scrub: Option<u32>) {
    let Some(engine) = s.audio.engine.clone() else { return };
    // A device lost while it played (design note 1 §6): the run goes on on its thread's clock, told once per session.
    if engine.take_lost() {
        s.audio.device = None;
        tell_unavailable(s);
    }
    let mut want = wanted_key(s);
    // A one-shot is over once it has sounded to its end, or at once when there is no device to sound it on: the
    // session forgets it, so scrubbing and later calls see nothing playing (C81A-R1S-05). A looping one never ends.
    if let Some(k @ Key::OneShot(_)) = want
        && (engine.done(k) || (engine.playing().is_none_or(|(key, _, _)| key != k) && !engine.ensure_open(false)))
    {
        s.audio.oneshot = None;
        want = None;
    }
    let now = engine.playing();
    match (want, now) {
        (None, None) => {}
        (None, Some(_)) => engine.end(),
        (Some(k), now) => {
            let built = built_key(s);
            match now {
                Some((key, _, b)) if key == k => {
                    if b != built
                        && let Some(w) = wanted(s)
                    {
                        engine.replace_mix(w.mix, built);
                    }
                }
                _ => {
                    if engine.ensure_open(false) {
                        if let Some(w) = wanted(s) {
                            engine.begin(&w, built);
                        }
                    } else {
                        engine.end();
                    }
                }
            }
        }
    }
    // Frame-based playback (Force Frame Rate off): the picture follows the sound (`playback::advance`) but may lag
    // behind a slow window; at a presented frame (the frame shown, when the window reports none) the audio is put back
    // to that frame's time when it is more than a frame outside the frame's span (line 327). Inside the next frame is
    // not drift: the picture moves there at the next tick, up to 5 ms later.
    let pb = &s.timeline.playback;
    if let (Some(Key::Run(g)), false) = (want, pb.force_rate)
        && g == pb.generation
        && pb.presented.is_none_or(|f| f == s.app.frame)
        && let Some(heard) = engine.heard()
    {
        let fps = scene_fps(s);
        let (at, n) = frame_span(s.app.frame, fps);
        if drifted(heard, at, n as u64) {
            engine.reposition(at);
        }
    }
    if let Some(frame) = scrub
        && want.is_none()
        && s.audio.playback
        && s.audio.scrubbing
        && let Some(scene) = s.app.scene.clone()
        && engine.ensure_open(false)
    {
        let mix = mix_of(s, &Subject::Scene(scene));
        engine.slice(frame_slice(&mix, frame));
    }
    // The editor's continuous scrubbing (07 §8.3): heard only with sound playback on and nothing else playing.
    if let Some((subject, at)) = s.audio.editor_scrub.take()
        && want.is_none()
        && s.audio.playback
        && engine.ensure_open(false)
    {
        let mix = mix_of(s, &subject);
        engine.slice(window_slice(&mix, at));
    }
    // The editor's indicator and pointer follow its one-shot (07 §9.2: "the indicator follows"; §9.3).
    if let Some(o) = s.audio.oneshot.as_ref().map(|o| o.serial)
        && let Some(ed) = s.audio.editor.as_ref()
        && !editor_playing(s).is_null()
        && let Some((frame, time)) = editor_heard(s, ed, o)
        && let Some(ed) = s.audio.editor.as_mut()
    {
        ed.current_frame = frame;
        if time.is_some() {
            ed.pointer = time;
        }
    }
}

/// Whether mix sample `heard` is more than a frame (`n` samples) outside the span of the frame shown, from `at`.
fn drifted(heard: u64, at: u64, n: u64) -> bool {
    let outside = if heard < at { at - heard } else { heard.saturating_sub(at + n) };
    outside > n
}

/// The open editor's one-shot, when its element or one of its placements plays (07 §9.2, §9.3): `{playbackId, kind,
/// frame, time}`, `kind` `element` or `placement`, `frame` the scene frame sounding and `time` the selected placement's
/// source time there (each `null` while nothing of it sounds: the device's lead, or past the end); `null` otherwise.
pub(crate) fn editor_playing(s: &Session) -> Value {
    let (Some(ed), Some(o)) = (s.audio.editor.as_ref(), s.audio.oneshot.as_ref()) else { return Value::Null };
    let kind = match &o.subject {
        Subject::Element(e) if e.as_str() == ed.element => "element",
        Subject::Placement { element, .. } if element.as_str() == ed.element => "placement",
        _ => return Value::Null,
    };
    let (frame, time) = editor_heard(s, ed, o.serial).map_or((None, None), |(f, t)| (Some(f), t));
    serde_json::json!({ "playbackId": format!("sound-playback-{}", o.serial), "kind": kind, "frame": frame,
                        "time": time })
}

/// The scene frame of the editor's one-shot heard now, and the selected placement's source time there.
fn editor_heard(s: &Session, ed: &crate::audio::Editor, serial: u64) -> Option<(u32, Option<f64>)> {
    let m = s.audio.engine.as_ref()?.heard_of(Key::OneShot(serial))?;
    let fps = scene_fps(s);
    let time = ed.selected_placement().and_then(|p| {
        let span = span_of(p);
        let (a, _) = frame_span(span.start, fps);
        let (b, n) = frame_span(span.stop, fps);
        (m >= a && m < b + n as u64)
            .then(|| span.in_point + span.loop_at((m - a) as f64 / f64::from(MIX_RATE)).1)
            .map(|t| t.min(span.out_point))
    });
    Some((frame_of(m, fps), time))
}

/// The element panel's scrub (07 §9.4): the element's mix around the middle of the editor's current frame.
pub(crate) fn frame_scrub(ed: &crate::audio::Editor, fps: f64) -> Option<(Subject, u64)> {
    let element = Id::parse(&ed.element).ok()?;
    let (a, n) = frame_span(ed.current_frame.max(1), fps);
    Some((Subject::Element(element), a + (n / 2) as u64))
}

/// The current-sound panel's scrub (07 §9.4): the selected placement around the pointer's source time (in its first
/// loop).
pub(crate) fn pointer_scrub(ed: &crate::audio::Editor, fps: f64) -> Option<(Subject, u64)> {
    let element = Id::parse(&ed.element).ok()?;
    let p = ed.selected_placement()?;
    let t = ed.pointer_shown()?;
    let span = span_of(p);
    let (a, _) = frame_span(span.start.max(1), fps);
    let d = ((t - span.in_point).max(0.0) * f64::from(MIX_RATE)).round();
    let d = if d.is_finite() && d >= 0.0 { d as u64 } else { 0 };
    let id = crate::commands::sound_model::id_of(p);
    Some((Subject::Placement { element, id }, a + d))
}

/// `sound.deviceUnavailable` on the message line, once per session (07 line 126), outside a command.
fn tell_unavailable(s: &mut Session) {
    if s.audio.device_told {
        return;
    }
    s.audio.device_told = true;
    s.emit(
        "ui.message.shown",
        serde_json::json!({
            "messageId": crate::commands::sound_play::DEVICE_UNAVAILABLE,
            "severity": "warning",
            "text": "The audio output device was lost: playback is silent. Import and editing work as usual.",
            "source": "user",
            "suppressed": false,
        }),
    );
}

/// The run's time from the device, when the run plays with sound (the audio master clock, design note 1 §6).
pub(crate) fn clock_ms(s: &Session, generation: u64) -> Option<f64> {
    s.audio.engine.as_ref()?.clock_ms(Key::Run(generation))
}

/// Where the run's sound is, as a scene frame, when the run plays with sound (frame-based playback follows it, SI-281).
pub(crate) fn run_heard(s: &Session, generation: u64) -> Option<Heard> {
    s.audio.engine.as_ref()?.heard_frame(Key::Run(generation), scene_fps(s))
}

/// The scene frame whose span (`frame_span`) holds mix sample `m`.
fn frame_of(m: u64, fps: f64) -> u32 {
    let guess = (m as f64 * fps / f64::from(MIX_RATE)).floor();
    let mut f = if guess.is_finite() && guess >= 0.0 { u32::try_from(guess as u64).unwrap_or(u32::MAX - 1) } else { 0 };
    f = f.saturating_add(1);
    if frame_span(f.saturating_add(1), fps).0 <= m {
        f = f.saturating_add(1);
    } else if f > 1 && frame_span(f, fps).0 > m {
        f -= 1;
    }
    f
}

/// Whether the output can play now (opens the stream when it can).
pub(crate) fn device_ready(s: &mut Session) -> bool {
    let Some(engine) = s.audio.engine.clone() else { return false };
    let ok = engine.ensure_open(true);
    s.audio.device = if ok { engine.name() } else { None };
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_is_more_than_a_frame_outside_the_frame_shown() {
        // Frame shown: samples 4000 to 5999.
        let (at, n) = (4_000, 2_000);
        // In the frame, or in the next one (the picture moves there at the next tick): not drift.
        assert!(!drifted(4_500, at, n));
        assert!(!drifted(6_100, at, n));
        assert!(!drifted(7_999, at, n));
        // Two frames on, or more than a frame before the frame: drift.
        assert!(drifted(8_001, at, n));
        assert!(drifted(at - n - 1, at, n));
        assert!(!drifted(at - n, at, n));
    }

    #[test]
    fn a_mix_sample_is_in_the_frame_whose_span_holds_it() {
        for fps in [23.976, 24.0, 25.0, 29.97, 30.0, 60.0] {
            for f in 1..500u32 {
                let (a, len) = frame_span(f, fps);
                assert_eq!(frame_of(a, fps), f, "{fps} fps frame {f} first sample");
                assert_eq!(frame_of(a + len as u64 - 1, fps), f, "{fps} fps frame {f} last sample");
            }
        }
    }
}

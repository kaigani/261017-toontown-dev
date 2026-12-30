//! Pictures made off the document thread (M7 ruling G-31, question Q15; design note 5 §7.7).
//!
//! A command that answers a picture (`render.frame.run`, the contact sheet, a drawing's render, the vectorizing
//! preview, a list with thumbnails) runs in three parts when it is called through the handle:
//!
//! 1. **Plan**, on the document thread: the handler runs up to [`crate::cx::Cx::picture`], which checks the parameters
//!    against the document and takes a snapshot (the document by reference count, the blob store, the planar cache's
//!    handle). The work that is left is kept here and the handler stops.
//! 2. **Work**, on a thread of the caller's while the caller waits: the render list, the pixels and the encoded file.
//!    The document thread serves every other caller meanwhile. The call's watchdog budget and its caller's
//!    cancellation stop the work at its next check, exactly as they stop a command that runs on the document thread:
//!    both go through a [`CancelState`] of the thread that works.
//! 3. **Answer**, on the document thread: the handler runs again as the call itself (its scopes, its `requestId`, its
//!    activity entry), [`crate::cx::Cx::picture`] hands it the finished picture, and it checks the paths and the inline
//!    limits and writes the file as it always did. The answer carries the revision the picture was made from. When
//!    another project was opened meanwhile the call goes back to its plan, within the same budget (ruling G-46 item 4):
//!    this part makes no picture.
//!
//! A step of a batch and a call made without a handle (unit tests) do all of it in place: a batch holds the document
//! thread whole. The particles a step of a batch simulates are bounded for that ([`crate::particles::in_batch`]).

use std::any::Any;
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use serde_json::Value;
use tt_registry::CommandError;
use tt_vector::work::CancelState;

/// Whether a call's parameters ask for a picture.
type Asks = fn(&Value) -> bool;

/// The commands whose pictures are made off the document thread.
const COMMANDS: [(&str, Asks); 20] = [
    ("render.frame.run", |_| true),
    ("inspect.contactSheet.render", |_| true),
    ("draw.drawing.render", |_| true),
    ("draw.vectorize.preview", |_| true),
    // Lists and objects with a picture of each drawing or swatch: the whole read runs on a copy of the session
    // (`Cx::read_off`). Without pictures they stay on the document thread, where they are short.
    ("element.drawing.list", |p| p.get("thumbnails").is_some_and(|v| !v.is_null())),
    ("xsheet.exposures.get", |p| includes(p, "thumbnails")),
    ("doc.object.get", |p| includes(p, "derived")),
    // A point under a clip draws the clip's mask at that point (06 §6.8).
    ("inspect.hitTest", |_| true),
    ("colour.palette.get", |p| p.get("thumbnails") == Some(&Value::Bool(true))),
    ("colour.swatch.get", |p| p.get("thumbnail") == Some(&Value::Bool(true))),
    // A particle block is stepped from the start of its simulation (06 §4; ruling G-31 item 7).
    ("fx.particles.get", |_| true),
    ("fx.params.get", |_| true),
    ("inspect.frame.describe", |_| true),
    ("fx.hitTest.run", |_| true),
    ("fx.renderList.get", |p| p.get("includeParticles") == Some(&Value::Bool(true))),
    ("fx.spriteSet.get", |p| p.get("includeThumbnails") == Some(&Value::Bool(true))),
    ("fx.preset.get", |p| p.get("includeThumbnail") == Some(&Value::Bool(true))),
    // The kept picture's PNG.
    ("fx.preview.frame.get", |_| true),
    // A sound's numbers: every sample of the range is read or mixed (M8 design note 2 §5; C81A-R1S-07).
    ("sound.waveform.get", |_| true),
    ("sound.silence.list", |_| true),
];

fn includes(params: &Value, what: &str) -> bool {
    params.get("include").and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v == what))
}

/// The commands that answer one large picture. At most [`MAX_WORKING`] of these are made at once, for each holds its
/// pixels and its effects' images; a call past it waits for one, within its own budget. The others hold little and are
/// as many as their callers, so the window's swatch pictures do not wait for an agent's contact sheets.
const LARGE: [&str; 4] =
    ["render.frame.run", "inspect.contactSheet.render", "draw.drawing.render", "draw.vectorize.preview"];
const MAX_WORKING: usize = 2;

/// How often a waiting caller looks at its cancellation.
const POLL: Duration = Duration::from_millis(5);

/// Work that needs nothing of the session.
pub(crate) type Work<T> = Box<dyn FnOnce() -> Result<T, CommandError> + Send>;

/// A finished picture of any command, or its refusal.
type Made = Result<Box<dyn Any + Send>, CommandError>;

/// What a plan left to do, and the project it was made from.
pub(crate) struct Planned {
    generation: u64,
    work: Work<Box<dyn Any + Send>>,
}

/// A finished picture on its way back to its command's handler.
pub(crate) struct Finished {
    generation: u64,
    made: Made,
}

/// What the running call is to do at its picture.
#[derive(Default)]
enum Stage {
    /// Make it in place.
    #[default]
    InPlace,
    /// Leave the work here and stop.
    Plan,
    Planned(Planned),
    /// Take it.
    Finished(Finished),
}

/// The running call's stage, used by the document thread only.
#[derive(Default)]
pub struct Offload(Mutex<Stage>);

impl std::fmt::Debug for Offload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Offload")
    }
}

impl Offload {
    fn swap(&self, next: Stage) -> Stage {
        std::mem::replace(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner), next)
    }

    /// The next call only plans its picture.
    pub(crate) fn plan(&self) {
        self.swap(Stage::Plan);
    }

    /// What the call that planned left to do (`None`: it was refused before its picture).
    pub(crate) fn planned(&self) -> Option<Planned> {
        match self.swap(Stage::InPlace) {
            Stage::Planned(p) => Some(p),
            _ => None,
        }
    }

    /// The next call takes `finished` (`None`: it makes its picture in place, as one with no picture to make).
    pub(crate) fn finish(&self, finished: Option<Finished>) {
        self.swap(finished.map_or(Stage::InPlace, Stage::Finished));
    }

    /// Whether the running call makes its picture where it runs.
    pub(crate) fn in_place(&self) -> bool {
        matches!(*self.0.lock().unwrap_or_else(PoisonError::into_inner), Stage::InPlace)
    }

    /// The picture of the running call: the finished one, else what `plan` leaves to do, done now or kept for the
    /// caller's thread. `generation` is the open project's.
    pub(crate) fn picture<T: Send + 'static>(
        &self,
        generation: u64,
        plan: impl FnOnce() -> Result<Work<T>, CommandError>,
    ) -> Result<T, CommandError> {
        match self.swap(Stage::InPlace) {
            Stage::Finished(f) if f.generation == generation => f.take(),
            Stage::Plan => {
                let planned = Planned::new(generation, plan()?);
                self.swap(Stage::Planned(planned));
                // Never answered: the handle sees the plan and goes on with it.
                Err(CommandError::internal("the picture is planned"))
            }
            // Never reached: the document thread gives a call only a picture of the open project.
            Stage::Finished(_) => Err(CommandError::internal("a finished picture is another project's")),
            _ => plan()?(),
        }
    }
}

/// The call's command, when it makes its picture off the document thread.
pub(crate) fn command(inv: &crate::types::Invocation) -> Option<&'static str> {
    COMMANDS.into_iter().find(|(c, asks)| *c == inv.command && asks(&inv.params)).map(|(c, _)| c)
}

/// The pictures being made.
#[derive(Debug, Default)]
pub(crate) struct Slots {
    working: Mutex<usize>,
    freed: Condvar,
    /// The newest request of each view whose picture is being made ([`Slots::newest`]).
    turns: Mutex<BTreeMap<String, u64>>,
    #[cfg(feature = "test-hooks")]
    pub(crate) gate: gate::Gate,
}

/// A view's request for its picture: over once a newer one is made.
pub(crate) struct Turn<'s> {
    slots: &'s Slots,
    view: String,
    number: u64,
}

impl Turn<'_> {
    /// Whether the view has asked again since.
    pub(crate) fn is_over(&self) -> bool {
        let turns = self.slots.turns.lock().unwrap_or_else(PoisonError::into_inner);
        turns.get(&self.view) != Some(&self.number)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut turns = self.slots.turns.lock().unwrap_or_else(PoisonError::into_inner);
        if turns.get(&self.view) == Some(&self.number) {
            turns.remove(&self.view);
        }
    }
}

/// One of [`MAX_WORKING`], given back when the work has ended, whether or not its caller still waits.
struct Slot(Arc<Slots>);

impl Drop for Slot {
    fn drop(&mut self) {
        let mut n = self.0.working.lock().unwrap_or_else(PoisonError::into_inner);
        *n = n.saturating_sub(1);
        drop(n);
        self.0.freed.notify_one();
    }
}

/// Why a caller has no picture.
pub(crate) enum Stopped {
    /// Its watchdog budget passed.
    Timeout,
    /// It cancelled its request.
    Cancelled,
}

impl Planned {
    /// Work that no command planned (a host read).
    pub(crate) fn new<T: Send + 'static>(generation: u64, work: Work<T>) -> Self {
        Self { generation, work: Box::new(move || Ok(Box::new(work()?) as Box<dyn Any + Send>)) }
    }
}

impl Finished {
    /// Whether it was made from the project opened as `generation`.
    pub(crate) fn is_of(&self, generation: u64) -> bool {
        self.generation == generation
    }

    /// The picture, of the type its plan makes.
    ///
    /// # Errors
    /// The work's refusal.
    pub(crate) fn take<T: 'static>(self) -> Result<T, CommandError> {
        match self.made?.downcast::<T>() {
            Ok(t) => Ok(*t),
            Err(_) => Err(CommandError::internal("a finished picture is another command's")),
        }
    }
}

impl Slots {
    /// Begins a view's request: an older one of the view is over.
    pub(crate) fn newest(&self, view: &str) -> Turn<'_> {
        static NUMBERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let number = NUMBERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.turns.lock().unwrap_or_else(PoisonError::into_inner).insert(view.to_owned(), number);
        Turn { slots: self, view: view.to_owned(), number }
    }

    fn take(self: &Arc<Self>, deadline: Instant, cancelled: &dyn Fn() -> bool) -> Result<Slot, Stopped> {
        let mut n = self.working.lock().unwrap_or_else(PoisonError::into_inner);
        while *n >= MAX_WORKING {
            if Instant::now() >= deadline {
                return Err(Stopped::Timeout);
            }
            if cancelled() {
                return Err(Stopped::Cancelled);
            }
            n = self.freed.wait_timeout(n, POLL).unwrap_or_else(PoisonError::into_inner).0;
        }
        *n += 1;
        Ok(Slot(Arc::clone(self)))
    }

    /// Does the planned work of `command` on a thread of its own while the caller waits, until `deadline` or its
    /// cancellation: either marks the work's token, so it stops at its next check, and answers the caller at once.
    pub(crate) fn work(
        self: &Arc<Self>,
        command: &'static str,
        planned: Planned,
        deadline: Instant,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Finished, Stopped> {
        let slot = LARGE.contains(&command).then(|| self.take(deadline, cancelled)).transpose()?;
        let state = Arc::new(CancelState::default());
        let token = state.token();
        state.current.store(token, std::sync::atomic::Ordering::Release);
        let Planned { generation, work } = planned;
        let (tx, rx) = mpsc::channel::<Made>();
        let inner = Arc::clone(&state);
        #[cfg(feature = "test-hooks")]
        let slots = Arc::clone(self);
        let started = std::thread::Builder::new().name("tt-picture".to_owned()).spawn(move || {
            let _slot = slot;
            tt_vector::work::set_cancel_state(Some(Arc::clone(&inner)));
            // A panic is the handler's (ruling E-29): the call answers it and the engine goes on.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                #[cfg(feature = "test-hooks")]
                slots.gate.pass();
                work()
            }))
            .unwrap_or_else(|payload| Err(crate::run::caught_panic(command, payload.as_ref())));
            inner.forget(token);
            let _ = tx.send(made);
        });
        if let Err(e) = started {
            state.forget(token);
            let made = Err(CommandError::internal(format!("cannot start the picture's thread: {e}")));
            return Ok(Finished { generation, made });
        }
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(left.min(POLL)) {
                Ok(made) => return Ok(Finished { generation, made }),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let made = Err(CommandError::internal("the picture's thread ended without an answer"));
                    return Ok(Finished { generation, made });
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= deadline {
                state.mark(token);
                return Err(Stopped::Timeout);
            }
            if cancelled() {
                state.mark_cancelled(token);
                return Err(Stopped::Cancelled);
            }
        }
    }
}

/// Test hooks: pictures held before their work.
#[cfg(feature = "test-hooks")]
pub(crate) mod gate {
    use std::sync::{Condvar, Mutex, PoisonError};
    use std::time::Duration;

    #[derive(Debug, Default)]
    struct State {
        hold: bool,
        held: usize,
        /// How many may pass although the gate holds.
        free: usize,
        panic: bool,
    }

    #[derive(Debug, Default)]
    pub(crate) struct Gate(Mutex<State>, Condvar);

    impl Gate {
        fn change(&self, f: impl FnOnce(&mut State)) {
            f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
            self.1.notify_all();
        }

        pub(crate) fn hold(&self, hold: bool) {
            self.change(|s| s.hold = hold);
        }

        /// Lets one held picture go, and answers when it has.
        pub(crate) fn let_one(&self) {
            self.change(|s| s.free += 1);
            let s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            drop(self.1.wait_timeout_while(s, Duration::from_secs(60), |s| s.free > 0));
        }

        pub(crate) fn panic_next(&self) {
            self.change(|s| s.panic = true);
        }

        pub(crate) fn wait_held(&self, n: usize, timeout: Duration) -> bool {
            let s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            !self.1.wait_timeout_while(s, timeout, |s| s.held < n).unwrap_or_else(PoisonError::into_inner).1.timed_out()
        }

        /// A picture passes: at once, or when it is let go (at most a minute).
        pub(crate) fn pass(&self) {
            self.change(|s| s.held += 1);
            let s = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let (mut s, _) = self
                .1
                .wait_timeout_while(s, Duration::from_secs(60), |s| s.hold && s.free == 0)
                .unwrap_or_else(PoisonError::into_inner);
            s.held -= 1;
            s.free = s.free.saturating_sub(1);
            self.1.notify_all();
            let panics = std::mem::take(&mut s.panic);
            drop(s);
            assert!(!panics, "a test's panic in a picture");
        }
    }
}

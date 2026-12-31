//! The simulations a session keeps (design note reviews/M7-design-particles.md §9; ruling G-31 items 7 and 9): the state
//! of a block at the frames that were asked for, and at every [`EVERY`]th frame on the way, so that a later frame starts
//! from the nearest state before it.
//!
//! A state is found by everything its simulation depends on, so one that is out of date cannot be used; it goes when
//! room is needed. What is kept never changes a result, only its cost.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use tt_fx::engine::{Block, Simulation, Stopped};

/// A state is kept every so many frames.
pub(crate) const EVERY: i64 = 24;

/// Most bytes kept, over all blocks: the inputs of each once, its states, and [`RUN_BYTES`] and [`STATE_BYTES`].
pub(crate) const MAX_BYTES: usize = 128 << 20;

/// What a kept simulation costs besides its inputs and states: its places in the lists.
const RUN_BYTES: usize = 1024;
/// What a kept state costs besides itself.
const STATE_BYTES: usize = 128;

/// A kept state, and when it was last used.
#[derive(Debug)]
struct Kept {
    state: Arc<Simulation>,
    used: u64,
}

impl Kept {
    fn bytes(&self) -> usize {
        self.state.bytes().saturating_add(STATE_BYTES)
    }
}

/// The states of one simulation by frame. All share `block`.
#[derive(Debug)]
struct Run {
    block: Arc<Block>,
    states: BTreeMap<i64, Kept>,
}

/// What a simulation of `block` holds before any state.
fn own_bytes(block: &Block) -> usize {
    block.bytes().saturating_add(RUN_BYTES)
}

/// The simulations kept.
#[derive(Debug, Default)]
pub(crate) struct Runs {
    runs: Vec<Run>,
    bytes: usize,
    tick: u64,
    /// Steps made.
    #[cfg(test)]
    pub steps: u64,
}

/// The simulations shared by the invocations of a session.
pub(crate) type SharedRuns = Arc<Mutex<Runs>>;

/// Locks them (a poisoned lock still holds usable states).
pub(crate) fn lock(runs: &SharedRuns) -> std::sync::MutexGuard<'_, Runs> {
    runs.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Runs {
    /// The last state kept of `block` at `frame` or before it.
    fn before(&mut self, block: &Arc<Block>, frame: i64) -> Option<Arc<Simulation>> {
        self.tick += 1;
        let tick = self.tick;
        let run = self.runs.iter_mut().find(|r| Arc::ptr_eq(&r.block, block) || r.block == *block)?;
        let (_, kept) = run.states.range_mut(..=frame).next_back()?;
        kept.used = tick;
        Some(Arc::clone(&kept.state))
    }

    /// Whether the state of `block` at `frame` is kept.
    pub(crate) fn ready(&mut self, block: &Arc<Block>, frame: i32) -> bool {
        self.before(block, i64::from(frame)).is_some_and(|s| s.frame() == i64::from(frame))
    }

    /// The particles of `block` at `frame`, where that state is kept.
    pub(crate) fn count(&mut self, block: &Arc<Block>, frame: i32) -> Option<usize> {
        self.before(block, i64::from(frame)).filter(|s| s.frame() == i64::from(frame)).map(|s| s.count())
    }

    /// The steps from the nearest state kept of `block` to a frame.
    pub(crate) fn frames_to(&mut self, block: &Arc<Block>, frame: i32) -> u64 {
        self.start(block, frame).1
    }

    /// The nearest state kept of `block` at `frame` or before it, and the steps from it to `frame`. Whoever holds the
    /// state makes those steps and no more, whatever is dropped meanwhile (ruling G-63 item 1).
    pub(crate) fn start(&mut self, block: &Arc<Block>, frame: i32) -> (Option<Arc<Simulation>>, u64) {
        let to = i64::from(frame);
        let found = self.before(block, to);
        let from = found.as_ref().map_or_else(|| i64::from(block.start) - 1, |s| s.frame());
        (found, u64::try_from(to - from).unwrap_or(0))
    }

    /// Keeps a state of `block`, unless it and the block's inputs alone are over the bound.
    fn keep(&mut self, block: &Arc<Block>, state: Simulation) {
        if !fits(block, &state) {
            return;
        }
        self.tick += 1;
        let at = self.runs.iter().position(|r| Arc::ptr_eq(&r.block, block) || r.block == *block);
        let block = at.and_then(|i| self.runs.get(i)).map_or_else(|| Arc::clone(block), |r| Arc::clone(&r.block));
        let kept = Kept { used: self.tick, state: Arc::new(state.sharing(&block)) };
        let (own, bytes, frame) = (own_bytes(&block), kept.bytes(), kept.state.frame());
        let at = at.unwrap_or_else(|| {
            self.runs.push(Run { block, states: BTreeMap::new() });
            self.bytes += own;
            self.runs.len() - 1
        });
        let Some(run) = self.runs.get_mut(at) else { return };
        self.bytes += bytes;
        if let Some(old) = run.states.insert(frame, kept) {
            self.bytes = self.bytes.saturating_sub(old.bytes());
        }
        while self.bytes > MAX_BYTES && self.drop_oldest() {}
    }

    /// Drops every state kept.
    #[cfg(test)]
    pub(crate) fn clear(&mut self) {
        self.runs.clear();
        self.bytes = 0;
    }

    /// Drops the state used least recently; whether there was one.
    fn drop_oldest(&mut self) -> bool {
        let oldest = self
            .runs
            .iter()
            .enumerate()
            .flat_map(|(i, r)| r.states.iter().map(move |(frame, k)| (k.used, i, *frame)))
            .min();
        let Some((_, i, frame)) = oldest else { return false };
        let Some(run) = self.runs.get_mut(i) else { return false };
        if let Some(old) = run.states.remove(&frame) {
            self.bytes = self.bytes.saturating_sub(old.bytes());
        }
        if run.states.is_empty() {
            self.bytes = self.bytes.saturating_sub(own_bytes(&run.block));
            self.runs.remove(i);
        }
        true
    }
}

/// Whether a state of `block` can be kept at all: it and the block's inputs alone within the bound.
pub(crate) fn fits(block: &Block, state: &Simulation) -> bool {
    own_bytes(block).saturating_add(state.bytes()).saturating_add(STATE_BYTES) <= MAX_BYTES
}

/// The state of `block` at `frame`, stepped from the nearest one kept. The steps run on the caller's thread, with
/// nothing locked; `stop` is asked before each of them.
///
/// # Errors
/// [`Stopped`] when `stop` says so.
#[cfg(test)]
pub(crate) fn at(
    runs: &SharedRuns,
    block: &Arc<Block>,
    frame: i32,
    stop: &mut dyn FnMut() -> bool,
) -> Result<Arc<Simulation>, Stopped> {
    walk(runs, block, i64::from(frame), stop, &mut |_| ())
}

/// As [`at`]; `seen` sees the state after each step.
pub(crate) fn walk(
    runs: &SharedRuns,
    block: &Arc<Block>,
    to: i64,
    stop: &mut dyn FnMut() -> bool,
    seen: &mut dyn FnMut(&Simulation),
) -> Result<Arc<Simulation>, Stopped> {
    let found = lock(runs).before(block, to);
    walk_from(runs, block, found, to, stop, seen)
}

/// As [`walk`], from `found` (a state of `block` at `to` or before it) or else from the first step.
///
/// # Errors
/// [`Stopped`] when `stop` says so.
pub(crate) fn walk_from(
    runs: &SharedRuns,
    block: &Arc<Block>,
    found: Option<Arc<Simulation>>,
    to: i64,
    stop: &mut dyn FnMut() -> bool,
    seen: &mut dyn FnMut(&Simulation),
) -> Result<Arc<Simulation>, Stopped> {
    let found = found.filter(|s| s.frame() <= to);
    if let Some(state) = found.as_ref().filter(|s| s.frame() == to) {
        return Ok(Arc::clone(state));
    }
    let mut state = found.map_or_else(|| Simulation::new(Arc::clone(block)), Arc::unwrap_or_clone);
    while state.frame() < to {
        if stop() {
            return Err(Stopped);
        }
        state.step();
        seen(&state);
        let mut runs = lock(runs);
        #[cfg(test)]
        {
            runs.steps += 1;
        }
        if state.frame().rem_euclid(EVERY) == 0 && state.frame() < to {
            runs.keep(block, state.clone());
        }
    }
    lock(runs).keep(block, state.clone());
    Ok(Arc::new(state))
}

/// Simulates `block` from its first step to `frame` whatever is kept, and keeps the states an ordinary request does;
/// `each` sees the state after each step and says whether to go on.
///
/// # Errors
/// [`Stopped`] when `each` says so.
pub(crate) fn whole(
    runs: &SharedRuns,
    block: &Arc<Block>,
    frame: i32,
    each: &mut dyn FnMut(&Simulation) -> bool,
) -> Result<(), Stopped> {
    let to = i64::from(frame);
    let mut state = Simulation::new(Arc::clone(block));
    while state.frame() < to {
        state.step();
        if state.frame().rem_euclid(EVERY) == 0 || state.frame() == to {
            lock(runs).keep(block, state.clone());
        }
        if !each(&state) {
            return Err(Stopped);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use tt_fx::engine::Values;
    use tt_fx::types::{Kind, variants};
    use tt_model::entities::effect::ParticleType as T;

    use super::*;

    fn kinds() -> impl Iterator<Item = Kind> {
        [
            T::Rain,
            T::Snow,
            T::Hail,
            T::Fog,
            T::Cloud,
            T::Eruption,
            T::Magic,
            T::Explosion,
            T::Splash,
            T::Fire,
            T::Celestial,
        ]
        .into_iter()
        .flat_map(|ty| match variants(ty) {
            [] => vec![Kind::new(ty, None).unwrap()],
            names => names.iter().map(|v| Kind::new(ty, Some(v)).unwrap()).collect(),
        })
    }

    fn block(kind: Kind, seed: u32) -> Arc<Block> {
        let d = kind.defaults();
        Arc::new(Block {
            kind,
            seed,
            index: 0,
            start: 1,
            max_particles: d.max_particles,
            lifetime: d.lifetime,
            fade: d.fade,
            area: d.area,
            floor: d.floor,
            variants: 3,
            pieces: Arc::default(),
            values: [d.values].into(),
            values_from: 1,
        })
    }

    fn fresh(b: &Arc<Block>, frame: i32) -> Simulation {
        let mut s = Simulation::new(Arc::clone(b));
        s.run_to(frame, &mut || false).unwrap();
        s
    }

    #[test]
    fn the_order_of_the_requests_changes_no_state() {
        for kind in kinds() {
            let (b, runs) = (block(kind, 7), SharedRuns::default());
            for frame in [60, 12, 24, 61, 25, 12, 1, 49] {
                assert_eq!(*at(&runs, &b, frame, &mut || false).unwrap(), fresh(&b, frame), "{kind:?} at {frame}");
            }
        }
    }

    #[test]
    fn a_frame_starts_from_the_nearest_state_before_it() {
        let kind = kinds().next().unwrap();
        let (b, runs) = (block(kind, 7), SharedRuns::default());
        let steps = |frame: i32| {
            let before = lock(&runs).steps;
            at(&runs, &b, frame, &mut || false).unwrap();
            lock(&runs).steps - before
        };
        assert_eq!(steps(100), 100);
        assert_eq!(steps(100), 0, "kept as it was asked for");
        assert_eq!(steps(101), 1, "one on from the last");
        assert_eq!(steps(80), 8, "from frame 72, on the way to 100");
        // Another block with the same inputs is the same simulation, one with another seed is not.
        assert!(lock(&runs).ready(&block(kind, 7), 80));
        assert!(!lock(&runs).ready(&block(kind, 8), 80));
        assert!(!lock(&runs).ready(&b, 81));
    }

    #[test]
    fn a_stopped_simulation_keeps_what_it_reached() {
        let kind = kinds().next().unwrap();
        let (b, runs) = (block(kind, 7), SharedRuns::default());
        let mut left = 30;
        let stop = &mut || {
            left -= 1;
            left < 0
        };
        assert_eq!(at(&runs, &b, 100, stop), Err(Stopped));
        assert!(!lock(&runs).ready(&b, 100));
        assert!(lock(&runs).ready(&b, 24));
    }

    /// The bytes kept, counted anew: the inputs of each simulation once, its states, the fixed charges.
    fn held(r: &Runs) -> usize {
        let of = |r: &Run| {
            assert!(!r.states.is_empty());
            let states: usize = r.states.values().map(|k| k.state.bytes() + STATE_BYTES).sum();
            RUN_BYTES + r.block.bytes() + states
        };
        r.runs.iter().map(of).sum()
    }

    /// G-56 item 4: what a block's keyframes make of it counts, once for all its states.
    #[test]
    fn the_inputs_kept_stay_within_the_bytes() {
        let kind = kinds().next().unwrap();
        let runs = SharedRuns::default();
        let keyed = |seed: u32, frames: usize| {
            let b = block(kind, seed);
            let values: Vec<Values> = (0..frames).map(|i| Values { scale: 1.0 + i as f64, ..b.values[0] }).collect();
            Arc::new(Block { max_particles: 0, values: values.into(), ..(*b).clone() })
        };
        let one = 100_000 * size_of::<Values>();
        for seed in 0..60 {
            // Equal inputs made anew for every request, as a command makes them.
            for frame in [1, 30, 2] {
                at(&runs, &keyed(seed, 100_000), frame, &mut || false).unwrap();
            }
            let r = lock(&runs);
            assert!(r.bytes <= MAX_BYTES, "{} bytes", r.bytes);
            assert_eq!(r.bytes, held(&r));
            // Every array in memory is one the bound counts.
            let arrays: std::collections::BTreeSet<usize> = r
                .runs
                .iter()
                .flat_map(|r| r.states.values().map(|k| k.state.block()).chain([&r.block]))
                .map(|b| b.values.as_ptr() as usize)
                .collect();
            assert_eq!(arrays.len(), r.runs.len());
            assert!(arrays.len() * one <= MAX_BYTES, "{} arrays", arrays.len());
        }
        assert!(lock(&runs).runs.len() > 10, "what fits is kept");
        // One that alone is over the bound is simulated and not kept, and leaves the others.
        let (before, large) = (lock(&runs).runs.len(), keyed(99, MAX_BYTES / size_of::<Values>() + 1));
        assert_eq!(at(&runs, &large, 3, &mut || false).unwrap().frame(), 3);
        assert!(!lock(&runs).ready(&large, 3));
        assert_eq!(lock(&runs).runs.len(), before);
    }

    #[test]
    fn the_states_kept_stay_within_their_bytes() {
        let kind = kinds().next().unwrap();
        let runs = SharedRuns::default();
        let mut most = 0;
        for seed in 0..200 {
            at(&runs, &block(kind, seed), 240, &mut || false).unwrap();
            let r = lock(&runs);
            assert!(r.bytes <= MAX_BYTES);
            assert_eq!(r.bytes, held(&r));
            most = most.max(r.bytes);
        }
        // The last one asked for is there.
        assert!(lock(&runs).ready(&block(kind, 199), 240));
        assert!(most > MAX_BYTES / 100, "{most} bytes");
    }
}

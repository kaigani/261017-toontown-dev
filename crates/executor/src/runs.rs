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
const EVERY: i64 = 24;

/// Most bytes of states kept, over all blocks.
pub(crate) const MAX_BYTES: usize = 128 << 20;

/// A kept state, and when it was last used.
#[derive(Debug)]
struct Kept {
    state: Arc<Simulation>,
    used: u64,
}

/// The states of one simulation by frame.
#[derive(Debug)]
struct Run {
    block: Arc<Block>,
    states: BTreeMap<i64, Kept>,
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

    fn keep(&mut self, block: &Arc<Block>, state: Arc<Simulation>) {
        let bytes = state.bytes();
        if bytes > MAX_BYTES {
            return;
        }
        self.tick += 1;
        let kept = Kept { used: self.tick, state };
        let frame = kept.state.frame();
        let at = self.runs.iter().position(|r| r.block == *block).unwrap_or_else(|| {
            self.runs.push(Run { block: Arc::clone(block), states: BTreeMap::new() });
            self.runs.len() - 1
        });
        let Some(run) = self.runs.get_mut(at) else { return };
        self.bytes += bytes;
        if let Some(old) = run.states.insert(frame, kept) {
            self.bytes = self.bytes.saturating_sub(old.state.bytes());
        }
        while self.bytes > MAX_BYTES && self.drop_oldest() {}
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
            self.bytes = self.bytes.saturating_sub(old.state.bytes());
        }
        if run.states.is_empty() {
            self.runs.remove(i);
        }
        true
    }
}

/// The state of `block` at `frame`, stepped from the nearest one kept. The steps run on the caller's thread, with
/// nothing locked; `stop` is asked before each of them.
///
/// # Errors
/// [`Stopped`] when `stop` says so.
pub(crate) fn at(
    runs: &SharedRuns,
    block: &Arc<Block>,
    frame: i32,
    stop: &mut dyn FnMut() -> bool,
) -> Result<Arc<Simulation>, Stopped> {
    let to = i64::from(frame);
    let found = lock(runs).before(block, to);
    if let Some(state) = found.as_ref().filter(|s| s.frame() == to) {
        return Ok(Arc::clone(state));
    }
    let mut state = found.map_or_else(|| Simulation::new(Arc::clone(block)), Arc::unwrap_or_clone);
    while state.frame() < to {
        if stop() {
            return Err(Stopped);
        }
        state.step();
        let mut runs = lock(runs);
        #[cfg(test)]
        {
            runs.steps += 1;
        }
        if state.frame().rem_euclid(EVERY) == 0 && state.frame() < to {
            runs.keep(block, Arc::new(state.clone()));
        }
    }
    let state = Arc::new(state);
    lock(runs).keep(block, Arc::clone(&state));
    Ok(state)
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
            lock(runs).keep(block, Arc::new(state.clone()));
        }
        if !each(&state) {
            return Err(Stopped);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn the_states_kept_stay_within_their_bytes() {
        let kind = kinds().next().unwrap();
        let runs = SharedRuns::default();
        let mut most = 0;
        for seed in 0..200 {
            at(&runs, &block(kind, seed), 240, &mut || false).unwrap();
            let r = lock(&runs);
            assert!(r.bytes <= MAX_BYTES);
            let held: usize = r.runs.iter().flat_map(|r| r.states.values()).map(|k| k.state.bytes()).sum();
            assert_eq!(r.bytes, held);
            most = most.max(r.bytes);
        }
        // The last one asked for is there.
        assert!(lock(&runs).ready(&block(kind, 199), 240));
        assert!(most > MAX_BYTES / 100, "{most} bytes");
    }
}

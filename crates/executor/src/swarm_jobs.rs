//! Particle frames that are far away (M7 C7.3b, design note `reviews/M7-design-particles-window.md` §3.3; ruling G-58
//! condition 1): a Camera view's request steps its blocks itself while that takes at most [`INLINE_STEPS`] steps of a
//! particle. What is further goes into a job, in the Jobs window with its progress and Cancel (F-134), and the view is
//! told that the block is being simulated.
//!
//! The job is the view's, not the person's: it is no action, has no undo step, and ends when no view needs it any more:
//! another frame or block, the effect deleted, the effects off, the view closed, the project left. One job serves every
//! view that needs what it simulates. A frame the person cancelled is not simulated again before the view needs another.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::json;
use tt_fx::engine::Block;
use tt_model::Id;
use tt_registry::CommandError;

use crate::jobs::{JobProgress, JobTable};
use crate::runs::{self, SharedRuns};

/// Most steps, one a frame and one a particle the block may hold, that a request makes while its caller waits: about 100
/// ms on the slower cores.
pub(crate) const INLINE_STEPS: u64 = 750_000;

/// A view of a project as it was opened.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Viewer {
    pub opening: u64,
    pub view: String,
}

/// A block's frame that a view needs.
#[derive(Debug, Clone)]
pub(crate) struct Need {
    pub block: Id,
    /// What the simulation depends on, a shatter's pieces included.
    pub input: Arc<Block>,
    pub frame: i32,
}

impl Need {
    /// Steps of a particle that one frame may take.
    fn weight(&self) -> u64 {
        u64::from(self.input.max_particles.max(1))
    }

    fn is(&self, other: &Self) -> bool {
        self.frame == other.frame && self.input == other.input
    }
}

/// What a request does about a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stand {
    /// Steps it, if it has to be.
    Here,
    /// Waits for this job.
    Pending(String),
    /// Nothing: the person cancelled it.
    Cancelled,
}

/// How a job ended for a frame that is asked for again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    Done,
    Cancelled,
}

/// A simulation of a job, and the frame it goes to.
#[derive(Debug)]
struct Part {
    input: Arc<Block>,
    to: i64,
}

#[derive(Debug)]
struct Running {
    number: u64,
    job: String,
    parts: Vec<Part>,
    viewers: BTreeMap<Viewer, Vec<Need>>,
}

impl Running {
    fn part(&self, input: &Arc<Block>) -> Option<&Part> {
        self.parts.iter().find(|p| p.input == *input)
    }
}

#[derive(Debug, Default)]
struct Inner {
    running: Vec<Running>,
    ended: BTreeMap<Viewer, Vec<(Need, Ended)>>,
    /// The blocks, with their frame, of each view's last answer.
    shown: BTreeMap<Viewer, BTreeSet<(Id, i32)>>,
    numbers: u64,
}

impl Inner {
    /// The view needs none of what the jobs do but that for which `keep` says so; jobs that no view needs are cancelled.
    fn leave(&mut self, jobs: &JobTable, viewer: &Viewer, keep: impl Fn(&Running, &[Need]) -> bool) {
        self.running.retain_mut(|r| {
            if r.viewers.get(viewer).is_some_and(|needs| !keep(r, needs)) {
                r.viewers.remove(viewer);
            }
            if r.viewers.is_empty() {
                // Gone from the list first, so its end says nothing to a view.
                let _ = jobs.cancel(&r.job);
            }
            !r.viewers.is_empty()
        });
    }

    fn forget(&mut self, jobs: &JobTable, viewer: &Viewer) {
        self.shown.remove(viewer);
        self.ended.remove(viewer);
        self.leave(jobs, viewer, |_, _| false);
    }
}

/// The simulations that run for views.
#[derive(Debug, Default)]
pub struct SwarmJobs {
    inner: Mutex<Inner>,
    /// Played frames are being prepared ([`crate::swarm_ahead`]).
    pub(crate) preparing: AtomicBool,
    /// The jobs wait before each step.
    #[cfg(feature = "test-hooks")]
    pub(crate) held: AtomicBool,
}

impl SwarmJobs {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The blocks a view's new answer shows: what the jobs do for others is no longer needed, nor for one that a request
    /// steps itself now.
    pub(crate) fn shown(&self, jobs: &JobTable, runs: &SharedRuns, viewer: &Viewer, blocks: &[Need]) {
        let mut inner = self.lock();
        if blocks.is_empty() {
            inner.forget(jobs, viewer);
            return;
        }
        let waits = |n: &Need| {
            blocks.iter().any(|b| {
                let far = || runs::lock(runs).frames_to(&b.input, b.frame).saturating_mul(b.weight()) > INLINE_STEPS;
                b.block == n.block && (b.frame == n.frame || far())
            })
        };
        inner.leave(jobs, viewer, |_, needs| needs.iter().any(waits));
        inner.shown.insert(viewer.clone(), blocks.iter().map(|b| (b.block.clone(), b.frame)).collect());
    }

    /// Forgets the views that are not there any more.
    pub(crate) fn follow(&self, jobs: &JobTable, is_there: impl Fn(&Viewer) -> bool) {
        let mut inner = self.lock();
        let gone: Vec<Viewer> = inner.shown.keys().filter(|v| !is_there(v)).cloned().collect();
        for v in &gone {
            inner.forget(jobs, v);
        }
    }

    /// What a view's request does about each of its blocks. Blocks that are too far away go into one job, the running one
    /// when it simulates all of them.
    ///
    /// # Errors
    /// The job table's.
    pub(crate) fn ask(
        self: &Arc<Self>,
        jobs: &Arc<JobTable>,
        runs: &SharedRuns,
        viewer: &Viewer,
        needs: &[Need],
    ) -> Result<Vec<Stand>, CommandError> {
        let mut inner = self.lock();
        // What ended counts until the view needs something else.
        let ended = inner.ended.entry(viewer.clone()).or_default();
        ended.retain(|(of, _)| needs.iter().any(|n| n.is(of)));
        let ended = ended.clone();
        let mut left = INLINE_STEPS;
        let mut stands = Vec::with_capacity(needs.len());
        let mut far: Vec<(usize, &Need)> = Vec::new();
        for (i, n) in needs.iter().enumerate() {
            let frames = runs::lock(runs).frames_to(&n.input, n.frame);
            let steps = frames.saturating_mul(n.weight());
            let how = ended.iter().find(|(of, _)| of.is(n)).map(|(_, how)| *how);
            // A job on its way to this very frame ends with it; one that goes further has passed it once the frame is a
            // few steps from a kept state.
            let to = inner.running.iter().find_map(|r| Some(r.part(&n.input)?.to));
            let coming = to.is_some_and(|to| {
                to == i64::from(n.frame) || (to > i64::from(n.frame) && frames >= runs::EVERY.unsigned_abs())
            });
            stands.push(match how {
                // Also when its states were not worth keeping.
                Some(Ended::Done) => Stand::Here,
                _ if frames == 0 => Stand::Here,
                Some(Ended::Cancelled) if steps > INLINE_STEPS => Stand::Cancelled,
                _ if steps <= left && !coming => {
                    left -= steps;
                    Stand::Here
                }
                _ => {
                    far.push((i, n));
                    Stand::Pending(String::new())
                }
            });
        }
        // An answer older than the last is asked for in vain: no job is started for it.
        let shown = inner.shown.get(viewer);
        far.retain(|(_, n)| shown.is_some_and(|s| s.contains(&(n.block.clone(), n.frame))));
        let job = if far.is_empty() { None } else { Some(self.join(&mut inner, jobs, runs, viewer, &far)?) };
        inner.leave(jobs, viewer, |r, _| job.as_ref() == Some(&r.job));
        for (i, _) in &far {
            if let (Some(stand), Some(job)) = (stands.get_mut(*i), &job) {
                *stand = Stand::Pending(job.clone());
            }
        }
        Ok(stands)
    }

    /// The job that simulates `far` for the view: the running one that does, or a new one.
    fn join(
        self: &Arc<Self>,
        inner: &mut Inner,
        jobs: &Arc<JobTable>,
        runs: &SharedRuns,
        viewer: &Viewer,
        far: &[(usize, &Need)],
    ) -> Result<String, CommandError> {
        let needs: Vec<Need> = far.iter().map(|(_, n)| (*n).clone()).collect();
        if let Some(r) = inner.running.iter_mut().find(|r| needs.iter().all(|n| r.part(&n.input).is_some())) {
            for n in &needs {
                if let Some(p) = r.parts.iter_mut().find(|p| p.input == n.input) {
                    p.to = p.to.max(i64::from(n.frame));
                }
            }
            r.viewers.insert(viewer.clone(), needs);
            return Ok(r.job.clone());
        }
        let mut parts: Vec<Part> = Vec::new();
        for n in &needs {
            match parts.iter_mut().find(|p| p.input == n.input) {
                Some(p) => p.to = p.to.max(i64::from(n.frame)),
                None => parts.push(Part { input: Arc::clone(&n.input), to: i64::from(n.frame) }),
            }
        }
        inner.numbers += 1;
        let number = inner.numbers;
        let (own, with) = (Arc::clone(self), Arc::clone(runs));
        // Its thread asks for this list first, so it waits until the job stands in it.
        let job = jobs.submit("fx.simulation.run", "host", move |progress| {
            let _ended = End { own: &own, number };
            let (steps, peak) = own.simulate(&with, number, progress);
            Ok(json!({ "framesSimulated": u32::try_from(steps).unwrap_or(u32::MAX), "peakCount": peak }))
        })?;
        let viewers = [(viewer.clone(), needs)].into();
        inner.running.push(Running { number, job: job.clone(), parts, viewers });
        Ok(job)
    }

    /// A job's next simulation, the `at`-th or the first that has further to go than `reached`; `None` ends the job, whose
    /// views are told so in the same breath.
    fn next(&self, number: u64, reached: &mut Vec<Option<i64>>) -> Option<(usize, Arc<Block>, i64)> {
        let mut inner = self.lock();
        let i = inner.running.iter().position(|r| r.number == number)?;
        let r = inner.running.get(i)?;
        reached.resize(r.parts.len(), None);
        let next = r.parts.iter().zip(reached.iter()).position(|(p, at)| at.is_none_or(|at| at < p.to));
        if let Some((n, p)) = next.and_then(|n| Some((n, r.parts.get(n)?))) {
            return Some((n, Arc::clone(&p.input), p.to));
        }
        self.ended(&mut inner, number, Ended::Done);
        None
    }

    fn ended(&self, inner: &mut Inner, number: u64, how: Ended) {
        let Some(i) = inner.running.iter().position(|r| r.number == number) else { return };
        for (viewer, needs) in inner.running.remove(i).viewers {
            let ended = inner.ended.entry(viewer).or_default();
            ended.extend(needs.into_iter().map(|n| (n, how)));
        }
    }

    #[cfg(feature = "test-hooks")]
    fn wait(&self, progress: &JobProgress) {
        while self.held.load(std::sync::atomic::Ordering::Acquire) && !progress.cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// The work of a job: the steps made and the most particles at once.
    fn simulate(&self, runs: &SharedRuns, number: u64, progress: &JobProgress) -> (u64, usize) {
        let (mut steps, mut peak) = (0u64, 0usize);
        let mut reached = Vec::new();
        while let Some((i, input, to)) = self.next(number, &mut reached) {
            let first = runs::lock(runs).frames_to(&input, i32::try_from(to).unwrap_or(i32::MAX));
            let mut made = 0u64;
            let done = runs::walk(
                runs,
                &input,
                to,
                &mut || {
                    #[cfg(feature = "test-hooks")]
                    self.wait(progress);
                    progress.cancelled()
                },
                &mut |state| {
                    made += 1;
                    peak = peak.max(state.count());
                    if made.is_multiple_of(24) {
                        let share = made as f64 / first.max(1) as f64;
                        let of = (i as f64 + share) / reached.len().max(1) as f64;
                        progress.report(of, &format!("Simulating the particles: frame {} of {to}", state.frame()));
                    }
                },
            );
            steps = steps.saturating_add(made);
            if done.is_err() {
                break;
            }
            if let Some(at) = reached.get_mut(i) {
                *at = Some(to);
            }
        }
        (steps, peak)
    }
}

/// Whatever way a job ends, its views are told: one that has not simulated everything was cancelled.
struct End<'a> {
    own: &'a SwarmJobs,
    number: u64,
}

impl Drop for End<'_> {
    fn drop(&mut self) {
        let mut inner = self.own.lock();
        self.own.ended(&mut inner, self.number, Ended::Cancelled);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tt_fx::engine::Values;
    use tt_fx::types::Kind;
    use tt_model::entities::effect::ParticleType;

    use super::*;

    fn need(values: usize, frame: i32) -> Need {
        let d = Kind::new(ParticleType::Rain, None).unwrap();
        let (kind, d) = (d, d.defaults());
        let input = Block {
            kind,
            seed: 1,
            index: 0,
            start: 1,
            max_particles: 3000,
            lifetime: d.lifetime,
            fade: d.fade,
            area: d.area,
            floor: d.floor,
            variants: 3,
            pieces: Arc::default(),
            values: vec![Values { intensity: 0.0, ..d.values }; values].into(),
            values_from: 1,
        };
        let block = tt_model::IdGenerator::seeded(1, 1).next(tt_model::ObjectType::ParticleBlock).unwrap();
        Need { block, input: Arc::new(input), frame }
    }

    /// A simulation whose states are over the bound of what is kept ends with its job all the same: the request that
    /// comes back steps it itself instead of starting another.
    #[test]
    fn a_simulation_that_cannot_be_kept_is_not_started_again() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        let large = [need(runs::MAX_BYTES / size_of::<Values>() + 1, 300)];
        swarms.shown(&jobs, &runs, &viewer, &large);
        let ask = || swarms.ask(&jobs, &runs, &viewer, &large).unwrap();
        let [Stand::Pending(job)] = &*ask() else { panic!() };
        assert_eq!(jobs.wait(job, Duration::from_secs(60)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        assert_eq!(runs::lock(&runs).frames_to(&large[0].input, 300), 300, "nothing was kept");
        assert_eq!((ask(), ask()), (vec![Stand::Here], vec![Stand::Here]));
        assert_eq!(jobs.list(None, None).len(), 1);
    }

    /// An answer's request that comes after a newer answer starts nothing.
    #[test]
    fn a_frame_no_longer_shown_starts_no_job() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        swarms.shown(&jobs, &runs, &viewer, &[need(1, 900)]);
        assert_eq!(swarms.ask(&jobs, &runs, &viewer, &[need(1, 901)]).unwrap(), [Stand::Pending(String::new())]);
        assert!(jobs.list(None, None).is_empty());
    }
}

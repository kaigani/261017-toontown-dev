//! Particle frames that are far away (M7 C7.3b, design note `reviews/M7-design-particles-window.md` §3.3; ruling G-58
//! condition 1): a Camera view's request steps its blocks itself while that takes at most [`INLINE_STEPS`] steps of a
//! particle. What is further goes into a job, in the Jobs window with its progress and Cancel (F-134), and the view is
//! told that the block is being simulated.
//!
//! The job is the view's, not the person's: it is no action, has no undo step, and ends when no view needs it any more:
//! another frame or block, the effect deleted, the effects off, the view closed, the project left. One job serves every
//! view that needs what it simulates. A frame the person cancelled is not simulated again before the view needs another.
//!
//! A request never steps more than [`INLINE_STEPS`] itself (ruling G-63 item 1). A job's end holds the state of each frame
//! a view asked for, past the bound of the states kept, until no view needs it; the requests that follow take it as it
//! is. A frame a job did not reach is like any other. A frame whose one state is over that bound by itself is refused with
//! its reason.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::json;
use tt_fx::engine::{Block, Simulation};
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
#[derive(Debug, Clone)]
pub(crate) enum Stand {
    /// Steps it from this state, or from its first step, if it has to be: at most what was counted.
    Here(Option<Arc<Simulation>>),
    /// Waits for this job.
    Pending(String),
    /// Nothing: the person cancelled it.
    Cancelled,
    /// Nothing: its state cannot be kept; why.
    Refused(String),
}

/// How a job ended for a frame that is asked for again.
#[derive(Debug, Clone)]
enum Ended {
    /// With the frame's state, where the job reached it.
    Done(Option<Arc<Simulation>>),
    Cancelled,
    /// The frame's one state is over the bound of what is kept.
    Unkept,
}

/// Whether a state's block is this input.
fn is_input(block: &Arc<Block>, input: &Arc<Block>) -> bool {
    Arc::ptr_eq(block, input) || **block == **input
}

/// Why a frame whose state cannot be kept is not drawn.
fn unkept() -> String {
    format!(
        "the particles of this block at this frame need more than {} MiB to keep; lower its Max objects or its frames",
        runs::MAX_BYTES >> 20
    )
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
    /// The states the job reached at a frame a view asked for.
    reached: Vec<Arc<Simulation>>,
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
    /// The bytes of the states that the views' needs hold, each once.
    #[cfg(any(test, feature = "test-hooks"))]
    fn held(&self) -> usize {
        let mut seen: Vec<*const Simulation> = Vec::new();
        let mut bytes = 0usize;
        for (_, how) in self.ended.values().flatten() {
            if let Ended::Done(Some(state)) = how
                && !seen.contains(&Arc::as_ptr(state))
            {
                seen.push(Arc::as_ptr(state));
                bytes = bytes.saturating_add(state.bytes());
            }
        }
        bytes
    }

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

    /// The bytes of the states held for the views past the bound of the states kept, freed when no view needs them.
    #[cfg(any(test, feature = "test-hooks"))]
    pub(crate) fn held_bytes(&self) -> usize {
        self.lock().held()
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
        // What a job's end holds goes with the need, whether or not a request follows (ruling G-66 item 1).
        if let Some(ended) = inner.ended.get_mut(viewer) {
            ended.retain(|(of, _)| blocks.iter().any(|b| b.block == of.block && b.is(of)));
        }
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
            // The state it starts from is held from here on: what is dropped meanwhile adds no step.
            let (from, frames) = runs::lock(runs).start(&n.input, n.frame);
            let steps = frames.saturating_mul(n.weight());
            let how = ended.iter().find(|(of, _)| of.is(n)).map(|(_, how)| how.clone());
            // A job on its way to this very frame ends with it; one that goes further has passed it once the frame is a
            // few steps from a kept state.
            let to = inner.running.iter().find_map(|r| Some(r.part(&n.input)?.to));
            let coming = to.is_some_and(|to| {
                to == i64::from(n.frame) || (to > i64::from(n.frame) && frames >= runs::EVERY.unsigned_abs())
            });
            stands.push(match how {
                // The job's own state of the frame, whatever the states kept are now.
                Some(Ended::Done(Some(state))) if state.frame() == i64::from(n.frame) => Stand::Here(Some(state)),
                Some(Ended::Unkept) => Stand::Refused(unkept()),
                _ if frames == 0 => Stand::Here(from),
                Some(Ended::Cancelled) if steps > INLINE_STEPS => Stand::Cancelled,
                // A job's end without the state (it went another way) counts as none: the frame is stepped as any other,
                // by the request within its bound and by a job beyond it (ruling G-66 item 2).
                _ if steps <= left && !coming => {
                    left -= steps;
                    Stand::Here(from)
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
        inner.running.push(Running { number, job: job.clone(), parts, viewers, reached: Vec::new() });
        Ok(job)
    }

    /// A job's next simulation, the `at`-th or the first that has further to go than `reached`, with the frames of it
    /// that views ask for; `None` ends the job, whose views are told so in the same breath.
    fn next(&self, number: u64, reached: &mut Vec<Option<i64>>) -> Option<(usize, Arc<Block>, i64, BTreeSet<i64>)> {
        let mut inner = self.lock();
        let i = inner.running.iter().position(|r| r.number == number)?;
        let r = inner.running.get(i)?;
        reached.resize(r.parts.len(), None);
        let next = r.parts.iter().zip(reached.iter()).position(|(p, at)| at.is_none_or(|at| at < p.to));
        if let Some((n, p)) = next.and_then(|n| Some((n, r.parts.get(n)?))) {
            let asked = r.viewers.values().flatten().filter(|need| need.input == p.input);
            return Some((n, Arc::clone(&p.input), p.to, asked.map(|need| i64::from(need.frame)).collect()));
        }
        self.ended(&mut inner, number, true);
        None
    }

    /// Keeps a state a job reached at a frame a view asked for.
    fn reached(&self, number: u64, state: Arc<Simulation>) {
        let mut inner = self.lock();
        if let Some(r) = inner.running.iter_mut().find(|r| r.number == number) {
            r.reached.push(state);
        }
    }

    fn ended(&self, inner: &mut Inner, number: u64, done: bool) {
        let Some(i) = inner.running.iter().position(|r| r.number == number) else { return };
        let r = inner.running.remove(i);
        for (viewer, needs) in r.viewers {
            let ended = inner.ended.entry(viewer).or_default();
            ended.extend(needs.into_iter().map(|n| {
                let state = r.reached.iter().find(|s| s.frame() == i64::from(n.frame) && is_input(s.block(), &n.input));
                let how = match state {
                    _ if !done => Ended::Cancelled,
                    Some(state) if !runs::fits(&n.input, state) => Ended::Unkept,
                    state => Ended::Done(state.cloned()),
                };
                (n, how)
            }));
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
        while let Some((i, input, to, asked)) = self.next(number, &mut reached) {
            let first = runs::lock(runs).frames_to(&input, i32::try_from(to).unwrap_or(i32::MAX));
            let mut made = 0u64;
            let mut on_the_way: Vec<Arc<Simulation>> = Vec::new();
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
                    if state.frame() < to && asked.contains(&state.frame()) {
                        on_the_way.push(Arc::new(state.clone()));
                    }
                    if made.is_multiple_of(24) {
                        let share = made as f64 / first.max(1) as f64;
                        let of = (i as f64 + share) / reached.len().max(1) as f64;
                        progress.report(of, &format!("Simulating the particles: frame {} of {to}", state.frame()));
                    }
                },
            );
            steps = steps.saturating_add(made);
            let Ok(last) = done else { break };
            // The asked frames on the way, and the last, which a kept state may have given at once.
            for state in on_the_way.drain(..).chain(asked.contains(&to).then_some(last)) {
                self.reached(number, state);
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
        self.own.ended(&mut inner, self.number, false);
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
        need_of(1, values, frame)
    }

    /// A need of the block numbered `n`: another block of the same kind.
    fn need_of(n: u64, values: usize, frame: i32) -> Need {
        let d = Kind::new(ParticleType::Rain, None).unwrap();
        let (kind, d) = (d, d.defaults());
        let input = Block {
            kind,
            seed: u32::try_from(n).unwrap(),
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
        let block = tt_model::IdGenerator::seeded(n, 1).next(tt_model::ObjectType::ParticleBlock).unwrap();
        Need { block, input: Arc::new(input), frame }
    }

    /// What a view's request does, as `particle_view::made` does it, and the steps it makes itself.
    fn request(
        swarms: &Arc<SwarmJobs>,
        jobs: &Arc<JobTable>,
        runs: &SharedRuns,
        viewer: &Viewer,
        needs: &[Need],
    ) -> (Vec<Stand>, u64) {
        let stands = swarms.ask(jobs, runs, viewer, needs).unwrap();
        let steps = walked(&stands, runs, needs);
        (stands, steps)
    }

    /// Steps what a request steps itself, and counts those steps alone: the job `ask` started for the blocks too far
    /// away steps the same simulations on its own thread meanwhile, and the states' counter (`runs.steps`) counts its
    /// steps too (ruling G-69 item 3: on macOS the job ran during the request's walk and the counter read 498).
    fn walked(stands: &[Stand], runs: &SharedRuns, needs: &[Need]) -> u64 {
        let mut steps = 0;
        for (stand, n) in stands.iter().zip(needs) {
            if let Stand::Here(from) = stand {
                let to = i64::from(n.frame);
                runs::walk_from(runs, &n.input, from.clone(), to, &mut || false, &mut |_| steps += 1).unwrap();
            }
        }
        steps
    }

    /// A simulation whose one state is over the bound of what is kept ends with its job all the same; the requests that
    /// come back step nothing and start nothing: the block is refused with its reason (ruling G-63 item 1).
    #[test]
    fn a_simulation_that_cannot_be_kept_is_not_started_again() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        let large = [need(runs::MAX_BYTES / size_of::<Values>() + 1, 300)];
        swarms.shown(&jobs, &runs, &viewer, &large);
        let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &large);
        let [Stand::Pending(job)] = &*stands else { panic!("{stands:?}") };
        assert_eq!(steps, 0, "the first request");
        assert_eq!(jobs.wait(job, Duration::from_secs(60)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        assert_eq!(runs::lock(&runs).frames_to(&large[0].input, 300), 300, "nothing was kept");
        for later in 0..3 {
            if later == 2 {
                runs::lock(&runs).clear();
            }
            let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &large);
            assert!(matches!(&*stands, [Stand::Refused(why)] if why.contains("128 MiB")), "{stands:?}");
            assert_eq!(steps, 0, "request {later}");
        }
        assert_eq!(jobs.list(None, None).len(), 1);
        assert_eq!(swarms.held_bytes(), 0);
    }

    /// A job's end holds the frame it was asked for: the requests that follow step nothing, also when the states kept
    /// were dropped meanwhile, and the state is freed when no view needs it (ruling G-63 item 1).
    #[test]
    fn a_frame_a_job_reached_is_held_for_the_view() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        let far = [need(1, 300)];
        swarms.shown(&jobs, &runs, &viewer, &far);
        let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &far);
        let [Stand::Pending(job)] = &*stands else { panic!("{stands:?}") };
        assert_eq!(steps, 0);
        assert_eq!(jobs.wait(job, Duration::from_secs(60)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        assert!(swarms.held_bytes() > 0, "counted");
        for later in 0..3 {
            if later > 0 {
                runs::lock(&runs).clear();
            }
            let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &far);
            assert!(matches!(&*stands, [Stand::Here(Some(state))] if state.frame() == 300), "{stands:?}");
            assert_eq!(steps, 0, "request {later}");
        }
        assert_eq!(jobs.list(None, None).len(), 1, "no job again");
        // Another frame: the held state goes.
        let near = [need(1, 1)];
        swarms.shown(&jobs, &runs, &viewer, &near);
        let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &near);
        assert!(matches!(&*stands, [Stand::Here(_)]), "{stands:?}");
        assert!(steps <= INLINE_STEPS / near[0].weight());
        assert_eq!(swarms.held_bytes(), 0, "freed");
    }

    /// A job's end without the frame's state makes it no request's own: a far frame goes to a job again, and no request
    /// steps more than its bound (ruling G-63 item 1).
    #[test]
    fn a_job_ended_without_its_state_is_a_job_again() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        let far = [need(1, 300)];
        swarms.shown(&jobs, &runs, &viewer, &far);
        swarms.lock().ended.insert(viewer.clone(), vec![(far[0].clone(), Ended::Done(None))]);
        let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &far);
        let [Stand::Pending(job)] = &*stands else { panic!("{stands:?}") };
        assert_eq!(steps, 0);
        assert_eq!(jobs.wait(job, Duration::from_secs(60)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &far);
        assert!(matches!(&*stands, [Stand::Here(Some(_))]), "{stands:?}");
        assert_eq!(steps, 0);
    }

    /// Many far blocks: what one request steps itself stays within the bound in all, whatever was kept before.
    #[test]
    fn a_request_steps_no_more_than_its_bound() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        let needs: Vec<Need> = (0..20).map(|i| need(1 + i, 120)).collect();
        swarms.shown(&jobs, &runs, &viewer, &needs);
        let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &needs);
        assert!(steps.saturating_mul(needs[0].weight()) <= INLINE_STEPS, "{steps} steps");
        let job = stands.iter().find_map(|s| if let Stand::Pending(j) = s { Some(j.clone()) } else { None });
        let job = job.expect("the rest in a job");
        assert_eq!(jobs.wait(&job, Duration::from_secs(120)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        runs::lock(&runs).clear();
        let (_, steps) = request(&swarms, &jobs, &runs, &viewer, &needs);
        assert!(steps.saturating_mul(needs[0].weight()) <= INLINE_STEPS, "{steps} steps after the job");
    }

    /// The steps a request makes are its own, whatever the job it started does meanwhile (ruling G-69 item 3): the job
    /// runs to its end between the request's answer and its walk, as a busy machine may let it, and the request still
    /// steps within its bound, where the states' counter, which counts the job's steps too, reads far more.
    #[test]
    fn a_job_s_steps_are_not_the_request_s() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        let needs: Vec<Need> = (0..20).map(|i| need(1 + i, 120)).collect();
        swarms.shown(&jobs, &runs, &viewer, &needs);
        let stands = swarms.ask(&jobs, &runs, &viewer, &needs).unwrap();
        let before = runs::lock(&runs).steps;
        let job = stands.iter().find_map(|s| if let Stand::Pending(j) = s { Some(j.clone()) } else { None });
        let job = job.expect("the rest in a job");
        assert_eq!(jobs.wait(&job, Duration::from_secs(120)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        let steps = walked(&stands, &runs, &needs);
        let counted = runs::lock(&runs).steps - before;
        assert!(steps.saturating_mul(needs[0].weight()) <= INLINE_STEPS, "{steps} steps");
        assert!(counted.saturating_mul(needs[0].weight()) > INLINE_STEPS, "the counter counts the job's: {counted}");
    }

    /// A scene answer that no longer shows a frame a job reached lets go of its state, with no request after it (ruling
    /// G-66 item 1): two effects at a far frame, one of them deleted.
    #[test]
    fn an_answer_without_the_frame_lets_its_held_state_go() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        let both = [need_of(1, 1, 300), need_of(2, 1, 300)];
        assert_ne!(both[0].block, both[1].block);
        swarms.shown(&jobs, &runs, &viewer, &both);
        let (stands, _) = request(&swarms, &jobs, &runs, &viewer, &both);
        let job = stands.iter().find_map(|s| if let Stand::Pending(j) = s { Some(j.clone()) } else { None });
        let job = job.expect("a job");
        assert_eq!(jobs.wait(&job, Duration::from_secs(60)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        let (stands, steps) = request(&swarms, &jobs, &runs, &viewer, &both);
        assert_eq!(steps, 0);
        let kept: Vec<usize> =
            stands.iter().filter_map(|s| if let Stand::Here(Some(st)) = s { Some(st.bytes()) } else { None }).collect();
        assert_eq!(kept.len(), 2, "{stands:?}");
        assert_eq!(swarms.held_bytes(), kept[0] + kept[1], "both held");
        // The first effect deleted: the next answer shows the second alone, and no request follows.
        swarms.shown(&jobs, &runs, &viewer, &both[1..]);
        assert_eq!(swarms.held_bytes(), kept[1], "the first's state let go");
    }

    /// A frame a job did not reach is like any other (ruling G-66 item 2): a job goes to frame 300, a second view needs
    /// frame 275 of the same simulation and the job ends without its state. The second view's request steps from the
    /// state kept before it, within its bound, and its frame is the one a simulation from the first step gives.
    #[test]
    fn a_frame_a_job_did_not_reach_is_stepped_within_the_bound() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let (a, b) =
            (Viewer { opening: 1, view: "cameraView".to_owned() }, Viewer { opening: 1, view: "second".to_owned() });
        // Rain at its own intensity: frames with particles in them.
        let live = |frame: i32| {
            let n = need(1, frame);
            let d = Kind::new(ParticleType::Rain, None).unwrap().defaults();
            Need { input: Arc::new(Block { values: vec![d.values].into(), ..(*n.input).clone() }), ..n }
        };
        let far = [live(300)];
        swarms.shown(&jobs, &runs, &a, &far);
        let (stands, _) = request(&swarms, &jobs, &runs, &a, &far);
        let [Stand::Pending(job)] = &*stands else { panic!("{stands:?}") };
        let joined = [live(275)];
        swarms.shown(&jobs, &runs, &b, &joined);
        let _ = swarms.ask(&jobs, &runs, &b, &joined).unwrap();
        assert_eq!(jobs.wait(job, Duration::from_secs(60)).unwrap().0.state, crate::jobs::JobState::Succeeded);
        for j in jobs.list(None, None) {
            let _ = jobs.wait(&j.job_id, Duration::from_secs(60));
        }
        // As when the job's walk had taken its frames before the second view joined: it ended without 275.
        swarms.lock().ended.insert(b.clone(), vec![(joined[0].clone(), Ended::Done(None))]);
        let stands = swarms.ask(&jobs, &runs, &b, &joined).unwrap();
        let [Stand::Here(from)] = &*stands else { panic!("{stands:?}") };
        let before = runs::lock(&runs).steps;
        let got = runs::walk_from(&runs, &joined[0].input, from.clone(), 275, &mut || false, &mut |_| ()).unwrap();
        let steps = runs::lock(&runs).steps - before;
        assert!(steps > 0, "stepped from a state kept before 275");
        assert!(steps.saturating_mul(joined[0].weight()) <= INLINE_STEPS, "{steps} steps");
        let mut fresh = Simulation::new(Arc::clone(&joined[0].input));
        fresh.run_to(275, &mut || false).unwrap();
        assert_eq!(got.frame(), 275);
        assert!(fresh.count() > 0, "particles to compare");
        assert_eq!(got.places(), fresh.places(), "the frame a simulation from its first step gives");
    }

    /// An answer's request that comes after a newer answer starts nothing.
    #[test]
    fn a_frame_no_longer_shown_starts_no_job() {
        let (jobs, swarms, runs) = (Arc::<JobTable>::default(), Arc::<SwarmJobs>::default(), SharedRuns::default());
        let viewer = Viewer { opening: 1, view: "cameraView".to_owned() };
        swarms.shown(&jobs, &runs, &viewer, &[need(1, 900)]);
        let stands = swarms.ask(&jobs, &runs, &viewer, &[need(1, 901)]).unwrap();
        assert!(matches!(&*stands, [Stand::Pending(job)] if job.is_empty()), "{stands:?}");
        assert!(jobs.list(None, None).is_empty());
    }
}

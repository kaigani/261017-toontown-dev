//! Long skin weight computations (05 §13.3: "when it takes long the application shows progress, and operations that
//! would modify a skeleton's skin content while its deformation is being computed are refused (`anim.busyDeforming`)";
//! ruling F-93; design note M6-design-skinning §5). A TTSK payload whose weights are estimated over the frame budget
//! is built as a cancellable job; while it runs, staging a change to the skin's drawing, and adding to or removing from
//! the skeleton's skin, answer `anim.busyDeforming`. Posing never waits: the weights do not depend on the pose.
//!
//! Shared by the executor handle (which starts the jobs on `canvas_skin`) and the session (whose staging checks it).

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use tt_model::entities::drawing::Drawing;

/// The work units (sampled points × bones) a payload may take inline: about a frame (design note 12 §5; plan §12's
/// 10,000-point, 30-bone skin is 300,000 and goes to a job).
pub(crate) const INLINE_WORK: usize = 60_000;

/// The tessellation's estimated sampled points up to which a skin's records are built on the calling thread; past it,
/// in its job (design note 12 §12: a dense line at the highest quality took more than a minute).
pub(crate) const INLINE_SAMPLES: usize = 4_000;

/// The fill grid's estimated cells up to which a skin's records are built on the calling thread (design note 12 §13):
/// each cell is tessellated on its own, so the cost grows with the cells. 8,192 is twice one fill's whole grid at the
/// highest quality (64 x 64); a filled square's whole payload on that grid (4,096 cells, 3 bones) took 14 ms on a
/// release build.
pub(crate) const INLINE_CELLS: usize = 8_192;

/// A skin's records before its job: built (kept, or small enough to build here), or walked only (built in the job).
enum Prep {
    Built(crate::canvas::SkinParts),
    Walked(crate::canvas::SkinWalk),
}

/// Finished payloads kept, by stamp (the window loads each once).
const KEPT: usize = 16;

/// Rest-space records kept, by their key (a rest change of a skeleton being set up asks for the same parts again).
const PARTS: usize = 4;

/// Kept records: their key ([`crate::commands::render_skin::SkinPlacement::parts_key`]), the drawing they were built
/// from and the parts.
type KeptParts = ([u8; 8], Weak<Drawing>, Arc<crate::canvas::SkinParts>);

/// A finished payload: its stamp, the drawing it was built from (revisions repeat across a reopen, C61A-R1S-04; the
/// drawing's allocation does not while it is held) and its bytes.
type Done = ([u8; 8], Weak<Drawing>, Arc<Vec<u8>>);

#[derive(Debug, Clone)]
struct Running {
    /// The job's ID once submitted.
    job: Option<String>,
    skeleton: String,
    drawing: String,
}

/// How a key's job ended without a payload, kept until the key changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// Cancelled (design note 12 §5: the scene answer says `cancelled` until the key changes).
    Cancelled,
    /// Past `docs/canvas-format.md` §18.6's bound: the pairs it would have reached (`tooLarge` until the key changes).
    TooLarge(usize),
}

/// A skin element's mark: the stamp and drawing it is for, and the mark.
type Marked = ([u8; 8], Weak<Drawing>, Mark);

#[derive(Debug, Default)]
struct Inner {
    running: BTreeMap<[u8; 8], Running>,
    done: VecDeque<Done>,
    parts: VecDeque<KeptParts>,
    /// Each skin element's mark for its key (C63B-R1S-03, F-130 item 3: kept with the element's live key, one per
    /// element, not in a bounded queue that a seventeenth mark would push it out of). A mark for another stamp or
    /// drawing is the key's past, and says nothing.
    marks: BTreeMap<String, Marked>,
}

/// The registry of skin payload jobs.
#[derive(Debug, Default)]
pub struct SkinJobs {
    inner: Mutex<Inner>,
}

/// What `canvas_skin` finds for a stamp.
pub(crate) enum Found {
    /// The payload, built.
    Ready(Arc<Vec<u8>>),
    /// Its job is running (its ID, once known).
    Pending(Option<String>),
    /// Nothing yet.
    Absent,
}

impl SkinJobs {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The payload of `stamp` built from `drawing`, its running job, or nothing.
    pub(crate) fn find(&self, stamp: &[u8; 8], drawing: &Arc<Drawing>) -> Found {
        let g = self.lock();
        if let Some((_, _, b)) =
            g.done.iter().find(|(s, d, _)| s == stamp && std::ptr::eq(d.as_ptr(), Arc::as_ptr(drawing)))
        {
            return Found::Ready(b.clone());
        }
        match g.running.get(stamp) {
            Some(r) => Found::Pending(r.job.clone()),
            None => Found::Absent,
        }
    }

    /// The kept parts of `key` built from `drawing`, if any.
    pub(crate) fn parts(&self, key: &[u8; 8], drawing: &Arc<Drawing>) -> Option<Arc<crate::canvas::SkinParts>> {
        let g = self.lock();
        g.parts
            .iter()
            .find(|(k, d, _)| k == key && std::ptr::eq(d.as_ptr(), Arc::as_ptr(drawing)))
            .map(|(_, _, p)| p.clone())
    }

    /// Keeps `parts` of `drawing` under `key` (the oldest dropped past [`PARTS`]).
    pub(crate) fn keep_parts(&self, key: [u8; 8], drawing: &Arc<Drawing>, parts: Arc<crate::canvas::SkinParts>) {
        let mut g = self.lock();
        g.parts.retain(|(k, _, _)| *k != key);
        g.parts.push_back((key, Arc::downgrade(drawing), parts));
        while g.parts.len() > PARTS {
            g.parts.pop_front();
        }
    }

    /// Registers a job for `stamp` before it is submitted (so no change can slip in between); `false` when one is
    /// already running for it.
    pub(crate) fn start(&self, stamp: [u8; 8], skeleton: &str, drawing: &str) -> bool {
        let mut g = self.lock();
        if g.running.contains_key(&stamp) {
            return false;
        }
        g.running.insert(stamp, Running { job: None, skeleton: skeleton.to_owned(), drawing: drawing.to_owned() });
        true
    }

    /// The submitted job's ID.
    pub(crate) fn set_job(&self, stamp: &[u8; 8], job: &str) {
        if let Some(r) = self.lock().running.get_mut(stamp) {
            r.job = Some(job.to_owned());
        }
    }

    /// The job of `stamp` ended: with its payload (built from `drawing`), or without (cancelled, or failed; the next ask
    /// starts it again).
    pub(crate) fn finish(&self, stamp: &[u8; 8], built: Option<(Weak<Drawing>, Vec<u8>)>) {
        let mut g = self.lock();
        g.running.remove(stamp);
        if let Some((drawing, b)) = built {
            g.done.retain(|(s, _, _)| s != stamp);
            g.done.push_back((*stamp, drawing, Arc::new(b)));
            while g.done.len() > KEPT {
                g.done.pop_front();
            }
        }
    }

    /// Records how the job of `element`'s key `stamp` (for `drawing`) ended without a payload. Marks of drawings no
    /// longer held are dropped here, so the table follows the live elements.
    pub(crate) fn mark(&self, element: &str, stamp: &[u8; 8], drawing: Weak<Drawing>, mark: Mark) {
        let mut g = self.lock();
        g.marks.retain(|_, (_, d, _)| d.strong_count() > 0);
        g.marks.insert(element.to_owned(), (*stamp, drawing, mark));
    }

    /// `element`'s mark for key `stamp` of `drawing`, if any.
    fn mark_of(&self, element: &str, stamp: &[u8; 8], drawing: &Arc<Drawing>) -> Option<Mark> {
        self.lock()
            .marks
            .get(element)
            .filter(|(s, d, _)| s == stamp && std::ptr::eq(d.as_ptr(), Arc::as_ptr(drawing)))
            .map(|(_, _, m)| *m)
    }

    /// Forgets `element`'s mark (an explicit ask for a cancelled key's payload starts it again).
    fn clear_mark(&self, element: &str) {
        self.lock().marks.remove(element);
    }

    /// The running job (its ID, or `""` before it is known) whose skin shows drawing `drawing`, if any.
    pub(crate) fn busy_drawing(&self, drawing: &str) -> Option<String> {
        self.lock().running.values().find(|r| r.drawing == drawing).map(|r| r.job.clone().unwrap_or_default())
    }

    /// The running job of skeleton `skeleton`'s skin, if any.
    pub(crate) fn busy_skeleton(&self, skeleton: &str) -> Option<String> {
        self.lock().running.values().find(|r| r.skeleton == skeleton).map(|r| r.job.clone().unwrap_or_default())
    }
}

/// Where a skin's payload stands (canvas-format §19.1's `state`).
pub(crate) enum State {
    /// Built, kept.
    Ready(Arc<Vec<u8>>),
    /// Within a frame's work: built at the ask, from these parts.
    Inline(crate::canvas::SkinParts),
    /// Its job runs (its ID, once known).
    Pending(Option<String>),
    /// Its job was cancelled and its key has not changed since.
    Cancelled,
    /// Past `docs/canvas-format.md` §18.6's bound (the pairs it would have reached); until its key changes.
    TooLarge(usize),
}

/// The state of `src`'s payload, starting its job when it is past a frame's work and neither built nor running (F-93;
/// design note 12 §5). A cancelled key stays cancelled unless `restart` (an explicit ask, `canvas_skin`); the scene
/// answer asks without. A key past §18.6's bound stays too large either way. Shared by `canvas_skin` and the scene
/// answer, so the two agree.
///
/// # Errors
/// The walk's refusals; the job table's.
pub(crate) fn ensure(
    jobs: &Arc<crate::jobs::JobTable>,
    registry: &Arc<SkinJobs>,
    src: &crate::canvas::SkinSource,
    generation: u64,
    restart: bool,
) -> Result<State, tt_registry::CommandError> {
    let drawing = src.canvas.doc.drawing_shared(&src.canvas.drawing).cloned().ok_or_else(crate::cx::no_project)?;
    match registry.find(&src.stamp, &drawing) {
        Found::Ready(b) => return Ok(State::Ready(b)),
        Found::Pending(job) => return Ok(State::Pending(job)),
        Found::Absent => {}
    }
    let element = src.element.as_str();
    match registry.mark_of(element, &src.stamp, &drawing) {
        Some(Mark::TooLarge(n)) => return Ok(State::TooLarge(n)),
        Some(Mark::Cancelled) if !restart => return Ok(State::Cancelled),
        Some(Mark::Cancelled) => registry.clear_mark(element),
        None => {}
    }
    // The walk here; the tessellation here when small, else in the job (design note 12 §12); the records kept across a
    // rest change. The weights inline within about a frame's work, else in the cancellable job, during which the skin's
    // content is refused (`anim.busyDeforming`).
    let key = src.placement.parts_key(&src.element, &src.canvas.drawing, *drawing.rev());
    let prep = match registry.parts(&key, &drawing) {
        Some(kept) => Prep::Built(kept.with_bones(src.placement.bone_count())),
        None => {
            let walk = crate::canvas::skin_walk(src)?;
            if walk.estimate(src) <= INLINE_SAMPLES && walk.cells(src) <= INLINE_CELLS {
                let built = walk.tessellate(src);
                registry.keep_parts(key, &drawing, Arc::new(built.clone()));
                Prep::Built(built)
            } else {
                Prep::Walked(walk)
            }
        }
    };
    let prep = match prep {
        Prep::Built(parts) if parts.work() <= INLINE_WORK => return Ok(State::Inline(parts)),
        other => other,
    };
    let skeleton = src.placement.skeleton.as_str().to_owned();
    if !registry.start(src.stamp, &skeleton, src.canvas.drawing.as_str()) {
        return Ok(State::Pending(None));
    }
    let reg = registry.clone();
    let stamp = src.stamp;
    let built_from = Arc::downgrade(&drawing);
    let src = src.clone();
    let job = jobs.submit("canvas_skin", "host", move |progress| {
        let parts = match prep {
            Prep::Built(parts) => parts,
            Prep::Walked(walk) => {
                progress.report(0.0, "Preparing the skin");
                let built = walk.tessellate(&src);
                if let Some(d) = built_from.upgrade() {
                    reg.keep_parts(key, &d, Arc::new(built.clone()));
                }
                built
            }
        };
        let positions = parts.positions();
        let chunk = 4096;
        let element = src.element.as_str().to_owned();
        // Each vertex's non-zero weights only, bounded (`docs/canvas-format.md` §18.3, §18.6; F-127).
        let mut weights = tt_render::skin::SkinWeights::new();
        for (i, part) in positions.chunks(chunk).enumerate() {
            if progress.cancelled() {
                reg.finish(&stamp, None);
                reg.mark(&element, &stamp, built_from.clone(), Mark::Cancelled);
                return Err(tt_registry::CommandError::with_details(
                    "job.cancelled",
                    "the skin's deformation was cancelled; it is drawn undeformed until its key changes",
                    serde_json::json!({ "stamp": crate::canvas::stamp_hex(&stamp) }),
                ));
            }
            if let Err(reached) = src.placement.weights_of(part, &mut weights) {
                reg.finish(&stamp, None);
                reg.mark(&element, &stamp, built_from.clone(), Mark::TooLarge(reached));
                return Err(too_large(&element, &stamp, reached));
            }
            let done = ((i + 1) * chunk).min(positions.len()) as f64 / positions.len().max(1) as f64;
            progress.report(done, "Deforming the skin");
        }
        match crate::canvas::skin_encode(&src, parts, weights, generation) {
            Ok(bytes) => {
                reg.finish(&stamp, Some((built_from, bytes)));
                Ok(serde_json::json!({ "stamp": crate::canvas::stamp_hex(&stamp) }))
            }
            Err(e) => {
                reg.finish(&stamp, None);
                Err(e)
            }
        }
    });
    match job {
        Ok(id) => {
            registry.set_job(&stamp, &id);
            Ok(State::Pending(Some(id)))
        }
        Err(e) => {
            registry.finish(&stamp, None);
            Err(e)
        }
    }
}

/// `canvas.tooLarge` (`docs/canvas-format.md` §19.4): `element`'s key `stamp` passes §18.6's bound, at `reached` pairs.
pub(crate) fn too_large(element: &str, stamp: &[u8; 8], reached: usize) -> tt_registry::CommandError {
    tt_registry::CommandError::with_details(
        "canvas.tooLarge",
        format!(
            "the skin of `{element}` is too large to deform: its bone weights pass {} (it reached {reached}); it is drawn undeformed",
            tt_render::skin::MAX_WEIGHTS
        ),
        serde_json::json!({
            "elementId": element,
            "stamp": crate::canvas::stamp_hex(stamp),
            "weights": reached,
            "limit": tt_render::skin::MAX_WEIGHTS,
        }),
    )
    .hint("a smaller drawing, fewer bones or smaller influence zones bring it under the bound")
}

/// `anim.busyDeforming` (05 line 1160) naming the job.
pub(crate) fn busy(job: &str, what: &str) -> tt_registry::CommandError {
    tt_registry::CommandError::with_details(
        "anim.busyDeforming",
        format!("{what} cannot change while its skin's deformation is being computed ({job})"),
        serde_json::json!({ "jobId": job }),
    )
    .hint("wait for the job to end, or cancel it with job.cancel")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tt_model::Id;
    use tt_model::value::Timestamp;

    fn drawing(n: u32) -> Result<Arc<Drawing>, String> {
        let id = Id::parse(&format!("dr_01K7SK1NDRAW1NG0000000{n:04}")).map_err(|e| format!("{e:?}"))?;
        Ok(Arc::new(Drawing::empty(id, format!("D{n}"), Timestamp::from_unix_ms(0))))
    }

    /// C63B-R1S-03 (ruling F-130 item 3; design note 13 §1.1: cancelled "until its key changes"): a skin's cancelled
    /// mark stays with its live key however many other skins are marked after it (the queue of 16 dropped it at the
    /// seventeenth), and goes when its key changes or its drawing is no longer held.
    #[test]
    fn a_cancelled_mark_stays_until_its_key_changes() -> Result<(), String> {
        let reg = SkinJobs::default();
        let d = drawing(1)?;
        reg.mark("el_a", &[1; 8], Arc::downgrade(&d), Mark::Cancelled);
        let others = (2..40).map(drawing).collect::<Result<Vec<_>, _>>()?;
        for (k, o) in others.iter().enumerate() {
            reg.mark(&format!("el_{k}"), &[2; 8], Arc::downgrade(o), Mark::Cancelled);
        }
        assert_eq!(reg.mark_of("el_a", &[1; 8], &d), Some(Mark::Cancelled), "after 38 other marks");
        assert_eq!(reg.mark_of("el_a", &[3; 8], &d), None, "another key of the element: not marked");
        reg.mark("el_a", &[3; 8], Arc::downgrade(&d), Mark::TooLarge(9));
        assert_eq!(reg.mark_of("el_a", &[1; 8], &d), None, "the key changed: the old mark is gone");
        assert_eq!(reg.mark_of("el_a", &[3; 8], &d), Some(Mark::TooLarge(9)));
        drop(others);
        reg.mark("el_b", &[4; 8], Arc::downgrade(&d), Mark::Cancelled);
        assert_eq!(reg.lock().marks.len(), 2, "marks of drawings no longer held are dropped");
        Ok(())
    }
}

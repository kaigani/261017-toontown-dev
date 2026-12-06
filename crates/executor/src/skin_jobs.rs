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

#[derive(Debug, Default)]
struct Inner {
    running: BTreeMap<[u8; 8], Running>,
    done: VecDeque<Done>,
    parts: VecDeque<KeptParts>,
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

    /// The running job (its ID, or `""` before it is known) whose skin shows drawing `drawing`, if any.
    pub(crate) fn busy_drawing(&self, drawing: &str) -> Option<String> {
        self.lock().running.values().find(|r| r.drawing == drawing).map(|r| r.job.clone().unwrap_or_default())
    }

    /// The running job of skeleton `skeleton`'s skin, if any.
    pub(crate) fn busy_skeleton(&self, skeleton: &str) -> Option<String> {
        self.lock().running.values().find(|r| r.skeleton == skeleton).map(|r| r.job.clone().unwrap_or_default())
    }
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

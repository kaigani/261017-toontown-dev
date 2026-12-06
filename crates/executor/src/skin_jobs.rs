//! Long skin weight computations (05 §13.3: "when it takes long the application shows progress, and operations that
//! would modify a skeleton's skin content while its deformation is being computed are refused (`anim.busyDeforming`)";
//! ruling F-93; design note M6-design-skinning §5). A TTSK payload whose weights are estimated over the frame budget
//! is built as a cancellable job; while it runs, staging a change to the skin's drawing, and adding to or removing from
//! the skeleton's skin, answer `anim.busyDeforming`. Posing never waits: the weights do not depend on the pose.
//!
//! Shared by the executor handle (which starts the jobs on `canvas_skin`) and the session (whose staging checks it).

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

/// The work units (sampled points × bones) a payload may take inline: about a frame (design note 12 §5; plan §12's
/// 10,000-point, 30-bone skin is 300,000 and goes to a job).
pub(crate) const INLINE_WORK: usize = 60_000;

/// Finished payloads kept, by stamp (the window loads each once).
const KEPT: usize = 16;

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
    done: VecDeque<([u8; 8], Arc<Vec<u8>>)>,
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

    /// The payload of `stamp`, its running job, or nothing.
    pub(crate) fn find(&self, stamp: &[u8; 8]) -> Found {
        let g = self.lock();
        if let Some((_, b)) = g.done.iter().find(|(s, _)| s == stamp) {
            return Found::Ready(b.clone());
        }
        match g.running.get(stamp) {
            Some(r) => Found::Pending(r.job.clone()),
            None => Found::Absent,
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

    /// The job of `stamp` ended: with its payload, or without (cancelled, or failed; the next ask starts it again).
    pub(crate) fn finish(&self, stamp: &[u8; 8], bytes: Option<Vec<u8>>) {
        let mut g = self.lock();
        g.running.remove(stamp);
        if let Some(b) = bytes {
            g.done.retain(|(s, _)| s != stamp);
            g.done.push_back((*stamp, Arc::new(b)));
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

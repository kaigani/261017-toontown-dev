//! The evaluator of one call (05 §2.4, §2.9): nodes are read once, world matrices are memoised per scene frame, and
//! all work is charged to the caller's meter so a long range is refused or cancelled, never blocks (ADR-0019).

use std::collections::BTreeMap;

use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::{CameraBlock, FovMode};

use crate::camera::CameraView;
use crate::hierarchy;
use crate::matrix::Mat4;
use crate::node::{LocalEval, NodeData};

/// Work units of evaluating one node at one frame (the channels of §1.5, the matrix product).
pub const NODE_FRAME_COST: u64 = 16;

/// Why an evaluation stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum EvalError<E> {
    /// The meter refused (budget or cancellation).
    Meter(E),
    /// No such node.
    NotFound(Id),
    /// The result left the finite range (extreme values through a deep hierarchy).
    NonFinite(Id),
}

impl<E> From<E> for EvalError<E> {
    fn from(e: E) -> Self {
        Self::Meter(e)
    }
}

/// One evaluation session over a document snapshot.
pub struct Evaluator<'d, E> {
    doc: &'d Document,
    spend: Box<dyn FnMut(u64) -> Result<(), E> + 'd>,
    nodes: BTreeMap<Id, std::rc::Rc<NodeData>>,
    parents: BTreeMap<Id, BTreeMap<Id, Option<Id>>>,
    /// Each scene's length, computed once (it reads every element of the scene).
    lengths: BTreeMap<Id, u64>,
    memo_frame: f64,
    memo: BTreeMap<Id, Mat4>,
}

impl<'d, E> Evaluator<'d, E> {
    /// A session charging `spend`.
    pub fn new(doc: &'d Document, spend: impl FnMut(u64) -> Result<(), E> + 'd) -> Self {
        Self {
            doc,
            spend: Box::new(spend),
            nodes: BTreeMap::new(),
            parents: BTreeMap::new(),
            lengths: BTreeMap::new(),
            memo_frame: f64::NAN,
            memo: BTreeMap::new(),
        }
    }

    /// Charges the meter directly (for the caller's own per-result work).
    pub fn charge(&mut self, n: u64) -> Result<(), E> {
        (self.spend)(n)
    }

    /// Hands the evaluator node `id`'s data as [`NodeData::read`] gave it for this document earlier: a caller that keeps
    /// it across calls (the scene views' answers, while the node's element, the scene's length and, for a child-drawing
    /// pivot, the tree and that child are unchanged) spares the read. A node already read keeps its own.
    pub fn prime(&mut self, id: Id, data: std::rc::Rc<NodeData>) {
        self.nodes.entry(id).or_insert(data);
    }

    /// Node `id`'s data if this evaluator has read (or been handed) it.
    #[must_use]
    pub fn node_data(&self, id: &Id) -> Option<&std::rc::Rc<NodeData>> {
        self.nodes.get(id)
    }

    /// A node's data, read once.
    pub fn node(&mut self, id: &Id) -> Result<&NodeData, EvalError<E>> {
        if !self.nodes.contains_key(id) {
            let e = self.doc.element(id).ok_or_else(|| EvalError::NotFound(id.clone()))?;
            let scene =
                self.doc.scene_of(id).and_then(|s| self.doc.scene(s)).ok_or_else(|| EvalError::NotFound(id.clone()))?;
            (self.spend)(NodeData::cost(e))?;
            let doc = self.doc;
            let length = *self.lengths.entry(scene.id().clone()).or_insert_with(|| doc.scene_length(scene));
            let data = NodeData::read(self.doc, scene.tree(), e, length);
            self.nodes.insert(id.clone(), std::rc::Rc::new(data));
        }
        self.nodes.get(id).map(AsRef::as_ref).ok_or_else(|| EvalError::NotFound(id.clone()))
    }

    /// The parent of a node.
    fn parent(&mut self, id: &Id) -> Result<Option<Id>, EvalError<E>> {
        let scene = self.doc.scene_of(id).cloned().ok_or_else(|| EvalError::NotFound(id.clone()))?;
        if !self.parents.contains_key(&scene) {
            let sc = self.doc.scene(&scene).ok_or_else(|| EvalError::NotFound(id.clone()))?;
            (self.spend)(u64::try_from(hierarchy::count(sc.tree())).unwrap_or(u64::MAX))?;
            self.parents.insert(scene.clone(), hierarchy::parents(sc.tree()));
        }
        Ok(self.parents.get(&scene).and_then(|m| m.get(id)).cloned().flatten())
    }

    /// The node at a scene frame.
    pub fn local(&mut self, id: &Id, frame: f64) -> Result<LocalEval, EvalError<E>> {
        #[cfg(feature = "test-hooks")]
        hooks::record(id, frame);
        self.node(id)?;
        (self.spend)(NODE_FRAME_COST)?;
        let data = self.nodes.get(id).ok_or_else(|| EvalError::NotFound(id.clone()))?;
        let mut out = data.evaluate(frame, &mut *self.spend)?;
        if let Some(v) = data.bone_values(frame) {
            self.bone_local(id, frame, v, &mut out)?;
        }
        if !out.matrix.is_finite() {
            return Err(EvalError::NonFinite(id.clone()));
        }
        Ok(out)
    }

    /// A bone's local matrix in its parent's space (05 §13.2; M6 C6.3a). A root bone (its parent is the bone group,
    /// which passes the skeleton's transform through): B = T(x, y, 0) · R(θ). A chained bone (its parent is a bone):
    /// B_parent · T(L_parent, 0, 0) · R(θ), so its local matrix is T(L_parent, 0, 0) · R(θ), with the parent's length at
    /// the same scene frame; its position channels are not used.
    fn bone_local(&mut self, id: &Id, frame: f64, v: [f64; 4], out: &mut LocalEval) -> Result<(), EvalError<E>> {
        let parent_length = match self.parent(id)? {
            Some(p) => {
                self.node(&p)?;
                self.nodes.get(&p).and_then(|d| d.bone_values(frame)).map(|pv| pv[3])
            }
            None => None,
        };
        let (at, matrix) = match parent_length {
            Some(l) => ([l, 0.0, 0.0], Mat4::translate(l, 0.0, 0.0).mul(&Mat4::rotate(v[2]))),
            None => ([v[0], v[1], 0.0], Mat4::translate(v[0], v[1], 0.0).mul(&Mat4::rotate(v[2]))),
        };
        out.position = at;
        out.rotation = v[2];
        out.scale = [1.0, 1.0];
        out.skew = 0.0;
        out.matrix = matrix;
        Ok(())
    }

    /// Whether a node is a chained bone (its parent is a bone, 05 §13.2): its position channels are not used.
    pub fn is_chained_bone(&mut self, id: &Id) -> Result<bool, EvalError<E>> {
        if self.node(id)?.bone.is_none() {
            return Ok(false);
        }
        match self.parent(id)? {
            Some(p) => Ok(self.node(&p)?.bone.is_some()),
            None => Ok(false),
        }
    }

    /// W(node, F) = W(parent, F) · M_local(node, f_node(F)) (05 §2.4), iteratively from the topmost uncached ancestor.
    pub fn world(&mut self, id: &Id, frame: f64) -> Result<Mat4, EvalError<E>> {
        if self.memo_frame != frame {
            self.memo.clear();
            self.memo_frame = frame;
        }
        let mut chain = vec![id.clone()];
        let mut base = Mat4::IDENTITY;
        while let Some(top) = chain.last().cloned() {
            if let Some(m) = self.memo.get(&top) {
                base = *m;
                chain.pop();
                break;
            }
            match self.parent(&top)? {
                Some(p) => chain.push(p),
                None => break,
            }
        }
        while let Some(n) = chain.pop() {
            let l = self.local(&n, frame)?;
            base = base.mul(&l.matrix);
            if !base.is_finite() {
                return Err(EvalError::NonFinite(n));
            }
            self.memo.insert(n, base);
        }
        Ok(base)
    }

    /// The parent's world matrix (identity at the top level).
    pub fn parent_world(&mut self, id: &Id, frame: f64) -> Result<Mat4, EvalError<E>> {
        match self.parent(id)? {
            Some(p) => self.world(&p, frame),
            None => Ok(Mat4::IDENTITY),
        }
    }

    /// The effective field of view of a camera (05 §2.9): the static value, or the `fov` channel in dynamic mode.
    pub fn fov(&mut self, id: &Id, block: &CameraBlock, frame: f64) -> Result<f64, EvalError<E>> {
        if block.fov_mode == FovMode::Static {
            return Ok(block.fov);
        }
        let data = self.node(id)?;
        let (fc, _) = data.bar.cycle_frame(data.bar.local(frame));
        Ok(data.curve_at("fov", fc).unwrap_or(block.fov).clamp(1.0, 179.0))
    }

    /// A camera's view at a scene frame.
    pub fn camera(&mut self, id: &Id, frame: f64) -> Result<CameraView, EvalError<E>> {
        let doc = self.doc;
        let e = doc.element(id).ok_or_else(|| EvalError::NotFound(id.clone()))?;
        let block = e.camera().as_ref().ok_or_else(|| EvalError::NotFound(id.clone()))?;
        let world = self.world(id, frame)?;
        let fov = self.fov(id, block, frame)?;
        let p = doc.project();
        Ok(CameraView::new(&world, fov, f64::from(*p.camera_width()), f64::from(*p.camera_height())))
    }
}

/// Test hooks (never in products): the node evaluations `(node, frame)` of the process between [`hooks::start`] and
/// [`hooks::take`], so a test can prove that a query evaluates each node once per frame (C3.3 round 1). Off unless
/// started, so other tests record nothing.
#[cfg(feature = "test-hooks")]
pub mod hooks {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use tt_model::Id;

    static ON: AtomicBool = AtomicBool::new(false);
    static EVALUATIONS: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

    pub(crate) fn record(id: &Id, frame: f64) {
        if ON.load(Ordering::Acquire) {
            EVALUATIONS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push((id.as_str().to_owned(), frame.to_bits()));
        }
    }

    /// Starts recording (and clears what was recorded).
    pub fn start() {
        EVALUATIONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
        ON.store(true, Ordering::Release);
    }

    /// Stops recording and takes the evaluations: `(node ID, frame)`, in order.
    pub fn take() -> Vec<(String, f64)> {
        ON.store(false, Ordering::Release);
        std::mem::take(&mut *EVALUATIONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
            .into_iter()
            .map(|(id, f)| (id, f64::from_bits(f)))
            .collect()
    }
}

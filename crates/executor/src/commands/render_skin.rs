//! Renders and exports deform skin elements (05 §13.3; design note 11 §4.3; M6 C6.3a step 3). An element in a
//! skeleton's skin group, deformable, under a skeleton with deformation on, is drawn deformed: its drawing's items are
//! built in drawing units as for any element, then every point is taken into the skeleton's rest space, deformed by
//! `tt_anim::skin` (one implementation, shared with `anim.skeleton.deform.get`), and drawn on the skeleton's plane.
//!
//! - **Vector geometry** (05 §13.3 step 5): every segment, straight or cubic (a straight one is a degenerate Bézier, so
//!   a straight edge bends with the skin), is sampled by the skeleton's vector quality and each sample deformed.
//! - **Bitmaps** (step 5): an image paint is triangulated on the quality's regular grid over the image, each triangle
//!   filled with the image under the affine map its three deformed corners fix (a textured mesh).
//! - **Gradients and textures on vector shapes** follow the element rigidly (their unit square through the element's
//!   placement at rest); only their geometry deforms. Design note 11 §4.3 states this.
//! - A stroke's width scales with the element's placement in the skeleton, not with the deformation.

use std::collections::BTreeMap;
use std::sync::Arc;

use tt_anim::eval::Evaluator;
use tt_anim::matrix::Mat4;
use tt_anim::skin::{self, SkinBone};
use tt_model::Id;
use tt_model::document::Document;
use tt_model::entities::element::{ElementType, ParamSlot};
use tt_registry::CommandError;
use tt_render::{El, Item, Paint};
use tt_vector::geom::{Affine, P, Rect};

use super::anim_common::eval_error;
use super::render_list::{DU_PER_FIELD, plane_to_pixel};

/// A skeleton's pose at a frame, as its skin is drawn.
#[derive(Debug)]
pub(crate) struct SkinPose {
    bones: Vec<SkinBone>,
    /// The bones prepared for the weights (05 §13.3 steps 2-3), once per pose.
    prepared: skin::Prepared,
    /// D_i per bone (05 §13.3 step 1), as the plane's affine maps.
    d: Vec<[f64; 6]>,
    /// Samples per segment (step 5).
    samples: usize,
    /// Grid divisions of a bitmap's larger side (step 5).
    divisions: usize,
    /// The skeleton's vector quality (TTSK's header).
    quality: tt_model::entities::element::VectorQuality,
    /// What the weights depend on (design note 11 §4.2): the skeleton and its bones' rest frames and zones. Two poses
    /// with the same signature share the weights cache.
    signature: u64,
}

/// The weights cache (design note 11 §4.2): weights depend on the rest values and the zones only, so a pose change
/// reuses them and only the sum Σ w_i · D_i · p runs per frame. Kept per thread (the document thread draws), keyed by
/// the pose's signature and the point's rest place (its exact bits), for the few most recent signatures, each bounded.
const CACHED_SIGNATURES: usize = 4;
/// Points kept per signature; past it the signature's points are dropped and gathered again.
const CACHED_POINTS: usize = 1 << 20;
/// Weight pairs kept per signature, likewise (design note 12 §9: 16 MiB a signature).
const CACHED_PAIRS: usize = 1 << 20;

/// A point's non-zero weights, (bone index, weight), the bones increasing (`docs/canvas-format.md` §18.3's lists in
/// `f64`; design note 12 §9: no table of every bone's weight is kept).
type Weights = std::rc::Rc<[(u32, f64)]>;
/// One signature's cached weights, by rest place, and the pairs they hold (bounded by [`CACHED_PAIRS`], as the points
/// are by [`CACHED_POINTS`]).
type PointWeights = (std::collections::HashMap<[u64; 2], Weights, PointHash>, usize);

/// The non-zero weights of `dense` as pairs (exact: no threshold).
fn pairs_of(dense: &[f64]) -> Weights {
    dense
        .iter()
        .enumerate()
        .filter(|(_, w)| **w != 0.0)
        .map(|(b, w)| (u32::try_from(b).unwrap_or(u32::MAX), *w))
        .collect()
}

/// A fast hash for a point's two coordinate bits (the default SipHash dominated a frame's deformation, plan §12): a
/// multiplicative mix. The keys are a document's own geometry, not an adversary's input.
#[derive(Debug, Clone, Copy, Default)]
struct PointHash;

impl std::hash::BuildHasher for PointHash {
    type Hasher = PointHasher;
    fn build_hasher(&self) -> PointHasher {
        PointHasher(0)
    }
}

/// See [`PointHash`].
#[derive(Debug, Clone, Copy)]
struct PointHasher(u64);

impl std::hash::Hasher for PointHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(*b)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
}

thread_local! {
    static WEIGHTS: std::cell::RefCell<Vec<(u64, PointWeights)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The rest signature of a skeleton's bones.
fn signature(skeleton: &Id, bones: &[SkinBone]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    skeleton.as_str().hash(&mut h);
    for b in bones {
        for v in [b.rest.root[0], b.rest.root[1], b.rest.direction, b.rest.length] {
            v.to_bits().hash(&mut h);
        }
        match &b.influence {
            skin::Influence::Infinite => 0u8.hash(&mut h),
            skin::Influence::Elliptical { length_radius, width_radius } => {
                1u8.hash(&mut h);
                length_radius.to_bits().hash(&mut h);
                width_radius.to_bits().hash(&mut h);
            }
            skin::Influence::Region(poly) => {
                2u8.hash(&mut h);
                for q in poly {
                    q[0].to_bits().hash(&mut h);
                    q[1].to_bits().hash(&mut h);
                }
            }
        }
    }
    h.finish()
}

/// The weights at rest place `f` under pose `pose`, from the cache or computed (and kept).
fn cached_weights(pose: &SkinPose, f: [f64; 2]) -> Weights {
    let key = [f[0].to_bits(), f[1].to_bits()];
    let hit = WEIGHTS
        .with(|w| w.borrow().iter().find(|(s, _)| *s == pose.signature).and_then(|(_, (m, _))| m.get(&key).cloned()));
    if let Some(w) = hit {
        return w;
    }
    let computed = pairs_of(&pose.prepared.weights(f));
    WEIGHTS.with(|w| {
        let mut all = w.borrow_mut();
        let at = match all.iter().position(|(s, _)| *s == pose.signature) {
            Some(i) => i,
            None => {
                if all.len() >= CACHED_SIGNATURES {
                    all.remove(0);
                }
                all.push((pose.signature, (std::collections::HashMap::with_hasher(PointHash), 0)));
                all.len() - 1
            }
        };
        let (map, pairs) = &mut all[at].1;
        if map.len() >= CACHED_POINTS || *pairs + computed.len() > CACHED_PAIRS {
            map.clear();
            *pairs = 0;
        }
        *pairs += computed.len();
        map.insert(key, computed.clone());
    });
    computed
}

/// Where a deformed element is drawn.
#[derive(Debug, Clone)]
pub(crate) struct SkinPlacement {
    /// The skeleton.
    pub skeleton: Id,
    /// The skeleton's plane: its drawing units → output pixels.
    pub to_pixel: Affine,
    /// The skeleton's world matrix, the Shakes above it included.
    plane: Mat4,
    /// The element's fields → the skeleton's (W_skeleton^-1 · W_element).
    to_skeleton: Mat4,
    pose: Arc<SkinPose>,
    /// The colours' key: the palette stamp, the scene's styles in it (the paints a render resolves, the gradient stops a
    /// payload carries).
    palette: u64,
}

/// Whether colour `colour`'s swatch follows bone deformation (03 §7.5: "On: when a drawing is deformed by bones, the fill
/// warps with the deformed geometry. Off: the fill keeps its undeformed mapping"). Only gradient and texture fills ask;
/// a colour no palette holds counts as deformable (the fill follows the skin, TTSK 1.0's meaning).
pub(crate) fn swatch_deformable(doc: &Document, colour: &str) -> bool {
    doc.palettes()
        .flat_map(|p| p.swatches().iter())
        .find(|s| s.colour_id().as_str() == colour)
        .is_none_or(|s| *s.deformable())
}

/// The skeleton whose skin group holds `id` (its parent row, or an ancestor's), if any.
fn skin_skeleton(doc: &Document, parents: &BTreeMap<Id, Option<Id>>, id: &Id) -> Option<Id> {
    let mut at = parents.get(id).cloned().flatten();
    while let Some(p) = at {
        let e = doc.element(&p)?;
        if *e.element_type() == ElementType::EffectParameter && *e.slot() == Some(ParamSlot::Skin) {
            let s = parents.get(&p).cloned().flatten()?;
            return doc.element(&s).is_some_and(|k| *k.element_type() == ElementType::Skeleton).then_some(s);
        }
        at = parents.get(&p).cloned().flatten();
    }
    None
}

/// What a render list's skin placements read: the scene's parents and the skeletons' poses, computed once per skeleton.
pub(crate) struct Skins<'a> {
    doc: &'a Document,
    parents: BTreeMap<Id, Option<Id>>,
    poses: BTreeMap<Id, Arc<SkinPose>>,
    scene: &'a tt_model::entities::scene::Scene,
    /// The colours' key ([`SkinPlacement`]), computed with the first placement.
    palette: Option<u64>,
    /// How far the Shakes above a skeleton move it at the frame (scene fields; M7 C7.2a); none for the others.
    shifts: BTreeMap<Id, [f64; 3]>,
}

impl<'a> Skins<'a> {
    /// For scene `scene`.
    pub(crate) fn new(doc: &'a Document, scene: &'a tt_model::entities::scene::Scene) -> Self {
        Self {
            doc,
            parents: tt_anim::hierarchy::parents(scene.tree()),
            poses: BTreeMap::new(),
            scene,
            palette: None,
            shifts: BTreeMap::new(),
        }
    }

    /// Skeleton `id` is moved by `d` (scene fields) at the frame: told before its skin's elements are placed.
    pub(crate) fn shift(&mut self, id: &Id, d: [f64; 3]) {
        if d != [0.0; 3] {
            self.shifts.insert(id.clone(), d);
        }
    }

    /// The palette stamp in the scene's styles.
    fn palette(&mut self) -> u64 {
        let (doc, scene) = (self.doc, self.scene);
        *self.palette.get_or_insert_with(|| {
            crate::canvas::palette_stamp(doc, &super::colour_model::styles_in(doc, Some(scene.id())))
        })
    }

    /// The placement of element `id` (world `world`) if it is drawn deformed at `frame` through `view`: in a skin
    /// group, deformable, its skeleton's deformation on (05 §13.3 step 6).
    pub(crate) fn placement(
        &mut self,
        ev: &mut Evaluator<'_, CommandError>,
        view: &tt_anim::camera::CameraView,
        id: &Id,
        world: &Mat4,
        frame: f64,
    ) -> Result<Option<SkinPlacement>, CommandError> {
        let doc = self.doc;
        let (parents, poses) = (&self.parents, &mut self.poses);
        let Some(e) = doc.element(id) else { return Ok(None) };
        if !*e.deformable() {
            return Ok(None);
        }
        let Some(skeleton) = skin_skeleton(doc, parents, id) else { return Ok(None) };
        let Some(block) = doc.element(&skeleton).and_then(|s| *s.skeleton()) else { return Ok(None) };
        if !block.deformation_enabled {
            return Ok(None);
        }
        let ws = ev.world(&skeleton, frame).map_err(eval_error)?;
        let ws = super::render_list::moved_by(&ws, self.shifts.get(&skeleton).copied().unwrap_or_default());
        let (Some(inv), Some(to_pixel)) = (ws.inverse(), plane_to_pixel(view, &ws)) else { return Ok(None) };
        let pose = match poses.get(&skeleton) {
            Some(p) => p.clone(),
            None => {
                let bones: Vec<SkinBone> =
                    super::anim_bone::skin_bones(doc, ev, &skeleton, frame)?.into_iter().map(|(_, b)| b).collect();
                if bones.is_empty() {
                    return Ok(None);
                }
                let d = bones.iter().map(|b| skin::affine2(&skin::deformation(&b.rest, &b.current))).collect();
                let p = Arc::new(SkinPose {
                    signature: signature(&skeleton, &bones),
                    prepared: skin::Prepared::new(&bones),
                    bones,
                    d,
                    samples: skin::bezier_samples(block.vector_quality),
                    divisions: skin::grid_divisions(block.vector_quality),
                    quality: block.vector_quality,
                });
                poses.insert(skeleton.clone(), p.clone());
                p
            }
        };
        let palette = self.palette();
        Ok(Some(SkinPlacement { skeleton, to_pixel, plane: ws, to_skeleton: inv.mul(world), pose, palette }))
    }
}

impl SkinPlacement {
    /// The same deformed element with the scene mapped by `map` (a Drop Shadow's copy, 06 §3.4); `None` at or behind
    /// the near plane.
    pub(crate) fn moved(&self, view: &tt_anim::camera::CameraView, map: &Mat4) -> Option<Self> {
        let plane = map.mul(&self.plane);
        Some(Self { to_pixel: plane_to_pixel(view, &plane)?, plane, ..self.clone() })
    }

    /// Where the plane it is drawn in has its origin, scene fields.
    pub(crate) fn origin(&self) -> [f64; 3] {
        self.plane.translation()
    }

    /// A point of the element's drawing (drawing units) deformed, in the skeleton's drawing units.
    fn point(&self, p: P) -> P {
        let f = self.to_skeleton.apply([p.x / DU_PER_FIELD, p.y / DU_PER_FIELD, 0.0]);
        let w = cached_weights(&self.pose, [f[0], f[1]]);
        let q = skin::deform2_pairs([f[0], f[1]], w.iter().copied(), &self.pose.d);
        P::new(q[0] * DU_PER_FIELD, q[1] * DU_PER_FIELD)
    }

    /// The point of the element's drawing (drawing units) that output pixel `pixel` shows undeformed: where a paint that
    /// does not follow the bones is read (03 §7.5).
    pub(crate) fn fixed_of_pixel(&self, pixel: P) -> P {
        let invert = crate::commands::render::invert;
        Affine(invert(self.rest_affine().0)).apply(Affine(invert(self.to_pixel.0)).apply(pixel))
    }

    /// The point of the element's drawing (drawing units) whose deformed place is output pixel `pixel`, for a hit test
    /// on the deformed skin (one answer with the render): from the undeformed placement, Newton steps until the residual
    /// is under 1e-6 drawing unit (at most 32). `None` when it does not settle (a fold where the map is singular).
    pub(crate) fn rest_of_pixel(&self, pixel: P) -> Option<P> {
        let target = Affine(crate::commands::render::invert(self.to_pixel.0)).apply(pixel);
        let back = Affine(crate::commands::render::invert(self.rest_affine().0));
        let mut q = back.apply(target);
        // Newton's method on the deformation, its Jacobian by finite differences (the weights vary with the point, so
        // the map is not affine; the undeformed placement alone overshoots a stretched bone).
        let h = 1e-3;
        for _ in 0..32 {
            let at = self.point(q);
            let (rx, ry) = (target.x - at.x, target.y - at.y);
            if rx.hypot(ry) < 1e-6 {
                return Some(q);
            }
            let ax = self.point(P::new(q.x + h, q.y));
            let ay = self.point(P::new(q.x, q.y + h));
            let (a, c) = ((ax.x - at.x) / h, (ay.x - at.x) / h);
            let (b, d) = ((ax.y - at.y) / h, (ay.y - at.y) / h);
            let det = a * d - b * c;
            if !det.is_finite() || det.abs() < 1e-12 {
                return None;
            }
            q = P::new(q.x + (d * rx - c * ry) / det, q.y + (a * ry - b * rx) / det);
        }
        None
    }

    /// The element's drawing units → the skeleton's, undeformed (the rest placement).
    fn rest_affine(&self) -> Affine {
        let m = &self.to_skeleton.0;
        Affine([m[0], m[4], m[1], m[5], m[3] * DU_PER_FIELD, m[7] * DU_PER_FIELD])
    }

    /// The box of a rectangle (the element's drawing units) deformed, in output pixels: its edges sampled at the
    /// quality's rate.
    pub(crate) fn pixel_box(&self, r: &Rect) -> Rect {
        let n = self.pose.samples.max(1);
        let corners =
            [P::new(r.min_x, r.min_y), P::new(r.max_x, r.min_y), P::new(r.max_x, r.max_y), P::new(r.min_x, r.max_y)];
        let mut out: Option<Rect> = None;
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            for k in 0..n {
                let t = k as f64 / n as f64;
                let q = self.to_pixel.apply(self.point(P::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)));
                out = Some(match out {
                    Some(o) => o.with(q),
                    None => Rect::of(q),
                });
            }
        }
        out.unwrap_or(*r)
    }

    /// The work units of deformed `items`: their points times the bones, an eighth of a unit each.
    pub(crate) fn work(&self, items: &[Item]) -> usize {
        fn points(items: &[Item]) -> usize {
            items
                .iter()
                .map(|i| match i {
                    Item::Fill { path, .. } | Item::Stroke { path, .. } => path.len(),
                    Item::Layer { items, .. } => points(items),
                    Item::Mosaic { clip, tiles } => clip.len() + points(tiles),
                })
                .sum()
        }
        points(items).saturating_mul(self.pose.bones.len().max(1)) / 8
    }

    /// A path's subpaths sampled by the quality, undeformed, in the element's drawing units after `acc`: each a polyline
    /// with its closed flag.
    fn sampled(&self, path: &[El], acc: &Affine) -> Vec<(Vec<P>, bool)> {
        let n = self.pose.samples.max(1);
        let at = |x: f64, y: f64| acc.apply(P::new(x, y));
        let mut out: Vec<(Vec<P>, bool)> = Vec::new();
        let mut cur = P::new(0.0, 0.0);
        for el in path {
            match *el {
                El::MoveTo(x, y) => {
                    cur = at(x, y);
                    out.push((vec![cur], false));
                }
                El::LineTo(x, y) => {
                    let b = at(x, y);
                    if let Some((line, _)) = out.last_mut() {
                        line.extend((1..=n).map(|k| {
                            let t = k as f64 / n as f64;
                            P::new(cur.x + (b.x - cur.x) * t, cur.y + (b.y - cur.y) * t)
                        }));
                    }
                    cur = b;
                }
                El::CubicTo(x1, y1, x2, y2, x, y) => {
                    let (c1, c2, b) = (at(x1, y1), at(x2, y2), at(x, y));
                    if let Some((line, _)) = out.last_mut() {
                        line.extend(
                            skin::sample_cubic([cur.x, cur.y], [c1.x, c1.y], [c2.x, c2.y], [b.x, b.y], n)
                                .into_iter()
                                .map(|q| P::new(q[0], q[1])),
                        );
                    }
                    cur = b;
                }
                El::Close => {
                    if let Some((line, closed)) = out.last_mut() {
                        *closed = true;
                        if let Some(&first) = line.first() {
                            cur = first;
                        }
                    }
                }
            }
        }
        out
    }

    /// A stroke's outline pieces (round caps and joins at the quality's rate) with every point through `map`, each piece
    /// counter-clockwise after the map so a fold cannot cancel the non-zero union.
    fn pieces(&self, path: &[El], w: f64, acc: &Affine, cell: f64, map: impl Fn(P) -> P) -> Vec<Vec<P>> {
        if !(w.is_finite() && w > 0.0) {
            return Vec::new();
        }
        // A round part's chord error for a quarter circle in `samples` chords: r (1 − cos(90° ÷ samples)).
        let n = self.pose.samples.max(1);
        let tol = (w / 2.0) * (1.0 - tt_anim::num::cos_deg(90.0 / n as f64));
        let mut out = Vec::new();
        for (line, closed) in self.sampled(path, acc) {
            let line = self.on_grid(line, closed, cell);
            for piece in tt_render::canvas::stroke_outline(&line, closed, w, tol.max(1e-9)) {
                let mut q: Vec<P> = piece.into_iter().map(&map).collect();
                if tt_vector::geom::signed_area(&q) < 0.0 {
                    q.reverse();
                }
                if q.len() >= 3 {
                    out.push(q);
                }
            }
        }
        out
    }

    /// A sampled line of a path (drawing units) with a point added wherever its rest place crosses a line of the skin's
    /// fill grid (`cell`; design note 12 §13), a closed one with its closing segment sampled as a fill's ring is: a
    /// stroke's centre line and the outline then pass through the deformed points a fill's edge has. The rest map is
    /// affine, so a crossing's parameter along the rest segment places it on the drawing's. No grid: the line as is.
    fn on_grid(&self, line: Vec<P>, closed: bool, cell: f64) -> Vec<P> {
        if !(cell.is_finite() && cell > 0.0) {
            return line;
        }
        let line = with_closing_samples(line, closed, self.pose.samples.max(1));
        let next = line.iter().skip(1).chain(line.first().filter(|_| closed));
        let mut out: Vec<P> = Vec::with_capacity(line.len() * 2);
        let mut cuts: Vec<f64> = Vec::new();
        for (&a, &b) in line.iter().zip(next) {
            push_new(&mut out, a);
            let (ra, rb) = (self.rest_point(a), self.rest_point(b));
            cuts.clear();
            for (lo, hi) in [(ra.x, rb.x), (ra.y, rb.y)] {
                let (min, max) = (lo.min(hi), lo.max(hi));
                if max.partial_cmp(&min) != Some(std::cmp::Ordering::Greater) {
                    continue;
                }
                let (k0, k1) = ((min / cell).floor() as i64 + 1, (max / cell).ceil() as i64 - 1);
                if k1.saturating_sub(k0) > MAX_GRID_CELLS {
                    continue;
                }
                for m in k0..=k1 {
                    let v = m as f64 * cell;
                    if v > min && v < max {
                        cuts.push((v - lo) / (hi - lo));
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            for &t in &cuts {
                push_new(&mut out, P::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
            }
        }
        if !closed && let Some(&last) = line.last() {
            push_new(&mut out, last);
        }
        out
    }

    /// A point of the element's drawing (drawing units) in the skeleton's rest space, undeformed (its drawing units).
    fn rest_point(&self, p: P) -> P {
        let f = self.to_skeleton.apply([p.x / DU_PER_FIELD, p.y / DU_PER_FIELD, 0.0]);
        P::new(f[0] * DU_PER_FIELD, f[1] * DU_PER_FIELD)
    }

    /// The TTSK payload's key (design note 12 §3) for `element` showing `drawing` at `rev`: what the payload depends on
    /// (the drawing and its revision, the element's rest placement in the skeleton, the pose's rest signature, the
    /// quality), and nothing of the pose.
    pub(crate) fn stamp(&self, element: &Id, drawing: &Id, rev: u64) -> [u8; 8] {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        element.as_str().hash(&mut h);
        drawing.as_str().hash(&mut h);
        rev.hash(&mut h);
        for v in self.to_skeleton.0 {
            v.to_bits().hash(&mut h);
        }
        self.pose.signature.hash(&mut h);
        self.pose.samples.hash(&mut h);
        self.palette.hash(&mut h);
        h.finish().to_le_bytes()
    }

    /// The frame's D_i per bone in the skeleton's drawing units (form 1.9's `skeletons[].d`, §19.1): the pose's maps
    /// (fields) with their translation scaled to drawing units, in the payload's bone order.
    pub(crate) fn d_du(&self) -> Vec<[f64; 6]> {
        self.pose.d.iter().map(|m| [m[0], m[1], m[2], m[3], m[4] * DU_PER_FIELD, m[5] * DU_PER_FIELD]).collect()
    }

    /// The key of the skin's rest-space records ([`Self::records`]): the stamp's parts but the bones, which the records
    /// do not depend on (a rest or zone change keeps them; only the weights are computed again).
    pub(crate) fn parts_key(&self, element: &Id, drawing: &Id, rev: u64) -> [u8; 8] {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        element.as_str().hash(&mut h);
        drawing.as_str().hash(&mut h);
        rev.hash(&mut h);
        for v in self.to_skeleton.0 {
            v.to_bits().hash(&mut h);
        }
        self.pose.samples.hash(&mut h);
        self.pose.divisions.hash(&mut h);
        self.palette.hash(&mut h);
        h.finish().to_le_bytes()
    }

    /// The skin's records (TTSK 1.0, `docs/canvas-format.md` §18.2) from its drawing's walk items (drawing units) and
    /// their colour slots: fills as their sampled rings cut by the skin's fill grid ([`Self::grid_cell`]), strokes as
    /// their outline pieces (the stroke flag), bitmaps as one grid mesh in their slot, all in the skeleton's rest space,
    /// each item tessellated on its own (painter order kept). With them, each record's object tag, from the items' `tags`.
    pub(crate) fn records(&self, items: Vec<(Item, u16)>, tags: &[u16]) -> (Vec<tt_render::canvas::Record>, Vec<u16>) {
        let cell = self.grid_cell(items.iter().map(|(i, _)| i));
        let (mut out, mut own) = (Vec::new(), Vec::new());
        for (i, (item, slot)) in items.into_iter().enumerate() {
            self.item_records(item, slot, &Affine::IDENTITY, cell, &mut out);
            own.resize(out.len(), tags.get(i).copied().unwrap_or(0));
        }
        (out, own)
    }

    /// The side of the skin's fill grid in its rest space (the skeleton's drawing units; ruling F-138 item 1, design
    /// note 12 §13): the larger side of its fills' rest bounds over the quality's grid divisions, as a bitmap's grid
    /// (05 §13.3 step 5); 0 when it has no vector fill. A fill is tessellated cell by cell, so no rest triangle is wider
    /// than a cell: a triangle's sides stay straight under the deformation, and a long one would cut across a bend.
    pub(crate) fn grid_cell<'a>(&self, items: impl IntoIterator<Item = &'a Item>) -> f64 {
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for it in items {
            self.fill_bounds(it, &Affine::IDENTITY, &mut b);
        }
        let side = (b[2] - b[0]).max(b[3] - b[1]);
        if side.is_finite() && side > 0.0 { side / self.pose.divisions.max(1) as f64 } else { 0.0 }
    }

    /// Grows `b` (x0, y0, x1, y1) by the rest places of `item`'s vector fills' path points (control points included).
    fn fill_bounds(&self, item: &Item, acc: &Affine, b: &mut [f64; 4]) {
        match item {
            Item::Layer { transform, items } => {
                let inner = acc.then_after(&Affine(*transform));
                for i in items {
                    self.fill_bounds(i, &inner, b);
                }
            }
            Item::Mosaic { tiles, .. } => {
                for i in tiles {
                    self.fill_bounds(i, acc, b);
                }
            }
            Item::Fill { paint: Paint::Image { repeat: false, .. }, .. } | Item::Stroke { .. } => {}
            Item::Fill { path, .. } => {
                let mut add = |x: f64, y: f64| {
                    let q = self.rest_point(acc.apply(P::new(x, y)));
                    if q.x.is_finite() && q.y.is_finite() {
                        *b = [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)];
                    }
                };
                for el in path {
                    match *el {
                        El::MoveTo(x, y) | El::LineTo(x, y) => add(x, y),
                        El::CubicTo(x1, y1, x2, y2, x, y) => {
                            add(x1, y1);
                            add(x2, y2);
                            add(x, y);
                        }
                        El::Close => {}
                    }
                }
            }
        }
    }

    fn item_records(&self, item: Item, slot: u16, acc: &Affine, cell: f64, out: &mut Vec<tt_render::canvas::Record>) {
        use tt_render::canvas::{CanvasItem, Record, VERTEX_STROKE, tessellate_with};
        let mut tessellate = |items: Vec<Item>, stroke: bool| {
            let items: Vec<CanvasItem> =
                items.into_iter().map(|item| CanvasItem { item, slot, bitmap: None }).collect();
            for mut r in tessellate_with(&items, 0, true) {
                if let Record::Solid { vertices, indices } | Record::Gradient { vertices, indices, .. } = &mut r {
                    if stroke {
                        for v in vertices.iter_mut() {
                            v.flags |= VERTEX_STROKE;
                        }
                    } else {
                        // A fill's cells share their corners and crossings (put at the same places exactly): one
                        // vertex each, as the export's geometry has (design note 12 §13).
                        share_equal_vertices(vertices, indices);
                    }
                }
                out.push(r);
            }
        };
        match item {
            Item::Layer { transform, items } => {
                let inner = acc.then_after(&Affine(transform));
                for i in items {
                    self.item_records(i, slot, &inner, cell, out);
                }
            }
            Item::Mosaic { tiles, .. } => {
                for i in tiles {
                    self.item_records(i, slot, acc, cell, out);
                }
            }
            Item::Fill { paint: Paint::Image { width, height, unit_to_pixel, repeat: false, .. }, .. } => {
                out.push(self.grid_record(width, height, &acc.then_after(&Affine(unit_to_pixel)), slot));
            }
            Item::Fill { path, rule, paint } => {
                // The payload's rings sample an explicit close as the render does (one geometry, ruling F-118 item 3).
                let n = self.pose.samples.max(1);
                let rings: Vec<Vec<P>> = self
                    .sampled(&path, acc)
                    .into_iter()
                    .map(|(line, closed)| {
                        with_closing_samples(line, closed, n).into_iter().map(|p| self.rest_point(p)).collect()
                    })
                    .collect();
                // Cut by the skin's grid (F-138 item 1): each cell tessellated on its own, as the geometry's are.
                let paint = self.paint(paint, acc);
                let cells: Vec<Item> = grid_cells(&rings, cell)
                    .into_iter()
                    .map(rings_path)
                    .filter(|path| !path.is_empty())
                    .map(|path| Item::Fill { path, rule, paint: paint.clone() })
                    .collect();
                if !cells.is_empty() {
                    tessellate(cells, false);
                }
            }
            Item::Stroke { path, width, paint } => {
                let w = width * acc.det().abs().sqrt();
                let path = rings_path(self.pieces(&path, w, acc, cell, |p| self.rest_point(p)));
                if !path.is_empty() {
                    tessellate(
                        vec![Item::Fill { path, rule: tt_render::Rule::NonZero, paint: self.paint(paint, acc) }],
                        true,
                    );
                }
            }
        }
    }

    /// A bitmap as one grid mesh (§18.2): the quality's grid over the image (`unit` takes its unit square to the
    /// element's drawing units), vertices row by row from the image's top-left in the rest space, two triangles per cell.
    fn grid_record(&self, width: u16, height: u16, unit: &Affine, slot: u16) -> tt_render::canvas::Record {
        let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
        let (cols, rows, v) = skin::grid([0.0, 0.0], w, h, self.pose.divisions);
        let vertices = v
            .iter()
            .map(|q| {
                let r = self.rest_point(unit.apply(P::new(q[0] / w, q[1] / h)));
                tt_render::canvas::Vertex { x: r.x as f32, y: r.y as f32, slot, flags: 0 }
            })
            .collect();
        let at = |r: usize, c: usize| u32::try_from(r * (cols + 1) + c).unwrap_or(u32::MAX);
        let mut indices = Vec::with_capacity(cols * rows * 6);
        for r in 0..rows {
            for c in 0..cols {
                let (a, b, cc, d) = (at(r, c), at(r, c + 1), at(r + 1, c + 1), at(r + 1, c));
                indices.extend([a, b, cc, a, cc, d]);
            }
        }
        tt_render::canvas::Record::Solid { vertices, indices }
    }

    /// Each vertex's non-zero weights (05 §13.3 steps 2 and 3) at its rest place, added to `into` (TTSK 2.0's lists,
    /// `docs/canvas-format.md` §18.3): a vertex's `B` weights are computed and dropped before the next vertex's.
    ///
    /// # Errors
    /// The pairs the next vertex would take `into` to, past [`tt_render::skin::MAX_WEIGHTS`] (§18.6): it stops there.
    pub(crate) fn weights_of(
        &self,
        positions: &[[f32; 2]],
        into: &mut tt_render::skin::SkinWeights,
    ) -> Result<(), usize> {
        for q in positions {
            let f = [f64::from(q[0]) / DU_PER_FIELD, f64::from(q[1]) / DU_PER_FIELD];
            into.push_vertex(&self.pose.prepared.weights(f), tt_render::skin::MAX_WEIGHTS)?;
        }
        Ok(())
    }

    /// About how many points the rest tessellation samples (design note 12 §12): each path element times the quality's
    /// samples, a stroke's twice (its two sides), a bitmap's grid. With [`Self::cell_estimate`], decides whether a
    /// skin's records are built on the calling thread or in its job.
    pub(crate) fn sample_estimate(&self, items: &[(Item, u16)]) -> usize {
        fn count(item: &Item, n: usize, grid: usize) -> usize {
            match item {
                Item::Layer { items, .. } | Item::Mosaic { tiles: items, .. } => {
                    items.iter().map(|i| count(i, n, grid)).fold(0, usize::saturating_add)
                }
                Item::Fill { paint: Paint::Image { repeat: false, .. }, .. } => grid,
                Item::Fill { path, .. } => path.len().saturating_mul(n),
                Item::Stroke { path, .. } => path.len().saturating_mul(n).saturating_mul(2),
            }
        }
        let n = self.pose.samples.max(1);
        let side = self.pose.divisions.saturating_add(1);
        let grid = side.saturating_mul(side);
        items.iter().map(|(i, _)| count(i, n, grid)).fold(0, usize::saturating_add)
    }

    /// About how many grid cells the skin's vector fills are cut into (design note 12 §13): for each fill, the cells its
    /// rest bounds cover. Each cell is tessellated on its own, so this grows linearly, unlike a dense path's samples.
    pub(crate) fn cell_estimate(&self, items: &[(Item, u16)]) -> usize {
        let cell = self.grid_cell(items.iter().map(|(i, _)| i));
        if !(cell.is_finite() && cell > 0.0) {
            return 0;
        }
        items.iter().map(|(i, _)| self.fill_cells(i, &Affine::IDENTITY, cell)).fold(0, usize::saturating_add)
    }

    fn fill_cells(&self, item: &Item, acc: &Affine, cell: f64) -> usize {
        match item {
            Item::Layer { transform, items } => {
                let inner = acc.then_after(&Affine(*transform));
                items.iter().map(|i| self.fill_cells(i, &inner, cell)).fold(0, usize::saturating_add)
            }
            Item::Mosaic { tiles, .. } => {
                tiles.iter().map(|i| self.fill_cells(i, acc, cell)).fold(0, usize::saturating_add)
            }
            Item::Fill { paint: Paint::Image { repeat: false, .. }, .. } | Item::Stroke { .. } => 0,
            Item::Fill { .. } => {
                let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                self.fill_bounds(item, acc, &mut b);
                let span = |lo: f64, hi: f64| {
                    let k = (hi / cell).ceil() - (lo / cell).floor();
                    if k.is_finite() && k >= 1.0 { (k.min(MAX_GRID_CELLS as f64)) as usize } else { 1 }
                };
                span(b[0], b[2]).saturating_mul(span(b[1], b[3])).min(MAX_GRID_CELLS as usize)
            }
        }
    }

    /// The key of a skin's deformed outline (`docs/canvas-format.md` §19.7): its payload's stamp and the frame's D_i.
    pub(crate) fn pose_key(&self, stamp: &[u8; 8]) -> [u8; 8] {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        stamp.hash(&mut h);
        for m in &self.pose.d {
            for v in m {
                v.to_bits().hash(&mut h);
            }
        }
        h.finish().to_le_bytes()
    }

    /// The outline-only form of a skin's walk items, deformed (§19.7; design note 12 §11): planar (even-odd) fills left
    /// out, as the outline form leaves them; every other path sampled at the quality, each point moved by its weights,
    /// in the skeleton's drawing units, stroked `width` wide (those units).
    pub(crate) fn deformed_outline(&self, items: Vec<(Item, u16)>, width: f64) -> Vec<(Item, u16)> {
        let mut out = Vec::new();
        // On the skin's fill grid, as its fills' edges are (design note 12 §13).
        let cell = self.grid_cell(items.iter().map(|(i, _)| i));
        for (item, slot) in items {
            self.outline_item(item, slot, &Affine::IDENTITY, width, cell, &mut out);
        }
        out
    }

    fn outline_item(&self, item: Item, slot: u16, acc: &Affine, width: f64, cell: f64, out: &mut Vec<(Item, u16)>) {
        match item {
            Item::Layer { transform, items } => {
                let inner = acc.then_after(&Affine(transform));
                for i in items {
                    self.outline_item(i, slot, &inner, width, cell, out);
                }
            }
            Item::Mosaic { tiles, .. } => {
                for i in tiles {
                    self.outline_item(i, slot, acc, width, cell, out);
                }
            }
            Item::Fill { rule: tt_render::Rule::EvenOdd, .. } => {}
            Item::Fill { path, paint, .. } | Item::Stroke { path, paint, .. } => {
                let mut els = Vec::new();
                for (line, closed) in self.sampled(&path, acc) {
                    let mut pts = self.on_grid(line, closed, cell).into_iter().map(|p| self.point(p));
                    let Some(first) = pts.next() else { continue };
                    els.push(El::MoveTo(first.x, first.y));
                    els.extend(pts.map(|q| El::LineTo(q.x, q.y)));
                    if closed {
                        els.push(El::Close);
                    }
                }
                if !els.is_empty() {
                    out.push((Item::Stroke { path: els, width, paint: self.paint(paint, acc) }, slot));
                }
            }
        }
    }

    /// The bones of the pose.
    pub(crate) fn bone_count(&self) -> usize {
        self.pose.bones.len()
    }

    /// The quality's TTSK code: 0 low, 1 medium, 2 high, 3 highest.
    pub(crate) fn quality_code(&self) -> u8 {
        use tt_model::entities::element::VectorQuality;
        match self.pose.quality {
            VectorQuality::Low => 0,
            VectorQuality::Medium => 1,
            VectorQuality::High => 2,
            VectorQuality::Highest => 3,
        }
    }

    /// A paint's unit square through the element's rest placement (gradients and textures follow rigidly).
    fn paint(&self, paint: Paint, acc: &Affine) -> Paint {
        let rest = self.rest_affine().then_after(acc);
        let map = |u: [f64; 6]| rest.then_after(&Affine(u)).0;
        match paint {
            Paint::Solid(c) => Paint::Solid(c),
            Paint::Linear { stops, unit_to_pixel } => Paint::Linear { stops, unit_to_pixel: map(unit_to_pixel) },
            Paint::Radial { stops, unit_to_pixel } => Paint::Radial { stops, unit_to_pixel: map(unit_to_pixel) },
            Paint::Image { rgba, width, height, unit_to_pixel, repeat } => {
                Paint::Image { rgba, width, height, unit_to_pixel: map(unit_to_pixel), repeat }
            }
        }
    }
}

/// A skin's discretised geometry in rest space with each point's weights (design note 11 §4.2: computed once per key, the
/// payload's stamp, which a pose change keeps). A frame only sums each point's weighted deformation.
#[derive(Debug)]
pub(crate) struct SkinGeometry {
    /// Rest places, skeleton-space fields.
    points: Vec<[f64; 2]>,
    /// Each point's non-zero weights (design note 12 §9): point `i`'s are `bones[start[i]..start[i + 1]]` and
    /// `values` alike.
    start: Vec<u32>,
    bones: Vec<u32>,
    values: Vec<f64>,
    /// The pairs it would hold, once past [`tt_render::skin::MAX_WEIGHTS`] (`docs/canvas-format.md` §18.6): its weights
    /// are dropped and no more are computed, and the skin is drawn undeformed.
    over: Option<usize>,
    items: Vec<GeoItem>,
}

impl SkinGeometry {
    /// The pairs it would hold, when past the bound (§18.6): then it is drawn undeformed.
    pub(crate) fn too_large(&self) -> Option<usize> {
        self.over
    }

    /// Adds point `f`'s weights: its non-zero ones, until the bound is passed.
    fn weigh(&mut self, w: &[f64]) {
        if self.over.is_some() {
            return;
        }
        for (b, v) in w.iter().enumerate() {
            if *v != 0.0 {
                self.bones.push(u32::try_from(b).unwrap_or(u32::MAX));
                self.values.push(*v);
            }
        }
        if self.values.len() > tt_render::skin::MAX_WEIGHTS {
            self.over = Some(self.values.len());
            self.bones = Vec::new();
            self.values = Vec::new();
            self.start = Vec::new();
            return;
        }
        self.start.push(u32::try_from(self.values.len()).unwrap_or(u32::MAX));
    }

    /// Point `i`'s pairs.
    fn pairs_of(&self, i: usize) -> impl Iterator<Item = (u32, f64)> + '_ {
        let (a, b) = match (self.start.get(i), self.start.get(i + 1)) {
            (Some(a), Some(b)) => (*a as usize, *b as usize),
            _ => (0, 0),
        };
        let bones = self.bones.get(a..b).unwrap_or(&[]);
        let values = self.values.get(a..b).unwrap_or(&[]);
        bones.iter().copied().zip(values.iter().copied())
    }
}

#[derive(Debug)]
enum GeoItem {
    /// A fill's rest-space triangles (point indices): its rings, sampled by the quality (explicitly closed rings with
    /// their closing segment), triangulated under the fill's rule. The fill is drawn as the non-zero union of its
    /// deformed triangles, each turned counter-clockwise again, so a region a sharp bend folds over itself is covered
    /// once (design note 12 §6), not cancelled as the deformed ring's own winding would. A gradient or texture fill
    /// whose swatch is deformable (03 §7.5, `warp`) draws each triangle under the map its deformed corners fix, so
    /// the fill warps with the skin.
    Fill { paint: Paint, tris: Vec<[usize; 3]>, warp: bool },
    /// A stroke's outline pieces (point indices), each turned counter-clockwise again after the deformation.
    Stroke { paint: Paint, pieces: Vec<Vec<usize>> },
    /// A bitmap's grid (05 §13.3 step 5): its vertices' unit coordinates and point indices, row by row.
    Mesh { rgba: Arc<Vec<u8>>, width: u16, height: u16, cols: usize, rows: usize, uv: Vec<[f64; 2]>, at: Vec<usize> },
}

/// A bitmap grid's parts, for [`SkinPlacement::mesh_items`].
#[derive(Clone, Copy)]
struct Grid<'a> {
    rgba: &'a Arc<Vec<u8>>,
    width: u16,
    height: u16,
    cols: usize,
    rows: usize,
    uv: &'a [[f64; 2]],
}

/// Skin geometries kept per thread (the document thread draws), by key.
const GEOMETRIES: usize = 8;

/// A kept geometry: its key, the drawing it was built from (revisions repeat across a reopen, C61A-R1S-04; the
/// drawing's allocation does not while it is held) and the geometry.
type KeptGeometry = ([u8; 8], std::sync::Weak<tt_model::entities::drawing::Drawing>, Arc<SkinGeometry>);

thread_local! {
    static GEOMETRY: std::cell::RefCell<Vec<KeptGeometry>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The kept geometry of `key` built from `drawing`, if any.
pub(crate) fn cached_geometry(
    key: &[u8; 8],
    drawing: &Arc<tt_model::entities::drawing::Drawing>,
) -> Option<Arc<SkinGeometry>> {
    GEOMETRY.with(|g| {
        g.borrow()
            .iter()
            .find(|(k, d, _)| k == key && std::ptr::eq(d.as_ptr(), Arc::as_ptr(drawing)))
            .map(|(_, _, v)| v.clone())
    })
}

/// Keeps `geometry` of `drawing` under `key` (the oldest dropped past [`GEOMETRIES`]).
pub(crate) fn keep_geometry(
    key: [u8; 8],
    drawing: &Arc<tt_model::entities::drawing::Drawing>,
    geometry: Arc<SkinGeometry>,
) {
    GEOMETRY.with(|g| {
        let mut all = g.borrow_mut();
        all.retain(|(k, _, _)| *k != key);
        if all.len() >= GEOMETRIES {
            all.remove(0);
        }
        all.push((key, Arc::downgrade(drawing), geometry));
    });
}

impl SkinPlacement {
    /// The skin's geometry from its drawing's walk items (drawing units): sampled, in rest space, each point weighed.
    /// `deformable` holds, item by item, whether its paint's swatch follows bone deformation (03 §7.5).
    pub(crate) fn geometry(&self, items: Vec<Item>, deformable: &[bool]) -> SkinGeometry {
        let mut g = SkinGeometry {
            points: Vec::new(),
            start: vec![0],
            bones: Vec::new(),
            values: Vec::new(),
            over: None,
            items: Vec::new(),
        };
        let cell = self.grid_cell(items.iter());
        self.geo_walk(items, &Affine::IDENTITY, &mut g, deformable, cell);
        g
    }

    /// A point already in the skeleton's rest space (fields) added to `g` with its weights.
    fn geo_add_rest(&self, g: &mut SkinGeometry, f: [f64; 2]) -> usize {
        g.points.push(f);
        if g.over.is_none() {
            g.weigh(&self.pose.prepared.weights(f));
        }
        g.points.len() - 1
    }

    /// A fill's rings triangulated in rest space cell by cell of the skin's grid (`cell`, [`Self::grid_cell`]), as point
    /// indices of `g`: a vertex the cut or the triangulation adds (a grid crossing or corner, where rings cross) is
    /// added to `g` once, shared by the cells that meet there.
    fn rest_triangles(
        &self,
        g: &mut SkinGeometry,
        rings: &[(Vec<usize>, bool)],
        rule: tt_render::Rule,
        cell: f64,
    ) -> Vec<[usize; 3]> {
        use tt_render::canvas::{CanvasItem, Record, tessellate_with};
        let du =
            |i: usize| g.points.get(i).map_or(P::new(0.0, 0.0), |q| P::new(q[0] * DU_PER_FIELD, q[1] * DU_PER_FIELD));
        let mut known: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
        let mut polys = Vec::new();
        for (ring, _) in rings {
            let poly: Vec<P> = ring.iter().map(|i| du(*i)).collect();
            for (i, q) in ring.iter().zip(&poly) {
                known.entry(((q.x as f32).to_bits(), (q.y as f32).to_bits())).or_insert(*i);
            }
            polys.push(poly);
        }
        let cells: Vec<CanvasItem> = grid_cells(&polys, cell)
            .into_iter()
            .map(rings_path)
            .filter(|path| !path.is_empty())
            .map(|path| CanvasItem {
                item: Item::Fill { path, rule, paint: Paint::Solid([0, 0, 0, 255]) },
                slot: 0,
                bitmap: None,
            })
            .collect();
        let mut out = Vec::new();
        for r in tessellate_with(&cells, 0, true) {
            let Record::Solid { vertices, indices } = r else { continue };
            let at: Vec<usize> = vertices
                .iter()
                .map(|v| {
                    *known.entry((v.x.to_bits(), v.y.to_bits())).or_insert_with(|| {
                        self.geo_add_rest(g, [f64::from(v.x) / DU_PER_FIELD, f64::from(v.y) / DU_PER_FIELD])
                    })
                })
                .collect();
            for &[x, y, z] in indices.as_chunks::<3>().0 {
                let k = |v: u32| at.get(v as usize).copied();
                if let (Some(a), Some(b), Some(c)) = (k(x), k(y), k(z)) {
                    out.push([a, b, c]);
                }
            }
        }
        out
    }

    /// A point of the element's drawing (drawing units) added to `g`: its rest place and its weights.
    fn geo_add(&self, g: &mut SkinGeometry, p: P) -> usize {
        let f = self.to_skeleton.apply([p.x / DU_PER_FIELD, p.y / DU_PER_FIELD, 0.0]);
        g.points.push([f[0], f[1]]);
        if g.over.is_none() {
            g.weigh(&self.pose.prepared.weights([f[0], f[1]]));
        }
        g.points.len() - 1
    }

    fn geo_walk(&self, items: Vec<Item>, acc: &Affine, g: &mut SkinGeometry, deformable: &[bool], cell: f64) {
        let n = self.pose.samples.max(1);
        for (k, it) in items.into_iter().enumerate() {
            let follows = deformable.get(k).copied().unwrap_or(false);
            match it {
                Item::Layer { transform, items } => {
                    self.geo_walk(items, &acc.then_after(&Affine(transform)), g, &[], cell);
                }
                Item::Mosaic { tiles, .. } => self.geo_walk(tiles, acc, g, &[], cell),
                Item::Fill { paint: Paint::Image { rgba, width, height, unit_to_pixel, repeat: false }, .. } => {
                    let unit = acc.then_after(&Affine(unit_to_pixel));
                    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
                    let (cols, rows, v) = skin::grid([0.0, 0.0], w, h, self.pose.divisions);
                    let uv: Vec<[f64; 2]> = v.iter().map(|q| [q[0] / w, q[1] / h]).collect();
                    let at = uv.iter().map(|q| self.geo_add(g, unit.apply(P::new(q[0], q[1])))).collect();
                    g.items.push(GeoItem::Mesh { rgba, width, height, cols, rows, uv, at });
                }
                Item::Fill { path, rule, paint } => {
                    let mut rings = Vec::new();
                    for (line, closed) in self.sampled(&path, acc) {
                        let idx: Vec<usize> =
                            with_closing_samples(line, closed, n).iter().map(|q| self.geo_add(g, *q)).collect();
                        rings.push((idx, closed));
                    }
                    let paint = self.paint(paint, acc);
                    let mapped = matches!(paint, Paint::Linear { .. } | Paint::Radial { .. } | Paint::Image { .. });
                    let tris = self.rest_triangles(g, &rings, rule, cell);
                    g.items.push(GeoItem::Fill { paint, tris, warp: follows && mapped });
                }
                Item::Stroke { path, width, paint } => {
                    let w = width * acc.det().abs().sqrt();
                    let pieces = self
                        .pieces(&path, w, acc, cell, |q| q)
                        .into_iter()
                        .map(|piece| piece.into_iter().map(|q| self.geo_add(g, q)).collect())
                        .collect();
                    let paint = self.paint(paint, acc);
                    g.items.push(GeoItem::Stroke { paint, pieces });
                }
            }
        }
    }

    /// The skin's items at this pose (the skeleton's drawing units): each point's Σ w_i · D_i · p (05 §13.3 step 4),
    /// each stroke piece counter-clockwise again, each bitmap triangle under the map its deformed corners fix.
    pub(crate) fn instantiate(&self, g: &SkinGeometry) -> Vec<Item> {
        let pts: Vec<P> = g
            .points
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let d = skin::deform2_pairs(*q, g.pairs_of(i), &self.pose.d);
                P::new(d[0] * DU_PER_FIELD, d[1] * DU_PER_FIELD)
            })
            .collect();
        let at = |i: usize| pts.get(i).copied().unwrap_or(P::new(0.0, 0.0));
        let mut out = Vec::with_capacity(g.items.len());
        for it in &g.items {
            match it {
                GeoItem::Fill { paint, tris, warp: true } => self.warped(g, paint, tris, &pts, &mut out),
                GeoItem::Fill { paint, tris, warp: false } => {
                    let rings: Vec<Vec<P>> = tris
                        .iter()
                        .map(|t| {
                            let mut q = vec![at(t[0]), at(t[1]), at(t[2])];
                            if tt_vector::geom::signed_area(&q) < 0.0 {
                                q.reverse();
                            }
                            q
                        })
                        .collect();
                    let path = rings_path(rings);
                    if !path.is_empty() {
                        out.push(Item::Fill { path, rule: tt_render::Rule::NonZero, paint: paint.clone() });
                    }
                }
                GeoItem::Stroke { paint, pieces } => {
                    let rings: Vec<Vec<P>> = pieces
                        .iter()
                        .map(|piece| {
                            let mut q: Vec<P> = piece.iter().map(|i| at(*i)).collect();
                            if tt_vector::geom::signed_area(&q) < 0.0 {
                                q.reverse();
                            }
                            q
                        })
                        .filter(|q| q.len() >= 3)
                        .collect();
                    let path = rings_path(rings);
                    if !path.is_empty() {
                        out.push(Item::Fill { path, rule: tt_render::Rule::NonZero, paint: paint.clone() });
                    }
                }
                GeoItem::Mesh { rgba, width, height, cols, rows, uv, at: idx } => {
                    let placed: Vec<P> = idx.iter().map(|i| at(*i)).collect();
                    let grid = Grid { rgba, width: *width, height: *height, cols: *cols, rows: *rows, uv };
                    self.mesh_items(&grid, &placed, &mut out);
                }
            }
        }
        out
    }

    /// A deformable gradient or texture fill (03 §7.5: "the fill warps with the deformed geometry"): each rest-space
    /// triangle drawn at its deformed corners, its paint's unit square carried by the affine map that takes the rest
    /// corners to the deformed ones. Triangles under the same map (to [`MAP_QUANTUM`]; a region one bone moves alone, or a
    /// rigid move) are drawn as one path, each turned counter-clockwise. The groups are the tiles of one
    /// [`Item::Mosaic`] (F-140 item 2): every triangle's edges grow by `SEAM_PX` output pixels, so no antialiased edge
    /// between two maps leaves a gap, and each tile replaces what the earlier ones drew where it covers, so the grown
    /// overlaps are not drawn twice (a translucent paint drew every grown seam darker, a lattice once the fill grid cut
    /// the fill into many triangles); the mosaic is composited once through the union of the ungrown triangles.
    fn warped(&self, g: &SkinGeometry, paint: &Paint, tris: &[[usize; 3]], pts: &[P], out: &mut Vec<Item>) {
        let du_per_px = 1.0 / self.to_pixel.det().abs().sqrt().max(1e-12);
        let grow = SEAM_PX * du_per_px;
        let rest = |i: usize| g.points.get(i).map(|q| [q[0] * DU_PER_FIELD, q[1] * DU_PER_FIELD]);
        // Each triangle's deformed corners and map's group; each group's map (its first triangle's).
        let mut placed: Vec<([usize; 3], [P; 3], usize)> = Vec::with_capacity(tris.len());
        let mut groups: Vec<Affine> = Vec::new();
        let mut keys: std::collections::HashMap<[i64; 6], usize> = std::collections::HashMap::new();
        for t in tris {
            let (Some(r0), Some(r1), Some(r2)) = (rest(t[0]), rest(t[1]), rest(t[2])) else { continue };
            let (Some(q0), Some(q1), Some(q2)) = (pts.get(t[0]), pts.get(t[1]), pts.get(t[2])) else { continue };
            let q = [*q0, *q1, *q2];
            let Some(m) = triangle_map([r0, r1, r2], q) else { continue };
            let key = map_key(&m);
            let k = *keys.entry(key).or_insert_with(|| {
                groups.push(m);
                groups.len() - 1
            });
            placed.push((*t, q, k));
        }
        let mut rings: Vec<Vec<Vec<P>>> = vec![Vec::new(); groups.len()];
        let mut union: Vec<Vec<P>> = Vec::with_capacity(placed.len());
        for (_, q, k) in &placed {
            let mut exact = q.to_vec();
            if tt_vector::geom::signed_area(&exact) < 0.0 {
                exact.reverse();
            }
            union.push(exact);
            let mut ring = grown(*q, [true; 3], grow).to_vec();
            if tt_vector::geom::signed_area(&ring) < 0.0 {
                ring.reverse();
            }
            if let Some(r) = rings.get_mut(*k) {
                r.push(ring);
            }
        }
        let mut tiles = Vec::with_capacity(groups.len());
        for (m, group) in groups.iter().zip(rings) {
            let path = rings_path(group);
            if path.is_empty() {
                continue;
            }
            let carried = |u: [f64; 6]| m.then_after(&Affine(u)).0;
            let paint = match paint {
                Paint::Linear { stops, unit_to_pixel } => {
                    Paint::Linear { stops: stops.clone(), unit_to_pixel: carried(*unit_to_pixel) }
                }
                Paint::Radial { stops, unit_to_pixel } => {
                    Paint::Radial { stops: stops.clone(), unit_to_pixel: carried(*unit_to_pixel) }
                }
                Paint::Image { rgba, width, height, unit_to_pixel, repeat } => Paint::Image {
                    rgba: rgba.clone(),
                    width: *width,
                    height: *height,
                    unit_to_pixel: carried(*unit_to_pixel),
                    repeat: *repeat,
                },
                Paint::Solid(c) => Paint::Solid(*c),
            };
            tiles.push(Item::Fill { path, rule: tt_render::Rule::NonZero, paint });
        }
        let clip = rings_path(union);
        if !clip.is_empty() && !tiles.is_empty() {
            out.push(Item::Mosaic { clip, tiles });
        }
    }

    /// A bitmap grid's triangles (05 §13.3 step 5), each filled with the image under the affine map its deformed corners
    /// fix. The seams: triangles sharing an edge inside a pixel would each cover it in part, and the two partial covers
    /// composite to less than the image (the conflation of antialiased edges); each edge shared with a neighbour is moved
    /// out by `SEAM_PX` output pixels, so neighbours overlap there under their own maps; the border edges stay.
    fn mesh_items(&self, grid: &Grid<'_>, placed: &[P], out: &mut Vec<Item>) {
        let Grid { rgba, width, height, cols, rows, uv } = *grid;
        let at = |r: usize, c: usize| r * (cols + 1) + c;
        let du_per_px = 1.0 / self.to_pixel.det().abs().sqrt().max(1e-12);
        let grow = SEAM_PX * du_per_px;
        for r in 0..rows {
            for c in 0..cols {
                let (a, b, cc, d) = (at(r, c), at(r, c + 1), at(r + 1, c + 1), at(r + 1, c));
                for (tri, shared) in
                    [([a, b, cc], [r > 0, c + 1 < cols, true]), ([a, cc, d], [true, r + 1 < rows, c > 0])]
                {
                    let (Some(u), Some(q)) = (
                        tri.iter().map(|i| uv.get(*i).copied()).collect::<Option<Vec<_>>>(),
                        tri.iter().map(|i| placed.get(*i).copied()).collect::<Option<Vec<_>>>(),
                    ) else {
                        continue;
                    };
                    let Some(m) = triangle_map([u[0], u[1], u[2]], [q[0], q[1], q[2]]) else { continue };
                    let p = grown([q[0], q[1], q[2]], shared, grow);
                    out.push(Item::Fill {
                        path: vec![
                            El::MoveTo(p[0].x, p[0].y),
                            El::LineTo(p[1].x, p[1].y),
                            El::LineTo(p[2].x, p[2].y),
                            El::Close,
                        ],
                        rule: tt_render::Rule::NonZero,
                        paint: Paint::Image { rgba: rgba.clone(), width, height, unit_to_pixel: m.0, repeat: false },
                    });
                }
            }
        }
    }
}

/// A sampled ring with an explicit close's segment sampled too (05 §13.3 step 5: every segment is sampled by the
/// quality, a straight one too, so it bends): `n − 1` points between the last point and the first.
fn with_closing_samples(mut line: Vec<P>, closed: bool, n: usize) -> Vec<P> {
    if closed
        && let (Some(&first), Some(&last)) = (line.first(), line.last())
        && (last.x - first.x).abs().max((last.y - first.y).abs()) > 1e-12
    {
        for k in 1..n {
            let t = k as f64 / n as f64;
            line.push(P::new(last.x + (first.x - last.x) * t, last.y + (first.y - last.y) * t));
        }
    }
    line
}

/// Merges a record's vertices at the same place (bit for bit, -0 as 0) with the same slot and flags into the first of
/// them, renumbering the indices; the vertices keep their first-seen order.
fn share_equal_vertices(vertices: &mut Vec<tt_render::canvas::Vertex>, indices: &mut [u32]) {
    let mut first: std::collections::HashMap<(u32, u32, u16, u16), u32> =
        std::collections::HashMap::with_capacity(vertices.len());
    let mut kept: Vec<tt_render::canvas::Vertex> = Vec::with_capacity(vertices.len());
    let mut map: Vec<u32> = Vec::with_capacity(vertices.len());
    for v in vertices.iter() {
        let key = ((v.x + 0.0).to_bits(), (v.y + 0.0).to_bits(), v.slot, v.flags);
        let next = u32::try_from(kept.len()).unwrap_or(u32::MAX);
        let at = *first.entry(key).or_insert_with(|| {
            kept.push(*v);
            next
        });
        map.push(at);
    }
    for i in indices.iter_mut() {
        if let Some(&m) = usize::try_from(*i).ok().and_then(|k| map.get(k)) {
            *i = m;
        }
    }
    *vertices = kept;
}

/// The most cells a fill is cut into (a guard: the grid's divisions bound it to 65 × 65 for a fill inside the skin's
/// bounds); past it the fill is tessellated whole.
const MAX_GRID_CELLS: i64 = 1 << 14;

/// A fill's rings (rest space) cut by the grid of side `cell` whose lines are the multiples of `cell` (F-138 item 1;
/// design note 12 §13): for each cell the rings meet, their parts inside it, which the fill rule fills as the whole
/// rings would there (clipping a ring to a convex region keeps its winding number at every point inside). The rings are
/// first split where they cross a grid line, so the cells on either side of a line put their shared vertices at the
/// same places, exactly. With no grid (`cell` 0) or past [`MAX_GRID_CELLS`], the rings whole, as one cell.
fn grid_cells(rings: &[Vec<P>], cell: f64) -> Vec<Vec<Vec<P>>> {
    let whole = || vec![rings.to_vec()];
    if !(cell.is_finite() && cell > 0.0) {
        return whole();
    }
    let split: Vec<Vec<P>> = rings.iter().map(|r| split_at_grid(r, cell)).collect();
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for q in split.iter().flatten() {
        b = [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)];
    }
    if !(b[0].is_finite() && b[1].is_finite() && b[2].is_finite() && b[3].is_finite()) {
        return Vec::new();
    }
    let (i0, i1) = ((b[0] / cell).floor() as i64, (b[2] / cell).ceil() as i64);
    let (j0, j1) = ((b[1] / cell).floor() as i64, (b[3] / cell).ceil() as i64);
    if (i1 - i0).max(1).saturating_mul((j1 - j0).max(1)) > MAX_GRID_CELLS {
        return whole();
    }
    let mut out = Vec::new();
    for i in i0..i1.max(i0 + 1) {
        let (x0, x1) = (i as f64 * cell, (i + 1) as f64 * cell);
        let strip: Vec<Vec<P>> = split
            .iter()
            .map(|r| clip_half(&clip_half(r, true, x0, true), true, x1, false))
            .filter(|r| r.len() >= 3)
            .collect();
        if strip.is_empty() {
            continue;
        }
        for j in j0..j1.max(j0 + 1) {
            let (y0, y1) = (j as f64 * cell, (j + 1) as f64 * cell);
            let piece: Vec<Vec<P>> = strip
                .iter()
                .map(|r| clip_half(&clip_half(r, false, y0, true), false, y1, false))
                .filter(|r| r.len() >= 3)
                .collect();
            if !piece.is_empty() {
                out.push(piece);
            }
        }
    }
    out
}

/// A closed ring with a vertex added wherever an edge crosses a grid line (x or y a multiple of `cell`), the crossing
/// on the line exactly.
fn split_at_grid(ring: &[P], cell: f64) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(ring.len());
    let n = ring.len();
    let mut cuts: Vec<(f64, P)> = Vec::new();
    for (k, &a) in ring.iter().enumerate() {
        push_new(&mut out, a);
        let Some(&b) = ring.get((k + 1) % n.max(1)) else { continue };
        cuts.clear();
        for x_axis in [true, false] {
            let (lo, hi) = if x_axis { (a.x, b.x) } else { (a.y, b.y) };
            let (min, max) = (lo.min(hi), lo.max(hi));
            if max.partial_cmp(&min) != Some(std::cmp::Ordering::Greater) {
                continue;
            }
            let (k0, k1) = ((min / cell).floor() as i64 + 1, (max / cell).ceil() as i64 - 1);
            if k1.saturating_sub(k0) > MAX_GRID_CELLS {
                continue;
            }
            for m in k0..=k1 {
                let v = m as f64 * cell;
                if v <= min || v >= max {
                    continue;
                }
                let t = (v - lo) / (hi - lo);
                let q = if x_axis { P::new(v, a.y + t * (b.y - a.y)) } else { P::new(a.x + t * (b.x - a.x), v) };
                cuts.push((t, q));
            }
        }
        cuts.sort_by(|p, q| p.0.total_cmp(&q.0));
        for &(_, q) in &cuts {
            push_new(&mut out, q);
        }
    }
    out
}

/// Sutherland-Hodgman against one side of the line x = `v` (`x_axis`) or y = `v`: keeps the part at or above `v`
/// (`above`) or at or below it; a crossing is put on the line exactly.
fn clip_half(ring: &[P], x_axis: bool, v: f64, above: bool) -> Vec<P> {
    let c = |p: P| if x_axis { p.x } else { p.y };
    let inside = |p: P| if above { c(p) >= v } else { c(p) <= v };
    let cross = |s: P, e: P| {
        let t = (v - c(s)) / (c(e) - c(s));
        if x_axis { P::new(v, s.y + t * (e.y - s.y)) } else { P::new(s.x + t * (e.x - s.x), v) }
    };
    let mut out: Vec<P> = Vec::with_capacity(ring.len() + 4);
    let Some(&last) = ring.last() else { return out };
    let mut s = last;
    for &e in ring {
        match (inside(s), inside(e)) {
            (true, true) => push_new(&mut out, e),
            (false, true) => {
                push_new(&mut out, cross(s, e));
                push_new(&mut out, e);
            }
            (true, false) => push_new(&mut out, cross(s, e)),
            (false, false) => {}
        }
        s = e;
    }
    if out.len() > 1 && out.first().zip(out.last()).is_some_and(|(a, b)| a.x == b.x && a.y == b.y) {
        out.pop();
    }
    out
}

/// Pushes `q` unless it is the last point again.
fn push_new(out: &mut Vec<P>, q: P) {
    if out.last().is_none_or(|p| p.x != q.x || p.y != q.y) {
        out.push(q);
    }
}

/// Closed polygons as path elements.
fn rings_path(rings: Vec<Vec<P>>) -> Vec<El> {
    let mut out = Vec::new();
    for q in rings {
        let Some((first, rest)) = q.split_first() else { continue };
        out.push(El::MoveTo(first.x, first.y));
        out.extend(rest.iter().map(|p| El::LineTo(p.x, p.y)));
        out.push(El::Close);
    }
    out
}

/// How far a mesh triangle's shared edges are moved out, in output pixels (more than an antialiased edge's half width).
const SEAM_PX: f64 = 0.75;

/// Triangle `p` with each edge `i` (corner i to corner i + 1) for which `shared[i]` holds moved outwards by `d`: each
/// corner is where its two (moved or kept) edge lines meet, its move capped at four times `d` (a sharp corner).
fn grown(p: [P; 3], shared: [bool; 3], d: f64) -> [P; 3] {
    let area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
    if area.abs() < 1e-18 || d <= 0.0 {
        return p;
    }
    // Outward unit normals: for a counter-clockwise triangle (area > 0) the right-hand normal of each edge points out.
    let normal = |i: usize| -> P {
        let (a, b) = (p[i], p[(i + 1) % 3]);
        let (ex, ey) = (b.x - a.x, b.y - a.y);
        let len = (ex * ex + ey * ey).sqrt().max(1e-18);
        if area > 0.0 { P::new(ey / len, -ex / len) } else { P::new(-ey / len, ex / len) }
    };
    let off = |i: usize| if shared[i] { d } else { 0.0 };
    let mut out = p;
    for (i, corner) in out.iter_mut().enumerate() {
        // Corner i lies on edge i − 1 (from corner i − 1) and edge i (to corner i + 1): solve n1 · x = d1, n2 · x = d2.
        let (j, k) = ((i + 2) % 3, i);
        let (n1, n2, d1, d2) = (normal(j), normal(k), off(j), off(k));
        let det = n1.x * n2.y - n1.y * n2.x;
        if det.abs() < 1e-12 {
            continue;
        }
        let (mut x, mut y) = ((d1 * n2.y - d2 * n1.y) / det, (n1.x * d2 - n2.x * d1) / det);
        let len = (x * x + y * y).sqrt();
        if len > 4.0 * d {
            x *= 4.0 * d / len;
            y *= 4.0 * d / len;
        }
        *corner = P::new(p[i].x + x, p[i].y + y);
    }
    out
}

/// The affine map taking the unit-space triangle `u` onto `p`, or `None` for a degenerate one.
/// How finely two triangles' maps are told apart when a warped fill groups them ([`SkinPlacement::warped`]): 1e-6 of the
/// linear part, 1e-3 drawing units (1e-5 field) of the translation.
const MAP_QUANTUM: [f64; 2] = [1e-6, 1e-3];

/// A map's group key: its coefficients rounded to [`MAP_QUANTUM`].
fn map_key(m: &Affine) -> [i64; 6] {
    let [a, b, c, d, e, f] = m.0;
    let q = |v: f64, k: f64| (v / k).round() as i64;
    let [l, t] = MAP_QUANTUM;
    [q(a, l), q(b, l), q(c, l), q(d, l), q(e, t), q(f, t)]
}

fn triangle_map(u: [[f64; 2]; 3], p: [P; 3]) -> Option<Affine> {
    // Solve M · u_i = p_i: with U = [u1 − u0, u2 − u0] and Q = [p1 − p0, p2 − p0], the linear part is Q · U^-1.
    let (ux1, uy1, ux2, uy2) = (u[1][0] - u[0][0], u[1][1] - u[0][1], u[2][0] - u[0][0], u[2][1] - u[0][1]);
    let det = ux1 * uy2 - ux2 * uy1;
    if det.abs() < 1e-15 {
        return None;
    }
    let (ia, ib, ic, id) = (uy2 / det, -uy1 / det, -ux2 / det, ux1 / det);
    let (qx1, qy1, qx2, qy2) = (p[1].x - p[0].x, p[1].y - p[0].y, p[2].x - p[0].x, p[2].y - p[0].y);
    // [a c; b d] = Q · [ia ic; ib id].
    let a = qx1 * ia + qx2 * ib;
    let c = qx1 * ic + qx2 * id;
    let b = qy1 * ia + qy2 * ib;
    let d = qy1 * ic + qy2 * id;
    let e = p[0].x - a * u[0][0] - c * u[0][1];
    let f = p[0].y - b * u[0][0] - d * u[0][1];
    Some(Affine([a, b, c, d, e, f]))
}

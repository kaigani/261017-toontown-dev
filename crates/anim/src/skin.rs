//! Skinning (05 §13.3; design note 11 §4; M6 C6.3a step 3): 2-D linear-blend skinning, step by step as 05 writes it.
//!
//! 1. D_i = B_i,current · S(L_current ÷ L_rest, 1) · B_i,rest^-1 ([`deformation`]).
//! 2. The weight of bone i at a rest-space skin point p, with d_i the distance from p to bone i's rest segment
//!    ([`raw_weight`]): `infinite` 1 ÷ (d_i² + 0.01)²; `elliptical` (1 − q)² inside the ellipse, else 0; a custom
//!    region 1 ÷ (d_i² + 0.01)² inside, else 0.
//! 3. The weights normalised to sum 1; a point of total weight 0 is not deformed ([`weights`]).
//! 4. p′ = Σ w_i · D_i · p ([`deform`]); the skeleton's world transform is the caller's.
//! 5. The discretisation by the vector quality ([`bezier_samples`], [`sample_cubic`], [`grid_divisions`], [`grid`]).
//!
//! Everything here is in skeleton space and reads no document: the kernel's callers (the query, the renderer, the scene
//! answer) build [`SkinBone`]s from the bones' rest values and their values at a frame.

use tt_model::entities::element::VectorQuality;

use crate::matrix::Mat4;
use crate::num;

/// A bone's frame in skeleton space (05 §13.2): its root, its direction in degrees from the skeleton's +X axis, and its
/// length. B = T(root) · R(direction).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneFrame {
    /// The root (fields).
    pub root: [f64; 2],
    /// The direction (degrees).
    pub direction: f64,
    /// The length (fields).
    pub length: f64,
}

impl BoneFrame {
    /// B = T(root, 0) · R(direction).
    #[must_use]
    pub fn matrix(&self) -> Mat4 {
        Mat4::translate(self.root[0], self.root[1], 0.0).mul(&Mat4::rotate(self.direction))
    }

    /// B^-1 = R(−direction) · T(−root, 0).
    #[must_use]
    pub fn inverse(&self) -> Mat4 {
        Mat4::rotate(-self.direction).mul(&Mat4::translate(-self.root[0], -self.root[1], 0.0))
    }

    /// The tip, root + length along the direction.
    #[must_use]
    pub fn tip(&self) -> [f64; 2] {
        let p = self.matrix().apply([self.length, 0.0, 0.0]);
        [p[0], p[1]]
    }
}

/// A bone's zone of influence as the weights read it (05 §13.3 step 2).
#[derive(Debug, Clone, PartialEq)]
pub enum Influence {
    /// Unlimited: 1 ÷ (d² + 0.01)².
    Infinite,
    /// The ellipse on the rest midpoint: a the length radius along the bone, b the width radius across (fields).
    Elliptical {
        /// a.
        length_radius: f64,
        /// b.
        width_radius: f64,
    },
    /// A custom region polygon (rest space, skeleton coordinates), replacing the ellipse.
    Region(Vec<[f64; 2]>),
}

/// One bone as skinning reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinBone {
    /// Its rest frame.
    pub rest: BoneFrame,
    /// Its frame at the evaluated frame.
    pub current: BoneFrame,
    /// Its zone of influence.
    pub influence: Influence,
}

/// Step 1: D_i = B_current · S(L_current ÷ L_rest, 1) · B_rest^-1. The stretch acts along the bone's own length only.
#[must_use]
pub fn deformation(rest: &BoneFrame, current: &BoneFrame) -> Mat4 {
    let stretch = if rest.length > 0.0 { current.length / rest.length } else { 1.0 };
    current.matrix().mul(&Mat4::scale(stretch, 1.0)).mul(&rest.inverse())
}

/// The distance from `p` to the segment from `a` to `b`.
#[must_use]
pub fn segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let (cx, cy) = (a[0] + t * dx, a[1] + t * dy);
    ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt()
}

/// Whether `p` is inside the polygon (even-odd rule; a point on an edge counts by the crossing test's convention).
#[must_use]
pub fn inside(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut odd = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + n - 1) % n];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                odd = !odd;
            }
        }
    }
    odd
}

/// 1 ÷ (d² + 0.01)².
fn inverse_square(d: f64) -> f64 {
    1.0 / (d * d + 0.01).powi(2)
}

/// Step 2: bone `b`'s weight at the rest-space point `p`, before normalising.
#[must_use]
pub fn raw_weight(b: &SkinBone, p: [f64; 2]) -> f64 {
    let d = segment_distance(p, b.rest.root, b.rest.tip());
    match &b.influence {
        Influence::Infinite => inverse_square(d),
        Influence::Elliptical { length_radius, width_radius } => {
            if *length_radius <= 0.0 || *width_radius <= 0.0 {
                return 0.0;
            }
            // Ellipse coordinates: centred on the rest midpoint, x′ along the bone, y′ across it.
            let m = b.rest.matrix().apply([b.rest.length / 2.0, 0.0, 0.0]);
            let (s, c) = (num::sin_deg(b.rest.direction), num::cos_deg(b.rest.direction));
            let (dx, dy) = (p[0] - m[0], p[1] - m[1]);
            let (x, y) = (dx * c + dy * s, -dx * s + dy * c);
            let q = ((x / length_radius).powi(2) + (y / width_radius).powi(2)).sqrt();
            if q < 1.0 { (1.0 - q).powi(2) } else { 0.0 }
        }
        Influence::Region(poly) => {
            if poly.len() >= 3 && inside(p, poly) {
                inverse_square(d)
            } else {
                0.0
            }
        }
    }
}

/// Steps 2 and 3: every bone's weight at `p`, normalised to sum 1; all zero when the total is 0 (the point is not
/// deformed).
#[must_use]
pub fn weights(bones: &[SkinBone], p: [f64; 2]) -> Vec<f64> {
    Prepared::new(bones).weights(p)
}

/// One bone as the weights read it, worked out once per pose: its rest segment and its zone in the bone's frame.
#[derive(Debug, Clone, PartialEq)]
enum PreparedZone {
    Infinite,
    Elliptical { mid: [f64; 2], cos: f64, sin: f64, a: f64, b: f64 },
    Region(Vec<[f64; 2]>),
}

/// A skeleton's bones prepared for many points (steps 2 and 3): the same weights as [`raw_weight`] and [`weights`],
/// without recomputing each bone's rest tip and zone frame per point.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    bones: Vec<([f64; 2], [f64; 2], PreparedZone)>,
}

impl Prepared {
    /// For `bones`, in their order.
    #[must_use]
    pub fn new(bones: &[SkinBone]) -> Self {
        let bones = bones
            .iter()
            .map(|b| {
                let (root, tip) = (b.rest.root, b.rest.tip());
                let zone = match &b.influence {
                    Influence::Infinite => PreparedZone::Infinite,
                    Influence::Elliptical { length_radius, width_radius } => {
                        let m = b.rest.matrix().apply([b.rest.length / 2.0, 0.0, 0.0]);
                        PreparedZone::Elliptical {
                            mid: [m[0], m[1]],
                            cos: num::cos_deg(b.rest.direction),
                            sin: num::sin_deg(b.rest.direction),
                            a: *length_radius,
                            b: *width_radius,
                        }
                    }
                    Influence::Region(poly) => PreparedZone::Region(poly.clone()),
                };
                (root, tip, zone)
            })
            .collect();
        Self { bones }
    }

    /// The bones.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bones.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bones.is_empty()
    }

    /// Bone `i`'s raw weight at `p` (step 2).
    fn raw(&self, i: usize, p: [f64; 2]) -> f64 {
        let (root, tip, zone) = &self.bones[i];
        match zone {
            PreparedZone::Infinite => inverse_square(segment_distance(p, *root, *tip)),
            PreparedZone::Elliptical { mid, cos, sin, a, b } => {
                if *a <= 0.0 || *b <= 0.0 {
                    return 0.0;
                }
                let (dx, dy) = (p[0] - mid[0], p[1] - mid[1]);
                let (x, y) = (dx * cos + dy * sin, -dx * sin + dy * cos);
                let q = ((x / a).powi(2) + (y / b).powi(2)).sqrt();
                if q < 1.0 { (1.0 - q).powi(2) } else { 0.0 }
            }
            PreparedZone::Region(poly) => {
                if poly.len() >= 3 && inside(p, poly) {
                    inverse_square(segment_distance(p, *root, *tip))
                } else {
                    0.0
                }
            }
        }
    }

    /// Steps 2 and 3 at `p`: every bone's weight, normalised to sum 1, all zero when the total is 0.
    #[must_use]
    pub fn weights(&self, p: [f64; 2]) -> Vec<f64> {
        let raw: Vec<f64> = (0..self.bones.len()).map(|i| self.raw(i, p)).collect();
        let total: f64 = raw.iter().sum();
        if total > 0.0 && total.is_finite() { raw.iter().map(|w| w / total).collect() } else { vec![0.0; raw.len()] }
    }
}

/// Step 4 in skeleton space: p′ = Σ w_i · D_i · p, or p itself when every weight is 0.
#[must_use]
pub fn deform(p: [f64; 2], weights: &[f64], d: &[Mat4]) -> [f64; 2] {
    let mut out = [0.0, 0.0];
    let mut any = false;
    for (w, m) in weights.iter().zip(d) {
        if *w == 0.0 {
            continue;
        }
        any = true;
        let q = m.apply([p[0], p[1], 0.0]);
        out[0] += w * q[0];
        out[1] += w * q[1];
    }
    if any { out } else { p }
}

/// D_i's X/Y part as an affine `[a, b, c, d, e, f]` (`x' = a x + c y + e`, `y' = b x + d y + f`): the deformation acts in
/// the skeleton's plane, so this is all of it that a point in the plane meets.
#[must_use]
pub fn affine2(m: &Mat4) -> [f64; 6] {
    let v = &m.0;
    [v[0], v[4], v[1], v[5], v[3], v[7]]
}

/// Step 4 with each D_i as [`affine2`]: the same sum as [`deform`] for a point in the skeleton's plane.
#[must_use]
pub fn deform2(p: [f64; 2], weights: &[f64], d: &[[f64; 6]]) -> [f64; 2] {
    let mut out = [0.0, 0.0];
    let mut any = false;
    for (w, m) in weights.iter().zip(d) {
        if *w == 0.0 {
            continue;
        }
        any = true;
        out[0] += w * (m[0] * p[0] + m[2] * p[1] + m[4]);
        out[1] += w * (m[1] * p[0] + m[3] * p[1] + m[5]);
    }
    if any { out } else { p }
}

/// [`deform2`] over a point's non-zero weights only (`docs/canvas-format.md` §18.3, design note 12 §9): (bone index,
/// weight) pairs, the bone indices increasing. The same sum in the same order as [`deform2`] over the dense weights, so
/// the same bits; a bone index past `d` is skipped.
#[must_use]
pub fn deform2_pairs(p: [f64; 2], pairs: impl IntoIterator<Item = (u32, f64)>, d: &[[f64; 6]]) -> [f64; 2] {
    let mut out = [0.0, 0.0];
    let mut any = false;
    for (b, w) in pairs {
        let Some(m) = d.get(b as usize) else { continue };
        if w == 0.0 {
            continue;
        }
        any = true;
        out[0] += w * (m[0] * p[0] + m[2] * p[1] + m[4]);
        out[1] += w * (m[1] * p[0] + m[3] * p[1] + m[5]);
    }
    if any { out } else { p }
}

/// Step 5, vector drawings: samples per Bézier segment by the vector quality (low 4, medium 8, high 16, highest 32).
#[must_use]
pub fn bezier_samples(q: VectorQuality) -> usize {
    match q {
        VectorQuality::Low => 4,
        VectorQuality::Medium => 8,
        VectorQuality::High => 16,
        VectorQuality::Highest => 32,
    }
}

/// A cubic Bézier segment sampled `n` times: the points at t = k ÷ n for k = 1..=n (the start point is the previous
/// segment's last sample, or the contour's first point).
#[must_use]
pub fn sample_cubic(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], n: usize) -> Vec<[f64; 2]> {
    let n = n.max(1);
    (1..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            [a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]]
        })
        .collect()
}

/// Step 5, bitmap images: the grid's divisions of the larger side by the vector quality (1/8, 1/16, 1/32, 1/64).
#[must_use]
pub fn grid_divisions(q: VectorQuality) -> usize {
    match q {
        VectorQuality::Low => 8,
        VectorQuality::Medium => 16,
        VectorQuality::High => 32,
        VectorQuality::Highest => 64,
    }
}

/// A regular grid over a `width` × `height` image at `origin`, with square cells of the larger side ÷ `divisions`: its
/// columns and rows (the last cells clipped to the image) and its vertices, row by row. Each cell is drawn as two
/// triangles of a textured mesh.
#[must_use]
pub fn grid(origin: [f64; 2], width: f64, height: f64, divisions: usize) -> (usize, usize, Vec<[f64; 2]>) {
    let divisions = divisions.max(1);
    let cell = width.max(height) / divisions as f64;
    let count = |side: f64| -> usize {
        if cell <= 0.0 {
            return 1;
        }
        let mut n = 1;
        while (n as f64) * cell < side - 1e-9 * cell && n < divisions {
            n += 1;
        }
        n
    };
    let (cols, rows) = (count(width), count(height));
    let mut vertices = Vec::with_capacity((cols + 1) * (rows + 1));
    for r in 0..=rows {
        let y = (r as f64 * cell).min(height);
        for c in 0..=cols {
            let x = (c as f64 * cell).min(width);
            vertices.push([origin[0] + x, origin[1] + y]);
        }
    }
    (cols, rows, vertices)
}

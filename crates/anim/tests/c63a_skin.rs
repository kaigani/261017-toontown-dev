//! M6 C6.3a step 3 (builder), design note 11 §4: skinning's steps as 05 §13.3 writes them. Each expected value is
//! computed in the test from the quoted sentence, not from the product's answer (ruling F-98 item 2).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

use tt_anim::skin::{
    BoneFrame, Influence, SkinBone, affine2, bezier_samples, deform, deform2, deform2_pairs, deformation, grid,
    grid_divisions, raw_weight, sample_cubic, segment_distance, weights,
};
use tt_model::entities::element::VectorQuality;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} against {b}");
}

fn near2(a: [f64; 2], b: [f64; 2]) {
    near(a[0], b[0]);
    near(a[1], b[1]);
}

fn frame(root: [f64; 2], direction: f64, length: f64) -> BoneFrame {
    BoneFrame { root, direction, length }
}

fn bone(rest: BoneFrame, current: BoneFrame, influence: Influence) -> SkinBone {
    SkinBone { rest, current, influence }
}

fn apply(m: &tt_anim::matrix::Mat4, p: [f64; 2]) -> [f64; 2] {
    let q = m.apply([p[0], p[1], 0.0]);
    [q[0], q[1]]
}

/// Step 1: "D_i = B_i,current · S(L_current ÷ L_rest, 1) · B_i,rest⁻¹ (the bone's own stretch acts along its length
/// only)". A bone at the origin along +X, length 1, stretched to 2: a point keeps its distance across the bone and
/// doubles its distance along it.
#[test]
fn the_stretch_acts_along_the_bone_only() {
    let d = deformation(&frame([0.0, 0.0], 0.0, 1.0), &frame([0.0, 0.0], 0.0, 2.0));
    near2(apply(&d, [0.5, 0.2]), [1.0, 0.2]);
    // The same along a bone at 90° from (1, 1): along is +Y, across is −X.
    let d = deformation(&frame([1.0, 1.0], 90.0, 1.0), &frame([1.0, 1.0], 90.0, 3.0));
    near2(apply(&d, [0.8, 1.5]), [0.8, 2.5]);
}

/// Step 1 with a turn and a move: B_rest⁻¹ takes the point into the bone's rest frame, B_current out of the current one.
#[test]
fn a_turned_and_moved_bone_carries_its_points() {
    // Rest: root (0, 1), pointing up (90°). Current: root (2, 0), pointing along +X (0°), same length.
    let d = deformation(&frame([0.0, 1.0], 90.0, 1.5), &frame([2.0, 0.0], 0.0, 1.5));
    // The point 0.75 along the bone and 0.25 to its left (left of up is −X): (−0.25, 1.75). In the current frame it is
    // 0.75 along +X and 0.25 to the left of +X (left is +Y): (2.75, 0.25).
    near2(apply(&d, [-0.25, 1.75]), [2.75, 0.25]);
}

#[test]
fn the_distance_is_to_the_rest_segment() {
    near(segment_distance([0.5, 2.0], [0.0, 0.0], [1.0, 0.0]), 2.0);
    near(segment_distance([-3.0, 4.0], [0.0, 0.0], [1.0, 0.0]), 5.0);
    near(segment_distance([4.0, 4.0], [0.0, 0.0], [1.0, 0.0]), 5.0);
}

/// Step 2: "`infinite`: w_i = 1 ÷ (d_i² + 0.01)²".
#[test]
fn the_infinite_weight() {
    let b = bone(frame([0.0, 0.0], 0.0, 1.0), frame([0.0, 0.0], 0.0, 1.0), Influence::Infinite);
    near(raw_weight(&b, [0.5, 0.0]), 1.0 / (0.01_f64).powi(2));
    near(raw_weight(&b, [0.5, 2.0]), 1.0 / (4.01_f64).powi(2));
}

/// Step 2: "`elliptical`: ellipse centred on the bone's rest midpoint, axis a = length radius along the bone and b =
/// width radius across it …; with q = √((x′/a)² + (y′/b)²) in ellipse coordinates, w_i = (1 − q)² if q < 1, else 0."
#[test]
fn the_elliptical_weight() {
    // A bone from (1, 1) at 90°, length 2: its midpoint (1, 2); a = 1.5 along +Y, b = 0.5 across.
    let e = Influence::Elliptical { length_radius: 1.5, width_radius: 0.5 };
    let b = bone(frame([1.0, 1.0], 90.0, 2.0), frame([1.0, 1.0], 90.0, 2.0), e);
    near(raw_weight(&b, [1.0, 2.0]), 1.0);
    // 0.75 along (y′ direction is along the bone): q = 0.5, w = 0.25.
    near(raw_weight(&b, [1.0, 2.75]), 0.25);
    // 0.25 across (x′ along the bone, so across is −X here): q = 0.5.
    near(raw_weight(&b, [0.75, 2.0]), 0.25);
    // On the ellipse and beyond: 0.
    near(raw_weight(&b, [1.0, 3.5]), 0.0);
    near(raw_weight(&b, [1.6, 2.0]), 0.0);
}

/// Step 2: "custom region polygon (optional, replaces the ellipse): inside the polygon w_i = 1 ÷ (d_i² + 0.01)², outside
/// 0."
#[test]
fn the_region_weight() {
    let square = vec![[-1.0, -1.0], [2.0, -1.0], [2.0, 1.0], [-1.0, 1.0]];
    let b = bone(frame([0.0, 0.0], 0.0, 1.0), frame([0.0, 0.0], 0.0, 1.0), Influence::Region(square));
    near(raw_weight(&b, [0.5, 0.5]), 1.0 / (0.25_f64 + 0.01).powi(2));
    near(raw_weight(&b, [0.5, 1.5]), 0.0);
    near(raw_weight(&b, [3.0, 0.0]), 0.0);
}

/// Step 3: "Weights are normalised to sum 1. A point with total weight 0 is not deformed (moves rigidly with the
/// skeleton)."
#[test]
fn weights_sum_to_one_and_an_unreached_point_is_not_deformed() {
    let a = bone(frame([0.0, 0.0], 0.0, 1.0), frame([0.0, 0.0], 30.0, 1.0), Influence::Infinite);
    let b = bone(frame([0.0, 2.0], 0.0, 1.0), frame([0.0, 2.0], -30.0, 1.0), Influence::Infinite);
    let w = weights(&[a.clone(), b.clone()], [0.5, 0.5]);
    near(w.iter().sum(), 1.0);
    // d_a = 0.5, d_b = 1.5: w_a ÷ w_b = (1.5² + 0.01)² ÷ (0.5² + 0.01)².
    near(w[0] / w[1], (2.25_f64 + 0.01).powi(2) / (0.25_f64 + 0.01).powi(2));
    // Two elliptical bones that do not reach the point: no weight, and the point stays where it is.
    let ea = SkinBone { influence: Influence::Elliptical { length_radius: 0.6, width_radius: 0.2 }, ..a };
    let eb = SkinBone { influence: Influence::Elliptical { length_radius: 0.6, width_radius: 0.2 }, ..b };
    let skin = [ea, eb];
    let w = weights(&skin, [5.0, 5.0]);
    assert_eq!(w, vec![0.0, 0.0]);
    let d: Vec<_> = skin.iter().map(|b| deformation(&b.rest, &b.current)).collect();
    near2(deform([5.0, 5.0], &w, &d), [5.0, 5.0]);
}

/// Step 4: "Deformed point p′ = Σ w_i · D_i · p". Two bones of equal weight at a point midway: the mean of the two
/// carried points.
#[test]
fn the_deformed_point_is_the_weighted_sum() {
    let a = bone(frame([0.0, 0.0], 0.0, 1.0), frame([0.0, 0.0], 90.0, 1.0), Influence::Infinite);
    let b = bone(frame([0.0, 2.0], 0.0, 1.0), frame([0.0, 2.0], 0.0, 1.0), Influence::Infinite);
    let p = [0.5, 1.0];
    let w = weights(&[a.clone(), b.clone()], p);
    near(w[0], 0.5);
    let da = deformation(&a.rest, &a.current);
    let db = deformation(&b.rest, &b.current);
    // a turns its points 90° about the origin: (0.5, 1) → (−1, 0.5); b leaves them: (0.5, 1).
    near2(deform(p, &w, &[da, db]), [(-1.0 + 0.5) / 2.0, (0.5 + 1.0) / 2.0]);
}

/// Step 5: "samples per Bézier segment by the skeleton's vector quality: low 4, medium 8 (default), high 16, highest
/// 32. Bitmap images are triangulated on a regular grid whose cell size is 1/8, 1/16, 1/32 or 1/64 of the image's
/// larger side for the same four qualities".
#[test]
fn the_discretisation_follows_the_quality() {
    let q = [VectorQuality::Low, VectorQuality::Medium, VectorQuality::High, VectorQuality::Highest];
    assert_eq!(q.map(bezier_samples), [4, 8, 16, 32]);
    assert_eq!(q.map(grid_divisions), [8, 16, 32, 64]);
    assert_eq!(VectorQuality::default(), VectorQuality::Medium);
    // A straight cubic sampled 4 times: t = 1/4 … 1, its end last.
    let s = sample_cubic([0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0], 4);
    assert_eq!(s.len(), 4);
    near2(s[0], [0.75, 0.0]);
    near2(s[3], [3.0, 0.0]);
    // A 100 × 50 image at low quality: cells of 100 ÷ 8 = 12.5, so 8 columns and 4 rows, 9 × 5 vertices.
    let (cols, rows, v) = grid([10.0, 20.0], 100.0, 50.0, 8);
    assert_eq!((cols, rows, v.len()), (8, 4, 45));
    near2(v[0], [10.0, 20.0]);
    near2(*v.last().unwrap(), [110.0, 70.0]);
    // 100 × 30: 30 ÷ 12.5 = 2.4, so 3 rows, the last one clipped to the image.
    let (_, rows, v) = grid([0.0, 0.0], 100.0, 30.0, 8);
    assert_eq!(rows, 3);
    near(v.last().unwrap()[1], 30.0);
}

/// Design note 12 §9 (TTSK 2.0's sparse lists): the sum over a point's non-zero weights is the dense sum, bit for bit, in
/// the same order; a point no bone reaches stays where it is.
#[test]
fn the_sum_over_the_non_zero_weights_is_the_dense_sum() {
    let ell = Influence::Elliptical { length_radius: 0.4, width_radius: 0.3 };
    let bones: Vec<SkinBone> = (0..5)
        .map(|i| {
            let x = f64::from(i);
            bone(frame([x, 0.0], 0.0, 1.0), frame([x, 0.1 * x], 0.2 * x, 1.0 + 0.1 * x), ell.clone())
        })
        .collect();
    let d: Vec<[f64; 6]> = bones.iter().map(|b| affine2(&deformation(&b.rest, &b.current))).collect();
    let mut sparse_points = 0;
    for k in 0..200 {
        let p = [f64::from(k) * 0.027 - 0.5, f64::from(k % 7) * 0.05 - 0.15];
        let w = weights(&bones, p);
        let pairs: Vec<(u32, f64)> =
            w.iter().enumerate().filter(|(_, v)| **v != 0.0).map(|(b, v)| (b as u32, *v)).collect();
        if pairs.len() < w.len() {
            sparse_points += 1;
        }
        let dense = deform2(p, &w, &d);
        let sparse = deform2_pairs(p, pairs, &d);
        assert_eq!(dense.map(f64::to_bits), sparse.map(f64::to_bits), "point {p:?}");
    }
    assert!(sparse_points > 100, "most points list fewer than all bones: {sparse_points}");
    assert_eq!(deform2_pairs([9.0, 9.0], [], &d), [9.0, 9.0], "no weight: not moved");
}

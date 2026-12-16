//! The pieces a picture breaks into when no drawing says which (06 §3.8.6): cells around random points.

use crate::rng::{BLOCK_STREAM, Rng};

/// The most cells a picture is broken into.
pub const MOST_CELLS: u32 = 400;

/// A point of a picture.
pub type V2 = [f64; 2];

/// Breaks the box from `min` to `max` into `count` convex cells, [`MOST_CELLS`] at most: each holds what is nearer to
/// its own point than to any other. The points come from the block's own stream and lie closer together towards `at`,
/// where the picture was struck. Every place of the box is in a cell.
#[must_use]
pub fn cells(min: V2, max: V2, at: V2, count: u32, seed: u32, block: u32) -> Vec<Vec<V2>> {
    if !(min[0] < max[0] && min[1] < max[1]) {
        return Vec::new();
    }
    let mut rng = Rng::birth(seed, block, BLOCK_STREAM, 0);
    let at = [at[0].clamp(min[0], max[0]), at[1].clamp(min[1], max[1])];
    let points: Vec<V2> = (0..count.min(MOST_CELLS))
        .map(|_| {
            let (x, y) = (rng.range(min[0], max[0]), rng.range(min[1], max[1]));
            let near = rng.range(0.35, 1.0);
            [at[0] + (x - at[0]) * near, at[1] + (y - at[1]) * near]
        })
        .collect();
    let whole = vec![min, [max[0], min[1]], max, [min[0], max[1]]];
    let mut out: Vec<Vec<V2>> = Vec::with_capacity(points.len());
    for (i, p) in points.iter().enumerate() {
        let mut cell = whole.clone();
        for (j, q) in points.iter().enumerate() {
            if i != j && !cell.is_empty() {
                // Of two equal points the first has the cell.
                cell = if p == q { if j < i { Vec::new() } else { cell } } else { nearer(&cell, *p, *q) };
            }
        }
        if cell.len() >= 3 {
            out.push(cell);
        }
    }
    out
}

/// The part of a convex polygon that is nearer to `p` than to `q`.
fn nearer(cell: &[V2], p: V2, q: V2) -> Vec<V2> {
    let way = [q[0] - p[0], q[1] - p[1]];
    let half = [f64::midpoint(p[0], q[0]), f64::midpoint(p[1], q[1])];
    let past = |v: V2| (v[0] - half[0]) * way[0] + (v[1] - half[1]) * way[1];
    let mut out = Vec::with_capacity(cell.len() + 1);
    let mut from = cell.last().copied().unwrap_or(half);
    let mut was = past(from);
    for to in cell {
        let is = past(*to);
        if (was > 0.0) != (is > 0.0) {
            let t = was / (was - is);
            out.push([from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t]);
        }
        if is <= 0.0 {
            out.push(*to);
        }
        (from, was) = (*to, is);
    }
    out
}

/// The middle of a polygon's area, and twice the area; its first point for one without any.
#[must_use]
pub fn centre(ring: &[V2]) -> (V2, f64) {
    let Some(o) = ring.first().copied() else { return ([0.0; 2], 0.0) };
    let (mut area, mut x, mut y) = (0.0, 0.0, 0.0);
    for w in ring.windows(2) {
        let (a, b) = ([w[0][0] - o[0], w[0][1] - o[1]], [w[1][0] - o[0], w[1][1] - o[1]]);
        let twice = a[0] * b[1] - a[1] * b[0];
        area += twice;
        x += (a[0] + b[0]) * twice;
        y += (a[1] + b[1]) * twice;
    }
    if area == 0.0 { (o, 0.0) } else { ([o[0] + x / (3.0 * area), o[1] + y / (3.0 * area)], area.abs()) }
}

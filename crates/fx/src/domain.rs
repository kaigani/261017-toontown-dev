//! Regions and surfaces particles are born in, leave and strike (06 §4.3). Positions are in particle units; `+ - * /`
//! and `sqrt` only, with the product's own sine and cosine.

use tt_anim::num::{cos_deg, sin_deg};

use crate::rng::Rng;

/// A point or a vector: east, north, front.
pub type V3 = [f64; 3];

/// How far from a line or a surface a point still counts as on it.
const ON: f64 = 1e-6;

pub(crate) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub(crate) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub(crate) fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// `a` at length 1; `None` when it has none.
pub(crate) fn unit(a: V3) -> Option<V3> {
    let l = length(a);
    (l > 1e-12 && l.is_finite()).then(|| scale(a, 1.0 / l))
}

/// Two directions at right angles to unit vector `n` and to each other.
fn across(n: V3) -> (V3, V3) {
    let helper = if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = unit(cross(helper, n)).unwrap_or([1.0, 0.0, 0.0]);
    (u, cross(n, u))
}

/// A direction inside the cone of half-angle `spread` degrees around unit vector `axis`, every part of the cap alike.
pub fn direction(axis: V3, spread: f64, rng: &mut Rng) -> V3 {
    let cos = 1.0 - rng.unit() * (1.0 - cos_deg(spread.clamp(0.0, 180.0)));
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let turn = 360.0 * rng.unit();
    let (u, v) = across(axis);
    add(scale(axis, cos), add(scale(u, sin * cos_deg(turn)), scale(v, sin * sin_deg(turn))))
}

/// Where a way crosses a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// The part of the way before it, 0 to 1.
    pub at: f64,
    /// The surface's normal there, on the side the way came from.
    pub normal: V3,
}

/// A place in the effect's own space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Domain {
    /// One point.
    Point(V3),
    /// The line between two points.
    Line(V3, V3),
    /// The triangle of three points.
    Triangle(V3, V3, V3),
    /// The parallelogram from a corner along two sides.
    Rectangle {
        /// A corner.
        corner: V3,
        /// One side.
        u: V3,
        /// The other side.
        v: V3,
    },
    /// A flat disc.
    Disc {
        /// Its centre.
        centre: V3,
        /// Its normal, of length 1.
        normal: V3,
        /// Its radius.
        radius: f64,
    },
    /// An endless plane. Inside is on it or behind its normal: what is below a floor. A random point is in the disc of
    /// radius 1 around `point`, because an endless plane has no even choice.
    Plane {
        /// A point of it.
        point: V3,
        /// Its normal, of length 1.
        normal: V3,
    },
    /// An upright box between its least and its greatest corner.
    Box(V3, V3),
    /// A cylinder between the centres of its ends.
    Cylinder {
        /// One end.
        from: V3,
        /// The other end.
        to: V3,
        /// Its radius.
        radius: f64,
    },
    /// A cone from its tip to the centre of its base.
    Cone {
        /// The tip.
        tip: V3,
        /// The base's centre.
        base: V3,
        /// The base's radius.
        radius: f64,
    },
    /// A ball.
    Sphere {
        /// Its centre.
        centre: V3,
        /// Its radius.
        radius: f64,
    },
}

/// A random point of the disc of radius `radius` around `centre` at right angles to `normal`.
fn on_disc(centre: V3, normal: V3, radius: f64, rng: &mut Rng) -> V3 {
    let r = radius * rng.unit().sqrt();
    let turn = 360.0 * rng.unit();
    let (u, v) = across(normal);
    add(centre, add(scale(u, r * cos_deg(turn)), scale(v, r * sin_deg(turn))))
}

/// The greatest of three numbers of [0, 1): spread as the cube root of one, without a cube root.
fn cube(rng: &mut Rng) -> f64 {
    let (a, b, c) = (rng.unit(), rng.unit(), rng.unit());
    a.max(b).max(c)
}

/// `p` as a part of the way along `u` and `v` from `corner`, and its distance from their plane.
fn flat(corner: V3, u: V3, v: V3, p: V3) -> Option<(f64, f64, f64)> {
    let d = sub(p, corner);
    let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
    let det = uu * vv - uv * uv;
    if det <= 1e-18 {
        return None;
    }
    let (du, dv) = (dot(d, u), dot(d, v));
    let (a, b) = ((du * vv - dv * uv) / det, (dv * uu - du * uv) / det);
    Some((a, b, length(sub(d, add(scale(u, a), scale(v, b))))))
}

/// `p`'s part of the way from `from` to `to` (0 when they are one point) and its distance from that axis.
fn axis(from: V3, to: V3, p: V3) -> (f64, f64) {
    let (d, q) = (sub(to, from), sub(p, from));
    let dd = dot(d, d);
    let t = if dd > 0.0 { dot(q, d) / dd } else { 0.0 };
    (t, length(sub(q, scale(d, t))))
}

impl Domain {
    /// A random point of it, every part alike (but a plane's: see [`Self::Plane`]).
    pub fn point(&self, rng: &mut Rng) -> V3 {
        match *self {
            Self::Point(p) => p,
            Self::Line(a, b) => add(a, scale(sub(b, a), rng.unit())),
            Self::Triangle(a, b, c) => {
                let (mut s, mut t) = (rng.unit(), rng.unit());
                if s + t > 1.0 {
                    (s, t) = (1.0 - s, 1.0 - t);
                }
                add(a, add(scale(sub(b, a), s), scale(sub(c, a), t)))
            }
            Self::Rectangle { corner, u, v } => {
                let (s, t) = (rng.unit(), rng.unit());
                add(corner, add(scale(u, s), scale(v, t)))
            }
            Self::Disc { centre, normal, radius } => on_disc(centre, normal, radius, rng),
            Self::Plane { point, normal } => on_disc(point, normal, 1.0, rng),
            Self::Box(a, b) => {
                let (x, y, z) = (rng.range(a[0], b[0]), rng.range(a[1], b[1]), rng.range(a[2], b[2]));
                [x, y, z]
            }
            Self::Cylinder { from, to, radius } => {
                let along = rng.unit();
                let d = sub(to, from);
                on_disc(add(from, scale(d, along)), unit(d).unwrap_or([0.0, 1.0, 0.0]), radius, rng)
            }
            Self::Cone { tip, base, radius } => {
                let along = cube(rng);
                let d = sub(base, tip);
                on_disc(add(tip, scale(d, along)), unit(d).unwrap_or([0.0, 1.0, 0.0]), radius * along, rng)
            }
            Self::Sphere { centre, radius } => {
                let far = cube(rng) * radius;
                add(centre, scale(direction([0.0, 1.0, 0.0], 180.0, rng), far))
            }
        }
    }

    /// Whether `p` is inside it, its edge included; on it, for what has no thickness.
    #[must_use]
    pub fn contains(&self, p: V3) -> bool {
        match *self {
            Self::Point(q) => length(sub(p, q)) <= ON,
            Self::Line(a, b) => {
                let (t, far) = axis(a, b, p);
                (0.0..=1.0).contains(&t) && far <= ON
            }
            Self::Triangle(a, b, c) => flat(a, sub(b, a), sub(c, a), p)
                .is_some_and(|(s, t, far)| s >= -ON && t >= -ON && s + t <= 1.0 + ON && far <= ON),
            Self::Rectangle { corner, u, v } => flat(corner, u, v, p)
                .is_some_and(|(s, t, far)| (-ON..=1.0 + ON).contains(&s) && (-ON..=1.0 + ON).contains(&t) && far <= ON),
            Self::Disc { centre, normal, radius } => {
                let d = sub(p, centre);
                dot(d, normal).abs() <= ON && length(d) <= radius + ON
            }
            Self::Plane { point, normal } => dot(sub(p, point), normal) <= ON,
            Self::Box(a, b) => (0..3).all(|i| p[i] >= a[i] && p[i] <= b[i]),
            Self::Cylinder { from, to, radius } => {
                let (t, far) = axis(from, to, p);
                (0.0..=1.0).contains(&t) && far <= radius
            }
            Self::Cone { tip, base, radius } => {
                let (t, far) = axis(tip, base, p);
                (0.0..=1.0).contains(&t) && far <= radius * t
            }
            Self::Sphere { centre, radius } => length(sub(p, centre)) <= radius,
        }
    }

    /// Where the way from `a` to `b` crosses it, for a surface: a triangle, a rectangle, a disc or a plane (collision
    /// surfaces have no thickness, 06 line 665). A way that starts on the surface crosses it when it goes through to the
    /// other side of a plane, and one that only touches it at its end has arrived. `None` for anything else.
    #[must_use]
    pub fn crossing(&self, a: V3, b: V3) -> Option<Crossing> {
        let (point, normal) = match *self {
            Self::Plane { point, normal } | Self::Disc { centre: point, normal, .. } => (point, normal),
            Self::Rectangle { corner, u, v } => (corner, unit(cross(u, v))?),
            Self::Triangle(p, q, r) => (p, unit(cross(sub(q, p), sub(r, p)))?),
            _ => return None,
        };
        let (from, to) = (dot(sub(a, point), normal), dot(sub(b, point), normal));
        // A plane is struck from the side of its normal only: what is below a floor is below it. The others have two.
        let one_sided = matches!(self, Self::Plane { .. });
        let crosses = (from >= 0.0 && to < 0.0) || (from > 0.0 && to <= 0.0);
        let crosses_back = !one_sided && ((from <= 0.0 && to > 0.0) || (from < 0.0 && to >= 0.0));
        if !crosses && !crosses_back {
            return None;
        }
        let at = from / (from - to);
        let hit = add(a, scale(sub(b, a), at));
        let inside = one_sided || {
            // The hit is on the surface but for rounding: bring it there before the test of its edge.
            let off = dot(sub(hit, point), normal);
            self.contains(sub(hit, scale(normal, off)))
        };
        inside.then(|| Crossing { at, normal: if crosses { normal } else { scale(normal, -1.0) } })
    }
}

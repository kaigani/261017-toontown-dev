//! Pick geometry of the scene views (05 §3.5 lines 353-358; M6 C6.1; design note 2 §3): distances from a view point to
//! the outlines, polylines and symbols the views draw, in view pixels. One set of functions for the kernel's gestures
//! and `inspect.hitTest`.

use crate::canvas::SceneOrthoCamera;

/// The radius of a camera symbol's pick disc in a Top or Side view, view pixels (design note 1 §4).
pub(crate) const CAMERA_PX: f64 = 8.0;

/// The distance from `p` to the segment `a`-`b`.
#[must_use]
pub(crate) fn dist_to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qy) = (a[0] + t * dx, a[1] + t * dy);
    (p[0] - qx).hypot(p[1] - qy)
}

/// Whether `p` lies inside the convex quadrilateral `q` (either winding) or within `tol` of its outline. A cel seen
/// edge-on is a degenerate quadrilateral: only the outline test applies.
#[must_use]
pub(crate) fn near_outline(q: &[[f64; 2]; 4], p: [f64; 2], tol: f64) -> bool {
    if (0..4).any(|i| dist_to_segment(p, q[i], q[(i + 1) % 4]) <= tol) {
        return true;
    }
    let cross = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let s: Vec<f64> = (0..4).map(|i| cross(q[i], q[(i + 1) % 4])).collect();
    s.iter().all(|v| *v > 0.0) || s.iter().all(|v| *v < 0.0)
}

/// Whether `p` lies within `tol` of polyline `pts`.
#[must_use]
pub(crate) fn near_polyline(pts: &[[f64; 2]], p: [f64; 2], tol: f64) -> bool {
    match pts {
        [] => false,
        [a] => (p[0] - a[0]).hypot(p[1] - a[1]) <= tol,
        _ => pts.windows(2).any(|w| dist_to_segment(p, w[0], w[1]) <= tol),
    }
}

/// Whether `p` picks a camera of a Top or Side view: its symbol (a disc of [`CAMERA_PX`]) or a wedge edge within the
/// pick tolerance.
#[must_use]
pub(crate) fn near_camera(c: &SceneOrthoCamera, p: [f64; 2]) -> bool {
    let tol = crate::scene_gesture::PICK_PX;
    (p[0] - c.position[0]).hypot(p[1] - c.position[1]) <= CAMERA_PX
        || c.wedge.iter().any(|e| dist_to_segment(p, c.position, *e) <= tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_on_cel_is_picked_near_its_line_only() {
        let q = [[0.0, 10.0], [100.0, 10.0], [100.0, 10.0], [0.0, 10.0]];
        assert!(near_outline(&q, [50.0, 13.9], 4.0));
        assert!(!near_outline(&q, [50.0, 14.1], 4.0));
        assert!(!near_outline(&q, [105.0, 10.0], 4.0));
    }

    #[test]
    fn a_quadrilateral_contains_its_inside() {
        let q = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(near_outline(&q, [5.0, 5.0], 0.0));
        let r = [[0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]];
        assert!(near_outline(&r, [5.0, 5.0], 0.0));
        assert!(!near_outline(&q, [15.0, 5.0], 4.0));
    }

    #[test]
    fn a_polyline_is_picked_within_the_tolerance() {
        let pts = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert!(near_polyline(&pts, [12.0, 5.0], 4.0));
        assert!(!near_polyline(&pts, [15.0, 5.0], 4.0));
    }
}

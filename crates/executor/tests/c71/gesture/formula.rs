//! Design note §4's formula against hand-worked matrices: every handle of every kind, constrain and alternate, and the
//! least axis length.

use tt_executor::fill_gesture::{FillHandle, fill_drag};
use tt_executor::gesture::{MIN_SCALE, Mods};
use tt_executor::shell::Point;
use tt_model::entities::palette::SwatchKind;

const NONE: Mods = Mods { constrain: false, alternate: false, temp_select: false };
const SHIFT: Mods = Mods { constrain: true, alternate: false, temp_select: false };
const ALT: Mods = Mods { constrain: false, alternate: true, temp_select: false };

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn close(a: [f64; 6], b: [f64; 6], what: &str) {
    assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-9), "{what}: {a:?} != {b:?}");
}

/// Linear `[100, 0, 0, 60, 300, 300]`: start (300, 330), end (400, 330), the axis ratio 0.6.
#[test]
fn linear_handles() {
    let k = SwatchKind::LinearGradient;
    let m = [100.0, 0.0, 0.0, 60.0, 300.0, 300.0];
    // The end to (450, 330): X = (150, 0), Y = 0.6 X turned a quarter, the start fixed.
    let end = fill_drag(k, m, FillHandle::End, p(400.0, 330.0), p(450.0, 330.0), NONE).unwrap();
    assert_eq!(end, [150.0, 0.0, 0.0, 90.0, 300.0, 285.0]);
    // The start to (300, 230): X = E - p = (100, 100), Y = 0.6 (-100, 100), the end fixed.
    let start = fill_drag(k, m, FillHandle::Start, p(300.0, 330.0), p(300.0, 230.0), NONE).unwrap();
    assert_eq!(start, [100.0, 100.0, -60.0, 60.0, 330.0, 200.0]);
    let (s, e) = ((start[4] + start[2] / 2.0, start[5] + start[3] / 2.0), (330.0 + 100.0 - 30.0, 200.0 + 100.0 + 30.0));
    assert_eq!((s, e), ((300.0, 230.0), (400.0, 330.0)), "the start moved, the end stayed");
    // The axis moves the whole mapping.
    let axis = fill_drag(k, m, FillHandle::Axis, p(350.0, 330.0), p(360.0, 335.0), NONE).unwrap();
    assert_eq!(axis, [100.0, 0.0, 0.0, 60.0, 310.0, 305.0]);
    // A Y axis on the other side of X stays on its side.
    let flipped = [100.0, 0.0, 0.0, -60.0, 300.0, 360.0];
    let r = fill_drag(k, flipped, FillHandle::End, p(400.0, 330.0), p(400.0, 430.0), NONE).unwrap();
    assert_eq!(r, [100.0, 100.0, 60.0, -60.0, 270.0, 360.0]);
}

/// Radial `[200, 0, 0, 200, 0, 0]`: centre (100, 100), radius handle (200, 100), second axis (100, 200).
#[test]
fn radial_handles() {
    let k = SwatchKind::RadialGradient;
    let m = [200.0, 0.0, 0.0, 200.0, 0.0, 0.0];
    let turned = fill_drag(k, m, FillHandle::Radius, p(200.0, 100.0), p(100.0, 200.0), NONE).unwrap();
    assert_eq!(turned, [0.0, 200.0, -200.0, 0.0, 200.0, 0.0], "a quarter turn about the centre");
    let doubled = fill_drag(k, m, FillHandle::Radius, p(200.0, 100.0), p(300.0, 100.0), NONE).unwrap();
    assert_eq!(doubled, [400.0, 0.0, 0.0, 400.0, -100.0, -100.0], "twice the radius about the centre");
    let half = fill_drag(k, m, FillHandle::SecondAxis, p(100.0, 200.0), p(130.0, 150.0), NONE).unwrap();
    assert_eq!(half, [200.0, 0.0, 0.0, 100.0, 0.0, 50.0], "the second axis halved: elliptical");
    let centre = fill_drag(k, m, FillHandle::Centre, p(100.0, 100.0), p(90.0, 120.0), NONE).unwrap();
    assert_eq!(centre, [200.0, 0.0, 0.0, 200.0, -10.0, 20.0]);
    // Constrain and alternate change nothing on a radial handle.
    for mods in [SHIFT, ALT] {
        assert_eq!(fill_drag(k, m, FillHandle::Radius, p(200.0, 100.0), p(300.0, 100.0), mods), Some(doubled));
    }
}

/// Texture `[100, 0, 0, -50, 0, 50]` (upright, its top-left at (0, 50)): corners (0, 50), (100, 50), (100, 0), (0, 0).
#[test]
fn texture_corners_sides_and_moves() {
    let k = SwatchKind::Texture;
    let m = [100.0, 0.0, 0.0, -50.0, 0.0, 50.0];
    // Corner (1, 1) at (100, 0) by (+50, -50): about the opposite corner (0, 50), X x1.5, Y x2.
    let c = fill_drag(k, m, FillHandle::Corner(2), p(100.0, 0.0), p(150.0, -50.0), NONE).unwrap();
    assert_eq!(c, [150.0, 0.0, 0.0, -100.0, 0.0, 50.0]);
    // Constrain: the larger factor for both.
    let c = fill_drag(k, m, FillHandle::Corner(2), p(100.0, 0.0), p(150.0, -50.0), SHIFT).unwrap();
    assert_eq!(c, [200.0, 0.0, 0.0, -100.0, 0.0, 50.0]);
    // Corner (0, 0) at (0, 50) by (-10, +10): about (100, 0).
    let c = fill_drag(k, m, FillHandle::Corner(0), p(0.0, 50.0), p(-10.0, 60.0), NONE).unwrap();
    close(c, [110.0, 0.0, 0.0, -60.0, -10.0, 60.0], "corner (0, 0)");
    // Side u = 1 by (+20, +7): X stretched x1.2 about the side u = 0; with alternate, skewed by the 7 along it.
    let s = fill_drag(k, m, FillHandle::Side(1), p(100.0, 25.0), p(120.0, 32.0), NONE).unwrap();
    close(s, [120.0, 0.0, 0.0, -50.0, 0.0, 50.0], "side u = 1");
    let s = fill_drag(k, m, FillHandle::Side(1), p(100.0, 25.0), p(120.0, 32.0), ALT).unwrap();
    close(s, [100.0, 7.0, 0.0, -50.0, 0.0, 50.0], "side u = 1, skewed");
    // Side v = 0 (at y 50) up by 10: Y x1.2 about the side v = 1 (at y 0).
    let s = fill_drag(k, m, FillHandle::Side(0), p(50.0, 50.0), p(50.0, 60.0), NONE).unwrap();
    close(s, [100.0, 0.0, 0.0, -60.0, 0.0, 60.0], "side v = 0");
    // Side v = 0 with alternate, by 10 along it: the side moves along X, the side v = 1 stays.
    let s = fill_drag(k, m, FillHandle::Side(0), p(50.0, 50.0), p(60.0, 50.0), ALT).unwrap();
    close(s, [100.0, 0.0, -10.0, -50.0, 10.0, 50.0], "side v = 0, skewed");
    let mv = fill_drag(k, m, FillHandle::Move, p(50.0, 25.0), p(55.0, 20.0), NONE).unwrap();
    assert_eq!(mv, [100.0, 0.0, 0.0, -50.0, 5.0, 45.0]);
}

/// Rotation about the frame's centre (50, 25); with constrain, to 15-degree steps.
#[test]
fn texture_rotation() {
    let k = SwatchKind::Texture;
    let m = [100.0, 0.0, 0.0, -50.0, 0.0, 50.0];
    let r = fill_drag(k, m, FillHandle::Rotate, p(110.0, 25.0), p(50.0, 85.0), NONE).unwrap();
    close(r, [0.0, 100.0, 50.0, 0.0, 25.0, -25.0], "a quarter turn");
    // 50 degrees snaps to 45.
    let (c50, s50) = (50f64.to_radians().cos(), 50f64.to_radians().sin());
    let to = p(50.0 + 60.0 * c50, 25.0 + 60.0 * s50);
    let r = fill_drag(k, m, FillHandle::Rotate, p(110.0, 25.0), to, SHIFT).unwrap();
    let h = std::f64::consts::FRAC_1_SQRT_2;
    let (x, y) = ([100.0 * h, 100.0 * h], [50.0 * h, -50.0 * h]);
    let o = [50.0 - x[0] / 2.0 - y[0] / 2.0, 25.0 - x[1] / 2.0 - y[1] / 2.0];
    close(r, [x[0], x[1], y[0], y[1], o[0], o[1]], "snapped to 45 degrees");
    // A rotation about the centre itself has no angle: nothing.
    assert_eq!(fill_drag(k, m, FillHandle::Rotate, p(50.0, 25.0), p(60.0, 25.0), NONE), None);
}

/// A drag that would collapse an axis holds it at [`MIN_SCALE`] drawing units, in its own direction.
#[test]
fn axes_are_held_at_the_least_length() {
    let len = |v: (f64, f64)| (v.0 * v.0 + v.1 * v.1).sqrt();
    let t = [100.0, 0.0, 0.0, -50.0, 0.0, 50.0];
    // Corner (1, 1) onto the opposite corner.
    let c = fill_drag(SwatchKind::Texture, t, FillHandle::Corner(2), p(100.0, 0.0), p(0.0, 50.0), NONE).unwrap();
    assert!((len((c[0], c[1])) - MIN_SCALE).abs() < 1e-15 && c[0] > 0.0, "{c:?}");
    assert!((len((c[2], c[3])) - MIN_SCALE).abs() < 1e-15 && c[3] < 0.0, "{c:?}");
    assert_eq!((c[4], c[5]), (0.0, 50.0), "the opposite corner stays");
    // The linear end onto its start.
    let l = [100.0, 0.0, 0.0, 60.0, 300.0, 300.0];
    let c = fill_drag(SwatchKind::LinearGradient, l, FillHandle::End, p(400.0, 330.0), p(300.0, 330.0), NONE).unwrap();
    assert!((len((c[0], c[1])) - MIN_SCALE).abs() < 1e-15 && c[0] > 0.0, "{c:?}");
    assert!(len((c[2], c[3])) >= MIN_SCALE, "{c:?}");
    // The radial second axis past the centre.
    let r = [200.0, 0.0, 0.0, 200.0, 0.0, 0.0];
    let c =
        fill_drag(SwatchKind::RadialGradient, r, FillHandle::SecondAxis, p(100.0, 200.0), p(100.0, 0.0), NONE).unwrap();
    assert!((len((c[2], c[3])) - MIN_SCALE).abs() < 1e-15 && c[3] > 0.0, "{c:?}");
    // A degenerate frame (collinear axes) gives nothing.
    let flat = [1.0, 0.0, 2.0, 0.0, 0.0, 0.0];
    assert_eq!(fill_drag(SwatchKind::Texture, flat, FillHandle::Corner(2), p(3.0, 0.0), p(4.0, 1.0), NONE), None);
    // A handle of another kind gives nothing.
    assert_eq!(fill_drag(SwatchKind::Texture, t, FillHandle::Radius, p(0.0, 0.0), p(1.0, 1.0), NONE), None);
}

/// Finding SB-11 (ruling G-16 item 10): a constrained corner collapsed onto its opposite corner keeps one common factor
/// at the lower bound, so the 2:1 proportion holds. Texture `[100, 0, 0, 50, 0, 0]`, corner (1, 1) at (100, 50) to
/// (0, 0): both factors are 0; the least common factor is MIN_SCALE / 50 (the shorter axis), so X is 2 MIN_SCALE long
/// and Y MIN_SCALE, about the fixed corner (0, 0).
#[test]
fn a_constrained_corner_keeps_one_factor_at_the_least_length() {
    let k = SwatchKind::Texture;
    let m = [100.0, 0.0, 0.0, 50.0, 0.0, 0.0];
    let c = fill_drag(k, m, FillHandle::Corner(2), p(100.0, 50.0), p(0.0, 0.0), SHIFT).unwrap();
    close(c, [2.0 * MIN_SCALE, 0.0, 0.0, MIN_SCALE, 0.0, 0.0], "constrained collapse");
    // Without constrain each axis is held at the least length on its own (the proportion is not asked for).
    let c = fill_drag(k, m, FillHandle::Corner(2), p(100.0, 50.0), p(0.0, 0.0), NONE).unwrap();
    close(c, [MIN_SCALE, 0.0, 0.0, MIN_SCALE, 0.0, 0.0], "unconstrained collapse");
    // Past the opposite corner, constrained: a negative common factor at the bound, flipped about the fixed corner.
    let c = fill_drag(k, m, FillHandle::Corner(2), p(100.0, 50.0), p(-0.0005, -0.0005), SHIFT).unwrap();
    close(c, [-2.0 * MIN_SCALE, 0.0, 0.0, -MIN_SCALE, 0.0, 0.0], "constrained, flipped");
}

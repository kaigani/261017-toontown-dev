//! The Shake effect's motion (06 §3.6): each amplitude keyframe restarts a decaying oscillation.

use crate::num::sin_deg;

/// The displacement (fields) `[x, y, z]` at cycle frame `t`, along every axis; the caller keeps those the effect moves
/// along. `d = A 2^(-(t - k) / half_life) sin(360 (t - k) / wave_time + phase)` with the phases 0, 90 and 45 degrees.
/// `impulse` is the keyframe in force and its amplitude ([`impulse`]).
#[must_use]
pub fn displacement(t: f64, (k, amplitude): (f64, f64), wave_time: f64, half_life: f64) -> [f64; 3] {
    let since = (t - k).max(0.0);
    let reach = amplitude * libm::exp2(-since / half_life);
    // The whole cycles are taken off first, so a long shake keeps its phase exactly.
    let turn = 360.0 * (since % wave_time) / wave_time;
    [0.0, 90.0, 45.0].map(|phase| reach * sin_deg(turn + phase))
}

/// The impulse in force at cycle frame `t`: the latest keyframe at or before `t`, else the effect's first frame with
/// the amplitude there. `keys` are the amplitude's keyframes in order; `at` evaluates the amplitude at a frame.
#[must_use]
pub fn impulse(t: f64, keys: impl Iterator<Item = f64>, at: impl Fn(f64) -> f64) -> (f64, f64) {
    let k = keys.take_while(|k| *k <= t).last().unwrap_or(1.0);
    (k, at(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shake_swings_decays_and_starts_again_at_each_key() {
        let close = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-12);
        let half = 0.5_f64.sqrt();
        // Wave time 4, half-life 6, amplitude 0.5: at its first frame x is at rest, y at its peak.
        let first = (1.0, 0.5);
        assert!(close(displacement(1.0, first, 4.0, 6.0), [0.0, 0.5, 0.5 * half]));
        let one = 0.5 * 2.0_f64.powf(-1.0 / 6.0);
        assert!(close(displacement(2.0, first, 4.0, 6.0), [one, 0.0, one * half]));
        assert!(close(displacement(7.0, first, 4.0, 6.0), [0.0, -0.25, -0.25 * half]), "one half-life, half a turn on");
        // Keys at 3 and 9: before the first the effect's first frame counts, with the amplitude held there.
        let keys = [3.0, 9.0];
        let amplitude = |f: f64| if f < 9.0 { 2.0 } else { 1.0 };
        let at = |t| impulse(t, keys.iter().copied(), amplitude);
        assert_eq!(
            (at(2.0), at(3.0), at(8.5), at(9.0), at(50.0)),
            ((1.0, 2.0), (3.0, 2.0), (3.0, 2.0), (9.0, 1.0), (9.0, 1.0))
        );
    }
}

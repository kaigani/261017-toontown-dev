//! The mix's protection from wrap-around (07 D5, line 1028): a stateless soft knee from −1 dBFS. `|x| ≤ k` passes
//! with `k = 10^(−1/20)`; above it `y = sign(x)·(k + (1 − k)·u/(1 + u))` with `u = (|x| − k)/(1 − k)`, which approaches
//! but never reaches full scale. Rational arithmetic only and no look-ahead, so any block renders the same samples
//! wherever it starts. An export's hard clip is M10's.

/// `10^(−1/20)`, −1 dBFS (the decimal is the correctly rounded value, a constant so no logarithm runs).
pub const KNEE: f32 = 0.891_250_9;

/// The largest `f32` below 1 (`1 - 2^-24`): the limiter's ceiling. In `f32` the curve rounds to 1 once `1 + u` rounds to
/// `u` (from about `|x| = 2^24`), and an infinite input or an overflowing sum of finite ones has `u` infinite; both stop
/// here instead (C81A-R1S-04).
pub const CEILING: f32 = 1.0 - f32::EPSILON / 2.0;

/// One sample through the limiter.
#[must_use]
pub fn limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= KNEE || a.is_nan() {
        return if x.is_nan() { 0.0 } else { x };
    }
    let u = (a - KNEE) / (1.0 - KNEE);
    let shaped = if u.is_finite() { KNEE + (1.0 - KNEE) * (u / (1.0 + u)) } else { CEILING };
    let shaped = shaped.min(CEILING);
    if x < 0.0 { -shaped } else { shaped }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knee_passes_below_and_bends_above_without_reaching_full_scale() {
        assert_eq!(limit(0.5), 0.5);
        assert_eq!(limit(-KNEE), -KNEE);
        assert!(limit(1.0) < 1.0 && limit(1.0) > KNEE);
        assert!(limit(100.0) < 1.0);
        assert_eq!(limit(-2.0), -limit(2.0));
        // The curve's value at twice the knee's headroom: u = 1, so y = k + (1 − k)/2.
        let x = KNEE + (1.0 - KNEE);
        assert!((limit(x) - (KNEE + (1.0 - KNEE) * 0.5)).abs() < 1e-6);
        assert_eq!(limit(f32::NAN), 0.0);
        assert!(limit(f32::INFINITY) <= 1.0);
        // Monotonic.
        let mut prev = 0.0;
        for i in 0..4_000 {
            let y = limit(i as f32 / 1_000.0);
            assert!(y >= prev);
            prev = y;
        }
    }
}

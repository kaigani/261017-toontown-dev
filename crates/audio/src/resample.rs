//! The one resampler (design note 1 §5; H-2): a polyphase windowed-sinc filter of 32 taps and 256 phases, its
//! coefficients built once per source rate with the deterministic maths of [`crate::num`] (Kaiser window, β = 8), each
//! phase normalised to a gain of exactly 1 at DC. Between two phases the coefficients are interpolated linearly. The
//! taps are summed in one fixed order in f32, with no fused multiply-add and no SIMD, so a resampled block is the same
//! on every system.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::num;

/// Taps of the filter.
pub const TAPS: usize = 32;
/// Phases tabulated between two source frames.
pub const PHASES: usize = 256;
/// The Kaiser window's shape.
const BETA: f64 = 8.0;
/// The cutoff as a share of the lower Nyquist frequency.
const GUARD: f64 = 0.95;

/// The coefficients for one rate ratio: `PHASES + 1` rows of `TAPS`.
#[derive(Debug, Clone, PartialEq)]
pub struct Kernel {
    rows: Vec<f32>,
}

impl Kernel {
    /// The kernel converting `source` Hz to `target` Hz.
    #[must_use]
    pub fn new(source: u32, target: u32) -> Self {
        let fc = GUARD * (f64::from(target) / f64::from(source)).min(1.0);
        let half = (TAPS / 2) as f64;
        let i0b = num::bessel_i0(BETA);
        let mut rows = Vec::with_capacity((PHASES + 1) * TAPS);
        for p in 0..=PHASES {
            let frac = p as f64 / PHASES as f64;
            let mut row = [0.0_f64; TAPS];
            let mut sum = 0.0_f64;
            for (k, c) in row.iter_mut().enumerate() {
                // Tap k reads source frame i − 15 + k for a position i + frac.
                let x = frac + (half - 1.0) - k as f64;
                let t = x / half;
                let w = if t.abs() < 1.0 { num::bessel_i0(BETA * num::sqrt(1.0 - t * t)) / i0b } else { 0.0 };
                *c = fc * num::sinc(fc * x) * w;
                sum += *c;
            }
            rows.extend(row.iter().map(|c| (c / sum) as f32));
        }
        Self { rows }
    }

    /// The coefficient of tap `k` at the fractional position `frac` in `[0, 1)`.
    fn row(&self, p: usize) -> &[f32] {
        self.rows.get(p * TAPS..(p + 1) * TAPS).unwrap_or_default()
    }

    /// The interpolated value at `frac` of the 32 frames `taps` of one channel (frames `i − 15 … i + 16`, `stride`
    /// samples apart, channel offset applied by the caller).
    pub(crate) fn apply(&self, frac: f64, taps: &[f32], stride: usize) -> f32 {
        sum(&self.coefficients(frac), taps, stride)
    }

    /// [`Kernel::apply`] for both channels of stereo frames `taps` (interleaved), the coefficients interpolated once.
    pub(crate) fn apply_stereo(&self, frac: f64, taps: &[f32]) -> (f32, f32) {
        let c = self.coefficients(frac);
        (sum(&c, taps, 2), sum(&c, taps.get(1..).unwrap_or_default(), 2))
    }

    /// The 32 coefficients at `frac`: the two nearest phases' interpolated linearly (a missing one counts as 0).
    fn coefficients(&self, frac: f64) -> [f32; TAPS] {
        let scaled = frac * PHASES as f64;
        let p = (scaled as usize).min(PHASES - 1);
        let w = (scaled - p as f64) as f32;
        let (a, b) = (self.row(p), self.row(p + 1));
        let mut c = [0.0_f32; TAPS];
        let zeros = || std::iter::repeat(0.0_f32);
        for (c, (ca, cb)) in c.iter_mut().zip(a.iter().copied().chain(zeros()).zip(b.iter().copied().chain(zeros()))) {
            *c = ca + w * (cb - ca);
        }
        c
    }
}

/// The taps summed in order, `stride` samples apart (a missing frame counts as 0).
fn sum(c: &[f32; TAPS], taps: &[f32], stride: usize) -> f32 {
    let taps = taps.iter().step_by(stride.max(1)).copied().chain(std::iter::repeat(0.0_f32));
    let mut acc = 0.0_f32;
    for (c, x) in c.iter().zip(taps) {
        acc += c * x;
    }
    acc
}

/// The kernel for a source rate converted to `target`, built once per process.
#[must_use]
pub fn kernel(source: u32, target: u32) -> Arc<Kernel> {
    type Kernels = Mutex<BTreeMap<(u32, u32), Arc<Kernel>>>;
    static KERNELS: OnceLock<Kernels> = OnceLock::new();
    let map = KERNELS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut guard = match map.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.entry((source, target)).or_insert_with(|| Arc::new(Kernel::new(source, target))).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_phase_has_unit_gain_and_phase_zero_centres_on_the_frame() {
        let k = Kernel::new(44_100, 48_000);
        for p in [0, 1, 128, 256] {
            let s: f32 = k.row(p).iter().sum();
            assert!((s - 1.0).abs() < 1e-6, "phase {p}: {s}");
        }
        // Phase 0 centres on the frame itself (tap 15), symmetric about it.
        let r0 = k.row(0);
        assert!(r0.iter().enumerate().all(|(i, c)| i == 15 || *c < r0[15]));
        for d in 1..15 {
            assert!((r0[15 - d] - r0[15 + d]).abs() < 1e-7);
        }
    }

    #[test]
    fn a_sine_resampled_matches_the_analytic_sine() {
        let (src, dst, f) = (44_100.0_f64, 48_000.0_f64, 441.0_f64);
        let k = Kernel::new(44_100, 48_000);
        let source: Vec<f32> = (0..4_000).map(|i| num::sin(2.0 * num::PI * f * f64::from(i) / src) as f32).collect();
        let mut worst = 0.0_f64;
        for n in 200..3_000_u32 {
            let pos = f64::from(n) * src / dst;
            let i = pos.floor() as usize;
            let taps = &source[i - 15..i + 17];
            let got = f64::from(k.apply(pos - pos.floor(), taps, 1));
            let want = num::sin(2.0 * num::PI * f * f64::from(n) / dst);
            worst = worst.max((got - want).abs());
        }
        assert!(worst < 1e-4, "worst error {worst}");
    }
}

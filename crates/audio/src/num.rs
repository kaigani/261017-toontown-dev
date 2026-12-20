//! Deterministic maths for the engine (design note 1 §2, §5; H-2): the pure-software `libm` port (the same pin as
//! `tt-anim`), so the resampler's coefficients, the fade tables and every dB value are the same on both systems. No
//! `std` transcendental appears in any result, and no fused multiply-add is used anywhere in the engine.

/// π.
pub const PI: f64 = std::f64::consts::PI;

/// Sine (radians).
#[must_use]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

/// Cosine (radians).
#[must_use]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

/// `sin(πx) / (πx)`, 1 at 0, exactly 0 at the other integers.
#[must_use]
pub fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    if x == x.trunc() {
        return 0.0;
    }
    let px = PI * x;
    sin(px) / px
}

/// The modified Bessel function of the first kind, order 0, by its power series (basic arithmetic only): the Kaiser
/// window's shape. The series converges for every argument the window uses (`x ≤ 20`) to within one unit in the last
/// place well before 64 terms.
#[must_use]
pub fn bessel_i0(x: f64) -> f64 {
    let q = (x * 0.5) * (x * 0.5);
    let mut term = 1.0_f64;
    let mut sum = 1.0_f64;
    let mut k = 1.0_f64;
    while k < 64.0 {
        term = term * q / (k * k);
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
        k += 1.0;
    }
    sum
}

/// Base-10 logarithm (dB values of the window's level readouts).
#[must_use]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}

/// Decibels of an amplitude ratio: `20·log10(a)`; `None` at 0 (silence has no dB value; callers answer `null`).
#[must_use]
pub fn db(amplitude: f64) -> Option<f64> {
    (amplitude > 0.0 && amplitude.is_finite()).then(|| 20.0 * log10(amplitude))
}

/// Square root (correctly rounded by IEEE 754 on every system; kept here so callers take every function from one place).
#[must_use]
pub fn sqrt(x: f64) -> f64 {
    libm::sqrt(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sinc_is_exact_at_the_integers() {
        assert_eq!(sinc(0.0), 1.0);
        for k in [-3.0, -1.0, 1.0, 2.0, 16.0] {
            assert_eq!(sinc(k), 0.0);
        }
        assert!((sinc(0.5) - 2.0 / PI).abs() < 1e-15);
    }

    #[test]
    fn bessel_i0_matches_known_values() {
        // Abramowitz and Stegun, table 9.8.
        assert!((bessel_i0(0.0) - 1.0).abs() < 1e-15);
        assert!((bessel_i0(1.0) - 1.266_065_877_752_008_4).abs() < 1e-14);
        assert!((bessel_i0(5.0) - 27.239_871_823_604_45).abs() < 1e-11);
        assert!((bessel_i0(10.0) - 2_815.716_628_466_254).abs() < 1e-8);
    }

    #[test]
    fn db_of_full_scale_is_zero_and_silence_has_none() {
        assert_eq!(db(1.0), Some(0.0));
        assert_eq!(db(0.0), None);
        assert!((db(0.5).unwrap_or(0.0) + 6.020_599_913_279_624).abs() < 1e-12);
    }
}

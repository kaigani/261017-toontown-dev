//! RGB ↔ HSB (03 §4.5, §6.2): hue 0–360 degrees, saturation and brightness 0–100. Only `+ − × ÷` and `round`, so
//! every platform gives the same result.

/// Hue (0 ≤ h < 360), saturation and brightness (0–100) of an 8-bit RGB colour.
#[must_use]
pub fn to_hsb(r: u8, g: u8, b: u8) -> (f64, f64, f64) {
    let (rf, gf, bf) = (f64::from(r), f64::from(g), f64::from(b));
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let brightness = max / 255.0 * 100.0;
    let saturation = if max > 0.0 { delta / max * 100.0 } else { 0.0 };
    let hue = if delta <= 0.0 {
        0.0
    } else if max == rf {
        60.0 * ((gf - bf) / delta)
    } else if max == gf {
        60.0 * ((bf - rf) / delta + 2.0)
    } else {
        60.0 * ((rf - gf) / delta + 4.0)
    };
    (wrap_hue(hue), saturation, brightness)
}

/// Wraps a hue into `[0, 360)`; a value that is not finite becomes 0.
#[must_use]
pub fn wrap_hue(h: f64) -> f64 {
    if !h.is_finite() {
        return 0.0;
    }
    let w = h.rem_euclid(360.0);
    // `rem_euclid` can return 360.0 for a tiny negative input after rounding.
    if w >= 360.0 { 0.0 } else { w }
}

/// The 8-bit RGB colour of a hue (any value, wrapped), saturation and brightness (clamped to 0–100), each channel
/// rounded to the nearest integer.
#[must_use]
pub fn from_hsb(h: f64, s: f64, b: f64) -> (u8, u8, u8) {
    let h = wrap_hue(h);
    let s = clamp(s, 0.0, 100.0) / 100.0;
    let v = clamp(b, 0.0, 100.0) / 100.0;
    let c = v * s;
    let hp = h / 60.0;
    // The sector 0–5 and the position inside it, without a float-to-int cast that could saturate.
    let sector = if hp < 1.0 {
        0
    } else if hp < 2.0 {
        1
    } else if hp < 3.0 {
        2
    } else if hp < 4.0 {
        3
    } else if hp < 5.0 {
        4
    } else {
        5
    };
    let frac = hp - f64::from(sector);
    let x = c * if sector % 2 == 0 { frac } else { 1.0 - frac };
    let (r1, g1, b1) = match sector {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    (channel((r1 + m) * 255.0), channel((g1 + m) * 255.0), channel((b1 + m) * 255.0))
}

/// `v` clamped to `lo..=hi`; a value that is not finite becomes `lo`.
#[must_use]
pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v.is_nan() { lo } else { v.clamp(lo, hi) }
}

/// A real channel value rounded to the nearest integer (ties away from zero) and clamped to 0–255. The value is
/// first snapped to a multiple of 1e-9 (the tie tolerance, ruling G-17 item 6), so a value whose exact form is a tie
/// is not decided by floating-point error (about 1e-13 here): grey 128 at brightness −50 is exactly 0.5 and gives 1,
/// whichever way the last bit of `0.49999…` fell, while 0.4999999 (blending 49.99999 % of one step) is not a tie and
/// gives 0.
#[must_use]
pub fn channel(v: f64) -> u8 {
    let snapped = (clamp(v, 0.0, 255.0) * 1e9).round() / 1e9;
    // In 0..=255 after the clamp and integral after the rounding, so the conversion is exact (and `as` saturates).
    snapped.round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primaries_round_trip() {
        for (r, g, b) in [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (0, 255, 255), (255, 0, 255)] {
            let (h, s, v) = to_hsb(r, g, b);
            assert_eq!(from_hsb(h, s, v), (r, g, b));
        }
        assert_eq!(to_hsb(255, 0, 0), (0.0, 100.0, 100.0));
        assert_eq!(to_hsb(0, 0, 255), (240.0, 100.0, 100.0));
        assert_eq!(to_hsb(0, 0, 0), (0.0, 0.0, 0.0));
    }

    #[test]
    fn every_grey_and_a_sweep_round_trip() {
        for v in 0..=255u8 {
            let (h, s, b) = to_hsb(v, v, v);
            assert_eq!(from_hsb(h, s, b), (v, v, v));
        }
        for r in (0..=255u8).step_by(17) {
            for g in (0..=255u8).step_by(17) {
                for b in (0..=255u8).step_by(17) {
                    let (h, s, v) = to_hsb(r, g, b);
                    assert_eq!(from_hsb(h, s, v), (r, g, b), "{r} {g} {b}");
                }
            }
        }
    }

    #[test]
    fn channel_rounds_half_away_and_clamps() {
        assert_eq!(channel(0.5), 1);
        assert_eq!(channel(254.5), 255);
        // A tie computed a bit short is still a tie; a value clearly below it is not.
        assert_eq!(channel(0.499_999_999_999_999_9), 1);
        assert_eq!(channel(0.499_99), 0);
        let (r, g, b) = from_hsb(0.0, 0.0, to_hsb(128, 128, 128).2 - 50.0);
        assert_eq!((r, g, b), (1, 1, 1), "grey 128 at brightness -50 is exactly 0.5");
        assert_eq!(channel(-3.0), 0);
        assert_eq!(channel(f64::NAN), 0);
        assert_eq!(channel(f64::INFINITY), 255);
        assert_eq!(wrap_hue(-30.0), 330.0);
        assert_eq!(wrap_hue(720.0), 0.0);
    }
}

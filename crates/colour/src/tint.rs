//! Tint Offset (03 §4.5) and Tint Blend (03 §4.6) on one RGBA colour.

use crate::hsb::{channel, clamp, from_hsb, to_hsb};

/// Which offsets Tint Offset applies (03 §4.5: "only the active mode's offsets are applied").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Red, green and blue offsets.
    Rgb,
    /// Hue, saturation and brightness offsets.
    Hsb,
}

/// Tint Offset's parameters (03 §4.5; ranges in 03 §16.3, checked by the command's schema).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offset {
    /// RGB or HSB.
    pub mode: Mode,
    /// Red offset, −255…255.
    pub red: i32,
    /// Green offset, −255…255.
    pub green: i32,
    /// Blue offset, −255…255.
    pub blue: i32,
    /// Hue offset in degrees, −360…360.
    pub hue: f64,
    /// Saturation offset in percentage points, −100…100.
    pub saturation: f64,
    /// Brightness offset in percentage points, −100…100.
    pub brightness: f64,
    /// Alpha offset, −255…255.
    pub alpha: i32,
    /// Blending, 0…100: every offset is scaled by `blending / 100`.
    pub blending: f64,
}

impl Offset {
    /// No change.
    pub const NONE: Offset = Offset {
        mode: Mode::Rgb,
        red: 0,
        green: 0,
        blue: 0,
        hue: 0.0,
        saturation: 0.0,
        brightness: 0.0,
        alpha: 0,
        blending: 100.0,
    };
}

/// One colour offset by `o` (03 §4.5's algorithm): every channel saturates; HSB results are rounded to the nearest
/// integer.
#[must_use]
pub fn offset(rgba: [u8; 4], o: &Offset) -> [u8; 4] {
    let k = clamp(o.blending, 0.0, 100.0) / 100.0;
    let [r, g, b, a] = rgba;
    let (r2, g2, b2) = match o.mode {
        Mode::Rgb => (
            channel(f64::from(r) + k * f64::from(o.red)),
            channel(f64::from(g) + k * f64::from(o.green)),
            channel(f64::from(b) + k * f64::from(o.blue)),
        ),
        Mode::Hsb => {
            let (h, s, v) = to_hsb(r, g, b);
            from_hsb(
                h + k * clamp(o.hue, -360.0, 360.0),
                s + k * clamp(o.saturation, -100.0, 100.0),
                v + k * clamp(o.brightness, -100.0, 100.0),
            )
        }
    };
    [r2, g2, b2, channel(f64::from(a) + k * f64::from(o.alpha))]
}

/// One colour blended towards `colour` by `blending` per cent (03 §4.6): `c' = round(c + (blend_c − c) × t)` for
/// red, green, blue and alpha.
#[must_use]
pub fn blend(rgba: [u8; 4], colour: [u8; 4], blending: f64) -> [u8; 4] {
    let t = clamp(blending, 0.0, 100.0) / 100.0;
    let mut out = [0u8; 4];
    for i in 0..4 {
        let c = f64::from(rgba[i]);
        out[i] = channel(c + (f64::from(colour[i]) - c) * t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_offset_scales_and_saturates() {
        let o = Offset { red: 100, green: -100, blue: 255, alpha: -255, blending: 50.0, ..Offset::NONE };
        assert_eq!(offset([10, 10, 10, 255], &o), [60, 0, 138, 128]);
        assert_eq!(offset([10, 20, 30, 40], &Offset::NONE), [10, 20, 30, 40]);
    }

    #[test]
    fn hsb_offset_turns_the_hue_and_ignores_rgb_offsets() {
        let o = Offset { mode: Mode::Hsb, hue: 120.0, red: 255, ..Offset::NONE };
        assert_eq!(offset([255, 0, 0, 255], &o), [0, 255, 0, 255]);
        let darker = Offset { mode: Mode::Hsb, brightness: -50.0, ..Offset::NONE };
        assert_eq!(offset([255, 255, 255, 255], &darker), [128, 128, 128, 255]);
    }

    #[test]
    fn blend_mixes_every_channel() {
        assert_eq!(blend([0, 0, 0, 0], [255, 255, 255, 255], 50.0), [128, 128, 128, 128]);
        assert_eq!(blend([10, 20, 30, 40], [200, 0, 0, 255], 0.0), [10, 20, 30, 40]);
        assert_eq!(blend([10, 20, 30, 40], [200, 0, 0, 255], 100.0), [200, 0, 0, 255]);
    }
}

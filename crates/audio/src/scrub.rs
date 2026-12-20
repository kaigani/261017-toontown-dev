//! Scrubbing (07 §8.3, lines 336-343; design note 1 §8): the mix of one frame `[t, t + 1/fps)` (or a 40 ms window
//! around the editor's pointer) with 5 ms raised-cosine fades at both ends, from a table built once.

use std::sync::OnceLock;

use crate::mixer::{MIX_RATE, Mix, render};
use crate::num;

/// The fade's length in samples at the mix rate (5 ms).
pub const FADE: usize = (MIX_RATE as usize) / 200;
/// The continuous-scrubbing window (40 ms).
pub const WINDOW: usize = (MIX_RATE as usize) / 25;

/// The raised-cosine fade-in, `0.5 − 0.5·cos(π(i + ½)/FADE)`.
#[must_use]
pub fn fade_table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..FADE).map(|i| (0.5 - 0.5 * num::cos(num::PI * (i as f64 + 0.5) / FADE as f64)) as f32).collect()
    })
}

/// Applies the fades to a stereo block in place (a block shorter than two fades fades over half its length each way).
pub fn fade(block: &mut [f32]) {
    let n = block.len() / 2;
    let len = FADE.min(n / 2);
    let table = fade_table();
    for i in 0..len {
        let w = table.get(i * FADE / len.max(1)).copied().unwrap_or(1.0);
        for c in 0..2 {
            if let Some(s) = block.get_mut(2 * i + c) {
                *s *= w;
            }
            if let Some(s) = block.get_mut(2 * (n - 1 - i) + c) {
                *s *= w;
            }
        }
    }
}

/// The mix samples of scene frame `frame` (1-based): `[(frame − 1)/fps, frame/fps)`.
#[must_use]
pub fn frame_span(frame: u32, fps: f64) -> (u64, usize) {
    let rate = f64::from(MIX_RATE);
    let a = (f64::from(frame.saturating_sub(1)) / fps * rate).floor().max(0.0) as u64;
    let b = (f64::from(frame) / fps * rate).floor().max(0.0) as u64;
    (a, usize::try_from(b.saturating_sub(a)).unwrap_or(0))
}

/// One frame's scrub slice: the mix of the frame with its fades.
#[must_use]
pub fn frame_slice(mix: &Mix, frame: u32) -> (u64, Vec<f32>) {
    let (from, n) = frame_span(frame, mix.fps);
    let mut block = vec![0.0; 2 * n];
    render(mix, from, &mut block);
    fade(&mut block);
    (from, block)
}

/// A continuous-scrubbing window centred on mix sample `at`.
#[must_use]
pub fn window_slice(mix: &Mix, at: u64) -> (u64, Vec<f32>) {
    let from = at.saturating_sub((WINDOW / 2) as u64);
    let mut block = vec![0.0; 2 * WINDOW];
    render(mix, from, &mut block);
    fade(&mut block);
    (from, block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fade_rises_from_near_zero_to_near_one() {
        let t = fade_table();
        assert_eq!(t.len(), 240);
        assert!(t[0] < 0.001 && t[239] > 0.999);
        assert!(t.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn a_frame_at_24_fps_is_2000_samples() {
        assert_eq!(frame_span(1, 24.0), (0, 2_000));
        assert_eq!(frame_span(25, 24.0), (48_000, 2_000));
        let mut b = vec![1.0; 2 * 2_000];
        fade(&mut b);
        assert!(b[0] < 0.01 && b[2 * 1_000] == 1.0 && b[2 * 1_999] < 0.01);
    }
}

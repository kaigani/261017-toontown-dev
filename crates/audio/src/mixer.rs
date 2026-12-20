//! The one renderer (07 §8.2, lines 319-325; design note 1 §5; H-2): the project mix at 48 kHz stereo f32, a pure
//! function of the placements and the decoded sound, addressed by absolute sample, so playback, scrubbing, one-shot
//! playback and an agent's reads share it and any block renders the same samples wherever it starts.
//!
//! Per voice, in 07's order: the start frame's offset (frame `f` begins at `(f − 1)/fps`), the in/out window and its
//! loops (line 91's modulo), the envelope, the volume `1 + v/100`, silence from the end of the stop frame
//! (`stopFrame/fps`) and after the played length. Voices are summed in the order given (elements by column order,
//! placements by start frame: the caller's order), in f32, with no fused multiply-add and no SIMD. The limiter follows.

use std::sync::Arc;

use crate::envelope::{EnvPoint, level, volume_gain};
use crate::limiter::limit;
use crate::resample::{self, TAPS};
use crate::source::{Source, Window};

/// The mix's rate.
pub const MIX_RATE: u32 = 48_000;

/// One placement to render.
#[derive(Clone)]
pub struct Voice {
    /// First scene frame (1-based).
    pub start_frame: u32,
    /// Last scene frame.
    pub stop_frame: u32,
    /// In-point (seconds of source).
    pub in_point: f64,
    /// Out-point.
    pub out_point: f64,
    /// Repetitions.
    pub loops: u32,
    /// Volume −50…50.
    pub volume: f64,
    /// Envelope points sorted by time.
    pub envelope: Vec<EnvPoint>,
    /// The decoded sound.
    pub source: Arc<dyn Source>,
}

impl std::fmt::Debug for Voice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Voice")
            .field("start_frame", &self.start_frame)
            .field("stop_frame", &self.stop_frame)
            .field("in_point", &self.in_point)
            .field("out_point", &self.out_point)
            .field("loops", &self.loops)
            .field("volume", &self.volume)
            .field("envelope", &self.envelope)
            .finish_non_exhaustive()
    }
}

/// What a mix renders.
#[derive(Debug, Clone, Default)]
pub struct Mix {
    /// Scene frames per second.
    pub fps: f64,
    /// Audible voices in summation order.
    pub voices: Vec<Voice>,
}

/// Where a voice plays at mix sample `n`: its source time, or `None` when it is silent there.
#[must_use]
pub fn source_time(v: &Voice, fps: f64, n: u64) -> Option<f64> {
    let t = n as f64 / f64::from(MIX_RATE);
    let begin = f64::from(v.start_frame.saturating_sub(1)) / fps;
    let end = f64::from(v.stop_frame) / fps;
    let seg = v.out_point - v.in_point;
    if t < begin || t >= end || seg <= 0.0 || !seg.is_finite() {
        return None;
    }
    let r = t - begin;
    if r >= seg * f64::from(v.loops) {
        return None;
    }
    let wrapped = r - (r / seg).floor() * seg;
    Some(v.in_point + wrapped.clamp(0.0, seg))
}

/// The scene frame span `[first, last]` of mix samples a voice can sound in (for skipping silent voices).
fn sample_span(v: &Voice, fps: f64) -> (u64, u64) {
    let rate = f64::from(MIX_RATE);
    let begin = (f64::from(v.start_frame.saturating_sub(1)) / fps * rate).floor().max(0.0) as u64;
    let end = (f64::from(v.stop_frame) / fps * rate).ceil().max(0.0) as u64;
    (begin, end)
}

/// Adds one voice's samples for mix samples `[from, from + n)` into `acc` (stereo interleaved, `2n` samples).
pub fn add_voice(v: &Voice, fps: f64, from: u64, acc: &mut [f32]) {
    let n = (acc.len() / 2) as u64;
    let (first, last) = sample_span(v, fps);
    if from >= last || from + n <= first || fps <= 0.0 {
        return;
    }
    let src = v.source.as_ref();
    let rate = src.rate();
    let channels = usize::from(src.channels().max(1));
    let gain = volume_gain(v.volume);
    let kernel = (rate != MIX_RATE).then(|| resample::kernel(rate, MIX_RATE));
    let mut window = Window::new(src);
    for (i, [l, r]) in acc.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let Some(t) = source_time(v, fps, from + i as u64) else { continue };
        let (gl, gr) = level(&v.envelope, t);
        let (gl, gr) = ((gl * gain) as f32, (gr * gain) as f32);
        let pos = t * f64::from(rate);
        let (sl, sr) = match &kernel {
            None => {
                let f = window.frames(pos.round() as i64, 1);
                let l = f.first().copied().unwrap_or(0.0);
                (l, if channels == 2 { f.get(1).copied().unwrap_or(0.0) } else { l })
            }
            Some(k) => {
                let base = pos.floor();
                let frac = pos - base;
                let taps = window.frames(base as i64 - (TAPS as i64 / 2 - 1), TAPS);
                let l = k.apply(frac, taps, channels);
                let r = if channels == 2 { k.apply(frac, taps.get(1..).unwrap_or_default(), 2) } else { l };
                (l, r)
            }
        };
        // Mono sources take the left level for both outputs (07 line 449).
        let gr = if channels == 2 { gr } else { gl };
        *l += sl * gl;
        *r += sr * gr;
    }
}

/// Renders mix samples `[from, from + n)` into `out` (stereo interleaved, `2n` samples): every voice summed in order,
/// then the limiter.
pub fn render(mix: &Mix, from: u64, out: &mut [f32]) {
    out.fill(0.0);
    for v in &mix.voices {
        add_voice(v, mix.fps, from, out);
    }
    for s in out.iter_mut() {
        *s = limit(*s);
    }
}

/// Renders without the limiter (an element's or a placement's own samples, as `sound.waveform.get` reads them).
pub fn render_raw(mix: &Mix, from: u64, out: &mut [f32]) {
    out.fill(0.0);
    for v in &mix.voices {
        add_voice(v, mix.fps, from, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::Pcm;

    fn ramp(rate: u32, channels: u16, frames: usize) -> Arc<dyn Source> {
        let samples = (0..frames * usize::from(channels)).map(|i| ((i % 97) as f32 - 48.0) / 100.0).collect();
        Arc::new(Pcm { channels, rate, samples })
    }

    fn voice(source: Arc<dyn Source>, start: u32, stop: u32, in_p: f64, out_p: f64, loops: u32) -> Voice {
        Voice {
            start_frame: start,
            stop_frame: stop,
            in_point: in_p,
            out_point: out_p,
            loops,
            volume: 0.0,
            envelope: vec![],
            source,
        }
    }

    #[test]
    fn a_block_renders_the_same_whole_and_in_pieces() {
        let mix = Mix {
            fps: 24.0,
            voices: vec![
                voice(ramp(48_000, 2, 48_000), 1, 24, 0.0, 1.0, 1),
                voice(ramp(44_100, 1, 44_100), 5, 40, 0.1, 0.4, 3),
                voice(ramp(22_050, 2, 22_050), 12, 30, 0.0, 0.5, 2),
            ],
        };
        let n = 9_600;
        let mut whole = vec![0.0; 2 * n];
        render(&mix, 1_000, &mut whole);
        for piece in [1_usize, 7, 480, 4_800] {
            let mut parts = vec![0.0; 2 * n];
            let mut at = 0;
            while at < n {
                let m = piece.min(n - at);
                render(&mix, 1_000 + at as u64, &mut parts[2 * at..2 * (at + m)]);
                at += m;
            }
            assert_eq!(parts, whole, "pieces of {piece}");
        }
    }

    #[test]
    fn a_voice_is_silent_outside_its_frames_and_after_its_loops() {
        let v = voice(ramp(48_000, 1, 48_000), 3, 100, 0.0, 0.25, 2);
        // Frame 3 begins at 2/24 s.
        assert_eq!(source_time(&v, 24.0, 3_999), None);
        assert_eq!(source_time(&v, 24.0, 4_000), Some(0.0));
        // Two loops of 0.25 s end at 2/24 + 0.5 s.
        assert!(source_time(&v, 24.0, 4_000 + 23_999).is_some());
        assert_eq!(source_time(&v, 24.0, 4_000 + 24_000), None);
        // The stop frame cuts: frame 5 ends at 5/24 s = 10,000 samples.
        let cut = voice(ramp(48_000, 1, 48_000), 3, 5, 0.0, 1.0, 1);
        assert!(source_time(&cut, 24.0, 9_999).is_some());
        assert_eq!(source_time(&cut, 24.0, 10_000), None);
    }

    #[test]
    fn volume_and_envelope_scale_the_samples_by_hand() {
        let src: Arc<dyn Source> = Arc::new(Pcm { channels: 1, rate: 48_000, samples: vec![0.5; 48_000] });
        let mut v = voice(src, 1, 24, 0.0, 1.0, 1);
        v.volume = -50.0;
        v.envelope = vec![EnvPoint { time: 0.0, left: 0.0, right: 1.0 }, EnvPoint { time: 0.5, left: 1.0, right: 1.0 }];
        let mix = Mix { fps: 24.0, voices: vec![v] };
        let mut out = vec![0.0; 2 * 4];
        render_raw(&mix, 12_000, &mut out);
        // t = 0.25: left level 0.5, gain 0.5, sample 0.5, both outputs from the left level (mono).
        assert_eq!(out[0], 0.125);
        assert_eq!(out[1], 0.125);
    }

    #[test]
    fn the_limiter_keeps_a_loud_sum_under_full_scale() {
        let src: Arc<dyn Source> = Arc::new(Pcm { channels: 1, rate: 48_000, samples: vec![0.9; 4_800] });
        let mix = Mix { fps: 24.0, voices: vec![voice(src.clone(), 1, 2, 0.0, 0.1, 1), voice(src, 1, 2, 0.0, 0.1, 1)] };
        let mut out = vec![0.0; 2 * 100];
        render(&mix, 0, &mut out);
        assert!(out.iter().all(|s| *s < 1.0 && *s > 0.9));
    }
}

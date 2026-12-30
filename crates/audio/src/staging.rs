//! The device's side of the output (design note 1 §6; M8 C8.1b): what the host's device plays, kept apart from the
//! device library so it is tested here without one. The feeder queues 48 kHz stereo blocks by stream frame;
//! [`Staging`] keeps them until the device takes them, drops what a commit or a jump replaces, converts them to the
//! device's rate with the one resampler ([`crate::resample`]) when the two differ, and skips ahead after an underrun so
//! the device's frame count and the stream's frames stay aligned (what the device played as silence is gone).
//!
//! Stream frame `m` (48 kHz) is device frame `m · rate / 48,000`: device frame `d` plays the mix at stream position
//! `d · 48,000 / rate`.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::mixer::MIX_RATE;
use crate::resample::{Kernel, TAPS, kernel};

/// Frames on each side of a position the resampler reads: `i - 15 … i + 16`.
const BEFORE: u64 = (TAPS / 2 - 1) as u64;
const AFTER: u64 = (TAPS / 2) as u64;

/// The queued stream, converted for one device.
#[derive(Debug)]
pub struct Staging {
    rate: u32,
    kernel: Option<Arc<Kernel>>,
    /// Stream frame of `frames[0]`.
    base: u64,
    frames: VecDeque<[f32; 2]>,
    /// Device frames produced so far.
    produced: u64,
}

impl Staging {
    /// The staging for a device playing at `rate` Hz.
    #[must_use]
    pub fn new(rate: u32) -> Self {
        let rate = rate.max(1);
        Self {
            rate,
            kernel: (rate != MIX_RATE).then(|| kernel(MIX_RATE, rate)),
            base: 0,
            frames: VecDeque::new(),
            produced: 0,
        }
    }

    /// The device's rate.
    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Device frames produced so far.
    #[must_use]
    pub fn produced(&self) -> u64 {
        self.produced
    }

    /// The stream frame device frame `d` plays (rounded down).
    #[must_use]
    pub fn stream_frame(&self, d: u64) -> u64 {
        if self.kernel.is_none() {
            return d;
        }
        ((u128::from(d) * u128::from(MIX_RATE)) / u128::from(self.rate)) as u64
    }

    /// The device frames covering `n` stream frames (rounded up): a duration at the device's rate.
    #[must_use]
    pub fn device_frames(&self, n: u64) -> u64 {
        if self.kernel.is_none() {
            return n;
        }
        (u128::from(n) * u128::from(self.rate)).div_ceil(u128::from(MIX_RATE)) as u64
    }

    /// The first stream frame not yet given to the device: a block queued before it is heard only from it on.
    #[must_use]
    pub fn next_stream_frame(&self) -> u64 {
        let next = self.stream_frame(self.produced);
        if self.kernel.is_some() { next + AFTER + 1 } else { next }
    }

    /// The end of what is queued (exclusive stream frame).
    #[must_use]
    pub fn end(&self) -> u64 {
        self.base + self.frames.len() as u64
    }

    /// Queues stereo interleaved `block` beginning at stream frame `at`; what was queued from `at` on is replaced, and a
    /// gap before it is silence.
    pub fn push(&mut self, at: u64, block: &[f32]) {
        if self.frames.is_empty() {
            self.base = at;
        }
        self.flush_after(at);
        let end = self.end();
        if at > end {
            let gap = usize::try_from(at - end).unwrap_or(usize::MAX).min(1 << 24);
            self.frames.extend(std::iter::repeat_n([0.0, 0.0], gap));
        }
        let skip = usize::try_from(self.end().saturating_sub(at)).unwrap_or(usize::MAX);
        let pairs = block.as_chunks::<2>().0;
        self.frames.extend(pairs.iter().skip(skip).copied());
    }

    /// Drops what is queued from stream frame `at` on.
    pub fn flush_after(&mut self, at: u64) {
        let keep = usize::try_from(at.saturating_sub(self.base)).unwrap_or(usize::MAX);
        self.frames.truncate(keep);
    }

    /// The device has played `played` frames (some as silence, after an underrun): production continues from there.
    pub fn catch_up(&mut self, played: u64) {
        self.produced = self.produced.max(played);
    }

    /// Appends `n` silent device frames to `out` and moves production past them (nothing queued for them in time: what
    /// is queued there later is not heard).
    pub fn pad(&mut self, out: &mut Vec<f32>, n: usize) {
        out.extend(std::iter::repeat_n(0.0, 2 * n));
        self.produced += n as u64;
    }

    fn at(&self, m: u64) -> [f32; 2] {
        m.checked_sub(self.base)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| self.frames.get(i))
            .copied()
            .unwrap_or([0.0, 0.0])
    }

    /// Appends up to `max` device frames (stereo interleaved) to `out`: only frames whose stream samples are all queued,
    /// so production waits for the feeder rather than playing a gap. Answers the frames produced.
    pub fn produce(&mut self, out: &mut Vec<f32>, max: usize) -> usize {
        let mut n = 0;
        while n < max {
            let d = self.produced;
            match &self.kernel {
                None => {
                    if d >= self.end() || self.frames.is_empty() {
                        break;
                    }
                    let f = self.at(d);
                    out.extend_from_slice(&f);
                }
                Some(k) => {
                    let x = (u128::from(d) * u128::from(MIX_RATE)) as f64 / f64::from(self.rate);
                    let i = x.floor() as u64;
                    if self.frames.is_empty() || i + AFTER >= self.end() {
                        break;
                    }
                    let frac = x - x.floor();
                    let mut taps = [0.0_f32; 2 * TAPS];
                    for (t, pair) in taps.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                        *pair = (i + t as u64).checked_sub(BEFORE).map_or([0.0, 0.0], |m| self.at(m));
                    }
                    out.push(k.apply(frac, &taps, 2));
                    out.push(k.apply(frac, taps.get(1..).unwrap_or_default(), 2));
                }
            }
            self.produced += 1;
            n += 1;
        }
        // What no later device frame reads goes.
        let needed = self.stream_frame(self.produced).saturating_sub(BEFORE + 1);
        while self.base < needed && !self.frames.is_empty() {
            self.frames.pop_front();
            self.base += 1;
        }
        if self.frames.is_empty() {
            self.base = self.base.max(needed);
        }
        n
    }
}

/// The device frame heard at `now_ns` (design note 1 §6: the callback's frame count, interpolated by the monotonic clock
/// between callbacks, less the latency the library reports): the last callback handed frames `[start, start + len)`
/// whose first is heard at `first_ns` (callback time plus the reported latency). Before that instant the frames before
/// `start` are still playing; past the callback's last frame the count waits for the next callback.
#[must_use]
pub fn heard_frame(start: u64, len: u64, first_ns: u64, now_ns: u64, rate: u32) -> u64 {
    let rate = u128::from(rate);
    if now_ns >= first_ns {
        let ahead = (u128::from(now_ns - first_ns) * rate / 1_000_000_000) as u64;
        start + ahead.min(len)
    } else {
        let behind = (u128::from(first_ns - now_ns) * rate).div_ceil(1_000_000_000) as u64;
        start.saturating_sub(behind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num;

    fn ramp(from: u64, n: usize) -> Vec<f32> {
        (0..n).flat_map(|i| [(from + i as u64) as f32, -((from + i as u64) as f32)]).collect()
    }

    #[test]
    fn at_the_mix_rate_frames_pass_unchanged_and_wait_for_the_feeder() {
        let mut s = Staging::new(MIX_RATE);
        s.push(0, &ramp(0, 100));
        let mut out = Vec::new();
        assert_eq!(s.produce(&mut out, 1_000), 100, "only what is queued");
        assert_eq!(out, ramp(0, 100));
        assert_eq!(s.produce(&mut out, 10), 0, "waits for more");
        s.push(100, &ramp(100, 50));
        out.clear();
        assert_eq!(s.produce(&mut out, 1_000), 50);
        assert_eq!(out, ramp(100, 50));
    }

    #[test]
    fn a_flush_replaces_what_follows_and_an_underrun_skips_ahead() {
        let mut s = Staging::new(MIX_RATE);
        s.push(0, &ramp(0, 200));
        let mut out = Vec::new();
        s.produce(&mut out, 50);
        // A commit at 120: frames 120 on are replaced.
        s.push(120, &ramp(10_000, 80));
        out.clear();
        s.produce(&mut out, 1_000);
        assert_eq!(&out[..140], &ramp(50, 70)[..], "50-119 as queued first");
        assert_eq!(&out[140..142], &[10_000.0, -10_000.0], "120 from the commit");
        // The device played 300 frames, 100 of them as silence: production goes on from 300.
        s.catch_up(300);
        s.push(300, &ramp(300, 10));
        out.clear();
        assert_eq!(s.produce(&mut out, 1_000), 10);
        assert_eq!(out, ramp(300, 10), "stream frame 300 plays at device frame 300");
        // Nothing queued in time: silence, and what comes late for those frames is not heard.
        out.clear();
        s.pad(&mut out, 5);
        s.push(310, &ramp(310, 10));
        assert_eq!(s.produce(&mut out, 1_000), 5);
        assert_eq!(&out[..10], &[0.0; 10]);
        assert_eq!(&out[10..], &ramp(315, 5)[..]);
    }

    #[test]
    fn at_another_rate_a_sine_is_converted_with_the_one_resampler() {
        let rate = 44_100;
        let mut s = Staging::new(rate);
        let f = 441.0;
        let n: u32 = 9_600;
        let block: Vec<f32> = (0..n)
            .flat_map(|i| {
                let v = num::sin(2.0 * num::PI * f * f64::from(i) / f64::from(MIX_RATE)) as f32;
                [v, 0.5 * v]
            })
            .collect();
        s.push(0, &block);
        let mut out = Vec::new();
        let got = s.produce(&mut out, 100_000);
        // Every device frame whose taps are queued: about n · 44,100 / 48,000.
        let expected = (u64::from(n) - AFTER) * u64::from(rate) / u64::from(MIX_RATE);
        assert!((got as i64 - expected as i64).abs() <= 1, "{got} frames, about {expected}");
        let mut worst = 0.0_f64;
        for d in 200..got - 200 {
            let want = num::sin(2.0 * num::PI * f * d as f64 / f64::from(rate));
            worst = worst.max((f64::from(out[2 * d]) - want).abs());
            assert!((f64::from(out[2 * d + 1]) - 0.5 * f64::from(out[2 * d])).abs() < 1e-6);
        }
        assert!(worst < 1e-3, "worst error {worst}");
        assert_eq!(s.stream_frame(44_100), 48_000);
        assert_eq!(s.device_frames(48_000), 44_100);
    }

    #[test]
    fn what_no_later_frame_reads_is_dropped() {
        let mut s = Staging::new(MIX_RATE);
        s.push(0, &ramp(0, 10_000));
        let mut out = Vec::new();
        s.produce(&mut out, 9_000);
        assert!(s.frames.len() < 1_100, "{} kept", s.frames.len());
        assert_eq!(s.end(), 10_000);
    }

    #[test]
    fn the_heard_frame_is_interpolated_from_the_last_callback() {
        // 480 frames handed at 48 kHz, the first heard at 1 s.
        let ms = 1_000_000;
        assert_eq!(heard_frame(9_600, 480, 1_000 * ms, 1_000 * ms, 48_000), 9_600);
        assert_eq!(heard_frame(9_600, 480, 1_000 * ms, 1_005 * ms, 48_000), 9_840, "5 ms on");
        assert_eq!(heard_frame(9_600, 480, 1_000 * ms, 1_030 * ms, 48_000), 10_080, "waits for the next callback");
        assert_eq!(heard_frame(9_600, 480, 1_000 * ms, 990 * ms, 48_000), 9_120, "the frames before are playing");
        assert_eq!(heard_frame(100, 480, 1_000 * ms, 0, 48_000), 0);
    }
}

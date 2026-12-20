//! The waveform summary (07 D13, 10 MED-06; design note 1 §4): per channel, per bucket of 256 source frames, the
//! minimum, the maximum and the sum of squares, built in the decoding pass. Aggregates of whole buckets are exact, so a
//! picture at any zoom reads them without the PCM. Stored as a small binary file carrying the source's SHA-256, so a
//! stale entry is recognised.

use crate::decode::{DecodeError, Sink, Stream};

/// Source frames per bucket.
pub const BUCKET: u64 = 256;
/// The file's magic.
const MAGIC: &[u8; 8] = b"TTPEAKS1";

/// One bucket of one channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bucket {
    /// Smallest sample.
    pub min: f32,
    /// Largest sample.
    pub max: f32,
    /// Sum of the squared samples.
    pub sum_sq: f64,
    /// Frames in the bucket (256 but the last).
    pub frames: u32,
}

impl Bucket {
    const EMPTY: Self = Self { min: f32::INFINITY, max: f32::NEG_INFINITY, sum_sq: 0.0, frames: 0 };

    fn add(&mut self, s: f32) {
        self.min = self.min.min(s);
        self.max = self.max.max(s);
        self.sum_sq += f64::from(s) * f64::from(s);
        self.frames += 1;
    }

    /// Joins another bucket into this one.
    pub fn join(&mut self, o: &Self) {
        if o.frames == 0 {
            return;
        }
        self.min = self.min.min(o.min);
        self.max = self.max.max(o.max);
        self.sum_sq += o.sum_sq;
        self.frames += o.frames;
    }
}

/// A sound's peaks.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Peaks {
    /// 1 or 2.
    pub channels: u16,
    /// Samples per second of the source.
    pub rate: u32,
    /// Frames of the source.
    pub frames: u64,
    /// Buckets, interleaved by channel: bucket `i` of channel `c` is at `i × channels + c`.
    pub buckets: Vec<Bucket>,
}

impl Peaks {
    /// Buckets per channel.
    #[must_use]
    pub fn len(&self) -> usize {
        if self.channels == 0 { 0 } else { self.buckets.len() / usize::from(self.channels) }
    }

    /// Whether there is no bucket.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buckets.is_empty()
    }

    /// The aggregate of channel `c` over source frames `[from, to)`, when both ends fall on bucket boundaries (or `to`
    /// is the end); `None` otherwise (the caller reads the PCM).
    #[must_use]
    pub fn range(&self, c: u16, from: u64, to: u64) -> Option<Bucket> {
        let to = to.min(self.frames);
        if !from.is_multiple_of(BUCKET)
            || (!to.is_multiple_of(BUCKET) && to != self.frames)
            || c >= self.channels
            || from > to
        {
            return None;
        }
        let n = usize::from(self.channels);
        let (a, b) = ((from / BUCKET) as usize, to.div_ceil(BUCKET) as usize);
        let mut acc = Bucket::EMPTY;
        for i in a..b {
            acc.join(self.buckets.get(i * n + usize::from(c))?);
        }
        Some(acc)
    }

    /// The file written to `cache/peaks/<assetId>.ttpk`: magic, the source's SHA-256 (64 hex bytes), channels (u16),
    /// rate (u32), frames (u64), then per bucket min (f32), max (f32), sum of squares (f64), frames (u32), all little
    /// endian.
    #[must_use]
    pub fn to_bytes(&self, sha256: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(86 + self.buckets.len() * 20);
        out.extend_from_slice(MAGIC);
        let mut hash = [b'0'; 64];
        for (d, s) in hash.iter_mut().zip(sha256.bytes()) {
            *d = s;
        }
        out.extend_from_slice(&hash);
        out.extend_from_slice(&self.channels.to_le_bytes());
        out.extend_from_slice(&self.rate.to_le_bytes());
        out.extend_from_slice(&self.frames.to_le_bytes());
        for b in &self.buckets {
            out.extend_from_slice(&b.min.to_le_bytes());
            out.extend_from_slice(&b.max.to_le_bytes());
            out.extend_from_slice(&b.sum_sq.to_le_bytes());
            out.extend_from_slice(&b.frames.to_le_bytes());
        }
        out
    }

    /// Reads the file back; `None` when it is damaged, of another source, or its sizes disagree (the entry is rebuilt).
    #[must_use]
    pub fn from_bytes(bytes: &[u8], sha256: &str) -> Option<Self> {
        if bytes.get(..8)? != MAGIC || bytes.get(8..72)? != sha256.as_bytes() {
            return None;
        }
        let channels = u16::from_le_bytes(bytes.get(72..74)?.try_into().ok()?);
        let rate = u32::from_le_bytes(bytes.get(74..78)?.try_into().ok()?);
        let frames = u64::from_le_bytes(bytes.get(78..86)?.try_into().ok()?);
        if !(1..=2).contains(&channels) {
            return None;
        }
        let per = frames.div_ceil(BUCKET).checked_mul(u64::from(channels))?;
        let body = bytes.get(86..)?;
        if body.len() as u64 != per.checked_mul(20)? {
            return None;
        }
        let buckets = body
            .as_chunks::<20>()
            .0
            .iter()
            .map(|c| {
                Some(Bucket {
                    min: f32::from_le_bytes(c.get(0..4)?.try_into().ok()?),
                    max: f32::from_le_bytes(c.get(4..8)?.try_into().ok()?),
                    sum_sq: f64::from_le_bytes(c.get(8..16)?.try_into().ok()?),
                    frames: u32::from_le_bytes(c.get(16..20)?.try_into().ok()?),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { channels, rate, frames, buckets })
    }
}

/// Builds peaks as frames arrive (a decode [`Sink`]).
#[derive(Debug, Default)]
pub struct PeaksBuilder {
    peaks: Peaks,
    open: Vec<Bucket>,
}

impl PeaksBuilder {
    /// The finished peaks.
    #[must_use]
    pub fn finish(mut self) -> Peaks {
        if self.open.first().is_some_and(|b| b.frames > 0) {
            self.peaks.buckets.append(&mut self.open);
        }
        self.peaks
    }
}

impl Sink for PeaksBuilder {
    fn begin(&mut self, stream: &Stream) -> Result<(), DecodeError> {
        self.peaks = Peaks { channels: stream.channels, rate: stream.rate, frames: 0, buckets: Vec::new() };
        self.open = vec![Bucket::EMPTY; usize::from(stream.channels)];
        Ok(())
    }

    fn frames(&mut self, interleaved: &[f32]) -> Result<(), DecodeError> {
        let n = usize::from(self.peaks.channels.max(1));
        for frame in interleaved.chunks_exact(n) {
            for (b, s) in self.open.iter_mut().zip(frame) {
                b.add(*s);
            }
            self.peaks.frames += 1;
            if self.peaks.frames.is_multiple_of(BUCKET) {
                self.peaks.buckets.append(&mut self.open);
                self.open = vec![Bucket::EMPTY; n];
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Format;

    fn build(channels: u16, samples: &[f32]) -> Peaks {
        let mut b = PeaksBuilder::default();
        let stream =
            Stream { format: Format::Wav, file_channels: u32::from(channels), channels, rate: 8_000, bit_depth: None };
        b.begin(&stream).unwrap();
        b.frames(samples).unwrap();
        b.finish()
    }

    #[test]
    fn buckets_hold_256_frames_and_the_rest() {
        let samples: Vec<f32> = (0..600).map(|i| (i as f32) / 600.0).collect();
        let p = build(1, &samples);
        assert_eq!((p.len(), p.frames), (3, 600));
        assert_eq!(p.buckets[2].frames, 88);
        assert_eq!(p.buckets[0].min, 0.0);
        let whole = p.range(0, 0, 600).unwrap();
        let exact: f64 = samples.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
        assert_eq!(whole.frames, 600);
        assert!((whole.sum_sq - exact).abs() < 1e-9);
        assert!(p.range(0, 10, 600).is_none());
    }

    #[test]
    fn the_file_reads_back_and_refuses_another_source() {
        let p = build(2, &[0.5, -0.5, 0.25, -0.25]);
        let sha = "a".repeat(64);
        let bytes = p.to_bytes(&sha);
        assert_eq!(Peaks::from_bytes(&bytes, &sha), Some(p));
        assert_eq!(Peaks::from_bytes(&bytes, &"b".repeat(64)), None);
        assert_eq!(Peaks::from_bytes(&bytes[..bytes.len() - 1], &sha), None);
    }
}

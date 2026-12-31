//! Decoded sound the mixer reads: in memory ([`Pcm`]) or from the per-user cache file (`pcm_store::CachedPcm`).

use crate::decode::Pcm;

/// Decoded frames at the source's own rate, mono or stereo.
pub trait Source: Send + Sync {
    /// 1 or 2.
    fn channels(&self) -> u16;
    /// Samples per second.
    fn rate(&self) -> u32;
    /// Frames held.
    fn frames(&self) -> u64;
    /// Frames `[from, from + n)` into `out` (`n × channels` samples, interleaved); frames outside the sound are 0.
    fn read(&self, from: i64, out: &mut [f32]);
}

impl Source for Pcm {
    fn channels(&self) -> u16 {
        self.channels
    }

    fn rate(&self) -> u32 {
        self.rate
    }

    fn frames(&self) -> u64 {
        Pcm::frames(self)
    }

    fn read(&self, from: i64, out: &mut [f32]) {
        let c = usize::from(self.channels.max(1));
        let n = out.len() / c;
        let total = self.frames();
        for (f, frame) in out.chunks_exact_mut(c).enumerate().take(n) {
            let i = from + f as i64;
            match u64::try_from(i).ok().filter(|i| *i < total) {
                Some(i) => {
                    let at = i as usize * c;
                    frame.copy_from_slice(self.samples.get(at..at + c).unwrap_or(&[0.0, 0.0][..c]));
                }
                None => frame.fill(0.0),
            }
        }
    }
}

/// A window of a source's frames, refilled as the reads move (the mixer's view of one voice).
pub(crate) struct Window<'a> {
    source: &'a dyn Source,
    start: i64,
    frames: usize,
    buf: Vec<f32>,
    span: usize,
}

/// Frames read per refill at most.
const SPAN: usize = 8_192;

impl<'a> Window<'a> {
    /// A window that reads `span` frames a refill (at most [`SPAN`]): what the caller expects to read, so a 10 ms block
    /// reads its own frames rather than 8,192 (the mixer's budget at 32 voices, M8 C8.1b).
    pub(crate) fn new(source: &'a dyn Source, span: usize) -> Self {
        Self { source, start: 0, frames: 0, buf: Vec::new(), span: span.clamp(1, SPAN) }
    }

    /// The frames `[from, from + n)`, interleaved; refilled when they are not all in the window.
    pub(crate) fn frames(&mut self, from: i64, n: usize) -> &[f32] {
        let c = usize::from(self.source.channels().max(1));
        if from < self.start || from + n as i64 > self.start + self.frames as i64 {
            self.start = from;
            self.frames = self.span.max(n);
            self.buf.resize(self.frames * c, 0.0);
            self.source.read(from, &mut self.buf);
        }
        let at = usize::try_from(from - self.start).unwrap_or(0) * c;
        self.buf.get(at..at + n * c).unwrap_or_default()
    }
}

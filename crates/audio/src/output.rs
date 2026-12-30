//! The output abstraction (design note 1 §6): the host's device (C8.1b, in `desktop/src-tauri` only), [`NullOut`] when
//! there is none, and under `test-hooks` [`CaptureOut`], a simulated device that records every block with its sample
//! position and plays only when the test advances it.

/// The device cannot play.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Unavailable(pub String);

/// A place mixed blocks go to.
pub trait AudioOut: Send {
    /// The device's name, when there is one.
    fn name(&self) -> Option<String>;
    /// Opens the stream at the mix's rate.
    ///
    /// # Errors
    /// [`Unavailable`] when there is no device or it refuses (`sound.deviceUnavailable`).
    fn start(&mut self, rate: u32) -> Result<(), Unavailable>;
    /// Frames the device has played since [`AudioOut::start`], after the output latency it reports.
    fn position(&self) -> u64;
    /// Queues a block (stereo interleaved) that begins at frame `at` of the stream.
    fn push(&mut self, at: u64, block: &[f32]);
    /// Drops what is queued after frame `at` (a commit or a jump re-renders from there).
    fn flush_after(&mut self, at: u64);
    /// Closes the stream.
    fn stop(&mut self);
    /// Stream frames past [`AudioOut::position`] already handed to the device: what is pushed before
    /// `position() + lead()` is not heard (M8 C8.1b). A program therefore starts there, and a commit or a jump is cut
    /// no earlier.
    fn lead(&self) -> u64 {
        0
    }
    /// The open stream was lost (the device was unplugged or its stream failed): nothing pushed is heard any more.
    fn lost(&self) -> bool {
        false
    }
    /// Times the device found nothing to play since the stream opened (the sync receipt reports them).
    fn underruns(&self) -> u64 {
        0
    }
}

/// No device: every start is refused, so playback runs on the clock thread and nothing is rendered.
#[derive(Debug, Clone, Copy, Default)]
pub struct NullOut;

impl AudioOut for NullOut {
    fn name(&self) -> Option<String> {
        None
    }

    fn start(&mut self, _rate: u32) -> Result<(), Unavailable> {
        Err(Unavailable("no audio output device".to_owned()))
    }

    fn position(&self) -> u64 {
        0
    }

    fn push(&mut self, _at: u64, _block: &[f32]) {}

    fn flush_after(&mut self, _at: u64) {}

    fn stop(&mut self) {}
}

#[cfg(feature = "test-hooks")]
pub use capture::{Capture, CaptureOut};

#[cfg(feature = "test-hooks")]
mod capture {
    use std::sync::{Arc, Mutex, MutexGuard};

    use super::{AudioOut, Unavailable};

    /// What the simulated device has seen.
    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct Capture {
        /// Whether a stream is open.
        pub started: bool,
        /// Starts seen.
        pub starts: u32,
        /// Frames "played" (advanced by the test).
        pub position: u64,
        /// Blocks queued, with the frame each begins at; a flush removes what lies after its frame.
        pub blocks: Vec<(u64, Vec<f32>)>,
        /// Every flush, by frame.
        pub flushes: Vec<u64>,
        /// Frames past the position already handed to the simulated device ([`AudioOut::lead`]).
        pub lead: u64,
        /// The simulated device was lost ([`AudioOut::lost`]); a start clears it.
        pub lost: bool,
    }

    impl Capture {
        /// The queued samples of frames `[from, from + n)` (stereo interleaved; silence where nothing was queued).
        #[must_use]
        pub fn samples(&self, from: u64, n: usize) -> Vec<f32> {
            let mut out = vec![0.0; 2 * n];
            for (at, block) in &self.blocks {
                for (i, s) in block.as_chunks::<2>().0.iter().enumerate() {
                    let f = at + i as u64;
                    if f >= from && f < from + n as u64 {
                        let o = 2 * usize::try_from(f - from).unwrap_or(0);
                        out[o] = s[0];
                        out[o + 1] = s[1];
                    }
                }
            }
            out
        }

        /// The last frame queued, exclusive.
        #[must_use]
        pub fn queued_end(&self) -> u64 {
            self.blocks.iter().map(|(at, b)| at + (b.len() / 2) as u64).max().unwrap_or(0)
        }
    }

    /// The simulated device; clones share one [`Capture`].
    #[derive(Debug, Clone, Default)]
    pub struct CaptureOut {
        state: Arc<Mutex<Capture>>,
        /// Refuse every start (a device that is not there).
        pub refuse: bool,
    }

    impl CaptureOut {
        fn lock(&self) -> MutexGuard<'_, Capture> {
            match self.state.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            }
        }

        /// A copy of what was seen.
        #[must_use]
        pub fn seen(&self) -> Capture {
            self.lock().clone()
        }

        /// Plays `frames` more frames (the simulated device clock).
        pub fn advance(&self, frames: u64) {
            self.lock().position += frames;
        }

        /// Sets the played position.
        pub fn set_position(&self, frames: u64) {
            self.lock().position = frames;
        }

        /// Sets the frames already handed to the simulated device past its position.
        pub fn set_lead(&self, frames: u64) {
            self.lock().lead = frames;
        }

        /// Loses the simulated device (unplugged).
        pub fn lose(&self) {
            self.lock().lost = true;
        }
    }

    impl AudioOut for CaptureOut {
        fn name(&self) -> Option<String> {
            Some("Capture (test)".to_owned())
        }

        fn start(&mut self, _rate: u32) -> Result<(), Unavailable> {
            if self.refuse {
                return Err(Unavailable("the capture device refuses (test)".to_owned()));
            }
            let mut s = self.lock();
            s.started = true;
            s.starts += 1;
            s.position = 0;
            s.blocks.clear();
            s.lost = false;
            Ok(())
        }

        fn position(&self) -> u64 {
            self.lock().position
        }

        fn push(&mut self, at: u64, block: &[f32]) {
            self.lock().blocks.push((at, block.to_vec()));
        }

        fn flush_after(&mut self, at: u64) {
            let mut s = self.lock();
            s.flushes.push(at);
            for (start, block) in &mut s.blocks {
                if *start >= at {
                    block.clear();
                } else {
                    let keep = usize::try_from(at - *start).unwrap_or(usize::MAX).saturating_mul(2);
                    block.truncate(keep);
                }
            }
            s.blocks.retain(|(_, b)| !b.is_empty());
        }

        fn stop(&mut self) {
            self.lock().started = false;
        }

        fn lead(&self) -> u64 {
            self.lock().lead
        }

        fn lost(&self) -> bool {
            let s = self.lock();
            s.started && s.lost
        }
    }
}

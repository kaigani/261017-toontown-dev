//! # tt-audio — audio
//!
//! Sound for the engine, with no device and no UI (M8 C8.1a; plan §3, design note 1 `reviews/M8-design-audio-engine.md`,
//! approved by H-2): placement timing ([`timing`]); decoding ([`decode`], [`probe`], [`format`]); the per-user cache of
//! decoded sound ([`pcm_store`]); the waveform summary ([`peaks`]); the resampler, envelope, mixer and limiter
//! ([`resample`], [`envelope`], [`mixer`], [`limiter`]); scrub slices ([`scrub`]); the agent's numbers ([`silence`]);
//! the output abstraction with a null sink and, under `test-hooks`, a capture sink ([`output`]); the device's staging, rate
//! conversion and underrun alignment ([`staging`]); deterministic maths
//! ([`num`]). The output device lives in the desktop host only, so the headless program never links an audio library.
//!
//! Spec sections it implements: 07 §1–§4; 07 §8–§9; 07 §13.

pub mod decode;
pub mod envelope;
pub mod format;
pub mod limiter;
pub mod mixer;
pub mod num;
pub mod output;
pub mod pcm_store;
pub mod peaks;
pub mod probe;
pub mod resample;
pub mod scrub;
pub mod silence;
pub mod source;
pub mod staging;
pub mod timing;

/// Crate name as linked into the engine (the headless self-test lists it to prove the crate is present).
pub const NAME: &str = env!("CARGO_PKG_NAME");

/// Spec sections this crate is responsible for.
pub const SPEC_SECTIONS: &[&str] = &["07 §1–§4", "07 §8–§9", "07 §13"];

/// Milestone(s) in which this crate receives its implementation (plan §4).
pub const MILESTONE: &str = "M8 (C8.1)";

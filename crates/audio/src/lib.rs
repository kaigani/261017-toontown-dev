//! # tt-audio — audio
//!
//! Sound for the engine, with no device and no UI (M8; plan §3, `reviews/M8-design-audio-engine.md`): placement
//! timing ([`timing`]); decode, the waveform cache, the mixer with its limiter and scrubbing follow in M8 C8.1a. The
//! output device lives in the desktop host only, so the headless program never links an audio library.
//!
//! Spec sections it implements: 07 §1–§4; 07 §8–§9; 07 §13.

pub mod timing;

/// Crate name as linked into the engine (the headless self-test lists it to prove the crate is present).
pub const NAME: &str = env!("CARGO_PKG_NAME");

/// Spec sections this crate is responsible for.
pub const SPEC_SECTIONS: &[&str] = &["07 §1–§4", "07 §8–§9", "07 §13"];

/// Milestone(s) in which this crate receives its implementation (plan §4).
pub const MILESTONE: &str = "M8 (C8.1)";

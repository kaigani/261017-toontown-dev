//! # tt-fx — the particle engine
//!
//! The engine of the two particle effects (06 §3.8, §4; design note `reviews/M7-design-particles.md`): a block's inputs
//! in, the particles of a frame out. It reads no document; the executor takes a block's inputs out of one and draws the
//! particles.
//!
//! - [`rng`]: the generator and its streams, one a birth.
//! - [`domain`]: the ten domains.
//! - [`actions`]: what a step does to the particles.
//! - [`engine`]: a block's simulation, its checkpoints and its particles at a frame.
//! - [`types`]: the twelve particle types.
//! - [`shatter`]: the cells a picture breaks into.
//!
//! Frame N of a block is the same bytes however it is reached, on every system (06 §4.6): `+ - * /` and `sqrt` in a
//! fixed order, the product's own sine, cosine and arc tangent, one thread a block, no hash-map order.

pub mod actions;
pub mod domain;
pub mod due;
pub mod engine;
pub mod rng;
pub mod shatter;
mod spread;
pub mod types;

#[cfg(test)]
mod tests;

/// Crate name as linked into the engine (the headless self-test lists it to prove the crate is present).
pub const NAME: &str = env!("CARGO_PKG_NAME");

/// Spec sections this crate is responsible for.
pub const SPEC_SECTIONS: &[&str] = &["06 §3.8", "06 §4"];

/// Milestone(s) in which this crate receives its implementation (plan §4).
pub const MILESTONE: &str = "M7";

//! M7 C7.3a builder tests of the effect preview and the simulation job (design note `reviews/M7-design-particles.md` §9
//! and §10; ruling G-31 conditions 7 and 10). Every test module is named `c73a_*`. Builder-owned; with the dev-only hooks,
//! for a test holds the preview's job within a frame.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]

mod common;

#[path = "common/examples.rs"]
mod examples;

#[path = "c72/support.rs"]
#[allow(dead_code, reason = "shared with c72_effects")]
mod support;

#[path = "c73/others.rs"]
mod c73a_others;
#[path = "c73/preview.rs"]
mod c73a_preview;
#[path = "c73/preview_reach.rs"]
mod c73a_preview_reach;
#[path = "c73/simulation.rs"]
mod c73a_simulation;

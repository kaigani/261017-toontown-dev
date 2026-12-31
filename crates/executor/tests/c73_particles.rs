//! M7 C7.3a builder tests of the particle commands (design note `reviews/M7-design-particles.md` §11, ruling G-8): one
//! binary with a module per area. Every test module is named `c73a_*`. Builder-owned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]

mod common;

#[path = "c13_support/mod.rs"]
mod c13_support;
#[path = "c72/support.rs"]
#[allow(dead_code, reason = "shared with c72_effects")]
mod support;

#[path = "c73/blocks.rs"]
mod c73a_blocks;
#[path = "c73/determinism.rs"]
mod c73a_determinism;
#[path = "c73/files.rs"]
mod c73a_files;
#[path = "c73/looks.rs"]
mod c73a_looks;
#[path = "c73/presets.rs"]
mod c73a_presets;
#[path = "c73/reads.rs"]
mod c73a_reads;
#[path = "c73/values.rs"]
mod c73a_values;

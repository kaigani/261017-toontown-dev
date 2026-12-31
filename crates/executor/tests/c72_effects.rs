//! M7 C7.2a builder tests of the effect commands and their picture (design note `reviews/M7-design-render-pipeline.md`
//! §13, ruling G-8): one binary with a module per area. Every test module is named `c72a_*`, so `check` skips the
//! binary with one `--skip c72a_` (it runs in `check properties`). Builder-owned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

#[path = "c13_support/mod.rs"]
mod c13_support;
mod c33_support;
#[path = "c72/support.rs"]
mod support;

#[path = "c72/change_events.rs"]
mod c72a_change_events;
#[path = "c72/commands.rs"]
mod c72a_commands;
#[path = "c72/compositor.rs"]
mod c72a_compositor;
#[path = "c72/goldens.rs"]
mod c72a_goldens;
#[path = "c72/keyframes.rs"]
mod c72a_keyframes;
#[path = "c72/output_pixels.rs"]
mod c72a_output_pixels;
#[path = "c72/params.rs"]
mod c72a_params;

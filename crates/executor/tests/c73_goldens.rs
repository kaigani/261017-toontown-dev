//! M7 C7.3a builder tests of the particles' pictures (design note `reviews/M7-design-particles.md` §11, ruling G-8):
//! the goldens, what a scope does over a batch, and what under an effect's `sprites` is a sprite. Every
//! test module is named `c73a_*`. Builder-owned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout, missing_docs, reason = "test")]

mod common;

#[path = "c13_support/mod.rs"]
mod c13_support;
mod c33_support;
#[path = "c72/support.rs"]
#[allow(dead_code, reason = "shared with c72_effects")]
mod support;

#[path = "c73/counts.rs"]
mod c73a_counts;
#[path = "c73/pictures.rs"]
mod c73a_pictures;
#[path = "c73/sprites.rs"]
mod c73a_sprites;

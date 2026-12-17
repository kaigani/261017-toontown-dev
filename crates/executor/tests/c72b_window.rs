//! M7 C7.2b builder tests of what the kernel gives the window for effects (design note
//! `reviews/M7-design-effects-window.md` §9; `docs/canvas-format.md` §24): one binary with a module per area. Every test
//! module is named `c72b_*`, so `check` skips the binary with one `--skip c72b_` (it runs in `check properties`).
//! Builder-owned. Some tests hold a picture at a gate, so the binary needs the dev-only hooks, as `c61p_commit_path`.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

mod c13_support;
mod c33_support;
#[path = "c72b/canonical.rs"]
mod canonical;
#[path = "c72b/support.rs"]
mod support;

#[path = "c72b/corpus.rs"]
mod c72b_corpus;
#[path = "c72b/first_stroke.rs"]
mod c72b_first_stroke;
#[path = "c72b/held_width.rs"]
mod c72b_held_width;
#[path = "c72b/masks.rs"]
mod c72b_masks;
#[path = "c72b/openings.rs"]
mod c72b_openings;
#[path = "c72b/pictures.rs"]
mod c72b_pictures;
#[path = "c72b/preview.rs"]
mod c72b_preview;
#[path = "c72b/shadow.rs"]
mod c72b_shadow;
#[path = "c72b/timeline.rs"]
mod c72b_timeline;
#[path = "c72b/tree.rs"]
mod c72b_tree;
#[path = "c72b/view_picture.rs"]
mod c72b_view_picture;

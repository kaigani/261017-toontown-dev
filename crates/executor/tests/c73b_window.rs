//! M7 C7.3b builder tests of what the kernel gives the window for particles (design note
//! `reviews/M7-design-particles-window.md` §13; `docs/canvas-format.md` §25): one binary with a module per area. Every
//! test module is named `c73b_*`, so `check` skips the binary with one `--skip c73b_` (it runs in `check properties`).
//! Builder-owned. Some tests hold a request at a gate, so the binary needs the dev-only hooks, as `c72b_window`.
#![cfg(feature = "test-hooks")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

mod c13_support;
mod c33_support;
#[path = "c72b/canonical.rs"]
mod canonical;
#[path = "c72b/support.rs"]
#[allow(dead_code, reason = "shared with c72b_window")]
mod support;

#[path = "c73b/carried.rs"]
mod c73b_carried;
#[path = "c73b/corpus.rs"]
mod c73b_corpus;
#[path = "c73b/far.rs"]
mod c73b_far;
#[path = "c73b/page.rs"]
mod c73b_page;
#[path = "c73b/places.rs"]
mod c73b_places;
#[path = "c73b/preview.rs"]
mod c73b_preview;
#[path = "c73b/reach.rs"]
mod c73b_reach;
#[path = "c73b/sprites.rs"]
mod c73b_sprites;
#[path = "c73b/timeline.rs"]
mod c73b_timeline;
#[path = "c73b/swarm.rs"]
mod swarm;

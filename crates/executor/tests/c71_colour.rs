//! M7 C7.1a builder tests of the colour kernel (design note `reviews/M7-design-colour-kernel.md` §10, ruling G-8): one
//! binary with a module per area. No test sets a process-wide hook; each works on fixtures of its own, so they run in
//! parallel. Every test module is named `c71a_*`, so `check` skips the binary with one `--skip c71a_` (it runs in
//! `check properties`, ruling G-8). Builder-owned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

#[path = "c71/support.rs"]
mod support;
// The package helpers (temporary folders, executors with known user folders, jobs): the contract's saved projects.
#[path = "c13_support/mod.rs"]
mod c13_support;

#[path = "c71/contract.rs"]
mod c71a_contract;

#[path = "c71/current.rs"]
mod c71a_current;
#[path = "c71/editor.rs"]
mod c71a_editor;
#[path = "c71/fix_round.rs"]
mod c71a_fix_round;
#[path = "c71/history_events.rs"]
mod c71a_history_events;
#[path = "c71/missing_render.rs"]
mod c71a_missing_render;
#[path = "c71/one_move.rs"]
mod c71a_one_move;
#[path = "c71/palettes.rs"]
mod c71a_palettes;
#[path = "c71/patches.rs"]
mod c71a_patches;
#[path = "c71/prechecks.rs"]
mod c71a_prechecks;
// The scene, square and picture helpers.
#[path = "c33_support/mod.rs"]
mod c33_support;
#[path = "c71/scene_styles.rs"]
mod c71a_scene_styles;
#[path = "c71/styles.rs"]
mod c71a_styles;
#[path = "c71/successor.rs"]
mod c71a_successor;
#[path = "c71/swatches.rs"]
mod c71a_swatches;
#[path = "c71/tint.rs"]
mod c71a_tint;
#[path = "c71/usage.rs"]
mod c71a_usage;
#[path = "c71/view_paints.rs"]
mod c71b_view_paints;

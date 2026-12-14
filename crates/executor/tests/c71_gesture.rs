//! M7 C7.1a (builder): the Edit Texture tool's gestures, kernel side (design note M7-design-edit-texture §6). The
//! formula of every handle against hand-worked matrices; every handle three ways (D-32, E-85 item 2): the window's
//! press recorded with `fill_press` and committed with `pointer_in_window_grab`, the headless replay of the same
//! samples applied on a fixture of its own, and the direct `colour.fillMapping.set` on a third; the click's selection
//! and the scene answer's overlay (one state, one answer); the gesture rule; one step; the locked drawing; the bounds;
//! the preview against the release.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

mod common;

#[path = "c71/gesture/support.rs"]
mod support;

mod c71a_edit_texture {
    #[path = "../c71/gesture/formula.rs"]
    mod formula;
    #[path = "../c71/gesture/rules.rs"]
    mod rules;
    #[path = "../c71/gesture/three_way.rs"]
    mod three_way;
}

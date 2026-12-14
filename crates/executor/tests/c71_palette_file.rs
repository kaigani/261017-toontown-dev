//! M7 C7.1a builder tests of the palette file (design note `reviews/M7-design-colour-kernel.md` §6 and §10, rulings
//! G-8 and G-9): export and import, the id policies, every refusal and hostile file with nothing imported, texture
//! intake at its bounds and the decoded-texture bound of one render. Modules are named `c71a_*`, so `check` skips the
//! binary with its `--skip c71a_`; it runs in `check properties` with the test hooks (one test lowers a process-wide
//! bound under a lock). Builder-owned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, dead_code, reason = "test")]

mod common;

#[path = "c71/support.rs"]
mod support;

#[path = "c71/file/support.rs"]
mod file_support;

mod c71a_file {
    use crate::file_support as support;

    #[path = "../c71/file/hostile.rs"]
    mod hostile;
    #[path = "../c71/file/measure.rs"]
    mod measure;
    #[path = "../c71/file/policy.rs"]
    mod policy;
    #[path = "../c71/file/refusals.rs"]
    mod refusals;
    #[path = "../c71/file/round_trip.rs"]
    mod round_trip;
    #[path = "../c71/file/textures.rs"]
    mod textures;
}

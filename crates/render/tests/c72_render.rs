//! M7 C7.2a builder tests of the final renderer's scopes (design note `reviews/M7-design-render-pipeline.md` §13, ruling
//! G-8). The module is named `c72a_*`, so `check` skips the binary with one `--skip c72a_`; it runs in `check properties`
//! and in `raster determinism`. Builder-owned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs, reason = "test")]

#[path = "c72/scopes.rs"]
mod c72a_scopes;

#[path = "c73/batch.rs"]
mod c73a_batch;

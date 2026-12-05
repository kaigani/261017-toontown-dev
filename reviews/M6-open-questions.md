# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-05, C6.2a round 1 merge: the reviewer's `c62a_r1_memory.rs` fails clippy (a stop: a reviewer file)

`cargo clippy --workspace --all-targets` (CI's `lint`) refuses `crates/executor/tests/c62a_r1_memory.rs` with
`missing_docs`: its first line is `#![cfg(feature = "test-hooks")]`, so without the feature the crate is empty and its
own `allow(missing_docs)` goes with it. The other feature-gated test files begin with a `//!` line. Proposed, the one
line and nothing else: `reviews/proposals/c62a-r1-memory-docs.diff` (a `//!` doc line above the `cfg`). With it the
workspace's clippy is clean. Until ruled, the round's push waits (it would turn `lint` red on both systems).

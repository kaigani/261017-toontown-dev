# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-14 — the merge order (F-148) stopped at step 5: `main`'s run red on `cargo deny`, serde 1.0.229 yanked

- **Done:** `review/m6-c63b-r4` merged unchanged (`b8df276e`); F-147's riders and the final merge note (`b2d09528`); the
  branch's run 49234217807 42 of 42 (one rerun of the failed job only: `desktop gui (macos-latest)`'s D-39 row
  "drawingView chrome › sceneBackground" read the control disabled in the window's tree on attempt 1, passed on attempt
  2; product code unchanged since `2bf7fc65`); `main` merged `--no-ff` as `5c73bc54` ("Merge M6: staging and
  animation", parents `d602880b` and `b2d09528`) and pushed.
- **Stopped:** `main`'s run 49250029106: `check` on both systems red, every test passing; the step `cargo deny --locked
  check` fails with `error[yanked]` for `serde`, `serde_core` and `serde_derive` 1.0.229 (`Cargo.lock`). crates.io marks
  1.0.229 yanked since the branch's green run (whose deny step passed at 07:5x UTC); 1.0.230 (2026-12-08) is the latest,
  not yanked. A rerun cannot cure it. The `m6` tag is not made. Nothing was force-pushed.
- **Proposal:** on `m6-staging-animation`, `cargo update -p serde -p serde_core -p serde_derive` (1.0.229 to 1.0.230,
  the lockfile only, three entries), the touched crates' tests locally, push, a 42-green branch run; then merge the
  branch into `main` again with `--no-ff` ("Merge M6: serde 1.0.230 after the yank", or a name you give), `main`'s run 42
  green, and the tag `m6` on that second merge commit. Precedent: run 47781614965 (`cargo deny` advisories against
  serde_json, fixed by an update; merge note §6). The merge note's §6 gains the row either way.
- **Asked:** may I build the proposal, and should the tag go on the second merge commit (the first, `5c73bc54`, stays on
  `main` as it is)?


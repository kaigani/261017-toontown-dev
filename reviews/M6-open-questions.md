# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-13, C6.3b F-138 item 1: a reviewer test counts a fill's vertices; the fill grid adds some (a stop)

- **What:** the fix for C63B-R2L-03 (design note 12 §13, commit "F-138 item 1") cuts each skin fill by the skin's grid
  before triangulating it, in the export and in the window's payload, so no rest triangle crosses a bend. The grid's
  vertices are in the payload's fill records. `c63a_r2_skin.rs` (reviewer-owned, C6.3a round 2) case 12,
  `case12_square_payload_samples`, asserts that a 150-unit square's fill records hold exactly `4 * n` vertices (the
  sampled ring alone, `n` the quality's samples); it now fails at every quality (the grid adds its cells' corners and
  crossings). Its other two cases pass; every other reviewer binary passes unchanged (C6.3b r2's 17, C6.3a's round 1).
- **Proposal:** keep the case's intent (the payload samples the ring by the quality, 05 §13.3 step 5) and drop only
  the exact count: every one of the ring's `4 * n` sample points (each side's `t = k / n`) is a vertex of the fill
  records, and every fill vertex lies inside the square or on its sides. One assertion replaced, the rest as committed.
- **Asked:** may I edit that one assertion of `c63a_r2_skin.rs` as proposed? Until then the handoff run would carry one
  red reviewer case. I keep working on F-138 items 2 and 3 meanwhile.

## 2026-12-13, CI: Windows `check` at 56.2 min warm (F-63 condition 1); a proposal, not a stop

- **What:** run 49155504967 (`2139c6b0`, the C6.3b r2 head), cache warm (restored in 25 s): `check (windows-latest)`
  56.2 min, its test step 52.9 min. F-63: past 55 minutes warm, a split is proposed; F-115 did the last one (C6.3a).
  The three runs before: 53.6 (`1b2d5448`), 49.3 (`f3b9c9ea`), 47.8 (`04f87151`). `check properties` took 26.0 to
  39.3 min on Windows over the same runs.
- **Proposal:** as F-115: C6.3b's ten test binaries (`c63b_bone_click`, `_bone_preview`, `_influence_zone`,
  `_skeleton_delete`, `_skeleton_place`, `_skin_bound`, `_skin_fold`, `_skin_outline`, `_skin_prepare`,
  `_window_fixtures`) move whole from the workspace step to the `check properties` step that runs C6.3a's, bodies
  unchanged, nothing dropped (the workspace step skips their tests by name, as it does C6.3a's). The handoff after it
  gives which binaries moved and both jobs' times.
- **When:** it is a CI edit, not product code. Under F-136's hold no pushes of product commits; I propose to make it
  after the headless session, unless the orchestrator wants it now. Details: the merge note §7.

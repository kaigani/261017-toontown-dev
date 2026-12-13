# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-13, C6.3b F-138 item 1: the outline on the fill grid against `c63b_r2_surfaces` case 09b (a stop)

- **What:** the raster row's new filled-outline case (the review's bar and rig, the release build) failed: the skin's
  edge lay 13 pixels off the outline at medium, 5 at highest (bound 3), on both back ends. The cause is the fill grid's
  own: it gave the fill's edge vertices where it crosses a grid line, and the outline and the line deform the path's
  samples only (8 a side at medium, every 75 units). On this rig the free Leg holds the bottom edge back below the bar's
  middle, so the exactly deformed edge (`anim.skeleton.deform.get` every 0.02 field) has a dent about 0.6 field long,
  not a fold (the Jacobian is 0.75 to 5 around the joint). The fill's edge follows it through its grid crossings; the
  outline and the line cut across it. Details: design note 12 §13, "The line and the outline on the grid".
- **Built locally, not pushed:** one rule for every path of a gridded skin. A stroke's centre line and the outline's
  ring are split at the grid lines as a fill's ring is, so the fill's edge, the line and the outline pass through the
  same deformed points. A builder test (`c63b_fill_grid`, the outline has a vertex at every crossing; 28 of 30 missing
  without the rule) passes, as do the window fixtures and the c33 golden, re-recorded. On a release build with the
  rule, the raster's bar case passes on both back ends at medium and highest (worst 2 pixels both ways; its outline
  pixels found at 16 levels, design note 12 §13); the same judgement on the build without the rule fails medium by
  13 pixels, and the review's step 20 captures by 26.
- **The conflict:** `c63b_r2_surfaces.rs` (headless reviewer, F-139: must pass unchanged) case 09b,
  `case09b_filled_rectangle_outline`, defines the outline as the polyline through the path's samples alone, and
  asserts every outline vertex within 0.002 unit of those chords. The crossings lie on the deformed edge, off the
  chords: 10.75 units at medium in the dent. Case 09 (the line without a fill: no grid) passes.
- **Proposal:** keep the rule, and extend case 09b's independent expectation by the same crossings: the rest ring's
  samples plus the points where it crosses a multiple of the grid side (the larger side of the fill's rest bounds over
  the quality's divisions, 2 n), each deformed by `anim.skeleton.deform.get`. One expectation extended, the rest as
  committed. **The alternative**, with no reviewer edit: drop the rule; the outline stays on the samples, and the
  raster case's judgement allows the sampling's own chord error, so at medium the outline cuts across a dent the fill
  shows.
- **Asked:** which one? Both this and the entry below (case 12) stand between the fix pass and a 42-green run. I keep
  the rule local meanwhile and go on with the OS-form rows and the receipts.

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

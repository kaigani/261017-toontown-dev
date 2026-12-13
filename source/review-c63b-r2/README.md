# Live review harness

Run from the review worktree in Git Bash, against its rebuilt release application.
The report is `reviews/M6-C6.3b-review-r2-live.md`; captures and reduced state are
in `reviews/evidence/M6-C6.3b-r2-live/`.

`timeout 530 python source/review-c63b-r2/live.py N` launches a fresh owned
application for step N, builds its rig through commands, sends real input and
writes evidence. Runtime profiles and discovery receipts stay in ignored `runtime/`.
`prepare.py` regenerates the shared launch/gesture harness from the earlier
review harness, with this round's independent steps and explicit frame-1 rest keys.

Steps 15-18 can take a saved long-fixture package as a second argument. Without
one they build the 4800-point/600-bone fixture and save `LongFixture.animpkg` in
the launch's isolated runtime folder. Loading that package starts a fresh process
and fresh preparation job. `repeat17.py <package>` runs the three independent
launches for step 17 and retains each launch's evidence separately.

`raster.py` and `outline_measure.py` contain this review's own comparisons.
The translucent swatch is seeded only in a review-owned saved package, preserving
entry compression and updating the manifest digest. Geometry and rig use commands.
No builder raster comparison or mask is imported.

After inspecting a step, `record.py commit N` records its reviewed note, commits
the authorized review files and pushes the review branch. `audit.py` checks saved
evidence; its outline failure is finding C63B-R2L-03. `prune.py` reduces large rig
reads and derives acknowledgement timing from trusted pointer timestamps.
`finalize.py` writes the complete report and checks scope, sizes, encoding and
credential-field exclusion. Superseded harness-error captures are removed there.

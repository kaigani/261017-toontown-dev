# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

- **2026-12-13, C6.3 fix pass, F-127 (built on the proposal, not a stop).** F-127 names the sparse payload "TTSK 1.2";
  canvas-format §7 makes a change of layout a new major version, so it is written as **TTSK 2.0** (§18), and a 2.0
  reader refuses 1.x. The payload is never stored, so no 1.x payload outlives a build. Also: form 1.9 is amended in
  place (state `tooLarge`; `matrix` on every skin entry, so a failed load can be drawn undeformed), since no 1.9 answer
  has left the branch. Details: design note 12 §9; canvas-format §18.6, §19.

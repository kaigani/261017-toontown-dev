# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

- **2026-12-13, C6.3 fix pass, F-126 (built on the proposal, not a stop).** canvas-format §19.7 as first written drew a
  skin's outline entry undeformed while a new pose loads. During playback or a bone drag that flickers between
  undeformed and deformed at every pose. So the window keeps the last pose loaded until the new one arrives, as a
  skin keeps its last vertices while a new stamp loads (F-130 item 1). It still draws undeformed when no pose has
  loaded or the pose failed. Details: canvas-format §19.7; design note 12 §11 (as built).

# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`.

## 2026-12-05, C6.2a round 1, F-67 item 4 (C62A-R1S-05): a recording onto a `velocityBased` channel (a stop)

The model has one curve type per channel (05 line 766; `anim.function.curveType.set`), and under `velocityBased` a
key's easing is ignored: no per-key override exists. Making the recorded stretch linear means making the channel
`interpolation`, which also reshapes every segment before the start frame. Built meanwhile: with no key before the start
frame, the channel becomes `interpolation` (nothing earlier changes). With keys before it, proposed: (B) refuse with
`anim.curveTypeUnsupported` and a hint to change the curve type first (nothing changes). The alternatives: (A) convert
anyway (the earlier segments then follow their stored easing: their shape changes, silently); (C) keep `velocityBased`
(exact at every recorded frame, the velocity's progress between frames) with a spec issue. Details: design note 7 §8.

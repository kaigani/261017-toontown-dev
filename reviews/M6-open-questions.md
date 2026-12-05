# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`.

## 2026-12-05, C6.2a round 1, F-68: the warning's code (a stop for the code only)

No existing warning code fits a recording that keeps a `velocityBased` channel (`anim.pathEndConverted` is a path end's,
`edit.optionNotApplied` a paste option's). Proposed: `anim.recordVelocityBased` (warning), "the recorded channel keeps
its velocity-based curve: exact at each recorded frame, following the node's velocity between frames", with the node
and channel in its object ids, in the envelope's `warnings` (`anim.record.run`'s result has no `warnings` member).
Everything else of F-68 is built meanwhile, without the warning. Details: design note 7 §8.

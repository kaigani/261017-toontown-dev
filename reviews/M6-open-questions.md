# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

- **2026-12-07, C6.3a (F-121 item 2), not a stop: the generic moves of a bone keep its rest values literally.**
  `anim.hierarchy.detach` of a chained bone makes it a root bone with its rest x and y (unused while chained, often 0)
  and its relative rest rotation read as absolute, so it jumps from its parent's tip and turns. An attach of a bone
  under another skeleton's bone likewise reads its rest rotation relative to the new parent. `anim.bone.parent.set`,
  and since C6.3a's fix round every deletion of a bone, keep the bone's place and direction. Proposal: the generic
  moves of a bone (attach, detach, `element.parent.set` / `.remove`) convert its rest as `anim.bone.parent.set` does.
  C6.3b's Timeline drops of bone rows send `anim.bone.parent.set` (plan §8) either way. Details:
  `reviews/M6-C6.3a-handoff-r3.md` §3.

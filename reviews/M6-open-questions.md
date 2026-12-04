# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`.

## 2026-12-04, C6.2a, the clipboard commands (not a stop: built on the proposal meanwhile)

`anim.point.paste`'s result: spec A gives `{applied[], skipped[]}` untyped (the generated declaration guesses
`applied: [bool]`, `skipped: [[id]]`). Proposed: `applied: [property]`, `skipped: [{property, reason, pointIds}]`
through a generator override for this command alone, as F-61's. Details: `reviews/M6-design-clipboard.md` §2, §8.

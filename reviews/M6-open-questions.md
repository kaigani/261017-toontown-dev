# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-05, C6.1c fix round, F-78 item 4: a lost graphics context is reported, never restored (not a stop)

Neither back end handled a lost context before C6.1c either: no `webglcontextlost` / `webglcontextrestored` listener,
no WebGPU `device.lost`; the per-frame error read reported WebGL2's `0x9242` in the canvas summary's `lastError`, and
nothing was re-created. Built now (the fix round): the loss is reported at once by its event (`webglcontextlost`, the
`device.lost` promise), independent of the 250 ms error read. Not built: restoring (re-creating the back end and the
model on the same canvas and reloading every resident drawing, as at the canvas's start). Proposed: the M11 C11.1
ticket, beside the other GPU robustness items; or in this fix round if you want it in M6 (about an hour, testable live
only after the hold).


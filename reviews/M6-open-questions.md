# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`.

## 2026-12-04 · C6.2a, design note 7 (motion recording)

Two questions before the recording code; the parts they do not touch go on meanwhile.

1. The recording options (05 §14.2) have no 01 §7.3 keys (SI-238): store them as `staging.recording.captureSpeed`,
   `.smoothness`, `.autoExtendExposure` with 05's defaults?
2. 05 §14.4 step 4's "linear segments": motion keyframes with tension 1 and 1-D keys with the `linear` easing, or should
   the recorded path also be constant-speed between keyframes?

Details: `reviews/M6-design-recording.md` §2 and §7.

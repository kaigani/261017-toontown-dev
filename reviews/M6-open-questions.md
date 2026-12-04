# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`.

## 2026-12-04 · CI, the Windows `check` job's limit on a cold build cache

Run 47380086739 (`dc266554`, the Motion tool): Windows `check` was cancelled at its 65-minute limit (`ci.yml` line 36)
with no test failed. rust-cache's environment hash changed between 15:00 and 16:49 UTC (`0a449f5a` → `e1b6a3b4`; same
`rustc 1.98.1`, same `Cargo.lock`, no Cargo or environment change in the commits between, so most likely the runner
image), so it found no cache: compiling took 30 min instead of 13, and the tests (28 min of 41 in the last green run)
did not finish. A cancelled job saves no cache, so every run will start cold and time out the same way. Proposed: raise
`check`'s limit to 85 min (one exact-line edit; O-4's 30 % headroom over a cold 30 + 41 min) until a run saves the new
cache, or a ruling on another way. The macOS jobs of the same run were never given a runner (capacity). I go on with
C6.2a's kernel work meanwhile and push nothing else until this is ruled.

Details: the two job logs' step timings and cache keys (runs 47301977966 and 47380086739).

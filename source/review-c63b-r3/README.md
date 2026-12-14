# Round 3 live harness

Run from this review worktree in Git Bash against its rebuilt release application:

`timeout 530 python source/review-c63b-r3/live.py N`

Each launch owns an isolated runtime profile and builds the stated rig through
the agent interface. Runtime discovery credentials and profiles stay ignored.
`build.sh` contains the one diagnostics/release rebuild used by this session.
`prepare.py` records the initial harness derivation; do not rerun it over the
finished harness. The runnable checks are in `steps.py` and `regression.py`.

`digest.py N` prints reduced results; `audit.py` compares captured pixels,
history, keys and selection sync and checks evidence sizes and encoding.
`record.py N commit` appends the reviewed note, commits and pushes that step.
`finalize.py` writes the final report from the adjudicated results and notes.

Report: `reviews/M6-C6.3b-review-r3-live.md`.
Evidence: `reviews/evidence/M6-C6.3b-r3-live/`.
The long fixture is built through commands in step 12 and its Cancel is clicked
with real input. Its captures retain their helper's `step15` prefix.

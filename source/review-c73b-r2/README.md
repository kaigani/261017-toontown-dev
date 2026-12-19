# C7.3b round 2 live review harness

Review target: a330e0ec, fix range 420e37d6..a330e0ec. The report is
`reviews/M7-C7.3b-review-r2-live.md`; compact receipts and captures are beside it
in `reviews/evidence/M7-C7.3b-r2-live/`.

Use Git Bash in this worktree. Build the diagnostics release with `build.sh`.
For the restart case, build the separate debug executable with
`pnpm --dir desktop tauri build --debug --no-bundle --features test-hooks`.
Build one at a time. Run `python source/review-c73b-r2/run.py CASE`.

Cases: 1, slider Escape; 101, count clamp/end and beyond-end Lifetime; 2 and 102, layout at 100 and 150 percent; 202, all narrow
field labels and lower-page captures; 3, far frames and cache pressure; 4 and 104,
shared memory on both backends; 5, legal custom sprite comparisons; 6 and 106,
the Follow race and range; 7, cold and warm playback; 107, a consecutive loop
recording; 8 and 108, engine restart and reconnect; 9 and 109, every type's
enabled sliders; 209, the remaining compact regression checks. Each application
uses its own fresh profile. Case 7 or 107 opens the saved fixture from an earlier
case, so it starts with no in-memory artwork from fixture construction.

The input helpers are copied from round 1. They check foreground ownership,
visible targets and field focus, use physical scan codes and twelve-move drags,
and read back a system-dialog path before Enter. Fixture creation and explicit
concurrent operations use the agent interface. The Jobs list is read through the
GUI's read-only host path because an attached agent cannot list the view's jobs.
Memory counters are read through a heap query; no counter or product state is
changed. Capture observers record original request timings and checkbox clicks.

`compact.py` merges supplemental receipts, removes duplicate captures and packs
restart captures. `recording_sheet.py` makes a chronological sheet of every
recorded frame. `trim_recording.py` records the exclusion of leading captures
made before the review application reached the foreground; later runs bring it
forward before capturing. `checkpoint.py` writes a provisional report and commits
a checkpoint; do not run it over the final report without preserving that report.

Runtime projects, profiles, discovery files, renders and logs are ignored and
deleted after review. No authentication data belongs in evidence. The harness
imports existing helpers read-only; it changes no product, builder or prior
review file.

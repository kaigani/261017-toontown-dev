# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-13, C6.3b round 2 fix pass: `c63b_r2_sparse` case 04/05 reads peak memory through `powershell.exe` (a stop: a reviewer file)

**The facts.**
- Run 49186908799 (`dea98a2d`, F-142's split): `check properties (macos-latest)` failed in "Builder binaries moved out of
  check (debug)". The failing test is `case04_and_05_adjacent_bone_counts_at_bound`.
- Its rendering assertions all pass on macOS ("export adjacent boundary: 436 bones deformed, 437 bones refused", the
  same as on Windows).
- It then panics at `c63b_r2_sparse.rs:263`, on `Command::new("powershell.exe")` (reading `PeakWorkingSet64`):
  `NotFound`. macOS has no `powershell.exe`.
- **This is not new with the split.** The case has never run on macOS. Before F-142 the binary was in `check`, and run
  49178353744's macOS `check` stopped at the first failing binary (`c63a_r2_skin` case 12), before it reached this one.
- Windows passes it, in this run's `check properties (windows-latest)` and locally.
- The run's other 29 jobs are green. So this case is the only thing between `dea98a2d` and the handoff's green run.
- Both jobs' times (F-142), from this run:

| Job | Job time | Test step |
|---|---|---|
| `check` Windows | 54.0 min | `cargo test --workspace` 50.8 min (was 56.2 min on 49155504967) |
| `check` macOS | 44.5 min | 41.8 min |
| `check properties` Windows | 38.2 min | the builder step 7.1 min |
| `check properties` macOS | failed at 31.5 min | the builder step failed after 4.7 min |

**The question.** The file is the headless session's, and F-139 says its binaries must pass unchanged. Which of these?

**Proposal (a): one expectation, the peak read per OS.**
- Windows: as committed.
- Elsewhere: `getrusage(RUSAGE_SELF).ru_maxrss`, the process's own peak resident set (bytes on macOS), against the
  same 2,000,000,000 bound.
- It needs `libc` as a dev-dependency of `tt-executor` (`[target.'cfg(unix)'.dev-dependencies]`). `libc` 0.2.191 is in
  the lock already, so the build gains no crate. It also needs one `unsafe` call in a test file, which the product-code
  rule allows.

**(b)** The same, but read `ps -o rss= -p <pid>` (KiB) instead. No dependency, but it reads the resident set after the
last render, not the peak: a lower bound, so a weaker check.

**(c)** No edit. `check properties` on macOS skips `case04_and_05_adjacent_bone_counts_at_bound` by name. It still runs
on Windows. This drops a case on one OS, which F-142's "nothing dropped" rules out unless the ruling says so.

**Meanwhile.**
- Nothing is edited.
- This entry was pushed when run 49186908799 completed (a push cancels a running run), so its other jobs and times
  above are known.
- The handoff (`reviews/M6-C6.3b-handoff-r3.md`) is written and waits on the ruling and a green run.

# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-05, C6.1c fix round: the playStop row again past its bound (F-77: a later failure is a finding again)

**The question.** The fix round's handoff needs a 42-green run. Run 47540157735 (`137f19a6`) is 41 of 42: in
`desktop gui (windows-latest)` the D-39 playStop row took 446.6 s against 60 s, and the Timeline toolbar Add and Show All
disabled checks failed after it. The row is correct in every run (both commands sent, the effect, no steps); only its
time varies. Should the fix round (1) fix the cause below before its handoff run, or (2) hand off on this run with the
finding recorded and the fix as its own item (C6.2b or M11)? I have not rerun the job.

**What I found.**
- The row's time on CI across this branch's last ten runs with artifacts, heads unrelated to playback: 53.9, 24.3,
  12.8, **503.1**, 38.0, 9.7, 13.6, **70.3**, 26.8, 69.5, **446.6** s. The 503.1 s run (47416204177, `3c80f4b7`, 4
  December) failed with the same three rows. The 70.3 s run (47489330152, `a96a8e69`) predates this round's changes.
- On the workstation `e626883f` (the last green run) and `137f19a6` give the same time and the same traffic. The row
  alone: 3.8 to 4.0 s on both. With software rendering on 4 E cores: 7.5 to 7.7 s on both. CI's whole table
  (`--share rest`): playStop 5.0 / 5.1 s, all 496 checks pass on both. Requests per 5 s of playback: the same reads
  within 3%, the webview's main thread 75% idle on both. The cursor's place over the window makes no difference. So
  nothing this round added explains it.
- **The likely cause, a pre-existing one:** during playback the window sends about eleven reads per frame (about 270 a
  second at 24 fps), most of them document reads that a frame change does not affect. Panels re-read on every
  `app.state.changed`, which fires once per played frame. For example the camera list sends `anim.camera.list` and
  `anim.camera.current.get` every frame; `cell.selection.get` goes out 3.3 times a frame; `element.get`,
  `xsheet.exposures.get` and `element.drawing.list` once each. On the GPU-less runner the window is near saturation
  even when green (26.8 s against 4 s here). Small differences between runners then tip it into a backlog that grows
  for as long as playback runs. That is why the times are bimodal, and why the Timeline checks after it find a window
  whose tree is still stale.
- **My proposal for (1):** document reads ignore an `app.state.changed` whose `changed` is only the frame (the
  payload already says what changed, `run.rs`). This changes no behaviour, since a frame change changes no document
  data, and cuts about eight of the eleven reads per frame. Then rerun the GUI job as the evidence. Estimate: half a
  day, with Vitest for each reader. Details: `reviews/M6-C6.1c-handoff-r2.md` §1.

**Meanwhile:** C6.2b step 3 continues locally (the Motion tool's drag preview, the motion point page and its two host
reads), not pushed, so no run replaces the handoff's.

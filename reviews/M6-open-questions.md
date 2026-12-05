# M6 open questions for the orchestrator

Ruling F-59 item 4: each stop for a ruling is written here, newest first (date, the part, the question in two or three
lines, where the details are), and pushed at once. An entry is removed when it is answered; the answer is in the
ledger of `reviews/M6-C6.1-plan.md`. Ruling F-69: a small choice is built on its proposal and recorded here as "built on the
proposal, not a stop"; a stop is only for a guess that would cost more than an hour to undo.

## 2026-12-05, C6.1c fix round: the playStop row again past its bound (F-77: a later failure is a finding again)

**The question.** The fix round's handoff needs a 42-green run. Run 47540157735 (`137f19a6`) is 41 of 42: in
`desktop gui (windows-latest)` the D-39 playStop row took 446.6 s against 60 s, and the Timeline toolbar Add and Show All
disabled checks failed after it. The row is correct in every run (both commands sent, the effect, no steps); only its
time varies. I have not rerun the job. See "Asked" below.

**What I found.**
- The row's time on CI across this branch's last ten runs with artifacts, heads unrelated to playback: 53.9, 24.3,
  12.8, **503.1**, 38.0, 9.7, 13.6, **70.3**, 26.8, 69.5, **446.6** s. The 503.1 s run (47416204177, `3c80f4b7`, 4
  December) failed with the same three rows. The 70.3 s run (47489330152, `a96a8e69`) predates this round's changes.
- On the workstation `e626883f` (the last green run) and `137f19a6` give the same time and the same traffic. The row
  alone: 3.8 to 4.0 s on both. With software rendering on 4 E cores: 7.5 to 7.7 s on both. CI's whole table
  (`--share rest`): playStop 5.0 / 5.1 s, all 496 checks pass on both. Requests per 5 s of playback: the same reads
  within 3%, the webview's main thread 75% idle on both. The cursor's place over the window makes no difference. So
  nothing this round added explains it.
- **The likely cause, a pre-existing one:** during playback the window sends about eleven reads per played frame (about
  270 a second at 24 fps). On the GPU-less runner the window is near saturation even when green (26.8 s against 4 s
  here). Small differences between runners then tip it into a backlog that grows for as long as playback runs. That is
  why the times are bimodal, and why the Timeline checks after it find a window whose tree is still stale.
- **Correction (the same day):** most panels already skip a frame-only `app.state.changed` (ruling E-84,
  `frameOnlyNotice`). The per-frame reads are:
  - the main toolbar's camera list, which missed that rule: two reads a frame. Fixed locally, with a test that fails
    without the fix; not pushed;
  - the components that show the current cell, which re-read on `timeline.currentFrame.changed` by E-84's design: the
    Cells page's element, drawings and exposures, and the current element's `cell.selection.get`, about 3 a frame;
  - the status bar's `ui.statusBar.get`, about 1.4 a frame;
  - the Camera view's mapping, once a frame.

  So the saving open to M6 without changing E-84 is the camera list's two reads, not "about eight of eleven" as first
  written. A larger cut, for example the current cell's facts taken from one per-frame notice rather than four reads,
  would be a change to E-84's design.

**Asked:** (1) push the camera list fix and rerun the GUI job as the evidence, with the handoff on that run; or (2) hand
off on run 47540157735 with the finding recorded and the row's variance as an item (M11 C11.1 or a CI change); or (3)
something else.

**Meanwhile:** C6.2b step 3 continues locally (the Motion tool's drag preview, the motion point page and its two host
reads), not pushed, so no run replaces the handoff's.

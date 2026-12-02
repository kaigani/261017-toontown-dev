# M5 merge note: Timeline and Exposure Sheet

Branch `m5-timeline-xsheet` off `main` at `7f93687e` (tag `m4`). Builder: Claude Opus 5.5. Plans:
`reviews/M5-C5.1-plan.md` (rulings E-1 to E-20 and their successors in its §15) and `reviews/M5-C5.2-plan.md` (§17,
rulings E-51 to E-89). Design notes: `reviews/M5-design-timeline-kernel.md`, `reviews/M5-design-timeline-view.md`,
`reviews/M5-design-xsheet-view.md`, `reviews/M5-design-font-scan.md`, `reviews/M5-design-handler-panics.md`.

## 1. Checkpoints and closures

| Checkpoint | Scope | Closure |
|---|---|---|
| C5.1a | Timeline kernel: `timeline.*`, interactive playback, the timing-gesture interpreter, the `xsheet` composition | handed off on `ba8e1946` (run 45100267389, 36 of 36); round 2 on `908088c3` (run 45124085313, 36 of 36), `reviews/M5-C5.1a-handoff-r2.md`; round 3 on `658cc6ed` (run 45163891820, 36 of 36), `reviews/M5-C5.1a-handoff-r3.md`; closure check clean (`291bb3bd`); rulings E-36 to E-39 on `08f66f1c` (run 45206466211 attempt 2, 36 of 36), the handoff's §8; **passed (ruling E-42)** |
| C5.1b | the Timeline view | **passed (E-65)**: head `376583ed`, run 45531678228 (38 of 38), addendum `1f183ecd`; two full rounds, a closure check in two parts and a second reading, all findings closed; reviewer file edited under ruling: `c31_r1_selection_budget.rs` (E-46) |
| C5.2a | the Exposure Sheet's kernel: the undo history's memory bound (E-51), the seven `xsheet.*` commands, thumbnails, the light table saved with the scene, the cell commands' gaps A to F of 04 §13.20, sounds and media in cell commands (E-67) | **passed (E-79)**: head `a003f66f`, run 46455474591 (38 of 38, attempt 5; only jobs the service never gave a runner were rerun), `reviews/M5-C5.2a-handoff-r3.md` at `dcbc9a4d`; round 1 seven P2, round 2 two P2, the closure reading one P2 (E-77), all closed; reviewer files edited under ruling: E-64, E-72, E-75, E-76, E-78 (diffs in `reviews/proposals/`) |
| C5.2b | the Exposure Sheet window, the cell contexts and dialogs in both views, the light-table panel (E-57), the Properties Element and Peg page (E-59), the Cells panel (E-58), the inspector's selected cell (SI-168), Paste as New Drawings (E-80) | handed off on `7af0c88d` (run 46557338648, 40 of 40), `reviews/M5-C5.2b-handoff.md`; round 1 (one static reading, two live sessions) answered on `21d04fc3`/`d7283c3d` (run 46634312739, 40 of 40), `reviews/M5-C5.2b-handoff-r2.md`; round 2 (static reading, live closure) answered on `6a3dd214` (run 46665710398, 40 of 40 at attempt 3; only jobs no runner took were rerun, §6), `reviews/M5-C5.2b-handoff-r3.md` at `ecf752dd`; every finding closed in the builder's response, the orchestrator's diff reading of `d7283c3d..6a3dd214` done; the last live closure check clean (`review/m5-c52b-r3` at `607bcf89`, `reviews/M5-C5.2b-r3-live.md`, 0 findings; ruling E-88); final head `ed8eaccb` (run 46719838490, 40 of 40 at attempt 4; only jobs no runner took were rerun, §6), the handoff r3 addendum; reviewer files edited under ruling: E-87 (strengthening only: three three-way tests gain the applied replay, all agree; diffs in `reviews/proposals/`). **passed (E-89)**: round 1 nine P2, round 2 four P2 (three stood), two observations ruled defects, the last live check clean; no P1; rulings E-80 to E-89 |

**M5 passed (E-89):** C5.1a with E-42, C5.1b with E-65, C5.2a with E-79, C5.2b with E-89.

CI grew from 36 jobs (M4) to 40: `timing gui` on both systems (C5.1b, E-12) and `sheet gui` on both systems (C5.2b,
E-81: the D-39 table's Exposure Sheet rows, split from `desktop gui` by the rows' family).

## 2. What M5 delivered

- **The Timeline's kernel (C5.1a).** The 28 commands of C5.1 (`timeline.*`, `playback.*`, the transfer options); one
  kernel state for each pair of commands that reach it (SI-202); the Timeline settings in the 01 §7.3 keys (SI-203);
  interactive playback on a ticker with rate, force rate, loop and range, the window's views following every frame
  through a host-only notice (SI-207); the timing-gesture interpreter (press, release, abort on a snapshot, replayed
  headless from the window's recorded samples exactly: SI-205); the handler-panic containment (E-26, E-29; the
  window's restart path checked live in C5.1b).
- **The Timeline view (C5.1b).** The panel with its rows, tracks, ruler, playhead, playback range and toolbar; every
  drag of the plan's §6.3 through the interpreter, compared three ways in CI (`timing gui`); the row, cell and ruler
  context menus and their dialogs; the keyboard; scaling and macOS behaviour; the window budgets on a 1,003-row scene
  (the kernel's commit cost found there is §8's first limit).
- **The Exposure Sheet's kernel (C5.2a).** The undo history's memory bound (1 GiB, never below 200 steps; SI-217); the
  seven `xsheet.*` commands (display, panels, column widths, the light table's list, add, move, remove, set); drawing
  thumbnails (cached by drawing and revision, never blocking a command: E-56); the static light tables and column
  widths saved with the scene; the cell commands' gaps A to F of 04 §13.20; sound placements and media cells in the
  cell commands (E-67, SI-219, SI-220); the revision log bounded by memory (E-73, E-77, SI-222).
- **The Exposure Sheet window (C5.2b).** The sheet (frames down, columns across; 1,000 columns drawn for what 40 cost),
  its headers, toolbar and element list; selection, the arrows and typing in a cell (`cell.label.set {createMissing}`,
  E-54); the sheet's gestures through the Timeline's interpreter (compared three ways in CI); every context menu of
  04 §12.8 and every dialog of the cell commands, in both views (16 D-44 flows); the light-table panel in the sheet
  (E-57); the Properties panel's Element page, with the peg's Loops and Constant Z (E-59); the Cells panel and its
  slider (E-58, SI-223); the drawing inspector following the selected cell (SI-168); Paste as New Drawings (E-80).
  The sheet scrolls itself while a drag nears its edge (E-82); a dialog waits while its submission is out and keeps a
  refusal's line until the next answer (E-85, E-86); a drag whose subject changed meanwhile says so, also when the
  change takes the pointer away (E-86); the arrows move the current cell and leave the selection, in both views
  (E-84).
- **Playback costs nothing outside what shows the frame.** The window's components read narrow parts of the store; a
  test plays thirty frames through the whole shell and allows only the components that show the frame, each with its
  reason (E-84 item 3; `desktop/src/test/playbackRenders.test.tsx`); `app.state.get` reads the playback clock (E-86).
- **Parity and coverage.** Every implemented command bound, agent-only with its reason, or deferred with its owner
  (PA3); the 62 deferred entries M5 found at its start are 31, none owned by M5 (§3). The D-39 table covers every
  commanded control with rows or a reason (CI: 395 rows in `desktop gui`, 83 in `sheet gui`, run 46665710398); D-44
  every dialog (the sheet's eight dialogs: 18 flows with real input before each handoff).

## 3. The deferred list by owner (D-31): none owned by M5

31 entries in `desktop/src/ui-bindings/deferred.json`, each with its owner and the location its control will have:

| Owner | Entries | Commands |
|---|---|---|
| M6 C6.1 | 1 | `anim.path.sample` |
| M6 C6.2 | 12 | `anim.camera.create`, `anim.camera.set`, `anim.function.curveType.set`, `anim.function.key.add`, `anim.function.key.duplicate`, `anim.function.key.remove`, `anim.function.key.set`, `anim.function.list`, `anim.function.preset.apply`, `anim.path.point.add`, `anim.path.point.remove`, `anim.path.point.set` |
| M7 C7.1 | 6 | `colour.fillMapping.get`, `colour.fillMapping.set`, `colour.missing.list`, `colour.recolour.apply`, `colour.recovery.run`, `colour.selection.apply` |
| M8 C8.1 | 1 | `timeline.soundWaveforms.set` |
| M8 C8.3 | 5 | `doc.asset.embed`, `doc.asset.export`, `doc.asset.list`, `doc.asset.relink`, `doc.asset.remove` |
| M9 C9.1 | 2 | `element.drawing.delete`, `element.drawing.duplicate` |
| M10 C10.1 | 2 | `render.frame.run`, `render.range.run` |
| M10 C10.2 | 2 | `draw.vectorize.preview`, `draw.vectorize.run` |

Other work M5 leaves to a later milestone:

| What | Owner | Why |
|---|---|---|
| The project's derived `thumbnail` (10 line 348; line 742: the package's representative frame, regenerated on save; 08 §6.2), named in `doc.derivedUnavailable` | M9 C9.2 (the scene manager and storyline) | Not an Exposure Sheet thumbnail: the milestone that saves the package's representative frame and shows it (ruling E-68). The drawings' derived `thumbnail` is done in C5.2a |
| Splitting a sound placement by inserting cells inside it (refused today with `cell.notApplicable`, reason `splitsSound`) | M8 C8.1 | SI-219, ruling E-67 B |
| Reset Media without a known source length (disabled with the kernel's refusal, reason `sourceLengthUnknown`) | M8 C8.3 | ruling E-75 |
| The sheet's scene selector (shown, disabled with its owner) | M9 C9.2 | 04 §12.2; the scene manager |
| The transform fields and velocity of the Element page (shown, disabled with their owner) | M6 | ruling E-59 |
| The key-list diff by frame (the undo history's growth with keys, §8) | M11 C11.1 | ruling E-44 |

## 4. The spec issues M5 raised (SI-201 to SI-224)

Each in `plan/spec-issues.md` with its sections, the interim decision built and the question for the user.

| SI | What was built | What the user is asked |
|---|---|---|
| SI-201 | Transfer options had two vocabularies and three stores: one store per operation in the 01 §7.3 key, kept field by field (E-13, E-19) | Which defaults hold, 01 §6.3's or 04 §11.14's? |
| SI-202 | One state reached by two or three commands (current frame, element, range, loops): one kernel state each, the same events | Confirm, or name one canonical command per state (and whether `app.frame.set` clamps too). |
| SI-203 | 04's Timeline settings against the 01 §7.3 keys: the 01 keys and defaults, 04's categories mapped onto them (E-6, E-16) | Which defaults hold, 04 §5.1's or 01 §7.3's; is bone its own category? |
| SI-204 | The playback range is saved per scene in `session.json`, outside revisions and undo | Add a field to the scene (10 §4.3) and accept undo, or confirm session state. |
| SI-205 | Timeline and sheet gestures have no `pointer` form: agents send the structured commands; the window's gestures go through one kernel interpreter, replayed exactly | Should `pointer` accept `view: "timeline"` and `"xsheet"`? |
| SI-206 | `timeline.view.set` has no vertical position: the window's own; `revealElementId` scrolls a row into view | Add a first-row parameter, or confirm. |
| SI-207 | Playback frames for the window's views: a host-only notice per played frame; agents get the throttled event | Confirm. |
| SI-208 | Undo labels of the Timeline's drags: each step carries its command's registered label | State labels in 04 if others are wanted. |
| SI-209 | The playback rate has no preference key: kept per user in the settings store | Add a key to 01 §7.3, or confirm. |
| SI-210 | No query reads the Timeline view: `timeline.view.set` with no parameters answers it | Add `timeline.view.get`, or confirm. |
| SI-211 | The Timeline's modifier roles: one table (`timeline-layout.json`) read by the kernel and the window | Confirm, or specify the roles. |
| SI-212 | Delete on cells, 01 against 04: superseded by SI-213 | Nothing (see SI-213). |
| SI-213 | Plain Cut, Paste and the Timeline's Delete, 04 against 01: the plain commands stay as built since M3 (E-17) | Should the plain commands follow 04's options, or does 01 §6.2's fixed behaviour stand (and 04 §13.16 to §13.17 change)? |
| SI-214 | `timeline.playbackRange.changed` names no scene: both events raised as spec A defines; the Timeline reads the range again (E-24) | A spec A addition: should the event carry `sceneId`, or be raised for the current scene only? |
| SI-215 | A command that needs the system fonts before they are read waits at most 20 s, then `command.timeout` with reason `fontsLoading` (E-43) | Confirm, or define a dedicated code (for example `fonts.notReady`) in 11 §10. |
| SI-216 | Show Timeline Selection: `revealElementId: null` reveals the current element's row, one reference for the menu, the key and an agent | Confirm `null`, or add an explicit form to the `timeline.view.set` row; and confirm the key (`/`). |
| SI-217 | The undo history's memory bound has no value in the specification: a fixed 1 GiB, never below 200 steps (E-51, E-60) | Confirm 1 GiB, or name a preference for it in 01 §7.3 (a size, or a share of memory). |
| SI-218 | The static light table has two command families: one panel in the sheet sending `xsheet.lightTable.*`; `drawAid.staticLightTable.*` agent-only (E-57) | Keep both families as equivalents, or retire one from spec A. |
| SI-219 | Inserting cells inside a sound placement: refused (`splitsSound`); placements after it move; deferred to M8 C8.1 (E-67 B) | What inserting cells inside a sound does (split it, move all of it, or refuse), for M8. |
| SI-220 | A media column's cells, 04's drawing bank against 10's sequences: a cell holds a source frame, stored as sequences (E-67 A) | Does a media element own a bank (04 §14.1) or play sources (10 §4.15), and what do its cells name? |
| SI-221 | The dialog rule for an agent's `ui` commands: kept as M4 built it (E-70, D-12) | Does "agent mutations" (11 §6.4 line 237) include `ui`-kind commands that change no focus? |
| SI-222 | The revision log's retention against its memory: bounded at 256 MiB, kept documents released first, then the oldest records (E-73, E-77) | Does 10 AG-09's retention yield to a memory bound for records that keep whole documents, or do the records keep a lighter form? |
| SI-223 | The Cells panel's slider: the panel follows each step, the views follow at the release (E-58's alternative) | Is a preview path wanted, so the views show the substitution live (a scene drawn with one cell's drawing replaced, not committed)? |
| SI-224 | A refusal shown to a person (the status line at the left of the status bar) is outside `ui.statusBar.get`'s six members: an agent cannot read it; `description` stays the item under the pointer (E-88) | Should the status line be a segment of 01 §9.1 and a member of `ui.statusBar.get` (a spec A addition)? |

## 5. Spec A additions proposed to the user (none built, ruling D-57)

From `plan/spec-issues.md`, "Spec A additions proposed by M5, for the user":

| Proposed row | Why | Without it |
|---|---|---|
| `doc.state.get` result member `caughtPanics: int` | how many handler panics the engine contained since it started (E-29), so an agent or a test can tell a call failed unexpectedly without reading stderr | stderr, the host-only `shell.handlerPanicked` notice (window only), `ExecutorHandle::caught_panics` for embedding code and tests |
| `timeline.rows.list` row member `shownInTimeline: bool`, or a read of the effect-parameter setting | the window cannot read the effect-parameter setting (04 §2.9); under E-40 the rows the setting hides are left out of `timeline.rows.list` | the window draws what it is given; until effect elements exist (M7) no such row exists, and M7 is asked the question |
| `engine.degraded` event (`{message}`) | an MCP client learns of a degraded engine from an event, not from its next call's `internal` (E-29) | the host-only `shell.engineDegraded` notice (window only); an agent sees `internal` with reason `engineStopped` and the hint |

## 5a. The default keys chosen (04 line 1256: "the concrete key map is a UX task")

04 §16's design decision asks for single-key defaults for the high-frequency timing commands. In the default key map
(`crates/executor/src/keymap-default.json`):

| Command | Key | Since |
|---|---|---|
| Previous / Next Frame (`app.frame.move`) | `,` / `.` | before M5 |
| Previous / Next Drawing (`app.frame.move {unit: "drawing"}`) | `Shift+,` / `Shift+.` | before M5 |
| Play / Stop (`playback.start`, `playback.stop`) | `Enter` / `Shift+Enter` | before M5 |
| Previous / Next Element (`element.current.move`) | `[` / `]` | M5 C5.2b round 1 (accepted for now, ruling E-84 item 4) |
| Previous / Next Element in Exposure Sheet (`{order: "xsheet"}`) | `Alt+Shift+,` / `Alt+Shift+.` | M5 C5.2b |
| Show Timeline Selection (`timeline.view.set {revealElementId: null}`) | `/` | M5 C5.1b (SI-216) |

**Not chosen: the cell commands' defaults.** Add / Remove Exposure, Insert / Delete Blank Cell, Set Exposure 1 / 2 / 3
/ N and Extend Exposure have no default key. The C5.1 plan's §6.5 placed them in C5.2 and the sheet's design note said
they have them (corrected); neither checkpoint added them. Each is bindable (01 §8.4) and in both views' cell menus. A printable
single key cannot serve while a cell takes typing (E-54: a digit or letter starts a name in the current cell), so a
default needs a chord or a ruling on where single keys apply; proposed for a ruling with the closure.

## 6. Tests that failed on a run later made green, and what was done (the M11 list)

Every test that failed on a run whose fix or rerun made it green: its cause and what was done (no rerun in the hope it
passes; reruns only for runner faults, named).

| Test (owner) | Runs | Done |
|---|---|---|
| `drawing byte gate (macos-latest)`: every three-way row recorded before the row "zoom (click)" (the builder's `scripts/c42-gesture-equivalence.py`) | 45082297045 (on `869a18e4`; Windows green in the same run; macOS green on `main`) | **not a margin: a product defect from M4.** The Drawing view's canvas reads its mapping (`draw.viewMapping.get`) at mount and again after reporting its size; the host serves a window's calls concurrently, so the mount read (the old 497-px height) answered last and the canvas kept the old mapping (offset 248.5 against the kernel's 242) until the zoom row's `shell.view` made it read again. The window's gestures mapped with the stale offset, so the window, the replay and the direct commands disagreed. Not macOS-specific (the slower runner made the late answer likely). Fixed with the D-89 read gate on the mapping reads (`desktop/src/canvas/mappingRead.ts`, used by `CanvasView.tsx`); the D-89 sweep had covered the panels, not the canvas's own mapping. Vitest `src/canvas/mappingRead.test.ts` answers the older (mount) read last and expects the newer read's mapping (ruling E-20) |
| `drawing byte gate (macos-latest)`: every row of "Gesture equivalence three ways for the C4.4b tools" (the builder's `scripts/c44b-gesture-equivalence.py`) | 45114345189 (on `6c68ebbf`; Windows green in the same run; green on macOS in 45100267389) | **not a margin: a race in the M4 script.** It opened the views, slept a fixed 1 s and read their sizes; on this run the Drawing view had not reported its canvas size yet, so the script read the headless virtual 1920 x 1080 (SI-069), gave engine 2 that size, and its D-32 check compared the wrong size with itself. Every replay on engine 2 then mapped the window's samples differently (the window's own mapping centres a view of about 330 x 109 px), while the window and the direct commands agreed. Fixed: a bounded wait until every view has a reported size, not the virtual default, stable over two reads 0.5 s apart; the same race fixed in `scripts/c43-gesture-equivalence.py` (the Camera view). No product change |
| `drawing byte gate (macos-latest)`: eleven agent rows of "three-way" in the Camera view, from "scene transform: corner scale" on (the builder's `scripts/c43-gesture-equivalence.py`) | 45174410122 (on `5c3005e9`, documents only; product `658cc6ed` green in 45163891820) | **not a margin: the gate's design.** The script read the window's Camera view size (920 x 310), stable over two reads 0.5 s apart, and started engine 2 with it; the window's layout then narrowed the view to 861 px (the size every other macOS run reports) before the first gesture, so engine 2's mapping was 29.5 px off the window's (every replayed point 18.4375 drawing units to the left; the corner, skew and pivot presses missed their handles). The first three rows passed only because a click and two relative moves do not depend on the offset. **What the three byte-gate failures share** (this row, the mapping read of the first row, the script's sleep in `c44b`): each took the window's view geometry at one moment and assumed it held when the gestures were mapped; waiting longer narrows the race and cannot close it, since the window's layout settles asynchronously. **The design change:** the gate now checks the geometry per gesture against the mapping the window recorded with that gesture (`c43.geometry_at_gesture`, used by `c43` and `c44b`; `c42` already replays through the recorded mapping): when engine 2's view maps the same, the replay is in view space and compared exactly (D-32); when not, it replays through the recorded mapping within the stated tolerance and the row and the manifest name it (`geometryChanged`). Engine 2 is not restarted at the new size: the rows run in lockstep (revisions and id streams), which a restarted engine would break. No product change |
| the reviewer's `desktop/src-tauri/tests/c41_r3_review.rs::part_b_freshness::opening_closing_restart_and_reload` (`await_rendered` false after every window reported the broadcast count) | local, on `98211101` (after E-43, `25c145c9`); passed in the search-rule run of E-43 by timing | **a product race, introduced by E-43 and fixed:** the font module announced the list as read (`shell.fontsLoading {waiting: false}`) from its own thread whenever the scan ended, so an event could be broadcast between a window's report of the count and the check, and the windows were no longer up to date. Reproduced five times out of five with the announcement restored. Fixed without touching the reviewer file: the read is announced only when a caller missed the list (it waited, or a state read skipped text), which a process that never needed the fonts early never does; a state read that skips text just as the scan ends announces it itself, so the window always gets its cue |
| `lint (windows-latest)`: the reviewer's Vitest `src/test/c03-r1-tooling.test.ts` (it runs `tests/adversarial/c03-r1-tooling.py`, whose `cargo tree --locked` needs every crate) | 45151994419 (on `f3156690`; green in every earlier lint run) | **a margin, named:** the lint job has no Rust cache (ruling O-4) and runs the front-end tests before any cargo step, so the suite updated the crates.io index and downloaded the crates inside the test's 60 s spawn limit, and the limit killed it (status `null`). Fixed without touching the reviewer files: the job fetches the locked crates (`cargo fetch --locked`) before the front-end tests; the later cargo steps needed them anyway |
| the builder's `c31_r1_selection_budget` (macOS) | 45243854755 (on `b40b9750`) | **cause not established.** No change touched its code path; the neighbouring tests ran at their usual times; it passes locally 6 of 6, and 10 of 10 under load. Watched since: not seen again |
| `bundle (windows-latest)`: the IPC benchmark in the real webview timed out (exit 2, no report in 120 s) | 45258623690 (on `71f41e06`), 45262565711 (`bd21a442`), 45271575259 (`ff263a23`); green from 45285128916 (`e49f558b`) | **not a margin: a product defect of C5.1b, fixed.** The Timeline panel (from `9c286555`) had no height of its own and its tracks canvas no CSS height, so the canvas's pixel height was its layout height and the size observer grew it at every resize: about 1,480 px a second from start-up, with no project, a re-render and a report every frame. On a runner without a GPU the front end never idled: the start-up watchdog added to the benchmark (`ff263a23`) reported no uncaught error and the pings still at their third burst of four after 90 s. Fixed in `5f3ab9fa` (the panel fills its dock area; the canvas fills an area of its own it never sizes); probed stable at 67 px; the D-39 table checks the layout (OS form) |
| the reviewer's `c41_r5_review::independent_large_state_budgets` (Windows) | 45262565711 (on `bd21a442`) | **not a margin: a product regression of C5.1b, fixed.** The availability pass with 10,101 elements took 41 ms against 16 ms empty (bound: empty + 20 ms): the Element menu's `element.hierarchy.select` precheck copied the scene tree for one element's relations, and the Play menu's range-mode check marks computed the scene length. Fixed in `e1286383` (`hierarchy::path`, `range_mode`); locally 7.56 ms against 7.49 ms |
| `desktop gui (windows-latest)`: the builder's D-39 row "main toolbar › lastFrame" (`the Timeline does not show timeline.row.…`) | 45285128916 (on `e49f558b`) | **a margin, named:** the row's setup waited 10 s for TlA's row to reach the window's tree, and the runner needed more. The wait is 20 s, as the table's other tree waits, and asks for the panel again halfway (`04884e4f`). No product change |
| `check (macos-latest)`: the step `cargo deny --locked check` (`failed to fetch advisory database https://github.com/RustSec/advisory-db`, the clone asked for credentials: `could not read Username for 'https://github.com'`) | 45329543219 (on `4bf5e145`) | **the runner's fetch, not the product:** every test of the job had passed; the advisory database's clone from GitHub was refused. Not rerun on that commit; the next push's run checks it again |
| the reviewer's `c23_r4_closure::cancelled_session_document_and_prefs_batch_exports_nothing` (Windows `check`) | 45447170146 (on `5360c051`, documents only; the product green in 45423494791) | **a margin, named:** `draw.inspectorPreview.set` on the test's crowded drawing (3,000 strokes) answered `command.timeout` against the test's own 200 ms command budget on the runner; no M5 change touches that command or the drawing inspector. Not rerun |
| the reviewer's `c34_r2_protocol::cancelled_calls_are_silent_and_following_calls_are_answered` (macOS `check`) | 45490862349 (on `3c675534`) | **a margin, named:** the test sends the cancellation 30 ms after the call (a fixed sleep) and expects the cancelled `render.range.run` in the activity record once; the record holds no entry for it, so the cancellation reached the server before the call was dispatched and nothing ran (the call stayed silent, as the test's first assertion requires). No M5 change touches cancellation, rendering or the activity record. Not rerun |
| the reviewer's `c23_r4_closure` (shared setup `prepare`: `draw.selection.set` on the 3,000-stroke drawing answered `command.timeout` against the test's 200 ms budget; the other two tests then failed on the poisoned serial lock) | local workspace run before C5.2a's first handoff | **a margin, named:** the call's own work measures 29 to 40 ms; the binary passed alone (3 of 3) and under 40 busy processes (5 of 5); the workstation was under memory and disk pressure from other work at the time. C5.2a touches no drawing-selection command. Recorded in `reviews/M5-C5.2a-handoff.md` §1 |
| `check` on both systems, `lint` on both, `desktop diagnostics` on both | 45588608805 (on `7254032b`, C5.2a round 1's kernel fixes) | **three defects of the change, fixed in `3a3c9ea5`:** the reviewer's copy of the old header-drag oracle in `c52a_r1_gestures.rs` (edited under E-72); `engine.ts`'s `thumbnailsRead` without the read's new `failed` member (TS2322); clippy's complex-type lint on `sound_shift`'s return type. The local workspace run then found the extend precheck (E-67 F) filling an unbounded `toFrame` and overflowing a vector's capacity (`tt-mcp` `c31_r2_protocol`, `c31_round1_protocol`): bounded to the frames the handler accepts, same commit |
| the reviewer's `c24_r2_routes::break_apart_leaves_the_line_layer_to_the_oracle_and_makes_one_group_per_glyph` (`review properties release (windows-latest)`: `draw.text.add` answered `command.timeout`, "the system fonts are still being read") | 45631063556 (on `2329d987`) | **the runner's first font scan outlasted the call's wait** (E-43's 20 s). Not rerun; not seen again. E-79's standing note: if it turns a job red a second time, no rerun, a proposal that needs no reviewer-file edit (for example, the step reads the fonts once before the property binaries run) |
| the reviewer's `c52a_r1_history::p1_mixed_history_whole_document_and_negative_floor` (`check properties (macos-latest)`: `(200..400).contains(&total)` failed) | 45656605610 (on `92a40899`) | **a race in the reviewer file:** `set_history_bound` is process-wide and both of its tests set it with no lock; run in parallel, one could make its 400 changes under the product's bound. Under E-78: one file-level mutex taken by each test that sets the hook, no assertion, value or step changed (`a003f66f`, `reviews/proposals/E-78-c52a-r1-history.diff`); every binary where more than one test sets a process-wide hook swept the same way. 30 runs under CPU load: 0 failures (15 of 30 before) |
| eight macOS jobs and their dependants (no step run: "The job was not acquired by Runner of type hosted even after multiple attempts") | 46455474591, attempts 1 to 4 (on `a003f66f`) | **runner capacity:** only the jobs never given a runner were rerun (`gh run rerun --failed`), as directed; 38 of 38 at attempt 5; no test failed in any attempt |
| `lint (windows-latest)`: the Timeline's Vitest `a colour the kernel refuses keeps the Marker Colour dialog open` | 46521018119 (on `09c5f364`, C5.2b's first run) | **a test fault:** the test read the dialog's refusal before the status line's event (published from an effect after the commit); it now waits for that state, as the rename case does (`299c822a`). No product change |
| `desktop gui` on both systems: the D-39 row "Exposure Sheet element list › visibility" read no undo step (the change itself held) | 46521018119 (on `09c5f364`), then macOS again in 46538607187 (on `80afe0cd`) | **a test fault, in two parts:** the table first read `edit.history.get` at absolute positions from offset 0, so past 1,000 steps of its shared history every row's steps read as none (`80afe0cd`: read from the row's position). The second run showed that at the 1,000-step limit (plan §6) each new step discards the oldest and the position stays put, so a read from the row's starting position found nothing: the rows now find their steps by step id (`7af0c88d`). No product change |
| `desktop gui (windows-latest)` cancelled at its 60-minute limit (the D-39 step 44 min 51 s, failed; a cancelled job keeps no log or artifact, so its failing row cannot be read) | 46538607187 (on `80afe0cd`) | **the job's time:** with the sheet's rows the table outgrew the job. Ruling E-81: the sheet's D-39 rows run in `sheet gui` on both systems (30 minutes), split by the rows' family, each job's end check proving every row ran in exactly one; after the split `desktop gui` takes 45 min 25 s on Windows and 29 min 19 s on macOS, `sheet gui` 18 min 6 s and 18 min 46 s (run 46557338648). The failing row was most likely the history read above (same table, same position) |
| `check (windows-latest)`: `cargo test` stopped with "couldn't read `crates\render\src\lib.rs`: A device which does not exist was specified (os error 433)" on several files, the post-job steps then without their action folders | 46557338648, attempt 1 (on `7af0c88d`) | **a runner fault** (the runner's drive went away mid-job): rerun alone, green at attempt 2 |
| `desktop gui (macos-latest)`: the C4.1 e2e's "the OS window has the requested size, which the kernel holds" and "the window geometry persisted" (the kernel reported a 1,024 x 677 screen and the 860 x 600 window maximized; after the restart a 1,920 x 1,080 screen) | 46557338648, attempt 1 (on `7af0c88d`) | **a runner fault** (the runner's display changed size within the job; M5 does not touch window geometry): rerun alone, green at attempt 2. The same job's D-39 step held in both attempts |
| the builder's Vitest `the menu key acts on the current cell as the kernel has it when pressed (E-48)` (`lint (windows-latest)`: no `cell.blank.add` sent) | 46587159372 (on `21d04fc3`) | **a test fault:** the cell menu is corrected in place to the kernel's current cell and the corrected item's availability is asked again; the test clicked the item while that answer was out, so the click met a disabled item. It now waits for the corrected item to be enabled (`2137e6b4`). No product change |
| the reviewer's Vitest `src/test/c01-r3-node.test.ts` (`lint (macos-latest)`: `spawnSync node ETIMEDOUT` at its 120 s limit) | 46587159372 (on `21d04fc3`) | **the child process did not exit:** all eleven subtests of `tests/adversarial/c01-r3-boundary.test.mjs` passed (about 3.4 s together, the log's TAP output), then the `node --test` process stayed until the limit. M5 does not touch the lint and build configurations or the IPC boundary. Rerun with the next push's run |
| the builder's three-way sheet cases (`timing gui`, both systems: the plans were not the cases' gestures; the three ways agreed) | 46587159372 (on `21d04fc3`) | **a harness fault from E-82's auto-scroll:** on the runner's six-row sheet a case pressed on a sheet an earlier case had scrolled, and its drag sat in the new edge band and scrolled it. The harness gives the sheet's dock area a known height, scrolls the sheet to its top before each case and refuses a case whose points are in the edge band (`985a9002`). No product change |
| `desktop gui (windows-latest)` cancelled at its 60-minute limit (every step passed): the D-39 row `main toolbar › playStop` took 384.6 s and 507.2 s against 18.5 s before E-82 | 46587159372 (`21d04fc3`, 58 min), 46597023242 (`985a9002`, 61 min); measured in 46617298264 (`756a547a`) | **a product regression of E-82 item 6, fixed:** every dock tab read the whole store and rendered at every playback frame; with the runner's playback (no GPU) every engine call then answered late (a state read 191 s, a trivial read 6.4 s after Stop). The tab and its title read only what they show (`d7283c3d`): the row takes 19.1 s and the job 45 min 8 s (run 46634312739). A test counts a tab title's renders across playback frames (none); the D-39 playback rows fail past 60 s. Did not reproduce on the workstation |
| four macOS jobs cancelled with no step run | 46617298264 (on `756a547a`) | **runner capacity:** not rerun; the next head superseded the run |
| `sheet gui (macos-latest)` cancelled with no step run ("The job was not acquired by Runner of type hosted even after multiple attempts") | 46649305550 (on `9463a851`, handoff r2, documents only; the product head green in 46634312739) | **runner capacity:** not rerun (documents only) |
| eight macOS jobs and their dependants, then two (no step run: the same message) | 46665710398, attempts 1 and 2 (on `6a3dd214`) | **runner capacity:** only the jobs never given a runner were rerun; 40 of 40 at attempt 3; no test failed in any attempt |
| the builder's D-39 rows in the OS form (real input, workstation): "Cells panel › slider" (the click reached the Drawing view's toolbar), then the slider's end row (nothing sent), "Exposure Sheet cell menu › Paste", "Element page › Type" and "› Deformable" | local, on `357f4cf6` before handoff r3 | **two product defects of C5.2b, fixed in `6a3dd214`:** the Cells page (and the Properties panel, §7) did not scroll in a dock area shorter than its content; the slider's release read the place of its last change event, which React does not send for a range input the panel had set (the release reads the slider's own value; Vitest test). **Two harness faults:** the Paste row aimed below a four-row sheet (the fixture sizes the sheet's area); the Type and Deformable rows stated the wrong step label (taken from the kernel's declaration). Then 83 of 83 |
| `lint (windows-latest)`: the builder's M4 Vitest `modalFocus.test.tsx` "Tab and Shift+Tab cycle inside the modal" (Tab from OK stayed on OK) | 46714550056 (on `336e64fc`) | **a test fault:** the test pressed Tab before the dialog's passive effect had registered the modal (the stack empty while the dialog showed; 3 of 15 local runs); a real key press flushes pending effects first. The helper waits for the background to be inert (`ed8eaccb`, 40 of 40); the E-85 item 3 test asserts the sheet is inert before its Escape. No product change |
| six, four, then one macOS job (no step run: "The job was not acquired by Runner of type hosted even after multiple attempts") | 46719838490, attempts 1 to 3 (on `ed8eaccb`) | **runner capacity:** only the jobs never given a runner were rerun; 40 of 40 at attempt 4; no test failed in any attempt |

## 7. M4 defects found by M5

| Defect | Found | Fix |
|---|---|---|
| The Drawing view's canvas mapping read without a read gate (the row of §6, run 45082297045) | C5.1a CI | the D-89 read gate on the mapping reads (`desktop/src/canvas/mappingRead.ts`), Vitest `mappingRead.test.ts` (ruling E-20) |
| **After a handler panic the desktop never offered the restart.** The watchdog counted a miss only for an unanswered heartbeat and an answer only for an `ok` one; a dead document thread answers at once with `internal`, so neither was counted, the engine was never marked not responding, and the banner with Restart and the recovery data never appeared | C5.1a round 1, the handler-panic note §1.3 (ruling E-26 item 4) | ruling E-29 item 3: a heartbeat answered with the stopped `internal` (`engineStopped`) marks the engine at once (`desktop/src-tauri/src/watchdog.rs`, unit tests); the live check `scripts/c51b-engine-restart.py` (a test-hooks build stops the engine on a trigger file): the banner 3.7 s after the stop, the restart question's two choices, Recover with the autosave (`894f6a66`); also `reviews/manual/M5/C5.1b-engine-restart.md` |
| **The list of failed reads covered the not-responding banner** (from M4 C4.1, `App.tsx`, `styles.css`): both were fixed at the same place; while the engine is stopped every read fails, so the list was drawn over the banner's text and most of its Restart button | C5.1b, the live restart check (a screenshot of the stopped engine) | the two stack in one container, the banner first; the live check asserts Restart is reachable by a click (`894f6a66`) |
| **`project.open {onUnsaved: "save"}` of the open project's own path loses the unsaved edits from the open document** (from M1 C1.2 and C1.3, `run.rs` `install_guarded`): the open's job reads the file first, and only at install the dirty project is saved (`save_open_project`); reopening the same path installs the copy read before that save, so the edits are on disk but gone from the document, and the next save writes the old copy over them | C5.1b, the kernel budgets tool (it saved and reopened its scene to drop the undo history; the reopened scene was empty) | **fixed under ruling E-45** (in C5.1b round 1; written during the GUI hold, its tests run when the hold lifts): the cause was a race, not only an order: the save is written at the invoking command's commit, while the job thread started inside the handler read the file at once (and found the project's own lock still held, so it could open read-only). `project.open` and `project.recovery.open` now wait in their job for the invocation to finish on the document thread before reading anything (`after_invocation`); `project.backup.open` reads a backup synchronously and installs an untitled copy, so it was not affected. Tests `crates/executor/tests/c51b_open_saves_first.rs` (a document edit, a history position away from the saved one, session state; the recovery data afterwards) |
| **`anim.key.add` costs in proportion to the keys already on the nodes it touches** (from M3, observed, no budget of its own): keying 200 pegs at one frame took about 1.2 s with no keys yet and about 10.8 s with 75 to 100 keys on each (release, the plan's §6.2 scene); each key addition is also an undo step holding the touched curves, so building many keys through commands grows with their square (20 GB at 2,500 frames x 200 pegs) | C5.1b, building the budgets' scene (`examples/c51b_budgets.rs`) | a known limit owned by M11 C11.1 (§8, ruling E-44); the budgets key frames 1-400 only and save and reopen to drop the history |
| **Every document change costs in proportion to the whole document** (from M1 C1.2, the model's staged commit, `Document::with_patched_entries`): the commit rebuilds the derived data and runs the whole document's integrity check (`Document::issues`, which walks every element's keys); on the plan's §6.2 scene (1,003 rows, 200 pegs with 100 keys each) any change, a rename, a lock, an undo or a Timeline bar move, takes about 450-480 ms (266 ms in the model's check), against 6 ms on the same rows without keys | C5.1b, the release-to-commit budget (`examples/c51b_budgets.rs`, `reviews/evidence/M5-C5.1b/budgets-kernel.json`): bar move 483 ms and row reorder 519 ms at p95 against 50 ms | a known limit owned by M11 C11.1 (§8, ruling E-44) |
| **A frame command waits without bound for the system font list** (from M2 C2.1, `crates/vector/src/fonts.rs`): the first command that needs it (in the reproduction, `render.frame.run` and `inspect.hitTest` on the sample fixture with Bob hidden) blocks until the background scan of every system font file finishes; when the scan is slow (a cold machine, many fonts, an antivirus scanning each file on first open) the command fails with `command.timeout` and the hint to retry | C5.1a CI, run 45206466211 (§6) | ruling E-43 (C5.1b, `25c145c9`, `b40b9750`, `0498023e`): a command that needs the list waits for it at most 20 s, then answers `command.timeout` with `details.reason: "fontsLoading"` (SI-215); a command without text never waits; the scan's duration goes to stderr. The §6 row for `c33_bitmap` leaves with it (green since) |
| **The window's text-focus sensor stayed set after the focused field left the page, on macOS** (from M4 C4.1, `windowHooks.ts` `useTextFocusReport`): it reported only on `focusin` and `focusout`, and WebKit fires no `focusout` for a focused element that is removed (the start screen's field when a project opens, an editor that closes), so the kernel kept `textFocus: true` and refused an agent's plain keys and Shift+F10 with `ui.busy` until the next focus change; Primary chords were unaffected. Shown by E-52 (the agent's Shift+F10 now meets the text-field rule): every D-39 context row of the MCP form on macOS failed | run 45471231219, `desktop gui (macos-latest)` | the report also follows a change of the page (a `MutationObserver`) and sends only a changed fact; `desktop/src/shell/textFocusReport.test.tsx` (a focused field removed with no `focusout`, which jsdom follows as WebKit does; fails without the fix); `3c675534` |
| **The static light table is not saved with the scene** (from M4, the interim panel of SI-126, `commands/timing.rs` `TimelineState.light_tables`, whose comment says "stored per scene with the session state"): 04 §15.3 says the panel contents are saved with the scene; `persistence.rs` writes no light table, so the entries are lost when the project closes. Found while planning C5.2 | `reviews/M5-C5.2-plan.md` §1, §5 | C5.2a (§5 of the plan): saved and restored with the scene, entries whose drawing, element or scene is gone dropped on read; the one-state test with `drawAid.staticLightTable.*` (E-57). **Done in C5.2a** (`56090b66`; `c52a_xsheet_commands.rs`) |

| **`app.state.get` answered `playback.playing: false` during playback** (from M1, `9c4d2445`: a placeholder of the state's shape, never connected when M5 C5.1a made playback); `timeline.playback.get` answered `true` at the same moment | C5.2b round 2's live closure (ruling E-86 item 3) | `app.state.get` reads the playback clock (`crates/executor/src/commands/app.rs`); `c52b_playback_one_state.rs` reads both while playing, after ticks and after stop (`357f4cf6`) |
| **The Properties panel did not scroll** (from M4 C4.4a, `f325f598`): in a dock area shorter than its content the lower fields lay past the bottom, clipped and unreachable; M4's pages fit, M5's Element and Cells pages do not | C5.2b, the OS-form D-39 run before handoff r3 (a real click on the Cells slider reached the view below) | the Cells page and the Properties panel scroll as the History panel does (`styles.css`, `6a3dd214`) |

## 8. Known limits, in plain words (tickets for M11 C11.1, ruling E-44)

- **On a large animated scene every change takes about half a second to commit.** On the plan's §6.2 scene (1,003
  rows; 200 pegs with 100 keys each) any document change, a Timeline bar move or row reorder, a rename, a lock, an
  undo, takes 450 to 520 ms (release, p95: bar move 483 ms, row reorder 519 ms, against the Timeline's 50 ms budget;
  receipt `reviews/evidence/M5-C5.1b/budgets-kernel.json`; in round 1 a cell move that changes cells, 510 ms,
  `reviews/evidence/M5-C5.1b-r2/budgets-kernel.json`). The same rows without keys commit in 6 ms. The Timeline's
  own part is under a millisecond (press 0.8 ms, the interpreter's replay 0.9 ms). Diagnosis: the model's staged commit
  (`Document::with_patched_entries`, M1 C1.2) rebuilds the derived data and runs the whole document's integrity check
  (`Document::issues`, which walks every element's keys: 266 ms alone); the executor adds about 200 ms. The fix checks
  the entries a commit touched and the rules that cross entries, not the whole document.
- **On a very large drawing, memory grows by about 10 MB for each edit until 256 edits are held** (since ruling E-73,
  until about 256 MB are held: the oldest copies are then let go). In detail:
- **Each recent revision keeps its own copy of the document's index.** Every commit rebuilds the document's derived data,
  its object index included (`Document::rebuild_derived`, M1 C1.2), and the revision log keeps the `before` document of
  each of the last 256 revisions while their changed objects fit its budget (`SNAPSHOT_WINDOW`, `SNAPSHOT_OBJECT_BUDGET`,
  which weighs the objects a change touched, not the index each snapshot holds). On the sample with a 20,000-stroke
  drawing, 300 note changes hold about 3.1 GB (about 10 MB per change; measured locally with
  `crates/executor/tests/c52a_history_size.rs` at 20,000 strokes, which runs with 1,000 in CI; found while measuring the
  history for ruling E-70). The same rebuild is the commit cost above; the fix shares the index of
  the entries a commit did not touch: M11 C11.1's ticket, with E-44's commit cost above (ruling E-73 item 2), and a snapshot
  step of the undo history holds the entries it shared with the live document once later edits replace them there (24 MB
  in that test). **Bounded meanwhile (E-73 items 1 and 3):** the undo history counts the memory its steps hold (within
  1.5 times of the allocator's measure for small, medium and large values), and the revision log keeps its earlier
  documents within 256 MiB by the same estimate (each weighed by the entries it replaced and its own index), the oldest
  let go first; a revision whose document was let go still diffs exactly from its back-patches, only slower. Since E-77
  the records' other holdings count too (back patches, a snapshot in `back`), and past the bound the oldest records go
  whole, never the newest: a diff from an older base answers `doc.diffUnavailable`, which in a session of large
  whole-document records (checkpoint restores on a big drawing) can come before 10 AG-09's last save or 10,000
  transactions (SI-222, the user's).
- **Keying many nodes slows down as keys accumulate.** `anim.key.add` on 200 pegs at one frame takes about 1.2 s with
  no keys yet and about 10.8 s with 75 to 100 keys on each peg (release). Each addition costs in proportion to the keys
  already on the curves it touches (the commit above, plus the undo record below).
- **The undo history's memory grows with the square of the keys added.** A key added to a curve changes the length of
  its key list; keys carry no `id`, so the model's diff (`crates/model/src/change.rs`, `diff_into`) replaces the whole
  list, and the step keeps every touched curve's list before and after. A step's size is proportional to the keys
  already on the curves it touches, so n additions hold memory proportional to n squared: building the §6.2 scene with
  2,500 key additions on 200 pegs in one history reached 20 GB. What bounds it today: a level limit of 1,000 steps
  (`crates/executor/src/history.rs`, `MAX_STEPS`, the oldest discarded first) and, since C5.2a, a memory bound of
  1 GiB (ruling E-51, SI-217): each step is measured from its patch when recorded, and while the total passes the
  bound the oldest steps go, never below 01 §6.1's 200. The history therefore stays bounded; what remains is that a
  step's size grows with the keys already on the curve, so fewer steps fit on a heavily keyed scene. The fix, a key-list
  diff by frame, is M11 C11.1's ticket (E-44).

Known limits that are the user's decisions, not M11 tickets:

- **The Cells slider changes the views at the release, not while it moves** (SI-223; the Cells panel's own preview
  follows each step).
- **A thumbnail may stay on screen while its refresh is pending**, with the progress line on (04 line 830; E-85 item 4);
  a refresh that fails or answers for another state removes every image not confirmed since the latest change.
- **The cell commands have no default keys** (§5a).

## 8a. For the user, in one place

- The questions of the spec issues, one per issue (§4, the last column; SI-212 has none) and the three Spec A additions
  (§5).
- **The default keys of Previous and Next Element are `[` and `]`** (accepted for now, ruling E-84 item 4); 04 line 1256
  leaves the concrete key map to a UX task. Previous and Next Element in Exposure Sheet keep `Alt+Shift+,` and
  `Alt+Shift+.`; the cell commands have none yet (§5a).
- **An agent cannot read a refusal shown to a person.** The status line that tells the person a command or a drag was
  refused is the window's own, outside `ui.statusBar.get` (01 line 1162); a refused window drag sends nothing (SI-224,
  ruling E-88).
- The checks only a person can make (§9), about 1 h 20 min in all.

## 9. Checks only a person can make

The manual scripts in `reviews/manual/M5/`, each with its steps and a result block for the person who runs it:

| Script | What a person checks | Time |
|---|---|---|
| `C5.1b-timeline-mouse-and-trackpad.md` | the Timeline's drags, scrolling and zoom with a mouse and with a trackpad | ≈ 10 min |
| `C5.1b-timeline-keyboard.md` | the Timeline from the keyboard | ≈ 6 min |
| `C5.1b-timeline-macos.md` | the Timeline on macOS (Option and Command roles, the trackpad, the menu bar) | ≈ 6 min |
| `C5.1b-timeline-display-scaling.md` | the Timeline at 125 % and 150 % display scaling | ≈ 5 min |
| `C5.1b-playback-displays.md` | playback on a 60 Hz display and on an uncapped one | ≈ 6 min |
| `C5.1b-agent-and-person-timing.md` | an agent edits timing while a person drags a bar | ≈ 5 min |
| `C5.1b-engine-restart.md` | the engine stops: the banner, Restart, Recover | ≈ 5 min |
| `C5.2b-xsheet-mouse-trackpad-keyboard.md` | the Exposure Sheet with a mouse, a trackpad and the keyboard: scrolling, drags, the exposure edge, the headers, the light-table drop, Escape, typing in a cell | ≈ 15 min |
| `C5.2b-xsheet-panels-and-dialogs.md` | the sheet's toolbar, element list, every context menu and dialog (both views, Paste as New Drawings), the light table, the Element and Peg page, the Cells window, the inspector | ≈ 20 min |

Workstation receipts that need real input or a GPU, run by the builder and repeated by the live reviewer sessions:

- the D-39 table's OS form (`scripts/c43-d39-bindings.py --mode os`): the rows CI's MCP form names with a reason
  (typed input, tabs, native menus, the Activity panel's sessions);
- the D-44 dialog flows (`scripts/c43-d44-flows.py`), opened by a real secondary click (the sheet's, among them OK
  after a corrected refusal without Tab, before every C5.2b handoff: E-86);
- the three-way rows with real OS input (`scripts/c51b-timing-three-way.py --external`);
- the window budgets against the plan's bounds, in debug and release, after idle, several runs (the Timeline's on the
  1,003-row scene; the sheet's on 1,001 columns by 9,999 frames: `reviews/M5-C5.2b-handoff.md` §5).

## 10. Merged

Merged into `main` as `3a1f4355` ("Merge M5: Timeline and Exposure Sheet", ruling E-89); `main`'s CI run 46756300945,
40 of 40 jobs green (attempt 3; only jobs no runner took were rerun); annotated tag `m5` on the merge commit.

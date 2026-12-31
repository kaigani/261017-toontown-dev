# M8 design note 6: the sound element editor, without the audio engine (C8.1b part 3)

Not gated (the brief gates notes 1 and 3 and the sidecar). Spec: 07 §9 (the editor), 01 §5.2 (the `soundEditor`
panel), 07 §15.1 (the working copy). The kernel side exists since C8.1a (design note 2 §4: `sound.editor.open`,
`close`, `state.get`, `state.set`; while the editor is open, the sound commands on its element read and edit the copy).
This note is the window. What needs decoded audio (waveforms, the source's duration, playback, scrubbing, the clip
indicator) is marked **note 1** and comes when that note is approved; the controls are there and disabled with the
kernel's reason until then.

## 1. Where the editor lives

- 01 §5.2 lists the editor as a panel, `soundEditor` ("(window)"): a dock panel that floats by default, shown and
  hidden by Window › Sound element editor (already in the menu). It is not a separate OS window as the Colour Editor
  is: the copy lives in the kernel, so the window holds no pending value and needs no commit hand-off.
- The kernel tells the window: `sound.editor.open`, `close` and a switch emit **`shell.soundEditor`**
  `{open, elementId, editorId}` (a new notice, as `shell.colourEditor`). Corrected after the build: the copy's edits
  are not document changes and announced nothing, so the panel showed its own drags late; every change of the open
  editor's copy or of its state (`sound.editor.state.set`) now announces `shell.soundEditor` too (not on a dry run or a
  refusal), and the panel reads the editor afresh at each. `sound.editor.open` itself shows and focuses the panel (as the Effect preview's commands show
  theirs), so an agent's open shows it too and the panel need not be mounted to hear the notice; on `open: false` the
  panel shows its empty state and stays where it is.
- With no editor open the panel shows "No sound element is being edited." and an **Edit Current Sound** button
  (`sound.editor.open {}` on the current element; disabled with the kernel's reason when it is not a sound element:
  07 line 370).
- Cancel while the copy is dirty asks **Discard changes to <name>? / Keep Editing** (default Keep Editing, D-49);
  Discard sends `sound.editor.close {commit: false}`; a clean copy closes without asking. Closing the panel (its tab,
  or the Window menu) only hides it: the editor stays open in the kernel with its copy, shown again as it was when the
  panel is shown. 07 says nothing about closing the window: **SI-293** (interim as stated; this replaces the first
  draft, which asked at the panel's close: the dock has no veto on a tab's close, and the kernel keeps the copy anyway).

## 2. Layout (07 line 375: "its layout is design work")

Top to bottom: the element panel (frame axis) with its transport and fields; the current-sound panel (seconds axis)
with its transport and fields; the zoom and scrubbing row; the lip-sync area; Import, Delete, OK and Cancel. At the
panel's minimum (520 × 420) both canvases keep 96 px of height and the field rows wrap.

## 3. Element panel (07 §9.2)

- A canvas: a frame ruler, each placement as a bar labelled with its start and stop frames, the selected one
  highlighted, the current-frame indicator, the lip-sync strip under the bars where a track exists (letters only;
  shapes come with C8.2b).
- Gestures (pure planner `desktop/src/soundEditor/gesture.ts`, Vitest):
  - a click on the ruler, or a drag of the indicator, sets the editor's current frame (`sound.editor.state.set {currentFrame}`);
  - a click on a bar selects it (`state.set {selectedPlacementId}`);
  - a drag of a bar's body sends `sound.placement.move {placementId, startFrame, onOverlap: "clamp"}` at the release
    (07: drags stop at neighbours);
  - a drag of its start handle (6 px) sends the same, since 07 keeps the length;
  - a drag of its stop handle sends `sound.placement.trim {placementId, stopFrame}`, bounded by the next start − 1
    and by the natural end, the planner's own clamp.
- A ghost follows the drag (red where the kernel would refuse), and Escape aborts, as the Timeline's drags do.
- Fields:
  - Start frame and Stop frame: numeric fields over `sound.placement.move` and `.trim`; 07's clamping is the
    kernel's `onOverlap: "clamp"` and the planner's bound; an invalid entry reverts at blur.
  - Current frame: read-only.
  - Streamed: `sound.element.streamed.set`.
- Element transport (first, previous, play/stop, next, last, loop):
  - first, previous, next and last set the current frame;
  - loop is `state.set {loop}`;
  - play/stop waits for **note 1**.

## 4. Current-sound panel (07 §9.3)

- **Header:** the file name and the §2.4 properties line. The line needs decoded properties: **note 1** (until then
  the file name and "—").
- **Canvas:** a seconds ruler; the kept range between the in- and out-point as a band (the waveform is **note 1**);
  the in- and out-point handles; the envelope line and its points; the playback pointer (**note 1**). The axis runs
  from 0 to the source's duration, or to the out-point while the duration is unknown (**note 1** makes it the
  source's).
- **Gestures**, each sent at the release:
  - the in handle sends `sound.placement.set {inPoint}`, the out handle `{outPoint}`;
  - a drag of the band slides both (`{inPoint, outPoint}`, one call);
  - a click on the envelope line sends `sound.envelope.point.add {time, left, right}` (the level from the pointer's
    height, full at the top);
  - a point's drag sends `sound.envelope.point.move`, its time clamped between its neighbours and its level to 0..1;
    Shift (the constrain modifier) changes the level only;
  - dragging a point out of the panel vertically, or Delete with a point selected, sends `sound.envelope.point.remove`.
- **Context menu (07 §9.5):** Fade In, Fade Out, Fade In and Out (`sound.fade.apply`, 0.5 s or the selected range)
  and Remove Envelope (`sound.envelope.clear`).
- **Fields:** Start time and Stop time (3 decimals), Loop count and Volume (a slider −50..50 with its readout), each
  `sound.placement.set`. The clip indicator is **note 1** (a peak).
- **Transport:** rewind sets the pointer to the in-point; play/stop is **note 1**.

## 5. Zoom, scrubbing, lip-sync area, import and delete

- Zoom (0..100, default 50) scales both axes: `state.set {zoom}`. Scrubbing is `state.set {scrubbing}`; it is heard
  only with **note 1**.
- The lip-sync area (07 §9.6) is C8.2b's: shown, every control disabled with owner "M8 C8.2b" until then.
- Import is `sound.import` (disabled with the kernel's "arrives with" reason until note 1). Delete is
  `sound.placement.remove` on the selected placement (disabled when none).
- OK sends `sound.editor.close {commit: true}` (one step, Edit Sound) and Cancel `{commit: false}`.
- On an empty element: empty canvases, only Import enabled (07 §9.8). With no placement selected every field is
  disabled.

## 6. Entry points (07 line 368)

- Already sending `sound.editor.open`:
  - the Timeline row and cell menus' Edit Sound;
  - the Exposure Sheet header's Edit Sound;
  - Properties' Edit Sound.
- Added here:
  - a double-click on a Timeline clip (design note 5 §3) sends `{elementId, placementId}`, so that placement is
    selected;
  - the Sound tools palette (`soundTools`, 01 line 371) gets its own short note when it is built.
- The main menu: corrected at the end of C8.1b. This bullet first said 01's menu tables have no Edit Sound and none
  is added; the spec has no main-menu table (the menu is `desktop/src/ui-bindings/menu.json`), and 07 lines 156 and
  368 name the main menu. Element › Import Sound… (`sound.import`, as a new element) and Element › Edit Sound
  (`sound.editor.open`, the current element) are added, each with its D-39 row. Their references leave the target
  open; the GUI's completion (`host.rs` `complete`, which a menu click, the menu's tree and the key dispatch share)
  names the current scene and the current element (`c81b_kernel`).

## 7. Tests and rows

- Rust: `shell.soundEditor` on open, close and switch (c81b).
- Vitest:
  - the panel's empty state;
  - the fields and their commands;
  - the planner's clamps (neighbours, frame 1, natural end, envelope neighbours, levels);
  - the close prompt;
  - the parse of `sound.editor.state.get` and `sound.placement.list`.
- D-39 rows for every control and gesture in the `sound gui` share, with D-44 flows for the close prompt.
- OS-form rows in `reviews/manual/M8/C8.1-sound-editor.md`.
- Three-way rows for the editor's gestures (plan §9), built instead of waiting for a kernel replay: the editor's
  gestures are the window's own, so the three ways are the gesture through the window (dispatched pointer events, or
  real OS input with `--external`), the planner replayed on the samples the canvas received (its commands must equal
  what the window sent), and those commands run directly from the same start (the editor's state and copy must equal
  the window's; the document untouched). Thirteen cases (`desktop/src/diagnostics/soundEditorCheck.ts`), run by
  `scripts/c51b-timing-three-way.py` after the Timeline's. The canvases carry what the panel shows as their value
  (`shownKey`), so a client waits for the panel to show the kernel's state (D-45).
- A dispatched pointer has no capture to take: the panel's `setPointerCapture` is guarded, as the Timeline's.
- SI-288's question (`soundFlows.ts`): Edit Sound refused with `sound.editorDirty` asks Commit / Discard / Cancel
  (Cancel the default), then closes the editor that way and opens it on the element asked for. Reached only without a
  control while the precheck disables the controls (open question Q6).

## As built with the audio engine (C8.1b, readings for review)

- **What plays.** `sound.editor.state.get` (and `.set`'s answer) gains `playing` `{playbackId, kind, frame, time}`
  while a one-shot of the editor's element (`kind: "element"`) or of one of its placements (`"placement"`) plays:
  `frame` is the scene frame heard, `time` the selected placement's source time there (each null within the device's
  lead or past the end). After every call the kernel's settle moves the editor's current frame, and its playback
  pointer when the selected placement sounds, to what is heard (07 §9.2 "the indicator follows"; §9.3 "shows the
  playing position"); the indicator stays where the sound got to when it stops. A one-shot has no clock ticks, so
  the panel reads the state every 40 ms while `playing` names a playback, and stops reading when it ends.
- **The playback pointer** is editor state: `pointer` (source seconds of the selected placement; its in-point by
  default and after a selection change), set by `sound.editor.state.set {pointer}` within the kept range (outside:
  `sound.outOfRange`; with no placement selected: `arg.invalid`). The answer's `pointerFrame` is the pointer's scene
  frame in the placement's first loop. A click or drag on the seconds ruler sets it; Rewind sets the in-point.
- **The transports.** Element: Play sends `sound.play {elementId, fromFrame: currentFrame, loop}`, Stop
  `sound.stop {playbackId}`. Reading: with Loop on, 07 says nothing of where the loop starts; `sound.play` loops between
  its two frames, so the element loops from the current frame to its last frame. Current sound: Play Sound sends
  `sound.play {placementId, fromFrame: pointerFrame}` (spec A's `sound.play` has frames, not seconds: the pointer's
  frame, a frame's precision), Stop Sound `sound.stop {playbackId}`. Each button's availability is read on the plain
  reference (`{elementId}`, `{placementId}`, `sound.stop {}`) so a moving frame does not ask again.
- **Scrubbing** (07 §8.3 continuous, §9.4): with the editor's Scrubbing and Sound Playback on, and nothing playing, a
  change of the current frame plays the element's mix in a 40 ms window around the frame's middle, and a change of
  the pointer the selected placement around the pointer (its first loop), each through the engine's one pending
  slot (a slice not yet heard is replaced). During a drag of the indicator or the pointer the panel sends each new
  position at once; without Scrubbing it sends the release only.
- Tests: `c81b_output::the_editors_transports_answer_what_plays_and_the_indicator_and_pointer_follow`,
  `the_editors_scrubbing_plays_around_the_indicator_and_the_pointer` (each fails with its settle block removed);
  `soundEditor/SoundEditorTransport.test.tsx`; `gesture.test.ts` (the pointer).


# M8 design note 5: sound in the Timeline and the Exposure Sheet, without the audio engine (C8.1b part 1)

Not gated (the brief gates the audio engine, note 1). This note covers the parts of C8.1b that read and edit placements
and need no decoded audio: the sound rows' read model, their bars and gestures in the Timeline, the sound columns'
cells in the Exposure Sheet, and the sound items of both cell menus. Waveforms (peaks), playback, scrubbing, the Play
menu switches' effect and the Properties sound panel's Import wait for note 1; the sound element editor's window is
part 3 of C8.1b (its own note); the lip-sync mode of the column is C8.2b.

Spec: 07 §6, §7.1, §7.2, §7.4; 04 §17.2, line 1494 (`clips`); the Timeline's gesture design
(`reviews/M5-design-timeline-view.md` §3: the window computes nothing about the document).

## 1. Read model

- `timeline.rows.list`: a sound row's `clips` lists every placement, by start frame, as 04 line 1494 gives it:
  `{clipId, file, from, to}` (`file` the asset's name, `from`/`to` its start and stop frames). The document's
  placements: while the sound element editor holds a working copy the Timeline shows the committed state (07 §9.1).
- `xsheet.exposures.get` already answers `clips` (C5.1); unchanged.

## 2. Timeline drawing

- Each clip is a bar from `from` to `to` in the element's colour (07 §6.1), solid: the waveform needs the peaks of note
  1, so `sound.waveforms.set` changes nothing drawn until then (the switch is stored and answered, C8.1a). The file
  name is drawn inside the bar where it fits, as a block's label is.
- A sound row has no element bar, keyframes or loop handle: its clips are its bars.

## 3. Gestures (the kernel's timing-gesture interpreter)

Two zones on a sound row, classified by the kernel as every other zone is (`timing_gesture::zone_at`):

| Zone | Where | Target |
|---|---|---|
| `clipEnd` | within the end-handle width of a clip's last frame's right edge | `SoundClipEnd {row, element, placement, start, stop, maxStop}` |
| `clipBody` | the rest of a clip | `SoundClip {row, element, placement, start, stop, minStart, maxStart}` |

- **Click** on a clip (no drag): the row's click (select the element, make it current) and
  `sound.range.select {placementId, mode: "whole"}`, which selects the placement's frames as cells: "selects that
  placement (and its element)" (07 §6.2). *Delete* then empties those frames (the cell delete of a sound column, 07
  §7.2), which removes the placement. (Corrected at the end of C8.1b: this was stated but not built; `edit.delete`
  refused a sound column's cells with `edit.wrongElementType`. It now empties them by `sound.range.delete`'s rule,
  `c81b_sound_cells`. Cut and Copy still refuse them: there is no sound clipboard, open question Q10.)
- **Drag a clip**: the release sends `sound.placement.move {placementId, startFrame: start + travel}` (`onOverlap`
  `reject`). The window previews a ghost bar at the travelled frames, drawn as invalid outside `minStart..maxStart`
  (the frames between the neighbours), where the release is refused with `sound.overlap` and nothing changes.
- **Drag a clip's end**: the release sends `sound.placement.trim {placementId, stopFrame}` with the travelled stop
  frame, at least `start`; the preview stops at `maxStop` (the frame before the next placement). Past the natural end
  the kernel clamps (its `clamped`); the window cannot know the natural end before the sound is read (note 1).
- **Double-click**: opens the sound element editor on that placement (`sound.editor.open {elementId, placementId}`,
  built with the editor's window in part 3; its two presses are clicks, which select the clip). The cell menu's Edit
  Sound names the placement under the cell too.
- A locked sound element's clips: the drag is planned as for any clip and the kernel refuses it with `element.locked`
  (`sound.placement.move` and `.trim` check the lock, design note 2), reported as every refused Timeline gesture.
  (Corrected after the build: this bullet first said the press classifies as the row.)
- Escape, a lost capture, a blur or an engine change abort as every Timeline drag does.

## 4. Exposure Sheet

- Cells a placement covers draw a band in the element's colour (the rotated waveform comes with note 1); the first
  cell shows the file name, the last a stop mark (07 §7.1). The column stays read-only to typing
  (`xsheet.columnReadOnly`, 04 line 1357).
- Cell menu (07 §7.2): *Select Whole Sound*, *Select to Sound Start*, *Select to Sound End* send
  `sound.range.select {placementId, mode, frame}` for the clip under the cell (`whole`, `fromStart`, `toEnd`);
  disabled off a clip (no `placementId`).

## 5. Timeline cell menu

*Split Sound* sends `sound.placement.split {placementId, frame}` with the clip under the cell (it sent `{frame}`);
disabled off a clip. *Fit Sound* stays disabled: no command declares it (SI-283).

## 6. Tests and rows

- Rust: the interpreter's classify and plan for both targets (click, move, refused move, end drag, locked row), and the
  rows' `clips` (c81b).
- Vitest: the rows' parse, the clip drawing, the two menus' items and parameters, the ghost's validity.
- D-39 rows for the clip drag, the end drag, the click and the three select items; OS-form rows: the same with real
  input (`reviews/manual/M8/`).

## 7. Addendum: the Properties sound panel (07 §5)

Added after the note was committed; not gated. The Element page's sound branch (`ElementPage.tsx`, which showed
"arrives with M8") becomes 07 §5's panel for the current sound element:

- **Name**: read-only (`properties.element.name`, as every page); renaming stays the generic element rename.
- **Import…**: `sound.import {elementId}`; registered, not implemented until design note 1, so the button is disabled
  with the kernel's "arrives with" reason. The file dialog comes with the command.
- **Edit Sound**: `sound.editor.open {elementId}` (C8.1a); the editor's window is part 3.
- **Lip-sync**: `lipsync.panel.open {soundElementId}`; registered, not implemented (C8.2b), so it is disabled with
  that reason.
- With no current element the page shows "No current element", as now; 07's "no sound selected" placeholder applies
  only while the panel is shown, which it is only for a sound element.

Each button's enabled state is the kernel's availability (O-10). Vitest: the three buttons, their commands and
parameters, disabled while their command refuses. D-39: Edit Sound joins the C81B reason; Import and Lip-sync take the
"later checkpoint" reason.

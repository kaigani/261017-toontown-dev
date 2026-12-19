# M8 design note 4: lip-sync tracks, mapping and apply (C8.2a, without the detector)

Not gated (the brief gates the detector, note 3). This note covers the lip-sync commands that need no detection:
`lipsync.track.get`, `.track.set`, `.track.clear`, `lipsync.mouth.set`, `lipsync.mapping.get`, `.mapping.set`,
`.mapping.mouth.set`, `lipsync.apply`, and the events `lipsync.track.changed` and `lipsync.track.stale`, with
`sound.element.changed` (C8.1a's event, emitted here for the first time). `lipsync.detect`, `lipsync.display.set`
(it detects first), `lipsync.settings.*` (their default phoneme map is the detector's table), `lipsync.shapes.list` and
`lipsync.template.*` (the bundled artwork, note 3 §10) come with the detector. The panel commands are C8.2b's.

Spec: 07 §10.2-§10.10, §15.1, §15.4 (`LipTrack`, `ApplyResult`); 10 §4.14; spec A lines 740-759.

## 1. Tracks

- Storage is 10 §4.14's `mouthTrack` of a placement: `mouths` (one letter per placement frame), `manual` (merged,
  sorted, placement-relative 1-based ranges), `labels`, `source`, `producedFor`. Scene frames in, scene frames out.
- `lipsync.track.get`: `placementId` (one), else `elementId` (every placement of the sound element that has a track,
  by start frame; none answers `lipsync.noTrack`). `startFrame`/`endFrame` clip in scene frames. `format: "list"`
  answers 07's `LipTrack` with `frames`; `"string"` answers it with `mouths` (the letters from the clipped start) in
  place of `frames`. `includeSegments`: 10 stores no segments, so `segments` is `[]` for every track that was not just
  detected (**SI-292**; the detector's job result carries them).
- `lipsync.track.set`: writes `mouths` from `startFrame` (default the placement's start) on; letters past the
  placement's stop are refused with `arg.invalid`, the pointer and the allowed range (07 lists no range code for the
  `lipsync` namespace). A placement without a track gets one: every other
  frame `X`, `source: "explicit"`, `producedFor` the placement's timing now. An existing track keeps its `source` and
  `producedFor` (a stale track stays stale). `markManual` (default true) adds the written frames to `manual`.
  Answers `{framesWritten, track}`.
- `lipsync.track.clear`: removes the track of one placement, or of every placement of an element (default: the
  current element when it is a sound element, else `arg.invalid`; the keymap's reference passes no element). Clearing
  where there is no track changes nothing. Undo label *Clear Lip-sync*.
- A locked sound element refuses the track edits (`element.locked`, as the sound edits of C8.1a); the mapping commands
  and `lipsync.apply` write the mapping and the mouth element, so they stay available.
- `lipsync.mouth.set` (*Set Mouth*): sets the frames `startFrame..endFrame` of a sound element that lie in placements
  with a track, and marks them manual; frames without a track are skipped (07 §7.3: disabled there); none written
  answers `lipsync.noTrack`.
- After any track edit, each stored mapping of that sound element with `autoReapply` re-applies the edited placements
  (policy `replace`, unmapped `empty`) in the same step (07 §10.9 last bullet). Track edits made in the sound element
  editor's working copy re-apply nothing until the editor commits; the re-apply at commit is C8.1b's (deferred).

## 2. Mapping (07 §10.8)

- Entries live in the sound element's `lipSyncMappings`, one per drawing element. Resolution, per shape: when the pair
  has a stored entry every shape is `stored` (a stored `null` is a shape deliberately left empty, which the panel's
  Apply needs, 07 §10.7); else a drawing named the letter (case-insensitive) → `name`; else a drawing whose
  `mouthShape` is the shape → `property`; else the n-th drawing in drawing order → `order`; else `none`.
  `resolve: "stored"` answers the stored entry only (`none` for every shape without one).
- `lipsync.mapping.set`: values are a drawing id or path, else a drawing name of the element's bank (exact, then
  case-insensitive), or `null`. A partial mapping merges onto the resolved one. A name that matches no drawing is
  refused (`drawing.notFound` with the pointer): 07 §10.8 keeps such a name as a cell label that shows missing, and
  10 §4.14 stores drawing ids only (**SI-291**). `autoReapply` given or kept. Answers `{mapping, complete}` in
  `mapping.get`'s shape.
- `lipsync.mapping.mouth.set`: one shape to a drawing (`drawing`: id, path, name or `null`), or `step`
  `next`/`previous` through the drawing order, wrapping, from the shape's resolved drawing (from before the first when
  none). Stores the whole resolved mapping.
- The drawing element must be a drawing element (`lipsync.notDrawingElement`); a scene without one answers
  `lipsync.noDrawingElement` where the window would offer the form.

## 3. Apply (07 §10.9)

- Placements: `placementId`, else every placement of `soundElementId` with a track; one of the two is required
  (`arg.invalid`). None with a track: `lipsync.noTrack`. Until the detector exists, `detectIfMissing` cannot detect, so
  a missing track answers `lipsync.noTrack` whatever it says, with `details.detectIfMissing` (an interim recorded in the
  handoff, closed by `lipsync.detect`).
- The mapping is `mapping` merged onto the resolved one, else the resolved one. The span is the frames the placements
  cover, clipped by `startFrame`/`endFrame`; gaps between placements are not touched.
- Per frame: the mapped drawing of `mouth[f]`; an unmapped shape writes nothing (`empty`, a blank cell), the X drawing
  (`rest`; blank when X is unmapped too) or leaves the cell (`keep`). `replace` overwrites; `emptyOnly` writes only
  blank cells and lists the others in `framesSkipped`; `failIfOccupied` writes nothing when a frame it would write is
  occupied and answers `lipsync.conflict` with the frames (a dry run is not refused: it lists them in `conflicts`
  and writes nothing).
- The drawing element is extended when shorter (`elementExtended`); the scene length is derived, so it follows.
- `storeMapping` (default true) stores the mapping used, keeping the entry's `autoReapply`. One step, *Apply Lip-sync*.
  `dryRun: true` answers the same `ApplyResult` with `dryRun: true` and stages nothing.
- `exposures` lists the runs written, `drawing` being the drawing's name (07 §15.4's example), `null` for empty cells.
- The precheck runs the handler's plan (`prepare_apply`), so availability refuses exactly `lipsync.noTrack` and
  `lipsync.conflict` where the call would.

## 4. Events, derived from each commit's changes

As `fx.changed` (C7.2): for every element entry a commit touched that is a sound element before and after (creation
and deletion have the element events),
`sound.element.changed {elementId, placementIds}` (the placements added, removed or changed) when its placements or
streamed flag differ; per placement whose track differs, `lipsync.track.changed {placementId, elementId, source}`
(`source` null when cleared); per placement whose track was fresh and is stale after (its timing, or the project frame
rate, changed), `lipsync.track.stale {placementId}`. Undo, redo and generic patches emit them too.

## 5. Bounds and codes

A track is at most `MAX_FRAMES` letters (the placement's length); `manual` is merged so it stays at most half the
track's length in ranges. New codes from 07's list: `lipsync.noTrack`, `lipsync.noDrawingElement`,
`lipsync.notDrawingElement`, `lipsync.conflict`; and `drawing.notFound` (existing).

## 6. Tests

`c82_lipsync_kernel.rs`: track get (both formats, clipping), set (new and existing, manual merge), clear, mouth.set
skipping frames without a track, the four mapping rules on fixtures built for each, mapping set/mouth.set with names,
ids, null and steps, apply with each policy and unmapped option, dry run, extension, one undo step, auto re-apply, and
the three events after edits, undo and a frame-rate change. An argument sweep `c82_argument_sweep.rs`.

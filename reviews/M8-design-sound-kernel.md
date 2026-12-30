# M8 design note 2: the sound kernel (C8.1a): placements, envelopes, the editor's copy, the agent's reads

Status: written before code (brief, "a short design note before code"); not one of the three notes that wait for
approval. The engine underneath (decode, peaks, mixer, output, clock) is design note 1, `M8-design-audio-engine.md`,
which does wait: nothing here decodes or plays until it is approved, and the parts below that need decoded audio
(import, waveform, silence, play) are coded after it. Line numbers are of `spec/07_sound_lipsync.md`.

## 1. Timing arithmetic (07 §1.2, §1.3)

- `fps` is the project frame rate (`f64`). `L = outPoint − inPoint`, `played = L × loops`.
- `naturalEnd = start + frames(played) − 1`, `frames(d) = max(1, ceil(d × fps − 1e-9))`. The small tolerance keeps
  2.5 s at 24 fps at 60 frames; it is the same operation on both systems.
- Scene frame `f` begins at scene time `(f − 1) / fps`; inside a placement starting at `s`, frame `f` plays source time
  `in + ((f − s)/fps mod L)` (line 91).
- **Changing in, out or loops** (line 76): if `stopFrame` was at the old natural end it follows the new one; otherwise
  it is clamped to the new natural end; then clamped to the frame before the next placement (`clamped: true` in the
  answer of `sound.placement.trim`).
- **A fragment** is the one helper that every split, range delete, paste and insert-cells split uses: the placements that
  play exactly the audio of placement `P` over scene frames `[a, b]` at the same scene frames. A window that starts
  inside loop `k` of `n` with offset `o` gives at most two placements: the rest of loop `k` (`in + o … out`, loops 1)
  and, if more audio follows, the full loops `k+1 … ` (`in … out`, loops `n − k − 1`), each cut on the frame axis by
  `stopFrame` where `b` ends inside it. The envelope (in source time) is copied whole to each part; the mouth track is
  sliced by placement-relative frame and its `producedFor` kept, so each part is stale (line 493).
- Mouth tracks follow every timing change by placement-relative frame (line 493): frames trimmed away lose their mouth,
  added frames get `X`, `manual` ranges are clipped. `stale` is derived from `producedFor` against the placement and the
  frame rate (10 §4.14), never stored. A move keeps the length and moves `producedFor.stopFrame` with it (as `cell.*`
  already does, SI-088), so a move does not make a track stale.

## 2. Overlap (07 §4.2 rule 3, D3)

| Mode | Rule |
|---|---|
| `insertShift` | if the target frame is strictly inside a placement, that placement is split at the target (fragments, §1); then every placement starting at or after the target moves later by the new placement's length |
| `reject` | `sound.overlap` with `details.conflicts: [placementId]`; nothing changes |
| `nextFree` | the first frame `≥ target` where the whole span fits between placements (the editor's Import, line 484) |
| `clamp` (move only) | the placement goes as near the target as it can without overlap, stopping at the neighbour (line 390); a start below 1 is 1 |

The scene's length is extended to the last frame of a placement when needed (rule 4) by the same helper the cell
commands use. Defaults are spec A's: `sound.import` `insertShift`, `sound.placement.add` `reject`, `.move` `reject`.

## 3. The commands, one by one (all through the executor; each action one undo step with 07 §14's label)

| Command | Rules beyond §1-§2 | Label |
|---|---|---|
| `sound.import` | target element: `elementId`, else the selected sound element, else a new one named after the file (`newElementName` wins); a new element goes above the selection and is selected (line 154); frame: `frame`, else the current frame; the asset by design note 1 §3 (reused when the SHA-256 matches); `allowLarge` for D1; the receiving element is selected after (rule 5); the waveform job starts after (rule 7); the path joins the recent list | Import Sound |
| `sound.asset.import` | the asset only | Import Sound |
| `sound.asset.relink` | a new file for the asset: probe, hash, decode; placements keep their frames; `durationChanged` when the duration differs; a placement whose `outPoint` passes the new duration is clamped to it (and its stop frame by §1) | Relink Sound |
| `sound.placement.add` | `assetId` or (M9) `libraryItemId`, which is refused until M9 (`command.notApplicable` with `details.owner: "M9 C9.1"`). **Built with `sound.asset.import`** (after note 1): a new placement's natural end needs the sound's duration, read from its file; until then the declaration stays `notImplemented`, as every example must run (C8.1a build note) | Add Sound |
| `sound.placement.remove` | — | Remove Sound |
| `sound.placement.move` | length kept; `onOverlap` | Move Sound |
| `sound.placement.trim` | `0 ≤ in < out ≤ duration` else `sound.outOfRange`; `stopFrame: "natural"` or `start ≤ stop ≤ min(naturalEnd, next − 1)` | Trim Sound |
| `sound.placement.set` | any of loops (≥ 1, ≤ 10,000), volume (−50…50), in, out, start, stop; checked together then applied together | Set Sound |
| `sound.placement.split` | `start < frame ≤ stop`; answers the first fragment of each side, and **`alsoCreated: [id]`** when the right side is two placements (a loop boundary, §1; SI-287) | Split Sound |
| `sound.range.delete` | frames `[startFrame, endFrame]` of the element emptied by fragments (line 282); `closeGap` moves later placements earlier by the range's length | Delete Sound Frames |
| `sound.range.select` | sets the Timeline and Exposure Sheet cell selection (one selection, D-73) to the element over the placement's whole span, start → `frame`, or `frame` → stop | (ui) |
| `sound.envelope.set` | points sorted by time, times in `[0, duration]`, levels in `[0, 1]`; `level` sets both channels, `left`/`right` override it; at most 1,000 points | Edit Envelope |
| `sound.envelope.point.add` | omitted level = the envelope's value at that time (unity with no points) | Add Envelope Point |
| `sound.envelope.point.move` | time clamped between the neighbours' times (line 452); levels clamped to `[0, 1]` | Move Envelope Point |
| `sound.envelope.point.remove` | — | Remove Envelope Point |
| `sound.envelope.clear` | — | Remove Envelope |
| `sound.fade.apply` | `in`: points `(in, 0)` and `(in + d, 1)`; `out`: `(out − d, 1)` and `(out, 0)`; `inOut` both; durations `> 0`, clamped to `L` (`inOut`: each to `L/2`); existing points inside each affected interval replaced (line 461) | Apply Fade |
| `sound.element.streamed.set` | the element flag | Set Streamed |
| `sound.editor.open/close/state.*` | §4 | Edit Sound (on commit) |
| `sound.playback.set`, `.scrubbing.set`, `.waveforms.set` | per-user settings (design note 1 §9); `scrubbing.set` answers `effective = scrubbing && playback`; `timeline.soundWaveforms.set` writes the same key (E-4) and its session field goes | (no undo) |
| `sound.settings.get` | the three switches, `deviceAvailable`, `outputDevice` (the device's name or `null`) | — |
| `sound.recent.list` | per-user list of the last 50 import paths, newest first, without repeats; `assetId` when the open project holds an asset imported from that path | — |

Every command refuses a target that is not a sound element (`sound.notSoundElement`), an unknown placement
(`sound.placementNotFound`), and a locked element (the one person rule for locked targets, D-80: an agent's call is
refused the same way). Hidden elements can be edited. Arguments the schema allows but the document refuses answer
`sound.outOfRange` with the allowed range in `details`.

**Cell commands on sound columns** (04 §13.20, SI-219 closed by this part): an insertion strictly inside a placement now
splits it by fragments and moves the second part with the later placements (07 line 275); `cell.range.add
{allElements: true}` does the same (SI-088's remaining exception closed). Delete blank stays as built.

## 4. The editor's working copy (07 §9.1, §15.1)

- `sound.editor.open {elementId, placementId?}` (ui): copies the element's placements and streamed flag into the
  session (`editorId`, the element's revision at open). One editor at a time. Spec A has no code for a second open, so a second open on another element **switches** the
  editor: a clean copy is dropped; a dirty one answers `needs_confirmation {reason: "sound.editorDirty"}` (SI-288).
- While open, every `sound.*` edit command on that element acts on the copy and answers as usual, with the extra member
  `editor: true` (SI-288). Queries on that element read the copy (one state
  for an agent and the window while the editor is open; the Timeline shows the committed document, which is what is
  committed).
- `sound.editor.close {commit: true}` writes the copy as one step **Edit Sound** (nothing when not dirty:
  `{committed: false}`); `{commit: false}` discards. A commit after the element was deleted answers
  `sound.notSoundElement` and closes the editor. A commit after another path changed the element replaces its
  placements with the copy (last writer, one step); the window's editor is a dialog, so a person cannot do both.
- `sound.editor.state.get`: `{open, elementId, selectedPlacementId, currentFrame, zoom, scrubbing, loop, dirty}`;
  `.set` changes the view fields; `sound.editorNotOpen` when closed.

## 5. What an agent reads instead of listening (07 §15.1, §15.3)

- **`sound.waveform.get`.** One record per frame (or per bucket with `bucketsPerFrame > 1`, each record then carrying
  `bucket`, 0-based). The values are computed from the PCM, not the peaks cache, so they do not depend on whether the
  cache exists:
  - `placementId`: what the placement plays (trim, loops, envelope, volume), at the source rate; frame `f` covers
    output samples `floor((f − s)/fps × rate) … floor((f − s + 1)/fps × rate) − 1`.
  - `elementId`: its placements; frames between them are silent records.
  - `sceneId`: the scene's mix **before the limiter** (so a clip shows as `peakDb > 0`; SI-286), at 48 kHz.
  - `assetId`: the source per `bucketSeconds` from time 0; the record's `frame` is the 1-based bucket number and it
    carries `time` (SI-286).
  - `peakDb = 20·log10(max|x|)`, `rmsDb = 20·log10(rms)`, both floored at −120 (JSON has no −∞); `silent` when
    `rmsDb < −40` (the default of `sound.silence.list`); `channels: "separate"` gives `left` and `right` objects of the
    same members.
  - At most 100,000 records a call (`sound.outOfRange` past it, with the largest range that fits). The work runs off the
    document thread through M7's offload path (G-31), within the call's budget. `wait: false` while the asset's PCM is
    being built answers `{status: "pending"}`.
- **`sound.silence.list`.** 10 ms windows of the same signal; silence where `rmsDb < thresholdDb` for at least
  `minSilenceMs`; speech is the rest of the target's extent. Ranges carry frames and seconds: scene time for placements
  and elements, source time for assets (whose frames count from 1 at time 0 at the project rate). SI-286.
- **`sound.placement.get/.list`**: 07 §15.4's `Placement` (with `naturalEndFrame`, `durationSec` = played duration,
  `hasLipSync`, `lipSyncStale`, `missing`).
- **`sound.asset.list/.get`**: 07's members; `bitDepth` is `null` for compressed sources.

## 6. Events

`sound.element.changed {elementId, placementIds}` is derived from each commit's change set (undo and redo included, as
M7's colour events, G-17), never sent by a handler; `sound.asset.missing {assetId, path}` once per asset at open (and the
one summary warning of MED-03); `sound.waveform.ready {assetId}` when an asset's PCM and peaks are ready.

## 7. The window's equivalents (for C8.1b's notes)

Every gesture of 07 §6.2, §7.2-§7.4 and §9 sends one of the commands above; the window's notes
(`M8-design-sound-window.md`, `M8-design-sound-editor.md`) are written before C8.1b's code.

## 8. Tests

- Pure arithmetic (`tt-audio::timing`): natural end at 12, 23.976, 24, 25, 29.97, 30 and 60 fps; fragments of looped
  placements reproduce the same source position at every frame (property test over random placements and windows).
- One contract per mutation (dry run, stale revision, rollback, one revision, undo and redo, save and reopen) as M7's
  `c71a_contract`; every refusal code; the argument sweep; bounds at the bound and one past it.
- E-4 pairs: `timeline.soundWaveforms.set` / `sound.waveforms.set` / `sound.settings.get`; `sound.placement.trim` /
  `.set` on the same change give the same document; `sound.range.delete` / `cell.range.remove` style edits where they meet.
- SI-219's reviewer and builder tests that pin the refusal are found by the search rule and named in the handoff
  before the refusal changes.

## 11. As built (readings, for review; numbered as note 1's)

- **A commit after the element was deleted** (§4): `sound.editor.close {commit: true}` answers `sound.notSoundElement`
  and the editor **stays open**, not closed as §4 first said: a refused call changes nothing (E-29 rolls the session
  back with the document), so the refusal cannot also close it. `sound.editor.close {commit: false}` closes it; the
  window's editor offers Cancel for it (C8.1b). Round 1's static review observed the difference (case 9); this is
  the reading kept.
- **What an agent reads** (§5) runs off the document thread on a copy of the session, within the call's budget
  (`sound.waveform.get`, `sound.silence.list`; C81A-R1S-07).
- **`sound.placement.set` with `startFrame`** finds the placement by its id after the move re-sorts the element's
  list (C81A-R1S-06), so a move past another placement is accepted as `sound.placement.move` accepts it.

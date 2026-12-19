# M8 design note 8: media elements in the kernel, without the sidecar (C8.3a part 1; not gated)

Sources: 07 §11 (media elements), §15 (the `media.*` commands, `MediaSequence`, the errors), 10 §4.15 (sequences),
§4.16 (assets), §6.7 (linked storage), 04 §13.20 with ruling E-67 (the exposure commands on media cells, built in M5
C5.2a). The sidecar (movie probe and import, its build, fetch and verify) is design note C8.3, gated, and not touched
here; nor is the audio engine (design note 1, gated).

## 1. What this part builds and what waits

| Command | Here | Waits for |
|---|---|---|
| `media.sequence.add` | a file source: a still image the image decoder reads (`tt_io::image`: PNG, JPEG, BMP, GIF, TIFF, TGA as it sniffs them) | a sound file: the audio engine (note 1), refused `media.unsupported {reason: "needsAudioEngine"}`; a movie: the sidecar, `media.unsupported {reason: "needsSidecar"}`; SWF and vector files: `media.unsupported {reason: "format"}` (SI-294); `libraryItemId`: the Library (M9), `media.unsupported {reason: "library"}` (SI-294) |
| `media.sequence.get`, `.list` | all | — |
| `media.sequence.move`, `.set`, `.remove`, `.naturalTiming.apply` | all | — |
| `media.object.list`, `media.object.relink` | all (`relink {path}`; `libraryItemId` as above) | — |
| `media.source.missing` | emitted at open and at a relink that leaves a source missing | — |
| `media.sound.play`, `.stop` | — | note 1 (stay `NotImplemented`) |
| `media.movie.probe`, `.import`, `import.movie.run` | — | the sidecar (stay `NotImplemented`) |

## 2. Media objects are linked assets

07's *media object* is 10 §4.16's asset with `storage: "linked"` (10 says so: "07's sound asset and media object").
`mediaObjectId` is the asset's id. A file link stores the path relative to the project's folder and the absolute path
at link time (10 MED-02); a project not yet saved stores the absolute path only and makes it relative at the first
save (SI-294 records this reading). Linking a file already linked by an asset of the project (same absolute path, or
same size and SHA-256) reuses that asset (07 §11.1: "without duplicating data"). `media.object.list` is the linked
assets that a media sequence uses, with `usage` (the sequences that use each), `missing` and `frameCount` (1 for a
still). `media.object.relink {path}` is `doc.asset.relink {assetId, path}` restricted to linked media assets
(`media.notMediaElement` is not its error: an id that is not a linked media asset answers `ref.notFound` with the
pointer `/mediaObjectId`).

## 3. Sequences

- A sequence is `{id, assetId, startFrame, stopFrame, linkOffset}` (10 §4.15). Its source length is the source's
  natural length: 1 for a still image (07 §11.3). The source frame shown at frame `f` is
  `linkOffset + (f - startFrame)`; for a still image every frame shows its one frame (a still is held, as an image
  element's cell is), so `linkOffset` is 1 and `naturalTiming.apply` gives a one-frame sequence.
- `add`: the element (`elementId`), or a new media element in the scene (`sceneId`, `newElementName`, as
  `sound.import` makes one); `frame`, `linkOffset` (≥ 1, ≤ the source length), `length` (default: the source's natural
  length from `linkOffset`). `onOverlap: "insertShift"` (default) moves the sequences at or after `frame` later by the
  new length, splitting one that `frame` falls strictly inside (its second part's `linkOffset` advanced), as 07 §11.3
  says; `"reject"` answers `media.overlap`. Then the merge rule (07 §11.3): neighbours on the same asset whose frames
  and link offsets are both contiguous become one sequence.
- `move {sequenceId, startFrame, onOverlap}`: `"reject"` (default) answers `media.overlap` when the moved frames meet
  another sequence; `"insertShift"` pushes the later ones as `add` does. Then the merge rule.
- `set {stopFrame?, linkOffset?}`: the stop frame at least the start frame and not onto the next sequence
  (`media.overlap`); the link offset within the source (a link offset past the
  source's length is refused with `media.outOfRange` and its pointer: 07 lists no code for it, as it lists
  `sound.outOfRange` for the sound commands; SI-294 asks for one, interim as named).
- `remove {sequenceId, closeGap}`: `closeGap` moves the later sequences earlier by its length.
- `naturalTiming.apply`: one exposure per source frame from the link offset for the rest of the source (07 §11.4 Reset
  Media Timing); for a still, one frame. Refused with `media.overlap` when the natural length would reach the next
  sequence (07 says nothing of a collision; SI-294 records the refusal as the interim).
- Every action is one undo step (07 §14: "add/move/remove/re-time media sequence; reset media timing; relink asset or
  media object"), labelled Add Media Sequence, Move Media Sequence, Remove Media Sequence, Re-time Media Sequence,
  Reset Media Timing and Relink Media; a `media.notMediaElement` refusal names an element that is not a media element; a sequence id that
  does not exist answers `ref.notFound` with the pointer `/sequenceId`.

## 4. Missing sources

At open and at each relink the kernel checks each linked file (exists and readable); a missing one marks its
sequences `missing: true`, emits `media.source.missing {mediaObjectId, location}` once per asset, and joins the open's
one summary warning (`project.mediaMissing`, 10 §8) as linked sound already does. The views draw a missing sequence as
the missing-content placeholder image elements already use; it plays silence (nothing here plays).

## 5. In the views

A media element's frame shows its sequence's source frame as an image element shows its cell: the decoded still,
fitted as an image element's picture is, under the element's own transform. The decode is cached by asset and
modification time, bounded as textures are (`tt_io::image::Limits`). Hit testing and selection in the Camera view
treat it as an image element's picture (it cannot be drawn on: the drawing tools refuse a media element as they refuse
an image element, `draw.notDrawingElement`).

## 6. Rows and tests

- Rust (`c83a_media_kernel`): each command's results and refusals; insert-and-shift with a split; the merge rule;
  natural timing; relink and missing (a file removed between saves); the reuse of an asset; undo of each; the
  `media.unsupported` reasons; the cells of a media column after each (the E-67 cells helper).
- The availability inventory rows, the argument sweep, the example results, `help.rs` lines for the codes, the c41
  and c43 regenerations (the command-change steps).
- The window (C8.3b) binds them; until then their GUI places keep their owner.

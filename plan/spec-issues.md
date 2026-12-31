# Spec issues

Ambiguities, contradictions or gaps found in `spec/` during implementation. One entry per issue:
section, quote, problem, decision taken (ADR link) or question for the spec owner.

Review C1.1 round 1 found SI-009, SI-010 and SI-012 to be misreadings and they were removed (their numbers are not
reused); the decisions they described are now justified from the spec directly in ADR-0010 §1 and §14.

## SI-001 — 09 §4.4 "≈ CRF 18 equivalent" under platform H.264 encoders (found in C0.4; open)

- **Section:** 09 §4.4 Video settings.
- **Quote:** "Quality | high (≈ CRF 18 equivalent) | low / medium / high / lossless where supported, or numeric
  0–100".
- **Problem:** user decision 3 (plan §6) ships only platform H.264 encoders (`h264_mf`, `h264_videotoolbox`) in an LGPL
  FFmpeg sidecar. CRF is a rate-control mode of x264, which is GPL and excluded. Neither platform encoder implements
  CRF, so "≈ CRF 18 equivalent" can only be met as a quality target, not as x264 CRF semantics.
- **Decision taken (ADR-0008):** M10 C10.1 maps low / medium / high / 0–100 to each encoder's quality-based mode
  (Media Foundation quality, VideoToolbox constant quality or bit rate) and measures the mapping in experiment
  E-FF1.
- **Question for the spec owner (open):** confirm that "≈ CRF 18 equivalent" means a visually comparable quality
  target.
- **Settled by ruling C04-R1-03 (not part of the open question):** "lossless where supported" is met by PNG image
  sequences and by FFV1 (FFmpeg's native LGPL encoder) in MKV, and in MOV once verified. ProRes variants, 4444
  included, are labelled "visually lossless". Lossless output is verified in M10 by decoded-pixel comparison against
  the rendered frames (ADR-0008 §1).

## SI-002 — reserved

Reserved by the M0 closure for "measured deterministic-format incompatibility" (ADR-0008, M10 C10.1).

## SI-003 — element `role` values disagree (found in C1.1; decided)

- **Sections:** 10 §4.5 (`role`: `normal`, `background`); 04 §6.1 and 05 §8.1 (Normal, Foreground, Background,
  Envelope); `anim.node.options.set` in A_command_registry (`role?: enum "normal"|"background"`).
- **Decision taken (ADR-0010):** the persisted enum is the superset `normal`, `foreground`, `background`,
  `envelope`, so 04/05's roles can be stored. Commands that accept only two values keep their narrower parameter
  until the owner rules; how a two-value command parameter maps onto the four persisted roles must then be stated
  explicitly (review C1.1 r1).
- **Question:** confirm the four roles belong in 10 §4.5 and `anim.node.options.set`.

## SI-004 — properties named `type` collide with the envelope `type`; pen fields (found in C1.1; decided)

- **Sections:** 10 §4.4 / 08 §13.1 transition `type`; 06 §8.4 block `type` (particle type); 02 §6.1 pen "Type"
  (brush/eraser) and "Tip angle", absent from 10 §4.2; 10 §4.2 names the tip `tip`, 02 §6.1's command `tipShape`;
  smoothness is `int` in 10 §4.2 and `number` in 02 §6.1.
- **Decision taken (ADR-0010, following D6 for `elementType`):** persisted names `transitionType`, `particleType`,
  pen `kind` (`brush`/`eraser`) and pen `tipAngle` (0–360, default 0); `tip` as in 10; smoothness `int` 0–10 as in 10
  (10 owns the persisted format). Command parameters may keep the short names; constructor and command tests (C1.2
  on) must keep the persisted and the parameter names distinct (review C1.1 r1).

## SI-005 — persisted properties defined outside section 10 (found in C1.1; decided)

- **Sections:** 03 §1.3 palette `hidden` (internal palettes); 03 §1.2 project-level automatic colour update flag.
- **Decision taken:** palettes persist `hidden` (bool, default false) and the project `autoColourUpdate` (bool,
  default false); otherwise they would be lost on save.

## SI-006 — motion points are objects with IDs but missing from 10 §2.1 (found in C1.1; decided)

- **Sections:** 10 §4.12 (`motionPoint: { id, frame, … }`), 11 §5.1 (motion points among objects with stable ids),
  10 §2.1 (no `motionPoint` row).
- **Decision taken (ADR-0010):** `motionPoint` is an addressable type below the `position` channel (container-local
  IDs like keys); `motionPoint:#n` / `motionPoint:@id`; `key:"n"` on the position channel selects the keyframe
  motion point at frame n.

## SI-007 — particle effect names (found in C1.1; decided)

- **Sections:** 06 §3.8.1 / §8.4 call the particle effects `natureParticles` / `actionParticles`; 10 §4.5 uses
  `particleNature` / `particleImpact`.
- **Decision taken:** 10's element type names are persisted. Particle effects have no effect-level parameters
  (`params: {}`).
- **Not a conflict (review C1.1 r1):** 06 §3.4's drop-shadow transform `{xAxis, yAxis, origin}` and 06 §7's "2×3
  matrix" describe the same affine transform; `params.transform` uses the §3.4 shape.

## SI-008 — `importOptions` of image elements is undefined (found in C1.1; open)

- **Section:** 10 §4.6 ("plus `importOptions` (section 09)"); section 09 defines no such object.
- **Decision taken:** an opaque JSON object until section 09 (M10) defines it: never interpreted, no string inside it
  normalised, only its keys written in canonical order (ADR-0011 §3; review C1.1 r1 finding 03).

## SI-011 — meaning of `depth` in `doc.object.get` (found in C1.1; decided)

- **Section:** 10 §10.2 (`depth: int = 1 (-1 = all, 0–20)`), 11 §7.4; only the depth-1 example of 10 §10.4 defines it.
- **Problem (refined by review C1.1 r1):** the depth-1 example and the stub rules support a counting convention, but
  depth 0 is not clearly defined.
- **Decision taken (ADR-0010):** depth counts object levels returned in full: 1 = the object with child objects as
  stubs (matches the example), n = n levels, 0 = the object itself as a stub, -1 = all. Value objects are complete
  at every depth. Every result, the depth-0 stub included, validates against the type's schema (finding 11).

## SI-013 — brush strokes with `closed: false` in section 02's example (found in C1.1 r1; decided)

- **Sections:** 10 §4.9 stroke table: "`closed` | bool | false | Brush outlines are closed."; 02's internal stroke
  example (02 §13.4 "JSON shapes") shows `{"id": "b_7", "kind": "brush", "closed": false, …}`.
- **Problem:** 10 states the invariant for brush strokes; 02's example contradicts it (there the brush points are
  the spine, and `bezier` may be `null` once the outline was edited).
- **Decision taken (ADR-0010 §15):** 10 owns the persisted format, so a persisted brush stroke has `closed: true`;
  `closed: false` with `kind: "brush"` is rejected. 02's spine is the stroke's `spine`.
- **Question:** confirm 02's example predates the 10 §4.9 stroke format.

## SI-014 — order of map keys in canonical JSON (found in C1.1 r1; decided)

- **Sections:** 10 JSON-02 (keys in schema order; unknown keys last in lexicographic order), JSON-05, AG-06; maps
  such as 10 §4.3 `paletteStyles`, 10 §4.13 swatch `values` and the content of `meta`/`ext`.
- **Problem:** JSON-02 orders an object's properties by its schema; a map's keys have no schema order, yet JSON-05/
  AG-06 require equal documents to give identical bytes.
- **Decision taken (ADR-0011 §3):** map keys and the keys of objects inside opaque values are written in
  lexicographic (code point) order, the order JSON-02 already uses for unknown keys.

## SI-015 — `include: ["stats"]` of `doc.object.get` is undefined (found in C1.2; decided)

- **Section:** 10 §10.2 `doc.object.get` (`include?: [enum "derived"|"stats"]`); no section defines "stats".
- **Problem:** the result is object-model JSON that validates against the type schema (10 §2.8), so statistics cannot
  be added inside the object.
- **Decision taken (ADR-0013 §9):** with `stats`, the result carries `stats: [{id, jsonBytes, objectsByType}]`, one
  per returned object, beside `object`/`objects`.
- **Question:** confirm or define the intended statistics.

## SI-016 — event entries put their payload in different columns (found in C1.2; decided)

- **Section:** A_command_registry: `app.state.changed`, `project.*` and `lipsync.*` events list the payload under
  *Parameters* with *Result* "—"; `doc.changed`, `job.*`, `agent.*` events list it under *Result* with *Parameters*
  "—".
- **Decision taken (ADR-0013 §1):** every event is registered with no parameters and its payload as the result
  schema; `describe_command` shows the spec's columns verbatim.
- **Question:** normalise the columns in spec A.

## SI-017 — base and form of batch step references (found in C1.2; decided)

- **Section:** 11 §7.3 ("Steps may reference earlier results: `"$2.result.strokeId"` or a named step
  `"$walk.result.elementId"`"), 11 §5.1 (`$<n>.<field>`).
- **Problem:** whether `n` counts from 0 or 1, what a path segment may be, and whether a reference may be part of a
  longer string are not stated.
- **Decision taken (ADR-0013 §6):** `n` is 1-based (the batch error reports `stepIndex` 1-based too); the path is
  dotted and walks the step's envelope (`result`, `targets`, `changes.0.id`, …; numeric segments index arrays); only a
  string that is exactly a reference is replaced; a reference to a missing step or value is `arg.invalid`.
- **Question:** confirm 1-based numbering.

## SI-018 — `@current` as the start of a path (found in C1.2; decided)

- **Section:** 11 §5.1 ("`@current` (current scene / element / frame / drawing as appropriate)"), 10 §2.4 (special
  references MAY be the first segment).
- **Problem:** "as appropriate" depends on the parameter's type, which a path start does not have.
- **Decision taken (ADR-0013 §7):** a bare `@current` given to a typed parameter is the current object of that type;
  as a path start it is the current element, else the current scene. `@selection` is the single selected object, and
  list parameters expand it; `@activeView` is what the central view shows.
- **Question:** confirm.

## SI-019 — main-toolbar item names (found in C1.2; decided)

- **Section:** 01 §5.7 ("Every toolbar item is a command reference (command ID plus optional fixed parameters)"),
  01 §12.1 `window.toolbar.items.set` (`items: [string] (command references, group IDs, "separator", "space",
  "flexibleSpace")`).
- **Problem:** group IDs are not listed and the string form of a command reference with fixed parameters is not
  defined; several default items (grid type, overlay, first/last frame, play/stop, the drop-downs) are not single
  commands.
- **Decision taken (ADR-0013 §8):** items are registered command ids or the group ids `gridType`, `gridOverlay`,
  `onionSkinPrevious`, `onionSkinNext`, `firstFrame`, `previousFrame`, `playStop`, `nextFrame`, `lastFrame`,
  `cameraList`, `sceneList`, `workspaceList`, plus the three spacers. Fixed parameters are not expressible yet.
- **Question:** define group IDs and the fixed-parameter form.

## SI-020 — error codes the executor needs that 11 §10 does not list (found in C1.2; decided)

- **Section:** 11 §10 (generic codes), 11 §7.7 (checkpoints, jobs), 11 §14.6 (never-block watchdog).
- **Decision taken (ADR-0013):** `command.notImplemented` (registered command implemented by a later milestone;
  `details.milestone`), `command.timeout` (watchdog budget exceeded; the outcome is indeterminate: the call may still complete, nothing is rolled back or cancelled, and the caller reads `doc.state.get` before retrying; superseded in M2 C2.3 by ADR-0015 history C23-R2-01/C23-R3-01: the timed-out request is cancelled and not accepted unless it had already committed),
  `history.diverged` (a replayed undo step does not match the document; nothing applied), `checkpoint.exists`,
  `checkpoint.notFound`, `job.notFound`; round 1 (ruling R1-22): `request.conflict` (a `requestId` reused with a
  different command, parameters or options; `{requestId, originalCommand}`; never executed) and `request.unknownId`
  (an id whose remembered envelope was evicted from the bounded per-session cache; `{requestId, reason:
  "evicted"}`; never re-executed); warning `edit.optionNotApplied` (a cut/paste-special option that does not apply
  or needs a later milestone). 11 §7.2 says only that a repeated id returns the original result.
- **Question:** add them to 11 §10, and state in 11 §7.2 what a reused id with other parameters and an id beyond the
  remembered window return.

## SI-021 — `elements` clipboard items by reference (found in C1.2 r1; decided)

- **Section:** 01 §12.4 (`Clipboard`: "objects in the section-10 schema for this kind"), 01 §12.1
  (`edit.clipboard.set` validates against the schema of its kind).
- **Decision taken (ADR-0013 §19):** an `elements` item is either a full `element` object (what cut and copy put
  there) or a reference `{elementId}` to an element of the open project, which pastes a copy of that element. Agents
  can thus place elements on the clipboard without sending whole objects. Every other kind takes the section-10 (or
  §12.4) shapes only.
- **Question:** allow references for other kinds too, or forbid them for elements.

## SI-022 — references to deleted elements (found in C1.2 r1; decided)

- **Section:** 04 §8.3 (delete element: drawings and children), 10 §7.2 (dangling-reference repair on load).
- **Decision taken (ADR-0013 §19):** deleting elements (`edit.delete`, `edit.cut`) repairs references other elements
  of the scene hold to them as the load repair of 10 §7.2 does: a reference inside a list item (e.g. a lip-sync
  mapping) removes the item, an ID listed directly is removed, any other reference becomes `null`; the repair is part
  of the same undo step. Drawing banks stay in the document until save purges unused ones (04 §8.3, "purged when the
  project is saved"), so a cut element pastes back with its drawings.
- **Question:** confirm the repair rule for deletions, or name per-reference behaviour.

<!-- SI-023..: generated from crates/registry/src/declared.json placeholders (target of scripts/gen-command-declarations.py) -->

## SI-023 — `anim.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `anim.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-024 — `capture.*`: shapes the owning section leaves undefined (found in C1.2 r2; decided)

- **Section:** 09 and spec A (`capture.*` command rows).
- **Positions** (in `crates/registry/src/declared.json`, `placeholders`):
  - `capture.device.get` `/result/settingsSchema`: a member whose type is not stated (`settingsSchema`)
  - `capture.device.settings.set` `/params/values`: an object whose fields are not listed
  - `capture.device.settings.set` `/result/applied`: an object whose fields are not listed
  - `capture.preview.get` `/result/capturedAt`: a member whose type is not stated (`capturedAt`)
- **Decision taken (ADR-0013 §1, C12-R2-02):** each position is a strict placeholder: an object accepts only `{}`, a member accepts only a scalar (never an object or a list), so nothing undefined is accepted silently. The implementing checkpoint replaces it with the shape the section gives.
- **Question:** define these shapes in the owning section (field names and types).

## SI-025 — `colour.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `colour.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-026 — `draw.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `draw.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-027 — `drawAid.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `drawAid.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-028 — `element.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `element.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-029 — `export.*`: shapes the owning section leaves undefined (found in C1.2 r2; decided)

- **Section:** 09 and spec A (`export.*` command rows).
- **Positions** (in `crates/registry/src/declared.json`, `placeholders`):
  - `export.formats.list` `/result/formats/*/video`: a member whose type is not stated (`video`)
  - `export.formats.list` `/result/formats/*/audio`: a member whose type is not stated (`audio`)
  - `export.formats.list` `/result/formats/*/settingsSchema`: a member whose type is not stated (`settingsSchema`)
  - `export.movie.defaults.get` `/result`: a type the section does not define (ExportMovieParams)
  - `export.movie.defaults.set` `/params/values`: an object whose fields are not listed
  - `export.movie.defaults.set` `/result`: a type the section does not define (ExportMovieParams)
  - `export.movie.run` `/params/settings`: an object whose fields are not listed
  - `export.movie.validate` `/params/settings`: an object whose fields are not listed
  - `export.publish.run` `/params/export`: an object whose fields are not listed
  - `export.publish.validate` `/params/export`: an object whose fields are not listed
  - `export.publish.validate` `/params/metadata`: an object whose fields are not listed
  - `export.report.get` `/result/cameraSize`: a member whose type is not stated (`cameraSize`)
  - `export.settings.get` `/result/settings`: an object whose fields are not listed
  - `export.settings.set` `/params/settings`: an object whose fields are not listed
  - `export.settings.set` `/result/settings`: an object whose fields are not listed
- **Decision taken (ADR-0013 §1, C12-R2-02):** each position is a strict placeholder: an object accepts only `{}`, a member accepts only a scalar (never an object or a list), so nothing undefined is accepted silently. The implementing checkpoint replaces it with the shape the section gives.
- **Question:** define these shapes in the owning section (field names and types).

## SI-030 — `fx.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `fx.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-031 — `import.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `import.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-032 — `keymap.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `keymap.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-033 — `library.*`: shapes the owning section leaves undefined (found in C1.2 r2; decided)

- **Section:** 08 and spec A (`library.*` command rows).
- **Positions** (in `crates/registry/src/declared.json`, `placeholders`):
  - `library.item.get` `/result`: a type the section does not define (ItemDetails)
- **Decision taken (ADR-0013 §1, C12-R2-02):** each position is a strict placeholder: an object accepts only `{}`, a member accepts only a scalar (never an object or a list), so nothing undefined is accepted silently. The implementing checkpoint replaces it with the shape the section gives.
- **Question:** define these shapes in the owning section (field names and types).

## SI-034 — `lipsync.*`: shapes the owning section leaves undefined (found in C1.2 r2; decided)

- **Section:** 07 and spec A (`lipsync.*` command rows).
- **Positions** (in `crates/registry/src/declared.json`, `placeholders`):
  - `lipsync.detect` `/params/phonemeMap`: an object whose fields are not listed
  - `lipsync.settings.get` `/result/phonemeMap`: an object whose fields are not listed
  - `lipsync.settings.set` `/params/phonemeMap`: an object whose fields are not listed
  - `lipsync.settings.set` `/result/phonemeMap`: an object whose fields are not listed
  - `lipsync.shapes.list` `/result/shapes/*/referenceImage`: a member whose type is not stated (`referenceImage`)
- **Decision taken (ADR-0013 §1, C12-R2-02):** each position is a strict placeholder: an object accepts only `{}`, a member accepts only a scalar (never an object or a list), so nothing undefined is accepted silently. The implementing checkpoint replaces it with the shape the section gives.
- **Question:** define these shapes in the owning section (field names and types).

## SI-035 — `playback.*`: shapes the owning section leaves undefined (found in C1.2 r2; decided)

- **Section:** 09 and spec A (`playback.*` command rows).
- **Positions** (in `crates/registry/src/declared.json`, `placeholders`):
  - `playback.player.get` `/result`: a type the section does not define (PlayerState)
  - `playback.player.set` `/result`: a type the section does not define (PlayerState)
- **Decision taken (ADR-0013 §1, C12-R2-02):** each position is a strict placeholder: an object accepts only `{}`, a member accepts only a scalar (never an object or a list), so nothing undefined is accepted silently. The implementing checkpoint replaces it with the shape the section gives.
- **Question:** define these shapes in the owning section (field names and types).

## SI-036 — `prefs.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `prefs.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-037 — `print.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `print.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-038 — `sound.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `sound.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-039 — `storyline.*`: shapes the owning section leaves undefined (found in C1.2 r2; decided)

- **Section:** 08 and spec A (`storyline.*` command rows).
- **Positions** (in `crates/registry/src/declared.json`, `placeholders`):
  - `storyline.selection.set` `/result/selection`: a member whose type is not stated (`selection`)
  - `storyline.transition.types.list` `/result/types/*/parameters/*/default`: a member whose type is not stated (`default`)
- **Decision taken (ADR-0013 §1, C12-R2-02):** each position is a strict placeholder: an object accepts only `{}`, a member accepts only a scalar (never an object or a list), so nothing undefined is accepted silently. The implementing checkpoint replaces it with the shape the section gives.
- **Question:** define these shapes in the owning section (field names and types).

## SI-040 — `tool.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `tool.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-041 — `ui.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `ui.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-042 — `view.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `view.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

## SI-043 — `xsheet.*`: shapes the owning section leaves undefined (found in C1.2 r2; resolved)

- **Resolved:** no placeholder remains in `xsheet.*`. Its positions are typed from the owning section or the sibling commands (C1.2 r3, C12-R3-01), or by the hand-written declarations of the checkpoint that implemented the commands (for example `ui.*` in M4 C4.1).

<!-- end of generated placeholder issues -->

## SI-044 — "Repair on Open" cannot be undone into an invalid document (found in C1.3; decided)

- **Section:** 10 §7.2 REP-01: "Repairs form one transaction with origin `load`, undoable as "Repair on Open"; the
  project is then modified".
- **Problem:** undoing the repairs would put back the document as read, which holds the errors the repairs removed
  (dangling references, duplicate IDs, invalid trees). 11 P2 and the executor's integrity gate never install a
  document with model errors, and 10 §5 makes those states invalid.
- **Decision taken (ADR-0014 §4):** the repaired project opens modified. Its history starts with the step
  "Repair on Open" (origin `load`, listed by `edit.history.get`, reported by `doc.changed`). That step is the base of
  the history and cannot be undone (`edit.nothingToUndo`). The user keeps the repaired version by saving, or drops it
  by closing without saving. Nothing is lost: every removed value is in the load report (REP-02).
- **Question:** confirm, or define what undoing the repair step should produce.

## SI-045 — the agent confirmation of RO-02 before the confirmation protocol exists (found in C1.3; closed in C1.4)

- **Section:** 10 §8.5 RO-02: "Agents receive the same choice as a `needs_confirmation` result on the next save";
  11 §6.4 (the confirmation protocol, plan M1 C1.4).
- **Problem:** the confirmation protocol is C1.4's. In C1.3 the executor has no `needs_confirmation` result to
  return.
- **Decision taken (ADR-0014 §12):** after an external change (`doc.package.changedOnDisk`), a plain `project.save`
  fails with `project.changedOnDisk {path, detectedAt}`, with a hint naming both choices: reload (`project.open` with
  `onUnsaved`) or keep mine (`project.saveAs {path, onExists: "overwrite"}`). C1.4 turns the error into the
  `needs_confirmation` result.
- **Question:** none for the spec; recorded so the C1.4 change is traceable.
- **C1.4:** done. Agents get `needs_confirmation` (category `externalChange`) bound to the file's identity and the
  lock; see SI-050 for the reload choice.

## SI-046 — codes C1.3 needs that the spec does not list (found in C1.3; decided)

- **Sections:** 10 §7.2, §8, §10; 11 §10; spec A (`project.*`, `doc.*`).
- **Decision taken (ADR-0014 §15):**
  - `project.backupNotFound` and `project.recoveryNotFound`: an unknown `backupId` or `recoveryId`.
  - `project.recoveryInUse`: recovery data whose owner still runs.
  - `asset.inUse`: `doc.asset.remove` of an asset still used by placements or media sequences, without `force`.
  - `fs.ioError`: an I/O failure outside a project save (settings, exports, cache).
  - `colour.unresolved`: the load-report and lint code for a colour ID nothing defines, until colour recovery
    (03 §11.2, M2 C2.2) replaces it with `colour.recovered` / `colour.placeholderCreated`.
  - Result warnings: `project.migrated` (`project.open` of an older file, migrated in memory) and
    `project.defaultsChanged` (`setAsDefault: true` of `project.properties.set`: the values become the defaults of new
    projects).
  - `project.invalidFormat` `details.reason` values beyond `unsafeEntry` and `sizeLimit` (ZIP-01, ZIP-06):
    - `corrupt`, `encrypted`, `unsupportedCompression`, `notZip`, `noMimetype`, `wrongMimetype`, `duplicateEntry`;
    - `noManifest`, `manifest`, `project`, `library`, `palette`;
    - `unrepairable`, `migration`, `wrongFormat`.

    Added in round 1:
    - `journal`: a malformed folder-save journal;
    - `unrecoverableSave`: an interrupted folder save that left neither version complete;
    - `revisionExhausted`: repairs needed at `documentRev` 2^64 − 1.
- **Question:** add them to 11 §10 and the owning sections.

## SI-047 — RO-02 cannot see an edit that keeps size and modification time (found in C1.4; interim ruling, open)

- **Section:** 10 §8.5 RO-02 ("the application detects that the open project file changed on disk").
- **Problem:** detection compares sizes and modification times (a package; for a folder, every entry file's). An
  external edit that keeps a file's size and restores its modification time is not detected. Measured with a
  10,000-file folder (`reviews/evidence/M1-C1.4/measurements/fingerprint-*.json`: `sizeMtimePreservingEditDetected:
  false`). Hashing contents at the 2 s watch interval would cost a full read of the project every 2 s.
- **Interim ruling (orchestrator, C1.4 round 1, binding until the spec owner decides; C14-R1-09):**
  - the watch tick keeps size + modification time;
  - every save that replaces the project verifies its on-disk content against the content hash recorded at open or
    at the last save (`project.save`, Save As over the current path, `project.close {onUnsaved: "save"}`);
  - a mismatch is `needs_confirmation` for agents and `project.changedOnDisk` for users.

  As implemented (ADR-0014 §12):
  - package: the SHA-256 of the file;
  - folder: the SHA-256 of every entry file. The folder manifest has no per-entry hash list (only packages carry
    one), so the entry files are hashed directly.

  The cost on the 10,000-file folder is recorded per save (`measurements/fingerprint-*.json`, `saveContentCheckMs`).
- **Question for the user / spec owner:** is the cost of hashing the whole project at every save acceptable? A
  cheaper policy would hash only at the first save after an idle period, or only entries whose size or time changed
  plus a sample. Should RO-02 state the size + modification-time limit of the watch explicitly?

## SI-048 — codes, reasons and lock fields C1.4 adds (found in C1.4; decided)

- **Sections:** 11 §6, §10, §15.1; 10 §8.6.
- **Decision taken (ADR-0015, ADR-0014 §11.4):**
  - `agent.sessionNotFound`: an `agent.*` command naming an unknown session.
  - `agent.disconnected`: a call of a session the user disconnected.
  - `agent.httpUnavailable` (warning): `agent.server.set {http: true}` before the HTTP transport (M4).
  - `confirmation.expired`, `details.reason`: `expired`, `unknown or already used`, `bound to another call`, `the
    document changed since the confirmation was requested`, `the condition changed since the confirmation was
    requested`.
  - `limit.exceeded`, `details.limit`: `maxBatchSteps`, `maxJobs`, `maxInlineBytes`.
  - `project.saveFailed`, `details.reason: "nameCollision"` with `details.names`: a folder-form save of entry names
    that NFC or case folding would merge.
  - The lock file gains `osProtection: "shareMode" | "flock"`, which says that its holder protects it with an open
    handle (readers that do not know the key ignore it).
  - Round 1:
    - `project.saveFailed` `details.reason: "ownershipLost"`: a save wrote the project but the session lost its lock
      meanwhile;
    - `agent.activity.export` results gain `omitted: [{seq, tool, commandId, reason}]`;
    - activity entries gain `dryRun`;
    - `app.state.get` gains `agent` (the calling session: policy, scopes, paused, limits), which 11 §7.1 lists under
      `get_state`.
  - Round 2:
    - `fs.ioError` with `details.reason: "publish"` and `details.committed`: a file the call produces could not be
      moved into place after the commit;
    - activity entries gain `cachedRetry` and, for batches, `committedSteps`;
    - export omissions gain the reason `cachedRetry`.
- **Question:** add them to 11 §10, 11 §15.1 and 10 §8.6.

## SI-049 — MCP revision 2026-07-28 removes resource subscriptions and deprecates logging (found in C1.4; open)

- **Section:** 11 §4: "target: the current stable protocol revision at implementation time; minimum 2025-06-18";
  "MUST support ... resources (including resource templates and subscriptions) ... logging".
- **Problem:** the official Python SDK 2.0 warns that `resources/subscribe` is removed as of revision 2026-07-28 (a
  `listen` stream replaces it) and that the logging capability is deprecated (SEP-2577). The server speaks 2025-06-18
  and 2025-11-25 and passes the SDK's checks there (`reviews/evidence/M1-C1.4/sdk-conformance-*.json`).
- **Decision taken:** none; 11 §4's MUSTs are implemented as written.
- **Question:** should the implementation follow 2026-07-28 (the subscription replacement), and with what
  milestone? 11 §4 and §9.1 would need rewording.

## SI-050 — RO-02's "same choice" for agents meets 11 §6.1's `app` scope (found in C1.4; decided)

- **Sections:** 10 §8.5 RO-02 ("Agents receive the same choice as a `needs_confirmation` result"); 11 §6.1
  (discarding unsaved work is the `app` scope's, never an agent's).
- **Problem:** the user's choices are *reload* (discards unsaved work) and *keep mine*. An agent cannot discard.
- **Decision taken (ADR-0014 §12):** the agent's `needs_confirmation` offers keep mine (accepting overwrites) and
  names reload as the user's choice (`by: "user"`); its other choice is `project.saveAs` to another path.
- **Question:** confirm, or let the confirmation itself authorise the discard of a reload.

## SI-051 — what a replayable activity export contains (found in C1.4 round 1; decided)

- **Sections:** 11 §11 ("Exportable as a replayable batch JSON"), §3 (batch-script mode), §7.2 (dry runs have no
  effect).
- **Problem:** an activity log holds calls that a replay must not repeat as written:
  - dry runs;
  - queries and discovery tools (`list_commands` and the other tools that are not command ids);
  - failed or unconfirmed calls;
  - calls whose inline data were redacted to a hash;
  - batches, whose `$<n>` references are relative to the batch.
- **Decision taken (ADR-0015 §11, C14-R1-15):** the export contains committed edits only, in order, as one sequential
  batch:
  - a committed batch contributes its steps, with references renumbered and clashing names renamed;
  - everything else is listed under `omitted` with its reason in the command result.
- **Round 2 (C14-R2-02, -03):**
  - batch entries record `committedSteps`, so a sequential batch that failed after committing some steps contributes
    exactly those;
  - a `requestId` retry answered from the cache is recorded with `cachedRetry: true` and left out (reason
    `cachedRetry`);
  - replay through batch-script mode into the same initial document reproduces every document entry
    (`crates/mcp/tests/c14_r2_replay.rs`).
- **Round 3 (C14-R3-01, -02; orchestrator ruling on the representation):**
  - commit facts in the audit record come from the actual commit, not the answer's status: a batch that committed and
    then failed to publish is audited `error` with its committed steps, and replay includes them;
  - the batch-script format gains an **atomic group step** (`{"id": "batch", "params": {label, steps, expectRev}}`
    inside a sequential batch), run as one transaction with the semantics of `batch {atomic: true}`; nested groups are
    refused with `batch.nestedGroup` (ADR-0015 §13);
  - the export writes every committed atomic batch as one group, so replay reproduces revisions and undo boundaries
    byte for byte (`crates/mcp/tests/c14_r3_replay.rs`, `crates/mcp/tests/c14_r3_groups.rs`).
- **Round 4 (C14-R4-01):** the group's `expectRev` is implemented. A batch request carries an optional `expectRev`,
  checked once before an atomic batch's or group's first step; a mismatch refuses the whole transaction with
  `rev.conflict`. The export keeps the original call's `expectRev` on its group. A sequential batch refuses
  `expectRev` (ADR-0015 §14).
- **Question:** confirm, or define the representation in 11 §11. The orchestrator's ruling (atomic group step) is the
  M1 representation until the spec owner decides otherwise.

## SI-052 — bitmaps in drawings: no `draw.bitmap.*` commands, and `mediaId` vs `image` (found in M2 C2.1; decided)

- **Sections:** 02 §3.9 (embedded bitmaps), §13.4 bitmap node `{mediaId, pixelWidth, pixelHeight, transform}`, §13.5
  (no `draw.bitmap.*` rows); 10 §4.9 bitmap node `{image: blob, width, height, transform}`; spec A.
- **Problem:** spec A has no command that creates a bitmap node; 02's read-back names a `mediaId` that 10 does not
  persist (10 stores the PNG as a blob entry).
- **Decision taken (ADR-0016 §8):** bitmaps enter a drawing through `draw.content.add` (and `edit.paste`) in the
  §13.4 shape; `mediaId` is the package entry of an image the document already holds (the read-back reports the
  bitmap's blob entry as `mediaId` and the blob itself as `image`). New pixels arrive with image import (09, M10) and
  vectorization "with texture" (M2 C2.4). Bitmaps are read back, bounded, deleted, grouped and saved like any node.
- **Question:** confirm, or add a `draw.bitmap.add` command and a media reference to 10 §4.9.

## SI-053 — brush outlines with holes in a one-path stroke (found in M2 C2.1; decided)

- **Sections:** 02 §3.4 ("Self-overlaps of one stroke form a single clean outline"), §13.4 (`outline: [[outer],
  [hole]]`); 10 §4.9 (a stroke has one `points` path).
- **Problem:** a stroke that loops sweeps an outline with a hole (and a zero-width pressure section can split it into
  pieces); 10 stores one closed path per stroke.
- **Decision taken (ADR-0016 §4):** the outline is the union of the swept tips; its contours are joined into one closed
  path by zero-width bridges (each hole or piece spliced in at its nearest vertex). Filled with the non-zero rule the
  bridge edges cancel, so the shape renders as the union. `draw.drawing.get` reports `outline` with that one contour;
  `draw.content.add` accepts one contour. The planar map (C2.2) treats a bridge as two coincident edges.
- **Question:** amendment candidate for the spec owner: allow several contours per brush stroke in 10 §4.9.
- **Round 1 adjudication (`reviews/M2-C2.1-r1.md`):** accepted as an interim representation, but C2.2 may not rely on
  it before a larger corpus of holes, disconnected pieces and bridges is retained. C2.1 round 1 adds the property
  `outlines_contain_every_swept_tip_including_holes_and_separate_pieces` (loops and zero-pressure gaps, winding
  containment of every swept tip); the larger bridge corpus that the planar map consumes is ticketed to M2 C2.2 in
  `plan/traceability.csv` (SI-053 row).

## SI-054 — the persisted brush spine: tip angle, tip proportions and closed spines (found in M2 C2.1; decided)

- **Sections:** 02 §3.2 (spine keeps "the pen (tip shape, minimum/maximum size)"), §6.1 (tip shapes round, oval,
  square, flat; tip angle), §13.4 (`pen: {tipShape, minSize, maxSize, tipAngle}`); 10 §4.9 (`spine: {points, pressure,
  pen: {penId, tip, minSize, maxSize}}`, no `closed`).
- **Problem:** (a) 10's spine pen has no tip angle, so a non-round outline could not be swept again after a spine or
  pressure edit; (b) 02 does not give the proportions of oval and flat tips; (c) a spine has no `closed` flag.
- **Decision taken (ADR-0016 §3–§5):** (a) a non-zero tip angle of a non-round tip is kept in the stroke's
  `ext["dev.toontown.brush"].tipAngle` (the reverse-DNS extension slot of 10 §2.2, preserved by every reader) and read
  back as `pen.tipAngle`; (b) oval tips are 2:1 ellipses and flat tips 5:1 rectangles with the long axis at the tip
  angle, square tips have side = width; (c) a closed spine is stored open with its first anchor repeated at the end.
- **Question:** add `tipAngle` (and `closed`) to 10 §4.9's spine; state the tip proportions in 02 §6.1.

## SI-055 — text property names and units differ between 02 and 10 (found in M2 C2.1; decided)

- **Sections:** 02 §7.6.1 (Text panel: kerning int 1/100 em; line spacing "Additional spacing between lines", du;
  outline colour), §13.4 runs `{baseline, autoKern, colourId, outlineColourId}` and paragraphs `{align, leftMargin,
  rightMargin}`; 10 §4.9 runs `{script, kerning, autoKerning, colourId}` and paragraphs `{alignment, marginLeft,
  marginRight, indent, lineSpacing}`.
- **Problem:** the read-back and the persisted form name the same fields differently; 10 has no outline colour; the
  model's documentation called `lineSpacing` a factor.
- **Decision taken (ADR-0016 §6):** 10 owns the persisted names, 02 the command and read-back names (mapped one to
  one); units are 02's (sizes, margins, indent and line spacing in du, kerning 1/100 em, §14 decision 16).
  `outlineColourId` is accepted only as `null` (`arg.invalid` otherwise) and read back as `null`. New text uses the
  generic family `sans-serif` (resolved to the platform's default sans-serif face), so the persisted name is the same on
  every OS.
- **Question:** add `outlineColourId` to 10 §4.9 runs, or remove it from 02.

## SI-056 — targeting, revisions and settings of the C2.1 drawing commands (found in M2 C2.1; decided)

- **Sections:** 02 §13.1 items 4 and 5, §3.12 ("Commands that address objects by ID MAY pass the revision they
  read"), §13.5 rows; 10 REV-05; 02 §6.1 (current pen), §6.2/§8.11 (symmetry, Draw Behind), §7.3.6 (Stroke tool
  layer); 03 §2.4 (current colour).
- **Problem:** the rows list `drawingId?` only on some commands and `expectRev` on two; the current pen, colour,
  symmetry and Draw Behind settings have no setters before M4/M7; the Stroke tool's layer rule needs zones.
- **Decision taken (ADR-0016 §2, §7):** every C2.1 drawing command accepts `drawingId`, `elementId` and `frame`
  (§13.1 item 4); creation commands (`draw.stroke.add`, `draw.text.add`, `draw.content.add`) accept `createDrawing`;
  commands that edit objects by ID accept `expectRev` (the drawing revision) and fail with `drawing.staleRevision`.
  Until their commands exist: the current brush pen is the project's "Pen 3", else its first brush pen; the current
  colour is the pen's colour, else the first swatch of the first visible palette; symmetry is none and Draw Behind
  off (the engine applies both when set). `layer: "auto"` for an invisible stroke uses the top-most layer with a stroke
  the new stroke crosses (zones arrive with C2.2). Point-taking parameters are in drawing space; `space: scene|view`
  needs the M3 transforms and M4 views.
- **Question:** confirm the parameter superset, or list the addressing parameters in each row.
- **Round 1 adjudication (`reviews/M2-C2.1-r1.md`):** common addressing is a reading of the explicit 02 §13.1 item 4,
  not an ambiguity that permits omission. Round 1 applies it to the three object setters that lacked it
  (`draw.stroke.set`, `draw.text.set`, `draw.textFormat.set`; C21-R1-03); the revision check runs on the resolved
  drawing. The scene/view deferral (M3 C3.2 / M4 C4.2) and the settings deferral (M4 C4.2 / M7 C7.1) stand.

## SI-057 — zones in the C2.1 read-back (found in M2 C2.1; decided)

- **Sections:** 02 §13.4 (`zones`, stroke `leftZoneId`/`rightZoneId`), §13.5 (`zoneIds` results), §3.12 item 1; 10
  §4.8 (derived `zones`).
- **Problem:** zones are derived by the planar map, which is M2 C2.2.
- **Decision taken (ADR-0016 §9):** until C2.2, `draw.drawing.get` leaves `zones` and the side zone IDs out (the
  closed result schema has no such members), commands report `zoneIds: []`, and every such result carries the warning
  `doc.derivedUnavailable` naming M2 C2.2. Zone fills persisted on stroke sides are preserved untouched. Nothing
  reports an empty zone list as computed.
- **Question:** none; C2.2 replaces the warning with computed zones.

## SI-058 — edit results and the drawing event: §13.1 item 11 against the shorter §13.5 rows (found in M2 C2.1 round 1; decided)

- **Sections:** 02 §13.1 item 11 ("every edit result includes `{drawingId, rev}`" and the changed IDs), §13.5 result
  columns (e.g. `draw.stroke.set → {strokeIds, removedIds, rev}`), §13.6 and spec A `draw.drawing.changed`
  (`{drawingId, rev, commandId, createdIds, modifiedIds, removedIds}`); 02 §3.2 and §14 decision 2 (outline edit
  discards the spine).
- **Problem:** the §13.5 rows list shorter results than the common rule; the event row names fields but not which
  commits produce it; §3.2 does not say what one edit of both the outline and the spine means.
- **Decision taken (ADR-0016 §2, §5; C21-R1-04, -07, -08):** every edit result is the row's members plus `drawingId`,
  `rev`, `createdIds`, `modifiedIds` and `removedIds` (local IDs; the rows' own `strokeIds`/`removedIds` keep their
  meaning). `draw.drawing.changed` is emitted by the common commit path for every commit that changes drawing content
  (commands, generic patches, batches, undo, redo, checkpoint restore) with `commandId` the committing command
  (`batch` for a batch). An edit that changes both a stroke's outline and its spine is refused (`arg.invalid`,
  `details.pointers: ["/points", "/spine"]`) by orchestrator ruling; an outline edit alone discards the spine.
- **Question:** state in §13.5 that the rows extend §13.1 item 11's common members, and add the both-authorities
  rejection to §3.2.

## SI-059 — brush outlines and persistent noding (found in M2 C2.2; ruled)

- **Sections:** 02 §3.2 ("Within a layer, strokes are split at intersections and junctions"), §3.12 item 1; 10 §4.9 (a
  brush stroke has one closed outline path); SI-053, SI-054.
- **Problem:** splitting a brush outline would break its single closed path and stale its spine.
- **Decision (orchestrator ruling, ADR-0017 §1):** brush outlines are never split or moved by noding; their crossings
  are vertices of the derived graph only. Pencil and invisible strokes are split at the outline. Tests:
  `c22_settle::a_pencil_crossing_a_brush_splits_at_the_outline_and_leaves_the_brush_byte_identical`,
  `c22_planar::a_pencil_line_across_a_brush_stroke_splits_and_the_brush_entry_is_untouched`.
- **Question:** state in 02 §3.2 that brush outlines take part in topology without being split.

## SI-060 — fills of zones bounded only by brush-outline stretches (found in M2 C2.2; ruled, interim)

- **Sections:** 10 §4.9 (fills on stroke sides; zones derived), 02 §3.5; SI-059.
- **Problem:** one brush outline may border several zones (the hole of a ring and the space outside it); its two sides
  cannot hold their different fills.
- **Decision (orchestrator ruling, ADR-0017 §4):** such fills are kept in the brush stroke's
  `ext["dev.toontown.zones"].exterior` = `[{side, from, to, fill}]` (path-parameter ranges), rewritten deterministically
  on every re-node (same input → same bytes, `c22_settle`, `c22_properties`), round-tripping through both container
  forms (`ext` is preserved by every reader) and `draw.content.add` (fills travel at interior points), and listed in
  the drawing's `colourRecovery` like any fill (`colour_recovery::used_colours`).
- **Question (amendment proposal for the spec owner):** add a zone-fill side table to the drawing in 10 §4.9 (e.g.
  `zoneFills: [{layerId, boundary, fill}]`), from which the `ext` key would be migrated.

## SI-061 — region targets, repaint, protected colours (found in M2 C2.2; ruled)

- **Sections:** 03 §8.2, §8.4, §16.3 (`colour.paint.apply` parameters), §1.4 (swatch fields).
- **Decision (orchestrator ruling, ADR-0017 §8):** `colour.paint.apply` also takes `lasso` and `rect` (zones whose
  interior point lies inside), `onlyPainted` (repaint), and `respectProtected` (default true); a swatch is protected by
  `ext["dev.toontown.paint"].protected: true`; refusals are reported per target with `colour.protected`.
- **Question (amendment proposal):** add a `protected` flag to 03 §1.4 swatches and these parameters to the §16.3 row.

## SI-062 — per-drawing gap-closing setting (found in M2 C2.2; ruled)

- **Sections:** 03 §8.8 (a persisted user setting), §16.3 (`gapClosing` per command).
- **Decision (orchestrator ruling):** the spec as written — user setting (`paint.gapClosing` preference) plus the
  per-command override; no per-drawing field.
- **Question (amendment proposal, owner M4 C4.2):** whether the paint tools' UI wants a per-drawing setting.

## SI-063 — view pixels at 100 % zoom (found in M2 C2.2; decided)

- **Sections:** 03 §8.8 ("tolerance at 100 % zoom"), 02 §13.1 item 5; 03 §7.2 ("1 image pixel = 1 drawing unit at
  100 %").
- **Decision (accepted by ruling):** at 100 % zoom one view pixel is one drawing unit; gap tolerances are 3/8/16 du and
  the hit-test tolerance is in du for commands without a view.

## SI-064 — the unit space of fill mappings (found in M2 C2.2; decided)

- **Sections:** 03 §7.2 (default and drag mappings), §16.3 (`Mapping`).
- **Problem:** the unit space the 2×3 matrix maps from is not stated.
- **Decision (ADR-0017 §8):** unit square `[0, 1]²`: linear axis along x (0 → 1), radial centred at (½, ½) with radius ½,
  texture image over the square. Default mapping: the square onto the object's bounds (radial: radius to the corner);
  drag: linear 0 at the press and 1 at the release, radial centre at the press with the drag as radius, texture origin
  at the press, width = drag length, rotated to the drag.
- **Question:** confirm, or define the unit space in 03 §7.2.

## SI-065 — `colour.pick` before the renderer and the views (found in M2 C2.2; decided)

- **Sections:** 03 §16.3 (`colour.pick`: `space` defaults to `view`, `rgba` is the rendered pixel).
- **Decision:** until the desktop views (M4 C4.2) and the renderer (C2.3/M3), points are given in drawing space
  (`space: "drawing"`; `scene`/`view` are `arg.invalid` with a hint, in every paint command), and `rgba` is the swatch's
  value for the palette's first style (first stop of a gradient; `#00000000` for textures, unpainted and empty canvas).
- **Question:** none; M4 C4.2 and C2.3 complete the view space and the composited pixel.
- **Ended (M7, ruling G-27 item 2):** `rgba` is the value in the style of the scene the call names, else of the scene
  the views show (03 lines 116 to 118), no longer of the palette's first style. `draw.drawing.render` without a style
  keeps the first style: it renders a drawing outside a scene (03 lines 118 to 119).

## SI-066 — zone reporting (found in M2 C2.2; decided)

- **Sections:** 02 §13.4 (zones), §13.5 (`zoneIds`), §13.6 (`draw.drawing.changed`); 10 §10.3 (`unpaintedZones`).
- **Decision (ADR-0017 §3, §11):** zone IDs are `zn_` + 26 base-32 characters of a SHA-256 of the canonical boundary;
  `draw.drawing.changed` and edit results list zones as derived objects (new IDs created, vanished ones removed,
  repainted ones modified); `zoneIds` of `draw.stroke.add` are the zones the edit created; a hole's `zoneId` is the zone
  across its longest boundary stretch; `unpaintedZones` reports zones with at least one visible bounding stroke and no
  fill (a zone closed only by invisible strokes is not line art to paint).
- **Question:** confirm the event semantics for derived objects in 02 §13.6.

## SI-067 — noding and recovery details (found in M2 C2.2; decided)

- **Sections:** 02 §3.12 item 1, §3.11; 03 §11.2; 10 §4.11.
- **Decision (ADR-0017 §1, §10):** junction tolerance 1/32 du; pieces are not merged back after a delete; recovered
  swatches without a recorded palette name and placeholders go to one palette `Recovered` (created once, reused);
  missing styles are added by name with every swatch receiving its first style's value; recovery lists are refreshed on
  save (10 §4.11's "on save"), not on every edit; texture images referenced by recovered swatches keep their package
  entry (a missing image is reported by `missingMedia`).
- **Question:** confirm where recovered swatches go when the recorded palette exists but is hidden (C2.2: a visible
  palette of that name, else a new one).
- **Round 1 (C22-R1-01, R1-03, R1-05, R1-06; orchestrator rulings):**
  - *Junction rule.* Every crossing and T-junction is resolved once for all participants. A record within the
    tolerance of a junction's first record belongs to it (no chaining). Its coordinate is the nearest existing anchor
    of an unchanged pencil or invisible participant, else the first record's point, and every participant meets that
    exact coordinate. An open end is a junction with the nearest stroke and with every stroke as near (ties). A
    stroke crossing another exactly at a vertex of either is a junction at exactly that vertex. A touch, retracing, or
    any shared direction (collinear overlap) is not a crossing. Round 2 (C22-R2-01 ruling): every crossing,
    vertex, collinear, touch and turn-back decision uses `i128` orientation signs on the snapped 1/64 du grid, with no
    epsilon. Floating point only places a proper crossing's point. Round 3 (C22-R3-03 ruling): the endpoint pass uses the
    same classification. An open end on another stroke is a junction only when its grid direction is not parallel to
    that stroke's segment (exact sign), so collinear overlap is excluded by both passes alike. A cut at the same place as an open path's end becomes that end's junction.
  - *Imports.* Drawings `doc.import.json` creates are persisted content, taken as they are like a load: their fills
    are read and repaired (round 2, C22-R2-02: `repair_drawing_sides` in the import's own transaction, reported as
    `drawing.fillInconsistent`), but they are not re-noded. Their first edit nodes them. This keeps C1.3's import fidelity
    and `idPolicy: preserve`.
  - *Zone-ID input (ruling).* A zone ID is SHA-256 over each boundary cycle in traversal order: the snapped integer
    coordinate of each vertex with the stroke IDs and sides of the edge leaving it. A vertex where the boundary goes
    straight on along the same strokes is left out, the cycle starts at its smallest token sequence, and hole cycles
    are sorted. Carry-over scores by exact overlap. An old zone with a new zone's ID has the same polygon and keeps its
    fill directly.
  - *Recovery.* Recovery and side-fill repair run on load as part of the repair step (C22-T1 withdrawn). Placeholder
    recovery entries are written on save for used colours without a definition or a copy, in the `Recovered` palette.
- **M2 C2.4 (ticket C24-T1, orchestrator ruling): side fills on overlapped edges.** Overlapping or retracing collinear
  segments stay unsplit (C22-R3-03 stands). For any set of mutually overlapping segments the side fill is owned by one
  deterministic owner: the segment of the stroke with the lowest stroke ID, then the lowest segment index. Every read of
  a side fill on an overlapped segment resolves through the owner; every write (paint, repair, recovery, carry-over)
  writes through to the owner and mirrors to the other members. Folds are covered by the owner rule, not by splitting.
  Where a stroke side faces zones with different fills along its length (an overlap, a fold, or a vertex another stroke
  only touches), the stretches that differ from its side fill are stored as `{side, from, to, fill}` records in the
  SI-060 extension key (ADR-0017 history 7–8). The shrunk property case is a permanent regression with retrace and
  fold variants.
- **M2 C2.4 round 1 (C24-R1-04, confirmed ruling): the junction coordinate has three steps.** A junction's coordinate
  is the nearest existing anchor of an unchanged pencil or invisible participant; **else the one point where every
  participant already has an anchor**; else the first record's point. The middle step keeps re-noding settled pieces
  that are marked changed from moving them (C22-T2 fixpoint; ADR-0017 history 9). This supersedes the two-step wording
  of the round-1 junction rule above.
- **M2 C2.4 round 1 (C24-R1-02 ruling): a proper crossing's point is exact.** The fractions along both snapped edges
  are ratios of the exact grid orientations, and the crossing point is the rational crossing of the snapped edges
  rounded half to even onto the 1/64-du grid. Floating point no longer places it (this supersedes "Floating point only
  places a proper crossing's point" in round 2), so an integer-du translation of the input translates the snapped
  arrangement exactly (ADR-0017 history 10).

## SI-068 — mappings of lines (found in M2 C2.2 round 1; decided)

- **Sections:** 03 §7.2, §1.6; 10 §4.9 (stroke `fillMatrix`).
- **Issue:** 03 §7.2 says each painted zone, brush stroke **or line** that uses a gradient or texture stores its mapping
  matrix. The note on `fillMatrix` in the 10 §4.9 stroke table names only brush strokes, and C2.1's schema rule kept
  `fillMatrix` null for pencils.
- **Decision (C22-R1-09 ruling):** pencil strokes store `fillMatrix` when painted with a gradient or texture (drag
  mapping or the default box). Invisible strokes keep it null. A solid colour ignores but preserves the stored matrix
  (03 §1.6). Stored matrices serialise integral entries as integers.
- **Proposal:** amend the 10 §4.9 note to "brush strokes and lines with gradient or texture colours".


## SI-069 — headless view, rename and polyline handles (found in M2 C2.3; decided)

- **Sections:** 02 §9, §7.2.6, §13.5 (`draw.viewMapping.get`, `draw.drawing.rename`, `draw.polyline.add`).
- **Decisions:** headless runs have one virtual Drawing view of 1920 x 1080 px at zoom 1 with the drawing origin at its
  centre (`drawingToView [1,0,0,-1,960,540]`); any other view is `view.notFound` until M4 C4.2 owns views. Drawing names
  refuse `\ / : * ? < > " | .` (`drawing.nameInvalid`) and duplicates within the bank (`drawing.nameExists`); rename
  and lock are allowed on a locked drawing (metadata, not artwork). Polyline `inHandle`/`outHandle` are offsets from
  the point; snapping joins existing anchors within `snapRadius`.

## SI-070 — transforms: spines, envelopes, point subsets (found in M2 C2.3; decided)

- **Sections:** 02 §3.2, §7.1.1–§7.1.4, §8.13, §13.5.
- **Decisions:** rigid motions (translation, rotation, reflection) move a brush spine with its outline and turn a
  non-round tip angle; scale, skew and envelopes drop the spine (the outline becomes authoritative, as for a direct
  outline edit). Envelopes map control points as points (projective when the target quadrilateral is convex, else
  bilinear); fill matrices, text and bitmap transforms take the affine fit through three corners. Reflections swap side
  fills and brush exterior records. `draw.transform.apply` also takes `points` (or the Contour Editor's point
  selection) to move anchors only (orchestrator ruling: point-subset transforms for M4). Layers moved as a whole repaint
  their zones with the old fills and mapped matrices, so gradients and textures stay attached.

- **Round 1 additions (C23-R1-01/02/03):** every geometric transform route repaints moved layers the same way: each
  zone takes the fill of the source zone at its interior point mapped back through the map's affine part (envelopes:
  their three-corner fit; a parallelogram target is mapped exactly as an affine map), the matrix mapped forward;
  Reposition All does the same for every drawing. Point-subset transforms move the whole same-layer junction class of
  each requested anchor, with the pivot from the requested subset. **Snap to Contour reading:** candidates are the
  other strokes of the moved stroke's own layer (layers are independent planar maps, 02 §3.1), by their whole contour
  — anchors and segment interiors, curved segments included — within 8 du; ties go to the lower stroke ID, then the
  lower segment and parameter.
- **M4 C4.4b (ruling D-76 item 1):** D-75 item 1's amendment (a moved stroke's unmoved anchors as candidates) was
  withdrawn before review and reverted; the rule above stands as decided, pinned by the M2 reviewer oracles of
  `c24_r2_routes.rs` and `c24_r3_routes.rs`. The radius is 8 view pixels through the call's view (`view`; 100 % without
  one), and an omitted `snap` follows the Snap to Contour setting (SI-187). Kernel tests:
  `crates/executor/tests/c44b_contour.rs` (an open stroke's end does not snap to its own start; no anchor of a moved
  stroke is a candidate). **Question for the user:** 02 line 799 says snapping makes "shapes close"; under this rule an
  open stroke's end cannot snap to its own start, so one stroke cannot close itself by Snap to Contour (it closes onto
  another stroke, or with `draw.stroke.set {closed}`). *The alternative:* a stroke with moved anchors offers its unmoved
  anchors (not its segments) as candidates, so an end dragged within the radius of its own start lands on it and the
  shape closes; the anchors being moved are never candidates. It changes `draw.point.move`'s result for agents and the
  M2 oracles' candidate set.

## SI-071 — the Cutter's segment primitive and brush strokes (found in M2 C2.3; decided)

- **Sections:** 02 §7.2.2, §7.2.7, §13.5 (`draw.cut.apply`, `draw.erase.apply`); spec A (closed command list).
- **Decisions:** the cut-by-polygon and cut-by-segment primitives (orchestrator ruling) are `draw.cut.apply` with
  `polygon`/`rect` or the extension `segment` (spec A admits no new command ID). A cut stages its boundary as an
  invisible stroke; pieces through a pre-existing zone stay as cut edges. Brush strokes are never split (SI-059): one
  wholly inside is inside, one crossing is kept whole and reported in `keptBrushIds`.
- **Question:** amendment candidate: a boolean outline cut for brush strokes.

## SI-072 — explicit eraser pen (found in M2 C2.3; decided)

- **Sections:** 02 §13.5 `draw.erase.apply` `pen?: object` (SI-026 placeholder).
- **Decision:** `pen` is a round eraser `{minSize, maxSize}`; `penId` must name an eraser pen; the default is the
  project's first eraser pen.

## SI-073 — flatten and optimize details (found in M2 C2.3; decided)

- **Sections:** 02 §3.5, §8.1, §8.2, §8.10, §8.11.
- **Decisions:** after re-noding, lower pencil and invisible pieces under opaque upper cover (opaque zone fills, opaque
  brush strokes) are discarded like wholly hidden strokes; partly covered lower brush strokes stay whole (SI-059).
  "Opaque" means a solid colour or gradient with alpha 255 in the interim style; textures count as not opaque. Zones of
  the result take the fill of the winning source layer painting their interior. `policy {precedence: upper|lower,
  position: top|bottom}` (orchestrator ruling: one command for M4 auto-flatten and Draw Behind). Optimize merges
  adjacent siblings only; it also declines when an upper painted zone covers a lower line or brush stroke (the merged
  layer would draw it above the fill). Overlap is tested on zone outer rings, outlines and centre paths.

## SI-074 — drawing renders: region, text, texture orientation (found in M2 C2.3; decided)

- **Sections:** 02 §13.5 `draw.drawing.render`; 03 §7.2; ADR-0006.
- **Decisions:** `padding` is in drawing units; without `height` the region keeps its aspect, with both it is fitted and
  centred; `camera` is 12 fields wide at the project aspect; an empty drawing's `bounds` is the 12-field guide. Results
  add `pixelsSha256` and `warnings`. Text pixels come from the machine's fonts, so cross-platform goldens avoid text.
  Superscripts rise a third of the run size, subscripts drop a sixth; `centre`/`right` alignments shift lines.
- **Texture orientation (orchestrator ruling on the C2.3 handoff): the upright convention everywhere.** The renderer
  keeps image row 0 at unit y = 0 (the standard texture convention). Stored mappings therefore show the image upright
  in drawing space: the tile-off click default is `[w, 0, 0, -h, minX, maxY]` like tile-on (`[W, 0, 0, -H, minX,
  maxY]` at native size); a texture drag mapping takes the image's x axis along the drag and its y axis as the x axis
  turned clockwise, `[dx, dy, dy, -dx, fromX, fromY]` (negative determinant in y-up drawing space); gradients are
  unaffected. `c22_r3_commands::texture_click_uses_palette_first_style_and_drag_and_tile_off_stay_unchanged` carries
  the new tile-off and drag values (declared edit under the ruling); the `c23_render` goldens show the asymmetric
  3 x 2 fixture upright under tile-on, tile-off and a drag.

## SI-075 — fill mapping objects (found in M2 C2.3; decided)

- **Sections:** 03 §8.7, §13 (`colour.fillMapping.get/set`; SI-025 placeholder).
- **Decisions:** `mapping` is `"default"`, `"clipboard"` or exactly one of `{matrix}`, `{linear: {start, end}}`,
  `{radial: {centre, radius}}`, `{texture: {origin, xAxis, yAxis}}`. `get` reports handles for gradients and textures
  and, for a solid colour, the matrix it keeps (or the box mapping); unpainted zones, invisible strokes and text refuse
  with `colour.notMappable` and a reason. `set` skips solid, unpainted, invisible, text and mismatched-kind objects with
  a reason. The fill-mapping clipboard is session state.

## SI-076 — centre line without a spine (found in M2 C2.3; resolved in M2 C2.4, ticket C23-T1)

- **Sections:** 02 §8.5.
- **Decision (orchestrator ruling: accepted as interim):** brush strokes that keep their spine become pencil lines
  along it at the pressure-average width; outlines edited directly (no spine) are kept and reported
  (`drawing.centreLineNoSpine`). The triangulated medial axis with branch pruning and colour splitting for spineless
  outlines is ticket **C23-T1**, owner M2 C2.4.
- **Resolution (M2 C2.4, C23-T1):** spineless outlines get the chordal axis of a constrained Delaunay triangulation
  (ADR-0016 history). `drawing.centreLineNoSpine` remains only for outlines the algorithm refuses: fewer than three
  distinct points, crossing contours (self-intersection), no enclosed area, or no axis left after pruning.

## SI-077 — feather colours (found in M2 C2.3; deferred by orchestrator, awaiting spec owner; ticket C23-T2, owner M7 C7.2)

- **Sections:** 02 §8 (Feather Edges), 03 §1.1 (indirect colour), 10 §4.9.
- **Problem:** feather bands need each source colour at decreasing opacity ((N-1)/N down to 1/N), but artwork
  references colour IDs only and has no object opacity.
- **Ruling:** `draw.feather.apply` moves to M2 C2.4 (generated declaration owner M2 C2.4, ticket **C23-T2**); the colour
  question goes to the spec owner; neither design is implemented.
- **Design A — per-band swatches in a dedicated system palette.** Feather creates (or reuses) swatches
  `<source name> 1/N … N-1/N` in a hidden system palette (like the hidden palette of 03 §1.2), one per source colour and
  band, holding the source's value in every style with the alpha scaled. *For:* no model change; renders, exports and
  recolouring work today. *Against:* palette growth (colours × steps, up to 100 per colour); editing the source swatch
  does not update the bands unless a link is added; Replace Colour must learn the family.
- **Design B — band-opacity model amendment.** A stroke or zone fill gains an opacity factor (`fill.opacity`, 0–1) applied
  on top of the referenced colour; feather bands reference the source colour ID with opacity k/N. *For:* bands follow
  swatch edits, style switches and Replace Colour automatically; no palette growth; reusable for other effects.
  *Against:* a 10 §4.9 schema amendment (migration, renderer and paint semantics, `colour.pick` reporting).
- **Recommendation:** Design B. Feather bands are derived appearance of the source colour, and indirect colour (03 §1.1)
  is the reason colours are IDs; a per-object opacity keeps that property, where Design A copies colour values and
  would drift on the first swatch edit.
- **Status at the M2 merge (orchestrator scope decision): deferred by orchestrator, awaiting the spec owner.** The spec
  owner has not answered, so Feather is re-scoped out of M2 as an explicit declared deferral: `draw.feather.apply`
  stays declared and refuses with `command.notImplemented`. Ticket C23-T2 is owned by **M7 C7.2 (effects), or the
  first checkpoint after the spec owner decides SI-077, whichever comes first** (generated declaration owner
  "M7 C7.2 (or the first checkpoint after the SI-077 decision)"). The spec owner may reverse this.

## SI-078 — the Cutter and text or bitmap nodes (found in M2 C2.3 round 1; decided)

- **Sections:** 02 §7.2.7 ("everything enclosed becomes selected"), §3.7, §3.9.
- **Decision (orchestrator ruling C23-R1-11):** text and bitmap nodes wholly enclosed by the cut boundary (their
  bounds' corners inside) are selected or deleted with the rest and reported by ID; partly enclosed ones are left whole
  and reported in `skipped` with reason `notClippable` (no glyph or bitmap clipping in M2). Brush strokes keep the
  SI-071 treatment. The Eraser leaves text and bitmap nodes alone.
- **Candidate:** clipping bitmaps (and glyph outlines) for M3/M4.

## SI-079 — selection and document history (found in M2 C2.3 round 3; decided)

- **Sections:** 02 §7.1, §13.1.10; 10 §2.7.
- **Decision (reviewer interpretation adopted as the ruling, M2-C2.3-r3):** the drawing selection (zones included) is
  transient session state, not part of document history. Undo and redo restore document geometry and zone identity;
  a selection pruned because its zone was re-identified stays pruned when undo brings the zone back, and the restored
  zone can be selected again by its original ID. Selection readback returns only valid IDs (§13.1.10). A call whose
  caller timed out leaves the selection as it was (ADR-0015 history, C23-R3-01).

## SI-080 — `VectorizeSettings` example versus the command rows (found in M2 C2.4; interim decided)

- **Sections:** 09 §11.2 (`VectorizeSettings` example `{"type": "blackWhite", "filter": "none", "threshold": 50}`);
  02 §11.2 and A (`draw.vectorize.*`: `type` `blackAndWhite` | `withTexture`, threshold default 70).
- **Interim decision (builder, C2.4):** the command rows govern (`blackAndWhite`, default 70); the 09 example is read
  as illustrative. `import.vectorize.settings.*` stay M10 C10.2 and will store the command-row values.
- **Question:** align the 09 example with the command rows.

## SI-081 — the `draw.vectorize.preview` PNG result limit (found in M2 C2.4; interim decided)

- **Sections:** A (`draw.vectorize.preview` result `{png, strokeCount}`, generated schema `png` max 65 536
  characters); 02 §11.2 (preview width default 512).
- **Interim decision (builder, C2.4):** the implemented result does not cap `png`: a 512-px preview of detailed line
  art exceeds 64 KiB of base64. The width parameter (1–4096) bounds the output.
- **Question:** raise or remove the limit, or return a `path` like `draw.drawing.render`.

## SI-082 — owner of `draw.vectorFile.import` (found in M2 C2.4; decided)

- **Decision (orchestrator ruling, C2.4 plan):** the registry row's original owner (M2 C2.4) disagreed with plan §4,
  which places vector import (PDF/AI/SVG) in M10 C10.2; plan §4 governs, and the declaration's owner is M10 C10.2.

## SI-083 — the `draw.vectorize.run` result reports skipped images (found in M2 C2.4; decided)

- **Sections:** A (`draw.vectorize.run` → `{elementId, drawingIds, completed, cancelled}`); 02 §11.2 (cancelling keeps
  completed drawings).
- **Decision (orchestrator ruling, C2.4 plan):** each image is its own undo step; the result also lists the images not
  committed, `skipped: [{index, source, reason: "occupied" | "cancelled"}]`, beside the spec's fields.
- **Question:** add `skipped` to the A result column.

## SI-084 — vectorization colours and palettes: 02 §11.2 versus 03 §11.6 and §7.4 (found in M2 C2.4 round 1; decided, amendment candidate)

- **Sections:** 02 §11.2 (Vectorize); 03 §11.6 (vectorization colours), §7.4 (texture swatch names); ADR-0018.
- **Problem:** 02 §11.2 gives black-and-white vectorization generated black in a reused palette named `Vectorization`,
  and texture vectorization swatches named from the file. 03 §11.6 instead uses the current colour for
  black-and-white and a new uniquely suffixed `Vectorization Palette` per import for texture, and 03 §7.4 names texture
  swatches `1`, `2`, ….
- **Decision (orchestrator ruling, C24-R1-05): 02 §11.2 takes precedence, as implemented** — generated black in the
  reused `Vectorization` palette; texture swatches named from the file (`draw_vectorize.rs::{black, texture}`;
  `c24_vectorize.rs` palette assertions). No behaviour change.
- **Question (amendment candidate for the spec owner):** align 03 §11.6 and §7.4 with 02 §11.2 (colour choice, palette
  naming and lifetime, swatch naming), or rule the other way.

## SI-085 — where the static light table is stored (found in M3 C3.1; interim decided)

- **Sections:** 04 §15.3 ("the panel contents are saved with the scene"), §18 #13 (light-table changes are not
  undoable); 10 §4.3 (the scene object has no light-table field), §6.12 (session state).
- **Problem:** "saved with the scene" and "not undoable" cannot both hold for a document property: every persisted
  property of the object model is part of revisions, change sets and undo (10 §2.5–§2.6).
- **Interim decision (builder, C3.1, the spec's recommended default "not undoable"):** the light table is per-scene
  view state of the session (`TimelineState.light_tables`, keyed by scene ID), outside revisions and undo;
  `xsheet.lightTable.list` reads it and items whose drawing or element no longer exists drop out (04 §15.3). Writing
  it into the project's session state (10 §6.12) arrives with `xsheet.lightTable.add/.remove/.set/.move` (M5 C5.2).
- **Question:** add a `lightTable` field to the scene (10 §4.3) and accept undo, or confirm session state.

## SI-086 — the hierarchy-cycle error code (found in M3 C3.1; decided by section ownership)

- **Sections:** 04 §9.2, §17.6 (`element.hierarchyCycle`); 10 §5 (`anim.hierarchyCycle`).
- **Decision (builder, C3.1):** each command uses its owning section's code: `element.parent.set` refuses with
  `element.hierarchyCycle`; the `anim.*` hierarchy commands of C3.2 with `anim.hierarchyCycle`.
- **Question:** name one code for both.

## SI-087 — the batch-count error code (found in M3 C3.1; decided by section ownership)

- **Sections:** 04 §3.2, §17.6 (`element.countOutOfRange`); 10 §5 (`element.tooMany`).
- **Decision (builder, C3.1):** `element.create` refuses counts outside 1-99 with 04's `element.countOutOfRange`
  (the count is validated by the handler, so the code is reachable; the schema states the range in its description).
- **Question:** drop `element.tooMany` from 10 §5 or rename.

## SI-088 — media and sound cells before M8 (found in M3 C3.1; interim decided, declared deferral)

- **Superseded in part (M5 ruling E-67):** media columns take the exposure commands of 04 §13.20 through their sequences
  (SI-220); sound columns take insert cells, insert blank and delete blank through their placements, an insertion inside
  a sound staying refused with owner M8 C8.1 (SI-219). `element.mediaLength.set` without `length` still waits for the
  natural length (M8 C8.3).

- **Sections:** 04 §13.20 (media and sound columns accept several cell commands), §12.8; 10 §4.14–§4.15 (their cells
  derive from sound placements and media sequences, M8's model).
- **Interim decision (builder, C3.1):** cell commands that 13.20 allows on media or sound columns refuse them with
  `cell.notApplicable` naming the owner (`details.owner`: media → M8 C8.3, sound → M8 C8.1; `details.specIssue`).
  Two exceptions are implemented now: `cell.range.add {allElements: true}` moves sound placements and media
  sequences that start at or after the insertion point (and their lip-sync `producedFor.stopFrame`), so all columns
  stay in sync; one spanning the point is not split. `element.mediaLength.set {length}` sets the last sequence's
  length; without `length` (the media's natural length) it refuses with `command.disabled`
  (`reason: sourceLengthUnknown`, owner M8 C8.3). `xsheet.exposures.set` treats media columns as read-only
  (`xsheet.columnReadOnly`), like sound columns. `xsheet.exposures.get` reports media sequences as runs (drawing =
  the asset name, drawingId = the sequence ID) and every column's type as `elementType` (the 17.2 example writes
  `type` for the sound column only).
- **Question:** none for the spec owner; M8 C8.1/C8.3 implement the remaining sound/media cell edits.

## SI-089 — key re-timing when a bar's duration changes (found in M3 C3.1; decided by 05 §8.4 and the orchestrator's C3.2 ruling)

- **Sections:** 04 §11.10 (change duration removes keys beyond the end; stretching scales keys); 05 §8.4 (keys are
  local frames; proportional re-timing maps local frame k to round(1 + (k − 1)(D′ − 1)/(D − 1)), the later key wins
  a collision; truncation holds the value at the new end); 06 §2.6; 10 §4.5.
- **Decision (orchestrator ruling, C3.2 readiness item 7):** before truncation, evaluate the original curve at the new
  local end and preserve that held value there; moving the start must not shift local key coordinates.
  `element.timing.set {keyframes: "keep"}`: a 1-D channel with a key beyond the new cycle gets a key at the new end
  with the original curve's value there (also when every key lay beyond it); a motion path gets a keyframe at the
  position evaluated there, keeps the control points the node has already passed, drops the rest, and its velocity keys
  are renormalised to the shorter segment. `{keyframes: "scale"}` applies 05 §8.4's mapping with half-up rounding and
  later-wins collisions. Keys are local frames, so moving the start moves them with the bar.
- **Cycle length (decided, C3.2, readiness item 8):** `count`: L = ⌊duration ÷ loops⌋ (at least 1), a remainder plays as a
  partial cycle; `anim.loop.set` makes the bar `loops × L`, refusing past frame 100 000. `fill`: 10 §4.5 has only
  `duration` and `loops`, which cannot express L with a partial last cycle, so `Element.cycleLength` is added (optional,
  written only for `fill`, omitted otherwise; a `fill` element without it uses ⌊duration ÷ loops⌋). A new duration keeps L
  and `loops` becomes ⌈duration ÷ L⌉; an explicit `loops` in `element.timing.set` keeps the bar and L follows.
- **Question:** add `cycleLength` to 10 §4.5.

## SI-090 — drawing-name codes of 02 and 04 (found in M3 C3.1; decided by section ownership)

- **Sections:** 02 §9 (`draw.drawing.rename`: `drawing.nameExists`, `drawing.nameInvalid`); 04 §13.14, §17.6
  (`element.drawing.rename`: `drawing.nameEmpty`, `drawing.nameInvalid`, `drawing.nameDuplicate`).
- **Decision (builder, C3.1):** each command keeps its owning section's codes; `draw.drawing.rename` (M2, declared as
  delegating to `element.drawing.rename`) keeps `drawing.nameExists`, which its M2 tests pin.
- **Question:** unify the duplicate-name code.

## SI-091 — default drawing names: 10 §1.3 versus 04 §14.2 (found in M3 C3.1; decided for 04)

- **Sections:** 10 §1.3 (default pattern "the smallest positive integer that makes the name unique"); 04 §14.2 ("the
  next integer after the highest purely numeric drawing name in the bank"), 02 §1.1 (drawing into a blank cell uses
  14.2's name).
- **Decision (builder, C3.1):** the C3.1 commands (named cells, `element.drawing.create/.duplicate`,
  `cell.drawing.duplicate`, paste as new drawings) follow 04 §14.2 (`tt_anim::exposure::next_drawing_name`; after
  `1`, `3` comes `4`). M2's drawing-into-a-blank-cell path (`draw.rs::next_name`) keeps 10 §1.3 until the spec
  owner rules, so no M2 behaviour changes in C3.1.
- **Question:** which rule governs; then align the remaining path.

## SI-092 — which elements may have children: 04 §9.2 versus 10 §4.6 (found in M3 C3.1; decided for 04)

- **Sections:** 04 §2.1, §9.2 (drawing, image, media, sound and annotation elements cannot have children,
  `element.notParentable`); 10 §4.6 (drawing, annotation and image elements have children "yes (cut-out
  hierarchies)").
- **Decision (builder, C3.1):** the 04 commands (`element.parent.set`, `element.create {parentId}`) accept only pegs,
  cameras, skeletons, bones and effects as parents; documents whose trees already hang elements under drawings stay
  valid (the integrity gate follows 10 §4.6).
- **Question:** whether cut-out rigs (M6) parent under drawings; then align 04 §9.2 or 10 §4.6.

## SI-093 — cell notes through exposure edits (found in M3 C3.1 round 1; decided by orchestrator ruling)

- **Sections:** 04 §7.2 (notes stored per element per frame), §13 (cells shift), §13.16 (cut/copy/paste carry
  "labels, drawings, properties"); 10 §4.7 (`cellNotes`).
- **Decision (orchestrator ruling, C31-R1-05):** notes are frame-keyed element data that follow their cells. Every
  edit that moves cells moves their notes by the same mapping (`tt_anim::exposure::CellMap`: add/remove/set exposure,
  blank cells, insert/remove cells, cycles, inserted columnate, moves); notes of removed cells (cut, shifting delete,
  shortened exposures) go; clearing cells (`cell.range.delete {shift: false}`, cut without exposure change) clears
  their notes; copy/paste and copying moves carry notes and **overwrite** the destination's notes in the pasted range
  (an overwriting paste clears destination notes the copy does not carry); overwriting edits that move no cell
  (extend exposure, change label, `xsheet.exposures.set`, overwriting columnate) keep notes where they are. Each edit
  is one transaction with its exposure change; drawing and zone revisions are unchanged.
- **Extension (orchestrator ruling, C31-R2-04):** the generic `edit.cut`, `edit.cutSpecial` and `edit.delete` of
  cells use the same note edit as `cell.clipboard.set {cut: true}` (notes of cut or cleared cells go; a shifting cut
  moves later notes with the cells), in the same transaction. **Overflow:** an edit that would move a note it does
  not remove beyond frame 100 000 is refused as a whole (`cell.frameOutOfRange`, details `frame`, `movedTo`); the
  note and the exposure stay as they were. A shift never discards a note silently.
- **Question:** none for the spec owner beyond confirming the overwrite/clear rule.

## SI-094 — what duplicating an element copies (found in M3 C3.1 round 1; decided by orchestrator ruling)

- **Sections:** 04 §8.2 (an independent copy of the element, its drawings, exposure and transformation), §2.9–§2.10
  (parameter rows required by effects and skeletons); 10 §4.6 (`effectParameter` created and deleted with its owner).
- **Decision (orchestrator ruling, C31-R1-06):** `element.duplicate` copies the element's whole subtree: mandatory
  parameter rows (clipping masks, particle sprite rows with their sprite drawing element, skeleton bones and skin
  with their bones) and ordinary user children alike, each with a new ID, a unique `_n` name and, for cell-based
  elements, a new bank with verbatim drawing copies (banks shared inside the subtree stay shared between the copies);
  `x-ref: element` references between copied elements follow the copies. An element listed together with one of its
  ancestors is copied once, with that ancestor. A parameter row alone is refused (`arg.invalid`): it never becomes an
  unowned root.
- **Question:** confirm that ordinary children are duplicated with their parent (04 §8.2 is silent on children).

## SI-095 — columnate: total frames versus "expose last" (found in M3 C3.1 round 1; decided by orchestrator ruling)

- **Sections:** 04 §13.10 (total frames recompute the loops; the last loop is truncated to the requested count;
  "expose last drawing for" the final drawing of the whole cycle).
- **Decision (orchestrator ruling, C31-R1-01):** total frames take precedence. With `totalFrames`, loops =
  ceil(frames ÷ frames-per-loop) (frames-per-loop uses `exposeEach` for every drawing) and the sequence is generated
  far enough to reach the requested count before the last loop is truncated, so a short `exposeLast` never leaves a
  shortfall; `exposeLast` applies only when the requested count ends exactly where the untruncated cycle ends. A
  single pass (`loopMode: none`) is never extended: a larger `totalFrames` is refused (`arg.invalid`, the pass length
  stated), a smaller one truncates it.
- **Question:** confirm, or specify how `exposeLast` combines with a truncated cycle.

## SI-096 — per-axis position channels, D-5 (raised in the M3 plan; unresolved, spec owner)

- **Sections:** 05 §1.6, §9, §11.4; 10 §4.12.
- **Decision (orchestrator ruling, C3.2):** build to 05 as it stands: `position` is a motion path with TCB points,
  `position.x/y/z` are projections, not stored. M6 C6.2 is the second owner.
- **Migration if the amendment is adopted:** a format step (versioned manifest, a fixture folder under
  `crates/persist/tests/fixtures/migrations/`) rewrites each `position` channel into `position.x`, `.y`, `.z` 1-D channels.
  Each keyframe becomes one key per axis at the same local frame, with an ID derived deterministically from the point's;
  control points and non-linear velocity are baked into sampled per-axis keys at each frame of the affected segment
  (TCB parameters have no per-axis form, so a segment with non-default TCB is baked too); `constantSegment` and
  `lockDepth` map to `constantSegment` per axis; `meta`/`ext` move to the `x` channel. `velocity` keys are dropped once baked.
- **IPC types the amendment would break (not frozen; repeated in the C3.2 handoff):** `anim.path.get/.set/.point.*`,
  `anim.path.lockDepth.set`, the `position.*` projection form of `anim.function.*`, `NodeEval.animated.velocity`.
- **Question:** D-5 itself.

## SI-097 — E4's bones (found in M3 C3.2; decided by the plan's milestones)

- **Sections:** 11 §14 E4 ("create body-part elements, pegs and bones"); plan §4 (C3.2 "E4 numeric"; C6.3 bones, "E4
  interactive"); generator owners (`anim.bone.*`, `anim.skeleton.*`: M6 C6.3).
- **Decision (builder, C3.2):** E4 numeric poses pegs and elements. The bone part of E4 runs with M6 C6.3.
  `anim.evaluate` refuses a bone (`anim.notTransformable`, hint names C6.3).
- **Question:** none.

## SI-098 — `anim.evaluate` frames and frame reporting (found in M3 C3.2; decided by the readiness list)

- **Sections:** 05 §19.1.4 ("fractional only where stated"), §19.3 (`frames?: [int]`).
- **Decision (builder, C3.2; readiness item 10):** `anim.evaluate {frames}` also accepts fractional scene frames, a superset
  of the table. Every other frame parameter is as its table row says. All results report scene frames, including
  `anim.path.get`, `anim.function.get`, `anim.key.list`; `NodeEval.localFrame` is the local frame before the cycle mapping.
- **Question:** confirm the superset.

## SI-099 — Constant Z, constant segments and timing (found in M3 C3.2; decided by 05 §9.3)

- **Sections:** 05 §9.2, §9.3 ("The Z of control points is ignored where Constant Z applies"), §10.5.
- **Decision (builder, C3.2):** the arc length of a locked keyframe segment is measured in its X/Y plane, so control-point Z
  does not change timing there. A control point inside a constant segment is "ignored for timing": its reported passage
  frame is the segment's start frame.
- **Question:** confirm the plane measure.

## SI-100 — visibility, clipped points and frame corners (found in M3 C3.2; decided for agents)

- **Sections:** 05 §2.6, §19.3, §19.4 (the `NodeEval` example gives a peg `bounds` and a visible `screen`; the text below it
  says pegs and cameras report only their origin).
- **Decision (builder, C3.2):** the text wins: pegs and cameras have no `bounds`; their `screen` box is their origin.
  `visible` = in front of the near plane and overlapping the frame; for content nodes also not hidden (itself or an
  ancestor), not an annotation (04 §2.6, final render excludes them by default) and with content at that frame. In
  `anim.projection.get` a clipped point reports `x`, `y` as `null`. In `anim.camera.get`, `frameCornersAtZ0` is `null` when
  the table plane is at or behind the near plane. `bounds` come from the exposed drawing at 1 field = 100 du (02 §3);
  bitmap native-size mapping (05 §1.3) arrives with C3.3's render list.
- **Question:** confirm `visible` for pegs (origin in frame).

## SI-101 — numeric bounds of animation values (found in M3 C3.2; decided by the builder)

- **Sections:** 05 §2.1, §8, §18 (`anim.valueOutOfRange`); C31-R1-10.
- **Decision (builder, C3.2):** beyond the spec's ranges (skew ±89, |scale| ≥ 0.001, FOV 1–179, TCB ±1): positions and pivots
  ±1 000 000 fields, |scale| ≤ 1 000 000, rotation and generic 1-D values ±1e9. All `anim.valueOutOfRange` with limits, so
  finite documents cannot overflow casually; an evaluation that still overflows (a deep chain of large scales) is refused
  with `reason: nonFinite`.
- **Question:** none beyond confirming the limits.

## SI-102 — default FOV and "exactly 12 fields" (found in M3 C3.2; ruled: exact expression)

- **Sections:** 05 §2.7 (2·atan(0.375) ≈ 41.1121°, "exactly fills"), §12.3, §19.3, 10 §4.6 (default 41.1121).
- **Ruling (orchestrator, M3 C3.2 round 1, C32-R1-03; spec-owner confirmation pending):** exact expression; the tables'
  41.1121 is its display rounding; the spec owner may amend the prose to ≈. The stored and schema default is
  2·atan(0.375) in degrees at full double precision, `41.11209043916693`, computed once through the pinned soft-float
  path (`tt_model::defaults::DEFAULT_FOV`, bits checked by `crates/anim/tests/c32_round1.rs`); tables and the property
  panel display it to 4 decimals (`DEFAULT_FOV_DISPLAY`); an explicitly set 41.1121 is stored and read back as 41.1121.
  New cameras, new projects and the M1 sample fixture carry the exact value; schemas, generated IPC and example
  results are regenerated. Files storing 41.1121 stay valid: it is a migratable number, not a format change. (Until
  round 1 the builder kept 41.1121, which filled the frame to about 3e-6 field.)
- **Question:** none; the projection of an explicit 41.1121 is SI-104.

## SI-103 — default curve types (found in M3 C3.2; decided by 05 §10.2)

- **Sections:** 05 §10.2, §19.4 (the `Function` example is a `spline`); 10 §4.12 ("per preference").
- **Decision (builder, C3.2):** a new channel is `interpolation`, its keys eased `linear`, or `easeInOut` when
  `staging.keyframes.linearVelocity` is off. A later `anim.function.curveType.set` to `spline` starts with zero handles,
  which are straight lines. `anim.function.*` on `position.x/y/z` reads keyframes and edits values through the path
  (05 §11.4); key addition, removal and duplication there are refused (`anim.channelUnsupported`, use `anim.path.*`).
- **Question:** none.

## SI-104 — an explicit 41.1121 is not an alias of the default (found in M3 C3.2 round 1; ruled: no alias)

- **Sections:** 05 §2.7, §12.3, §19.1.6; SI-102's ruling; the round-1 reviewer's `c32_r1_default_frame`, which projects
  a camera at the tables' 41.1121 and requires 12 fields within 1e-6.
- **Decision (builder, C3.2 round 1):** the ruling asks both that an explicitly set 41.1121 stays 41.1121 and that the
  reviewer's oracle, which projects exactly that value, passes unchanged. A double at 41.1121 is 9.6e-6° wider than
  the exact default, 3.0e-6 field at distance 16, so projecting it as itself cannot meet the oracle. The projection
  therefore resolves the one value 41.1121, the spec's own written default, to the exact expression
  (`tt_anim::camera::projection_fov`); the stored `fov` and the reported `fov` and `effectiveFov` keep 41.1121, and
  every other value, 41.11211 included, projects as itself. A user who types the tables' default gets the default frame.
- **Ruling (orchestrator, 2026-11-09, C32-R2-01):** no alias; the reported value is the projected value. An explicit
  41.1121 is stored, reported and projected as itself (about 12.0000031 fields at distance 16); only the default
  camera, which carries the exact `DEFAULT_FOV`, spans exactly 12 fields. Round 2 removed
  `tt_anim::camera::projection_fov`; `effectiveFov` and every projection path use the same number. The reviewer amended
  `c32_r1_default_frame` to project `DEFAULT_FOV` and added `explicit_display_fov_is_not_aliased`.
- **Question:** none. (The round-1 builder decision above is superseded.)

## SI-105 — bitmap placement and native size (found in M3 C3.3; decided by 10 §4.9 and 05 §1.3)

- **Sections:** 10 §4.9 (`transform` maps pixel space, origin top-left, y down, to drawing space), 05 §1.3 (native size:
  one image pixel per output pixel through the default camera, 12 ÷ camera width fields per pixel), 06 §6.8.
- **Decision (builder, C3.3):** the renderer and hit test honour any stored transform; *native size* is
  `[s, 0, 0, −s, tx, ty]` with `s = 1200 / cameraWidth` du per pixel (the y flip keeps the image upright; 100 du per
  field unchanged). Importers (M10) write that placement. The M1 fixture's sample node `[1, 0, 0, 1, −960, 540]` is
  schema sample data: read by 10 §4.9 it lies above the frame, upside down (the compositor reports it `outOfFrame`).
  Fully transparent pixels are not hit. `c33_bitmap` proves the pixel-for-pixel mapping and that bounds, render and hit
  test agree.
- **Question:** none.

## SI-106 — composite order with roles (found in M3 C3.3; decided by the builder)

- **Sections:** 05 §2.8 (depth sort, Timeline tie-break), 04 §6.1 (foreground/background composite in front of/behind
  all normal elements; background auto-extends), 04 §9.1, 10 §4.3 (tree children top to bottom as displayed).
- **Decision (builder, C3.3; depth ties by ruling C33-R1-01):** order = role tier (background; normal and envelope;
  foreground), then world Z of the origin (smaller first), then the Timeline order: back to front is the displayed rows
  bottom to top (index 0 of a level is the front; a parent's row is above its children, so it is in front of them at
  equal depth). Depths are not rounded: within a tier the nodes are sorted by Z and grouped from the smallest; a group
  takes each following node whose Z is less than 1e-6 field from the group's *first* (smallest-Z) member, and a group
  is ordered by the Timeline alone. Chain rule: a long run of near-equal depths splits where the distance from the
  group's anchor reaches 1e-6, even though each step is smaller (0, 0.6e-6, 1.2e-6 is two groups).
  A background element extends its last exposure to the scene length at render time. Envelope elements draw as normal
  until bones (SI-097).
- **Question:** confirm the role tiers outrank depth.

## SI-107 — `render.frame.run` coverage (found in M3 C3.3; decided by the builder)

- **Sections:** 09 §11.1–§11.4, 11 §7.5, §7.8, 06 §6.10.
- **Decision (builder, C3.3):** compositions `camera` and `element` (`elementIds` through the camera; `drawingId` in
  drawing space at the camera's table-plane scale, colours through the scene's styles); `xsheet` (owner M5 C5.1) and
  `activeView` (owner M4 C4.2) are refused `render.compositionUnavailable` with the owner. **M4 C4.2a:** `activeView`
  with the Drawing view active renders the current drawing through the view's mapping at the view's size times
  `scale`; with another view type active, and for `render.range.run`, it is refused with owner M4 C4.3. Headless renders
  always use the final software rasteriser, so `quality: "draft"` keeps the `render.draftAsFinal` warning. `quality: "draft"` renders as
  final with a `render.draftAsFinal` warning until the interactive renderer (M4 C4.2). `cameraFrame` has no effect on
  compositions that are the camera frame (warning `render.cameraFrameNotApplicable`). `cameraId` is accepted so the
  generic `render_frame` tool's `camera` keeps its meaning; the tool's `output` path writes a file and `sceneColour` is
  `scene`. Overlays are never drawn in final renders. `RenderResult` adds `frame`, `imageToCamera` and `warnings`, and
  returns `renderMs` (ruling C33-R1-06; also in the generic `render_frame` result). Volatile fields (`renderMs`, job
  timestamps, job IDs) are excluded from deterministic byte comparisons; the PNG bytes and their `sha256` are the
  determinism contract. `include`/`exclude` (element refs) are a render-time visibility override on
  `render.frame.run`, `render.range.run`, `inspect.contactSheet.render` and `inspect.frame.describe` (ruling C33-R1-05):
  an included element is drawn although hidden or an annotation, an excluded one is left out with its descendants
  (verdict `excluded`; exclusion wins), and the document is never changed. Known output sizes are checked before any
  evaluation, allocation or encoding: an inline image (a frame or a contact sheet) whose long side or pixel count is
  over the inline limit is `render.inlineTooLarge`, a general resource limit is `limit.exceeded`; the encoded-byte check
  stays after encoding (ruling C33-R1-04). `render.range.run` without `wait` answers `{jobId}` (`job.wait` waits); with
  `wait: true` the caller's request waits for the job off the document thread, bounded by the call's budget and
  cancellable, and answers the manifest with its `jobId`; at the timeout it answers `job.waitTimeout` with the `jobId`,
  and the job runs on (ruling C33-R1-02). Its companion manifest `<scene>_<from>-<to>.manifest.json` is written with the
  frames, only when every frame is published: publication is a transaction (ruling C33-R1-03; ADR-0020).
- **Question:** none.

- **M5 C5.1a:** the `xsheet` composition renders, for `render.frame.run` and `render.range.run`: the drawings the
  scene's drawing and image columns expose at the frame, in Exposure Sheet order (left is back, 04 line 56), columns
  hidden in the Exposure Sheet and annotation columns left out (04 §1.3, §2.6), each drawing in drawing space without
  camera or peg transformation, 1200 drawing units across the output width, centred (the `element` composition's
  table-plane scale). `include`/`exclude` do not apply to it (a `render.optionNotApplied` warning says so: the camera's visibility rules are not the Exposure
  Sheet's).
## SI-108 — contact-sheet layout and labels (found in M3 C3.3; decided by the builder)

- **Sections:** 11 §7.5 `render_contact_sheet`, §15.2 `inspect.contactSheet.render`.
- **Decision (builder, C3.3):** columns default ⌈√n⌉ (at most 64, at most n); cell height by the camera aspect; 4-pixel
  gaps; a 14-pixel label band under each cell with the frame number drawn from built-in 3 × 5 digit bitmaps at 2 × 2
  pixels per dot (no fonts, so the bytes are the same on every OS); white sheet, cells with the scene background; each
  cell is exactly the frame rendered at the cell size. Results add `bytes`, `sha256`, `documentRevision`, `warnings`.
- **Question:** none.

## SI-109 — coordinate-space names (found in M3 C3.3; decided by the builder)

- **Sections:** 11 §5.3, §7.5, §15.2.
- **Decision (builder, C3.3):** `convert` accepts `drawing`, `local`, `parent` (these with `elementId`), `scene` (also
  `world`, `field`), `camera` (fields from the camera centre on the table plane, y up, camera roll applied),
  `cameraNormalized` (0..1 from the frame's top-left), `image` (pixels of a render at the camera size); image and camera
  points go onto the plane Z = `z` (default the table plane). `hitTest` accepts `image`, `camera` and `scene` (table
  plane); `drawing` names no element and is refused (`inspect.spaceUnavailable`, convert to `scene` first); `view` waits
  for views (owner M4 C4.2). Points at or behind the near plane are `inspect.behindCamera`; a singular transform
  (unreachable through the scale and skew limits) would be `inspect.singularTransform`. Inspection frames are integers,
  as the registry rows bind them (`frame?: int`); a fractional frame is a typed `arg.invalid` (C3.3 round 1).
  `inspect.frame.describe` takes the same `include`/`exclude` as `render.frame.run` and describes that render (SI-107).
- **`pointer` (M4 C4.3a round 1):** 11 line 354 gives `pointer` a `space: "camera"` without defining it, and 05 §1.3
  lines 62-71 list "Camera output (render) space" (top-left origin, y down, output pixels) among the coordinate spaces.
  `pointer` uses this issue's `camera` (fields from the camera centre on the table plane, y up, roll applied), the same
  name and meaning as `inspect.coordinates.convert`; output pixels are `image` here. Pointer note item 4 states it.
- **Question:** should `pointer`'s `camera` space mean camera output pixels (05 §1.3's render space) rather than this
  issue's centred fields?

## SI-110 — generic `render_frame` default width (found in M3 C3.3 round 1; decided by ruling)

- **Sections:** 11 §7.5 (`render_frame`), 09 §11.1 item 1 (the generic tool equals the owning command).
- **Decision (ruling, C3.3 round 1):** parity wins: the generic `render_frame` tool maps to `render.frame.run` with
  `composition: "camera"`, and its default width is the owning command's, the camera width; the tool schema says
  "default = the camera width". No product change beyond the schema text.
- **Question:** none.

## SI-111 — a caller-cancelled request has no code in 11 §10 (found in M3 C3.4 round 2; interim, awaiting spec owner)

- **Sections:** 11 §4 (MCP cancellation: no answer to a cancelled request), 11 §10 (error codes), 09 §11.1 item 4
  (`wait: true`).
- **Interim decision (orchestrator ruling, C3.4 round 2):** reuse `command.timeout` with `details.reason: "cancelled"`
  (plus `details.jobId` on waited-job paths). An MCP client gets no answer to a cancelled request, so the code is seen
  only by in-process callers, batch step envelopes and the activity log. The contract is ADR-0020 decision 8.
- **Question:** add a code for a request its caller cancelled to 11 §10, or confirm `command.timeout` with
  `reason: "cancelled"`.

## SI-112 — virtual view creation and view ids (found in M4 C4.1; decided by the builder)

- **Sections:** 11 §7.6 ("the agent can create them with `ui.view.create {type, width, height}` (section 01)"), 01 §12.2
  (`view.*`), spec A.
- **Problem:** `ui.view.create` is named in 11 but exists in neither 01 §12.2 nor spec A; `viewId` has no defined
  value.
- **Decision taken:** the view windows are the four view panels of 01 §5.2 (`cameraView`, `drawingView`, `topView`,
  `sideView`), in attached and headless mode alike, and `viewId` is the panel id; each window can switch its type
  (01 §4). No creation command is added (the registry stays equal to spec A). Owner of any change: M4 C4.2.
- **Question:** confirm, or add `ui.view.create` to 01 §12.2 and spec A with its semantics.

## SI-113 — facts only the shell knows have no command (found in M4 C4.1; decided by the builder)

- **Sections:** 01 §12.1 rule 8, §12.4 (`modal`), §9.1 (description and pointer segments), 11 §6.4, §7.5
  (`inspect_ui`).
- **Problem:** modal state, a gesture in progress, text-field focus, hover description, pointer text, view canvas
  sizes, screens and the rendered UI tree are read by commands but set by nothing in spec A.
- **Decision taken:** the desktop host reports them through a kernel API (`ExecutorHandle::report_shell`), not a
  command; a report changes no document, setting, layout or history, and agents cannot send one (ADR-0021,
  `reviews/M4-design-busy-arbitration.md`).
- **Question:** confirm that these are shell inputs outside the command layer.

## SI-114 — two names for one user-busy state, and the main toolbar's visibility (found in M4 C4.1; decided by the builder)

- **Sections:** 01 §12.4 (`modal`), §12.1 rule 8 (`ui.busy`); 11 §6.4 (`get_state.ui.userBusy`, `ui.modalOpen`);
  01 §5.7 and §7.3 (`interface.mainToolbar.visible`, toolbar configuration per workspace).
- **Decisions taken:** `app.state.get` reports `modal` as 01 defines it (`ui.userBusy` is not added: it is `modal`
  being non-null); agent changes that conflict with a dialog or a gesture wait and fail with `ui.busy`, and
  focus-changing agent `ui` commands under a user dialog fail with `ui.modalOpen` (both codes, each where its section
  says). The main toolbar's visibility follows `interface.mainToolbar.visible` in both directions (`window.toolbar.set
  {toolbarId: "main"}` writes the preference); its items stay per workspace.
- **Question:** confirm, and say whether toolbar visibility is per workspace or global.

## SI-115 — UI conventions awaiting spec amendments where the spec is silent (found in M4 C4.1; defaults taken)

- **Context:** the orchestrator's design review lists conventions that wait for spec-owner approval (reviews/
  M4-C4.1-plan.md §12). Where 01 already requires a behaviour it is built; where it is silent, nothing is invented.
- **Silent in the spec, not built (attach points recorded in the plan §12):** an add-panel control on every tab bar,
  collapsible dock areas, maximise one panel, a panel menu in every header, a message log panel, preferences
  export/import, a shortcut sheet, user-saved resolution presets on the start screen, focus-follows-pointer, tap/hold
  tool keys, bundled alternative keymap sets.
- **Additive members taken now:** `ui.theme.list` items carry `colours` for user themes (the front end needs the
  tokens; 01 §12.2 lists `{themeId, name, builtIn, dark}`).
- **Question:** approve or reject each convention so the owning checkpoint can build it.

## SI-116 — `waitForUserMs` has no command, toggles bound without their state (found in M4 C4.1; decided by the builder)

- **Sections:** 01 §12.1 rule 8, 11 §6.4 (`waitForUserMs`, default 10 000); 01 §8.1 (a binding is a command reference
  with fixed parameters); 01 §8.2 (full screen F11 / Ctrl+Cmd+F toggles).
- **Problems:** no command sets `waitForUserMs`; the toggle commands take an explicit state (`window.fullScreen.set
  {enabled}`, never a toggle; readiness bullet 4), yet a key or a menu item toggles.
- **Decisions taken:** `waitForUserMs` is an executor setting (default 10 000 ms) the host and tests set; a binding or
  menu item that leaves a toggle's state parameter out gets the negation of the current state at dispatch (the kernel
  completes the reference; `window.panel.set {panelId}` shows a hidden or background panel and hides a front one).
- **Question:** add `waitForUserMs` to `agent.policy.defaults.set` or the session grant; confirm the toggle completion.

## SI-117 — preferences other sections use without a key in 01 §7.3 (found in M4 C4.1; decided by the builder)

- **Sections:** 05 §16 (depth-nudge step, peg-only mode), 03 (paint gap closing), 02 (drawing preview), 01 §7.3.
- **Decision taken:** keys in the 01 style: `staging.depthNudgeStep` (number 0.0001–1, default 0.01),
  `staging.pegOnlyMode` (bool, default off), `paint.gapClosing` (enum off/small/medium/large, the kernel key of
  `colour.gap.mode.set`), `drawing.inspectorPreview` (bool, the kernel key of `draw.inspectorPreview.set`).
  `interface.background.timeline`'s "theme default" is the empty string. Motion-recording options (05 §14.2) are
  registered by M6.
- **Conflicts noted:** "Selection always visible" defaults to on in 01 §7.3 and 05 §16, off in 02 §10.7; 01 governs.
- **Question:** add the keys to 01 §7.3 and settle the default of 02 §10.7.

## SI-118 — a splitter drag has no user command (found in M4 C4.1; interim, awaiting the spec owner)

- **Sections:** 01 §5.4 and §5.6 (a workspace stores "sizes" of the dock layout), 01 §12.2 (`window.panel.move
  {size?}`, `workspace.layout.set`), spec A.
- **Problem:** the only user command that carries a dock size is `window.panel.move`, whose `size` applies when a
  panel is docked. Resizing a dock area by dragging its splitter, with every panel staying where it is, has no
  command; `workspace.layout.set` is agent-only in the registry ("agents apply prepared layouts; users arrange panels
  by dragging"). The GUI never mutates state outside a registered command.
- **Interim decision (orchestrator rulings O-3 and O-3a, M4 C4.1 round 1):** at the end of a splitter drag the GUI
  runs the existing user command `window.panel.move` as a same-place call: `{panelId: P, area: <P's present area>,
  relativeTo: P, position: "tab", size}` (a panel tabbed with itself, a call the declaration already admits). The kernel
  leaves the arrangement exactly as it is (no re-insertion, no tab reorder, no front-tab change, no size migrating to
  another group) and applies `size` to P's area; without `size` it changes nothing and emits no `workspace.changed`.
  `relativeTo: P` with any other `position`, or an `area` that is not P's present area, stays an error. No command is
  added; the registry stays equal to spec A. (O-3 first used re-insertion calls, which existed for only 3 of the built-in
  workspaces' side areas; O-3a replaced them so every area behaves the same.)
- **Question:** add a user command for dock area sizes (for example `window.dock.size.set {area, size}`), or make
  `workspace.layout.set` a user command as well.

## SI-119 — no message id for a settings file that could not be saved (found in M4 C4.1 round 1; interim)

- **Sections:** 01 §11 (settings files, `prefs.corrupt`), 01 §12.2 message list.
- **Problem:** 01 §11 names `prefs.corrupt` for a file that cannot be read, but no id for a write that fails (an
  unwritable or full settings folder). Ruling O-12 requires the user to be told once per file per session, with the
  path and the operating system's reason, while the change stays in memory.
- **Interim decision:** `prefs.saveFailed` (severity warning; details `kind`, `path`, `reason`, `message`), also used
  when a per-user folder cannot be created. It has a help entry like every other message id.
- **Question:** add `prefs.saveFailed` (or another id) to 01 §11 and the message list.

## SI-120 — the answer to a request cut off by an engine restart (found in M4 C4.1 round 1; interim)

- **Sections:** 11 §10 (generic codes), 11 P5 (never block), reviews/M4-design-engine-restart.md.
- **Problem:** when the user restarts an engine that stopped answering, a request still in flight on the old engine
  has no specified answer. Its outcome is unknown (the old engine may have applied it, and may still apply it if it
  wakes up, though it is fenced from writing recovery data).
- **Interim decision (ruling O-14):** `command.timeout` with `details.reason: "engineRestarted"`,
  `details.generation` (the generation the request started on) and `details.currentGeneration`, by analogy with the
  caller-cancelled request of SI-111. The window shows it as a status line ("the engine restarted while it ran; check
  the result"), never as applied.
- **Question:** confirm, or define a dedicated code (for example `engine.restarted`) in 11 §10.

## SI-121 — which events a UI tree reflects (found in M4 C4.1 round 2; interim, awaiting the spec owner)

- **Sections:** 11 §7.5 (`inspect_ui`), 01 §12.4, ADR-0021 decision 5.
- **Problem:** 11 §7.5 defines `inspect_ui` as returning the rendered UI tree, but not which engine events the tree
  reflects, nor what happens when the front end has not rendered the latest events yet. An agent that changes state
  and then inspects the GUI cannot tell whether the tree shows its change.
- **Interim decision (round 2 brief; C41-R2-07):** two additive result fields. `inspect.ui.tree` answers
  `renderedSeq`: the engine event number the accepted GUI tree vouches for, `null` when it is not vouched for (a
  window has not reported, or reported without a number) or is the headless virtual tree. `inspect_ui` waits up to
  2 s for the front end to render the events before the call; if it has not, it answers the last tree with
  `stale: true` (never an error). In the desktop host every window counts: the main window, each float the host
  opened, each window that reported anything.
- **Question:** confirm both fields (names, `null`, the 2 s wait) for 11 §7.5, or specify another way to tell an agent
  which events a tree reflects.

## SI-122 — one ladder for step-wise zooming (found in M4 C4.2 planning; interim, rulings D-10 and D-15)

- **Sections:** 02 §4.3 (zoom in / out "in steps (recommended ×2 per step, range 1/16× to 16×)"), 01 §6.5 and 01 §12.2
  `view.zoom.set` (a table from 6.25 % to 6400 %: 6.25, 12.5, 25, 33.3, 50, 66.7, 100, 150, 200, 300, 400, 600, 800,
  1200, 1600, 3200, 6400 %), 02 §7.5 (Zoom tool), 02 §13.3 (Zoom: "`view.*` commands").
- **Problem:** the two sections give two step ladders for the same user intention (zoom in or out one step), and the
  implementation now uses both:
  - **the mouse wheel** in the Drawing view steps along 02 §4.3's ladder (powers of two between 1/16 and 16; ruling
    D-10), sending `view.zoom.set {zoom: <next power of two>, anchor}`;
  - **a Zoom-tool click** (alternate: out) and the **stepping commands and keys** (`view.zoom.set {steps: ±1}`,
    Primary+= / Primary+-) step along 01 §6.5's table (the review's permanent test `zoom_click` requires the click to
    send table steps; ruling D-15);
  - **a Zoom-tool marquee** fits its rectangle exactly (no ladder), and `view.zoom.set {zoom}` accepts any value in
    6.25 %-6400 %.
- **Interim decision:** as above (D-10, D-15); no code change until the spec owner answers.
- **Question:** one ladder for all step-wise zooming (wheel, Zoom-tool click, zoom keys and `view.zoom.set {steps}`):
  02 §4.3's or 01 §6.5's?

## SI-123 — a rotate-view navigation tool (found in M4 C4.2 planning; interim, ruling D-10)

- **Sections:** 01 §6.5 ("Rotate view", "Pan"), 02 §5.1 and the `tool.active.set` enum (`zoom`, `grabber` only).
- **Problem:** 01 names a rotate-view tool that 02 and the tool enum do not have.
- **Interim decision:** no new `tool.active.set` value; view rotation only through `view.rotation.set` (and its key
  bindings); the pan tool is `grabber`.
- **Question:** add a rotate-view tool to 02 §5.1 and the enum, or drop it from 01 §6.5.

## SI-124 — `tool.*.select` in 11 §7.6 (found in M4 C4.2 planning; interim, ruling D-10)

- **Sections:** 11 §7.6 (line 359), 02 §13.2, the registry (`tool.active.set`, `tool.group.select`).
- **Problem:** 11 §7.6 refers to `tool.*.select` commands that the registry does not declare.
- **Interim decision:** `tool.active.set` (and `tool.group.select` for a group) are the commands `pointer {tool}` and the
  rail use.
- **Question:** correct 11 §7.6 to the registry's names.

## SI-125 — `pointer` spaces and tilt against 02 §13.3 (found in M4 C4.2 planning; interim, ruling D-10)

- **Sections:** 11 tool `pointer` (line 354: `space` view, drawing, scene or camera; `tiltX`, `tiltY`), 02 §13.3
  (samples in view pixels, mapped with the view mapping at the press; no tilt).
- **Problem:** `pointer` accepts coordinates in other spaces, and tilt, which the gesture-equivalence definition does
  not mention.
- **Interim decision:** samples given in `drawing` space are converted to view pixels with the view mapping at the press
  and then handled as view samples (one path); `scene` and `camera` space in the Drawing view are refused
  (`arg.invalid`); tilt is carried by the input-source abstraction and recorded, and changes no stroke (no tool option
  of 02 §6 to §7 uses it). In a Camera view (C4.3a): `drawing` points go through the current element's plane, `camera`
  points (SI-109: fields from the camera centre) through the camera's output pixels, and `scene` points are table-plane
  points (Z = 0) projected through the camera; each becomes a view sample, as above.
- **Question:** specify the spaces and tilt in 02 §13.3, or restrict `pointer`.

## SI-126 — the static light-table panel before the Exposure Sheet exists (found in M4 C4.2 planning; interim)

- **Sections:** 02 §10.4 (the panel "inside the Exposure Sheet area"), SI-085 (two storage models), plan M5 (the
  Exposure Sheet).
- **Problem:** C4.2 has no Exposure Sheet to hold the static light-table panel.
- **Interim decision:** static light-table entries are edited through the `drawAid.staticLightTable.*` commands and a
  section of the Drawing view's aid controls; the panel moves into the Exposure Sheet in M5. Storage follows 02 §12.3
  (scene scope) pending SI-085.
- **Question:** confirm, together with SI-085.

## SI-127 — Drawing-view UI conventions the spec does not state (found in M4 C4.2 planning; interim)

- **Sections:** 01 §5.1 to §5.7, 02 §5.1, 02 §10, SI-115.
- **Problem:** the spec does not state the tool palette's placement and order, a Drawing-view toolbar, the place of the
  aid controls beyond the toolbar items, or cursor shapes beyond the polyline cues.
- **Interim decision (the orchestrator's conventions for M4 to M7):** the tool palette is the left vertical rail in
  02 §5.1 group order, one button per group showing the last-used tool; view toolbars inside their view (the Drawing
  view's holds navigation and the aids); workspace toolbars at the top; tool options in the Properties panel; system
  cursors plus a crosshair for the drawing tools.
- **Question:** confirm or specify, together with SI-115.

## SI-128 — view state persistence and the agent-view preference (found in M4 C4.2; interim)

- **Sections:** 01 §6.5 ("remembered per view type"), 02 §12.3 (no row for view transforms), 11 §6.4 ("Let the agent
  move my view": agent `ui` commands affect the user's visible views or only virtual views owned by the agent session),
  11 §7.6 (`ui.view.create`, not in the registry).
- **Problem:** whether view transforms persist across sessions is not stated; with the preference off, agent view
  changes should go to session-owned virtual views, which no registered command creates.
- **Interim decision:** view transforms are session state (not persisted; the canvas size comes from the host each
  launch). With `letAgentMoveView` off, an agent's `view.*` change refuses with `permission.denied`,
  `details.preference: "letAgentMoveView"`.
- **Question:** persist view transforms (in which scope), and register `ui.view.create` for agent-owned virtual views.

## SI-129 — owner of the gestures of tools outside C4.2's scope (found in M4 C4.2; interim)

- **Sections:** 02 §7.1.2 (Contour Editor), §7.4.x (Perspective, Reposition All Drawings), §7.6 (Text), 03 §8 (Edit
  Texture), 02 §7.2 (the invisible Stroke tool), plan line 171 (C4.2's tools: brush, pencil, select, eraser, paint,
  shapes).
- **Problem:** these tools can be made active (`tool.active.set`), but their gestures are not in C4.2's scope and no
  checkpoint names them.
- **Interim decision:** their gestures answer `command.notImplemented`; their structured commands already work. Owners
  (C4.3 plan answer 5): Edit Texture, M7 C7.1 (its row names the edit-texture tool); the Contour Editor, Perspective,
  Reposition All Drawings and Text are named by no milestone row: no owner, listed in M4's merge note §3 for the spec
  owner to assign, and their refusals say so. Built in C4.2a after all: the invisible Stroke tool, whose gesture is the Brush's with
  `kind: "invisible"` (02 §13.3's table), so it needs nothing beyond the Brush gesture.
- **Question:** the owner checkpoint of these gestures.

## SI-130 — the `pointer` tool's event cap (found in M4 C4.2; interim)

- **Sections:** 11 §6.5 (session limits: batches of 1,000 steps, inline payloads), 11 §7.6 (`pointer`).
- **Problem:** no limit is stated for the number of events in one `pointer` call; a stroke can hold thousands of samples.
- **Interim decision:** at most 10,000 events per call; more refuse with `limit.exceeded`, `details.limit:
  "pointerEvents"`. Coordinates must be finite and within ±10,000,000 view pixels (`arg.invalid`).
- **Question:** confirm the cap or define it in 11 §6.5.

## SI-131 — Drawing-tool details the spec leaves open (found in M4 C4.2a; interim; narrowed after review round 1)

- **Sections:** 02 §5.2, §6.1, §7.1.1 lines 428-432, §7.2.5, §7.3.4, §7.6.1, §7.7, §10.4, §12.3 lines 1111-1118,
  §13.2, §13.3; 01 §8.2; 11 §7.6; ruling D-10 (SI-122).
- **Problem:** building the tools, the gesture mapping and the aids needs a few values the spec leaves open. Where the
  spec answers, it is followed and cited; only the remainder is listed.
- **Interim decisions (the conservative choice in each case, ruling D-10):**
  1. A press and release whose samples stay within 3 view pixels of the press is a click (Select, Paint, Paint
     Unpainted, Zoom, Polyline anchors); a longer drag is a drag. (The spec names clicks and drags, not the threshold.)
  2. The Select tool's drawing-pivot handle is a 6-view-pixel radius around the pivot; a drag that starts on it moves
     the pivot (`draw.pivot.set`), checked before a drag on the selection (`draw.transform.apply`) and the marquee.
  3. The modifier roles are 02 §7.1.1's and §5.2's (constrain, alternate, temporary select); open are only (a) their
     keys, taken as Shift, Alt and Ctrl or Meta, held at the press, and (b) whether a constrain click adds or toggles
     (§7.1.1 line 431 allows either): it adds (`mode: "add"`).
  4. When Draw on Top Layer and Draw Behind are both on, the gesture's command gets `layer: "top"`.
  5. *Withdrawn* (C42A-R1-03): the Text panel's ranges are 02 §7.6.1's (margins 0-1000, indent and line spacing
     -99-1000) and are enforced.
  6. The scopes and default pens are 02 §12.3 (lines 1111-1118) and §7.7; open is only the fallback when a project
     lacks `Pen 3` or `Eraser 2`: the family's first pen.
  7. Tool keys: one single key per tool group in the drawing context (`S`, `B`, `F`, `E`, `Z`, `T`; 01 §8.2 leaves the
     letters to design work); a key on the active group advances within it (02 §5.1).
  8. *Withdrawn* (C42A-R1-23, ruling D-11): the Dropper sends `colour.pick` then `colour.current.set` (02 §13.3 line
     1217); `colour.current.set` is implemented.
  9. Static light-table entries are scene scope in 02 §12.3; open are only (a) the entry id `lt<n>`, unique within its
     scene, and the cap of 256 entries per scene (`limit.exceeded`, `details.limit: "staticLightTableEntries"`), and
     (b) where they are kept until the Exposure Sheet: the session's per-scene light table (SI-085; the project's
     session state with M5 C5.2).
  10. Ending a Polyline is 02 §7.2.5's (double click, a click on the first point); open is only `pointer`'s call
      boundary: a call's last gesture still pressed at its end is discarded (D-7c), and a Polyline's clicks within one
      call are one gesture, committed at the call's end if nothing ended them earlier.
  11. The wheel and the Zoom tool follow D-10 (SI-122): the wheel steps along the 02 §4.3 ladder; open is only the
      wheel's sign, taken from the pointer-event convention (a negative `wheelDelta` zooms in). The Zoom-tool click
      sends table `steps` (the review's permanent test `part_d_equivalence::zoom_click`); a Zoom marquee fits its
      rectangle exactly (02 §7.5 line 658). See SI-122 for the open ladder question.
- **Question:** confirm each, or state the values in 02 and 11.

## SI-132 — host-only view announcements and the headless screenshot's targets (found in M4 C4.2a; interim)

- **Sections:** 01 §12.2 (`view.*`), spec A (no view event; 796 entries), 11 tool `screenshot` (line 335), 11 §15.2
  `inspect.screenshot` (`target?: string = "window"`), ADR-0021 (host notifications as `shell.*` events).
- **Problem:** (a) the canvas must follow every view change, but spec A has no view event and the registry cannot grow;
  (b) headless there is no rendered chrome, so a screenshot of a panel, a dialog or the window chrome has nothing to
  capture.
- **Interim decisions:** (a) every view change announces the host-only event `shell.view` (`viewId`, type, size,
  transform and both matrices), not delivered to agents, who read `view.list`, `view.transform.get` and
  `draw.viewMapping.get`; (b) headless, `inspect.screenshot` captures view windows only (`window` = the active Drawing
  view, else `drawingView`; `drawing`; a view id); another panel or `dialogs` refuses `view.notFound`; the Camera view
  type answers `command.notImplemented` (M4 C4.3). Attached captures (C4.2b, D-6) take every target.
- **Question:** add a view event to spec A, or confirm `shell.view`; state the headless targets in 11 §15.2.

## SI-133 — a view-space rectangle in a rotated view (found in M4 C4.2a round 3; interim)

- **Sections:** 02 §13.1 item 5 (the common addressing parameters: `space: "view"` points), the rectangle parameters
  of `draw.selection.set`, `draw.pointSelection.set` and `draw.cut.apply` (`{x, y, width, height}`, axis-aligned in
  drawing space), 03 §16.2 (`colour.paint.apply {rect}`).
- **Problem:** a rectangle given in view pixels of a rotated view is a rotated rectangle in drawing space, which the
  axis-aligned parameter cannot express; the spec does not say what happens.
- **Interim decision (the conservative choice):** refused with `arg.invalid` ("a rectangle cannot be given in a rotated
  view; give a polygon"); without rotation it converts exactly. The colour commands, whose rectangle becomes a polygon
  internally, convert its four corners.
- **Question:** convert a view-space rectangle to a polygon (where the command takes one), or refuse it?


## SI-134 — the hit tolerance of a point selection (found in M4 C4.2a round 4; interim, ruling D-10)

- **Sections:** 02 §7.1 (a click selects "the front-most object under the pointer"), 02 §13.1 item 5 (hit tolerance is a
  view-dependent tolerance, through the given view's zoom or 100 %), 02 §13.2 line 1313 (`draw.hitTest.get`:
  `tolerance: number = 3 (view px)`; the only numeric hit tolerance in the spec).
- **Problem:** the spec does not say whether `draw.selection.set {by: point}` has a hit tolerance, nor which.
- **Interim decision:** a point selection takes the front-most object within 3 view pixels of the point (the
  `draw.hitTest.get` default), through the given view's zoom or 100 % without a view; the Select gesture states the view
  when the zoom is not 100 % (ruling D-16).
- **Alternative:** an exact hit (no tolerance), as before C4.2a round 2.
- **Question:** does a point selection have a hit tolerance, and which?

## SI-135 — an agent gesture interrupted by the user in attached mode (found in M4 C4.2b; interim)

- **Sections:** 11 §6.4 (coexistence: the user has priority; `waitForUserMs`, `ui.busy`), 11 §7.6 (`pointer` through the
  real input path).
- **Problem:** the spec says the user has priority but not what an agent's `pointer` call answers when the user presses
  while the agent's gesture is being played in the window.
- **Interim decision:** the agent's gesture is discarded before any command, and its call answers `ui.busy` with
  `details: {reason: "userInput", viewId}`; nothing is committed.
- **Question:** confirm the code and details, or name another.

## SI-136 — how long the product measures each canvas back end (found in M4 C4.2b; interim)

- **Sections:** ADR-0007 canvas rule set, step 1 ("both back ends are measured at first launch and after a GPU, driver or
  webview version change"); step 0 defines a cell by the C0.3 spike's 10 s pan/zoom.
- **Problem:** the product measurement's duration and scheduling are not stated; 10 s on each of six cells would hold
  the GPU for a minute at first launch.
- **Interim decision:** 2 s per cell on an offscreen canvas, after the first launch and after each version change; until
  a result exists the canvas runs WebGL2; an inconclusive cell is measured again on the next change. Each cell's timed
  frames follow one untimed warm-up frame (the first use of freshly uploaded buffers), and a timed frame over 500 ms
  ends the cell, missed at that rate, so a software adapter is not held for the whole cell.
- **Question:** confirm, or state the duration.

## SI-137 — interactive tessellation tolerance, zoom buckets and the resident geometry budget (found in M4 C4.2b; interim)

- **Sections:** 06 §6.9 (caps for bitmaps: `displayBitmapMaxSize`; overlay buffering), 06 §6.10 (the interactive renderer
  is a preview, not bound by determinism), 01 §6.5 (the zoom table).
- **Problem:** the spec gives no flattening tolerance for the interactive canvas, no geometry memory budget, and no rule
  for fills the canvas cannot yet show exactly.
- **Interim decision:** curves are flattened to 0.25 view pixels at the top of the zoom bucket (buckets are the powers of
  two of the zoom table), and crossing a bucket reloads the visible drawings; the resident set is the Drawing view's
  composition (a drawing leaving it is dropped and reloaded when it returns), so no byte cap or off-screen eviction is
  needed for this view (`display.cacheMemoryPercent` bounds nothing here yet); a texture-filled zone and a bitmap node
  are drawn with their image's mean colour until bitmap pixels are transported (M7 C7.1b: a texture fill's are,
  `docs/canvas-format.md` §4.5 and §23; a bitmap node and a skin's texture fill keep the mean colour), and `display.smoothBitmaps` and
  `display.bitmapPreviewMaxSize` act from then on (exported pixels come only from the final renderer).
- **Question:** confirm or state these values.

## SI-138 — the appearance of the Drawing view's overlay (found in M4 C4.2b; interim)

- **Sections:** 02 §4.2 (layer 9: the overlay), 02 §7.1 to §7.5 (what each tool shows), SI-127 (UI conventions).
- **Problem:** colours, widths and handle sizes of the selection outline, handles, marquee, lasso, gesture ink and
  cursor ghosts are not specified.
- **Interim decision:** the theme's accent colour for selection and marquee (1 view pixel, constant across zoom),
  8-pixel square handles, gesture ink in the current colour and pen thickness at the current zoom, a dashed outline for
  the lasso.
- **Question:** confirm or specify.

## SI-139 — how the Drawing view shows onion skin, light tables and shade (found in M4 C4.2b; interim)

- **Sections:** 02 §4.2 (canvas layers 3 to 7), 02 §10.2 (onion skin: "dimmed or tinted", "lighter", recommended opacity
  50/30/15 %, outline only), 02 §10.3 (auto light table: "all elements as they are layered at the current frame",
  "washed out" when shade is on), 02 §10.4 (static light table, shade).
- **Problem:** the spec does not say how a tint is applied, how much "washed out" is, where another element's drawing
  sits in the Drawing view's drawing space, nor how an outline-only drawing is drawn.
- **Interim decision:**
  - A tint replaces each pixel's colour with the tint colour and keeps its coverage.
  - Transparency multiplies coverage by 50/30/15 % for distances 1/2/3; without it, onion drawings are opaque.
  - Shade draws a drawing at 40 % opacity over the layers below.
  - The auto light table shows the other elements' drawings exposed at the current frame in their own drawing space
    (identity placement, the Drawing view having no camera), back to front in the final renderer's order for equal
    depths (the Timeline's bottom row first), leaving out elements hidden in the Exposure Sheet.
  - Outline only draws brush outlines and pencil centre lines one view pixel wide in the drawing's colours (or the
    tint).
- **Question:** confirm or specify.

## SI-140 — where the canvas back-end choice and its measurement live (found in M4 C4.2b; interim)

- **Sections:** ADR-0007 canvas rule set step 1 (both back ends measured at first launch and after a GPU, driver or
  webview change; "the user can override the choice in preferences"), 01 §7.2-§7.3 (the preference catalogue: no such
  key), ADR-0021 decision 13 and ruling D-7d (persisted settings go through the settings files' rules).
- **Problem:** the rule set requires a persisted measurement and a user override, but the catalogue has no key for
  either.
- **Interim decision:** two Display keys in the catalogue: `display.canvasBackend` (`auto` | `webgpu` | `webgl2`,
  default `auto`, applies at the next launch: the user override) and `display.canvasBackendMeasured` (an object of
  strings: the machine fingerprint (GPU adapter, WebGL renderer, webview), the selected back end and the measured
  cells), written by the canvas after a measurement and read at its next start. The launch flag `--canvas-backend`
  overrides both (measurements).
- **Question:** add the keys to 01 §7.3, or name another home for the choice.

## SI-141 — Drawing view feedback and window-routing details the spec leaves open (found in M4 C4.2b round 1; interim)

- **Sections:** 02 §4.2 (layer 9: selection outline and handles), §7.1.1 (the Select tool's box, handles, rotation
  "just outside a corner", the resize pointer "in 15° steps", the undo labels), §13.5 (`draw.transform.apply` and its
  label), 11 §7.6 (`pointer`), 11 §10 (`ui.viewNotFound`), rulings D-7a and D-4, plan §5 (gesture equivalence through
  the real window).
- **Problem:** building the selection overlay and its handles, answering routed agent gestures whose window goes away,
  playing agent gestures in a window, and exposing what the window collected need values the spec does not give.
- **Interim decisions (frame-loop note §7; conservative choices, ruling D-10):**
  1. A selected object's outline is its bounds box (02 §4.2 names a "selection outline" without its shape); the
     selection's bounding box and handles are 02 §7.1.1's.
  2. A handle is hit within 6 view pixels of its centre, the drawing pivot's radius (SI-131 item 2); the pivot is
     tested first, then corners, sides, the rotation zone, the box's inside.
  3. "Just outside a corner" is outside the box and within 18 view pixels (three hit radii) of a corner.
  4. A corner scales about the opposite corner and a side about the opposite side; rotation turns about the box's
     centre (02 §8 line 828's pivot); the constrain modifier gives a corner the factor of larger magnitude on both
     axes; a factor below 0.001 in magnitude is refused (`arg.invalid`, nothing committed).
  5. The resize pointer is the platform's cursor of the nearest of eight directions: no platform offers a 15° set.
  6. Undo labels (C42B-R2-04). A tool's gesture commits under the label 02 §7 gives that tool, and the Select tool's
     drags under 02 §7.1.1's "Move Object", "Copy Object", "Scale Object" and "Rotate Object". 02 §13.5 gives
     `draw.transform.apply` "Move/Scale/Rotate Object"; it is read as naming the operation the call performs: a call
     with one operation (translate, scale or rotate alone, or `copy`) carries that operation's label, the same as the
     gesture; a call combining operations, or carrying `skew` or `matrix`, carries "Move/Scale/Rotate Object". The
     shape commands carry their tools' labels ("Rectangle Tool", "Ellipse Tool", "Line Tool", "Polyline Tool") and
     `draw.cut.apply` with `rect` carries "Scissor Tool", with `polygon` "Cutter Tool". A gesture whose tool reuses
     another tool's command commits under the acting tool's label (02 §5.2, §7; C42B-R3-20): the Scissor's free-form
     cut (alternate) runs the polygon cut and commits as "Scissor Tool"; the temporary Select is the Select tool; the
     pen's eraser end is the Eraser; the temporary Dropper commits no step. The reading of §13.5 is confirmed by
     ruling D-20 (C4.2b round 3); a combined call's "Move/Scale/Rotate Object" stays the interim. Question: the label
     of a combined `draw.transform.apply` call, or one with `skew` or `matrix`.
  7. A routed agent gesture whose window is destroyed or reloaded, or whose canvas reports `rect: null`, answers
     `ui.viewNotFound` with `details: {reason: "windowClosed", viewId}` at once, nothing committed (D-7a).
  8. An agent gesture is played in the window at no fewer than 16 events per frame and over at most 120 frames (about
     two seconds at 60 Hz), so its simulated time is never waited for (P3).
  9. The window keeps a record of its last committed gesture (tool, view, pointer kind, the events as committed with
     their pressure, tilt, time and modifiers, the commands produced, the answer) in the canvas's UI-tree value, which
     `inspect_ui` serves; the events are kept whole up to 4,096 and the record says how many there were (plan §5's
     equivalence through the real window needs what the window collected; a longer gesture is recorded by its count
     and its commands by id, without their parameters, which carry every sample). Who reads it (ruling D-19):
     `inspect_ui` serves the samples (positions, pressure, tilt, timing, modifiers, the commands' parameters) only to
     a session holding `input`; with `read` alone the record is its summary (origin, tool, view, pointer kind, count,
     answer, command ids).
  10. A multi-click gesture left open (a Polyline between its clicks) is the user's gesture in progress: the window
      keeps reporting the modal state, so agent writes wait and answer `ui.busy` for as long as it stays open, as with
       a dialog left open (11 §6.4; accepted in C4.2b round 2). No timeout closes it. A double click, Enter or a click
      on the first anchor ends and commits it; Escape, another tool, the window losing focus or the view going away
      discards it (no pointer capture is held between clicks, so a lost capture between clicks changes nothing). Each
      ending ends the modal state. A press within 500 ms and 8 view pixels of the double click that ended it (a triple
      click) continues that double click and opens nothing: a pointer press carries no click count, so the window
      counts for itself. Question: should an open multi-click gesture time out, and after how long?
- **Question:** confirm each, or state the values in 02 and 11.

## SI-142 — which view an `activeView` render used (found in M4 C4.2b round 3; interim)

- **Sections:** 09 §11.4 (`RenderResult`), 11 §7.5 (`render`, `screenshot`), A (`render.frame.run`), 01 §4 (the
  active view), the views note §1.
- **Problem:** `render.frame.run {composition: "activeView"}` renders the active view, which is the view last
  activated while shown, else the central view; focus alone does not move it (a float's window taking the focus
  moves `focusedPanel` only). Its result (09 §11.4's `RenderResult`, with 11 §7.5's additions) has no member naming
  the view, so an agent working with floats cannot tell from the result which view was drawn. `inspect.screenshot`
  already answers its `viewId`.
- **Interim decision:** the result shape is unchanged. An agent that needs to know reads `app.state.get` (its
  `activeView`) and renders in one batch, which runs both against the same state; or it activates the view it means
  first (`view.active.set`), as the e2e does. A press in a view window activates that view (C4.3 plan answer 4): through
  `view.active.set` with the user's origin, UI state, no undo step; the same press acts as the tool's press.
- **Question:** should `RenderResult` name the view for an `activeView` render (for example `viewId`), and should a
  click into a view window activate it (01 §12's GUI column for `view.active.set`)?

## SI-143 — two commands for a view window's type (found in M4 C4.3; interim)

- **Sections:** 01 §12.2 (`view.type.set`), 05 §19.3 line 1231 (`anim.view.type.set`), 05 §3.1 lines 300-309.
- **Problem:** both commands switch a view window between Drawing, Camera, Top and Side: one state, two commands.
- **Interim decision (ruling, C4.3 plan answer 2):** `view.type.set` is the command C4.1-C4.3 implement and the GUI
  binds; `anim.view.type.set`, `anim.view.slot.select` and `anim.view.get` stay declared without a handler, owner M6.
- **Question:** which command is canonical; should `anim.view.type.set` be an alias of `view.type.set` or be removed?

## SI-144 — the undo labels of scene-tool drags and `anim.transform.set` (found in M4 C4.3; interim)

- **Sections:** 05 §17 line 1135 ("Undo labels name the operation and the object kind (e.g. move peg, rotate bone,
  change tension, add keyframe); wording is a UX-writing task"), §5.0-§5.2, §19.3 (`anim.transform.set`).
- **Problem:** no literal labels are given, and `anim.transform.set` carried the fixed label "Transform".
- **Interim decision:** the operation from the changed group (`Move` for position, `Rotate`, `Scale`, `Skew`, `Move
  Pivot` for a pivot; `Transform` for several groups), then the node kind (`Element`, `Peg`, `Camera`, `Skeleton`),
  plural for several nodes of one kind, `Nodes` for several kinds: "Move Element", "Rotate Peg", "Scale Elements",
  "Transform Nodes". A scene-tool drag and the command sent directly with the same parameters carry the same label.
- **Question:** confirm the wording, or give the labels.

## SI-145 — the Camera view's plane mapping, the near plane and the tolerance (found in M4 C4.3; interim)

- **Sections:** 05 §2.6 lines 234-252 (projection, rigid camera, near plane 0.1 field), §3.2, 06 §6.9-§6.10, ADR-0006
  decision 7, ADR-0007.
- **Problem:** the spec does not say how the interactive view maps a drawing's plane (a homography in general), what it
  does with a plane crossing the near plane, or how finely it flattens a drawing shown at several scales.
- **Interim decision:** the Camera view uses the final renderer's own plane mapping (`render_list::plane_to_pixel`, the
  affine map through three projected points of the plane: exact for planes facing the camera, the renderer's
  approximation otherwise), so no homography exists; a plane is drawn exactly when that mapping exists (its reference
  points in front of the near plane), in renders and in the view alike. Curves are flattened in drawing units to the
  view tolerance divided by the largest singular value of the full matrix (C42B-R1-01's rule); a drawing shown by
  several occurrences is resident once, at the zoom bucket of its largest occurrence. A drawing tool's gesture, and a
  point-taking command's Camera-view points, on an element whose plane has no mapping refuse `inspect.behindCamera`
  and create nothing; availability gives the same refusal (C4.3a round 1, C43A-R1-03). Scene points keep SI-146's rule,
  which is defined there.
- **Question:** should either consumer use the true projection for rotated planes, and how should a plane crossing the
  near plane be clipped?

## SI-146 — what a scene-space point addressed to a drawing means (found in M4 C4.3; interim)

- **Sections:** 02 §13.1 item 5 lines 1151-1155 (`space: drawing|scene|view; view?; frame?`), 05 lines 40-60 (scene
  space is three-dimensional), 11 §5.3.
- **Problem:** a drawing command's point in scene space has two coordinates; the scene is three-dimensional.
- **Interim decision:** the point of the addressed element's plane whose scene X and Y are the given ones, through the
  element's world matrix at the frame (the command's `frame`, else the current frame); the Drawing view's existing
  scene space (the current element's transform at the current frame) is the same rule.
- **Which element (C4.3a round 1, C43A-R1-02):** the element is resolved before any conversion, from the call's own
  target (02 §13.1 item 4, the C4.2a ruling's order): with `drawingId`, the element showing that drawing (the
  call's `elementId` if it shows it, else the current element if it does, else the first element of the drawing's
  bank in canonical order); else with a qualified object id (`<drawingId>/<objectId>`), the same for that drawing;
  else `elementId`; else the current element. The frame is the call's `frame`, else the current frame. The same
  element and frame give a Camera view's view-space points (the element's plane through the camera, both at that
  frame: the view as it shows that frame) and the view-pixel tolerances.
- **Question:** confirm, or define the plane or depth a scene point means, and which element a `drawingId` shared by a
  clone group means.

## SI-147 — a Camera view without a current camera (found in M4 C4.3; interim)

- **Sections:** 05 §3.2, §12 (cameras), 09 (`render.noCamera`).
- **Problem:** a scene may have no camera; the Camera view shows "through the current camera".
- **Interim decision:** the Camera view answers no occurrences, the background and the grid, `camera: null`; its
  scene-space conversions, renders and scene-tool gestures refuse `render.noCamera`, as renders do.
- **Question:** confirm, or define what the view shows.

## SI-148 — how a request names the scene tools in the Camera view (found in M4 C4.3; interim)

- **Sections:** 11 §7.6 (`pointer` `tool?: toolId`; "`tool` selects the tool first, same as the corresponding select
  command"), 05 §5.0 (the scene tools, including Select), 02 line 413 (every drawing tool works in the Camera view), 05
  lines 29-31 (scene and drawing tools remembered separately).
- **Problem:** `select` names both the drawing Select (`tool.active.set`) and the scene Select (`anim.tool.set`); in the
  Camera view either family can act.
- **Interim decision:** the Camera view runs the tool family chosen last: `anim.tool.set` makes it the scene tools,
  `tool.active.set` the drawing tools. A `pointer` request's `tool` for a Camera view is passed to `anim.tool.set` when
  it is one of its ids (`select` included), else to `tool.active.set`; the family follows. The Drawing view always runs
  the drawing tool. **The Edit commands follow the family too (ruling D-87):** with the Camera view focused and the
  drawing tools chosen last, the clipboard and delete commands on the `auto` context (`edit.cut`, `edit.copy`,
  `edit.paste`, `edit.delete`, `edit.cutSpecial`; the native Edit menu, their keys) act on the drawing's selection, as
  the view's context menu does; with the scene tools, on the staging selection. The selection commands
  (`edit.selection.*`, `edit.selectAll`, `edit.deselectAll`) keep the focused panel's context.
- **Question:** how should a request name the drawing Select in the Camera view, or should the families be one tool
  set?

## SI-149 — what `anim.view.coords.get`'s `depth` means (found in M4 C4.3; interim)

- **Sections:** 05 §19.3 line 1234 (`anim.view.coords.get`: `viewId; points; from: "scene"|"view"; depth?: number = 0`;
  "Map points between scene space and view pixels (for pointer simulation)"), 05 lines 40-60 (scene space), §2.6.
- **Problem:** a view pixel names a ray, not a scene point; `depth` is not defined.
- **Interim decision:** `depth` is the scene Z of the plane a view point is unprojected onto (0: the table plane);
  a scene point given without `z` takes that Z. With `from: "view"` the answer's points carry `z`. A plane at or
  behind the camera's near plane, or a scene point there, answers `inspect.behindCamera`. Camera views only; Top and
  Side views are M6 C6.1's; a Drawing view window answers `arg.invalid`.
- **Question:** confirm, or define `depth` (a camera distance, or the scene Z).

## SI-150 — the scene tools' furniture and what each handle does in the Camera view (found in M4 C4.3; interim)

- **Sections:** 05 §3.5 lines 347-360 (3 px drag start, 4 px pick tolerance, pick priority, nudges), §5.0-§5.2 lines
  393-420 (bounding box, corner and side scale handles, a rotation handle, side skew handles, the pivot marker), SI-141
  (the Drawing view's Select furniture).
- **Problem:** the spec names the handles but not where they are, what a drag does with several selected nodes of
  different parents and depths, or about which point a handle scales or rotates.
- **Interim decision:** the furniture sits on the selection's union box in view pixels. Corners and side midpoints are
  scale handles (6 view pixels, as SI-141); skew handles sit 12 view pixels outside each side's midpoint; rotation is
  outside the box within 18 view pixels of a corner (as SI-141); the Transform tool's pivot marker is the first
  selected element's rotation pivot (6 view pixels). A press picks element content within 4 view pixels (the hit at
  the press and at eight points 4 view pixels around it), front-most first, locked elements skipped; a click on
  nothing clears the selection; a drag from empty space selects every element whose box touches its rectangle. A
  drag of several nodes is one `anim.transform.set` for all of them: a move uses the first selected node's depth and
  parent to turn the view delta into a parent-space delta; a scale handle's factor (about the opposite corner or
  side, as in the Drawing view; a side handle sends only the axis it changes, C4.3a round 1) and a rotation (about the
  box's centre) are applied relatively to each node about its own pivots; a skew handle on a horizontal side skews by the angle whose tangent is its horizontal drag over half the
  box's height (vertical sides: vertical drag over half the width).
- **Question:** confirm the furniture and how a multi-node drag combines, or give them.

## SI-151 — the Transform tool's temporary Skew in the Camera view (found in M4 C4.3a round 1, C43A-R1-21; interim)

- **Sections:** 05 §5.0 line 394 ("While the *alternate modifier* is held with the Transform tool active, the Skew tool
  is active"), line 393 (temporary select, which lists Skew), line 398 (keyed channels), §5.4 (Skew: top/bottom side
  handles apply horizontal shear, the `skew` channel; left/right side handles apply a vertical shear converted to
  rotation + skew + scale by the §2.5 decomposition, keying those channels), §2.5, §17 line 1135.
- **Problem:** §5.4 names the Skew tool's side handles but not where they sit, what a press elsewhere does, how the
  vertical shear's decomposition applies to several nodes with different transforms, or which modifier wins when the
  temporary-select and alternate modifiers are both held.
- **Interim decision:** the modifiers are read at the press. The Transform tool with the alternate modifier runs the
  Skew tool for that gesture; the stored scene tool stays Transform (`anim.tool.get` unchanged, no
  `anim.tool.changed`). With the temporary-select modifier also held the Select tool wins (line 393 lists Skew among
  the tools it overrides). The Skew tool's handles are the selection box's side midpoints and the skew handles outside
  them (SI-150's positions); its corners, rotation zone and pivot marker do nothing. A drag from the top or bottom side
  is a horizontal shear: a relative `skew`, keyed at the current frame, by the angle whose tangent is the horizontal
  drag over half the box's height (as SI-150). A drag from the left or right side is a vertical shear y' = y + k·x in
  the parent's axes, k the vertical drag over half the box's width (up is positive on the right side, down on the left):
  the first selected node's local R(θ)·K(κ)·S(sx, sy) is premultiplied by the shear and decomposed by §2.5, and the
  change is applied relatively to every selected node (rotation + Δθ, skew + Δκ, scale × the two ratios), keying only
  the channels whose value changes. It is exact for one node; several nodes with different transforms each receive the
  first node's change. A click selects as the Transform tool's click; a drag that starts anywhere else commits
  nothing. The label follows SI-144 from the parameters: "Skew Element" for a horizontal shear, "Transform Element"
  for a vertical shear (several groups change).
- **Question:** confirm, or define the Skew tool's handles, how a vertical shear combines over several nodes, and its
  label.

## SI-152 — the scene tool and the tool family a new session starts with (found in M4 C4.3a round 1; interim)

- **Sections:** 05 lines 29-31 (scene and drawing tools remembered separately), §5.0 ("Exactly one scene tool is
  active"), 01 §4 (staging mode: the Camera view is its main view), A (`anim.tool.get`).
- **Problem:** the spec does not say which scene tool is active in a new session, nor whether the Camera view starts
  with the scene tools or the drawing tools (SI-148's family).
- **Interim decision:** a new session's scene tool is Select (`anim.tool.get` answers `{tool: "select"}`) and the
  Camera view runs the scene tools until a `tool.active.set` (SI-148): staging is the Camera view's main use (01 §4).
  The drawing tool keeps its own default (`tool.active.get`, C4.1). Both are session UI state: neither is saved in the
  project nor restored at the next start.
- **Question:** confirm, or give the start-up tool and family (and whether they persist across sessions).

## SI-153 — the Camera view's appearance (found in M4 C4.3b; interim)

- **Sections:** 05 §3.2 lines 311-321 (the camera frame, "the area outside the frame is dimmed", pivots, selection
  highlighting, "unselected content is shown faded"), §12.4 line 901 (a non-current camera's frame "as a thin outline"),
  §1.2 (12 fields across the default camera's frame), 02 §10.1 (grid types), §10.5, §10.7 (box highlighting, outline on
  selection, selection always visible), SI-138 (the Drawing view's overlay).
- **Problem:** the colours and amounts are not given: how much the outside of the frame is dimmed, how faded
  unselected content is, the highlight colour, how pivots and other cameras' frames are drawn, and how the grid lies in
  the Camera view.
- **Interim decision:**
  - **Dimming:** outside the camera frame, black at 35 % opacity over the composition; the frame's outline 1 view
    pixel, black at 60 %.
  - **Fading:** with box highlighting off, unselected occurrences at opacity 0.35.
  - **Highlight colour:** SI-138's accent colour. It is used for the selection boxes (1 view pixel) and for the outline
    entries of outline on selection.
  - **Markers:** a pivot is a cross 12 view pixels wide; another camera's frame is a 1-pixel outline in the accent
    colour at 70 %.
  - **The grid:** in camera output pixels aligned with the camera frame: 12 cells across its width for `field12` and
    `normal`, 16 for `field16`; square cells; centred on the frame.
- **Question:** confirm or specify.

## SI-154 — how exact the live transform preview is, and the Drawing view's selection payloads (found in M4 C4.3b; interim)

- **Sections:** 05 §5.0 line 399 ("Views update live during a drag"), 02 §7.1.1, ADR-0007 decision 1, SI-141, SI-150,
  plan answer 6.
- **Problem:** the spec asks for live feedback but not how faithful it must be. The final effect of a scene-tool drag
  on nodes at several depths, or about several pivots, is not one view-pixel transform.
- **Interim decision:**
  - **The preview:** a view-pixel affine of the selection by the furniture rule of the command (preview note §2).
  - **Exact cases:** the selected objects of a Drawing-view Select drag (a painted zone that the kernel re-derives
    from moved strokes is not among them: it stays until the commit), a Camera-view move of nodes at one depth, and a
    Camera-view scale, rotation or skew of one node facing the camera (its factor, angle or shear from the box rule,
    re-anchored at that node's pivot as the kernel applies it, SI-150). Elsewhere it approximates, and the committed
    state replaces it when drawn.
  - **Selection payloads:** `canvas_load` takes `part: all | selection | rest`, so the Drawing view can move only the
    selected objects.
- **Question:** should the preview be exact in every case (a kernel-computed preview per sample)?

## SI-155 — what a person can act on that is not a command (found in M4 C4.3b; interim)

- **Sections:** 11 P1 line 19, §14.1 lines 560-563 (every GUI action has a binding), 01 §12 (`window.*` geometry
  commands), plan §8 ("the parity manifest's treatment of GUI-only conveniences").
- **Problem:** moving a float, dragging a splitter, scrolling, typing into a field before submitting, hovering,
  focusing, cancelling a dialog, moving between the pages of a dialog, and a control whose function a later checkpoint
  builds are actions in the GUI but not commands.
- **Interim decision:** the parity manifest marks such an element `guiOnly` with one reason from `geometry`, `scroll`,
  `typing`, `hover`, `focus`, `dismiss` (a dialog's Cancel or close: nothing changes), `navigate` (between the pages
  of one dialog, as Preferences' categories) and `placeholder` (a control 01 places that a later checkpoint builds,
  disabled, its owner in the tooltip); any other unbound element fails the gate. A field inside a form is `typing`
  without a declaration: the form's submit sends the command its value is for. Geometry that ends in a `window.*`
  command is bound to that command. A command declared agent-only that the GUI's source reads (its state stores, the
  host's own reads) stays agent-only: that read is plumbing, not a location a person acts at (parity note 9, PA3).
- **Question:** confirm the list, and that plumbing reads do not bind an agent-only command.
- **Ruled (D-35, C4.3b round 1):** a mention in the source binds nothing. A mutating command is bound only by a
  manifest action (a menu item, a default key binding, a rendered actionable element, a toolbar item, a gesture row, or
  a window gesture row: `window-gestures.json`, for geometry that ends in a `window.*` or `view.active.set` command).
  A query is bound only by a read declared under the surface that shows it (`reads.json` `surfaces`), checked both
  ways against the product's call sites; the plumbing reads (`reads.json` `plumbing`: the watchdog's state poll, the
  host's preferences and geometry reads, a form waiting for its job) bind nothing. Built: one more reason, `disclose`
  (a control that only shows or hides a surface of the GUI's own, as the status bar's agent indicator opening its
  popover; the surface's own controls are collected and bound). Round 1's collector then rendered a message box: its
  buttons answer the question of the action that asked it, so one more reason, `answer` (a single informational OK is
  `dismiss`); the action's own command is bound where the action is. Question: confirm `answer`.

## SI-156 — where the drawing Select tool's handles are in a Camera view (found in M4 C4.3b; defect fixed)

- **Sections:** 02 §7.1 (Select: "drag drawing pivot", bounding-box handles), §7.1.1, line 61 (the Camera view's
  mapping is the inverse of the element's full scene transform and camera projection, restricted to the drawing
  plane), §13.3 (the mapping is taken at the press).
- **Problem:** the gesture driver placed the drawing Select's pivot handle and selection-box handles through the
  Drawing view's own transform in every view. In a Camera view the drawing's points are shown through the element's
  plane and the camera, so a press on the pivot or a box handle where the Camera view shows it was taken as a marquee
  or a move, and a press where the Drawing view would show it took a handle no one could see. The parity gate's
  gesture battery found it (no Camera view gesture produced `draw.pivot.set`).
- **Decision (a defect, not an interpretation):** the handles are placed with the inverse of the gesture's press
  mapping in a Camera view (the same mapping its samples use, 02 line 61), and with the Drawing view's transform in a
  Drawing view as before. Behaviour change: in a Camera view, a Select drag from the pivot moves the pivot and one from
  a box handle scales or rotates; the Drawing view is unchanged.
- **Test:** `crates/executor/tests/c43/scene_tools.rs`
  `si156_the_drawing_select_handles_in_the_camera_view_are_where_it_shows_them`, and the parity gate's battery; both
  fail with the mapping disabled.

## SI-157 — a gesture's end and the agent change waiting on it (found in M4 C4.3b; defect fixed)

- **Sections:** 11 §6.4 lines 236-238 (agent mutations wait while the user is mid-gesture), lines 586-587 (the agent's
  call waits and then succeeds), 01 §12.1 rule 8.
- **Problem:** a view window reported the end of a gesture's modal state and then sent the gesture's commit, two
  messages the host handles independently. An agent change waiting on the gesture could run between them: its step
  landed before the gesture's. E6 in the played mode found it (the agent's step before the played drag's); with real
  input the commit usually won the race.
- **Decision (a defect, not an interpretation):** the window sends a gesture's commit after its earlier reports and
  reports the end of the modal state only once the commit has answered, so a waiting agent change runs after the
  gesture's step. The window's commit of an agent gesture it played (already arbitrated when the host routed it to the
  window) does not wait on the modal state the window holds for it. Behaviour change: the modal state lasts until the
  gesture's commit has been applied; an agent change waiting on it is answered after the gesture's step, never before.
- **Test:** `scripts/c43-e6-coexistence.py` (both modes: the history's order, the answer after the release);
  `desktop/src/canvas/gestureOrder.test.ts` (the commit is sent before the end is reported).

## SI-158 — how exact the Camera view's three-way can be through a headless view of another size (found in M4 C4.3b; interim)

- **Sections:** plan §5 ("the exact three-way ... content, ids, one undo step and its label, exactly"), ruling D-4 (no
  tolerance), 11 §3 (headless views are virtual), SI-069 (the virtual views' sizes), 05 §5.1-§5.2 (a scene drag's X/Y
  converted to the node's parent space so the element stays under the pointer).
- **Problem:** the three-way's second engine replays the window's samples on a headless engine whose Camera view is
  the virtual 960 x 540 view, while the window's is whatever size the window has; no command sets a headless view's
  size (the desktop host reports the window's). A drawing tool's samples replay in drawing units and a scene tool's
  in camera units, both independent of the view's size, but a scene move's parent-space delta and a skew are computed
  through the view's geometry (view pixels at the element's depth), so the replay can differ from the window in the
  last bits (measured: 3.6e-16 and 1.1e-14 relative). The window and the third engine (the window's commands sent
  directly) agree exactly.
- **Ruled (D-32):** the window and the third engine agree exactly. Where the headless replay can be given the window's
  own view size and transform it is, and that row is compared exactly; the tolerance (1e-9 relative, each row recording
  its difference) stays only where it cannot. Built: the headless binary takes `--view-size VIEW=WIDTHxHEIGHT`
  (applied through the same sensor report a desktop window sends), the three-way starts its headless engines with the
  window's Camera view size, every row resets the view's transform on all three engines, and engine 2 replays the
  window's view pixels as collected, compared exactly. The size-independent replay with the tolerance remains only as
  the fallback when the sizes cannot be matched (the receipt's `D-32` check fails then).

## SI-159 — click to activate never fired (found in M4 C4.3b; defect fixed)

- **Sections:** views note V9, SI-142 (a press in a view window that is not the active view activates it first).
- **Problem:** the canvas read `app.state.get`'s `activeView` as a string; it is an object (`{viewId, panelId, type}`,
  SI-026), so the canvas never knew the active view and a press never activated its window. The Camera view e2e's V9
  check (real OS input) found it.
- **Decision (a defect):** the canvas reads `activeView.viewId` (`desktop/src/canvas/activeView.ts`, tested against
  the answer's shape). Behaviour change: a press in an inactive Drawing or Camera view window now activates it, as V9
  states.


## SI-160 — the person cancels an agent session's job from the progress window (found in M4 C4.3b round 2; ruled)

- **Sections:** 01 §9.5 lines 925-927 (long operations show a progress window with Cancel where cancellation is
  supported), 01 §9.1 (the status bar's progress area), 11 §6.4 (user priority in attached mode), 11 §15.2 (`job.list
  {all: true}` lists every session's jobs for the GUI; `job.cancel`).
- **Problem:** the status bar showed every session's running jobs as text only (C43B-R2-06). 01 §9.5 asks for Cancel
  where cancellation is supported, and says nothing about whose job it is; 11 §6.4 gives the person priority over an
  agent but does not name cancelling an agent's job.
- **Ruled (round 2, C43B-R2-06):** the status bar's jobs segment opens the progress window, which lists every running
  job (the window's own and every agent session's) with its title, the session that started it, the current step and
  the fraction, and a Cancel that sends `job.cancel {jobId}` while the job is cancellable. The person may cancel an
  agent session's job: under 11 §6.4 the person's decision wins, as Pause and Stop already let them stop the session.
  The agent learns of it from the job's final state (`cancelled`, through `job_status` and `job.finished`). The window
  opens by itself when another session's job starts (01 §9.5: long operations show it; the window's own long
  operations keep their progress dialog), and closes when no job runs.
- **Built:** `JobRecord.cancellable` (true while the job is neither final nor past its commit point, and no cancellation
  was requested; `crates/executor/src/jobs.rs`), so Cancel is offered only where it can take effect; the progress
  window in `desktop/src/shell/StatusBar.tsx`; `shell/jobsWindow.test.tsx`; the D-44 flow table's
  "progress window › Cancel" row through the real window.

## SI-161 — keymap Import's default choice (found in M4 C4.3b round 2; ruled)

- **Sections:** 01 §8.3 item 8 (import merges into or replaces the keymap), 01 §9.5 (specific verbs; the default and
  cancel buttons follow platform conventions).
- **Problem:** 01 says Import offers merge or replace but not which is the default. Round 2 fixed the question
  (C43B-R2-08, the application's message box with Merge, Replace and Cancel) with Replace as the default button.
- **Ruled (D-46 item 3):** Merge, the choice that destroys nothing, is the default button (focused; Enter takes it);
  Replace has its own button and the destructive style; Cancel is the cancel button (Escape).
- **Built:** `desktop/src/prefs/PreferencesDialog.tsx`; `keymapChoices.test.tsx` asserts the default; the D-44 Import rows
  check that Merge is the focused default; the D-39 Import row clicks Replace.

## SI-162 — Workspace Delete without a question (found in M4 C4.3b round 2; open)

- **Sections:** 01 §5.5 (Window › Workspace › Delete Workspace), 01 §9.5 (messages).
- **Problem:** Delete Workspace removes the current user workspace at once, as 01 §5.5 is written; the layout cannot
  be recovered (no undo: workspace state is not document state). Every other destructive file-level action in 01 asks
  first.
- **Question for the spec owner:** should Delete Workspace ask ("Delete the workspace "Name"? This cannot be undone."
  with Delete and Cancel)? Until answered the behaviour stays as 01 states it (ruling D-46 item 5); if a question is
  added, it gets its rows in the D-44 flow table.

## SI-163 — large MCP answers and a client's per-event limit (found in M4 C4.3b round 4; ruled, corrected; an open question)

- **Sections:** 11 §6.5 (inline limits), 11 §7.2 (the result envelope), 11 §8 (jobs and `job_wait`).
- **Problem:** a completed `render.range.run` of 12 000 frames answered `job_wait` with a 4.1 MB record listing every
  output. Over the streamable HTTP transport that answer was one server-sent event, and a common client (Python `mcp`
  2.0.0 over `httpx2` 2.12.0) refuses any event over 1 MiB, reporting "SSE stream ended without a response" although the
  server wrote the whole answer (D-49 item 4; `reviews/evidence/M4-C4.3b-r4/job-wait`).
- **Ruled (D-51 item 2, corrected by D-56):** there is no general 1 MiB cap: the spec's limits govern answers (11 §6.5
  inline images up to 8 MB encoded by default, `doc.blob.get` `maxBytes` up to 64 MiB, a 100 000-frame evaluation
  delivered whole as the reviewer's `c32_r4_delivery.rs` requires). What stays: a range job's answer is small (SI-181);
  over HTTP, an answer over 1 MiB with nothing yet sent on its request's stream goes as one plain `application/json`
  body, which the protocol allows and which no per-event limit applies to (`http.rs` `JSON_BODY_ABOVE`); the worked
  examples are measured, each under 1 MiB (`c12_kernel_state`).
- **Open question for the user:** an answer over 1 MiB that follows progress notifications on the same request is still
  one server-sent event, which such a client refuses. Whether the product should do more for those clients (a smaller
  answer on request, a file instead) is the user's call; M11's client compatibility checks own the measurement.

## SI-164 — a failed or cancelled Open and the previous project (found in M4 C4.3b closure; open)

- **Sections:** 01 §3.2 (Open: "the current project is closed before the new one is loaded"; cancelling "leaves no
  project open"; on an error "the project is not opened"), 10 LOAD-02.
- **Problem:** after Open fails (a file that is not a project) or is cancelled, no project is open: the one that was
  open before is gone, though nothing replaced it. The closure check expected it to stay open; the spec says otherwise.
- **Question for the spec owner:** should a failed or cancelled Open return to the previous project (for instance by
  loading the new one before closing the old)? Until answered the behaviour is the spec as written (ruling D-53
  context); the D-44 "error box › OK" row checks it.
## SI-167 — which pen is current after the current pen is deleted (found in M4 C4.4a; decided by the builder)

- **Sections:** 02 §6.1 lines 354-384 (pens; Delete), 02 §12.1 ("Delete Pen").
- **Problem:** 02 says the last pen of a type cannot be deleted but not which pen becomes current when the current one
  is. The kernel cleared the slot without an event, so the default pen took over unannounced and the Pen panel and the
  cursor could not follow.
- **Decided:** the next pen of the same type in the list becomes current, else the previous one, announced with
  `tool.pen.changed {penId, change: "selected"}` after the deletion's own event. Deleting a pen that is not current
  leaves the current pen. Undo restores the pen, not the selection (selection is UI state, 02 §12.1).
- **Built:** `tool.pen.delete` (`crates/executor/src/commands/tool.rs`); `c44a_panels.rs`.
## SI-166 — one state for automatic gap closing, written by two commands; staged preferences announce themselves (found in M4 C4.4a; decided by the builder)

- **Sections:** 03 §8.8 (Auto Close Gap: "reachable from the main menu and the paint tools' options"), 01 §7.3
  (preferences), 11 §9 (events).
- **Problem:** `colour.gapClosing.set` and `prefs.set {paint.gapClosing}` write the same preference, but the first
  staged it without `prefs.changed`, so a surface showing the mode could not follow an agent's change. The same held
  for `draw.inspectorPreview.set`. `prefs.json` named a command that does not exist (`colour.gap.mode.set`).
- **Decided:** both commands stage their preference as `prefs.set` does (`prefs::stage`): only a changed value is
  written, and it emits `prefs.changed {keys, source}`. `colour.gapClosing.get` is a declared read of the Tool options
  page, no longer agent-only (D-40 answer 5). The main menu's Colour › Auto Close Gap has four radio items; availability
  checks the one naming the current mode. The description in `prefs.json` names `colour.gapClosing.set`.
- **Built:** `colour.rs`, `draw_select.rs`, `host.rs` (`checked_of`), `menu.json`; `c44a_panels.rs`; the D-39 rows of
  the Paint page and the three menu items.

## SI-183 — the generic `tool.options.set` and the GUI (found in M4 C4.4a; decided by the builder)

- **Sections:** 02 §7.7 (tool options), A (`tool.options.set`, `tool.select.options.set`, `tool.pencil.options.set`,
  `tool.polyline.options.set`, `tool.text.options.set`).
- **Problem:** every tool with options has its own command, so the GUI never needs the generic setter, which C4.4 owned
  as deferred (D-31: no deferred entry owned by C4.4a at its handoff).
- **Decided:** `tool.options.set` is agent-only, the structured generic equivalent of the per-tool commands (as D-40
  answer 1 declares `tool.tablet.set`). The Tool options page reads `tool.options.get` and writes through each tool's own
  command.
## SI-165 — the tablet settings: one state for `tool.tablet.set` and the Tablet preferences, and their keys (found in M4 C4.4a; decided by the builder)

- **Sections:** 01 §7.3 lines 743-749 (Tablet: `tablet.ignore`, `tablet.alternativeInput` bool, restart,
  `tablet.portraitCorrection`), 02 §6.3 lines 400-407 (four options, with "Compatibility tablet handling" and "Tablet
  input interface", a choice), A (`tool.tablet.set {ignoreTablet, portraitCorrection, compatibilityMode,
  inputInterface}`), D-40 answer 1.
- **Problem:** `tool.tablet.set` wrote its own state and emitted `tool.options.changed`, while the Preferences dialog
  wrote the `tablet.*` keys with `prefs.set`: two states for one setting. 01 and 02 also name different options.
- **Decided:** the keys are 01's catalogue, `tablet.ignore`, `tablet.portraitCorrection` (live) and
  `tablet.alternativeInput` (bool, restart), with `tablet.compatibilityMode` (bool, restart) added for 02's fourth
  option. 02's "Tablet input interface" is `tablet.alternativeInput`: `tool.tablet.set {inputInterface}` takes `default`
  or `alternative` (any other name is `arg.invalid`) and the settings report `inputInterface: "alternative"` or `null`.
  (Design note 1 §5 proposed a string key replacing `tablet.alternativeInput`; that was built first and withdrawn when
  the reviewer's catalogue receipt `c41-r1s-prefs.py` showed it breaks 01 §7.3.) `tool.tablet.set` stages them as
  `prefs.set` does and emits
  `prefs.changed`; the tablet settings `tool.settings.get` reports are read from them; `tool.tablet.set` is agent-only,
  the structured equivalent of the Tablet category (D-40 answer 1). No consumer of the tablet state exists yet (the
  canvas sends raw pressure); that stays so in M4.
- **Built:** `tool.rs` (`tool_tablet_set`, `tablet_of`), `prefs.json`; `c44a_panels.rs`
  (`the_tablet_command_and_the_tablet_preferences_are_one_state`); D-39 rows for the four keys through the Preferences
  dialog (OS form).

## SI-169 — the Text panel's font list, font determinism and outline colour (found in M4 C4.4a; ruled; a proposal for the user)

- **Sections:** 02 §7.6.1 lines 683-699 (the Text panel: font, ..., outline colour), 02 §13.5, A (no query lists
  fonts), ADR-0016 lines 39 and 112-117 (system fonts with `fontdb`; layout depends on the installed font files), D-40
  answer 3, D-57.
- **Problem:** the panel needs a list of fonts; no command gives one, and adding `draw.font.list` is a spec A addition.
  Choosing an outline colour needs the palette (M7).
- **Ruled (D-57):** no `draw.font.list` (listed under "Spec A additions proposed by M4, for the user"); the panel keeps
  the typed family name, empty for the platform default (`null`). System fonts are allowed; only a bundled font is
  deterministic across the two systems; the panel marks fonts that are not bundled.
- **Correction:** design note 1 §5 said determinism "holds only for the bundled default (as today)". That was wrong: the
  product bundles no font. A run whose font is absent, and the default (`null`), lay out with the platform's default
  sans-serif face (`crates/vector/src/fonts.rs`); B612 under `tests/fixtures/fonts` is a test-only fixture kept out of
  the product. So today no font is deterministic across the two systems, and the panel marks every font, the platform
  default included ("… is not bundled: text lays out with this computer's font files and may differ on another
  system").
- **Proposal for the user (not built):** bundle one open-licensed default face (for example under the SIL OFL, with its
  licence in the product's notices), register it with the font database at start-up and use it for the default font,
  so that text in the default font lays out the same on Windows and macOS. It changes the layout of existing text in the
  default font, so it needs a format and goldens decision; owner to be named by the user.
- **Built:** the Text panel edits every default but the outline colour (`tool.text.options.set`); the font field and its
  "not bundled" note (`TextPanel.tsx`, `TextPanel.test.tsx`); an outline already set can be removed (`outlineColourId:
  null`). The outline colour list comes with the palette (M7).

## SI-168 — the drawing inspector's subject before M5, and two commands that rename a drawing (found in M4 C4.4a; decided by the builder)

- **Sections:** 02 §9 lines 858-872 (the inspector shows "the drawing selected in the Cells panel, Exposure Sheet or
  library"), D-40 answer 4, A (`draw.drawing.rename`, `element.drawing.rename`, both "Rename Drawing").
- **Problem:** the panels that select a drawing arrive with M5; and two commands rename a drawing.
- **Decided:** until M5 the inspector's subject is the current element's drawing at the current frame (from
  `app.state.get` and `element.drawing.list`'s exposures); nothing is shown when no drawing is exposed there. The
  inspector renames with `draw.drawing.rename` (02 §9's command); `element.drawing.rename` stays as the element bank's
  equivalent. `element.drawing.list` is the inspector's declared read and leaves agent-only (D-40 answer 5).
  `draw.drawing.get` stays agent-only: the inspector does not need it.
- **Built:** `desktop/src/panels/DrawingInspectorPage.tsx`; `DrawingInspectorPage.test.tsx`; D-39 rows (OS form).
- **M5 C5.2b:** a click on a cell in the Exposure Sheet selects it and makes its element and frame current (04 §12.5),
  and the Cells panel shows those same selected cells; the inspector follows the current cell, so its subject is the
  drawing selected in the sheet or the Cells panel with no further change (`DrawingInspectorPage.test.tsx`, the SI-168
  test). The library's selection is M9's.

## SI-171 — the camera list's undo label (found in M4 C4.4a; decided by the builder)

- **Sections:** 01 §5.7 lines 453-460 (the main toolbar's camera list), 05 line 1282 (`anim.camera.current.set`
  undoable, no label given), D-40 answer 10, D-23 (spec-stated labels in every equivalence test).
- **Problem:** 05 says choosing the current camera makes an undo step but names no label.
- **Decided:** the registry's label "Set Current Camera" is the step's label; the D-39 row of the camera list checks
  it. The three camera commands' `gui` strings name the main toolbar's camera list (M4 C4.4a) instead of M6 C6.2.
- **Built:** `Toolbars.tsx` (`CameraList`, reading `anim.camera.list` and `anim.camera.current.get`); `cameraList.test.tsx`;
  the D-39 row "main toolbar › camera list" in both forms.

## SI-170 — toolbar items with fixed parameters (found in M4 C4.4a; decided by the builder)

- **Sections:** 01 §5.7 lines 445-464 (the main toolbar's customisation; "every toolbar item is a command reference
  (command ID plus optional fixed parameters)"), 05 `window.toolbar.items.set` (items are strings),
  `reviews/M4-design-panels.md` §7.
- **Problem:** the spec lets a toolbar item carry fixed parameters, but `window.toolbar.items.set` and the stored
  workspace hold an item as a string (a group id, a spacer or a command id), and `allowedItems` lists strings.
- **Decided:** in M4 an item is a group id, a spacer or a command id with no parameters; a command whose run needs
  parameters is still placeable and opens its dialog, as its menu item does. Items with fixed parameters need a
  structured item in the workspace format and in `window.toolbar.items.set`; they are left to the milestone that
  changes that format, and no command or stored state here assumes them.
- **Built:** `toolbarSheet.tsx` (Window › Customize Toolbar…: staged Add, Remove, Move Up, Move Down, filter; Apply sends
  one `window.toolbar.items.set {toolbarId: main, items}`; Restore Default sends `window.toolbar.items.reset`);
  `toolbarSheet.test.tsx`; the D-39 row "Window › Customize Toolbar" and the D-44 rows of `dialog:Customize Toolbar`.

## SI-172 — the secondary click on the canvas, and Control on macOS (found in M4 C4.4a; decided by the builder)

- **Sections:** 01 §5.3 line 373 (each view's context menu), 02 §4.4 lines 291-296, 02 §13.3 (no tool maps a
  secondary drag), 05 §5.0 lines 393-394 (the temporary-select modifier), `reviews/M4-design-panels.md` §9, D-40
  answers 11 and 12.
- **Problem:** a secondary press was a tool gesture on the canvas (the collector took any button), so the views could
  have no context menu; and on macOS Control-click is the secondary click while Control (or Command) was also taken as
  the temporary-select modifier.
- **Decided:** the canvas never passes a secondary press to the gesture collector. The `contextmenu` event (a
  secondary click, at its release on Windows and at the press on macOS; the context-menu key; Shift+F10 with the view
  focused) opens the view's menu at the pointer, or at the view's corner from the keyboard; a secondary press dragged
  more than 4 pixels opens nothing. On macOS a Control-press is the secondary click and starts no gesture, and the
  temporary-select modifier is Command alone, as macOS applications behave; Windows keeps Control or the Windows key.
  The menu shows the family the view runs: the Camera view with a scene tool shows the scene family (the general edit
  items of 01 §6 only; the items of 05 §3.2 lines 326-328 are M6 C6.1's by D-30), else the Drawing family of 02 §4.4,
  without Feather Edges until `draw.feather.apply` is implemented (D-40 answer 11). The dock tab's checklist moves to
  the same component (check marks, the keyboard, each panel's reference completed by the kernel as a toggle; the central
  view's item disabled with the kernel's reason).
- **Built:** `ContextMenu.tsx`, `contextMenuModel.ts`, `viewMenus.ts`, `CanvasView.tsx`, `DockArea.tsx`;
  `contextMenu.test.tsx`; the parity collector's `viewContextMenu:scene` and `viewContextMenu:drawing`; D-39 rows in both
  forms for the 22 Drawing-family items, the five scene-family items and 20 checklist items (OS form only: the checklist
  opens with a secondary click; its reference is the Window menu's panel item's).

## SI-173 — the agent settings: one state for their commands and `prefs.set` (found in M4 C4.4a; decided by the builder)

- **Sections:** 01 §7.3 lines 783-789 (Agent access: the `agent.*` keys are also read and written through
  `prefs.get` and `prefs.set`, subject to 11's restrictions), 11 §15.1, `reviews/M4-design-agent-surfaces.md` §2.
- **Problem:** `agent.server.set` wrote its keys without `prefs.changed`, so a surface showing them could not follow a
  change made from the command layer; and the category's controls used `prefs.set`.
- **Decided:** `agent.server.set` validates and stages its keys as `prefs.set` does (an unchanged value is still stored,
  without an event); `prefs.set` on `agent.server.enabled` already started and stopped the server through the host's
  `prefs.changed` handler and the policy defaults already shared one validator. Preferences › Agent access sends one
  command per changed group at OK, in table order, never `prefs.set`; a refusal part-way leaves the later groups staged
  and says the earlier ones were applied. Regenerate token acts at once after a question (Cancel the default).
- **Built:** `agent.rs`, `commands/prefs.rs` (`stage_stored`), `AgentAccessPage.tsx`, `agentAccess.ts`,
  `PreferencesDialog.tsx`; `c44a_agent.rs` (`the_server_command_and_the_server_preferences_are_one_state`),
  `agentAccess.test.tsx`; D-39 rows for each control at OK; D-44 rows of the Regenerate question.

## SI-174 — the Activity panel and Window › Activity (found in M4 C4.4a; decided by the builder)

- **Sections:** 01 §5.2 (the panel catalogue, 21 panels), 01 Window menu, 11 §6.4 (the indicator's Activity…), 11 §11
  (the activity panel), `reviews/M4-design-agent-surfaces.md` §3.
- **Problem:** 11 requires an activity panel that 01's catalogue and Window menu do not list.
- **Decided:** a dockable panel `activity` ("Activity") joins the kernel's catalogue (22 panels), Window › Activity
  shows it (a checked item like the other panels), and the indicator's popover has Activity…. The panel lists the log of
  this project session (the last 500 entries; the log keeps all), Undo back to before an entry (`edit.history.move` to
  just before its step, named first when later steps are yours; disabled with the reason when the step is gone or
  undone), Copy as batch JSON (the batch export's form; `clipboard`), Export… (`agent.activity.export`, the path from the
  platform's save dialog) and the sessions strip (policy at once, scopes at OK, Pause or Resume, Disconnect).
- **Built:** `ui.rs` `PANELS`, `menu.json`, `catalogue.ts`, `ActivityPanel.tsx`, `activityModel.ts`, `StatusBar.tsx`;
  `ActivityPanel.test.tsx`; parity `float:activity`, `float:activity:scopes`; D-39 rows (the session controls in the OS
  form on a second test-only session; scope `app` named in the MCP form); D-44 rows of the Undo back question.

## SI-175 — the Activity panel's live updates, and the entry fields it lacks (found in M4 C4.4a; partly built, a ruling asked)

- **Sections:** 11 §11, `reviews/M4-design-agent-surfaces.md` §3 (kernel gaps 1 and 2).
- **Problem:** no event says the activity log grew, and an entry has no batch id and no changed ids, so the panel can
  neither group a script's calls nor highlight what an entry changed.
- **Built:** a host-only notice `shell.agentActivity {entry}` after every recorded entry (`run.rs` `audit`; MCP clients
  never receive `shell.*`); the panel appends from it alone, and re-reads the log on a gap in `seq` and on every open or
  close.
- **Asked:** the design's registry additions (`agent.activity.recorded`, `afterSeq` on `agent.activity.list`, `batchId`
  and `changedIds` on the entry) change spec A, which is read-only here. Until a ruling adds them, the panel groups by
  entry (a batch's steps are in its parameters) and selecting an entry highlights nothing.

## SI-176 — a session's grant announced (found in M4 C4.4a; decided by the builder)

- **Sections:** 11 §6.4, §15.1, `reviews/M4-design-agent-surfaces.md` §3, §5.
- **Problem:** connect and disconnect have events, pause and resume have `agent.paused` and `agent.resumed`, but a grant
  changes a session silently.
- **Decided:** `agent.session.grant` emits the host-only notice `shell.agentSession {sessionId}`; the sessions strip
  re-reads on it and on the four events. The registry event the design proposed (`agent.session.changed`) needs spec A
  and waits with SI-175's ruling.

## SI-177 — confirmations asked in the app, and 11 §6.3's order (found in M4 C4.4a; ruled, D-58)

- **Sections:** 11 §6.3 steps 1 and 2 (elicitation when the client supports it; otherwise `needs_confirmation`, and "in
  attached mode the user may instead be shown the confirmation in the GUI"), 11 §6.4, `reviews/M4-design-agent-surfaces.md`
  §4, D-49 item 2.
- **Problem:** read literally, step 1 sends an elicitation first whenever the client supports it, so in attached mode the
  agent's own client would answer for the person at the application, who owns the document. A token of an in-app request
  was also usable before anyone answered (`take` let it through unless declined).
- **Ruled (D-58):** attached, a window present and the session's `askInApp` on, the request goes to the app only, with no
  elicitation (interim default, because the person at the application owns the document); the MCP server holds the call
  until the answer, the token's expiry or a document change, and the agent receives the outcome (the command's result,
  `confirmation.declined` or `confirmation.expired`). An in-app token is refused until the person accepts. The sheet is
  not modal, never takes the focus, Decline is its default (Return and Escape inside it decline; Accept needs a click or
  the focus moved to it), and it says why a request ended unanswered. A revision change ends the request.
- **Open for the user:** whether step 1's order should change in the spec for attached mode (this interim reading puts
  the app first).
- **Built:** `agents.rs` (`Pending.in_app`, `expired`; `take` refuses an unanswered in-app token without consuming it;
  `waiting`, `expire_stale`; `pendingConfirmations` with `inApp` and `expiresInMs`), `run.rs` (a revision change expires
  open requests), `agent.rs` (`agent.confirmation.respond` announces the decision), `lib.rs` (`hold_in_app`,
  `confirmation_waiting`), `crates/mcp/src/server.rs` (`asked_in_app`, `held_until_answered`), the host-only notice
  `shell.agentConfirmation` (D-57 table), `ConfirmationSheet.tsx`; tests `c44a_agent.rs`
  (`an_in_app_token_waits_for_the_persons_answer`, written first), `c44a_in_app_confirmation.rs` (the held call over MCP:
  accepted, declined, document changed), `confirmationSheet.test.tsx`; parity `confirmSheet`; D-44 rows in a session of
  their own (Accept, Decline, Return, document changed, decided in another window, three queued, expiry), each request
  raised by a test-only MCP client held on its call.

## SI-178 — Regenerate token disconnects the HTTP clients and keeps the endpoint (found in M4 C4.4a; decided by the builder)

- **Sections:** 11 §15.1 (`agent.token.regenerate`: "connected HTTP clients are disconnected"), 11 §4, ADR-0022.
- **Problem:** the command rewrote the discovery file with `endpoint: null` and left the HTTP sessions connected.
- **Decided:** after the new token is written, the host-only notice `shell.agentToken` makes the desktop host restart a
  running server: its sessions end, and the discovery file is written again with the endpoint and the new token. The old
  token is refused from then on.
- **Built:** `agent.rs`, `host.rs` (`restart_http`), `shell.rs`; the D-44 rows "Agent access › Regenerate token ›
  Regenerate / Cancel / Enter (default Cancel)" in a session of their own (the old token answered 401, the new 200, at the
  same endpoint).

## SI-179 — the activity log's persistence and the typed tools are preferences (found in M4 C4.4a; decided by the builder)

- **Sections:** 11 §11 (persistence "is a preference, default off"), 11 §5 (typed tools), 01 §7.3 (Agent access keys
  defined by 11), `reviews/M4-design-agent-surfaces.md` §6.
- **Problem:** `agent.activity.persist.set` and `agent.typedTools.set` set session state only, so both reverted at the
  next start.
- **Decided:** two keys, `agent.activity.persist` (bool, default false, live) and `agent.typedTools` (object
  `{enabled, namespaces}`, default off with no namespaces, live), category agent. The commands stage them as `prefs.set`
  does (`prefs.changed`), `prefs.set` writes the same state, and the executor applies them at start. An object
  preference's list member (`namespaces`) is validated as a list of strings.
- **Built:** `prefs.json`, `agents.rs`, `agent.rs`, `commands/prefs.rs`, `prefs.rs` (`same_type`), `lib.rs`;
  `c44a_agent.rs` (`the_activity_persistence_and_the_typed_tools_survive_a_restart`).

## SI-180 — the `clipboard` GUI-only reason, and the load report window's read (found in M4 C4.4a; decided by the builder)

- **Sections:** 10 §7.3 (the load report, shown once as a summary), 11 §11 (copy as batch JSON), SI-155 (GUI-only
  reasons), D-40 answers 5 and 6, `reviews/M4-design-agent-surfaces.md` §7, §8.
- **Problem:** two actions write the system clipboard and change no document or application state (the load report's
  Copy details, the Activity panel's Copy as batch JSON): no GUI-only reason fitted, and the gate had no check that such
  an element runs nothing.
- **Decided:** `clipboard` joins the GUI-only reasons (`parity.ts`). Every write goes through one function, `copyText`
  (`shell/clipboard.ts`). The check: each element declared `clipboard` writes exactly once and runs no command, and the
  check fails on a fixture that also runs one. The load report window is non-modal, shown once per `project.opened` whose
  report has a warning or an error, a repair, a migration or a read-only state, whoever opened the project; its read
  `doc.loadReport.get` leaves the deferred table (D-40 answer 5).
- **Built:** `clipboard.ts`, `loadReport.ts`, `LoadReportWindow.tsx`; `loadReport.test.tsx` (once per open, none for
  information only, Copy details, the `clipboard` check and its failing fixture); the parity collector's `loadReport`;
  its D-44 reason; the D-39 check "load report window" in both forms (a folder of a newer minor format with an unknown
  value shows one window; the clean project opened next shows none).

## SI-181 — a range job's bounded answer; the manifest file is the full list (found in M4 C4.4a; ruled)

- **Sections:** 09 §11.4 (the range manifest, `files` one entry per frame), 11 §8 (jobs), A (`render.range.run`).
- **Problem:** a range's manifest lists every frame, 4.1 MB at 12 000 frames, in the job's answer.
- **Ruled (D-56 item 1 and 4):** the job's answer always carries `outputs {count, location, pattern, first, last,
  truncated}` and lists `files` only up to 100 frames; the companion manifest file at `manifestPath`, written with the
  frames, lists every frame and is the full list. There is no paged-read command (`job.outputs.list` would need a spec A
  row, D-57; it is listed among the spec A additions proposed for the user).
- **Built:** `crates/executor/src/commands/render.rs` (`Manifest::bounded`, `Outputs`); `c33_range.rs` (150 frames: the
  summary, the answer's size, the full companion file); the 12 000-frame wait answers in about 1.9 KB on stdio and HTTP
  (`reviews/evidence/M4-C4.4a/job-wait-cap`).

## SI-182 — inline payloads keep the spec's limits; large answers over HTTP (found in M4 C4.4a; ruled)

- **Sections:** 11 §6.5 (inline image limit, default 8 MB encoded), 09 §8 item 3 (inline vs. file output),
  10 / A `doc.blob.get` (`maxBytes` default 8 388 608, up to 67 108 864).
- **Problem:** base64 adds a third, so an 8 MB inline image or blob is about 10.7 MB in one answer, over some clients'
  per-event limit when the answer is a server-sent event.
- **Ruled (D-56 item 2 and 3):** the inline limits are the spec's (the session's limits and `maxBytes`); no answer is
  replaced by `limit.exceeded` for its size, no notification is replaced and no event list is truncated (all three were
  built and withdrawn). Over HTTP an answer over 1 MiB sent before anything else on its stream is one `application/json`
  body (`http.rs` `stream_sse`, `a_large_first_answer_is_a_json_body_and_anything_else_an_event_stream`). The remaining
  case (progress first) is SI-163's open question.

## SI-184 — Contour Editor point selection, hit targets and Delete (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-contour-editor.md`.
- **Entry:** *Spec:* 02 lines 448-449 say "click a stroke to select it and show its anchors; click or marquee to select points" with no radii, order or command for selecting a stroke; `draw.pointSelection.set` (line 1331) cannot name a stroke without anchors; line 457's Delete has no key binding distinct from `edit.delete`. *Decision:* §3 and §4: shown strokes are the object selection plus strokes holding selected anchors; radii anchor 6, handle 5, segment 4 view px, nearest wins, anchor on a tie, front-most between strokes; handles of selected anchors only; invisible strokes only with Show Strokes; a click off every target is the Select click and clears the point selection (two `ui` commands); the marquee is `rect` in drawing units over every stroke; constrain is `add`; Delete and Backspace resolve to `draw.point.delete` while the Contour Editor is active. *Why:* SI-141's radius convention; the object selection already means "selected stroke" for the other selection tools (02 §1.3); one key dispatch serves the window and agents.

## SI-185 — alternate + drag a point (interim, D-40 answer 7) (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-contour-editor.md`.
- **Entry:** *Spec:* line 455 "changes the shape of the two segments connected to it", no command or rule. *Decision:* `draw.point.set` with both handles moved by the drag delta, `handleMode: broken`, the anchor unmoved, so the two adjacent control points follow the pointer. *Why:* D-40's interim; the result is exact to preview and stated in one call an agent can repeat.

## SI-186 — handle drags and what `reset` does (found in M4 C4.4b; decided by ruling D-75 item 4; declared behaviour change of `draw.point.set`)

- **From:** `reviews/M4-design-contour-editor.md`.
- **Entry:** *Spec:* line 454 gives only the alternate handle drag; line 453 says reset "minimises the handle angle to a flat/smooth state"; the kernel's `reset` zeroes both handles. *Decision:* a plain handle drag sends `handleMode: symmetric` (the opposite handle mirrors), the alternate one `broken`; `reset` makes the handles collinear: direction `out - in` normalised, each keeping its length; with both zero, the direction of next anchor minus previous anchor and lengths one third of the adjacent chords (one neighbour at an open end). The builder test `crates/executor/tests/c23_transform.rs` (the `reset` assertion near line 272) is updated with the change. Line 456's "entire selection" is the point selection. *Why:* "independently" in line 454 implies the plain drag is dependent; "smooth" excludes a corner. *Question:* the reading of "flat/smooth".

## SI-187 — Snap to Contour in the gesture and the preview (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-contour-editor.md`.
- **Entry:** *Spec:* line 461 "a dragged point snaps", line 798 "points moved ... snap", line 1338 `snap?: bool = Snap to Contour setting`; nothing on multi-point drags or on feedback. *Decision:* the gesture sends the raw delta with `snap` explicit and the command snaps every moved anchor (SI-070's candidates); the omitted `snap` defaults to the setting; the preview is approximate (within the radius) while a candidate is in range. *Why:* the command owns the snap, so the gesture and the agent's call are one call; a per-sample kernel query would break ADR-0007 decision 1. *Question:* is a kernel-computed snap preview wanted?

## SI-188 — Perspective's handles, side drags and `mapping` option (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-envelope-tools.md`.
- **Entry:** *Spec:* 02 lines 468-470 give corner and side handles without positions or radii, a side drag only with alternate, and "changes the size and angle of the opposite sides symmetrically" without a direction; line 707 gives a `mapping` option no A command sets. *Decision:* §2, §3: handles on the command's own box, re-taken after each commit; 6 px; a plain side drag moves the side; the alternate side drag spreads or closes its corners symmetrically about the midpoint (the larger-coordinate corner follows the drag along the side) and moves both by the perpendicular part, so the adjacent sides tilt as mirror images; constrain ignored on handles; an alternate drag off the handles lassos wherever it starts (the inside has no other meaning here); `mapping` a kernel option (default `auto`) sent with every envelope. *Why:* a symmetric keystone is line 467's change of perspective; one box to draw, hit and map. *Question:* the side rules (another reading moves the opposite side by the mirrored drag) and the option's command.

## SI-189 — Reposition All: handles, the envelope's reference box, locked drawings (found in M4 C4.4b; decided by ruling D-75 item 7; declared behaviour change of `draw.repositionAll.apply`: one map from the current frame's drawing, locked drawings listed in `skippedIds`)

- **From:** `reviews/M4-design-envelope-tools.md`.
- **Entry:** *Spec:* lines 478-480 give Select's box handles and envelope handles at the same positions; A line 261's `corners` names no reference box, and the kernel maps each drawing's own bounds, against "applied identically to every drawing"; line 414 refuses tools on a locked drawing. *Decision:* §4: box handles without modifiers, envelope handles with alternate; `corners` target the corners of the bounds of the element's drawing at the current frame, and that one map applies to every drawing; locked drawings are skipped, the call refused only when nothing can move. *Why:* one transform for all drawings is the purpose (line 477); the current drawing is what the user sees. *Question:* the reference box (the union of all drawings' bounds is the alternative).

## SI-190 — the envelope preview (interim; D-40 answer 8, SI-154 extended) (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-envelope-tools.md`.
- **Entry:** *Spec:* 05 line 399 asks for live views, not their accuracy; the commit's map (02 lines 471-472, SI-070) is not affine. *Decision:* §6: the window maps the kernel's tessellated vertices through its port of the kernel's map in the vertex stage; exact for affine maps, anchor vertices and bitmap corners; approximate between anchors, for pencil widths, text and gradient colours; at most 1 view px on the sample drawing (§9). *Why:* ADR-0007 decision 1; constant per-frame cost. *Question:* as SI-154's. *Accepted limit (ruling D-83 item 4; C44B-R2S-04):* for a vertex within single-precision rounding of a projective map's pole line, the preview's float32 denominator can take the other sign than the kernel's, so that vertex's clamped image points the other way, far outside the view; the commit is the kernel's (`reviews/M4-design-envelope-tools.md` §6).

## SI-191 — the typing run (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-text-tool.md`.
- **Entry:** *Spec:* 02 §12.1 lines 1066-1067 make "a run of typing" one step without defining a run; §13.3 lines 1199-1201 and 1229 equate "click, then `type_text`" with one `draw.text.add` and one step. *Decided:* §3's rule (the input path's keystrokes on one object by one origin, ended by a caret move, a highlight, a format, leaving, undo, redo or a save; no timers; a command is always its own step); the Text row of §13.3 compares on the document, the labels against the two-command sequence. *Why:* answer 2, and §12.1 is the more specific rule.

## SI-192 — glyph metrics without a spec A query (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-text-tool.md`.
- **Entry:** *Spec:* 02 §13 has no caret or line query; answer 3 asked for one by registry addition, which D-57 forbids. *Decided:* the kernel lays out and hit-tests (§5); the window gets the geometry in the scene answer (form 1.2) and the panel the session by `shell.textEdit`; `draw.text.layout.get` is proposed to the user. *Why:* the kernel stays the only layout, the window derives nothing, spec A stays the user's.

## SI-193 — keyboard focus while text is edited in a canvas (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-text-tool.md`.
- **Entry:** *Spec:* 01 §8.4 lines 862-864 name text fields, numeric fields and rename editors, not text edited in a view; 11 line 356 gives `type_text` a widget target only. *Decided:* the editing session is a text field for §8.4 in the window and in the kernel's `key` routing; the editing keys of §4; Escape ends editing; Primary+Z is the document's undo; Cut, Copy, Paste and Select All act on the text; `type_text` without a target types into the caller's session. *Why:* 02 lines 669-675 and 680 need these keys and the headless path needs a target.

## SI-194 — the Text tool's ambiguous mappings (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-text-tool.md`.
- **Entry:** (answer 7). *Spec:* 02 lines 672-676 say "border" and "frame" without geometry; line 681 names "Delete Text Object", which no command carries. *Decided:* §2's hit zones; a frame drag sends `draw.text.set {position}` ("Move Text Object"); a width handle `{width}` or `{width, position}`; a click elsewhere ends editing and acts there; the deletion is `draw.object.delete`, labelled "Delete Text Object" by its handler when every removed object is an empty text object (a declared behaviour change, so an agent's deletion gets it too). *Why:* answer 7's interim, and a label set by the command keeps the three paths equal.

## SI-195 — "the next typed characters" (found in M4 C4.4b; interim)

- **From:** `reviews/M4-design-text-tool.md`.
- **Entry:** *Spec:* 02 lines 677-679: panel changes with nothing highlighted apply to the next typed characters, and text takes the current colour; the format model cannot hold a zero-length run. *Decided:* §6's pending format, set by `draw.textFormat.set {length: 0}` at the session's caret, applied by the next keystroke's commands inside its run; paragraph fields apply to the caret's paragraph. *Why:* no spec A change, and the same command serves the panel and agents.

## SI-196 — where `draw.stroke.set` lives in the GUI (found in M4 C4.4b; interim)

- **From:** C4.4b's last deferred entry (`deferred.json`: "02 §7.1.2 (Contour Editor); §8 (line properties)").
- **Entry:** *Spec:* 02 line 1326 declares `draw.stroke.set` ("Edit Stroke": geometry, pressure, thickness, visibility) and no surface names a control for it; §7.1.2 edits anchors through the point commands. *Decided:* the Properties panel's Tool options page for the Contour Editor shows the line properties of the one selected pencil line or invisible stroke: Line thickness (the one numeric field; disabled for an invisible stroke) and Invisible (a checkbox turning a pencil line invisible and back), each one `draw.stroke.set`; with anything else selected it says to select one line. Geometry and pressure stay agent-only uses of the same command (the Contour Editor's gestures edit geometry with the point commands). *Why:* the Contour Editor is the tool that shows a line's anchors, and the Tool options page is where a tool's per-object settings already live (02 §7.7). *Question:* a Line section in the Properties panel for every selection tool instead.

## SI-197 — the missing-font warning's code (found in M4 C4.4b; decided by ruling D-75 item 9; declared behaviour change)

- **Sections:** 10 §11 (the load-time warnings table, line 958: "Missing font | info | Fallback for display; name kept |
  `text.fontMissing`"), 02 §3.7 (text layout), 02 §13.5 (`draw.text.add`, `draw.text.set`).
- **Problem:** the kernel warned with `drawing.fontMissing` when a text object's font was not installed; 10's table names
  the code `text.fontMissing` with severity info.
- **Decided (D-75 item 9):** the warning is `text.fontMissing`, severity info, emitted by the text handlers'
  layout (`crates/executor/src/commands/draw_text.rs` `bounds_and_fonts`) and listed by `doc.validate`; the text keeps
  the font's name and is displayed with the platform's default face. A **declared behaviour change** for agents that
  matched the old code; no reviewer test pinned it (C4.4b handoff §2). The retained example results were regenerated
  with the change.

## SI-198 — locked and hidden elements under the drawing tools' gestures (found in M4 C4.4b round 1; ruled by D-79 and D-80; interim details)

- **Sections:** 05 §6.6 ("A locked element cannot be picked or edited interactively in the Camera view. Commands
  addressing it by id still act on it"), the model's element `locked` field ("Locked in scene views"), 02 line 414 (tools
  refuse a locked drawing), 02 §1.2 and 04 §10.1 (scene visibility governs the Camera view), 02 §10.7 (Show outline on
  selection, Selection always visible).
- **Problem:** the drawing tools' gestures in the Camera view edited a locked element and an element hidden in the scene
  (findings C44B-R1-02, -03); no single place stated the rule; no code names the hidden case.
- **Ruled (D-79), built:** one rule in the gesture path (`gesture.rs` `interactive_target`), applied to every gesture
  whose commands include an edit (a registry `action`), for every drawing tool and view: a locked drawing is refused in
  both views (`drawing.locked`; Reposition All keeps SI-189's precheck); a locked element is refused in the scene views
  (Camera, Top, Side: `element.locked`) and edited in the Drawing view (D-80: 04 line 572, "Locked elements can still be
  edited in the Drawing View"; 04 §10.4); an element the Camera view does not draw is refused there (`element.hidden`,
  a new code; the element's visibility decides, not whether its drawing has ink: an empty drawing is shown). The
  drawing tools' overlays follow the same visibility (`docs/canvas-format.md` §11.8). The Text tool's session ends when
  its target becomes one of these. Agents addressing an element by id are unaffected. **Ruling D-83 item 3:** the same
  rule holds for every person's contextual edit of the current target whatever the input (a key, a Tool options or
  Properties control, a menu or context-menu item), in the active view (`gesture::person_rule`, applied in the host's
  key resolution and to the window's actions); an agent's direct call is unaffected. **Ruling D-87:** a refused person's
  action is reported the same way whatever the input (a gesture, a key, a native menu item, a context-menu item, a
  panel control): the status line carries the command's label and the refusal's reason (`desktop/src/shell/refusals.ts`
  decides; `command.disabled` by its reason), never a message box.
- **"Selection always visible" (ruling D-85 item 1; finding C44B-R2-01).** 02 line 961: elements selected in the
  Timeline or the Exposure Sheet are displayed in the Camera view even if hidden; the kernel keys the exception on those
  selections (contexts `timeline` and `xsheet`, element entries; a cell selection selects cells, not their element).
  **A staging selection** (the Camera view's own element selection) keeps its element displayed too: the selection
  display options of 02 §10.7 already follow it (SI-153, CV5), and an element selected in the view must not vanish from
  the view it is selected in. **Displayed content is editable** by the drawing tools, in the Camera view, as any drawn
  element: the option displays the element, and the interactive-target rule follows what the view draws.
- **Interim readings (confirm or specify):** `element.hidden` is the code of the hidden case; with only "Show outline
  on selection" a hidden element's outline is displayed but not editable; the staging selection counts for "Selection
  always visible" as well as the Timeline's and the Exposure Sheet's.

## SI-199 — geometry beyond a perspective map's vanishing line (found in M4 C4.4b round 2; ruling D-83 item 4; a question for the user)

- **From:** `reviews/M4-design-envelope-tools.md` §6; finding C44B-R2S-04.
- **Entry:** *Spec:* 02 lines 468-473 (the Perspective tool) and SI-070 do not say what happens to a point the
  projective map sends to infinity (on or beyond the map's vanishing line, where its denominator is zero or changes
  sign). *Today:* the kernel clamps the denominator away from zero with its sign (`Envelope::apply`, 1e-12), so such a
  point lands at a very large coordinate and the stroke through it is committed with it. *Question:* should the kernel
  refuse an envelope apply that would carry any of the selection's geometry onto or beyond the vanishing line (a
  precheck naming it), instead of clamping? No change until answered.

## SI-200 — a lock file kept open by another program (found in M4 C4.4b round 3; ruling D-86 item 1; interim, a question for the user)

- **From:** `reviews/M4-design-lock-takeover.md` §2 (I3, I4) and §4.1; finding C44B-R3S-01.
- **Entry:** *Spec:* 10 §8.6 (LOCK-01 to LOCK-03) and 11 §10 name no outcome for a lock file that a program outside the
  protocol (a virus scanner, an indexer, a backup tool) keeps open so that a stale lock cannot be replaced. *Decided:*
  the opener decides for at most 12 s (`ACQUIRE_BOUND`), then refuses the open with the existing code `fs.ioError`,
  `details: {reason: "lockFileInUse", path}`, leaving the project and its lock unchanged (an arbitration file already
  proved abandoned may be left scheduled for deletion; ruling D-89 item 1); the window names the file and offers Try
  Again.
  *Question:* should 11 §10 have a dedicated code (for example `project.lockFileInUse`) instead of `fs.ioError` with a
  reason? D-57 keeps the existing code until the user says.

## SI-201 — transfer options: two vocabularies, conflicting defaults, three stores (found in M5 C5.1 planning; interim)

- **Sections:** 01 §6.3 lines 534-552 and §7.3 (`edit.pasteSpecial.timeline`, `edit.cutSpecial.timeline`,
  `edit.dragDrop.timeline`); 04 §11.14 lines 756-785, §17.3 lines 1363-1372, §17.4 (`timeline.transferOptions.set`,
  `.get`, `cell.range.move`, `cell.clipboard.*`).
- **Problem:** one option set per operation (paste special, cut special, drag and drop) is described twice, with
  different names (`createDeleteExposure` / `exposure`, `extendExposures` / `autoExtend`, flat peg keys / `pegKeys`)
  and different defaults: 01 has *Overwrite existing drawings* and *Update colours* on, 04 has both off. The kernel
  holds three stores: the 01 preference keys, the session memory of `edit.cutSpecial` / `edit.pasteSpecial`
  (`edit_options`), and the defaults of `cell.range.move` / `cell.clipboard.*` (04's).
- **Interim decision (rulings E-13 and E-19):** one store per operation, the 01 §7.3 preference key (persisted per
  user, as 04 line 759 requires), kept **field by field**: the members that were set (by `prefs.set`,
  `timeline.transferOptions.set`, or a special command with `remember`; confirming the dialog sets every member it
  shows). `timeline.transferOptions.*` and `edit.*Special` read and write it, each in its own names (a fixed mapping).
  A member never set is read from its family's default, two named tables side by side in
  `crates/executor/src/commands/transfer_options.rs`:

  | Member | `EDIT_DEFAULTS`: 01 §6.3, read by `edit.cutSpecial`, `edit.pasteSpecial`, paste special again, `prefs.get` | `CELL_DEFAULTS`: 04 §11.14 / §17.3, read by `cell.clipboard.set`, `cell.clipboard.apply`, `cell.range.move`, `timeline.transferOptions.get`, the drag-and-drop set |
  |---|---|---|
  | overwrite existing drawings | on | off |
  | update colours | on | off |
  | the other ten members | as 04 | as 01 (the two tables agree) |

  A member set by either family governs both (setting *overwrite existing drawings* on through `prefs.set` turns it
  on for `cell.clipboard.apply` too); `prefs.reset` sets no member, so each family returns to its own default. With
  nothing stored the two families differ in exactly those two members (`c51_timeline`
  `e5_with_nothing_stored_the_two_family_default_members_are_the_stated_difference`); with every member stored the
  special and structured commands are equal (`e5_with_every_member_stored_the_special_commands_equal_the_cell_forms`).
  The plain commands do not read the store (ruling E-17, SI-213). `cell.clipboard.set {cut: true}` records the set it
  applied on the clipboard, as `edit.cutSpecial` does (ruling E-20).
- **Reviewer tests on each side (unchanged; none edited):** 01's defaults are pinned by
  `c12_r3_contracts` (the fresh `edit.pasteSpecial` pass: overwrite on), `c41/settings.rs`
  `a_partial_object_is_merged_over_the_present_value` (reset returns *overwrite existing drawings* to on) and
  `c41_r3_review` `composites_atomic_roundtrip_and_stale_members` (the `prefs.json` defaults). 04's are pinned by the
  `cell.*` tests that paste without options and expect new drawings: `c31_r2_persistence` r04, `c31_r3_binary`
  `three_distinct_blobs…`, `c31_r4_closure` `colliding_projects…`, and the builder's `c31_round2` r06 and
  `c31_round3` r02. The user's answer changes one of the two constants (and, for 04's, `prefs.json`'s defaults with
  it); the test `the_two_default_tables_differ_in_two_members_and_the_fallbacks_follow_them` prints the two members.
- **Question:** which defaults hold, 01 §6.3's or 04 §11.14's?

## SI-202 — one state reached by two or three commands (found in M5 C5.1 planning; interim)

- **Sections:** 01 §12.2 lines 1063-1067 (`app.frame.set`, `app.frame.move`, `app.currentElement.set`,
  `app.currentElement.move`); 04 §17.4 (`timeline.currentFrame.set`, `.move`, `xsheet.currentCell.set`,
  `element.current.set`, `.move`, `timeline.playbackRange.set`, `element.timing.set {loops}`); 09 §2.8 lines 173-188 and
  §11 (`playback.range.set`, `playback.range.mode.set`); 05 §19.3 (`anim.loop.set`).
- **Problem:** the current frame, the current element, frame and element stepping, the playback range and an element's
  loops each have two or three commands. The playback-range rules differ: 04 line 669 clamps out-of-range values; 09
  lines 185-188 move the other end when a start passes the end (or an end the start) and remember the last free values.
- **Interim decision:** one kernel state each; every command reads and writes it and raises the same events. For the
  range both rules apply where they do not conflict: a start past the end moves the end (and the reverse), then values
  are clamped to 1..scene length, and the clamped values are returned. Which command each surface sends:
  `reviews/M5-C5.1-plan.md` §3 and §6.3 (the Timeline sends the 04 commands; the keymap and toolbar keep `app.frame.*`).
- **One difference the pair keeps (rulings E-27, E-30):** out of range, `timeline.currentFrame.set {frame}` clamps any
  integer to 1..scene length and answers `clamped: true` (09 line 139; spec A line 478: "clamped to 1..scene length"),
  while `app.frame.set {frame}` refuses with `arg.invalid` (spec A line 57 states its range, `frame: int (1–scene
  length)`; M1's builder tests `c12_policy` and `c12_kernel_state` pin the refusal). In range the two write the same
  state and raise the same events.
- **Question:** confirm, or name one canonical command per state (and whether `app.frame.set` should clamp too).

## SI-203 — the 04 Timeline settings and the 01 §7.3 preference keys (found in M5 C5.1 planning; interim)

- **Sections:** 04 §5.1 lines 298-317 (nine colour categories and their defaults), §11.4, §11.8, §17.4
  (`element.typeColour.set`, `.get`, `timeline.timeDisplay.set`, `timeline.backgroundColour.set`,
  `timeline.singleCellSelection.set`); 01 §7.3 (`interface.elementColours.*`: ten keys, bone separate from skeleton,
  other default colours; `interface.timeMeasurement`; `interface.background.timeline`;
  `timing.timeline.singleCellSelection`).
- **Problem:** each setting has a preference key and a 04 command; the category colours differ in categories and in
  default values, and `element.typeColour.set` writes its own session map today (`TimelineState.type_colours`).
- **Interim decision (rulings E-6, E-16):** one home, the 01 §7.3 keys with 01's defaults (01 states defaults, 04 §5.1
  "recommended" values); 04's categories map onto them (drawings → drawing, also annotation; images, sounds, pegs,
  media, cameras, effects, effect parameters one to one; **skeletons → the skeleton and bone keys together**, and
  `element.typeColour.get` reports the skeleton key; a bone element's colour is the bone key). `element.get`'s
  `effectiveMarkerColour` and `element.typeColour.get` report the effective preference value. The Preferences dialog
  edits the keys with `prefs.set` (ruling D-40 answer 1); the 04 commands are agent-only structured equivalents of
  the same keys. Both default tables stay here for the user: 04 §5.1 (drawings `#9DC3E6`, images `#A9D18E`, sounds
  `#F4B183`, pegs `#C9A0DC`, skeletons and bones `#E6B9B8`, media `#FFE699`, cameras `#BFBFBF`, effects `#F8CBAD`,
  effect parameters `#FBE5D6`) and 01 §7.3 (in `prefs.json`).
- **Question:** which defaults hold (04 §5.1's or 01 §7.3's), and is bone its own category?

## SI-204 — where the playback range is saved (found in M5 C5.1 planning; interim)

- **Sections:** 09 §2.8 line 175 ("saved in the project"); 10 §4.3 (the scene object has no playback-range field),
  §6.12 (session state).
- **Problem:** as SI-085 for the light table: a document property would be undoable, but playback commands are not
  undo steps (04 §17.4, 09 §11).
- **Interim decision:** per scene in the project's `session.json` (mode, start, end, the last free values), written on
  save and close, outside revisions and undo.
- **Question:** add a field to the scene (10 §4.3) and accept undo, or confirm session state.

## SI-205 — Timeline and Exposure Sheet gestures have no `pointer` form (found in M5 C5.1 planning; interim)

- **Sections:** 11 §6.4 line 354 (`pointer` addresses a view), §7.6; 04 §17.1 item 5 (gestures become commands).
- **Problem:** ruling D-32's headless replay of a window gesture has no MCP form for the Timeline.
- **Interim decision:** agents send the structured commands; the window's Timeline gestures are interpreted by one
  kernel function given the window's layout at the press, and the headless replay calls the same function with the
  window's recorded samples and layout (exact, no tolerance).
- **Question:** should `pointer` accept `view: "timeline"` and `"xsheet"`?

## SI-206 — `timeline.view.set` has no vertical position (found in M5 C5.1 planning; interim)

- **Sections:** 04 §11.5, §17.4 (`timeline.view.set {zoomLevel, firstFrame, revealElementId}`).
- **Interim decision:** the vertical scroll position is the window's own; `revealElementId` scrolls that row into view
  in every open Timeline.
- **Question:** add a first-row parameter, or confirm.

## SI-207 — playback frames for the window's views (found in M5 C5.1 planning; interim)

- **Sections:** 04 §17.4 line 1466 (`timeline.currentFrame.changed` throttled to at most 10 per second during
  playback); 09 §2.1 (every working view plays).
- **Interim decision:** the window's views follow every played frame through a host-only notice (ruling D-57: never sent
  to an MCP client, carrying only what `playback.state.get` answers); agents get the throttled event.
- **Question:** confirm.

## SI-208 — undo labels of the Timeline's drags (found in M5 C5.1 planning; interim)

- **Sections:** 04 §11.10 lines 723-724 (each drag one step), §17.4 (no labels).
- **Interim decision:** a drag's step carries its command's registered label; the D-23 rows assert it.
- **Question:** state labels in 04 if others are wanted.

## SI-209 — the playback rate is a user preference without a key (found in M5 C5.1a design; interim)

- **Sections:** 09 §2.6 line 161 ("persisted as a user preference"); 01 §7.3 (no playback key).
- **Interim decision:** `playback.rate.set`'s setting is kept per user in the settings store, as the tools' settings
  are (ADR-0021 decision 13), not as a 01 §7.3 key.
- **Question:** add a key to 01 §7.3, or confirm.

## SI-210 — no query reads the Timeline view (found in M5 C5.1a design; interim)

- **Sections:** 04 §17.4 (`timeline.view.set` only), §17.1 item 1 (everything a user can see is readable).
- **Interim decision:** `timeline.view.set` with no parameters changes nothing and answers `{zoomLevel, firstFrame,
  lastFrame}`; the window follows an agent's change through a host-only notice carrying the same values.
- **Question:** add `timeline.view.get`, or confirm.

## SI-211 — the Timeline's modifier roles (found in M5 C5.1a design; interim)

- **Sections:** 04 §11.8, §11.13 line 751, §16, §18 #7 ("copy modifier", "link modifier", "single-cell modifier",
  "extend / toggle modifier", left to design).
- **Interim decision:** extend Shift; toggle Primary; single cell Alt (Option); copy Primary on Windows and Linux, Alt
  (Option) on macOS; link Shift+Primary on Windows and Linux, Alt+Primary (Option+Command) on macOS; one table in
  `crates/executor/src/timeline-layout.json`, read by the kernel and the window.
- **Question:** confirm or specify.

## SI-212 — Delete on cells: 01 §6.2 against 04 §13.17 for the Timeline (found in M5 C5.1a; superseded)

- **Superseded by SI-213** (ruling E-17 withdrew ruling E-14: the plain commands stay as built since M3).

## SI-213 — plain Cut, Paste and the Timeline's Delete: 04 against 01 (found in M5 C5.1a; ruling E-17; a question for the user)

- **Sections:** 04 §13.16 (Cut removes the cells and shifts the following ones earlier when the cut-special
  "create/delete exposure" option is on; Paste inserts per the paste-special options and overwrites same-named drawings
  only with "overwrite existing drawings"), §13.17 and §18 #8 (the Timeline's Delete follows the cut-special option),
  §11.14; 01 §6.2 lines 519-523 (Cut removes the selection and places it on the clipboard; Delete in cell context clears
  the cells).
- **As built since M3 (ruling E-17):** the plain commands follow 01 with fixed behaviour: `edit.cut` clears the cut
  cells, `edit.paste` writes over the destination cells and overwrites same-named drawings, `edit.delete` on cells
  clears them in both views; none reads the option sets. The drawing lock applies to them all the same (ruling E-36,
  04 lines 1074 and 1123, ruling D-80): `edit.paste` refuses with `drawing.locked` when a destination cell exposes a
  locked drawing, as the special form with the exposure option off does; Cut and Delete remove exposures, for which the
  spec states no lock rule. The special and structured commands follow 04's option sets
  (`edit.cutSpecial`, `edit.pasteSpecial`, paste special again, `cell.clipboard.set`, `cell.clipboard.apply`,
  `cell.range.move`, `cell.range.delete {shift}`), with the 04 family's default table of SI-201 (ruling E-19).
- **Pinned by reviewer tests:** `c12_r2_contracts::cross_bank_cell_paste_cannot_overwrite_a_locked_drawing`,
  `c31_r1_contract::generic_paste_bridge_overwrites_opaque_drawing_properties`,
  `c31_r2_variants::r13_generic_overwrite_clone_group_preserves_full_drawing_and_locked_refusal`,
  `c31_r2_variants::r05_generic_cut_clears_notes_and_retimes_remaining_notes`,
  `c12_r3_contracts::fresh_cell_paste_checks_target_type_and_locked_drawing_before_commit`; and the builder's
  `crates/executor/tests/c51_timeline.rs::e5_with_every_member_stored_the_special_commands_equal_the_cell_forms` and
  `::e5_with_nothing_stored_the_two_family_default_members_are_the_stated_difference` state the differences.
- **What a person does today for 04's behaviour:** Edit › Cut Special and Paste Special (their options dialog), whose
  results equal the structured commands'.
- **Question:** should the plain commands follow 04's options, or does 01 §6.2's fixed behaviour stand (and 04 §13.16-
  §13.17 change)?

## SI-214 — `timeline.playbackRange.changed` names no scene (found in M5 C5.1a round 1; ruling E-24; interim)

- **Sections:** spec A line 481 and 04 line 1467 (`timeline.playbackRange.changed` payload `{mode, start, end}`);
  spec A line 886 and 09 §11 (`playback.range.changed` payload `{sceneId, mode, start, end}`); 09 lines 175, 185-188
  (a range per scene); SI-202 (one state, the same events).
- **Problem:** ruling E-24 raises both range events when `playback.range.set` or `.mode.set` changes a scene that is
  not the current one. `playback.range.changed` names that scene; `timeline.playbackRange.changed` cannot, so a
  subscriber reading it alone takes another scene's range for the current scene's.
- **Interim decision:** both events are raised with the payloads spec A defines; the Timeline (which shows the current
  scene) reads `timeline.playbackRange.get` again on the Timeline event, which answers the current scene's range, so it
  draws nothing wrong; agents are pointed at `playback.range.changed` for the scene.
- **Question (a spec A addition, D-57):** should `timeline.playbackRange.changed` carry `sceneId`, or be raised for the
  current scene only?

## SI-215 — a command that needs the system fonts before they are read (found in M5 C5.1a CI; ruling E-43; interim)

- **Sections:** 11 §10 (generic codes), 11 P5 (never block), 02 §3.7 lines 215-216 (a missing font displays with a
  fallback and keeps its name), SI-020 (`command.timeout`), SI-111 and SI-120 (reasons on it),
  `reviews/M5-design-font-scan.md`.
- **Problem:** text layout needs the list of the machine's fonts, read once per process from the font folders. On a
  slow disk the read can outlast a command's budget; a command that lays out text then waited without bound and was
  cancelled by the watchdog with an answer that named no cause.
- **Interim decision (ruling E-43):** a command that needs the font list waits for it at most 20 s, then answers
  `command.timeout` with `details.reason: "fontsLoading"` and a hint to retry in a few seconds, before it changes
  anything; a retry after the read succeeds. A command never lays out text with a partial list, and a command that
  involves no text never waits. The window shows that the system fonts are being read on its status line.
- **Question:** confirm, or define a dedicated code (for example `fonts.notReady`) in 11 §10.

## SI-216 — Show Timeline Selection as one reference for the menu, the key and an agent (M5 C5.1b; interim)

- **Sections:** 04 line 581 and line 655 (Show Timeline selection scrolls so the selected element is visible), 04 §16
  line 1256 (a single-key default for it), the `timeline.view.set` row (`revealElementId?: id`), 01 §8.4 (keys), 11
  §7.6 (an agent's `key` dispatches as a person's key does).
- **Problem:** the item reveals "the element selected in any view", which a fixed key binding or menu reference cannot
  name. The window filled in the current element before sending, so the menu declared one reference and sent another
  (D-38), and an agent's `key` (the kernel runs the binding) revealed nothing.
- **Interim decision:** `revealElementId: null` reveals the current element's row; absent still only reads the view.
  The Element menu item and the default key `/` (global) both send `{revealElementId: null}`, and the window sends what
  it declares. No new member: `null` was already accepted (the parameter is optional) and meant "absent".
- **Question:** confirm `null`, or add an explicit form to the `timeline.view.set` row (for example
  `reveal: enum "selection"`); and confirm the key.

## SI-217 — The undo history's memory bound has no value in the specification (M5 C5.2a; interim)

- **Sections:** 01 §6.1 ("at least 200 steps; beyond that, unlimited subject to a memory bound, the oldest steps
  discarded first"), 01 §7.3 (the preferences: none names the bound; `display.cacheMemoryPercent` is the display
  caches').
- **Problem:** the bound is required but has no value or preference, so the history was bounded by its step count
  alone (1,000 steps), whatever their size.
- **Interim decision (rulings E-51, E-60):** a fixed 1 GiB. Each step's size is measured from its patch when it is
  recorded (the serialised length of its values and pointers; for a snapshot step, the entries before and after do not
  share); while the total passes the bound the oldest steps are discarded, never below 200; the 1,000-step limit stays;
  when 200 steps alone pass the bound they are kept and stderr says so once per history.
- **Question:** confirm 1 GiB, or name a preference for it in 01 §7.3 (an absolute size, or a share of memory as
  `display.cacheMemoryPercent` is).

## SI-218 — The static light table has two command families for one panel (M5 C5.2; interim)

- **Sections:** 04 §15 (the static light table, a panel of the Exposure Sheet; `xsheet.lightTable.*`, `xsheet.panel.set
  {lightTable}`), 02 line 1188 (the same panel by `drawAid.staticLightTable.*` and `drawAid.staticLightTablePanel.set`),
  02 §10.4 (how the Drawing view draws the entries; the shade toggle), SI-126 (the interim panel of M4).
- **Problem:** two families name the same panel and the same entries.
- **Interim decision (ruling E-57):** one panel, in the Exposure Sheet, whose window sends the `xsheet.lightTable.*`
  family; the M4 interim controls leave the Drawing view's aid section; `drawAid.staticLightTable.*` and
  `drawAid.staticLightTablePanel.set` stay as agent-only structured equivalents of the same state, with a one-state test
  per pair.
- **Question:** keep both families as equivalents, or retire one of them from spec A.

## SI-219 — Splitting a sound placement by inserting cells inside it (M5 C5.2a; deferred to M8 C8.1)

- **Sections:** 04 §13.20 (insert cells, insert blank and delete blank are available on sound columns), 10 §4.14 (a sound
  column's cells derive from its placements: `startFrame`, `stopFrame`, `inPoint` / `outPoint` in seconds, `loops`, the
  mouth track), 07 §1.2.
- **Problem:** inserting cells strictly inside a placement means splitting the sound in two: the second part needs its
  own placement with an in point in seconds (the frame rate and the loops), and a lip-sync track split in two. 04 says
  nothing of how; the placement model is 07's, built in M8.
- **Interim decision (ruling E-67 B):** insert cells and insert blank move the placements that start at or after the
  insertion later, delete blank moves the following ones earlier (the mouth track's `producedFor.stopFrame` with them);
  an insertion strictly inside a placement is refused with `cell.notApplicable` (`reason: splitsSound`, `owner: M8
  C8.1`), and its precheck agrees (it is not offered).
- **Question:** what inserting cells inside a sound does (split it, move all of it, or refuse), for M8.

## SI-220 — A media column's cells: 04's drawing bank and 10's sequences (M5 C5.2a; interim)

- **Sections:** 04 §14.1 (each drawing, image, annotation and media element owns a drawing bank), 04 §2.5, §13.20 (media
  takes the exposure commands of an image column), 04 line 43 (a cell's label references a drawing, image or media
  item), 10 §4.15 (a media element has `sequences`, each `{assetId, startFrame, stopFrame, linkOffset}`: no bank, no
  exposure runs, no cell notes), SI-088.
- **Problem:** 04 describes media like image columns with a bank of items; 10 stores linked sources played over frame
  ranges. The exposure commands need a cell identity: what a media cell "holds".
- **Interim decision (ruling E-67 A):** a media cell holds a frame of a linked source (the asset and its source frame,
  from the sequence covering it). The exposure commands work on those cells as on an image column's, a source frame
  standing for a drawing, and the result is stored as sequences, one per run of consecutive source frames (a frame held
  two frames is two one-frame sequences); a run keeps the ID of the stored sequence it continues. Columnate lays out the
  frames of the column's source, named by their number (`firstDrawing: "5"`); its last frame is not checked against the
  source's length, which is unknown until M10 (`sourceLength`). The commands 04 §13.20 does not give media (change label,
  rename, duplicate, clear, lock, paste as new drawings, notes, the light table) refuse it with `cell.notApplicable`.
- **Question:** whether a media element owns a bank (04 §14.1) or plays sources (10 §4.15), and what its cells name.

## SI-221 — The dialog rule for an agent's `ui` commands (11 §6.4, lines 237 to 241)

- **Sections:** 11 §6.4 lines 237-238 (while the user is mid-gesture, a text field being edited or a modal dialog open,
  agent mutations wait then fail with `ui.busy`) and lines 240-241 (with a dialog the user opened, agent `ui`-kind
  commands that would change focus fail with `ui.modalOpen`; document commands that do not conflict still run).
- **Problem:** the two statements overlap for a `ui` command that changes no focus (the seven `xsheet.*` commands,
  which set display options, panels, widths and light-table items) under a dialog: "agent mutations wait" would hold it,
  the focus rule would let it run. The C5.2 plan said the seven follow the dialog rule; the C5.2a handoff said they run.
- **Interim decision (ruling E-70, kept as M4 built it, ruling D-12):** under a dialog the user opened, an agent's
  focus-changing `ui` command is refused (`ui.modalOpen`), its actions and jobs wait, and a `ui` command that changes no
  focus runs; mid-gesture, every agent command that writes state waits then answers `ui.busy`.
- **Question:** whether "agent mutations" in line 237 includes `ui`-kind commands that change no focus.

## SI-222 — The revision log's retention against its memory (M5 C5.2a; interim decided by ruling E-77)

- **Sections:** 10 AG-09 (line 1117: `doc.diff` from any base back to the last save and at least the last 10 000
  transactions; older bases fail with `doc.diffUnavailable`), D11 (line 1252), line 1060 (`doc.diffUnavailable` with
  `details.oldestRev`).
- **Problem:** every commit rebuilds the document's derived data (M11 C11.1's ticket, E-44), so a record that keeps a
  whole earlier document (a checkpoint restore, its undo and redo: the document in `back`) holds megabytes on a large
  drawing; 10,000 such records would hold tens of gigabytes.
- **Interim decision (rulings E-73 item 3, E-77):** the log is bounded by memory (256 MiB of what its records hold alone,
  by the estimate of `crates/executor/src/heap.rs`): kept `before` documents are released first (only speed is lost),
  then the oldest records whole, never the newest. A base older than the oldest kept record answers
  `doc.diffUnavailable` with `oldestRev`, the spec's error for an older base; in a session of large whole-document
  records that can come before the last save or the last 10 000 transactions. Ordinary changes (patches) are small: the
  bound is reached by them only after far more than 10 000 transactions.
- **Question:** whether the retention of 10 AG-09 yields to a memory bound for records that keep whole documents, or the
  records keep a lighter form (until M11 shares the derived data, the cost cannot otherwise be lower).


## SI-223 — The Cells panel's slider: the views follow at the release (M5 C5.2b; decided by ruling E-58's alternative)

- **Sections:** 04 §6.2 (the drawing slider: "moving it substitutes the drawing in the selected cell(s) live, and the
  name field and preview follow"), line 383; ruling E-58 (one `cell.label.set` at the release, one undo step).
- **Problem:** "live" in the views needs the views to draw a substituted drawing before the substitution is committed.
  The views draw the kernel's scene (`canvas_scene`), and no path draws a cell with another drawing than the one the
  document exposes; a commit per step would make one undo step per step, against E-58.
- **Decided (E-58's alternative):** during the drag the Cells panel's name field and preview follow each step; the
  release sends one `cell.label.set` and the views follow it; Escape cancels. A known limit, for the user: a preview
  path in the views (a scene drawn with one cell's drawing replaced, not committed) would make the substitution live.
- **Built:** `desktop/src/panels/CellsPage.tsx`; `CellsPage.test.tsx`; the D-39 row "Cells panel › slider".
## SI-224 — A refusal shown to a person on the status line cannot be read by an agent (M5 C5.2b round 3; ruling E-88; interim)

- **Sections:** 01 §9.1 (the status bar's five segments: description, context, pointer, playback, agent indicator;
  "other panels may have their own status lines"); 01 line 1162 (`ui.statusBar.get`: `{visible, description, context,
  pointer, playback, agentIndicator}`); 01 §9.5 (message conventions); ruling D-87 (a refused person's action is
  reported on the status line); ruling E-32 and E-82 item 4 (a window drag whose target changed meanwhile is refused
  with the `timeline.targetChanged` line, and nothing is sent).
- **Problem:** the window shows a refusal of a person's action (a refused command, a window drag refused because what
  it dragged changed meanwhile) on the status line at the left end of the status bar. That line is not one of 01
  §9.1's segments and not a member of `ui.statusBar.get`, so an agent cannot read a refusal shown to the person; a
  refused window drag sends nothing, so the kernel holds no trace of it either. Found by the C5.2b round 3 live check:
  `ui.statusBar.get` answered `description: ""` while the refusal was visible (`description` is the long description
  of the item under the pointer, correctly empty).
- **Interim decision (ruling E-88):** as built since M4 C4.1: the status line is the window's own, outside the six
  members; `description` keeps 01 §9.1's meaning; no code change.
- **Question (a spec A addition, D-57):** should the status line be a segment of 01 §9.1 and a member of
  `ui.statusBar.get` (for example `message: {text, kind, code}`), so an agent can read what the person was told?

## SI-225 — The Element panel's transform values: keyed (04) or static (05) (M6 C6.1 plan; interim)

- **Sections:** 04 §6.1 lines 336-337 ("Values apply to the current frame; changing a transform value creates or updates a
  keyframe on the element (semantics and the transform commands in 05)"); 05 §8.1 lines 567-585 ("Rotation … Static
  rotation", "Offset X / Y / Z … Static position", "Scale X / Y … Static scale"), §8.2 lines 587-606, and line 605
  ("Per-keyframe values … are edited in the motion point properties (§9.4) and the function editor (§11)").
- **Problem:** the two sections give the same fields opposite meanings; 04 defers the semantics to 05.
- **Interim decision:** 05's: the Properties panel's transform fields edit static values
  (`anim.transform.set {target: "static"}`) and never key; keys come from the keyframing tools, the keyframe commands,
  the motion point properties and the function editor.
- **Question:** confirm 05, or should the panel key at the current frame (and then which channels: the field's only)?
- **The hint's wording (ruling F-5; 05 gives none; M6 C6.1b):** where a field's channel is animated at the current frame
  (its animated value from `anim.evaluate {include: ["animated"]}` is not the channel's identity, F-19 item 1), the
  field carries one line: "Static value; the animation adds *d* at this frame." (offsets, rotation, skew, a peg's
  pivot; *d* in the field's display unit and suffix) or "Static value; the animation multiplies it by *f* at this
  frame." (scale). An element's rotation and scale pivots are static only and carry none.

## SI-226 — Where the scene views' display options persist (M6 C6.1 plan; interim)

- **Sections:** 05 §4 line 366 ("persisted with the user settings (not the project)"), lines 369-379, line 1428
  (`fx.allEffects.set` shows effects); 01 §7.3 (`display.smoothMotionPaths`, `display.smoothToolOverlays`; no key for
  the other six).
- **Problem:** two of the nine options have 01 §7.3 keys; six have none; one (`effects`) belongs to 06's command.
- **Interim decision:** `anim.display.smoothPaths.set` and `.antialiasToolOverlays.set` read and write the two 01 keys
  (one state with `prefs.set`); the six others are kept per user in the settings store, as SI-209 keeps the playback
  rate; `anim.display.get`'s `effects` reports `fx.allEffects.set`'s value (true by default; the command is M7's).
- **Question:** add the six keys to 01 §7.3, or confirm the settings store.

## SI-227 — The Top and Side views' scale, scene points and depth (M6 C6.1 plan; interim)

- **Sections:** 05 §3.3-§3.4 lines 330-343, §3.5 line 347, line 1234 (`anim.view.coords.get {depth?: number = 0}`);
  11 §7.6 line 354 (`pointer` spaces `view|drawing|scene|camera`); 05 §3.2 line 322 (drawing tools work in the Camera
  view).
- **Problem:** the orthographic views' scale at zoom 100 % is not given; a `pointer` event has two coordinates, so a
  `scene` event in an orthographic view needs a reading; `depth` is defined for the Camera view only; whether drawing
  tools work in the Top and Side views is not stated.
- **Interim decision:** at zoom 1 a Top or Side view shows the pixels per field the Camera view shows the table plane
  through the default camera at zoom 1 (output width ÷ 12, 05 §1.2), centred on the scene origin; pan, zoom and rotation
  are the generic `view.*` state. A `scene` event's `x` and `y` are the scene values of the view's horizontal and
  vertical axes (Top: X and Z; Side: Z and Y). `depth` is the coordinate along the viewing axis (Camera: Z; Top: Y;
  Side: X). Drawing tools and `draw.viewMapping.get` refuse in the Top and Side views; `pointer` refuses `drawing` and
  `camera` spaces there.
- **Question:** confirm, or state the scale and the readings.

## SI-228 — Switch active view: two descriptions, two commands, one state (M6 C6.1 plan; interim)

- **Sections:** 01 §4 lines 310-312 (the previous type; the left type's zoom, pan and rotation stored and restored);
  05 §3.1 lines 306-308 (slots A and B, each storing view type, zoom, pan and view rotation; first use copies the
  current state to both); 01 §12.2 `view.type.set {type: "previous"}`; 05 line 1232 `anim.view.slot.select`. SI-143.
- **Problem:** the two sections describe one toggle in different terms; two commands reach it.
- **Interim decision:** one slot state per view window (05's A and B); `view.type.set {type: "previous"}` is
  `anim.view.slot.select {slot: "other"}`; a plain `view.type.set {type}` changes the active slot's type.
- **Question:** confirm, or name one command.

## SI-229 — The per-node motion-path display: storage and read-back (M6 C6.1 plan; interim)

- **Sections:** 05 §4 line 371 ("each peg's own path-display toggle in the Timeline"), line 1230
  (`anim.node.pathDisplay.set`, kind `ui`, no undo); 05 line 1235 (`anim.node.get` members); 04 (no Timeline control
  named).
- **Problem:** a `ui` command with no undo changes a per-node setting; no query returns it; 04 names no control.
- **Interim decision:** kernel session state per scene, saved in `session.json` (as SI-204's playback range); the
  views draw the paths the scene answer gives; the Timeline shows a switch on transformable rows.
- **Question (a spec A addition, D-57; not built):** add `pathDisplay: bool` to `anim.node.get`'s result (and to
  `timeline.rows.list`'s rows), or state where it is read.

## SI-230 — The two hierarchy families' rules (M6 C6.1 plan; interim)

- **Sections:** 05 §7.2 lines 526-534 (Add parent peg at the level of the top-most selected node; Attach to next object
  = the closest peg or effect above at the same level, else `anim.noAttachTarget`; Detach places the node "directly
  above its former parent"; `keepWorld` for commands only), line 1430 (`anim.peg.create` equivalent to
  `element.create`); 04 §9.2 (`element.parent.set {nearest}`, `element.parent.remove`), §2.7
  (`element.parentPeg.create`).
- **Problem:** the families overlap with partly different words for the target and the placement.
- **Interim decision:** one operation that both families call; 05's target and placement rules wherever 04 is silent;
  `keepWorld` only on the 05 commands; a test reads each state through both families.
- **Question:** confirm that the families are equivalents, or retire one from spec A.

## SI-231 — Snap last keyframe: 01's key description against 05 §6.5 (M6 C6.1 plan; interim)

- **Sections:** 01 §7.3 (`staging.keyframes.snapLastFrame`: "Snap the last keyframe to the last frame (05)"); 05 §6.5
  lines 496-500 (the newly created last motion keyframe takes the X and Y of the keyframe before it).
- **Problem:** the two describe different behaviours for one toggle.
- **Interim decision:** the 01 key stores the toggle (`anim.snapLastKey.set` writes it); the behaviour is 05 §6.5's.
- **Question:** confirm 05's behaviour and correct 01's description.

## SI-232 — The selection display: three commands and two stores for one state (M6 C6.1 design note 3; interim)

- **Sections:** 02 §10.7 lines 959-961 (`drawAid.selectionDisplay.set`: outline on selection, box highlighting, keep
  selection visible); 01 §7.3 (`staging.selection.boxHighlight`, `.alwaysVisible`, `.outline`); 05 §16 and line 1311
  (`anim.prefs.set {boxHighlighting, keepSelectionVisible}`), line 1429 (`anim.prefs.*` write the 01 keys).
- **Problem:** since M4 the Camera view reads the drawing aids' session copy set by `drawAid.selectionDisplay.set`; the
  01 keys exist and nothing reads them; `anim.prefs.set` writes two of them.
- **Interim decision (pending the orchestrator's ruling):** `anim.prefs.*` read and write the 01 keys (05 line 1429), one
  state with `prefs.set`. The aid and the keys stay two stores as M4 left them: the views follow the aid. Unifying them
  (the keys as the one home) would change the views' default for *selection always visible* from off (the aid, built
  with 02 §10.7's default) to on (01 §7.3 and 05 §16; SI-117 says 01 governs), so it is put to the orchestrator first.
- **Question:** confirm that 02's aid and 05's preferences are the same setting.
- **Ruling F-15 (orchestrator, M6 C6.1a):** one state. The 01 §7.3 keys are the home; `drawAid.selectionDisplay.set`,
  `anim.prefs.set` and `prefs.set` write them, `drawAid.state.get` and the views read them, and `prefs.changed` and
  `drawAid.changed {aid: "selectionDisplay"}` follow every change, whichever command made it. **The default of
  "selection always visible" stays M4's (off)**: the search rule found a reviewer test that pins it.
  `crates/executor/tests/c43a_r1_review.rs`, `composition::independent_projection_and_final_pixels`, case 6, creates a
  square (selected as it is created), hides it, and asserts it is absent from the Camera view, without setting the
  selection display; with 01's default (on) the hidden, selected square is shown. The tests that name the setting
  (`c42a_r1_review.rs`, `c44b_interactive_target.rs`, `c43b-r1-live.py`, `c44b-r1-live.py` to `c44b-r4-live.py`) set
  every value they read. As F-15 orders, the default is unchanged (the key's catalogue default is off, where 01 §7.3
  says on) and the test is sent to the orchestrator. Stays open for the user.
- **Ruling F-18 (orchestrator):** the key's catalogue default follows 02 §10.7 (off) until the user decides between 02
  §10.7 and 01 §7.3; `c43a_r1_review.rs` case 6 is not edited.

## SI-233 — `keepWorld`: static values and keys both corrected? (M6 C6.1 design note 3; interim)

- **Sections:** 05 §7.2 line 531 ("recomputes the child's static values (and offsets every key of its position,
  rotation, scale and skew channels by the same correction) so that its world transform at the current frame is
  unchanged"), §1.5 (static and animated combine additively, scale multiplicatively).
- **Problem:** offsetting every key of a channel by a correction is the same change as offsetting the static value once
  (the layers add); doing both applies it twice and moves the node.
- **Interim decision:** the correction goes to the static values only; the world transform at the current frame is
  exact; `approximated` reports a shear the single skew channel cannot hold.
- **Question:** confirm, or say what "offsets every key" adds to the static correction.
- **Ruling F-16 (orchestrator, M6 C6.1a):** the interim is accepted; stays open for the user.

## SI-234 — withdrawn (M6 C6.1a): a Top or Side view of a scene without a camera

- **Withdrawn on checking (ruling F-17's investigation).** The premise was wrong: the plan's §6.2 scene, built from
  `project.create`, has its camera "Camera" under "Camera Peg" as the current camera (its package's `scene.json`
  names it). The Top view drew no segment because the scene's 800 drawings were empty exposures, which have no bounds
  (canvas format §12.1: a segment needs a drawing with bounds). `project.create` is the only path that creates a scene,
  and it gives the camera and its peg (05 lines 257-259); the last camera's deletion refuses `anim.lastCamera` on every
  route (05 lines 866-870). A document that still has no camera keeps SI-147's interim. Tests:
  `c61_commands::a_new_scene_has_its_camera_under_the_camera_peg`, `c32_semantics` (the last camera on every route).

## SI-235 — `doc.diff` in a session (net changes) and across sessions (objects whose `rev` moved) (M6 C6.1p round 1; interim)

- **Sections:** 10 line 1134 (`doc.diff`: "Net changes since a revision or checkpoint"); 10 line 1252, D11 (diffs across
  sessions "from persisted `rev` values (objects changed since a revision)"); REV-03 to REV-05 (10 lines 209-215: a
  restored or rewritten object is stamped with the new revision; a stale `expectRev` answers `rev.conflict` with
  `details.currentRev` and the object).
- **Problem:** for the same history the two forms answer differently. In a session `doc.diff` reports net changes, so an
  object deleted and restored, a value rewritten with itself or an edit reverted carries no record (M1 C12-R4-01:
  "content decides, never stamps"), although its `rev` moved; D11's cross-session form, from persisted `rev` values,
  reports every object whose `rev` moved, so it reports those objects too. An agent that catches up in a session keeps
  the old `rev` of such an object and meets `rev.conflict` on its next `expectRev` (the designed path, REV-05).
- **Interim decision:** as M1 built it: the in-session `doc.diff` reports net changes only (ruling F-36; the M6 C6.1p
  round 1 finding C61P-R1-01 withdrawn).
- **Question:** should `doc.diff` also carry revision-only changes (an object whose `rev` moved with no net change, so an
  agent can refresh its revisions without a conflict), and should the in-session and cross-session forms agree?

## SI-236 — A click on a keyframe in the scene views: does the current frame move? (M6 C6.2a design note 6; interim)

- **Sections:** 05 §5.6 (the Motion tool: "Click a motion point → select it (its properties are shown, §9.4)"); 05 §9.6
  line 717 (Previous / Next: "when the newly selected point is a keyframe, the current frame moves to its frame"); 05
  line 1254 (`anim.path.point.select`: `moveCurrentFrame: bool = true`).
- **Problem:** §5.6 says what a click does without saying whether the current frame moves; §9.6 says it for Previous and
  Next; the command both use defaults to moving it.
- **Interim decision (ruling F-60):** one behaviour for selecting a keyframe point, by a click or by Previous and Next:
  the current frame moves to its frame (the command's declared default); a control point has no frame of its own and
  moves nothing; an agent may pass `moveCurrentFrame: false`.
- **Question:** should a click on a keyframe in the scene views leave the current frame where it is?

## SI-237 — The *add-key modifier* has no key (M6 C6.2a design note 6; interim)

- **Sections:** 05 §5.6 line 453 (the Motion tool: "click with the *add-key modifier* anywhere → add a keyframe at the
  current frame"); 05 §11.3 line 847 (the function editor: "Click on the curve with the *add-key modifier*"); 01 §8 and
  02 §5.2 name the physical keys of the constrain, alternate and temporary-select modifiers, not this one.
- **Problem:** no section says which key is the add-key modifier.
- **Interim decision:** the alternate modifier (Alt / Option): with the Motion tool active it has no other meaning (the
  temporary Skew is the Transform tool's alone, 05 §5.0 line 395); Shift stays the extend and constrain modifier and
  Ctrl / Meta the temporary Select (05 line 394).
- **Question:** which key should the add-key modifier be (and the function editor's remove, duplicate and timing
  modifiers, 05 §11.3, which have none either)?

## SI-238 — The recording options have no 01 §7.3 keys (M6 C6.2a design note 7; interim)

- **Sections:** 05 §14.2 (the Record tool's options: capture speed, smoothness, auto-extend exposure, with defaults and
  ranges); 01 §7.3 (the preference keys' catalogue, which lists none of them).
- **Problem:** 05 gives the options and their defaults without saying where they persist; 01's catalogue has no key for
  them.
- **Interim decision (ruling F-64):** as SI-209 and SI-226: per user in the settings store with the user's view settings,
  read and written by `anim.record.options.get` and `.set`, with 05's defaults and ranges; no key added to the
  catalogue. The options panel and an agent read the same values.
- **Question:** should 01 §7.3 gain three keys (for example `staging.recording.captureSpeed`, `.smoothness`,
  `.autoExtendExposure`)?

## SI-239 — `anim.point.paste`'s result: the element types of `applied[]` and `skipped[]` (M6 C6.2a design note 8; interim)

- **Sections:** 05 line 1306 (spec A line 588: `anim.point.paste` answers `{applied[], skipped[]}`); 05 line 1104
  ("unavailable properties are disabled in the interface and, for commands, skipped and reported in the result").
- **Problem:** the row gives the two arrays without element types.
- **Interim decision (ruling F-66):** `applied` lists the property names written to at least one target (the
  command's own `properties` enum, in 05 §15's table order); `skipped` lists `{property, reason, pointIds}`, one entry
  per property and reason with the targets it was skipped on. The reasons are a closed set: `copiedControlPoint`,
  `notCopied`, `targetControlPoint`, `targetChannel`, `pivotNotForRotation`, `pivotNotForScaling`.
- **Question:** confirm the shape (or give the row its element types).

## SI-240 — A recording onto a `velocityBased` channel: linear segments or the channel's curve type (M6 C6.2a round 1; interim)

- **Sections:** 05 lines 1073-1075 (§14.4 step 4: the recorded keys with linear segments); 05 line 766 (§10.3: the
  curve type belongs to the channel; under `velocityBased` the value between keys follows the node's velocity).
- **Problem:** recorded onto a `velocityBased` channel, the keys cannot be linear between frames without changing the
  whole channel's curve type, which reshapes the keys animated before the recording.
- **Interim decision (ruling F-68):** with no key before the start frame the channel becomes `interpolation`; with keys
  before it the channel keeps `velocityBased` (exact at every recorded frame, the velocity's progress between frames;
  nothing earlier changes), and a warning says so.
- **Question:** refuse such a recording, convert the channel, or keep it as now?
- **A message 05 §18 does not have yet (ruling F-69):** `anim.recordVelocityBased` (warning): "the recorded channel
  keeps its velocity-based curve: exact at each recorded frame, following the node's velocity between frames"; the node
  and the channel in its object ids. For the user to confirm or rename.

## SI-241 — The function editor's remove, duplicate and timing modifiers have no keys (M6 C6.2b design note 10; interim)

- **Sections:** 05 §11.3 lines 847-850 (the plot: "Click on the curve with the *add-key modifier*", "Click on a key with
  the *remove modifier*", "Horizontal drag of a key with the *duplicate modifier*", "… with the *timing modifier*");
  SI-237 (the add-key modifier, interim: the alternate modifier) asked for these too.
- **Problem:** no section names the keys of the remove, duplicate and timing modifiers.
- **Interim decision (the plot only):** the alternate modifier (Alt / Option) with a click: on the curve adds a key
  (SI-237), on a key removes it (the two gestures have different targets); the primary modifier (Ctrl / Command) with a
  horizontal drag duplicates the key (the Timeline's copy modifier on Windows); Shift with a horizontal drag moves it in
  time, stopping one frame short of its neighbours. A plain drag of a key changes its value only.
- **Question:** which keys should they be?

## SI-242 — View › Centre on Pointer from the native menu: which point it takes (M6 C6.1c round 2, ruling F-83 item 5; interim)

- **Sections:** 01 line 595 ("Pans so that the point under the pointer becomes the view centre").
- **Problem:** the sentence fits a key binding, where the pointer is over the view. The menu is chosen with the pointer
  on the menu bar, so no point of the view is under it.
- **Interim decision (as built in C6.1c's fix round):** the menu item takes the pointer's last position over the
  view's canvas. On the way to the menu bar, that is where the pointer left the canvas. A key bound to the command
  takes the point under the pointer.
- **Question:** what point should the menu form take: the last position over the canvas, the point last clicked, the
  selection's centre, or none (the item available only from a key)?

## SI-243 — Add Default Keyframe: what "default" means (M6 C6.2b design note 10 §5; interim)

- **Sections:** 04 lines 704-705 (the row and cell contexts: "add default keyframe (05)"); 05 §10.1 line 736 ("Add
  keyframe: adds a key at the given frame to every channel of the selected node(s), storing the current evaluated
  values").
- **Problem:** 05 has no "default keyframe". It could mean the Add keyframe command (a full pose of the current
  values), or a key holding the channels' default values (as 05 §13.2's rest pose is for bones).
- **Interim decision (built on the proposal, ruling F-69):** Add Default Keyframe is 05's Add keyframe on the row's
  node, `anim.key.add {nodeIds: [node], frame}`: the current frame in the row context, the clicked cell's frame in the
  cell context. Every channel is keyed with its current evaluated value; existing keys there keep theirs.
- **Question:** is that the item, or should it key the channels' default values?

## SI-244 — Cut Special in the scene: `edit.cutSpecial` or `anim.channel.cut` (M6 C6.2b step 6; interim)

- **Sections:** 05 §15 ("Cut special: chooses which channels to cut from the selected pegs or elements (the keys of
  those channels are copied, then removed)"); A line 535 (`anim.channel.cut`: "Cut special: copy then remove chosen
  channels' keys", `nodeIds?, channels, from?, to?`); A's `edit.cutSpecial` (parameters `context`, `objectIds`,
  `options: TimelineEditOptions`, the cell transfer options of 04 §11.14).
- **Problem:** two commands answer "Cut special" in the scene. `edit.cutSpecial` has no way to name channels: its
  options are the Timeline's transfer options. In the staging context it cuts the selected nodes, as `edit.cut` does.
- **Interim decision (built on the proposal, ruling F-69):** the window's Edit › Cut Special in the staging context
  opens the channel dialog and sends `anim.channel.cut` (design note 10 §7). An agent's `edit.cutSpecial` in the
  staging context is unchanged: it cuts the nodes.
- **Question:** should `edit.cutSpecial` in the staging context take channels (and do the channel cut itself), or
  refuse there and point to `anim.channel.cut`?
- **Interim ruling (F-88, F-100; until the user rules):** an agent's `edit.cutSpecial` in the staging context refuses,
  with a message naming `anim.channel.cut`; it never cuts the nodes. **The behaviour differs by origin:** for the user's
  origin the command's precheck and handler stay as they were, because the Edit menu's Cut Special takes its enabled
  state from that precheck; the window never sends `edit.cutSpecial` there (it opens "Cut Channel Keys" and sends
  `anim.channel.cut`). No parameter or result of the command changes (D-57). The by-origin branch is removed when this
  issue is answered.

## SI-245 — Several selected motion points: 05 asks for them and names no way to select them (M6 C6.2b round 2; interim)

- **Sections:** 05 line 702 (motion point properties: "With several points selected the change applies to all of
  them"); line 457 ("Delete removes the selected motion point(s)"); §5.6's gestures (a click selects one point); line
  397 (the Select tool: "Clicking with the extend modifier adds/removes nodes"); A's `anim.path.point.select`
  (`pointIds`: one node's points).
- **Problem:** several selected points are asked for, but no gesture selects more than one. A person could not reach
  the "several points" case at all (C6.2b round 2 live D, step 12).
- **Interim (ruling F-107 item 1, by analogy with line 397):**
  - With the Motion tool, a click on a motion point with the extend modifier (Shift) adds it to the selected points of
    its path, or removes it if it is selected. Removing the last one leaves none selected.
  - A point of another path starts a new selection there: one path's points at a time, as `anim.path.point.select`
    takes one node's points. No parameter or result of a command changes (D-57).
  - An extend click moves no frame.
- **Question:** is the extend click the gesture for several motion points, and may the points be on several paths?

## SI-246 — The Bone creator's *new-chain modifier* has no key (M6 C6.3a design note 11 §6; interim)

- **Sections:** 05 §13.4 line 971 (the Bone creator: "With the *new-chain modifier* held, the bone is freestanding (root
  at the press point)"); 01 §8 and 02 §5.2 name the physical keys of the constrain, alternate and temporary-select
  modifiers, not this one.
- **Problem:** no section says which key is the new-chain modifier.
- **Interim decision (built on the proposal, ruling F-69):** the alternate modifier (Alt / Option), as SI-237 chose for
  the add-key modifier: with the Bone creator active it has no other meaning. Shift stays the constrain modifier and
  Ctrl / Meta the temporary Select. Built in `bone_gesture.rs`; test `c63a_bone_tools`
  ("the_bone_creator_chains_to_the_selected_bone_or_starts_a_new_chain"). No command's parameters change (D-57).
- **On Windows (ruling F-113):** the alternate modifier is Alt, which also wakes the native menu bar when it is
  pressed and released alone. An Alt drag with the Bone creator must leave the menu bar asleep, so the next key goes to
  the canvas, not the menu. C6.3b's handoff says what a person sees after such a drag.
- **Question:** which key should the new-chain modifier be?

## SI-247 — The Bone creator: when is a skeleton "active"? (M6 C6.3a design note 11 §6; interim)

- **Sections:** 05 §13.4 line 971 ("If no skeleton is active and a drawing or image element is selected, a skeleton is
  created automatically"); §13.1 line 925 (*Select skeleton root* "selects the skeleton … of the current bone or skin
  element").
- **Problem:** 05 does not say what makes a skeleton active. A skeleton has no "active" state in 05 §13.6 or in the
  data model (10).
- **Interim decision (built on the proposal, ruling F-69), by analogy with line 925:** the active skeleton is that of
  the first selected (else the current) skeleton, bone or skin element: the skeleton itself, or the skeleton above it. Then the new bone goes in that
  skeleton, chained to the selected bone unless the new-chain modifier (SI-246) is held. With none and a drawing or image
  element selected, a skeleton is made for it and the bone created with it, in one undo step. Built in `bone_gesture.rs`;
  tests `c63a_bone_tools` ("the_bone_creator_makes_a_skeleton_for_a_selected_drawing_in_one_step",
  "a_cancelled_bone_creator_drag_leaves_no_skeleton").
- **Question:** is "the skeleton of the selected or current skeleton, bone or skin element" what 05 means?

## SI-248 — A root bone's position keys when the bone is chained (M6 C6.3a fix round, ruling F-116 item 2; interim)

- **Sections:** 05 line 933 (a chained bone's "position channels are not used (`anim.boneChained` if set)"); line 977
  (Bone parent: "the first bone's chain becomes a child of the target (its root snaps to the target's tip; its rest
  rotation is converted to relative so its direction is kept)").
- **Problem:** a root bone may have keys on `bone.x` and `bone.y`. 05 does not say what becomes of them when
  `anim.bone.parent.set` (or the Bone parent tool) makes the bone chained: kept, removed with the step, or a refusal.
- **Interim decision (built on the proposal, ruling F-69):** they are kept and ignored. The evaluator does not use a
  chained bone's position channels, the function editor does not list them, and every key writer refuses to change
  them (`anim.boneChained`; a removal is allowed). They act again if the bone is unparented, so an unparent restores
  the bone's animated position. Test `c63a_fixes` ("no_writer_keys_a_chained_bones_position").
- **Question:** should chaining a bone remove its position keys in the same undo step instead, or refuse while it has
  them?

## SI-249 — A skin's vector paths sampled at the fill grid's crossings as well as by the quality (M6 C6.3b round 2, ruling F-140; interim)

- **Sections:** 05 line 956 (step 5: "Vector drawings are discretised before deformation; samples per Bézier segment
  by the skeleton's *vector quality*: low 4, medium 8 (default), high 16, highest 32. Bitmap images are triangulated on
  a regular grid whose cell size is 1/8, 1/16, 1/32 or 1/64 of the image's larger side").
- **Problem:** step 5 fixes a vector path's samples per segment by the quality. A fill built from those samples alone
  cannot be both free of holes at a fold and inside its deformed ring: triangulated whole, its long rest triangles
  become chords across a bend (C63B-R2L-03); cut finely enough to follow the bend, it gains vertices that are not
  samples, and its edge leaves the polygon through the samples.
- **Interim decision (ruling F-140):** a skin with a vector fill takes the bitmap grid's lines as sample points too.
  One grid per skin: its side is the larger side of its fills' rest bounds over 8, 16, 32 or 64 by the quality, the
  bitmap grid's divisions. A fill is cut by the grid before it is triangulated; every path of the skin (a fill's ring,
  a stroke's centre line, the outline's ring) is sampled at the quality's samples plus the points where its rest image
  crosses a grid line, so the fill's edge, the line and the outline pass through the same deformed points. A skin with
  no vector fill has no grid and is sampled by the quality alone. The result can differ from the samples-only polygon
  where the deformation bends the edge between two samples: on the review's rig (a 600 x 60 bar on a chain bent 60
  degrees, with a free bone below its middle), by up to 10.75 units at medium. Design note 12 §13; tests
  `c63b_fill_grid`, `c63a_fixes`, and the two reviewer expectations ruling F-141 extended (`c63a_r2_skin` case 12,
  `c63b_r2_surfaces` case 09b).
- **Question:** should 05 §13.3 step 5 say that a vector skin's paths are also sampled at its grid's crossings (and
  name the grid), or should a vector fill stay on the quality's samples alone, accepting either chords across a bend or
  a fill that leaves its deformed ring?
- **Measured consequence (ruling F-146):** the fill's deformed edge is the polygon through the deformed samples and
  grid crossings (the headless session's case 1: 0 wrong pixels beyond 2 pixels at medium and highest), not the densely
  deformed curve. On the review's rig, the polygon against the dense curve at 80 pixels a field: medium 5.51 pixels
  (0.0689 field), highest 1.09 pixels (0.0136 field) (low 22.86, high 3.22; `c63b_fill_grid`). The live session's paper
  gaps inside the dense curve (C63B-R3L-01) are this sampling; nothing is built.
- **Second question (ruling F-146):** a curved skin at rest is drawn as its samples' polygon ("Vector drawings are
  discretised before deformation"), so it differs from the same drawing outside a skin: a cubic ellipse 1,284 pixels
  over 1 level at medium (largest 218), 1,168 at highest (largest 59); straight-sided drawings agree within 1 level.
  Should a skin whose bones are all at rest be drawn undeformed exactly, at the cost of a visible change when a bone
  first moves? **Interim:** as built (dates from C6.3a). Design note 12 §13, known limits.

## SI-250 — withdrawn (M7 C7.1 plan): one current colour or three

- **Withdrawn by ruling G-2.** The premise was the brief's interface convention of three current colours (line,
  pencil, fill) with a link toggle; the orchestrator withdrew that convention. 03 line 216 (one current colour ID per
  project) stands, as M2 and M4 built it, and C7.1 builds to it.

## SI-251 — Sizes 03 leaves unbounded (M7 C7.1 plan §7; interim)

- **Sections:** 03 line 90 (a gradient has "2 … n stops"); line 407 ("There is no maximum number of swatches per
  palette"); §5.2 and §6.6 (texture images, no stated size); §3.6 and §12 (imports).
- **Problem:** the standing rule F-127 asks every size an argument can drive to have a stated bound and a refusal
  with a code. 03 states none of these.
- **Interim decision:**
  - gradient stops: 2 to 256 per value;
  - texture images: at most 4,096 pixels a side (the final renderer's texture bound, so every accepted texture
    renders) and 256 MB a file;
  - at most 65,536 swatches carried by one `colour.palette.set` or one imported palette;
  - at most 1,024 palettes in one import.
  Each is refused with `colour.invalidValue`, and its details name the limit, the maximum and the actual value. A
  palette can still grow past 65,536 swatches one `colour.swatch.create` at a time, so 03 line 407 holds.
- **Question:** should 03 state these bounds, or others?

## SI-252 — `colour.editor.close {commit}` and the editor's pending edit (M7 C7.1 plan §4; interim)

- **Sections:** 03 §6.3 (the live edit is committed as one "Edit Colour" step when the editor re-targets or closes);
  §6.5 ("agents do not drive the editor"); §16.3 (`colour.editor.close` "committing or discarding the pending edit",
  `commit: bool = true`).
- **Problem:** an agent can close the editor and choose to commit or discard, so the pending edit must be state the
  kernel can reach; yet the agent cannot change the pending value itself.
- **Interim decision (revised in design note 1 §4.7):** the kernel keeps the editor's target as window state (not
  document state, no undo); the pending value is a preview the window holds, since no declared command could set a
  kernel copy. `colour.editor.close` from any client sends the window a host-only notice, and the window commits the
  pending value with one `colour.swatch.set` ("Edit Colour") or drops it. Headless, there is no pending value.
- **Question:** none unless the user wants agents unable to commit a person's pending edit.

## SI-253 — Undo labels 03 does not name (M7 design note 1 §4.1, §4.6; interim)

- **Sections:** 03 §15.2 (the labels); §16.3 (`colour.palette.set` and `colour.autoColourUpdate.set` are undoable).
- **Problem:** neither command has a label in §15.2.
- **Interim decision:** "Edit Palette" and "Auto Colour Update".
- **Question:** the wording (§15.2 says final wording is a UX-writing task).

## SI-254 — No query reads the swatch-names state (M7 design note 1 §4.7; interim)

- **Sections:** 03 §2.3 (names on or off is "a persisted view preference"), §5.6; §16.1 item 1 ("every piece of state
  shown in the colour palette view MUST be readable through queries"); §16.3 (`colour.swatchNames.set` answers
  `{visible}`; no `get`).
- **Problem:** an agent can set the state and cannot read it, and the window needs it when the panel mounts.
- **Interim decision:** kept in the persisted window state; the window reads it as design note 3 settles (a declared
  query that already carries panel state, else a host-only notice at startup). Proposed for the user's spec A list:
  `colour.swatchNames.get` (query, `{visible}`).
- **Question:** add the query, or let `colour.palette.list` report it?

## SI-255 — withdrawn (M7 C7.1a): Add Texture from a PSD file

- **Withdrawn on checking.** The premise was wrong: `tt-io`'s bounded decoder already reads a flattened PSD (its
  composite image; M2 C2.4), so texture intake accepts every format 03 §5.2 item 1 lists.

## SI-256 — The palette file commands are actions, and their work passes 100 ms (M7 C7.1a; interim)

- **Sections:** spec A rows `colour.palette.import` and `colour.palette.export` (kind `action`); 03 §3.6, §3.7, §12;
  ruling F-134 (work that can pass 100 ms on the plan's largest fixture is a job, with progress and a Cancel).
- **Measured** (release build, workstation, unpinned, median of five; `c71_palette_file::c71a_file::measure`): importing
  a 10,000-swatch palette (ruling G-6's figure) takes 506 ms and exporting it 139 ms; the 65,536-swatch bound takes
  3.6 s and 0.9 s; one 4,096-square texture takes 531 ms to import (its decode and re-encode) and 5 ms to export.
- **Problem:** both pass 100 ms, but spec A declares them actions. A job is a different kind with a different result
  (`{jobId}`), and only the user edits spec A (D-57).
- **Interim decision (not a stop):** both stay actions, atomic as now: nothing is staged until the whole file is read
  and checked, so a refusal leaves nothing. The window's Import and Export dialogs stay open while the call runs,
  with an indeterminate progress line and no Cancel. A dialog cannot be dismissed while its submission is pending
  (E-53). Proposed for the user's spec A list: both as `job`. The import's texture work goes to M11 C11.1's
  performance list.
- **Question:** make them jobs in spec A, or keep them as actions with this window form?
- **Ruled (G-11):** atomic actions; the document-free work must not hold the document (Q6 asks what it takes);
  both go to the user's spec A list as `job`.
- **Ruled (G-13):** the document-free work is prepared on the caller's thread (built); the document part's wait (about
  430 ms at 10,000 swatches, about 3 s at the 65,536 bound) is accepted for M7 as a known limit, and its fast path is
  M11's. This issue stays open for the user: spec A's kind for both commands.

## SI-257 — Depth sorting against compositing effect scopes (M7 C7.2a design note 3; interim)

- **Sections:** 05 §2.8 (composite back to front by world Z, ties by Timeline order); 06 §2.4 (an effect applies to its
  whole sub-tree, whose result is one child of the parent effect); 06 §6.2.
- **Problem:** a member of a Clipping, Blur, flattening Colour Transform or Drop Shadow sub-tree can have a world Z
  between two elements outside it. A global sort would split the scope's one image, and 06 §2.4 forbids that, but
  neither section says where the scope sits among its siblings.
- **Interim decision (not a stop):** members are sorted among themselves by today's rule; the scope is placed among its
  siblings as one node at the effect element's own tier, world Z of its origin and Timeline rank. Content outside every
  compositing scope is sorted as today, so a scene without effects keeps its order and its goldens
  (`reviews/M7-design-render-pipeline.md` §3.2).
- **Question:** is the effect element's own depth the scope's depth, or should the scope sort at its members' nearest Z?
- **Ruled (G-10, condition 9):** the interim is accepted as written; the alternatives go to the user as listed.

## SI-258 — The Drop Shadow's parent colour transform mode under a flattening parent (M7 C7.2a; interim)

- **Sections:** 06 §3.4 render model item 3 (the inherited parent Colour Transform goes to the drawings and/or the
  shadow by *parent colour transform mode*); 06 §3.2 (flatten on transforms the composite).
- **Problem:** a parent Colour Transform with flatten on transforms the image that already holds both passes, so it
  cannot reach one pass and not the other.
- **Interim decision (not a stop):** the mode applies to the context of non-flattening parents only; under a flattening
  parent it is ignored, and `fx.params.get` reports `parentColourTransformModeApplies: false` (SI-261) (design note 3
  §5.3).
- **Question:** ignore it there, or render the two passes into two flatten images and apply the parent to the chosen
  ones?
- **Ruled (G-10, condition 9):** the interim is accepted as written.

## SI-259 — The blur kernel (M7 C7.2a; interim)

- **Sections:** 06 §3.5 (a Gaussian-like separable blur of the given radius on premultiplied colour; a directional blur
  with length = radius; the radius in output pixels).
- **Problem:** the kernel's shape, its spread for a given radius and the directional blur's sampling are not fixed, and
  the final renderer's picture is the reference every view is tested against.
- **Interim decision (not a stop):** radial: three box passes per axis fitted to a Gaussian of sigma = radius / 3,
  fractional widths weighting the end taps; motion: a box of length = radius along the angle, bilinear samples at unit
  steps with fractional ends (design note 3 §4.4).
- **Padding (ruling G-10, condition 1):** the intermediate image is padded by the kernel's real reach, not by the radius:
  the sum of the three passes' half-widths, rounded up (the motion blur by its own reach along each axis). This can be
  larger than 06 line 374's "padded by the radius", which would cut the blur's tail at the image's edge.
- **Question:** is sigma = radius / 3 the look wanted, or should the radius be the sigma?
- **Ruled (G-10, condition 9):** the interim is accepted as written; the padding as above.

## SI-260 — The per-drawable colour transform on gradients and textures, and zero alpha (M7 C7.2a; interim)

- **Sections:** 06 §3.2 (the formula; zero-alpha pixels unchanged; flatten off transforms each drawable); 06 §6.5 (the
  evaluation order per fragment); 06 §6.7 (gradient and texture fills, each with the colour transforms).
- **Problem:** applied per fragment, a gradient between a stop of alpha 0 and an opaque stop gets the additive alpha on
  every fragment of non-zero alpha, which no gradient of transformed stops reproduces; textures sampled between texels
  differ where the clamp is reached between them.
- **Interim decision (not a stop):** the stops are transformed, with stops inserted where a channel crosses 0 or 255,
  so the clamp is exact; a stop of alpha 0 stays 0. Texels are transformed once and then sampled. The difference is
  limited to the band whose alpha is below the additive alpha (design note 3 §5.2).
- **Question:** is this acceptable, or must the final renderer transform each fragment (a per-pixel pass, slower)?
- **Ruled (G-10, condition 9):** the interim is accepted as written.

## SI-261 — Additions to spec A's shapes for effects (M7 C7.2a; interim)

- **Sections:** spec A `fx.renderList.get`, `fx.params.get`; 06 §3.4.
- **Problem:** the render list item has no way to tell mask items from content; a singular shadow transform and a
  parent mode that does not apply have no answer.
- **Interim decision (not a stop):** an extra member `role: "mask"` on mask items; the warning
  `fx.shadowDegenerate` when a shadow transform has zero determinant (no silhouette is drawn); the member
  `parentColourTransformModeApplies` in `fx.params.get` for a Drop Shadow. Each is listed below for the user's spec A
  list. C7.2a checks before building them that the registry's result checks accept an extra member and a warning code;
  if it does not, they wait for the user and the interim is to leave them out.
- **Question:** add them to spec A?
- **Ruled (G-10, condition 9):** the interim is accepted as written.

## SI-262 — `colour.usage.list`'s first call over a large project passes 100 ms (M7 C7.1a; interim)

- **Sections:** spec A row `colour.usage.list` (kind `query`); 03 §16.1 item 7; ruling F-134 (work that can pass
  100 ms on the plan's largest fixture is a job, with progress and a Cancel); plan §6's budget (100 ms p95, else a job).
- **Measured** (`examples/c71_budgets.rs`, release, pinned both ways; `reviews/evidence/M7-C7.1a/budgets-2-*.json`):
  over 1,000 drawings with 10,000 painted zones, the first call takes 157 ms on the performance cores and 262 ms on
  the efficiency cores. It builds every drawing's zones. Later calls count only the drawings changed since, from the
  uses kept per drawing: 12.7 ms and 22.2 ms p95 for the whole scene, 3.4 ms and 5.5 ms for one colour.
- **Problem:** the first call after a project opens passes 100 ms, but spec A declares the command a query. A job is a
  different kind with a different result, and only the user edits spec A (D-57).
- **Interim decision (not a stop):** a query, as declared. Later calls are within the budget. The Colour panel asks for
  usage only when a person asks to see it (a tooltip, Delete Colour, Remove Palette). Until then, a first call on a
  large project holds the window for up to about a quarter of a second, and the panel shows its busy line while it waits (C7.1b).
- **Question:** keep it a query, or add a job form (for example `colour.usage.list` with `async: true`) to spec A?
- **Ruled (G-12):** a query; no background warming; the first call's time goes to the M11 list with its fixture.

## SI-263 — Two codes for one bad colour value, and the empty export path (M7 C7.1a; interim)

- **Sections:** spec A rows `colour.swatch.create`, `colour.swatch.set`, `colour.palette.create`, `colour.palette.set`
  (parameters `value`, `values`, `palette`, `swatches`); 03 §15.1 (`colour.invalidValue`, `colour.invalidPath`);
  11's argument layer (`arg.invalid`); ruling G-18 items 2 and 6.
- **Problem:** a parameter A declares with a type (`rgba: colour`, `stops: [GradientStop]`) is refused by the argument
  layer with `arg.invalid` before any handler runs, while the same colour inside an `object` parameter (`value`,
  `values`, `palette`, `swatches`) reaches 03's validator and is `colour.invalidValue`. One bad colour therefore has
  two codes, by the parameter that carries it. Likewise A declares `path: path`, so an empty export path is
  `arg.invalid`, while 03 §15.1 gives `colour.invalidPath` for an empty or malformed path.
- **Interim decision (ruling G-18, as built):** both stand. The argument layer refuses declared types with
  `arg.invalid`; the contents of `value`, `values`, `palette` and `swatches` are judged only by note 1 §5's validator
  (`colour.invalidValue`), their schemas declare only `object` or `array`. The empty export path is `arg.invalid`
  (ruling G-18 item 6); a relative or malformed one that passes the argument layer is `colour.invalidPath`
  (ruling G-16 item 11).
- **Question:** should A declare the colour members of `value`/`values` as `object` too (one code,
  `colour.invalidValue`), or should 03 §15.1 say that a declared parameter's type error is `arg.invalid`?

## SI-264 — Codes the kernel answers that 03 §15.1 does not list (M7 C7.1a; interim)

- **Sections:** 03 §15.1 (the colour codes); 03 §7 and §16.3 (paint, pick, protection); ruling G-17 item 5; ruling
  G-20 item 5.
- **Problem:** §15.1 is the list of colour codes, and the kernel answers codes it does not name.
  - **Added by M7:**
    - the warning `colour.recolourSkipped`. When `colour.swatch.delete` is called with `replaceWith`, the recolour
      can skip drawings: locked ones, and uses of a protected colour. Those uses stay orphaned. Spec A's result
      `{orphanedReferences, replaced}` has no member that can name them, so one warning names the locked drawings
      and another names the protected colour (ruling G-17 item 5).
    - the window's own message keys `colour.deletePalette` (the delete-palette question) and `colour.editorFailed`
      (the editor's window could not open). Help explains both. No command answers either.
  - **Added by M2 and M4 (kept unchanged), found in this comparison:**
    - `colour.alreadyPainted`: Paint Unpainted on a region that is already painted;
    - `colour.notPainted`: unpaint on an unpainted region;
    - `colour.notPaintable`: a target that takes no fill;
    - `colour.invisibleTarget`: an invisible stroke;
    - `colour.protected`: a protected colour, SI-061;
    - `colour.clipboardEmpty`: paste of a fill mapping when none was copied.
- **Interim decision (not a stop):** the codes stand as built. `colour.recolourSkipped` is also listed beside the
  proposed `skippedLocked`/`skippedProtected` members in the M7 table of spec A additions below. If the user adds those members, the warning becomes redundant.
- **Question:** should 03 §15.1 list these codes, or name the existing ones each case should answer instead?

## SI-265 — Effect parameters, presets, renderer options and the render list where 06 and A leave a choice (M7 C7.2a; interim)

- **Sections:** 06 §2.6 (spans and repeats), §3.4 to §3.7 (presets among them), §6.8, §6.9 (renderer options), §8; spec A rows
  `fx.params.set`, `fx.keyframe.add`, `fx.timing.set`, `fx.preset.apply`, `fx.renderer.options.set`,
  `fx.renderList.get`, `fx.hitTest.run`.
- **Problem and interim decisions (each is not a stop):**
  - **A frame in a repeated run** of an effect names the same frame of its first run: keyframes are written there, and
    every run shows them. An edit at a frame outside the effect's span acts at its nearest frame. `fx.keyframe.add`
    refuses there instead, because a keyframe somewhere else is not what was asked. `duration` is one run's length.
  - **Shake:** its values are read and written as its formula's, the exception to SI-089 that 06 §3.6 implies.
  - **An applied preset cropped by a shorter run** ends on the curve's own value at the last frame, not on the preset's
    last keyframe. `fx.preset.apply`'s `frame` is where a new effect starts.
  - **Renderer options:** `finalTextureCacheMB` is 64 to 65,536, by default an eighth of the machine's memory held to
    256 to 2,048 (512 when the memory is not known). The desktop host tells the kernel the memory; the headless host
    does not, and `fx.renderer.capabilities.get` answers `systemMemoryMB: null` there: the library that reads it links
    a window system library the headless build must not have; `previewCacheMB` is 50 to 4,000. 01's ranges are used
    where 06 gives none. They are one state with the preferences. What each drives is owned by: `previewCacheMB` C7.3,
    `overlayBuffering` C7.2b, `finalTextureCacheMB` M10.
  - **An element render** (a list of elements): the effects above a listed element apply to it; a mask element that is
    not listed shapes nothing.
  - **Default names** of effects are numbered by the rule of `element.create`.
  - **`fx.renderList.get`:** a scope's rows carry the effect's id as `elementId`. A clip's inversion, a blur's radius and
    angle and a shadow's colour are not repeated there; `fx.params.get` answers them.
  - **`fx.hitTest.run`** answers objects in a drawing's views, and elements and cameras in the Top and Side views. With a
    radius it looks at the pixels within it, nearest first. Objects of one drawing that no single point has together
    stand in the order found.
- **Question:** does any of these need another rule?


## SI-266 — A Timeline row for each effect parameter's value (M7 C7.2b; interim; question Q13)

- **Spec:** 04 §2.9 and 06 §2.8: an effect's parameter rows are its parameter elements. 06 §2.10: one keyframe stores every
  animatable parameter together. No row of the Timeline shows a parameter's value.
- **Ambiguity:** whether a person should see and scrub a parameter's value on a row of its own in the Timeline. It would be a
  new kind of row in `timeline.rows.list`, with a shown or hidden state.
- **Interim:** no such row. The slider on the effect's Properties page scrubs, one undo step per drag.

## SI-267 — Which handle of the shadow manipulator scales and which skews (M7 C7.2b; interim)

- **Spec:** 06 §3.4: "drag handles to scale or skew it", with a constrain modifier that restricts movement to one axis.
- **Ambiguity:** which handle does which, and what constrain means for a scale.
- **Interim:** a corner scales about the opposite corner, the middle of a side along one axis, and a round handle beyond the top
  and the right side skews along that side. Constrain keeps a move or a skew on one axis, and a corner's two factors equal
  (`reviews/M7-design-effects-window.md` §6).

## SI-268 — A particle block's seed depends on its index (M7 C7.3; interim)

- **Spec:** 06 §4.6 seeds a block's generator from (seed, block index within the effect, particle-group index).
- **Ambiguity:** removing or adding an earlier block changes the index, and so the picture, of every later block, though
  nothing of the later block was edited.
- **Interim:** as the spec says; `fx.block.remove` and `.add` warn when later blocks change.

## SI-269 — The particles' place in depth against other elements (M7 C7.3; interim)

- **Spec:** 06 §3.8.1 draws the particles in front of the effect's ordinary children; 05 §2.8 sorts every visible node by Z.
- **Ambiguity:** where the batch stands against elements outside the effect.
- **Interim:** in front of the frontmost of the effect's own children, at that child's depth; without children, at the effect's
  own place (`reviews/M7-design-particles.md` §8).

## SI-270 — The particle types' physical constants (M7 C7.3; interim)

- **Spec:** 06 §3.8.5 and §4.4 name gravity, terminal speeds, sway, friction and drag, without values.
- **Ambiguity:** whether a person or an agent may read or change them.
- **Interim:** constants of the type, readable in its descriptor (`fx.types.get`), not parameters.

## SI-271 — A gradient between stops of different alpha (M7 C7.2b; interim)

- **Spec:** 03 line 502: "Interpolation between stops is linear per channel including alpha".
- **Ambiguity:** per channel of the straight colour, or of the colour weighted by its alpha (premultiplied). They differ
  only where two neighbouring stops have different alphas: from opaque yellow to clear blue, the straight form passes
  through half-clear grey, the premultiplied one through half-clear yellow.
- **Interim:** premultiplied, what the final renderer has drawn since M2, with every golden of a gradient. The views drew the
  straight form until C7.2b (up to 31 of 255 apart between alphas of 100 and 38 percent), and so did the colour the editor
  gives a new stop; both now follow the renderer. The swatches' own previews were premultiplied already.

## SI-272 — Intensity where a particle type fills or breaks (M7 C7.3; interim)

- **Spec:** 06 line 520 makes intensity the particles born a frame; lines 549-555 have fog and cloud fill their region and shatter break
  its image at the first frame; line 600 says intensity 0 at all frames gives no particles.
- **Ambiguity:** what intensity does for those three types.
- **Interim:** fog and cloud bear 24 frames' worth at the first step, up to the cap, then `intensity` a frame. Shatter bears every
  piece at the first simulated frame if the intensity there is above 0, and none otherwise.

## SI-273 — An effect's keyframes in the Timeline's rows (M7 C7.2b; interim)

- **Spec:** 04 line 209 shows an effect's keyframes on its track; 06 line 222 makes one keyframe hold every parameter; 04 §17.5
  gives a row's keyframe its `channels`, of which it names four, all of a transform.
- **Ambiguity:** which channel an effect's keyframe names.
- **Interim:** none: the row's keyframe has its frame and its segment, and `channels` is empty. The window draws it as a cross. Until
  C7.2b an effect's keyframes were missing from its row. `anim.key.move` moves every parameter of one, as dragging it does.

## SI-274 — A keyframe of all parameters on another parameter's eased segment (M7 C7.2a; interim, ruling G-38)

- **Spec:** 06 §2.10 lines 218 to 220: a keyframe holds a value of every animatable parameter.
- **Ambiguity:** what a keyframe made for one parameter does to the eased segment another has at that frame. Half of an
  ease is not an ease, so the value at the new frame, the values between and the kind of the segment cannot all stay.
- **Interim:** what `anim.function.key.add` does: the value stays at the new frame and at the old keys, the new key starts
  a segment of the kind new keys get, and the values between change. The curve type and the presets shown are the
  person's choice; a completion does not change them. The answer names the function.

## SI-275 — A block's keyframed values and the function editor (M7 C7.3a; interim)

- **Sections:** 06 §2.10 (keyframes of an effect), 06 §3.8.4 and the record's `{keyframes: [{frame, value}]}`; 05 §10 (functions).
- **What is open:** a block's eight animatable values are stored as a list of frames and values, with no curve type, no handles and no ids. The function
  editor and the `anim.function.*` commands work on functions that have all three. 06 does not say that a block's values open there, and not how they run
  between two keyframes.
- **Interim:** they go straight from one keyframe to the next. `fx.params.set` and `fx.keyframe.add` refuse another curve type for them by name;
  `fx.curve.get` answers them as linear curves; `anim.function.list` does not list them, and a block's fields have no button that opens the function editor.
- **Question:** should a block's values have the curve types and the editor that every other effect's parameters have? It needs a change of the stored record.

## SI-276 — Where a particle region stands (M7 C7.3a; interim)

06 line 506 puts the region's bottom at the effect's origin, and line 1152 asks that a type's own region covers the camera's frame with a margin.
An effect has no place of its own (line 51), so a new one's origin is the middle of the frame, and a region that starts there covers its upper half only.

**Interim:** the region's bottom stands 6 fields below the origin of the space the effect is in, at the lower edge of the 12-field square. A region of a
type's own size then covers the frame, and a peg above turns and scales it about its middle. `fx.particles.get` measures from the region's bottom, or in the scene.
**Alternative:** the literal origin, and a new effect is made on a peg 6 fields down.

## SI-277 — What a shatter does with artwork outside the second drawing's shapes (M7 C7.3a; interim)

06 §3.8.6 breaks the first drawing attached into the closed shapes of the second. It does not say what becomes of the parts of the first drawing that
lie in none of them, nor whether a third drawing means anything.

**Interim:** what lies in no shape is not drawn from the block's first frame on, and the drawings after the second are not used. A person who wants
the whole picture to fly draws shapes that cover it; `fx.particles.get` gives the number of pieces. With one drawing the pieces cover its whole box.
**Alternative:** what is left over stays as one more piece, or stands still.

## SI-278 — What a block of a particle type of another version answers and takes (M7 C7.3a; interim, ruling G-56 item 1)

06 lines 568 to 569 keep such a block, let it draw nothing and let a known type take its place. They do not say what the commands answer for it, what of it
may be changed besides, or what becomes of a known type's unknown variant or sprite set. 10 VER-02 makes an object of a newer version read-only.

**Interim:** the block is held whole as the file has it and saved so. `type` is the name in the file, so the results' `type` is a text and no closed list;
`static` and `dynamic` hold what of them this version can read. The block rule of 06 stands over VER-02: its type, a preset, its frames (the blocks of an
effect are consecutive), its removal and copies work; every other change is refused with `doc.unknownValue`. A command never brings such a type in.
An unknown variant is kept and moves as the type's first; an unknown sprite set is kept and the type's own is drawn. Opening names each with a warning.
**Alternative:** the block is read-only but for its type.

## SI-279 — Where a drifting sprite leaves its region (M7 C7.3a; interim, ruling G-57 item 2)

06 line 539 lets the particles of fog and cloud that leave the region enter again on the opposite side, and lines 499 to 501 make the region a box of the
block's size. It does not say what of a sprite has to have left. These sprites are up to some 640 units wide: one whose middle is the measure leaps while
half of it is seen.

**Interim:** the region's side is where a sprite's picture leaves it, not its middle. The middle goes on past each side by the lesser of 320 units and half
the region's width, and the first places are spread over the same width. Height and depth have no such margin.
**Alternative:** the middle is the measure, and a person hides the leap with a region wider than the frame.

## SI-280 — Sprites that fly as what they are (M7 C7.3a; interim, ruling G-55 items 7, 8, 10 to 12)

06 lines 533 to 543 give each particle type one way to move and to turn its sprites; lines 566 to 575 ask for presets of a type with quite other
artwork. Rain turns its sprites along the fall, so petals in rain fell side on and stiff. An eruption throws everything in an arc, so smoke came down
like water, and sparks spun.

**Interim:** a built-in sprite set may say how its sprites fly, and the type's rules stand where it says nothing. *Along*: head first along the way, in
snow and eruptions too (sparks, driven snow). *Tumbling*: a turn and a spin by chance in rain too, and 60 frames on the floor before the fade
(petals, leaves, confetti). *Rising*: slowed by the air and then rising, growing and thinning in an eruption (smoke). A person's own drawings fly as the type
has it. Nothing of it is a parameter or in a command's answer.
**Alternative:** a block parameter for it, which spec A would have to declare; a person could then choose it for drawings of their own.

## SI-281 — How close is "in sync" (M8 C8.1a and C8.1b; interim, ruling H-2)

07 line 320 and 09 line 169 ask for sound in sync with the picture during playback and give no figure; 07 line 326
makes the audio device's clock the master when sound plays.

**Interim:** at every presented frame, the distance between the device's position and that frame's scene time is at
most half a frame at the scene rate and at most 22 ms, p95 over 60 s of playback; p99 at most one frame. In CI (no
device, D-45) the capture output stands for the device and the test sets its position: each displayed frame is the one
the position gives, and the blocks queued carry that frame's samples (`crates/executor/tests/c81a_sound_engine.rs`).
The figure on a real device is C8.1b's receipt.
**Reading (C8.1b), Force Frame Rate off with sound:** 09 line 170's frame-based playback shows the next frame once the
sound has reached it (one frame a tick, never ahead of the sound; the range end once the sound has passed it), and the
clock ticks every 5 ms while a run plays with sound; the sound is put back to the shown frame only when it is more than
a frame outside that frame's span (a picture held up by a slow window). Without the sound (another rate, Sound
Playback off, no device) frame-based playback steps once a frame period, as before.
**Alternative:** a figure the user names in 07 §8.

## SI-282 — Bounds and setting names 07 leaves open (M8 C8.1a; interim)

07 §2.2 bounds a sound by a size warning (D1) and names no hard limits; 07 §8.1 makes three switches per-user and 01
§7.3 has no key for them. F-127 asks every count a person or an agent can grow to have a bound.

**Interim:** at most 10,000 placements in one sound element, 10,000 loops of one placement and 1,000 envelope points
of one placement (refused with `sound.outOfRange` and the allowed range); frames 1 to 1,000,000 as the scene's other
frame parameters. The decode bounds are design note 1's (`reviews/M8-design-audio-engine.md` §5): rates 8 to 192 kHz
and 1 to 32 channels (`sound.formatUnsupported` past them), a file of at most 8 GiB and 4 GiB decoded (`sound.tooLarge`
even with `allowLarge`), and past D1's hour or 2 GB the import refuses `sound.tooLarge` unless `allowLarge` (07 line
859: the confirmation becomes the parameter). Non-finite float samples play as silence and the import warns
`sound.sampleRepaired`; a file that is not there answers `sound.fileNotFound`. The switches are
saved under `sound.playback`, `sound.scrubbing` and `sound.waveforms` with the other last-used values; `timeline.soundWaveforms.set`
and `sound.waveforms.set` are one state (E-4).
**Alternative:** limits and keys the user names in 07 and 01.

## SI-283 — Fit Sound has no command (M8 C8.1b; interim)

04 line 705 lists "edit/split/fit sound (07)" in the Timeline's cell menu; 07 describes editing and splitting a sound
(§9, and `sound.placement.split` in its command table) but never fitting one, and neither 07 nor spec A declares a
command for it. What fitting would change (the placement's stop frame to the sound's end, the element's length, or a
time stretch) is not stated.

**Interim:** the item is shown and disabled, its owner "the user (SI-283)"; no command is declared.
**Alternative:** a `sound.placement.fit {placementId}` that sets the stop frame to the last frame the source covers at
its loop count (07 §1.2), undoable as one step.

## SI-285 — How soon a scrub slice is heard (M8 C8.1b; interim)

07 §8.3 (lines 338-341) plays the current frame's sound when the frame changes with Scrubbing on and gives no figure;
07's 100 ms response rule covers a command's answer, not when its sound is heard. A slice can be heard no sooner than
the device's lead: what the application has already handed to the output when the frame changes (the system's buffer
and the latency it reports, plus a ring of one and a half of the device's requests and at least 10 ms, design note
1 §6 and §12; the 10 ms floor is measured there: at 128-frame requests one and a half requests alone left 24 % of the
callbacks short and the floor none, C81B-R1S-04). The lead is the device's: about 51 ms on the reference
workstation's shared-mode output (the system reports 32 ms with 10 ms requests, where the floor changes nothing), and
150 ms or more on a wireless one.

**Interim:** the slice is heard at most 25 ms beyond the device's lead at the frame change, p95 over 40 changes; the
whole latency is reported beside it. A one-shot's start after `sound.play` is bounded on the whole latency, p95 at most
100 ms (plan §10). The diagnostics build's sync receipt measures both on the device (`desktop/src/diagnostics/syncCheck.ts`,
`scripts/sync-receipt.ps1`, pinned both ways, F-39); in CI the capture output stands for the device and a slice is
queued at the output's position plus its lead, and the output's report names where it begins
(`crates/executor/tests/c81b_output.rs`).
**Alternative:** a whole-latency figure the user names in 07 §8.3, with the device opened at a shorter buffer where the
system allows one.

## SI-286 — What `sound.waveform.get` and `sound.silence.list` count (M8 C8.1a; interim)

07 §15.3 gives an agent `sound.waveform.get` and `sound.silence.list` instead of listening and names their members
(`peakDb`, `rmsDb`, `silent`, ranges) without saying what signal they measure, at what rate, or how an asset's time
maps to frames.

**Interim:** placements and elements are measured as they play (trim, loops, envelope, volume) through the one 48 kHz
renderer that playback uses; a scene is its audible sound elements' mix **before the limiter**, so a clip shows as
`peakDb > 0`; an asset is measured from its decoded samples per `bucketSeconds` from time 0, each record carrying
`time` and a 1-based bucket number as `frame`. Levels are floored at −120 dB (JSON has no −∞); `silent` is
`rmsDb < −40` (the default threshold of `sound.silence.list`). Silences are 10 ms windows below the threshold for at
least `minSilenceMs`; speech is the rest of the target's extent; ranges carry frames and seconds (scene time, or source
time for an asset). At most 100,000 records a call (`sound.outOfRange` with the largest range that fits).
**Alternative:** measurement at the source rate, or after the limiter.

## SI-287 — A split inside one of several loops (M8 C8.1a; interim)

07 §1.2 gives a placement one in-point, one out-point and a loop count; 07 §7.2 and `sound.placement.split` cut a
placement in two. When a placement loops and the cut falls inside a loop other than the last, the part after the cut
is the rest of that loop and then whole loops, which one placement cannot hold. When the kept segment is not a whole
number of frames, the whole loops cannot start on the exact sample where the earlier loop ended either.

**Interim:** the part after the cut is two placements: the rest of the loop the cut falls in, then the remaining loops
from the next frame on (late by less than one frame). `sound.placement.split` answers the second as `alsoCreated`;
`sound.range.delete` lists both in `createdPlacementIds`. A cut on a loop boundary or in a placement of one loop makes
one placement.
**Alternative:** a placement with a start offset into its first loop (a new field in 10 §4.14).

## SI-288 — The sound element editor and a second element (M8 C8.1a; interim)

07 §9.1 commits the editor's edits at OK and discards them at Cancel, and lets it be opened from many places; it does
not say what opening it on another element does while it holds edits.

**Interim:** opening on the same element answers the same editor; opening on another drops a clean copy and refuses a
dirty one with `sound.editorDirty` carrying `needs_confirmation {reason: "sound.editorDirty"}`, so the window asks
whether to commit or discard first (`sound.editor.close {commit}`). While open, the sound commands on that element
read and edit the working copy, and `sound.editor.close {commit: true}` stages it as one Edit Sound step.
`sound.editorDirty` is an asks-user refusal (ruling H-9, C8.1b): availability keeps every Edit Sound reference enabled
and the handler refuses, so each one asks.
**Alternative:** a second editor per element.

## SI-290 — One-shot playback and the picture's playback (M8 C8.1a; interim)

07 §15.1 gives `sound.play` (a placement, an element, an asset or a scene's mix, without the picture) and `sound.stop`;
D12 says any new playback stops one-shot sounds. It does not say what `sound.play` does while the picture plays, what a
missing sound does, or what `playbackId` looks like.

**Interim:** one sound plays at a time: `sound.play` stops the picture's playback (`playback.stopped`, reason `user`)
and any one-shot; `playback.start` stops a one-shot. A missing sound is silent and the call warns
`sound.assetMissing` rather than refusing (as 07 line 126 treats a missing device). `playbackId` is
`sound-playback-<n>`; `sound.stop` of an ended or unknown id does nothing. A one-shot plays from the device's position
when the call is accepted (a refused or failed call starts nothing).
**Alternative:** one-shots mixed over the picture's sound.

## SI-291 — A mapping name that matches no drawing (M8 C8.2a; interim)

07 §10.8 keeps a name typed into the modify lip-sync mapping form that matches no drawing "as a cell label; the cell
shows as missing until a drawing with that name exists". 10 §4.14 stores a mapping as drawing IDs (`MouthMapping`),
and an exposure names a drawing ID or nothing (10 §4.7): neither has a place for a name without a drawing.

**Interim:** `lipsync.mapping.set`, `lipsync.mapping.mouth.set` and `lipsync.apply`'s `mapping` refuse such a name with
`drawing.notFound` and the pointer of the shape; an empty name (`null`) is a shape that writes empty cells.
**Alternative:** a mapping entry that holds a name, resolved at apply time, and a placeholder cell form in 10 §4.7.

## SI-292 — `LipTrack.segments` outside a detection (M8 C8.2a; interim)

07 §15.4's `LipTrack` carries `segments` (time, mouth, phoneme), and `lipsync.track.get {includeSegments}` asks for
them; 10 §4.14 stores a track as letters per frame, manual ranges and labels only.

**Interim:** `lipsync.track.get` adds `segments: []` when asked; the detector's job result carries the segments of the
detection it made (design note 3). **Alternative:** store the segments with the track (they go stale with it).

## SI-293 — Closing the sound element editor's window (M8 C8.1b; interim)

07 §9.1 commits the editor's edits at OK and discards them at Cancel; it does not say what closing its window (the
panel's tab, or the Window menu) does while the editor is open, with or without edits.

**Interim:** closing the panel only hides it: the editor stays open in the kernel with its working copy, and showing the
panel again (Window menu, Edit Sound, or `sound.editor.open` on the same element) shows the copy as it was. The edits
are committed or dropped only by OK, Cancel (which asks Discard / Keep Editing when the copy holds edits, default Keep
Editing) or the SI-288 question when another element is opened. An agent sees the open editor in
`sound.editor.state.get` whether the panel shows or not.
**Alternative:** closing the panel is Cancel, asking first when the copy holds edits.

## Spec A additions proposed by M4, for the user

Ruling D-57: spec A is edited by the user only, and the registry refuses a command or event it does not declare. Each row
below is written as it would appear in spec A, with what the window does without it. None is built.

| Proposed row (A's columns: id, kind, label, parameters, result, undo) | Why | Without it |
|---|---|---|
| `draw.text.layout.get` \| query \| Caret stops and line boxes of a text object \| `textId: id; drawingId?: id` \| `{lines: [{start, length, top, baseline, bottom}], carets: [{index, x, top, bottom}], rev}` \| n/a | an agent places a caret or reads line boxes without the window (design note 5 §5; SI-192; ruling D-75 item 8) | a headless agent cannot read caret positions, line boxes or the edit session; it places the caret with `pointer` and `key` and reads the text with `draw.drawing.get` (an attached agent reads the session in `inspect_ui`) |
| `tool.perspective.options.set` \| action \| Perspective tool options \| `mapping?: enum "auto"\|"projective"\|"bilinear"` \| `{options}` \| no | the Tool options page's envelope mapping (02 §7.7 line 707; SI-188; ruling D-75 item 5) | Perspective's gestures send the default `auto`; `tool.options.set` (agent-only) sets it |
| `draw.font.list` \| query \| Installed font families \| — \| `{families: [{name, styles: [string]}], default: string}` \| n/a | the Text panel's font list (02 §7.6.1; SI-169) | the font is a typed family name; the panel says every font lays out with this computer's font files |
| `job.outputs.list` \| query \| A job's outputs, paged \| `jobId: id; offset?: int = 0; limit?: int = 1000 (1-1000)` \| `{total, offset, items: [ManifestFile]}` \| n/a | reading a long range's outputs through MCP (SI-181) | the job's answer summarises them (`outputs`); the companion manifest file at `manifestPath` lists every one |
| `agent.activity.recorded` \| event \| An activity entry was recorded \| — \| `{entry: ActivityEntry}` \| n/a | the Activity panel's live list (SI-175) | the host-only notice `shell.agentActivity` (window only) |
| `agent.activity.list` parameter `afterSeq?: int` | a gap-free re-read by sequence (SI-175) | the panel re-reads the last 500 entries |
| `ActivityEntry` members `batchId?: string; changedIds?: [id]; changedIdsTruncated?: bool` | grouping a script's calls; highlighting what an entry changed (SI-175) | the panel groups by entry; selecting an entry highlights nothing |
| `agent.session.changed` \| event \| A session's grant, pause or resume changed \| — \| `{sessionId}` \| n/a | the sessions strip and the indicator (SI-176) | `agent.paused` and `agent.resumed` exist; a grant is the host-only `shell.agentSession` |
| `agent.confirmation.resolved` \| event \| A pending confirmation was decided, expired or used \| — \| `{confirmationId, outcome: accepted \| declined \| expired \| used}` \| n/a | the confirmation sheet drops a request decided elsewhere (SI-177) | the host-only `shell.agentConfirmation` and a re-read of `agent.server.status` |

## Spec A additions proposed by M5, for the user

Ruling D-57 as above: none is built.

| Proposed row (A's columns: id, kind, label, parameters, result, undo) | Why | Without it |
|---|---|---|
| `doc.state.get` result member `caughtPanics: int` | how many handler panics the engine contained since it started (ruling E-29): an agent or a test can tell that a call failed unexpectedly without reading stderr | stderr (`toontown: contained handler panic #n ...`), the host-only `shell.handlerPanicked` notice (window only), and `ExecutorHandle::caught_panics` for embedding code and tests |
| `timeline.rows.list` row member `shownInTimeline: bool`, or a read of the effect-parameter setting | the window cannot read the effect-parameter setting (04 §2.9; `timeline.effectParameterRows.set` answers only what it was given). Ruling E-40: the rows the setting hides are left out of `timeline.rows.list` (and of the rows the interpreter hit-tests), so the window draws what it is given by the depth-and-collapsed rule and needs neither; `shownInTimeline` was removed (E-37, E-39) | without a read of the setting the window cannot show the menu's check marks from the kernel alone; it follows `shell.timelineView` (host-only), and an agent sees the setting only by the rows it hides |
| `engine.degraded` \| event \| The engine stopped serving after an unexpected failure \| — \| `{message}` \| n/a | an MCP client learns of a degraded engine from an event rather than from its next call's `internal` (ruling E-29) | the host-only `shell.engineDegraded` notice (window only); an agent sees `internal` with reason `engineStopped` and the hint on its next call |

## Spec A additions proposed by M6, for the user

Ruling D-57 as above: none is built.

| Proposed row (A's columns: id, kind, label, parameters, result, undo) | Why | Without it |
|---|---|---|
| `anim.node.get` result member `pathDisplay: bool` (and `timeline.rows.list` row member `pathDisplay`) | read back the per-node motion-path switch `anim.node.pathDisplay.set` sets (SI-229) | the scene answer draws the paths; an agent sees the switch only by the paths a render of the view shows |

## Spec A additions proposed by M7, for the user

Ruling D-57 as above: none is built.

| Proposed row (A's columns: id, kind, label, parameters, result, undo) | Why | Without it |
|---|---|---|
| `colour.editor.get` \| query \| The colour editor's state and pending edit \| — \| `{open: bool, colourId?, styleId?, pending: value\|null}` \| n/a | an agent can close the editor and commit or discard a person's pending edit (`colour.editor.close {commit}`) but cannot see what it would commit (ruling G-5; M7 design note 1 §4.8) | the pending value lives in the window and is committed by it; an agent sees the result only after the commit (`colour.swatch.changed`) |
| `colour.swatchNames.get` \| query \| Whether swatch names are shown \| — \| `{visible}` \| n/a | 03 §16.1 item 1 asks every piece of the palette view's state to be readable; `colour.swatchNames.set` has no read (SI-254) | the state is kept in the persisted window state and the window reads it as design note 3 settles; an agent cannot read it |
| `colour.palette.import` and `colour.palette.export` as kind `job` (parameters unchanged; result `{jobId}`, the record's result as today's) | a palette file of G-6's 10,000 swatches takes 506 ms to import, and the 65,536 bound takes 3.6 s; one 4,096-square texture takes 531 ms (SI-256). F-134 asks for a job with a Cancel | atomic actions; the dialog shows an indeterminate progress with no Cancel |
| `fx.renderList.get` item member `role?: enum "mask"` | tells a Clipping's mask items from its content in the list (SI-261; design note 3 §3.4) | the mask items come first inside the clip scope, and an agent tells them apart by their element's parent |
| warning `fx.shadowDegenerate` (on renders and `fx.renderList.get`) | a Drop Shadow whose shadow transform has zero determinant draws no silhouette (SI-261) | nothing is drawn and nothing says why |
| `colour.swatch.delete` result members `skippedLocked: [drawingId]`, `skippedProtected: [colourId]` | a delete with `replaceWith` leaves the uses in locked drawings and of protected colours orphaned, and A's result `{orphanedReferences, replaced}` cannot say where (ruling G-17 item 5; design note 1 §4.4) | the warning `colour.recolourSkipped` names them, once for locked drawings and once for protected colours |
| `alsoChanged?: [channel]` in the results of `anim.function.set`, `.key.add`, `.key.set`, `.key.remove`, `.key.duplicate`, `anim.key.move`, `.key.remove`, `anim.channel.cut` and `.paste` (**built**, by ruling G-36: "the answer and the events name every function changed") | an effect's keyframe holds every animatable parameter (06 §2.10), so a command on one of its functions changes the others; A's results name only the one given | an agent would learn it from `anim.changed` and the change records alone |
| `fx.params.get` result member `parentColourTransformModeApplies: bool` (Drop Shadow) | the parent mode cannot apply under a flattening parent (SI-258) | the mode is ignored there without notice |
| `timeline.rows.list` row member `effect?: {active: bool, frames: {start, end}\|null, why: enum\|null}` (effect rows; **built** as an additional member, ruling G-43) | 06 §2.7 dims the icon of an effect that does nothing at the current frame | the window would work it out from the rows, and a hidden parameter element whose row is not listed could not be seen |

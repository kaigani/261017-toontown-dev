# M7 design note 1: the colour kernel (C7.1a)

Scope: the 35 C7.1 commands and events in the kernel, the palette file and texture intake, the current colour and
palette, and the rendering of deleted colours. The window's part (panel, editor, chooser, tint dialog, previews) is
design note 3 (`M7-design-colour-window.md`). The Edit Texture tool is design note 2. Spec references are to
`spec/03_colour.md` unless named.

## 1. What the spec asks, by section

| Section (lines) | Requirement | Kernel answer |
|---|---|---|
| §1.2 (58-69) | Ordered palette list. At least one visible palette. One current palette. Hidden palettes excluded from lists, export and the dropper, and not editable. Unique palette names (trimmed, case-sensitive) with `<name> 2` suffixing. A project flag for automatic colour update. | §3, §4, §6 |
| §1.3, §1.4 (71-105) | Palette: id, name, ≥ 1 style, ordered swatches, hidden. Swatch: one value per style. Kind is shared across styles; texture ↔ colour never converts. A stable stop index. | §5. The stop index is the stop's position in the sorted list as the window tracks it (§5.5) |
| §1.5 (107-122) | Per-scene style map. New palettes appear in every scene with their first style. | §4.3 |
| §1.8, §1.9 (143-173) | Default palette preset. Naming defaults. | §4.1, §4.4 |
| §2.4 (214-222) | One current colour. Picking switches the palette. A deleted current swatch moves to the next, else the previous, else none. | §3 |
| §2.5 (224-240) | Enablement. A disabled command called through the command layer returns its code. | §7 |
| §3 (242-308) | Palette commands. | §4.1 |
| §4 (312-394) | Styles, Tint Offset and Tint Blend, with their algorithms. | §4.2, §4.5 |
| §5 (398-449) | Swatch commands. | §4.4 |
| §6.3 to §6.5 (484-508) | The editor commits one step "Edit Colour". Every control maps to `colour.swatch.set`. | §4.4, §8 |
| §6.6 (510-524) | Texture properties: Tile applies to zones painted afterwards; "Edit Texture" is one step. | §4.4 |
| §7.5 (563-570) | The deformable flag, "Change Deformable Attribute". | §4.4 |
| §11.3 (784-790) | The automatic colour update flag (the template paste itself is M9's). | §4.6 |
| §12 (820-895) | `.animpal`: container, manifest, palette JSON. | §6 |
| §15 (924-963) | Codes and undo labels. | §9 |
| §16 (967-1086) | The command table, SwatchSpec, `dryRun`, `needs_confirmation`, `styleId` default and `"all"`. | §4 |

## 2. Where the code goes

- `crates/colour` (pure, no document):
  - `hsv.rs`: RGB ↔ HSB/HSV in integer and real forms, the 03 §6.2 ranges;
  - `tint.rs`: §4.5 and §4.6 on one RGBA;
  - `gradient.rs`: stop evaluation, sorted insertion, the solid ↔ gradient conversions of §6.4;
  - `palette_json.rs`: the §12.3 object, read with validation (every rule of §12.3 and 15.1's `colour.invalidValue`)
    and written in schema order;
  - `animpal.rs`: the manifest of §12.2 and the bare-JSON form.
- `crates/executor/src/commands/`:
  - `colour_palette.rs`: palette.* and style.*;
  - `colour_swatch.rs`: swatch.*, current.get, usage.list, sceneStyles.get, autoColourUpdate.set, the four events;
  - `colour_tint.rs`: tintOffset and tintBlend;
  - `colour_file.rs`: palette.import and palette.export; texture intake, shared with vectorization's texture swatch
    (moved from `draw_vectorize.rs`, unchanged in its output);
  - `colour_ui.rs`: palette.select, editor.open and close, tintDialog.open, swatchNames.set.

## 3. The current palette and the current colour

- **State.** `AppContext` gains `palette: Option<Id>` (the current palette, 03 §1.2) next to the existing
  `colour: Option<(colourId, paletteId)>`.
  - The invariant: when `colour` is `Some((c, p))`, `palette` is `Some(p)`.
  - `palette` alone is `Some` when the current palette is empty.
  - Both are saved in `session.json`: `currentColourId` as now, plus `currentPaletteId`.
- **The index rule (§2.4).** `AppContext` also keeps `colour_index`: the current swatch's index in its palette when it
  was made current or last repaired. After any transaction (the existing repair pass), if the current colour no longer
  exists:
  - the swatch at `min(index, len - 1)` of the current palette becomes current, which is "the next, or the previous
    when it was last";
  - when the palette is empty, the colour becomes none;
  - when the current palette is gone, the first visible palette becomes current with its first swatch.
  This one rule serves Delete Colour, Delete Palette, the undo of Add Colour and an agent's `colour.palette.set
  {mode: "replace"}` alike.
- **The successor over a transaction (ruling G-17 item 2; findings SA-02, SA-03).** The remembered index alone picks
  the wrong swatch when one transaction removes several swatches, or when the palette itself goes. So after every call
  (a batch counts as one) the repair first reads the current colour's palette as it was before the call. The document
  shares that palette, so nothing is copied (`Observed::colour_palette`). When the current colour no longer exists:
  - the first swatch that followed it before the call and still exists in that palette becomes current;
  - else the nearest one before it that still exists;
  - else none. Built on the proposal, not a stop: when the palette then holds only new swatches (a replace that kept
    no id), its first is current, since a palette with swatches always has a current one;
  - when its palette is gone or hidden, the first visible palette becomes current with its first swatch.
  The index rule above remains for a context with no earlier list (a project opened, a session restored), and then a
  palette other than the remembered one starts at its first swatch. Both are linear in the palette's length. Tests:
  `c71_colour::successor`.
  - A repair that changes the current colour emits `colour.current.changed`, as `colour.current.set` does.
  - A hidden palette never becomes current.
- **`colour.current.changed` with no colour.** When the current palette is empty, the event's `colourId` is `null`
  (03 §1.7 uses `null` for "no colour"). This changes an M2 event's declared payload (`colour_id: String` becomes
  nullable); the search rule is run on every test naming `colour.current.changed`.
- **`colour.current.get`** answers `{paletteId, colourId, styleId, swatch}`:
  - `styleId` is the current scene's style for that palette, or the palette's first style without a scene;
  - `swatch` is the §12.3 swatch object;
  - `colourId` and `swatch` are `null` when the palette is empty;
  - with no project it answers `no.project` (needs_project).
- **One state, one answer.** `colour.current.get`, `colour.palette.list`'s `currentPaletteId`, `app.state`'s current
  colour (where it reports one) and the canvas scene's `currentColour` read the same two fields. A test reads all of
  them after each command of §4 and after undo and redo.

## 4. Commands

Every action stages its document change as entry patches (`cx.patch_entries`) in one transaction, sets its 03 §15.2
undo label, and emits its 03 §16.3 event once, after the patch.
- A `dryRun` call stages and emits nothing.
- A refused call changes nothing.
- Events carry only effective changes (the C4.1 change-event rule): renaming to the same name is accepted, changes
  nothing and emits nothing.

### 4.1 Palettes

- **`colour.palette.list {includeHidden}`.** Palettes in list order: `{id, name, hidden, styles, swatchCount}`, plus
  `currentPaletteId`.
- **`colour.palette.get {paletteId, includeUsage, thumbnails, thumbnailSize}`.** The §12.3 object.
  - `usageCount` per swatch comes from the usage index (§4.6).
  - `thumbnail` per swatch is a base64 PNG of the current scene's value:
    - solid: filled;
    - gradient: across (linear) or from the centre (radial);
    - texture: the image scaled to fit.
    Every thumbnail is drawn over the checker of §2.3 by the final renderer (`tt-render`), so it is the export's
    pixels.
  - The thumbnails one read renders are bounded before any is drawn (ruling G-17 item 8, finding SA-09): at most
    65,536 x 32 x 32 pixels (swatches x side x side); past it `limit.exceeded` with `pointer`, `limit:
    "thumbnailPixels"`, `maximum` and `actual`. Tested at the bound and one past through a test hook.
  - A hidden palette is readable by id (§1.2: "Agent queries list them only when explicitly requested").
- **`colour.palette.create {name?, preset, styles?, swatches?, makeCurrent}`.**
  - `preset: "default"` builds the §1.8 palette (`tt_model::defaults`, unchanged).
  - `"blank"` with no `swatches` gives one opaque black swatch `New 1` (§3.1, the §17 default).
  - `styles` names the styles in order (default `["Default"]`).
  - `swatches` are SwatchSpecs (§16.3, line 1020), replacing SI-025's placeholder.
  - The name defaults to `Palette N`.
  - Appended to the list. Every scene gets the first style.
  - Label "Add Palette"; event `created`.
- **`colour.palette.set {paletteId, palette, mode}`.** `palette` is a §12.3 object, replacing SI-025's placeholder;
  its `id` must be absent or equal to `paletteId`.
  - `merge`: styles matched by id are renamed, unknown style ids are added (each swatch then needs a value for them),
    swatches matched by `colourId` are updated, new ones are created.
  - `replace`: also removes styles and swatches absent from the object. Scenes using a removed style get the first
    remaining style. The object's lists are the palette's, in the object's order (ruling G-17 item 3, finding SA-04).
  - `merge` keeps the palette's order: matched styles and swatches stay in place, new ones are appended in the
    object's order.
  - An order change alone is a change: one step "Edit Palette", event `edited`, with `created`, `updated` and
    `removed` empty.
  - The object's `name` is ignored: `colour.palette.rename` renames (ruling G-17).
  - A texture swatch round-trips (03 line 1082; ruling G-18, stated). A value whose `image` is an entry the palette
    already references is kept as it is (not taken as a file path), so the object as read sets back unchanged. A value
    that omits `image`, for a texture swatch and a style the palette holds, keeps that style's stored image and size:
    an agent changes a texture's `tile` without naming its image. Any other `image` is a file path for the intake.
  - The result is `{paletteId, created, updated, removed}`.
  - A colour id used by another palette is refused with `colour.invalidValue` (an id is never shared, §3.6 item 4).
  - Label "Edit Palette" (03 §15.2 names none for this command; recorded as SI-253); event `edited`.
- **`colour.palette.duplicate {paletteId, name?}`.** New palette, style and colour ids, inserted after the source,
  becomes current.
  - `idMap` is `{oldId: newId}` for the palette, every style and every swatch, replacing SI-025's placeholder.
  - Every scene shows the copy's first style, as for any palette added later (03 §1.2; ruling G-17 item 4, finding
    SA-05).
  - Label "Duplicate Palette"; event `created`.
- **`colour.palette.rename {paletteId, name}`.** Label "Rename Palette"; event `renamed`.
- **`colour.palette.delete {paletteId, confirm}`.**
  - Without `confirm`, it answers the executor's `needs_confirmation` with code `colour.needsConfirmation` and
    `{usageCount}` (§16.1 item 2) and changes nothing.
  - With `confirm`: the palette, its project entry and every scene's style-map key are removed in one step ("Remove
    Palette"). `orphanedReferences` is the number of uses left pointing at its colours.
  - Refused for the last visible palette (`colour.lastPalette`) and for a hidden palette (`colour.paletteHidden`).
  - Event `deleted`.
  - Each drawing using one of its colours keeps the colour's definition as it was (§8, "Copies at removal").
- **Import and export:** §6.

### 4.2 Styles

- **`colour.style.list {paletteId}`.** `{styles: [{id, name, index, sceneIds}]}`; `sceneIds` lists the scenes whose
  map selects the style, in scene order.
- **`colour.style.duplicate {paletteId, styleId?, name?, selectForScene, sceneId?}`.**
  - The source defaults to the current scene's style.
  - The copy has the same colour ids and copied values, is inserted after the source, and is named `Style N` by
    default.
  - With `selectForScene` it is selected for `sceneId` (default: the current scene) in the same step.
  - Label "Duplicate Style"; event `colour.style.changed {change: "created"}`.
- **`colour.style.rename`.** Label "Rename Style"; event `renamed`.
- **`colour.style.delete {paletteId, styleId, replacementStyleId?}`.**
  - Removes the style and its value from every swatch.
  - Scenes that used it take `replacementStyleId` or the first remaining style; the result lists
    `reassignedSceneIds`.
  - Refused for the only style (`colour.lastStyle`).
  - Label "Delete Style"; event `deleted`.
- **`colour.style.select {paletteId, styleId, sceneId?}`.**
  - Sets the scene's map entry (§1.5) for the current scene by default.
  - Refused with `render.noScene` when there is no scene (the existing code for "no scene").
  - A hidden palette's style may be selected for a scene: every scene's map holds one entry per palette, hidden ones
    included (§4.3), and selecting one changes what its artwork shows (ruling G-18, stated). Only the unknown
    palette or style is refused (§7).
  - Label "Style Change"; event `colour.sceneStyle.changed`.
- **`colour.sceneStyles.get {sceneId?}`.** `{sceneId, styles: {paletteId: styleId}}` in palette order, hidden
  palettes included only when the map holds them.

### 4.3 The scene style map's invariants

Every scene holds exactly one entry per palette, in palette order. The model already checks this. Each command that
adds, removes or reorders palettes or styles patches every scene in the same transaction, so undo restores the maps
whole (§3.4 "undo restores … per-scene styles").

### 4.4 Swatches

- **`colour.swatch.list {paletteId?, styleId?, sceneId?, kind?, includeUsage}`.**
  - The palette defaults to the current one.
  - The style is `styleId`, else the style of `sceneId` (default: the current scene), else the first style.
  - Each entry is `{colourId, name, kind, index, deformable, value}`. `value` is the §12.3 value, replacing SI-025's
    placeholder; `width` and `height` are included for a texture.
- **`colour.swatch.get {colourId, sceneId?, thumbnail, thumbnailSize}`.**
  - `swatch` is the §12.3 swatch with every style.
  - `resolved` is the value for the scene's style.
  - Texture size and thumbnail as in palette.get.
- **`colour.swatch.create`.** The SwatchSpec fields plus `paletteId?`, `copyFrom?`, `index?` and `makeCurrent`
  (default true).
  - The initial value follows §5.1 item 2 when neither `value` nor `values` is given.
  - `kind: "texture"` takes `value.image` as a file path (§16.3 line 1021). The image is decoded, stored in the
    package (§6.3 below), and gets tile on and deformable off unless given.
  - Placed after the current swatch when it is in the target palette, else at the end; `index` overrides this.
  - Label "Add Colour" or "Add Texture"; event `colour.swatch.changed {change: "created"}`.
- **`colour.swatch.set {colourId, styleId?, name?, kind?, rgba?, stops?, image?, tile?, deformable?, values?}`.**
  - `styleId` defaults to the current scene's style; `"all"` means every style.
  - `rgba` and `stops` set the value of the target style(s) and must suit the kind.
  - `kind` converts as §6.4 says, in every style:
    - solid → gradient: two stops of the solid colour at 0 and 1;
    - gradient → solid: the first stop's colour;
    - linear ↔ radial: the stops are kept;
    - texture ↔ colour: refused with `colour.kindChangeNotAllowed`.
  - `image` and `tile` apply to texture swatches only. `image` is a path, imported as in create.
  - `values` is `{styleId: value}`: it sets the styles it names and leaves the others as they are; it need not
    name every style (ruling G-18 item 4, H-02 not a defect).
  - Omitted fields keep their values (§16.1 item 3).
  - Label: "Change Deformable Attribute" when only `deformable` changes; "Edit Texture" for a texture swatch;
    otherwise "Edit Colour".
  - Event `colour.swatch.changed {change: "edited", styleId?}`; `styleId` is present when exactly one style changed.
- **`colour.swatch.delete {colourId, replaceWith?}`.**
  - Removes the swatch from every style. Label "Remove Colour".
  - Each drawing using it keeps the swatch's definition as it was, in the same step (§8, "Copies at removal").
  - `replaceWith` recolours every use through the existing `colour.recolour.apply` planner, in the same step (§5.4,
    §9.3). The result is `{orphanedReferences, replaced}`.
  - Both counts are uses in artwork (zones, lines, brush strokes, texts), as `colour.usage.list` counts them without
    pens. Pens using the colour are recoloured too (the planner's `includePens`), but they are counted in neither.
  - What the recolour skipped is reported in recolour's own form, as warnings, because A's result has no member for it
    (ruling G-17 item 5): `colour.recolourSkipped` naming the locked drawings, and a second one naming a protected
    colour (SI-061). Their uses are in `orphanedReferences`. The member is proposed for A (SI-261's list).
  - The current colour then follows §3's index rule.
  - Event `colour.swatch.changed {change: "deleted"}`.
- **`colour.swatch.move {colourId, index}`.**
  - `index` is 0-based within the palette. Past the last index it is refused (`arg.invalid`, with the palette's
    length in the details), not clamped: one answer for one value.
  - Label "Move Colour"; event `moved`.
- **Textures and Tile (§6.6).** The mapping of zones already painted is not touched by a Tile change; only later
  paints use the new flag. `colour.paint.apply` already reads the flag when it computes the default matrix, so
  nothing changes there.

### 4.5 Tint offset and blend

- `colour.tintOffset.apply` and `colour.tintBlend.apply` apply §4.5 and §4.6 to every solid swatch and every gradient
  stop of the target style. The style defaults to the current palette's style in the current scene. Texture swatches
  are left as they are.
- The maths is `tt-colour`'s:
  - integer RGBA in;
  - HSB in reals;
  - rounding to the nearest value, ties away from zero, so results are independent of the platform's rounding;
  - every channel saturating.
- `dryRun` returns `changed: [{colourId, before, after}]` (the §12.3 values) and changes nothing. The window's live
  preview uses it (design note 3), so the preview and the commit are one computation.
- Labels "Offset Style" and "Blend Style"; event `colour.style.changed {change: "tinted"}` (§16.3: "created, renamed,
  deleted or tinted").
- Offsets apply to the values at the call (§4.5 "never cumulatively"). The window sends the dialog's totals, not
  deltas.

### 4.6 Usage, the flag

- **`colour.usage.list {colourId?, paletteId?, scope, sceneId?, elementIds?, drawingIds?, includePens,
  includeObjectIds}`.**
  - It counts zones, lines, brush strokes and texts per (colour, drawing), with `elementId` (the drawing's bank's
    element) and `sceneIds` (scenes whose elements use that element), in drawing order.
  - Pens that reference a colour are listed when `includePens` is set.
  - It reads the same walk as `colour.missing.list` (`colour_recovery::used_colours`, extended to count). The test
    checks the two agree.
- **`colour.autoColourUpdate.set {enabled}`.** The project flag (the model field exists). Undoable, as 03 §16.3's
  Undo column says ("yes"). 03 names no label; "Auto Colour Update" is used (SI-253). It has no event of its own
  (spec A declares none); the project's `doc.changed` covers it.

### 4.7 The window commands (kind `ui`)

- **`colour.palette.select {paletteId}`.**
  - Sets the current palette and its first swatch as current (§2.3), or none when the palette is empty.
  - Not undoable. Emits `colour.current.changed`.
  - Refused for a hidden palette (`colour.paletteHidden`).
- **`colour.editor.open {colourId?}`.**
  - The target defaults to the current colour.
  - Its effect is kernel UI state: `ui.colour.editor = Some(colourId)`. A host-only notice `shell.colourEditor
    {open: true, colourId}` lets the window show it, as `ui.preferences.open` does (ADR-0021: not forwarded to MCP
    clients).
  - Headless, it records the state and shows nothing.
- **`colour.editor.close {commit}`.** Clears the state and sends `shell.colourEditor {open: false, commit}`.
  - The window commits its pending edit with one `colour.swatch.set` when `commit` is true, and drops it otherwise.
  - Where the pending value lives, and what happens to it, is §4.8 (ruling G-5).
- **`colour.tintDialog.open {mode, paletteId?, styleId?}`.** UI state and `shell.tintDialog`, as the editor.
- **`colour.swatchNames.set {visible}`.** A persisted user preference (§2.3 "persisted view preference"), kept with
  the window state in the settings (ADR-0014 §13). It is announced by the host-only `shell.colourNames {visible}`.
  - No declared query reads it, so the window reads it through `window.panel.list`'s panel state if that carries
    panel options, else through the notice at startup.
  - Recorded as SI-254, settled in design note 3 before C7.1b code.

### 4.8 The colour editor's pending edit (ruling G-5)

**The form built: the reduced form.** The kernel holds whether the editor is open and its target. The pending value
lives in the window:
- No declared command can put a value into kernel state without changing the document.
- The host's report path (`report_shell`) is a host notice, not a kernel write.
- A copy the window reports would trail what the window shows, which would break condition 2.

The addition for the user's spec A list is `colour.editor.get` (query: `{open, colourId, styleId, pending: value |
null}`), so that an agent could read a pending edit. Until the user adds it, an agent sees the editor's target
through the `shell.colourEditor` notice only in the window's own host, never over MCP.

| Condition | What is built | Test |
|---|---|---|
| 1. Never in the document before the commit | The pending value is the window's preview. It substitutes the swatch's entry in the window's colour table (solids) and the swatch's gradient records (gradients), and touches nothing in the kernel. `colour.swatch.get`, `colour.palette.get`, `render.frame.run`, export and save answer the committed value while an edit is pending. | Kernel: `c71_colour::editor`, with the editor open with a target, has every read and render answer the committed value and a save hold it. Window (C7.1b): a pending drag, then `colour.swatch.get` and a final-renderer frame compared with the committed value. |
| 2. An agent's close commits exactly what the window shows | On `shell.colourEditor {open: false, commit: true}` the window sends one `colour.swatch.set` with the value it is drawing at that moment (one step "Edit Colour", one `colour.swatch.changed`). `commit: false` drops the preview, so the next frame draws the committed value. | C7.1b Vitest and an MCP-form D-39 row: the shown value (read from the editor's fields and the canvas colour table) equals the committed swatch after `colour.editor.close`; one history entry, one event. `commit: false`: the next frame's colour table equals the committed value. |
| 3. Target fixed at open; a change by anyone drops the pending edit | The target `(colourId, styleId)` is fixed when the editor opens or re-targets. While an edit is pending, any `colour.swatch.changed` naming the target, or a `colour.style.changed` / `colour.palette.changed` that deletes or edits its style or palette, drops the pending edit. "By anyone" includes an agent, the person's own undo, an import and a tint. The status line says "The colour was changed elsewhere; your edit was dropped", and the editor shows the new committed value. A deletion of the target closes the editor with the line "The colour was deleted". | C7.1b Vitest: each event kind during a pending edit (deletion included) drops it and shows the line; an unrelated swatch's change keeps it. D-39: an agent deletes the target during a pending edit. |
| 4. Undo and redo while an edit is pending | Undo and redo are document changes like any other: the window's Edit › Undo and an agent's `edit.undo` both apply the last committed step. If that step touches the target (condition 3), the pending edit is dropped with its line; otherwise the pending edit stays on screen and is still committed by close or re-target. No step is ever half a drag: drag values never enter the document, and the one commit is the release, the re-target or the close. | C7.1b Vitest: undo of an unrelated step keeps the pending edit; undo of the target's last edit drops it. Kernel: the history holds one "Edit Colour" per commit (`c71_colour::editor`). |
| 5. The form | The reduced form above, with the spec A addition named. | — |

**Headless.** `colour.editor.open` and `close` set and clear the target, and there is no pending value.
`colour.editor.close {commit: true}` with no window commits nothing and answers `{}`: there is nothing pending to
commit.

### 4.9 Undo and redo announce what they changed (ruling G-17 item 1, finding SA-01)

An undo or a redo emits the colour events of what it changed, as the forward call did. The events are derived from the
palettes and scene style maps that differ between the document before the step and after it, never from the command
that made the step, so the undo or redo of one command, of a batch and of an import go through one function
(`colour_model::replay_events`, called by `commit` for undo and redo transactions). `doc.changed` is still emitted
first, and the window keeps re-reading on it. A forward call keeps its handler's events (§4.1 to §4.6), unchanged.

| What differs | Event and payload |
|---|---|
| A palette only after / only before | `colour.palette.changed {paletteId, change: "created" / "deleted"}` |
| A palette's name | `colour.palette.changed {paletteId, change: "renamed"}` |
| A style only after / only before; a style's name | `colour.style.changed {paletteId, styleId, change: "created" / "deleted" / "renamed"}` |
| A swatch only after / only before | `colour.swatch.changed {paletteId, colourId, change: "created" / "deleted"}` |
| The same swatches in another order | `colour.swatch.changed {..., change: "moved"}` for the one swatch whose move explains the new order; when no single move does, for each swatch whose place changed |
| Values only, in one style, of two swatches or more | `colour.style.changed {paletteId, styleId, change: "tinted"}` |
| Any other change of a swatch present on both sides | `colour.swatch.changed {..., change: "edited"}`, with `styleId` when only one style's value of it changed |
| The styles' order, or a palette change none of the above names | `colour.palette.changed {paletteId, change: "edited"}` |
| A scene maps a palette (present on both sides) to another style | `colour.sceneStyle.changed {sceneId, paletteId, styleId}`, naming the style chosen after the step |

Events come in project order of the palettes (those only after last), then the scenes. A value is compared only for
styles present on both sides: a created or deleted style brings or removes a value of every swatch, and its own event
names that. A scene style entry added or removed with its palette has no event of its own: the palette's event covers
it.

The step is named by its shape, not by the command that made it. Ruling G-20 item 3a accepts this:
- The undo or redo of a tint on a palette with one colour swatch answers `colour.swatch.changed` `edited`, with its
  `styleId`.
- The undo or redo of two swatch edits in one style in one batch answers one `colour.style.changed` `tinted`.

In both cases the events name the same changed values.

The comparison is linear in the palette (ruling G-20 item 1). Each palette's swatches are indexed by colour id once.
The single move is found by comparing the two orders from both ends: the first and the last place where they differ
bound the one stretch a single move can explain. `the_linear_single_move_answers_as_the_quadratic_rule` checks this
against the earlier per-candidate rule on 4,000 random orders. The rule is the model's (`change::one_move`, ruling
G-22), which also writes such a reorder of any child list as one `move` in the change record. The pinned undo and redo times at 10,000 swatches are
in handoff r2 of C7.1a.

Known limits, built on the proposal, not a stop:
- The redo of an import announces each palette as `created`, not `imported`.

Tests: `c71_colour::history_events`: undo and redo of a swatch edit, a tint, a style select, a palette rename, a palette
delete, a batch of three, a move and a create. Each is compared with the forward call's events: the same kinds and ids,
with `created` and `deleted` swapped on undo. A control with the call removed fails all six tests.

## 5. Values and their validation

- **Two layers, two codes (ruling G-18 item 2, finding H-01; SI-263).** A parameter spec A declares with a type
  (`rgba: colour`, `stops`) is refused by the argument layer with `arg.invalid` before the handler runs. The contents
  of `value`, `values`, `palette` and `swatches` are declared only as `object` or `array` and are judged by the
  validator below alone (`colour.invalidValue`). A bound is checked before the value is cloned or normalised (ruling
  G-17 item 11).

Every value entering the kernel (`swatch.create`, `swatch.set`, `palette.set`, `palette.create`, import) passes one
validator in `tt-colour::palette_json`. It refuses with `colour.invalidValue`, whose details carry `pointer`, `rule`
and, for a bound, `limit`, `maximum` and `actual`:
- a value whose shape does not suit the kind;
- `rgba` not `#RRGGBB` / `#RRGGBBAA` (the 6-digit form is read as opaque; stored as 8 digits);
- stops fewer than 2, more than 256 (SI-251), a position outside 0 to 1 or not finite;
- `values` missing a style of the palette or naming one it lacks;
- a texture image past the bound (§6.3).
- **Sorting.** Stops are stored sorted by position. The sort is stable, so equal positions keep their given order:
  one stored form for one input. A position of `-0.0` is stored as `0.0` (ruling G-17 item 7).
- **Ties in tint offset.** A channel is snapped to a multiple of 1e-9 before it is rounded (ruling G-17 item 6), so a
  value whose exact form is a tie rounds away from zero whatever the floating-point error, while 0.4999999 is not a
  tie and rounds down (`tt_colour::hsb::channel`).
- **Bounds (F-127).** Each is tested at the bound and one past it:
  - 256 stops;
  - 65,536 swatches in one call or one imported palette;
  - 1,024 palettes in one import;
  - texture images at most 4,096 pixels a side (the final renderer's texture bound, `draw_render::MAX_TEXTURE_SIDE`,
    so every accepted texture renders) and 256 MB a file;
  - names per the model's rules (palette and style 128 characters, no file-system characters; swatch 128).
  An empty name gives `colour.nameEmpty`. A forbidden character or a long name gives `arg.invalid` with the rule
  (03 names no code for them).
- SI-251 is updated with the texture side (4,096, not the import limit's 16,384). Ruling G-7 accepts the bounds.

## 6. The palette file and texture intake

- **Export (`colour.palette.export {paletteIds, path, overwrite}`).**
  - `path` goes through the existing file-path policy of 11 §6.2 (the helper the project save and the render output
    use: scopes, absolute paths, the agent's roots); `.animpal` is appended when no extension is given.
  - Codes: an empty list gives `colour.nothingToExport`; a missing folder, a relative or a malformed path gives
    `colour.invalidPath` (ruling G-16 item 11); a path outside an agent's roots keeps `fs.outsideRoots`; the empty
    string is refused by the argument layer as `arg.invalid` (ruling G-18 item 6; SI-263); an existing file without
    `overwrite` gives `colour.fileExists`; any write error gives `colour.writeFailed`.
  - The file is written to a temporary name in the same folder and renamed, so a failed export leaves no partial
    file.
  - Hidden palettes are refused (`colour.paletteHidden`).
  - It is a job when it can pass 100 ms (F-134): the executor's job form, with progress per palette and per texture
    and Cancel between them. A cancelled export leaves nothing.
- **The archive.** Zip (10 §6.2):
  - `mimetype` first, stored, `application/x-animpal+zip`;
  - `palettes.json` deflated;
  - `textures/<name>.png` stored, the same entry paths as the project package's.
  A palette set with no textures is written as the same archive (03 §12.1 lets a writer choose; one form is
  written). Author and copyright come from the user's preferences (01 `general.author` and `general.copyright` if
  declared, else empty).
- **Import (`colour.palette.import {path, onIdConflict, paletteNames?}`).**
  - Both forms are read. The form is told by the zip signature (ruling G-16 item 4): a file starting with a local
    header or an empty archive's end record is the archive; any other is the bare manifest, read through a bounded
    reader (64 MiB, tested at the bound and one past), with an optional UTF-8 byte-order mark and any JSON white
    space before its `{`. Neither form gives `colour.invalidFile` (`reason: "notZip"`).
  - Codes: wrong `format` or no `palettes.json` gives `colour.invalidFile`; a newer `formatVersion` gives
    `colour.unsupportedVersion`.
  - The archive reader is the project container's, with its limits: entry count (70,000); the central directory, bounded
    before it is read (at most 46 + 3 x 65,535 bytes per record and 32 MiB in all; finding SB-01); ZIP64; path rules.
    There is no compression-ratio bound as such (ruling G-16 item 14 corrects this note): what stands for one is the
    declared uncompressed total (4 GiB) and each entry read only to its declared size and to its own limit (the
    manifest 64 MiB, a texture 256 MiB), so a deflate stream past its declared size is refused, never inflated
    further. An entry path that leaves the root, or a texture path outside `textures/`, is `colour.invalidFile`.
  - Entry names are exact: two entries whose names differ only in case are two entries, each read for the manifest
    path that names it (ruling G-16 item 14; test).
  - Unknown fields are ignored (§12.3).
  - `paletteNames` filters by name.
  - Names are made unique.
  - The id conflict policy (§3.6 item 4):
    - `copy`: new ids, as Duplicate Palette;
    - `replace`: the palette is replaced in place, as `colour.palette.set {mode: "replace"}`;
    - `skip`: the palette is left out.
    An id of the file valid for the model and unused is kept whatever its text (03 line 893: ids are opaque; ruling
    G-16 item 3). An id in use, or one the model cannot hold, gets a new id. `reIdentified` lists every id of the file
    not kept, in file order: the palette's, its styles', its colours'. `renamed` lists `{from, to}`.
  - Known limit: the bundle export's and the lint's colour walks (M2) still find colour ids in drawings by their
    `col_` text; a colour kept with another text is not found there (M11 hardening list).
  - Textures go through the intake below. A missing one gets the `Deleted texture` placeholder value (a 1 x 1
    mid-grey PNG) and is listed in `missingTextures`, with warning `colour.textureMissing`.
  - One step ("Import Palette"); the first imported palette becomes current; event `imported` per palette.
  - A job when it can pass 100 ms, as export.
- **Hostile files (ruling G-9).** Each of these is refused with `colour.invalidFile` (or `colour.invalidValue` for a
  value), and nothing is imported. The whole import is planned and validated before anything is staged, so no import
  is ever partial:
  - two entries of one name;
  - an entry whose declared size is smaller than its data (the reader stops at the declared size and refuses the
    entry);
  - a manifest that names a texture the archive lacks: the `Deleted texture` placeholder of §3.6 item 3, which 03
    asks for, with `colour.textureMissing`. That is 03's answer, not a refusal, and the test says so;
  - a texture entry that is not an image (`colour.imageLoadFailed`);
  - a JSON number out of range for each numeric member: `formatVersion`, stop `position`, `width`, `height`;
  - swatch ids colliding inside the file;
  - and §8.1's: a newer version, a path outside `textures/`, a declared total past 4 GiB or an entry past its own
    limit (the bound standing for a compression ratio), a central directory past its bound, a corrupt archive.
- **Nothing is kept from a refused or rolled-back call (ruling G-16 item 2, finding SB-02).** A texture's PNG is staged
  with the call (`Effect::Blob`) and enters the project's store only when the call is accepted: a refusal decided after
  an earlier texture was encoded, a dry run and a batch whose later step fails leave the store as it was. An undone
  import keeps its entries in the store for the redo (MED-04), and a save writes only the entries the document
  references. The refusal tests' snapshot includes the store's entry names (finding SB-10).
- **Prepared imports are bounded (ruling G-16 item 13).** The file prepared on the caller's thread (ruling G-11) is
  kept at most eight at a time and at most 512 MiB in all (their manifests' and encoded textures' bytes). A
  preparation stops once it passes 512 MiB and is not kept; the call's handler then prepares the file on the document
  thread, with the same result. The largest memory at the bounds: 512 MiB kept, plus per caller preparing now at most
  512 MiB and one texture in hand (a 4,096-square texture decoded and premultiplied, 2 x 64 MiB, and its PNG), plus
  the parsed manifest (at most 64 MiB of JSON).
- **Texture intake.** One function serves Add Texture, `swatch.set {image}`, import and vectorization's texture:
  - decode with `tt-io`'s bounded decoder (PNG, JPEG, BMP, GIF, TIFF, TGA and flattened PSD: every format 03 §5.2
    lists; SI-255 withdrawn);
  - the texture bound is the decoder's own limit (ruling G-16 item 7, finding SB-08): the declared size is checked
    from the header, before any pixel is allocated, at 4,096 a side and 4,096 x 4,096 pixels; a refusal is
    `colour.invalidValue` with `limit` (`textureSide`, `texturePixels`, `imageBytes`), `maximum` and the real
    `actual` (ruling G-18 item 3); `colour.imageLoadFailed` stays for unreadable data;
  - a PSD keeps its merged transparency by the format's rule (ruling G-16 item 5, finding SB-05): the composite has an
    alpha channel when the colour mode's channels are followed by one more and the layer section's count is negative;
    otherwise it is opaque;
  - premultiply, then encode as PNG (`tt_render::encode_png`, straight alpha in the file);
  - store under `textures/<sha256 prefix>.png` in the project's blob store, content-addressed, as vectorization
    already does;
  - a failure gives `colour.imageLoadFailed` with the decoder's reason.

### 6.1 Decoded textures: where they are held and what is evicted (ruling G-7 (b))

- **Stored form.** A texture is stored as a PNG in the project's blob store: compressed, at most 256 MB a file. It is
  decoded only to draw it.
- **The final renderer.** Decoded textures are held only during one render, in `draw_render::Builder`'s texture map,
  keyed by entry path; a texture used by many objects is decoded once. A decoded texture is at most 4,096 × 4,096 × 4
  bytes (64 MB) under the intake bound.
- **Correction made while building (not a stop, F-69).** The LRU eviction first proposed here cannot work: the renderer
  rasterises after the last item, and every image paint holds its pixels until then, so a dropped map entry frees
  nothing and a second decode would hold the bytes twice. The bound is therefore on what one render holds: at most
  **1 GiB** of decoded textures (`MAX_HELD_TEXTURE_BYTES`, sixteen textures at the 4,096 side). Past it the render is
  refused with `limit.exceeded` (`limit`, `held`, `next`), never drawn from a reduced image, so the final renderer
  stays the reference picture. Bitmap nodes keep M3's own bound and are not counted. Everything is dropped when the
  render ends.
- **The window's draw** (TTRD kind 3 bitmap records and texture slots) holds textures in the GPU texture cache of the
  canvas back ends. Design note 3 states that cache's bound and eviction, and G-7 (a): a texture past the device's
  largest texture side (read from the device) is drawn downscaled in the view, with the tolerance stated in its
  row; the final renderer uses the full image.
- **A test** (`c71_palette_file::c71a_file::textures`) lowers the bound through the test hook
  (`hooks::set_held_texture_bound`) instead of decoding 4,096-square textures, because the rule is the same at any
  size. D1's Ink (a line and a text) and Skin are replaced by two 32 x 32 textures, so one texture is used twice and is
  counted once. At exactly the two textures' bytes the picture equals the unbounded render. One byte less refuses with
  `limit.exceeded` (`limit`, `held` 4,096, `next` 4,096) and draws nothing. A control shows that the textures are in
  the picture. (As built; not a stop, F-69.)

## 7. Enablement and prechecks

Every command's enablement predicate (03 §2.5) and its handler answer with the same code for the same state. One
function per command computes the refusal; the precheck and the handler both call it (declared-is-not-honoured). The
c41 availability matrix gains the C7.1 rows:
- no project;
- one visible palette (Delete Palette disabled);
- one style (Delete Style disabled);
- a hidden palette target;
- an empty palette (Edit and Delete Colour disabled for want of a selected swatch).
`docs/availability-inventory.md` gains the rows.

The target refusals are shared prechecks (ruling G-17 item 9, finding SA-10): an unknown palette, style or colour, and
a hidden palette, answer the same code as the handler for `colour.editor.open`, `colour.swatch.set`, `create`,
`delete` and `move`, both tints, `colour.style.duplicate`, `rename` and `select`, and `colour.palette.rename`, `set`,
`duplicate` and `select` (`prechecks::colour_colour_target`, `colour_palette_or_current_target`,
`colour_palette_target`, `colour_style_select`). `colour.style.select` refuses only the unknown target (§4.2). The
matrix (`c71_colour::prechecks`) has a hidden-palette row and a no-project row for each.

## 8. Deleted colours in pictures (03 §5.4, §1.7): an earlier rule changes

- **Today.** The final renderer's `draw_render::Builder::paint` and the canvas colour table leave an object whose
  colour no palette defines undrawn, with warning `render.colourMissing`.
- **Why it changes.** 03 §5.4 asks that a deleted swatch's artwork keep rendering from the drawing's recovery copy,
  else in the fallback mid-grey (§1.7). With Delete Colour built, this becomes reachable from a person's click.
- **The change.**
  - The final renderer resolves an unknown colour through the drawing's recovery list (10 §4.11; the copy for the
    scene's style by name, else its first value), else `#808080FF`.
  - The warning stays.
  - The canvas scene's colour table gains the same entries (the recovery value or the grey) for every unknown colour
    a drawing in the answer uses.
  - Gradient and texture recovery copies are drawn as their copy (a texture copy whose image is gone is grey).
- **As built.** `draw_render::recovered` resolves a copy from the walked drawing's **own** recovery list (10 §4.11:
  it holds every colour the drawing uses), so the final renderer and the canvas read the same copy. The canvas
  table adds the solid copies of the drawings it shows (`canvas::recovered_colours`); gradient and texture copies
  are in the drawing's payload, which the same walk builds.
- **The window part (C7.1b).** A solid slot whose id the table lacks is drawn grey by both back ends. That comes
  with a reload of a drawing whose solid slots the table no longer holds: today only drawings with gradient or
  texture slots reload when the palette stamp changes, and a swatch converted from solid to a gradient would
  otherwise show grey until the drawing changes.
- **Copies at removal (ruling G-18 item 1, finding H-04).** Every command that removes a swatch from the palettes
  (delete, palette delete, `palette.set` replace, an import with `replace`, an undo or redo that removes one) leaves
  each drawing using it holding the swatch's definition as it was, in its recovery list, in the same step. One pass
  does it for all of them: `colour_recovery::keep_removed`, run in `Cx::settle` before every preview and commit, compares
  the palettes before and after. It writes whatever the drawing's lock: a recovery copy is not a change to the
  artwork, which is drawn as before. Undo restores the list with the swatch. A drawing whose skin job is busy refuses
  the call (`Cx::stage`), as any change of that drawing does. Tests: `c71_colour::fix_round` (paint, edit, delete keeps
  the edited value; delete, save, reopen and recovery bring back id and value; a palette delete with artwork in two
  drawings, one locked).
- **The canvas per drawing (ruling G-16 item 6, finding SB-07).** Two drawings may hold different copies of one
  missing colour. The canvas table carries each shown drawing's own solid copy under `<drawingId>/<colourId>`, read
  first by both back ends (`docs/canvas-format.md` §21), so the window agrees with the final renderer per drawing.
- **The style of a recovery copy.** A copy is drawn in the style the walk draws its palette in, matched by name; since
  ruling G-27 that is the scene's style in the Drawing view too (§8.1), not the first.
- **The search rule.** Before the change, every reviewer test naming `render.colourMissing`, `colourMissing` or the
  missing-colour fixtures is run. Any golden that changes is named with its reason and changed-pixel count in the
  handoff. The canvas corpus is checked for missing colours (none expected).

### 8.1 Which style a colour is read in (ruling G-27, findings R1A-03 and its item 2)

03 lines 116 to 119: a colour takes the style selected for the scene being rendered; a drawing rendered outside any
scene takes each palette's first style. One function answers it for the whole kernel: `colour_model::styles_in(doc,
scene)`, one style for each palette. `shown_styles` and `shown_style` are it for the scene the views show
(`camera_view::shown_scene`: the current scene, else the project's first).

| Reader | Before | Verdict |
|---|---|---|
| Final renderer: render list, exposure-sheet composition, export | the scene's style | unchanged; now through `styles_in` |
| Drawing view: scene answer's `colours`, payload, onion skin, light table | **first style** | fixed: the shown scene's |
| Camera, Top and Side views: scene answer, payload | answer: the scene's; **payload: first style** | fixed: the scene's for both |
| Skin payload's colours and the skin jobs' key | the key held the stamp without the styles | fixed: the stamp covers the styles drawn |
| `paletteStamp` (the window's reload key) | palette and swatch revisions | fixed: also the style each palette is drawn in (`docs/canvas-format.md` §22) |
| `inspect.screenshot` of the Drawing view without a window; `render.frame.run {composition: "activeView"}` of it | **first style** | fixed: the scene's |
| Recovery copies (`recovered`, `recovered_colours`) | the Drawing view: **first style** | fixed: the style the walk draws, by name |
| `colour.pick`'s `rgba` | **first style** | fixed: the scene the call names, else the shown scene's |
| `tile_size` (a texture's natural size for a click and the default mapping) | **first style's image** | fixed: the same rule as `colour.pick` |
| `colour.fillMapping.get` and `.set`, `colour.selection.apply`, `colour.recolour.apply` (gradient and texture mappings) | **first style** | fixed: the shown scene's |
| `opaque` (a zone or line that hides what is under it) | **first style** | fixed: true only when the colour is opaque in **every** style of its palette, because what is removed under it stays removed when the style changes |
| `colour.current.get`, `colour.swatch.list`, `.get`, `.set`, `.create`, `colour.palette.get`, `colour.style.list`, `colour.sceneStyles.get` | the scene's style; with no current scene the first | unchanged; with no current scene now the shown scene's, as the views |
| `draw.drawing.render` | each palette's first style; `styleId` for its own palette | stays (line 118: no scene context) |
| `element.drawing.list {thumbnails}`, `xsheet.exposures.get {include: ["thumbnails"]}`, a drawing's derived `thumbnail` | first style | stays: agents' queries of a drawing, outside a scene |
| Drawing thumbnails of the Exposure Sheet and of the Cells and Drawing pages (`thumbnails_read`); the Timeline draws none | first style | **recorded limit**, see below |
| Library thumbnails (M9) | not built | first style (line 118) |
| `colour.palette.create`, `.set`, `.import`, a palette added to every scene | first style | stays (03 §1.5) |
| `colour.recovery.run`, where a style is added by name (`ensure_styles`) | the new style gets the first style's value | stays (SI-067): no picture is drawn from it |

**Thumbnails: a recorded limit, with a proposal.** A drawing's thumbnail in the Exposure Sheet shows each palette's
first style, and its cache key is drawing, revision and size, so neither a style change nor an edited swatch renews it
until the drawing changes or the project is opened again. To follow the scene, the key would take the palette stamp
(§22 of the canvas format), and every swatch commit would then queue every visible thumbnail again. Proposal: an M11
item with that cost measured, not M7.

Tests: `c71_colour::c71a_scene_styles` (seven), one resolver compared over every answer, payload and the export, with
the failing control stated there; `desktop/src/canvas/model.test.ts` (the window's reload); the D-39 row
`Colour panel › style list`, which samples the artwork's colour in the Drawing view's capture.

## 9. Codes and labels

- **Codes:** all from 03 §15.1, plus the generic `arg.invalid`, `no.project` and `render.noScene`, and the help lines
  of `crates/executor/src/help.rs` for each code used for the first time (`scripts/check-message-help.py`).
- **Labels:** 03 §15.2's, plus the two SI-253 names.

## 10. Tests: four builder binaries with modules inside (ruling G-8), all in `check properties`

| Binary | Module | What it proves |
|---|---|---|
| `c71_colour` | `palettes` | Each palette command's result, state, label, event and undo/redo. Unique-name suffixing. Last-palette and hidden refusals. `needs_confirmation` changes nothing. Scene maps restored by undo. |
| | `styles` | Duplicate, rename, delete (with and without replacement), select, list's `sceneIds`, sceneStyles.get. The map invariant after each, and after undo. |
| | `swatches` | Create (each kind, copyFrom, index, the §5.1 initial values), set (each field, `"all"`, kind conversions, the three labels), delete (with `replaceWith`), move (bounds). |
| | `tint` | §4.5 and §4.6 against hand-computed tables at the range ends. `dryRun` equals the commit's `changed`. Textures untouched. A seeded property (256 cases): identity at zero, range kept. |
| | `current` | The index rule over delete, undo, replace and palette deletion. `colour.current.get` against every reader of §3. The event's null colour. |
| | `successor` | §3's successor over a transaction: both traces of SA-02 and SA-03, the last two deleted in one batch, every swatch deleted, the undo of an addition, and undo of each. |
| | `usage` | `usage.list` against `missing.list` and the drawings' zones. Pens. Scope filters. |
| | `editor` | G-5 condition 1 in the kernel. The window commands' state. Their `shell.*` notices, none reaching an MCP client. |
| | `prechecks` | Enablement equals handler over the §7 states. |
| | `history_events` | §4.9: undo and redo announce what they changed, compared with the forward call's events. |
| | `missing_render` | §8: the recovery copy, then grey, in the final renderer and in the canvas table; the two agree. |
| `c71_palette_file` | `round_trip`, `policy`, `refusals`, `hostile`, `textures`, `measure` | Export → import byte-stable and id-keeping. Each id policy. Bare JSON. Every refusal of §6 and G-9 with nothing imported. Texture intake of each format at the bound and one past it. The decoded-texture bound of §6.1. `measure` (ignored; by hand on a release build) gives the durations of SI-256: the commands stay actions under spec A until Q4 is ruled, so there is no job to cancel yet. |
| `c71_gesture` | (design note 2) | The Edit Texture tool's three-way, kernel side. |
| `c71_argument_sweep` | — | Every C7.1 command in the sweep's form. |

Example results, the frontend command types and `c12_kernel_state`'s example preparation are regenerated with each
command (the eight-step list).

# M5 design note: the Exposure Sheet view

Builder: Claude Opus 5.5. For C5.2 (`reviews/M5-C5.2-plan.md`, its rulings E-54 to E-60 in §17), written during the
C5.1b round 3 GUI hold: nothing in it is built yet. It follows the Timeline's note (`reviews/M5-design-timeline-view.md`)
section for section where the two views share a path, and says where they differ. Spec: 04 §12 (the view), §13 (cell
commands), §14 (drawing management), §15 (static light table), §6.1 to §6.3 (properties), §16 (keys), §17 (agents);
01 §5, §7.3, §8.4; 02 §10.4 (the light table in the Drawing view).

## 1. Anatomy and where each part's state lives

| Part (04 §12.2) | Window id | State (owner) | Read with |
|---|---|---|---|
| Toolbar: quick-add ×5, thumbnails, light-table panel, element list, scene selector, context control | `xsheet.toolbar`, `xsheet.add.<type>`, `xsheet.thumbnails`, `xsheet.lightTablePanel`, `xsheet.elementList`, `xsheet.scene`, `xsheet.contextButton` | toggles: `xsheet.display.set`, `xsheet.panel.set` (kernel, persisted); the scene: the current scene (`storyline.currentScene.set`, 08's semantics) | `ui.state.get` slices; `storyline.scene.list`, `storyline.currentScene.get` |
| Element list panel (left, optional) | `xsheet.elementList.<elementId>` (+ `.visible`) | Exposure Sheet order and visibility in the document (`element.order.set {order: "xsheet"}`, `element.visibility.set {scope: "xsheet"}`) | `timeline.rows.list`-like read of cell-based elements in sheet order (C5.2a: `xsheet.exposures.get` columns carry order and visibility) |
| Frame-number column | `xsheet.frames` | the current frame (kernel), frame labels (`interface.timeMeasurement`) | `timeline.frameLabel.get`, the shared frame slice |
| Column headers | `xsheet.header.<elementId>` (+ `.name` editor) | name, type, colours, note, width (`xsheet.columnWidth.set`, persisted with the workspace) | `xsheet.exposures.get` column records; `element.get` for colours and the note |
| Grid | `xsheet.grid` (one canvas surface, as `timeline.tracks`) | exposures (document), cell selection and current cell (kernel `cell.selection`, shared with the Timeline), scroll (window) | `xsheet.exposures.get {elementIds, from, to, include}` for the window in view |
| Static light table panel (right, optional) | `xsheet.lightTable`, items `xsheet.lightTable.<itemId>` | the light table's items, saved with the scene (C5.2a, 04 §15.3) | `xsheet.lightTable.list`, `xsheet.lightTable.changed` |

The view is one dockable panel (`xsheet`, the catalogue placeholder of `desktop/src/panels/catalogue.ts`), floatable as
every panel. Only cell-based elements are columns (12.1). The shown state of the element list and the light-table panel
is the kernel's `xsheet.panel.set` state, persisted across sessions (12.2).

## 2. Rendering and reading

- **One canvas for the grid**, as the Timeline's tracks: cells, hold lines, the selection, the focus rectangle and the
  current-frame row are drawn from a draw model; headers, the frame column and the panels are DOM (their controls are in
  the window tree, with their references). The grid reports `data-tt-value` with the revision of the exposures drawn
  (the C5.1b lesson: a harness and the agent tree can tell what is shown).
- **Virtualised in both directions**: the rows (frames) and the columns in view plus a margin; a scroll reads only the
  new window.
- **Reads follow the C5.1b discipline** (`desktop-async-reads-and-dock-remount`): read gates on every read (answers out
  of order are dropped), one heavy read in flight with the newest waiting request sent when it returns, re-read only
  what a notice changed (`cell.exposures.changed` with its element and frame range; `element.state.changed`;
  `cell.selection.changed` reads the selection alone; a frame notice moves the current-frame row with no read), the
  subscription made once per engine generation. The budget receipt lists the commands per phase.
- **Display options** (12.4): thumbnails, exposure text, element names, notes, from `xsheet.display.set`'s state (one
  state with any 01 §7.3 preference that names them; E-4's test per pair); every option shows an agent's change after
  the notice alone (E-6).
- **Thumbnails (E-56)**: never through the document thread. The window asks the host for the visible cells' thumbnails
  (a host read, `thumbnails_read {items: [{drawingId, rev, size}]}`, answering what the cache has) after the cells are
  drawn without them; the host renders the rest off the document thread from an immutable snapshot of each drawing at
  its revision into the cache (keyed by drawing id, revision and size, bounded by its share of
  `display.cacheMemoryPercent`), and a host-only notice (`shell.thumbnailsReady {items}`) says what became ready. While
  work is out, the toolbar shows a progress line ("Thumbnails 40 of 120"). A scroll drops the work for cells out of
  view. A drawing edited meanwhile has a new revision (the revision is part of the key and of the answer). After a
  document change an image may stay on screen while its refresh is pending, with the progress line on (04 line 830;
  ruling E-85 item 4: blanking every image at every commit would flicker); when the refresh fails or answers for
  another state, an image not confirmed for the drawing's present revision is dropped, not kept. Agents keep the declared synchronous forms (`element.drawing.list {thumbnails}`,
  `xsheet.exposures.get {include: ["thumbnails"]}`, the derived `thumbnail`), 04 §17.1 item 9.
- **Thumbnails and the project (E-70, E-71, E-74).** The cache, the queue, the job in flight and the notices belong to
  the installed project's generation, which only project installation moves (the document thread, after every call). A
  read is answered at most a screenful with margin (1,024 drawings; `arg.invalid` above). A read whose snapshot is of a
  replaced generation answers `stale: true` with nothing queued (the window reads again). **The notice is sent while the
  generation cannot change**, not tagged and filtered: the worker checks the generation, updates the cache and
  broadcasts under the one lock the installation takes. Why no interleaving is left: the installation of B and A's
  publication are mutually exclusive on that lock; if A's publication holds it first, A's notice enters the bus before
  B's installation finishes, and the document thread broadcasts B's events only after the installation, so A's notice
  precedes them; if B's installation holds it first, A's render meets B's generation and is dropped unsent. A read
  compares its snapshot's generation under the same lock and never sets it, so no read can bring A back. Tagging would
  need a filter at every delivery point (the host's window channel and the bus) serialised with the installation: two
  places to keep right instead of one.

## 3. Gestures: the window's path

As the Timeline's (E-7): the window captures the pointer at each press, sends press, moves and release to the kernel's
timing-gesture interpreter, and calls it again at release, where the kernel decides the commit; the window draws the
interpreter's plan while dragging. The sheet is a second surface family of the interpreter (C5.2a), with its layout
(frames down at the row height, which depends on the thumbnails option; columns across at their widths; the scroll
offsets) sent with the press as the Timeline's layout is.

| Gesture (04 §12.5, §12.9) | Surface | Command at release |
|---|---|---|
| Click a cell | `xsheet.grid` | `cell.select` (the click's frame and element current, as the Timeline's click) |
| Drag, or extend-click | `xsheet.grid` | `cell.select {from, to, elementIds}` (a rectangle) |
| Click a column header | `xsheet.headers` | `element.select` (the whole column) |
| Drag selected cells to a compatible column | `xsheet.grid` | `cell.range.move` (move, copy, link, copy as new drawings) with the drag-and-drop transfer options (11.13-11.14, `timeline.transferOptions.get {operation: "dragDrop"}`), as the Timeline's |
| Drag the bottom edge of an exposure | `xsheet.grid` | `cell.exposure.add` / `cell.exposure.remove {frames}` (following cells shift) |
| Drag a column header | `xsheet.headers` | `element.order.set {order: "xsheet"}`: the complete order is the shown columns in their new order with each hidden column at the same position among all columns as before (ruling E-71; 04 line 908 says only that a header drag reorders columns) |
| Drag a header border | `xsheet.headers` | `xsheet.columnWidth.set` (window-only drag, one command at release) |
| Drag the selected cells onto the light-table panel | `xsheet.grid` (the panel's rectangle in the layout, `lightTable`) | `xsheet.lightTable.add {items}`: the distinct drawings of the drawing, image and annotation columns, the rule of the command without items |
| Library item, external files onto the grid | — | refused with their owners (M9 08, M10 09) until then |

**Comparison at release (rulings E-23, E-28, E-70).** Every sheet gesture's plan commits only when its outcome against
the press snapshot equals its outcome against the present document: the exposure-edge drag compares the exposure grabbed
and the column's cells after the shift; a header drag the whole column order; a drop on the light table each item's
drawing still in its element's bank; the cell moves the grabbed and destination cells (as the Timeline's); the clicks are
absolute, every target named and checked to exist. No sheet gesture compares only its command and parameters.

**The Timeline's row drop, the same question (E-71).** A reorder within one level keeps each row the Timeline does not
show (a hidden effect-parameter row) at the same position among the level's rows; a collapsed parent's children are a
deeper level and move with their parent.

Each row is a D-23 row and a three-way row (window, interpreter replay, direct commands; event path in CI, real input
on the workstation), with E-10's change under a drag. Auto-scroll near an edge while dragging (12.2) moves the window
through the view, not through a command.

## 4. Typing in a cell and the keys

- **The in-cell editor (E-54)**: typing in the grid, or a double click on a cell, opens an editor over the current cell
  prefilled with its label (13.13). Enter sends `cell.label.set {elementIds, from, to, drawing, createMissing: true}`
  for drawing and annotation elements (a new name creates the drawing in the same step: one command, one undo step),
  `createMissing: false` for image and media elements (an unknown name: `cell.drawingNotFound`). A refusal follows E-53:
  the status line says why, the editor stays open with the text; Escape and the unchanged label close it with nothing
  sent. While it is open the keys the sheet binds act in the field (the one key rule).
- **Column-header rename**: a double click on a header's name opens the same in-place editor as the Timeline's row
  (E-50), sending `element.rename` with E-53's rules.
- **Keys (12.5, §16)**: the arrows move the current cell (frame up and down, element left and right among the sheet's
  columns); previous / next drawing; previous / next element in the Exposure Sheet (`element.current.move`, regardless
  of focus). The high-frequency timing commands were to have single-key defaults (§16's design decision; the key map
  is a UX task): the cell commands have none yet, a printable key being typing in a cell (E-54); the merge note's §5a
  lists the keys chosen and proposes the rest for a ruling. Deselect-all clears the cell selection (12.5).
- `xsheet.exposures.set` and `element.drawing.create` are agent-only (E-54: the latter's only place in 04 §14.3 is
  "Create drawing (command)", line 1161).

## 5. Context menus (04 §12.8)

Transcribed item by item into a coverage test, as E-47 did for the Timeline:

- **Column headers** (drawing, image, media, annotation): Arrange (9.1); Hide, Show All, Hide All Others (10.2); Marker
  Colour, Default Colour; Cut and Copy of the element; Clone, Duplicate, Delete, Rename; Set Element Note; Send to Static
  Light Table (the element's current drawing). **Sound header**: the same without Duplicate, plus Edit Sound and, with
  lip-sync shown, Modify Lip-sync Mapping (both disabled with owner M8).
- **Grid empty area**: Add Drawing / Image / Sound / Media / Annotation Element; the display options (12.4) with their
  states; Import File (disabled with owner M10).
- **Cells**, per column type: the 13.x commands bound (the C5.2 deferred entries leave `deferred.json`): Add / Remove
  Exposure, Set Exposure 1 / 2 / 3 / N…, Extend Exposure, Insert Cells…, Insert Blank Cell, Delete Blank Cell, Create
  Cycle…, Columnate…, Duplicate Drawing, Clear Drawing, Lock / Unlock Drawing (a toggle with its state), Rename
  Drawing…, Set Cell Note…, Reset Media (media), Cut, Copy, Paste, Delete (the `edit.*` forms, E-5 and E-17; the
  explicit `cell.clipboard.*` and `cell.range.delete` are agent-only, E-55, with the equivalence test extended to the
  sheet); imports, capture, scanner, convert to vector, sound and lip-sync items present and disabled with their owners
  (M10 09, M8 07). Enabled only when applicable (12.8's last paragraph): paste with compatible clipboard content, Delete
  Blank Cell on a blank cell, Lock on a non-blank drawing cell.
- The Timeline's cell context gains the same C5.2 items enabled (E-2 (a)).
- Every item disabled for a later owner states the owner; while the engine is stopped every item gives the engine's
  reason (E-50 item 3, E-52's observation). An agent opens these menus with the `key` tool's Shift+F10 aimed at
  `xsheet.grid`, `xsheet.header.<id>` or `xsheet.elementList` (E-48, E-52), one request at a time (E-62).

## 6. Dialogs (shared modal manager; D-44, D-49)

Set Exposure to N (the one numeric field, D-61); Insert Cells (count, blank or named, one element or all, before or
after); Create Cycle (cycles); Columnate (first and last drawing, exposure each, last exposure, loop mode, placement,
with the live total of frames it will write); Rename Drawing (prefilled, 13.14, with `drawing.name*` refusals shown in
the dialog and on the status line, E-53); Set Cell Note (prefilled; Update when one exists, as the element note); Paste
Special and Cut Special in the sheet (the transfer-options dialog shared with the Timeline). Every choice of every
dialog is a D-44 row; a typed value goes to the kernel and a refusal keeps the dialog open (E-53, E-62: only a truly
empty field is the "leave unchanged" sentinel where a field has one).

## 7. The static light table panel (04 §15; E-57)

One panel, in the Exposure Sheet: an ordered list, each item with a visibility control, an over / under control and the
label `<drawing> in <element>`; drag to reorder (`xsheet.lightTable.move`); its context and the panel's commands of
15.4 (`xsheet.lightTable.set {apply: given | all | others}`, `xsheet.lightTable.remove`); cells dropped on it add them.
The window sends the `xsheet.lightTable.*` family. The Drawing view's aid section loses the M4 interim controls; it
keeps 02 §10.4's part (how the entries are drawn there, and the shade toggle `drawAid.lightTableShade.set`).
`drawAid.staticLightTable.*` and `drawAid.staticLightTablePanel.set` are agent-only equivalents of the same state, with
the one-state test per pair (SI-218). The panel's visibility stays a user preference (one state with `xsheet.panel.set
{lightTable}`), and saving the items with the scene is not a document change (the M4 reviewer test that restarts with
the aids kept and the document unchanged).

## 8. The Properties and Cells panels (04 §6; E-58, E-59)

- **Element panel** (drawing, image, media, annotation): name, start, duration (read-only), Type (`element.properties.set
  {role}`) and Deformable (`element.properties.set`). The transform fields (position, scale, skew, rotation, pivots,
  orient to path) and Velocity are present and disabled with owner M6 (05's semantics; SI-096).
- **Peg panel**: name, start, duration; loop mode (`anim.loop.set`, one state with `element.timing.set {loops}`, E-3);
  Constant Z (as the Timeline's toggle); the transform fields and Velocity disabled with owner M6. **Camera panel**: all
  fields disabled with owner M6. **Sound panel**: owner M8.
- **Cells panel** (in the Properties window and as its own Cells window): element name, frame label, preview (the
  thumbnail path of §2) with its toggle, drawing name (Enter: `cell.label.set {drawing}`; an unknown name:
  `cell.drawingNotFound`, E-53's rules), drawing slider (bank order). **The slider (E-58)**: one `cell.label.set` at
  release, one undo step; Escape cancels; during the drag the panel's name field and preview follow each step. 04 line
  383 asks for the substitution to be live in the views: if the existing preview path can draw a substituted drawing
  without a commit, the views show it during the drag; if not, the views follow at release, recorded as a known limit
  and a spec issue. **Established in C5.2b:** the views draw the kernel's scene and no path draws a substituted drawing
  without a commit, so the views follow at the release (SI-223); the panel's name field and preview follow each step.
  Show preview is the panel's own disclosure (no command or preference exists for it; it shows or hides a section). No
  interpreter surface for a slider. Disabled when the selection is not a cell of a drawing, image, media or annotation
  element; follows the current frame.
- **Drawing inspector** (SI-168): its subject becomes the drawing of the cell selected in the Cells panel or the sheet.
  **Established in C5.2b:** the selected cell is the current cell (04 §12.5), which the inspector already follows.

## 9. Preferences rows (E-6)

Every preference the sheet shows is followed after an agent's change through the `prefs.changed` notice alone, each with
a Vitest: `interface.timeMeasurement` (the frame column), `interface.elementColours.*` (header markers),
`interface.background.*` for the sheet if 01 §7.3 names one, and the display options if they are preferences (else the
`xsheet.display.set` state, followed through its notice).

## 10. What an agent does instead (04 §17.1)

Reads the whole sheet or a window of it (`xsheet.exposures.get`, run-length JSON, 17.2), writes whole windows atomically
(`xsheet.exposures.set` with `expectRev`), uses the cell commands with explicit targets (`cell.*`, `cell.clipboard.*`,
`cell.range.delete`), the light table through either family, the display and panel state through `xsheet.display.set`
and `xsheet.panel.set`, and the thumbnails through the synchronous queries. It opens a context menu with Shift+F10 and
runs an item's reference itself (its own invocation, origin and scopes), as in the Timeline (note §6b).

## 11. Tests

- Kernel (C5.2a): the plan's §13 list; E-51's tests (history.rs, `c52a_history_bound`); the seven `xsheet.*` commands
  (schemas, examples, sweep, availability, coexistence); the light table saved and restored with the scene; thumbnails
  (E-56's three tests: 200 pending while commands answer at normal speed, a stale image never shown, the cache's
  bound); the interpreter's sheet surface (D-23 table, headless per gesture, E-10); the shapes at 1,000 columns.
- Window (C5.2b): Vitest per control and per preference; the context tables against 12.8 item by item; the in-cell
  editor and header rename with E-53's refusals; D-39 rows in both forms (the context rows through Shift+F10); D-44
  rows; three-way rows; the read discipline (commands per phase); budgets in debug and release, after idle, several
  runs; every harness wait a wait for a state (D-45), every failure printing the full answer.

## 12. Budgets

The plan's §11: a window of 40 columns by 60 frames read in 5 ms p95 (release); draw per frame while scrolling 8 ms
with 1 % over twice the control; a click to the selection drawn and a wheel step to the repaint within two frames;
thumbnails for a screenful: a first batch within 250 ms, the screen within 2 s (a workstation receipt, E-56); release to
commit for a cell drag 50 ms (E-44: on the keyed 1,000-row scene this misses until M11 C11.1, stated as such).

## 13. Open points for C5.2b

- Whether the preview path can draw a substituted drawing without a commit (E-58), established at the start of C5.2b
  and written in §8.
- The row height with thumbnails on (a fixed height per option, so the layout sent to the interpreter is exact).
- The scene selector: `storyline.scene.list` for the list in order, `storyline.currentScene.set` for the choice (spec A
  lines 844, 856), followed through `storyline.currentScene.changed`.

## 14. Established in C5.2b (each point answers §13 or records a choice the build made)

- **E-58's preview path:** none exists; the views follow the Cells slider at the release (§8; SI-223).
- **The row height with thumbnails on:** a fixed height per option, `xsheet-layout.json`'s `rowHeightThumbnails` (52),
  so the layout the window sends to the interpreter is exact. A run's first cell shows its drawing's thumbnail with the
  label beside it; held cells keep their hold line. The thumbnails come from the window's host read (E-56) for the
  drawings the drawn window exposes, again after each `shell.thumbnailsReady`; "Computing thumbnails: n left" shows
  while work is out (04 §12.3's progress indication).
- **The scene selector:** `storyline.*` (08) is M9 C9.2's: the selector shows the current scene, disabled with that
  owner (a GUI-only placeholder).
- **The headers are DOM** (§2), each with the colour marker, the type icon, the foreground / background (and envelope)
  indicator and the note indicator; the facts are read with `element.get` for the headers in view only.
- **The header context's Cut and Copy** take the whole element (04 §12.8): they send `edit.cut` / `edit.copy` with
  `context: "timeline"`, the context whose selection a header click makes (`element.select`, the rows' selection). The
  `xsheet` context turns a selected column into its cells (13.16's cell copy), which is the cell context's Cut and Copy.
- **The keyboard's menu** (Shift+F10, E-48) reads the current cell from the kernel as the key is pressed: the panel's
  last read can be a notice behind an agent's move of the current cell.
- **Show preview** in the Cells panel is the panel's own disclosure: no command or preference exists for it (§8).
- **One state for a column's width:** `element.get`'s `columnWidth` reports the session's width
  (`xsheet.columnWidth.set`) where one is set, else the element's own (`c52b_sheet.rs`).
- **Paste as New Drawings** (04 §12.8, drawing and image cells): ruled by E-80, the item is in both views' cell menus
  and sends `cell.clipboard.apply {mode: "newDrawings"}` at the selected cell; the other explicit clipboard forms stay
  agent-only (E-55).

## 15. Round 1 (ruling E-82): what changed and what was decided

- **Blur commits the in-cell editor** (decided without a finding): clicking another cell, or anything else that takes the
  focus, commits the typed name in one step, as Enter does; Escape is the only way to leave without a change.
- **The cells a typed name changes** (item 1; 04 lines 1038 to 1041): the menu's Change Label, typing and a double
  click commit to the selected cells when the edited cell lies inside the selection, in one `cell.label.set`; outside
  it, that cell alone. Read when the name is committed.
- **Typing needs a cell selection** (item 9; 04 line 864): typing opens the editor only while cells are the selection;
  after a header click (the element is selected) it changes nothing. A key the keymap binds in the current mode is the
  keymap's, never the first character of a name.
- **The header's double click** (item 9) is read on the header strip, which holds the pointer capture (the browser
  sends the click and the double click to it, not to the header under the pointer: the Timeline's layer list met the
  same in C5.1b), and renames the header under the pointer.
- **Thumbnails by revision** (item 2; §2): an image is held with its drawing's revision; every document change asks
  again; an image may stay while its refresh is pending (E-85 item 4); a refresh that fails or answers for another
  state drops an image not confirmed for the present revision.
- **Edge auto-scroll** (item 3; 04 line 818): a drag held near an edge of the grid (cells, a range, an exposure's edge)
  or of the headers (a column) scrolls the sheet each frame (`edgeScroll.ts`). Each sample after the press carries the
  scroll it was taken at (`scrollTop`, `scrollLeft`); the interpreter reads the destination at that scroll while the
  press's target stays fixed by id. The light-table panel's rectangle is in unscrolled pixels and is no edge.
- **Window-only drags** (item 4; E-23, E-28, E-32): the element list's reorder, the light-table panel's reorder and
  the Cells slider fix their item by id at the press with the order shown then, read the order again at the release,
  and refuse a drag whose order at release differs from the one shown at press (the `timeline.targetChanged` line;
  nothing sent; ruling E-85 item 1: E-32 compares outcomes, so an order changed and changed back acts on the order the
  person saw). The header
  border's width drag names its element by id and does not depend on an order.
- **Dialogs submit while open** (item 5; §6): every cell dialog sends its command at OK; a refusal keeps the dialog, its
  values and the refusal under its fields. Every refusal of what the person typed goes to the status line and the open
  editor or dialog, never to a message box (item 8); only the engine's own failures keep the failure path.
- **The title** (item 6; 04 line 805): the sheet's tab and floating window read `Exposure sheet: <scene>`.
- **Previous / Next Element** (item 7; 04 lines 862 to 863, 1250 to 1256): two references of `element.current.move`.
  Previous / Next Element (`[` and `]`) leaves `order` open, and the key dispatch completes it from the view holding
  the keyboard focus, which the window reports with its text focus (`focusedView`): the Timeline's order there, the
  sheet's columns there, the command's default (`xsheet`) elsewhere. Previous / Next Element in Exposure Sheet
  (`Alt+Shift+,`, `Alt+Shift+.`) states `order: "xsheet"`. A person's key and an agent's `key` take the same completion;
  a direct call is not completed.
- **The arrows and the selection** (ruling E-84 item 1): the arrows move the current cell (`xsheet.currentCell.set`)
  and leave the selection, in the sheet as in the Timeline (C5.1b). A typed name after arrows changes the current cell
  alone when it lies outside the selection, and the selected cells when it lies inside (item 1's rule). E-82's
  proposed rule is withdrawn.
- **Playback renders nothing outside the panels that show the frame** (ruling E-84 item 3): every store reader reads
  the slice or the value it shows (`useSlice` renders for its own slice, `useStoreValue` with a selector of
  `state/selectors.ts` for a part of the app state); the store keeps a slice's reference while a re-read finds it
  unchanged and does not ask the references' availability again for a frame alone; a panel that does not show the
  frame does not read again for a frame's notice. The shell test `src/test/playbackRenders.test.tsx` names the
  components that may render at a playback frame, each with its reason.

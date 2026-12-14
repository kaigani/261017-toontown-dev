# M6 C6.1 design note 4: the staging window (C6.1b)

Status: before code (written during C6.1a, as the plan's §16 orders). Plan `reviews/M6-C6.1-plan.md` §3, §10-§14;
rulings F-2 to F-8, F-11. Kernel: design notes 1-3 (`M6-design-scene-views.md`, `M6-design-scene-tools.md`,
`M6-design-anim-kernel.md`), `docs/canvas-format.md` §12 (form 1.3). Builds on the M4 notes (views, panels, dialogs,
gestures, preview, pointer, agent surfaces) and the M5 shell rules (one of each; read gates; playback renders).

## 1. What the spec says (window)

- 05 §3.1 lines 300-309: the view-type switch reachable from the view itself; switch active view (slots A and B).
- 05 §3.2 lines 326-328: the scene views' context menu: cut, copy, paste, select all, deselect all, stacking order,
  collapse/expand, hierarchy navigation, attach to next object, detach from parent, previous/next motion point (C6.2),
  lock and unlock all, show/hide of the display options.
- 05 §3.3-§3.5: the Top and Side views; the 3-pixel threshold; 4-pixel picks; the cursor shows the operation.
- 05 §4: the display options (persisted with the user settings).
- 05 §5.0-§5.5: the tool set and its furniture; live feedback; Escape restores; one undo step at release.
- 05 §6.1-§6.5: peg-only mode, flips, depth nudge, snap last keyframe.
- 05 §7.1-§7.2: pegs and the hierarchy commands; §8.1-§8.2 the properties; §8.4 stretch.
- 01 §5.3 (view windows and their toolbar), §6.5 (navigation), §8 (keys), §9.1 (the status bar's line).
- 04 §6.1 (the Element panel's fields; SI-225 with ruling F-5).

## 2. State ownership (the window keeps no copy an agent's command would not change)

| What the window shows | Read through | Followed by |
|---|---|---|
| A Top / Side view's picture | `canvas_scene` (form 1.3), read gate per view (D-89) | `shell.view`, `doc.changed`, `edit.selection.changed`, `anim.display.changed`, `prefs.changed`, `timeline.currentFrame.changed` (the playback notice for frames, SI-207) |
| The staging overlays and furniture in all three views | the same answer's `staging` | the same |
| Display options' check marks | `anim.display.get` (`reads.json`) | `anim.display.changed`, `prefs.changed` |
| Peg-only mode, snap last keyframe | `prefs.list` slice | `prefs.changed`, `anim.display.changed` |
| The view chrome (type, slot, zoom readout) | `anim.view.get` | `shell.view` |
| The Properties transform fields and options | `anim.node.get {nodeId, frame}` | `anim.changed`, `element.state.changed`, the current frame |
| The Timeline's per-row path switch | the scene answer's displayed paths? no: `timeline.rows.list` has no member (SI-229): the switch shows the state the window last set from a person's click and re-reads the Top view's `staging.paths` for the row's node | `anim.display.changed {option: "pathDisplay"}` |
| A drag's preview, hover, cursor | window-local | — |

SI-229's gap for the Timeline switch: the window derives the switch's state from the scene answer (a displayed path
that is not selected and not a peg under Show all pegs is shown by its own switch), never from a copy of its own.

## 3. Surfaces and the commands they send

### 3.1 The Top and Side windows (`PanelBody`, `CanvasView`)

The placeholders go; every view window shows `CanvasView`. A Top / Side answer is drawn by `canvas/ortho.ts` from the
answer's view-pixel geometry: background; segments (1.5 px, the theme's ink; the selected in the highlight colour; the
locked dimmed; the current element marked); cameras (symbol, wedge edges, handles drawn without a grab, F-3); then the
staging overlays (`canvas/sceneOverlay.ts`, shared with the Camera view, where the points go through `cameraToView`).
The window computes no projection (CV3, the source check extended to `ortho.ts` and `sceneOverlay.ts`). A pan or zoom
redraws from a new answer; meanwhile the previous picture moves by the pending view change, as the Camera view does.

### 3.2 Scene gestures (all three views)

At `pointerdown` the canvas calls the host's `scene_press {view, x, y, modifiers}` (new Tauri command, host-only) and
keeps the grab id; the cursor and the preview use the answer's `grab`. At release it sends the gesture through
`gesture_commit` with `grabId` (the host strips it and calls `pointer_in_window_grab`); Escape or a lost capture calls
`scene_abort` and draws nothing (05 line 400). A refusal (`gesture.targetChanged`, `anim.pegOnlyNoPeg`, the wedge's owner,
`orthographicView`) goes to the one refusal line (D-73, SI-224) and clears the preview at once (D-53).

**Previews** (`canvas/scenePreview.ts`, extending `preview.ts`): from the answer's `furniture` (box, handles, pivot,
circle) and the press's grab: a move (all views), a corner or side scale, a rotation about the circle's centre or the
pivot marker, a skew or a vertical shear (the Camera view), a ghost's translation, an arm's turn. The preview holds until
a frame draws the commit's revision, belongs to its view, and ends at once on a refusal.

**Cursors** (05 line 359): move inside the box; scale oriented to the handle in 15° steps; rotate on the circle or the
rotation zone; skew on the skew handles; a pointing hand on a frame marker; the ghost and arm cursors move and rotate.

### 3.3 The Animation tools palette (`animationTools`)

Seven buttons in 05 §5.0's order: Select, Transform, Motion recording (disabled, owner M6 C6.2, F-2), Rotate, Skew,
Scale, Motion (disabled, owner M6 C6.2); each sends `anim.tool.set {tool}`; the current one pressed (`anim.tool.get`,
`anim.tool.changed`). Below them: Peg-Only Mode (toggle, `anim.pegOnlyMode.set`). The bone tools' palette stays a
placeholder with owner M6 C6.3.

### 3.4 The Animation menu (new, top level; F-7)

Add Peg (`anim.peg.create {}`), Add Parent Peg (`anim.peg.create {wrapIds: selection}`); Attach to Next Object
(`anim.hierarchy.attach {childIds: selection, parentId: "next"}`), Detach from Parent (`anim.hierarchy.detach`);
Select Parent / Children / First Child / Previous Sibling / Next Sibling (`anim.hierarchy.select`); Flip Horizontal,
Flip Vertical (`anim.flip.apply {axis, target}`: `key` with `frame` while a keyframing scene tool is current, else
`static`); Move Forward, Move Backward (`anim.depth.move`); Reset (`anim.reset.apply`); Stretch… (§3.8); Cycle Rotate
Tools (`anim.tool.set {cycleRotate: true, tool: "rotate"}`); Peg-Only Mode, Snap Last Keyframe (check items). From C6.2:
the keyframe and segment items (F-7). Availability from the kernel's prechecks (O-10).

### 3.5 View › Staging Display and the scene views' context menu

The eight display options as check items (`anim.display.*.set {enabled: !current}`), marks from `anim.display.get`.
The scene views' context (05 lines 326-328; F-11 applies the reviewer's diff in this commit): the five edit items (M4),
Arrange (`element.order.move`), Collapse / Expand (`element.collapsed.set`), the hierarchy navigation, Attach to Next
Object, Detach from Parent, Previous / Next Motion Point (disabled, owner M6 C6.2), Lock (`element.lock.set`), Unlock All,
the display options. One context menu component (D-66); Shift+F10 opens it for an agent (E-48).

### 3.6 The view chrome (01 §5.3)

The type switch (Drawing, Camera, Top, Side: `view.type.set {viewId, type}`, bound since M4) and the slot switch
(`anim.view.slot.select {viewId}`; the label shows A or B from `anim.view.get`). View › Switch Active View keeps
`view.type.set {type: "previous"}` (one state with the slot switch, SI-228).

### 3.7 The Properties panel (05 §8.1-§8.2; ruling F-5)

The Element page's transform fields and the Peg page's, through the one numeric field (D-60), grouped as the
milestone's convention asks (transformation; drawing; controls; advanced): Rotation, Skew, Offset EW / NS / FB, Scale EW /
NS, Keep proportions, Use rotation pivot, Rotation pivot EW / NS, Scale pivot EW / NS (elements); Pivot EW / NS, Apply
pivot to, Use child drawing pivot, Group on vector export, Add composite for export group (pegs); Orient to path (both).
A field commits on confirm or focus loss with `anim.transform.set {nodeIds: [node], target: "static", <field>}` (absolute
values) or `anim.node.options.set`; one undo step each (05 line 563); a refusal keeps the field's text with the reason
under it and on the status line, without moving the buttons (E-53, E-86). Units: the field shows 05 §1.2's display unit
and suffix from `staging.units.*` and sends fields. **F-5's hint:** where the node's channel for a field is animated
(its animated value at the current frame, read through `anim.evaluate {include: ["animated"]}`, is not the identity
of its channel; ruling F-19 item 1), the field carries a short line: "Static
value; the animation adds … at this frame" with the evaluated difference — wording listed in SI-225. Every animatable
field has its function-editor control beside it, disabled with owner M6 C6.2. Velocity stays disabled with its owner.

### 3.8 The Stretch dialog (05 §8.4; D-44)

From Animation › Stretch…: one numeric field, the new duration (1 to 100,000 frames; the current duration as the
default), OK and Cancel; OK sends `anim.stretch.apply {nodeId: current or selected node, duration}` while the dialog
stays open (E-85: it cannot be dismissed while pending); a refusal keeps the dialog with its value and the reason under
the field (E-53). Escape and Cancel close it with nothing sent. D-44 flows: OK, Cancel, Escape, Tab past the last
control, a refused value then a corrected one without Tab (E-86).

### 3.9 The Timeline's per-row path switch (SI-229)

A small path icon on each transformable row beside the visibility control: `anim.node.pathDisplay.set {nodeIds: [row],
visible: !shown}`; the row context's Show / Hide Motion Path sends the same. The Timeline's row context's Reset item
(shown disabled with owner M6 since M5) becomes `anim.reset.apply {nodeIds: rows}`.

## 4. Keys (01 §8; 05 line 350)

Arrows in a focused scene view: `anim.transform.set {nodeIds: selection, relative: true, position: ±nudge.right or
±nudge.up, target}` from the answer's `nudge` (×10 with Shift, the coarse modifier); one step per press; the text-field
rule (D-69) keeps them in a field. No other default key is chosen in C6.1: 05 gives none; flips, depth nudges, cycle
rotate, Add Peg and the hierarchy navigation are bindable (01 §8.4) and in the Animation menu. Proposed for a ruling
with the C6.1b handoff (as M5 §5a did for the cell commands): Move Forward / Backward `Primary+Alt+Up` / `Down`, Cycle
Rotate Tools `Shift+R`.

## 5. Agent equivalents (11 §6.4)

Every control's command above is the agent's call; the views' gestures have the `pointer` form in all three scene views
(design note 1 §6) and the numeric commands of 05 §19.1. `inspect_ui` lists the new controls with `data-tt-*`
declarations; `screenshot` captures the Top and Side windows.

## 6. Tests (deterministic)

- **Vitest:** the Top / Side answer's parse (R11-R14, the corpus of §12.4) and draw (a recording back end: segments,
  cameras, overlays in order; operation counts for 10 against 1,000 elements, the plan's §11 CI shape); the preview of
  each grab; the palette and both menus (items, marks, availability, the command each sends, disabled with the owner);
  the Properties fields (a refusal under the field; the buttons do not move; F-5's hint); the Stretch dialog through the
  modal manager (the background inert before keys, M5's lesson); read gates; an agent's change reflected per control;
  `playbackRenders.test.tsx` (the Top and Side canvases join the allow-list with "shows the frame"; the palette, menus
  and chrome stay off it).
- **D-39** rows (family `scene`, job `scene gui`, F-8): every control of §3 in the MCP form (CI) and the OS form (the
  workstation, before the handoff); **D-44** flows for the Stretch dialog; **three-way** rows (`scripts/c61-scene-three-way.py`)
  for every row of `crates/executor/tests/c61_three_way.rs` through the window's event path in CI and real input on the
  workstation, plus the gesture rule's refusal with an agent's lock between press and release.
- **Budgets** (plan §11): the work per frame while panning, zooming and dragging in a Top view on the M5 §6.2 scene with
  all pegs shown (the M4 frame probe, `CadenceProbe`), receipts under `reviews/evidence/M6-C6.1b/`.

## 7. As built (C6.1b, in progress; for the handoff)

Where the window departs from §2-§6 or settles what they leave open:

- **§3.2 the host commands.** One Tauri command, `scene_gesture {generation, phase: "press" | "abort"}`, as the
  Timeline's `timing_gesture`, in place of two (`scene_press`, `scene_abort`); the release is `gesture_commit` with
  `grabId` (stripped by the host, `pointer_in_window_grab`). The press answers its grab structured,
  `{kind: "handle" | "inside" | "arm" | "ghost" | "wedge" | "empty", handle?, index?, pegId?, childId?}` (it answered
  the Rust debug text). The commit keeps its place in the gesture order while it waits for the press's grab id
  (`gestureOrder.ts` takes a pending request).
- **§3.2 previews.** Select and Transform keep M4's classifier over the selection's union; Rotate, Skew and Scale preview
  from the answer's furniture (`preview.ts` `sceneToolPreview`); the Top and Side views preview a move from inside the
  box, dragging the selected elements edge-on and the furniture alone (`sceneOverlay.ts` `split`). An element arm's
  drag turns its peg's children about the peg's pivot and a ghost's drag moves its child, from the press's grab (the
  preview moves those elements, not the selection).
- **§3.5 the scene menu's targets.** The items that act on elements (Arrange, Collapse / Expand, Attach, Detach, Lock)
  name the scene view's selection when the menu opens: found by the D-39 rows, where Lock without ids locked the
  command's default, a row selected in the Timeline. The D-39 rows of the items the open menu completes (those, and
  the display toggles) run in the OS form; the MCP form names them with that reason.
- **§3.6 the slot switch, a kernel fix.** A first switch copies the view to both slots and changes only the active
  slot; it was not announced, so the chrome's label stayed on A (found by the D-39 rows). Every switch is announced.
- **§3.2 cursors.** `sceneCursor.ts`: the kernel's hit order and radii over the furniture; the Rotate tool shows its
  cursor anywhere around its circle (a drag anywhere there rotates, the kernel's `Handle::Circle`).
- **§3.6** the slot button reads `Slot A` / `Slot B` and reports the slot as its `data-tt-value`.
- **§3.7** three groups: Transformation (offsets, rotation, skew, scale), Controls (the options, the pivots, Apply pivot
  to), Advanced (the peg's export group); the drawing group is the page's Type and Deformable above them. Keep
  proportions is the panel's: a scale commit sends both values in the kept ratio (the command keeps an omitted axis).
  Distances: the unit in the field's label, the direction suffix in its value (typed suffixes read back, either case);
  skew refused in the field outside -89 to 89. `anim.evaluate` became a GUI read (it was agent-only): F-19 item 1's
  hint reads it.
- **§3.8** Stretch acts on the current element; its default is the element's duration (a looped node's cycle length is
  not the default yet).
- **§3.9** the kernel completes the switch's `visible` for one node and marks it (`toggle_fill`), so the row and the row
  menu's Show Motion Path (a check item) send the next state; `anim.display.changed` now re-reads every watched
  reference's availability (the display items' marks too). Peg Reset already sent `anim.reset.apply`.
- **§4** the arrows act when the scene view is the active one and has the keyboard (the focus in it, or nowhere).
- **§6** `playbackRenders.test.tsx` needs no change: `CanvasView` is on its allow-list as one component for every view
  type. The D-39 table's share became three-way by family (`xsheet`, `scene`, rest); CI gains `scene gui` on both
  systems (42 jobs).
- **§6 budgets (plan §11 rows 1 and 5)** (`scripts/c61-top-measure.py --bounds workstation`, release, the plan's scene:
  1,000 elements, 200 pegs keyed every 4 frames, every path shown). Under ruling F-39 each receipt is taken pinned to the
  performance cores and to the efficiency cores, and the worse is compared with the bound (receipts
  `reviews/evidence/M6-C6.1b/top-measure-{pcores,ecores}.json`; the unpinned ones before F-39 in `earlier/`).
  **Idle:** work p95 0.3 / 0.2 ms, no long interval (**meets**). **Drags** (20, each committed and undone): work p95
  5.9 / 7.7 ms, long intervals 0.7 / 5.0 % (**not met** on the efficiency cores: their long intervals pass 1 %; the
  unpinned runs, on the performance cores, met). **Navigation** (60 zoom steps and pans): work p95 20.7 / 31.3 ms (bound
  8 ms), long intervals 2.3 / 9.3 % (bound 1 %): **not met**. A CPU profile of the page during the navigation named the
  overlay's geometry: each new Top answer rebuilt the triangles of 1,000 segments, 200 paths and their frame ticks with a
  `number[]` push per float, copied again when the layers were combined, with garbage collection about 7 % of the time;
  the scene answer's parse is 1.3 ms (new metric `sceneParseMs`). `ViewTris` now fills a growable typed array and
  appends in one copy, but the build itself, about 21 ms once per answer on the performance cores, is inside the
  measured frame. **Release to the frame drawing the commit (row 5, read in the window):** p95 222.5 / 343.3 ms on this
  scene (on the performance cores the commit's answer is about 31 ms, then 106 to 165 ms to the frame: the same
  per-answer rebuild and the reads after the change notice); row 5's 50 ms is the sample scene's bound and this scene has
  none, so the figure is reported, not described as met. After an undo the canvas shows the restored box 0.30 to 0.77 s
  later on the performance cores, 0.59 to 0.67 s on the efficiency cores, as read through the UI tree (the reading takes
  part of it). **A fault of the measurement, found and fixed:** the earlier receipts' "12 of 20 drags committed"
  was the script reading the furniture box 0.3 s after each undo, while the canvas still showed the dragged box, so
  the next press landed on a neighbour and selected it (no step); it now awaits the box's return and records each
  drag's outcome. Excluded too: the window's reads after each view notice (narrowed in the view chrome and the view
  panel; the store's availability read after a view notice stays, since a zoom can change a reference's
  availability). Proposed (for a ruling, not built): build the Top and Side overlay off the page's thread or
  incrementally, thin each path's points by the 2-pixel rule in the kernel as its ticks are, and draw the still and
  the moving overlay as two buffers so a drag's frame moves only its part; the first also shortens release to the
  committed frame.

## 8. The overlay's cost (ruling F-40; with F-45 items 4 and 6)

**Targets** (the plan's scene, every path shown; F-39: pinned to the performance and to the efficiency cores, the worse
compared): navigation and drags 8 ms work p95 and at most 1 % long intervals; release to the frame that draws the commit
100 ms p95; the canvas showing an undo's result within 150 ms. **Where the time goes now** (§7, profile): each new
answer rebuilds every triangle of 1,000 segments, 200 paths (about 200 samples each, up to 2,000), their pivot paths,
ghosts and up to 10,000 ticks, on the page's thread, inside the frame; a drag re-combines the still and the moving
triangles every frame. Three steps, in order, each measured (`c61-top-measure.py` both ways, and the kernel's answer
time in `c61_budgets` both ways) before the next.

### 8.1 Step 1: the kernel thins every placed polyline by the 2-pixel rule (kernel; compiled during the hold)

`scene_overlay::build_with` places each path's samples in the overlay space (camera output pixels in the Camera view,
view pixels in Top and Side). After placing, a point is kept when it lies more than `TICK_PX` (2) view pixels from the
last kept point, measured through `scene_gesture::overlay_to_view` as the ticks are; the first and the last point of
each polyline are always kept, and so is any point where the polyline turns by more than 30 degrees (a sharp ease or a
cusp stays sharp at any zoom). The same for pivot paths and ghosts (ghosts only in the drawn answer: a press picks them from their points). Motion points, the current point and ticks keep
their own rules. The answer's `thinned` is set when a point was dropped (its meaning widens from "a tick or a list was
cut" to "anything placed was thinned"). Picking is unaffected: a press builds no paths (`build_for_pick`) and its ghosts unthinned, and
paths are picked from the samples, not from the drawn points. Tests: a dense path at a low zoom keeps few points and
every dropped point lies within 2 view pixels of the kept polyline; a high zoom keeps them all; a cusp is kept; the
same for the three view types; the answer stays deterministic.

### 8.2 Step 2: the window builds the overlay incrementally (window)

**Built incrementally, not off the page's thread.** F-40 allows either. A worker is refused by the front end's lint
rule of ADR-0001 ("Workers are not allowed until the IPC boundary covers worker builds", ticket M1 C1.2), and a
structured clone of a parsed answer costs more than the build itself (measured: 15.8 ms against 11.7 ms on a synthetic
answer of the plan's size), so the off-thread form needs a packed transfer and that ruling first (the handoff asks).
`stagingTris` is split into one drawing function per item (`drawSegment`, `drawCamera`, `drawGhost`, `drawPivotPath`,
`drawPath`, `drawTicks`, `drawArm`, `drawFurniture`), and `OrthoOverlayBuilder` (`canvas/overlayBuilder.ts`) keys each
item by what it is (an element, a camera, a node's path, its ticks, a peg's arms, the furniture) and hashes what it
draws; an item whose hash is unchanged keeps its triangles, and the parts are joined in `stagingTris`'s order (one
copy) and equal its output. An answer that changes one node (a commit, an undo) tessellates that node only; a
navigation step moves every item and rebuilds them all (the incremental form cannot help it). `ViewTris` converts to
single precision once per set of triangles (`float32`), where both back ends converted at every redraw (WebGPU at every
frame). The parser's ceilings (F-45 item 6) are R15 of the format (`CEILINGS` in `sceneStaging.ts`): an answer over
one is refused whole, recorded as the canvas's `lastError`, not drawn, nothing thrown in the render path.

### 8.3 Step 3: two buffers, the moving one transformed by the GPU (window, both back ends)

`FrameInput.overlay` becomes a list of parts, each `{ tris, smooth, transform }`: the still part (segments and
cameras, smoothed with `display.antiAliasing`; paths, pivot paths, ghosts and ticks, smoothed with the answer's
`display.smoothPaths`, F-45 item 4) and the moving part (the furniture, the arms — the Rotate tool's handles over the
selected pegs, 05 lines 374 and 426, ruling F-53 item 3 — and, in Top and Side, the selected elements' segments, smoothed
with `display.antialiasToolOverlays`). Each part is uploaded when its triangles change, not every
frame; a drag's preview sets the moving part's `transform` (the preview's affine, applied in the vertex shader), so a
drag frame uploads nothing and re-combines nothing. The M4 tool overlay keeps its own part (smoothed with
`display.smoothToolOverlays`, as now). The two back ends (WebGL 2, WebGPU) draw the parts in order to the overlay target,
the smoothed ones multisampled.

**If the efficiency cores still miss after the three steps**, the numbers and a fourth step: the Top and Side answer
in table coordinates with the mapping as a uniform, so a pan or zoom redraws without an answer or a rebuild, the
kernel's 2-pixel rule then applied per zoom band.

### 8.4 C6.1c: F-40's fourth step (ruling F-49)

C6.1b left three of F-40's figures not met on the plan's scene, pinned both ways (performance / efficiency cores):
navigation work p95 20.1 / 31.1 ms with 1.0 / 6.7 % long intervals (target 8 ms, 1 %), release to frame p95 175.9 /
312.3 ms (100 ms), an undo's frame p95 202.7 / 317.0 ms (150 ms). C6.1c is a part of its own, kernel and window, in two
steps, each measured before and after with the sample scene's figures beside the plan scene's.

**Step (b) first, measured before it is built: the scene answer's trip.** In C6.1b's receipts the window received a
scene answer 110.4 / 208.8 ms p95 after asking (`sceneMs`, drags phase) against a parse of 2.0 / 3.2 ms and 0.5 / 0.6 ms
of frame work. The trip is split into its parts, each timed on both sides of the IPC with one clock per side and the
request's id:

1. the window's ask (`canvas_scene` sent) to the host's receipt of it;
2. the wait in the engine's queue (the host's enqueue to the document thread taking it): the panels' reads after a
   `doc.changed` are queued in front of it today;
3. the kernel's build of the answer (`canvas::scene`, the Top / Side composition, the staging overlay);
4. serialisation and the transfer to the page (the host's send to the page's receipt);
5. the page's parse and the model's swap.

The receipt names each part's p50 / p95 per core type. The fix follows the largest part: if (2), a view's scene
request is served before panel reads waiting at the same time (a priority lane in the host's queue: the scene answer of
the active view first, the reads after it in their order; nothing reorders writes); if (3) or (4), the commit's answer
carries the views' scene answers (the window asks nothing after its own commit), or the answer is cut down to what
changed. The step is decided by the numbers, written here before it is built.

**Step (b), measured (receipts `reviews/evidence/M6-C6.1c/stepb-before`, `stepb-split2`; the plan's scene, release,
pinned both ways, p50 / p95 ms; the trip's parts as the instrumentation names them).**

| Part | Navigate, P cores | Navigate, E cores | Drags, P cores | Drags, E cores |
|---|---|---|---|---|
| 1. ask (page → host) | 2.0 / 4.7 | 3.5 / 8.7 | 2.3 / 4.3 | 3.8 / 6.2 |
| 2. engine queue | 0.0 / 2.9 | 0.0 / 3.2 | 0.0 / 14.6 | 1.6 / 40.0 |
| 3. build | 2.3 / 2.6 | 4.0 / 5.5 | 2.2 / 2.6 | 3.9 / 7.3 |
| 4a. to a JSON value | 3.1 / 3.5 | 5.6 / 7.5 | 3.2 / 3.6 | 5.8 / 7.6 |
| 4b. text encoding (`wire`) | 23.3 / 29.1 | 48.9 / 54.9 | 23.7 / 30.7 | 51.6 / 65.3 |
| 4c. IPC beyond the encoding (`ipc` − `wire`) | about 20 / 30 | about 39 / 43 | about 30 / 48 | about 54 / 92 |
| 4d. the page's decode | 11.8 / 16.0 | 19.7 / 23.5 | 11.6 / 14.6 | 20.1 / 24.5 |
| 5a. parse | 1.4 / 1.9 | 2.0 / 3.2 | 1.4 / 1.9 | 1.9 / 3.1 |
| 5b. the model's swap (a text comparison of the composition) | 11.1 / 12.0 | 18.7 / 19.6 | 10.7 / 12.6 | 18.7 / 20.2 |
| the answer's size | 1,896 / 2,015 kB | | 1,826 kB | |
| total (ask to swapped) | 76.7 / 93.8 | 146.9 / 162.5 | 94.2 / 135.7 | 170.7 / 268.9 |

The queue (2) and the build (3) are small; **the answer's size drives (4) and (5)**: 1.88 MB on the plan's scene, of which
the staging paths are 1.62 MB (86 %: 200 paths of about 177 view-pixel points), the segments' outlines 197 kB, the frame
ticks 58 kB (a headless count). A drag of an element changes none of the 200 paths, yet every answer carries them again;
navigation changes them only because they are in view pixels (step (a)'s part).

**Step (b), decided: the answer is cut down to what changed.** The window's request names the parts it holds; the
kernel answers the parts whose content changed and names the others as kept. The parts: each staging path (by node), the
frame ticks (by node), the segments' outlines, and the rest of the answer as one part. Each part carries a stamp (a hash
of its content as sent); the request lists the stamps the window holds (`known: {part: stamp}`), and the answer gives a
changed part whole and an unchanged one as `{kept: stamp}`. With step (a) the paths are in plane units, so their stamps
also survive pans and zooms within a factor of two. The model swaps only the changed parts (the text comparison of the
whole composition goes: the stamps say what changed). The format change is written in `docs/canvas-format.md` before the
code (an older answer form refused, not half-read; R15's ceilings for the new form). Expected on a drag's commit: the
paths and ticks kept, about 0.2 MB sent instead of 1.9, so (4) and (5) about ten times smaller; the targets are re-measured
after it, and step (a) follows.

**Step (b), as built (form 1.4, `docs/canvas-format.md` §13) and measured after it** (receipts
`reviews/evidence/M6-C6.1c/stepb-after`; p50 / p95 ms):

| | Drags, P cores | Drags, E cores | Navigate, P cores | Navigate, E cores |
|---|---|---|---|---|
| the answer's size (was 1,826 / 1,896 kB) | 22 / 214 kB | 22 / 214 kB | 1,831 / 2,015 kB | 1,901 / 2,019 kB |
| the trip, ask to swapped (was 94 / 136; 171 / 269; 77 / 94; 147 / 163) | 35 / 89 | 58 / 165 | 67 / 80 | 137 / 154 |
| the swap (was 11; 19) | 0.1 / 0.2 | 0.2 / 0.3 | 0.1 / 0.2 | 0.1 / 0.2 |
| navigation work per frame p95 (was 20.1; 31.1), long intervals | — | — | 10.4, 0 % | 14.1, 3.7 % |
| release to frame, E cores (was 293.6 / 315.3; target 100 p95) | | 201.3 / 234.8 | | |
| an undo's frame, E cores (was 235.5 / 266.8; target 150 p95) | | 152.6 / 197.8 | | |

A drag's answer is now 22 kB: the paths and the segments it did not change are kept. Navigation's answers stay whole
(every pan or zoom changes every view-pixel point): step (a) is their part. The release to frame on the efficiency
cores is 50 ms to the commit's answer and 150 ms from it to the frame drawing the committed scene (the change notice,
the scene's trip of about 58 ms, the wait for a frame, the overlay's rebuild); the next receipts split that part.

**Step (a): the Top and Side overlay in scene units, the view's mapping applied by the GPU.** Today every pan or zoom
step is a new mapping, so every overlay item is new, the window rebuilds the still part (about 20 / 31 ms) and asks the
kernel again. With the overlay's geometry in the view plane's units (the plane the Top or Side view projects onto, in
fields) and the view's affine (`planeToView`) applied in the vertex shader, as step 3 already does for the moving
part's preview affine:

- a pan, or a zoom by less than a factor of two from the zoom the answer was thinned at, redraws the uploaded parts with
  a new uniform: no answer is asked, nothing is rebuilt or uploaded;
- past a factor of two (the kernel's 2-pixel thinning, F-40 step 1, and the ticks' 2-pixel rule would keep different
  points) the window asks for a new answer, thinned at the new zoom, as today;
- the furniture, the camera wedges' handles, the ticks and the discs keep a constant size in view pixels: their centres
  are in plane units, their size a per-vertex offset in view pixels (the shader adds it after the mapping);
- the pick stays the kernel's (it maps the press with the view's current mapping, which the window reports with the
  pan, as now).

The canvas format's Top / Side answer changes (`docs/canvas-format.md` §12: R11 to R14): the geometry in plane units,
the mapping stated once, the thinning zoom stated, each sized mark's offset declared. Declared in the format before the
code. The Camera view is unchanged (its answer is in camera output pixels and its mapping is already a uniform).

**Step (a), as built so far (form 1.5, `docs/canvas-format.md` §14).** The kernel keeps its own Top and Side scene in
view pixels (its picks, renders and screenshots are unchanged); only the window's answer is converted to plane units
(`canvas::plane_answer`, each coordinate rounded to 1e-6 field), and the 2-pixel thinning measures distances at the
zoom's power-of-two bucket (`Ortho::thinned_at`: `pixelsPerField × 2^floor(log2 zoom)`, the zoom table's values two by
two), so a pan or a zoom within the bucket changes no part and §13's stamps keep them all: a navigation answer carries
the new mapping and the few small members. The window maps the answer once to view pixels on reading it (the kernel's
`planeToView`, applied as given); the anchored triangles redrawn by a uniform (§14.3) are the next part (below), measured
against what this one gives.

Measured alone (no build running; pinned both ways, `reviews/evidence/M6-C6.1c/stepa-plane`; p50 / p95 ms, the
previous row's figures from `stepb-after` in brackets):

| | Drags, P cores | Drags, E cores | Navigate, P cores | Navigate, E cores |
|---|---|---|---|---|
| the answer's size | 21 / 174 kB | 21 / 174 kB | 18 / 21 kB (1,831 / 2,015) | 18 / 21 kB (1,901 / 2,019) |
| the trip, ask to swapped | 38 / 90 | 68 / 170 | 35 / 42 (67 / 80) | 61 / 73 (137 / 154) |
| of it, the kernel's `toValue` (the stamps) | 9.7 / 11.1 | 20.8 / 24.1 | 9.7 / 12.1 | 20.9 / 24.0 |
| navigation work per frame p95, long intervals | — | — | 10.3, 0 % (10.4, 0 %) | 13.9, 0 % (14.1, 3.7 %) |
| release to frame (target 100 p95) | 116.7 / 135.2 | 205.6 / 224.4 | | |
| an undo's frame (target 150 p95) | 97.6 / 132.6 | 167.5 / 227.6 | | |

A navigation answer is now 18 kB and its trip halves; the long intervals are gone on both core types. The work per
frame while navigating is still over 8 ms (10.3 / 13.9): the window still re-tessellates the still part for each new
mapping, which is the anchored part's to remove. The stamps now cost most of the kernel's share of a trip (each part
serialised to be hashed, 10 / 21 ms); hashing by walking the value is the candidate fix, measured after the anchored
part. Release to frame and the undo on the efficiency cores stay over their targets; the undo on the performance cores
meets its target.

**Step (a), the anchored part (as built).** The scene keeps the answer's plane-unit parts beside their view-pixel copy
(`scene.plane`; the copy is what picks, cursors and the UI tree read, as before). The overlay builder draws the still
part from the plane parts as anchored triangles (`AnchorTris`: per vertex the anchor in plane units, its offset in view
pixels and the colour), the offsets' directions taken through the mapping's rotation without its scale
(`unitLinear`); each item is hashed by its plane-unit content, so a pan or a zoom within the bucket keeps every item
and the joined part is the same object. Both back ends draw it as `planeToView × anchor + offset` (a second vertex
stage beside the view-pixel one, 32-byte vertices), uploading only when the triangles change: a navigation step's
frame sets a uniform. The moving part (the selected elements edge-on, the arms, the furniture) stays in view pixels,
moved by a drag's transform as before, and is redrawn at a navigation step (a few items). The draw functions take a
`Pen` (`ViewPen` writes view pixels through a map, `AnchorPen` anchored triangles), so the Camera view's overlay and
the moving part are unchanged; a tick, the pivot cross and the rotate circle are strokes about a point. Through the
mapping the anchored part equals `stagingTris`'s view-pixel output within a millionth of a pixel, in its order
(`overlayBuilder.test.ts`).

Measured alone after each change (pinned both ways, `reviews/evidence/M6-C6.1c/stepa-anchored` to `-4`; ms, p95
unless marked p50; the first row is form 1.5 without the anchored part, `stepa-plane`). The first anchored receipt found
the model's comparison text taking in the plane parts (the paths' points again, a swap of 10 / 17 ms); they are left out
of it (they repeat the view parts and the mapping) and that receipt was taken again (`stepa-anchored`). Each later
change came from the page's CPU profile over the navigation (`--profile`, mapped through the bundle's source map; the
script now keeps the raw profiles and the column):

| receipt | the change | navigate work P / E | release to frame P / E | an undo's frame P / E | kernel `toValue` p50 P / E |
|---|---|---|---|---|---|
| `stepa-plane` | form 1.5, no anchored part | 10.3 / 13.9 | 135.2 / 224.4 | 132.6 / 227.6 | 9.7 / 20.9 |
| `stepa-anchored` | the anchored part | 8.9 / 14.2 | 106.7 / 172.4 | 124.1 / 133.3 | 9.7 / 20.4 |
| `stepa-anchored-2` | a stamped part's hash taken again by its stamp; WebGL2's error read at most every 250 ms (each read waits for the GPU) | 9.0 / 13.0 | 120.1 / 220.6 | 121.9 / 235.9 | 9.4 / 20.7 |
| `stepa-anchored-3` | the model compares the small members first (a navigation answer's mapping is always new: its whole text is no longer written) | 8.4 / 12.2 | 125.9 / 133.4 | 107.1 / 143.4 | 9.6 / 20.3 |
| `stepa-anchored-4` | the stamps hashed as the serialiser writes (no text built; the same bytes, `a_stamp_is_fnv1a_over_the_parts_json_text`) | 8.4 / 12.9 | 142.6 / 186.9 | 115.7 / 138.9 | 8.4 / 18.7 |
| target | | 8 | 100 | 150 | |

Read with the spread in mind: between receipts of the same kind the release and undo figures move by up to 90 ms on
the efficiency cores (172, 221, 133, 187 for release), more than most changes here; the navigation work moves by about
1 ms. What the receipts support:

- **An undo's frame meets 150 ms p95 on both core types** in the last three receipts (the worst 143.4 on the efficiency
  cores; 235.9 in `-2` is the one exception, inside the spread above).
- **Release to frame stays over 100 ms p95** in every receipt (107 to 143 on the performance cores, 133 to 221 on the
  efficiency cores). Its parts (`commitParts`): about 30 / 50 ms to the commit's answer, then about 75 ms from it to the
  frame (the change notice, a scene trip of 35 / 50 ms of which the kernel's `toValue` is 8 / 19 ms, the wait for a
  frame). `toValue` is now mostly the scene's conversion to a JSON value and the plane conversion, not the stamps.
- **The navigation work per frame stays over 8 ms** (8.4 / 12.2 to 12.9). The profile places what remains in the frames
  whose answer crosses a thinning bucket (half of the zoom steps, by design, §14.2): every path is thinned again and
  sent whole, so every still item is drawn again, joined and uploaded (`joinedAnchored`, the conversion to single
  precision and the upload: about 4 ms of each such frame on an unpinned run); a pan or a zoom within the bucket now
  costs mostly the parse (the items are kept, the mapping is a uniform). Taking those frames under 8 ms needs the
  rebuild off the page's thread (workers, refused by ADR-0001 until ticket M1 C1.2) or an incremental join; the
  handoff asks.

**Item 3, as built (Windows).** `menu_model::description_for` finds the native menu by its items' labels (as Open Recent
is found) and gives the highlighted item's description: its command's registry `label`, a disabled item's reason after
it in the availability's words (F-57); the `WM_MENUSELECT` hook sends it to the kernel's description (`ui.statusBar.get`)
and to the window (`menu-description`), and clears it when the menu closes. macOS waits on the open question: an
`NSMenuDelegate` needs an `unsafe` exception beyond D-59's.

**Targets and receipts.** F-40's targets, pinned both ways, the worse compared: navigation 8 ms work p95 and at most
1 % long intervals; release to frame 100 ms p95; an undo's frame 150 ms p95 (the change notice to the frame, read in
the window, and through the UI tree for reference); the sample scene's figures beside them. Handoff
`reviews/M6-C6.1c-handoff.md`; review: a short static reading and a short live check. It lands before C6.2b's handoff.

**Item 3 (ruling F-55): the status bar's description for every native menu item.** 01 §9.1's description segment is
fed today by nothing from the native menu (and the kernel's shell report already has a `description` the host may
set, `ShellReport::description`, which `ui.statusBar.get` answers). The host's platform hook that serves Open Recent
(`menu_hint.rs`, ruling D-48 item 8) grows to every native item:

- **The text.** An item with a command reference: its long description, the command's declared label in the registry
  (`label`, e.g. "Enable or disable effect display in interactive views"), and for a disabled item its reason after it
  (`— arrives with M7 C7.2`, the availability's `reason`, the same text the window tree and the context menu show).
  Open Recent's entries keep their full path. A submenu or a separator: none (the segment clears).
- **Windows:** `WM_MENUSELECT` names the highlighted item; the host maps it to the item's id through the menu model it
  built (`menu_model`), takes the text from the model and the last availability facts, and reports
  `{description: text}` (cleared when nothing is highlighted or the menu closes); the existing `menu-hint` event keeps
  feeding the status line for Open Recent only, so nothing changes there.
- **macOS:** the hook today sets Open Recent's tool tips. For the status bar it needs the highlight: an `NSMenuDelegate`
  `menu:willHighlightItem:` on the menu bar's menus (question 1 below), reporting the same text; the tool tips stay.
- **Tests:** the text function (item, facts → text) and the mapping from a native id to the item, headless, in
  `tt-desktop`'s tests; `ui.statusBar.get` answering what a report set (kernel); OS-form D-39 rows on Windows: hover
  View › Staging Display › Effects in Views (disabled, M7 C7.2) and an enabled item (View › Status Bar), reading
  `status.description` and `ui.statusBar.get`'s `description`. macOS runs only in CI's MCP form, which cannot hover a
  native menu: its path is covered by the headless tests and the person's macOS manual script.

**Ruled (F-56, F-57; the section approved).** macOS: the menu delegate's highlight feeds the status bar as
`WM_MENUSELECT` does on Windows, the tool tips stay. The text: the registry's `label`, a disabled item's reason after it
in the availability's own words, no second list. Conditions: step (a)'s format write-up comes first and says that an
older answer form is refused, not half-read, and R15's ceilings hold for the new form; a priority lane in step (b)
reorders reads only (never a write past a read queued before it), with a test.

**Questions before code (answered above).**

1. macOS: an `NSMenuDelegate` for the highlight (the status bar on both systems), keeping the tool tips? Or tool tips
   on every native item on macOS (no status bar text there)?
2. The long description: the command's registry `label` (the only description every command declares), or a new
   per-item text in `menu.json`? I propose the registry label: one source, no second list to keep.

### 8.5 C6.1c's fix round: the scene answer in the commit's trip (ruling F-75)

What remains of release to frame on both scenes is after the commit's answer: the change notice, a second scene trip,
the wait for a frame (§8.4; handoff §4). F-75: the window's own commit, undo and redo bring the scene answer back in
the same trip. A window path change only: no registry command's parameters or result change, and the MCP form of every
command answers exactly as today.

**The invokes.** Two of the window's invokes take one optional member, `scenes: [{viewId, known?}]`, one entry per
open canvas view, `known` being the stamps that view holds (§13.1, as its own `canvas_scene` request would send):

- `gesture_commit` (a gesture's release);
- `run_command` when its command is `edit.undo` or `edit.redo` (the Edit menu, the toolbar, and the shortcuts:
  `dispatch_key` only resolves a key, the window then runs its command through `run_command`).

With `scenes`, and only when the call made a step (its `documentRev` advanced), the host builds each view's scene
answer in the same blocking task right after the command (the same engine queue, so at the commit's revision or later)
and answers `{envelope, scenes: [{viewId, answer} | {viewId, error}]}`, each `answer` exactly what `canvas_scene` would
have answered (form 1.5, `plane_answer`, `cut_answer` with that view's `known`: one shared function). Without
`scenes`, or without a step, the answer is the envelope as today. An agent's command, another window's change or a
gesture played for an agent goes by the notice and the scene trip as today.

**The notice already applied, by revision.** Each answer carries `documentRev` (C43B-R3S-02). The window hands each
entry to its view's model, which queues it as a scene answer (the same inbox, applied in a frame, the same generation
check) and records the revision it brings. A later `doc.changed` whose `documentRev` is at or below the revision the
model holds is already applied: the model is not marked dirty for it. A notice above it (an agent's change after the
commit), a notice without a revision, and every other event mark it dirty as today. A pushed answer older than the
model's current scene (an answer from a trip that landed first, at a higher `documentRev`) is discarded.

**When the answer in the trip is refused.** It goes through `assembleSceneAnswer` and `parseSceneAnswer` as a trip's
answer does: R16 (a kept part the model does not hold, for instance after the view's held parts changed while the
commit ran) or any other refusal records the failure and asks again whole, as today; an `{viewId, error}` entry, a
view closed meanwhile, or an answer for a view the window does not know marks that model dirty (the notice path).

**The conversion to a JSON value (F-75 item 3).** Not contained: `plane_answer` and `cut_answer` are transforms of the
serialised value (the plane conversion, the stamps over each part's text, the cut by `known`); writing text directly
would mean re-implementing both over the typed scene. Left as it is, recorded with the M11 C11.1 ticket.

**Tests.** Kernel and host: the shared answer function gives `canvas_scene`'s answer for the same view and `known`
(byte for byte), and after a commit the answer's `documentRev` is the commit's; the host attaches scenes only for a step
and only when asked (a refused commit, an undo with nothing to undo: no scenes). Window (Vitest, after the hold): the
model applies a pushed answer and ignores the notice at its revision; a notice above it asks again; an older pushed
answer is discarded; a pushed answer with a kept part not held asks again whole; the engine sends `scenes` for the three
invokes and hands each entry to its view. Measured after the hold: both scenes pinned both ways, four receipts or more of
the plan's scene (F-75 item 5); targets plan scene 100 ms, sample scene 50 ms, the worse core type compared.

**Equal revisions (ruling F-83 item 6, fix round 3).** `older` dropped an answer only when its `documentRev` was lower,
so two answers of the same revision applied in arrival order. Nothing orders the two channels. Suppose the trip's
scenes are built at state S0, and a change that makes no revision (an agent's `view.zoom.set`, a frame or selection
change) then gives S1. The trip's response is one large invoke answer; the change's notice, the view's ask and its
small answer can all arrive before it. The trip's S0 then applied last, and nothing marked the view dirty. So the
order is the kernel's: each scene answer carries `buildSeq` (form 1.7, `docs/canvas-format.md` §16), the next number
of one engine-wide counter. Answers are built one at a time on the engine's thread, so the number orders the states.
The model keeps the revision and sequence of the newest answer it applied or queued, and drops an answer that is
lower in `(documentRev, buildSeq)` whichever channel brought it. Tests: the model (an equal-revision trip answer
arriving after a newer ask is dropped, and the reverse order applies both), the kernel (the counter increases across
views and channels).

**As built and measured (C6.1c handoff r2 §7).** Built as above. Two things were added while measuring:

- the views are told when the trip is sent (`SceneTripView.sent`), so the window's own undo or redo is timed to its
  frame (`commandFrameMs`) from the model as it was then;
- in the Top and Side views, a press tests a flat element's zero-height box with the pick tolerance.

The receipts use the person's input (`c61-top-measure.py --input os`): F-75 changes only the window's own trip. Release
to frame p95, worse core type:

- sample scene: 47.7 and 55.1 ms over two receipts, **at the target, not reliably met**. The P cores give 34.5 and
  32.6 ms;
- plan scene: 152.7 to 216.8 ms over five receipts, **not met**. The P cores give 72.7 to 111.6 ms;
- an undo's frame on the plan scene: 88.7 / 163.6 ms p95 (P / E) against 150 ms, not met on the E cores.

On the plan scene the commit's answer, with the scenes in it, is back within 43 / 78 ms p95 (P / E). The rest is the
window applying the answer before the frame (its conversion to a value, the parse, the overlay's rebuild). That goes to
M11 C11.1 with the direct write to text.

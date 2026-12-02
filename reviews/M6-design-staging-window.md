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

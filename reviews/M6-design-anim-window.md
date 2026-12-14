# M6 C6.2b design note 10: the animation window (the function editor panel, the motion path UI, cameras, motion recording, paste and cut special, Add Default Keyframe)

Status: before code. Plan: `reviews/M6-C6.2-plan.md` §2 (C6.2b's row), §3 (the commands and where the window sends
them), §6 to §10; the kernel parts are built and passed (C6.2a, F-72): design notes 6 (the Motion tool, motion-point
selection, the function editor's state and plot), 7 (motion recording), 8 (the clipboard) and 9 (the wedge drag).
Spec: 05 §9.4 to §9.6, §10, §11, §12.3 and §12.4, §14.3, §15; 01 §8 (modifiers), §7.3 (settings). Written during C6.1c's
GUI hold (rulings F-74 to F-79): what needs no application run is built during the hold; the D-39, D-44 and three-way
rows and the OS-form runs wait for it to lift, and C6.2b's handoff (a window handoff) comes after them.

## 1. The rules every part follows

- **The kernel computes, the window draws (CV3, the Timeline's rule since M5 C5.1b).** The plot's curve, the motion
  path's preview while a point is dragged, and the recording's dots are host reads of the kernel; the window computes
  no curve, no path and no resampling. A drag previews in pixels; the release sends one command (one undo step).
- **Every mutation is a registry command through the executor** (the plan's §3 table names each one and where the
  window sends it). No new command and no command's parameters or result change (D-57). Where a command is missing for
  something a part needs, the part stops and the question goes to `reviews/M6-open-questions.md`.
- **Availability from the kernel (O-10):** each control's enabled state, check mark and reason come from `availability`;
  a disabled control shows the reason as its tool tip and in the status bar's description (01 §9.1).
- **Refusals** under the field or on the one refusal line (E-53, D-73, SI-224); a dialog's refusal keeps the dialog
  open with the value (D-44).
- **Each surface reads once at mount and re-reads on the events that change it** (D-86 item 2: read again once
  subscribed), and only what changed (the dock-remount lesson: a panel shown or hidden remounts its canvas).

## 2. Host bindings (the three C6.2a reads)

C6.2a built three reads on `ExecutorHandle` whose Tauri bindings are the window's:

| Read (`crates/executor/src/host.rs`) | Tauri command | Used by |
|---|---|---|
| `function_plot` | `function_plot` | the function editor's plot (§3) |
| `scene_path_preview` | `scene_path_preview` | the Motion tool's drag preview (§4) |
| `record_dots` | `record_dots` | the recording's dots while dragging (§6) |

Each binding is a read run off the main thread (`spawn_blocking`), named by the generation the window follows (a read
of a replaced engine is refused, D-7b), answered as the kernel's JSON. They join the host's invoke handler list, the
diagnostics gating list (`gating.build.test.ts`) and the engine API's typed surface; these are host reads, not
registry commands, so the registry, the generated command files and Spec A do not change.

**Added in step 3 (the motion point page, §4):**

- `scene_path_preview` takes a second form, `{view, set}`. `set` is `anim.path.point.set`'s parameters, run as a dry
  run. The answer is the first point's node's path as drawn after it: the TCB sliders' live path, 05 line 702.
- A fourth read, `motion_points` (`{pointIds?}`). It answers the selected motion points (the `functionEditor`
  context's, or `pointIds`), each with its node's id and name, its kind, frame, position, TCB and constant segment.
  A keyframe also carries the node's rotation, scale and pivot at its frame (05 §9.4, "value at that frame"), from
  the same evaluation `anim.evaluate` uses. This is needed because no registry read maps a point to its owner
  (`edit.selection.get` gives ids only, `anim.path.get` needs the node), and adding a member to a registry result
  needs a ruling (D-57).
- Both are bound like the three above.

## 3. The function editor panel (05 §11; plan §6)

- **Where:** the `functionEditor` panel of the catalogue (dockable, docked beside the Timeline in the default
  workspace, 05 §11.1); Window › Function Editor, Velocity… (on `velocity`) and each field's function-editor control
  open it through `anim.functionEditor.open` (which shows the panel and sets its channel).
- **State:** `anim.functionEditor.get` (the node and channel shown, the projection, the view, the selected key, the
  sync check box) read at mount and on the host-only notice `shell.functionEditor` (the `.get` answer itself, or `null`
  when nothing is shown; `function_editor.rs`), `doc.changed` and the selection's event; the
  header names the channel and the node, or that nothing is selected (05 §11.1).
- **The plot:** a canvas 2D drawing of `function_plot`'s answer for the panel's size (the curve per plot column, the
  key and control points, the handles in plot pixels, the current-frame line, the rulers and their labels, the constant
  segments, W/E, S/N, B/F on path projections), asked again when the state, the document, the current frame or the
  size changes (one read in flight; the newest wins, the canvas read gate).
- **The key selection (ruling F-80):** each key point of `function_plot`'s answer carries its object `id`
  (`<channelId>/<keyId>`, 10 ID-03; a path projection's keys are the `position` channel's motion keyframes); a click on
  a key selects it with `edit.selection.set {context: "functionEditor", ids}`, and the editor's selected frames follow
  (the kernel's `follow`). The window never composes a reference. **An agent** gets the same references from a registry
  query: `doc.object.find {type: "key", within: <the channel>}` (`type: "motionPoint"` for a path's keyframes), tested
  to give the plot's ids (`c62b_key_refs.rs`).
- **Gestures (05 §11.3; the modifiers interim, SI-237 and SI-241: Alt with a click adds on the curve and removes on a
  key, Ctrl / Command with a horizontal drag duplicates, Shift with a horizontal drag moves in time):** select and vertical drag of a key (`anim.function.key.set`), a
  handle's angle and length (`anim.function.key.set` with the handle), add on the curve (`anim.function.key.add`),
  remove (`anim.function.key.remove`), duplicate by horizontal drag (`anim.function.key.duplicate`), timing by
  horizontal drag stopping one frame short of the neighbours (`anim.function.key.set` with `frame`; the preview clamps
  to the neighbours the answer gives). A drag previews in plot pixels and commits once at the release.
- **Toolbar and panels:** the channel picker (`anim.function.list`), the curve type selector
  (`anim.function.curveType.set`, the types the answer allows enabled), the projection selector, the tools (select, pan,
  zoom, grid, fit, add, delete, lock in time) through `anim.functionEditor.view.set` and the key commands, Reshape
  (`anim.function.preset.apply`, `scope: "all"` with the whole-curve modifier), the values panel (frame, value, handle
  angle and length for `spline`; the one numeric field, D-60; commit on confirm or focus loss), Constant segment,
  Sync current frame (`anim.functionEditor.syncFrame.set`), the readout, the panel side and the toolbars' visibility.
- **Budget (plan §12):** the plot's read and draw at the plan scene's densest channel, pinned both ways (F-39).
- **As built during the hold (unchecked until it lifts):** `desktop/src/functionEditor/plot.ts` (the answer read
  strictly, hit-tested, drawn) and `FunctionEditorPanel.tsx` (the state and its notice, the channel picker, projection,
  curve type, grid, fit, zooms, add and delete key, Sync, Reshape, the plot's gestures previewed through
  `function_plot`'s `preview`, the values panel's frame, value and constant segment). A path projection's commit
  subtracts the static offset, read as the plot's effective value less `anim.function.get`'s value at the same frame
  (the kernel's preview subtracts it itself). **Not yet:** the handle angle and length fields (their units against the
  key's `{dt, dv}` are to be read from the kernel, not assumed), pan, a control point's drag (a path projection's
  control point: only its value, 05 §11.4), lock in time, the readout, and the panel side and toolbar visibility
  controls.

- *Found by the OS-form rows (C6.2b), fixed:* the panel had no layout of its own. The plot's canvas, drawn at the
  device pixel ratio with no CSS size, sized its own box, which grew at every measure. The panel then ran past the
  window, and its values row (frame, value, constant) was out of reach of a real click. The panel is now a column that
  fills its dock area; the plot takes the rest, and its canvas is positioned at 100 % of its box (the Timeline's M5
  C5.1b layout). An OS-form row, "Function editor › the layout settles", samples the plot's size and the values'
  place. The lists declare each option's reference (C43B-R2-03). Reshape is a preset chooser and a Reshape button,
  because a commanded list may not have a placeholder option.

**Round 2's fix round (ruling F-106 items 3 and 4): the editor's selected frame and the selected key are one state.**
- **The rule:** the selected frames are the frames of the selected key objects on the shown channel (05 line 834:
  "Frame and value of the selected key point").
- **When Sync moves the current frame** (a ruler click, a frame key, playback), the selected frame is the new
  frame, and the key selection follows it: the key at that frame on the shown channel, or none. So "the editor's
  selected frame" off a key means no key is selected. A later click on the old key is then a selection change, and
  its frame is selected again.
- **When what the editor shows changes** (another node, channel or projection), the selected frames are derived
  again from the selected keys. A keyframe selected before its channel was shown has its frame, and its Frame and
  Value fields, at once.
- **The cause of both findings:** the frames were derived only when the selection changed, so a frame change under
  Sync and a change of the shown channel left them apart from the selection.
- **Where:** `function_editor::follow` and the Sync toggle; tests `c62b_editor_state.rs`. The plot's highlight, the
  values panel, `anim.functionEditor.get` and the selection read the one state.
- **Fix round 3 (ruling F-108 item 1, C62B-R3-01): derived, not stored.** A third defect of the same kind appeared: a
  key moved in time (a typed Frame, the timing drag) left the stored frames at the old frame, and the fields vanished.
  So the selected frames are no longer stored. `function_editor::selected_frames` derives them from the selection on
  every read: the `.get` answer, the `shell.functionEditor` notice and the plot's handle offsets. A key keeps its
  object id when it moves, so every route that moves a key in time leaves the selection naming the moved key, and the
  frames follow without the command knowing about the editor. The routes are a typed Frame, the timing drag, the
  motion point page's Frame, the Timeline's or an agent's `anim.key.move`, and undo and redo of each.
  - The one frame still stored is the one Sync chose where no key is (`free_frame`). It is kept while no key of the
    shown channel is selected, and dropped on a selection change or a change of what the editor shows.
  - Tests: `c62b_key_moves.rs`. It has a table of the routes with undo and redo, and seeded sequences of moves, undo,
    redo, Sync, frame and channel changes and key clicks, with the one-state check after every step.

## 4. The motion path UI (05 §9.4 to §9.6; plan §7)

- **The Motion tool** in the three scene views: the press and release go through `scene_gesture` and `gesture_commit`
  with the press's grab, as C6.1's tools do (the kernel's Motion tool decides select, move, insert, add key and the
  node drag, design note 6 §2). While a point is dragged the window asks `scene_path_preview` for the path through the
  dragged point (one read in flight, the newest wins) and draws it in the moving part of the overlay (F-40 step 3); the
  release's answer, then the scene, replace it.
  - *As built (step 3):* `desktop/src/canvas/motionPreview.ts` holds the parse, which is the scene answer's own path
    parser (`stagingPathOf`), the drawing (`drawPath`, mapped by the view's overlay-to-view), and the one-in-flight
    asker. `CanvasView` asks only for a press whose grab is a `motionPoint`. A Motion tool grab (a point, the indicator,
    the path) draws no element preview: before this the Camera view previewed a move of the selection. The path is drawn
    with the gesture's own feedback, over the view. The node's committed path stays under it until the drag ends: the
    still overlay is not rebuilt for a drag (F-40). The commit's trip brings the committed scene before the preview is
    dropped (F-75). Tests: `motionPreview.test.ts`.
- **The points** (05 line 446: filled squares for keyframes, hollow smaller squares for control points) are already
  drawn from the scene answer; the selection (`anim.path.point.select`, kept by the kernel) is drawn in the selection
  accent.
- **The motion point properties** (05 §9.4): a Properties page shown when a motion point is selected (owner, frame,
  lock in time, constant segment, position, scale, rotation, pivot, tension / continuity / bias) through
  `anim.path.point.set`; the TCB sliders preview through `scene_path_preview` while dragged and commit one step on
  release (05 line 702); with several points selected a change applies to all.
  - *As designed for step 3:* a Properties page, "Motion point", always listed. With no motion point selected it says
    so. It reads `motion_points` again at `anim.changed`, `doc.changed` and a selection change, behind a read gate.
    Owner is read-only text. A control point's frame is read-only. Lock in time and constant segment are checkboxes;
    constant segment applies to keyframes only. Position X / Y / Z use the one numeric field. Scale, rotation and pivot
    show for keyframes only. Tension, continuity and bias are sliders from −1 to 1: a drag previews through
    `scene_path_preview {view, set}` in the active scene view and commits one `anim.path.point.set` on release. With
    several points selected, each field shows the first point's value and a change sends every selected id. A refusal
    returns the field to the kernel's value, with the reason under it (E-53).
  - *As built:* `desktop/src/panels/MotionPointPage.tsx` and `motionPointModel.ts`. The sliders' preview reaches the
    scene views as the window event `tt-path-preview`: each Top, Side or Camera view asks `scene_path_preview {view,
    set}` with one read in flight and draws the answer as the Motion tool's drag preview does. Position and pivot show
    in fields, not yet in the display unit of `staging.units.*`, which the transform fields use. Tests:
    `MotionPointPage.test.tsx`.
  - *Built during the GUI hold:* form 1.6, `staging.pointSelection` (`docs/canvas-format.md` §15, written first).
    The kernel lists the selected drawn points in the paths' order (`scene_overlay.rs`; checked by
    `c62a_motion_tool.rs`). The window parses it with R21 and draws those points in the accent (`sceneStaging.ts`,
    `sceneOverlay.ts`, and `overlayBuilder.ts`, where the item's hash includes them). Corpus:
    `top-1.6-point-selection.json` and `R21-point-selection.json`. The window part is unchecked (no typecheck or
    Vitest under the hold) until the hold lifts.
  - The selected points drawn in the selection accent need a scene answer member (a point's `selected`). That is a
    canvas-format change, written in `docs/canvas-format.md` before its code (F-56): a later part of step 3.
- **Delete, Previous / Next Motion Point** (scene context menu and Animation menu) through `anim.path.point.remove`
  and `anim.path.point.select`; Edit › Copy / Paste / Paste Special / Paste Special Again on a selected motion point
  (`anim.point.copy`, `anim.point.paste`; §7).

## 5. Velocity, cameras, Add Default Keyframe

- **Velocity** (05 §10.3): the Element page's Velocity… (disabled with owner M6 C6.2 until now, E-59) and the peg and
  camera pages' open the function editor on `velocity`.
- **The camera page** (05 §12.3): name and resolution read-only, offset, roll, FOV mode, FOV through
  `anim.camera.set`; **Add Camera** (Element menu, scene views' context menu) through `anim.camera.create` (not
  current, 05 line 880); **Select Current Camera** (Animation menu) through `anim.camera.select`; in the Camera view a
  selected non-current camera's frame is drawn as a thin outline at the table plane (05 §12.4), from the scene answer
  (a member the kernel adds if the answer lacks it: a canvas format change, declared in `docs/canvas-format.md` before
  its code).
- **The wedge drag** in the Top and Side views is the kernel's (design note 9); the window gives its handles their
  cursor and previews the wedge in the moving part.
- **Add Default Keyframe** (the Timeline's row and cell menus, the keys beside the Timeline's toolbar): `anim.key.add` at
  the current frame on the row's node (labelled M6 C6.2 since M5).
- *As designed for step 4 (written during the GUI hold of C6.1c's round 3; built after it lifts):*
  - **The scene side needs nothing new.** A selected non-current camera's frame is already in the scene answer,
    `overlays.otherCameras` (form 1.1, `docs/canvas-format.md` §11), and `cameraOverlay.ts` draws it. So there is no
    format change.
  - **Velocity…** on the Element, Peg and Camera pages: `anim.functionEditor.open {nodeId, channel: "velocity"}`, and
    the function editor panel shown (`window.panel.set {panelId: "functionEditor", visible: true}`, its own
    command). The button keeps its id (`properties.element.velocity`, `properties.peg.velocity`) and drops the
    owner's disabled state; availability then comes from the command's precheck.
  - **The camera page:** the Element page of a camera element shows `anim.camera.get {cameraId, frame}`. Name and
    resolution are read-only; offset (position x / y / z), roll, FOV mode (a list) and FOV each commit one
    `anim.camera.set {cameraId, ...}`, with the numeric field's refusal line (E-53). It reads again at `anim.changed`
    and `doc.changed`, through a read queue (F-82 item 3) and a read gate.
  - **Add Camera:** Element › Add Camera and the scene views' context menu send `anim.camera.create {}` (not current,
    05 line 880). **Select Current Camera:** Animation › Select Current Camera sends `anim.camera.select {}`. Both
    move from `deferred.json` to bindings in `menu.json`, and the parity manifest is regenerated.
  - **Add Default Keyframe:** the Timeline's row and cell menus send `anim.key.add {nodeIds: [row's node], frame:
    current}`. The item is enabled where the command's precheck allows.
  - **Rows:** each control gets D-39 rows in both forms (the menus in the `rest` share, the camera page and Velocity in
    `scene`), and Vitest for the page's reads and commits.

## 6. Motion recording (05 §14; plan §9)

- **The tool** (Animation tools palette): with a drawing element or peg selected, its box with scale handles and the
  rotation handle (05 §14.3 item 1) from the scene answer's furniture; the press records the grab and the kind (translate,
  scale, rotate) as the kernel's Record tool decides (design note 7 §3).
- **While dragging:** the samples `(t, x, y)` at the capture rate are kept by the window; every few frames it asks
  `record_dots` with the samples so far and draws one dot per recorded frame (the kernel's resampling, so the dots are
  what will be keyed) and shows the current frame advancing; other scene interaction is blocked (05 line 1056: the
  views' other presses, the tools, the timeline's scrub answer `ui.busy` with the recording named).
- **The release** sends the sample list through `gesture_commit` (the kernel's Record tool makes `anim.record.run`, one
  step); the committed keys equal the dots of the last read on the full list (a three-way row, design note 7).
- **The options panel** (`motionRecording`): `anim.record.options.get` and `.set` (the options design note 7 §2 names),
  its position remembered by the workspace.

**As built (step 5):**

- **The tool.** The Animation tools palette's Motion recording button is enabled. So is its Motion button: it still
  said "arrives with M6 C6.2", and the motion path rows had chosen the tool by command, so they never caught it. Found
  while building this step.
- **The press and the release** use the scene views' existing path. The release's commit carries the gesture's events
  with their `dt`, and the kernel's Record tool turns them into one `anim.record.run` (design note 7 §3).
  - A recording acts in the Camera view only. The kernel refuses one in the Top and Side views (`orthographicView`,
    05 §14.4), so the window draws no dots there.
- **The dots** (`canvas/recordDots.ts`).
  - A press is a recording when the press answer's tool is `scene:record` and the grab is the box: its inside, a
    corner or side handle, or the rotation handle (the kernel's `record_kind`).
  - While dragging, the window asks `record_dots` with the samples so far: the press and the moves, at the summed
    `dt`, in seconds from the press. The collector gained a read-only `sofar` for this.
  - One read is in flight at a time, and the newest samples win (`LatestAsk`).
  - Each answer is drawn as one disc per recorded frame. The newest disc is twice the size and marks the frame the
    recording has reached.
  - A drag from inside the box previews as a move; a scale or rotation handle's drag shows only its dots.
  - The release and the scene replace the dots.
- **Not built: blocking other input while recording.** 05 line 1056 says the other presses, the tools and the
  Timeline's scrub answer `ui.busy` while a recording runs. The window holds the pointer capture for the drag, so a
  second press cannot come from the same mouse. A kernel `ui.busy` for an agent's call during the drag is the existing
  user-priority rule (D-12): the agent's change waits for the gesture. This is a handoff question.
- **The panel** (`panels/MotionRecordingPanel.tsx`, model `recordingModel.ts`).
  - It shows capture speed (0.1-10), smoothness (0-100) and the exposure extension. Each commit is one
    `anim.record.options.set`.
  - The kernel now announces a change as `anim.display.changed {option: "recording", value}` (A line 541: "a display
    option or preference of this area changed"), once per change and not for no change. The panel reads again on it,
    so an agent's change shows.
- **Checks:**
  - Kernel: `c62a_record.rs`, the announcement.
  - Vitest: `recordDots.test.ts` (4 tests) and `MotionRecordingPanel.test.tsx` (4 tests).
  - The parity surface `float:motionRecording`. `anim.record.options.get` and `.set` are no longer deferred.
  - D-39 rows (evidence `recording-rows-os`, `-mcp`):
    - the two typed fields, OS form;
    - the checkbox, both forms;
    - "Camera view › the Record tool (a real click on the palette) records a real drag from inside the box": 27
      samples gave 20 keys in one "Record Motion" step.

## 7. Paste special and cut special (05 §15; plan §10; D-44)

Paste Special opens the property dialog (the table of 05 lines 1095-1101, the unavailable rows disabled with the
reason); OK sends `anim.point.paste {properties}` while the dialog stays open (E-85); Paste Special Again sends
`again: true`. Cut Special opens the channel dialog and sends `anim.channel.cut`. Both dialogs get D-44 flows (OK,
Cancel, Escape, Tab past the last control, a refusal then a corrected value).

**As built (Paste Special on a motion point, step 6):**

- **The kernel: the generic commands act on the point** (05 §15: "with a motion point selected, the generic clipboard
  commands act on the point").
  - `clip_context` (`edit_ops.rs`) decides the context. It switches to the point's (`functionEditor`) only when all
    of these hold: no context is named, the focused context is Staging, the Motion tool is chosen and a motion point
    is selected.
  - `edit.cut`, `edit.copy`, `edit.delete`, `edit.paste`, `edit.pasteSpecial` and their prechecks use it.
  - Cut Special keeps the focused context (`precheck_cut_special`), because it chooses the selected nodes' channels.
  - The point commands `anim.point.copy`, `anim.point.paste` and `anim.path.point.remove` are agent-only now, since
    the window reaches them through Edit. Their availability rows went with them.
  - Kernel test: `c62a_motion_tool.rs` `the_generic_clipboard_commands_act_on_a_selected_motion_point`.
- **The window: Paste Special with a motion point copied.**
  - It reads the clipboard (`edit.clipboard.get {includeData}`). With a motion point on it, Paste Special opens
    "Paste Motion Point Properties" (`functionEditor/PointPasteDialog.tsx`, model `pointPaste.ts`), which shows 05's
    table grouped as Motion, Rotation and Scale.
  - If the copied point is a control point (no values), the rotation and scale rows are disabled and give the reason.
  - OK closes the dialog and sends `edit.pasteSpecial {options}` (`MotionPointPasteOptions`, 01 §12.4). Cancel sends
    nothing. Another clipboard kind keeps the earlier path (the transfer dialog in a cell context).
- **Two departures from the design above** (built on the proposal, F-69):
  - OK closes the dialog before the command runs, the way the transfer dialogs' Paste Special does. The dialog does not
    stay open while the command runs. A refusal is reported the way any command's is.
  - Paste Special Again is the existing `useLast`. The kernel remembers the point options separately
    (`pasteSpecialMotionPoint`), so no new parameter was added.
- **Checks:**
  - Vitest: `PointPasteDialog.test.tsx` (4 tests).
  - The parity surface `dialog:Paste Motion Point Properties`.
  - D-44 flows "Paste Motion Point Properties › OK" and "› Cancel" (`c43-d44-flows.py`). With the tension box off,
    OK pastes the copied key's position and not its tension; Cancel changes nothing.
  - The D-39 coverage names `pointPaste.submit` by the OK flow.

**As built (Cut Special on pegs or elements, step 6):**

- **When it applies.** Edit › Cut Special with no context named first reads the selection (`edit.selection.get {}`).
  It applies when the read's context is staging and the selection is not empty. The one exception is the Camera view
  with the drawing tools chosen: there the clipboard commands act on the drawing (SI-148, D-87; the kernel's
  `resolve_edit_context`). The window repeats that one rule in `stagingCut` (`functionEditor/channelCut.ts`).
- **The channels offered** are the ones keyed on the selected nodes: one `anim.key.list` per node, merged in the
  kernel's channel order. A selected id that is not a node answers a refusal and is left out.
- **The dialog** "Cut Channel Keys" (`functionEditor/ChannelCutDialog.tsx`) has one box per channel, all chosen at
  first. OK needs at least one box chosen, and sends `anim.channel.cut {nodeIds, channels}`: one step, "Cut Special".
  Cancel sends nothing.
  - With no keys on the selected nodes, the dialog says so and OK is unavailable.
  - In a cell context the transfer dialog is unchanged. In every other context `edit.cutSpecial` is sent unchanged.
- **Not changed in the kernel.** `edit.cutSpecial` in the staging context still cuts the selected nodes, as `edit.cut`
  does. The channel cut is its own command, `anim.channel.cut`. Raised as SI-244, and a question in the handoff.
- **Checks:**
  - Vitest: `ChannelCutDialog.test.tsx` (4 tests).
  - The parity surface `dialog:Cut Channel Keys`.
  - D-44 flows "Cut Channel Keys › OK" and "› Cancel". With the rotation box off, OK cuts the position keys and keeps
    the rotation keys; Cancel changes nothing.
  - `anim.channel.cut` is no longer deferred.

**The Timeline's copy and paste of channel keys (plan §2 line 65; 05 §19 item 21; 04 §11.14's Pegs group).**

- **The problem.** On a peg's or a camera's row, the kernel refuses the cell menu's Cut, Copy and Paste
  (`edit.wrongElementType`: the element has no exposure cells). So the Timeline cannot copy a peg's keys.
- **The design.** On a peg's or a camera's row, the cell menu's Keyframes group gets three items:
  - Cut Keys (`timeline.cell.cutKeys`) sends `anim.channel.cut {nodeIds: [row], channels, from, to}`.
  - Copy Keys (`timeline.cell.copyKeys`) sends `anim.channel.copy {nodeId: row, channels, from, to}`.
  - Paste Keys (`timeline.cell.pasteKeys`) sends `anim.channel.paste {nodeIds: [row], frame}`, at the clicked frame.
  - `channels` is every channel of the row's kind: a peg's transform channels (`position`, `velocity`, `pivot`,
    `rotation`, `scale`, `skew`) or a camera's (`position`, `velocity`, `rotation`, `fov`).
  - The range `from` to `to` is the Timeline's cell selection when it holds the row and the clicked frame. Otherwise it
    is the clicked frame alone.
  - The kernel's refusals disable the items and give the reason, as for every menu item: no keys in the range, or
    nothing copied to paste.
- **What stays.** The generic Cut, Copy and Paste stay on every row (04 §11.9's coverage). On these rows they stay
  disabled with the kernel's reason.
- **Not applied.** The Pegs group's per-channel transfer options are not applied to these items. Cut Special's
  dialog chooses channels. This is in the handoff.
- **Checks:** Vitest on the items and their parameters; D-39 rows for the three items (both forms); `anim.channel.copy`
  and `anim.channel.paste` are no longer deferred.

## 8. Tests and rows

- **Vitest (built during the hold, run after it):** the plot's parse and draw (operation counts), its gestures (a drag
  previews and sends one command; timing stops one frame short), the values panel (the one numeric field, refusals),
  the channel picker and curve types from the answer; the motion point page; the recording's sample collection and
  its dots read gate; the dialogs' flows; the host bindings' generation checks (scripted host).
- **Rust:** the three bindings answer the kernel's reads for the generation and refuse a stale one (the host crate's
  unit tests).
- **D-39 rows (OS and MCP forms), D-44 flows, three-way rows** (the window, the MCP tools, the kernel agreeing) for every
  control of §3 to §7, in the `scene gui` share; the coverage scripts name each commanded control.
- **Budgets (plan §12), pinned both ways (F-39):** the plot's read and draw; the motion preview per move; the record
  dots read; the release of a recording.
- **Manual (`reviews/manual/M6/`):** the function editor with a mouse and a trackpad; recording a motion; the camera
  page; macOS's native menu items of the new commands.

## 9. Order of work

1. The three host bindings and their tests (Rust; compile and the host crate's checks during the hold).
2. The function editor panel (§3), the largest part.
3. The motion path UI (§4) and the motion point page.
4. Velocity, the camera page, Add Camera, Select Current Camera, Add Default Keyframe (§5).
5. Motion recording (§6).
6. Paste special and cut special (§7).
7. After the hold: the window's checks, the rows, the OS-form runs, the receipts; the handoff.

## 9a. A bound on the per-frame reads (ruling F-82 item 3)

On a slow machine the window falls behind during playback: each played frame triggers reads, and when their answers
take longer than a frame, they queue without end. Panels are stale after stop, and the D-39 playStop row took up to
503 s on the GPU-less runner. This is not a change to E-84: the panels still follow the frame. It is a bound on the
queue.

- **The rule:** a read a per-frame trigger asks for (`timeline.currentFrame.changed`, a frame-only `app.state.changed`,
  `shell.playbackFrame`) is never asked again while the same read from the same component is in flight. The component
  remembers it is stale, and asks once more when the answer arrives: latest wins, at most one more read.
- **Where it goes: the two shared read layers.**
  - `desktop/src/state/readGate.ts` gets `readQueue()` and `useReadQueue()`, beside `readGate()`. A queue is one per
    component and read kind, as a gate is. `queue(read)` runs `read` (a function returning the read's promise) when
    nothing is in flight; otherwise it keeps the newest `read` and runs it once the one in flight settles. A gate
    still decides whether an answer applies.
  - `desktop/src/state/store.ts`: a slice's refresh runs through one queue per slice. Each frame-only notice refreshes
    the status bar slice: once it is in flight, later notices make one more refresh after it, not one each.
- **The readers moved onto the queue** (each per-frame read kind): the Cells page's reader, the Element page's current
  element, the Exposure Sheet's selection, the Timeline's per-frame reads, and the Camera view's mapping
  (`mappingReader`). Each reader returns its read's promise. Reads not triggered per frame are unchanged.
- **Test:** a scripted host whose answers are delayed past a frame, with ten frame notices in a row. Reads in flight
  never exceed one per component and kind. After the stop notice, every panel shows the stopped frame's facts after
  at most one more read each.
- **Contained?** If the readers cannot each be moved in a few lines (a reader whose answer depends on which notice
  asked), the item stops and goes to the open-questions file (F-82 item 3).
- **As built (contained, about two hours):**
  - `readQueue()` / `useReadQueue()` in `state/readGate.ts`.
  - The readers moved: the Cells page's reader (`CellsPage.tsx`), the Element page's current element
    (`ElementPage.tsx`), the Exposure Sheet's selection (`ExposureSheetPanel.tsx`) and the Camera view's mapping
    (`mappingRead.ts`). In the store (`store.ts`), a played frame's status-bar refresh goes through one queue and is
    not awaited, so the events behind it are not held.
  - The Timeline needed nothing: it moves its playhead from the notice and reads nothing per frame.
  - The camera list's two reads a frame went in C6.1c's fix round (E-84's rule).
  - Tests: `state/readQueue.test.ts` (the queue). `state/perFrameReads.test.tsx` covers the Cells panel, the Element
    page, the Exposure Sheet and the status bar, with answers delayed 60 ms and ten frames played. Each fails on the
    code before the change.
  - `mappingRead.test.ts` now states the new order: the read after a size report runs once the older one answers;
    the newest mapping is still the one shown.

## 9b. The C6.2b fix round, as built (rulings F-85, F-87, F-88/F-100, F-90, F-99, F-101, F-102)

**The kernel.**
- **F-85 (c): the plain plot read runs outside the staged run.** `function_plot` without a `preview` borrows the
  session (`with_lent_session`); `plot` takes `&Cx` and reads through `function_get_of` / `function_sample_of`. A read
  with a preview still dry-runs its command in the staged run. The 33 ms bound is re-measured for handoff r2 (F-85 (b)
  goes to M11, merge note).
- **F-99 item 5: the generic edit commands act on a selected motion point under any tool** (`edit_ops::clip_context`):
  the focused staging context with a selected motion point is the point's. Leaving the Motion tool clears the selected
  motion points (`anim_tool_set`), so the selection never names a point the person cannot see.
- **F-88 / F-100: an agent's `edit.cutSpecial` in the staging context is refused** by origin (`command.disabled`,
  reason `useChannelCut`, naming `anim.channel.cut`); the person's is unchanged, as the native menu's enabled state is
  the precheck (SI-244 holds the interim).
- **F-87: the paste's pivot rows by target.** `motion_points` answers `pivotApplies: {rotation, scaling}` from
  `anim_clipboard::pivot_applies`, the paste's own rule; the dialog disables a pivot row no target takes; the kernel's
  `skipped: [{property, reason, pointIds}]` is the status line.
- **The plot answer's members** (F-99 items 2-4, 7): `staticOffset`, each key's `leftOffset` / `rightOffset`, each
  control point's `selected`, a request window `values: [lo, hi]` with `frames`, and `preview.pointId` (a dry run of
  `anim.path.point.set`). `record_dots` has a ceiling of 100,000 samples (`arg.invalid`).
- **F-102 item 1:** choosing the Record tool (palette, key or agent) shows the Motion recording panel
  (`anim_tool_set`, view state, announced by `workspace.changed`; closing the panel keeps the tool).
- **F-102 item 2:** the Record tool's furniture lists a rotation handle (`kind: "rotate"`, 24 view pixels above the top
  side), and the hit test grabs it as `Handle::Rotate`, as the corner zone. Canvas form 1.8 (`docs/canvas-format.md`
  §17: R12 admits it, R23 one at index 0).
- **F-102 item 6:** `anim.camera.select` clears the cell selection (the Timeline draws the cells' rows while cells are
  selected) and makes the camera the current element, as a click on its row name does.

**The window.**
- **F-90 / F-102 item 4:** `canvas/recordingHold.ts` is set while a recording press is held; `useShortcuts` holds every
  bound key back. Escape stays the canvas's own and cancels the recording.
- **F-102 item 3:** while a recording is held, the current frame follows the dots read's newest frame
  (`timeline.currentFrame.set`, view state, no step; `recordFrameFollow`). The press keeps its own start frame, so the
  dots and the release are unchanged. Escape, a lost capture or a refused release puts the press frame back
  (`recordFrameBackTo`); a committed release leaves the kernel's F0 + N. The release stops the dots read, so no late
  answer moves the frame after it.
- **F-102 item 7:** the function editor re-read its plot on `app.context.changed`, which the kernel never sends. The
  current-frame line now takes the frame from each `app.state.changed` notice (newest wins) and is drawn at it
  (`plot.ts` `atFrame`), during playback and after stop, with no plot read per frame. The plot summary carries the
  drawn frame (`current`).
- **The Properties page rule (F-101 item 2, F-102 item 6; `panels/propertiesPage.ts`).** The page otherwise changes
  only by a click on its tab (no earlier note or ruling sets a rule). A person's motion point selection (a Motion tool
  click, Previous / Next Motion Point) asks for the Motion point page. Select Current Camera asks for the Element
  page, where the current camera's fields are. An agent's selection and every other selection ask for nothing.
- **F-101 item 1:** Escape and a lost capture cancel every plot gesture: value, timing, duplicate, handle, the control
  point's drag and the pan. Nothing is committed and the preview is cleared.
- **F-99 items 1-4, 6-8 (the function editor panel):**
  - the release commits from the drop position;
  - a grab is by identity (`grabbedOf` / `regrab`); a changed key ends the drag with `CHANGED_LINE`;
  - a path projection's commits subtract the answer's own static offset;
  - a control point moves along the projected axis only;
  - distances are shown in the coordinate unit (`useDistanceUnits`);
  - the handle angle and length fields;
  - control point select and its value;
  - Lock in time;
  - the pan tool's window, keyed to the channel shown;
  - the readout;
  - show/hide of the editing panel and the tool bars, and the panel's side;
  - read tickets that end at unmount.
- **F-102 item 5:** Edit › Paste Special Again (`edit.pasteSpecial {useLast: true}`). It was missing everywhere (no
  item in the menu file, the keymap or the Timeline's menus); `makeActions` passes it through without a dialog. It is
  unbound by default (no spec line names a key).

**Found by the fix round's own real-input rows** (each with a Vitest and its row):
- **The readout keeps its line when empty.** Its text appearing on hover resized the plot under the pointer, so the
  points moved away from a press.
- **A typed angle on a zero-length handle gives it a length**: a third of the frame gap to the neighbouring key, 1
  frame at an end (`defaultHandleLength`).
- **Overlapping handles:** zero-length handles sit on each other and on their key, so the drag's first move picks:
  leftwards the left handle, rightwards the right one, mostly vertical the key (`pickOnMove`; F-101 step 6).
- **The plot is read again on a function editor selection change.** A control point's `selected` and Lock in time
  follow it.
- **A focus loss cancels a plot drag.** Windows takes Ctrl+Escape for its Start menu.
- **The fields' typed values go through `submitTyped`** (E-53): a refusal goes to the field and the status line.
  `run`'s message box had held a refused value on screen and taken the next click (F-101 step 7).
- **The plot answer carries the handle offsets of the editor's selected keys only.** The F-85 bound is met with it
  (§8 of handoff r2).
- **The Motion point page has 05 §9.4's actions row**: Add keyframe, Add control point, Remove, Previous, Next.
  `anim.path.point.remove` is now declared `gui`.
- **The plot's release and cancel outcomes are on the canvas** (`data-tt-gesture`) for the rows.

## 9c. C6.2b round 2's fix round, as built (rulings F-103 to F-107)

**The kernel.**
- **F-104 item 1: the pivot path's projection.** `function_plot` on `pivot.x` / `pivot.y` plots the effective pivot,
  and the static pivot is its offset (`projection_offset`). For an element that is the rotation pivot when it rotates
  about its pivot, else the scale pivot; for a camera, 0; otherwise the node's `pivot`. No registry command changed:
  the editor opens the pivot channels it already lists.
- **F-106 item 1:** `anim_function::listed_channels` leaves FOV out for a camera whose FOV mode is static.
  `anim.function.list`, the editor's shown channel and `anim.functionEditor.open` all use it. When the mode goes
  static while FOV is shown, the editor moves to the first listed channel.
- **F-106 items 3 and 4:** §3's one-state rule (`function_editor::follow`, the Sync toggle).
- **F-107 item 1 (SI-245):** with the Motion tool, an extend click (Shift) on a motion point adds it to its path's
  selected points or removes it (`scene_gesture::motion_commands`):
  - it sends `anim.path.point.select {pointIds, nodeId, moveCurrentFrame: false}`, so the frame does not move;
  - removing the last point sends an empty `edit.selection.set` in the function editor context;
  - a point of another path starts a new selection there.

**The window.**
- **F-103:** with the staging selection empty, the header ends with " (current element)" after the node's name. The
  staging selection is read with `edit.selection.get`, and the read is declared.
- **F-104 item 1:** the picker has one "pivot path" entry. A Pivot X / Pivot Y selector beside it
  (`functionEditor.pivotProjection`) chooses the channel.
- **F-104 item 2:** the mouse wheel and the generic View commands act on the plot:
  - the wheel zooms the plot about the pointer, and Shift + the wheel scrolls its frames (a non-passive listener);
  - with the function editor focused and no view named, View › Zoom In / Zoom Out step both axes along 01's zoom
    table (`anim.functionEditor.view.set`);
  - Reset Zoom fits the plot, Recentre drops the plot's own pan, and Reset View does both;
  - Centre on Pointer centres the plot on the point last under the pointer;
  - the rotation items say on the status line that the plot does not rotate (`plotView.ts`, the `makeActions`
    intercept).
- **F-105 item 1:** the plot answer is tied to the state it was asked for: node, channel, projection and a generation
  (`askKey`; `plotCurrent`).
  - While the drawn plot is not the current state's, a press grabs nothing, no field commits, and the offset is not
    used.
  - A held drag whose state changes ends with `CHANGED_LINE` and commits nothing.
- **F-105 item 2:** the Delete button removes a selected control point (`anim.path.point.remove`) as well as a selected
  key.
- **F-105 item 3:** while a recording press is held:
  - native menu commands (accelerators) are dropped in `App.tsx`;
  - the Timeline's and the Exposure Sheet's own key handlers return.
- **F-106 item 2:** a press and release with no move on a key whose handles are zero-length selects the key. The
  first-move rule applies to drags only.
- **F-106, the picker's words:** `channelLabel` (05 line 829's words: motion path, pivot path, scale X, scale Y, FOV).
  The header names the projection in capitals.

## 10. Questions

None that stop work. If the scene answer lacks the selected non-current camera's frame (§5), the canvas format change is
written in `docs/canvas-format.md` before its code (F-56's rule) and named in the handoff.

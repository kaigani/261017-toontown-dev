# M6 C6.2a design note 6: the Motion tool, motion-point selection, the function editor's state and plot

Status: §2 built (the gestures, and the preview read `ExecutorHandle::scene_path_preview`; its Tauri binding is the window's, C6.2b), §3 built, §4 built, §5 built (each with its as-built paragraph). Plan:
`reviews/M6-C6.2-plan.md` §5, §6, §7; rulings F-33 (the plot's computation), F-35 (order); §8's questions ruled by
F-60 to F-62.

## 1. Scope

| Part | What lands in C6.2a (kernel) | Left to C6.2b (window) |
|---|---|---|
| The Motion tool | `anim.tool.set {tool: "motion"}` enabled; its press, drag and release in the gesture kernel in all three scene views (05 §5.6) | drawing the points and the indicator, the cursor |
| Motion-point selection | `anim.path.point.select` (05 §9.6), the selection in the `functionEditor` edit context's motion points (`edit_ops`) | Previous / Next Motion Point in the views' menu |
| The function editor's state | `anim.functionEditor.open`, `.get`, `.syncFrame.set`, `.view.set` (05 §11.1-§11.2), saved with the workspace's panel state, `shell.functionEditor` on change | the panel |
| The plot answer | a host read of what the plot shows (F-33), with a drag preview through the same read | drawing it |

The commands keep the schemas Spec A declares (`crates/registry/src/declared.json`); prechecks equal the handlers
(O-24); each gets its availability row (`docs/availability-inventory.md`) and its examples. The wedge drag, recording
and the clipboard commands are later steps (F-35).

## 2. The Motion tool in the gesture kernel (05 §5.6)

**Press** (`scene_gesture::press`, the priority of 05 line 354 that C6.1 already reserves): the current tool's handle
(Motion has none) > **a motion point of the selected node** > a frame marker > **a motion point of another node** >
**the selected node's path** (between points) > content > camera. The overlay the press reads (`build_for_pick`) gains
each shown path's motion points in view pixels with their kind (keyframe, control point) and ID, and the current-frame
indicator on the selected node's path. New grabs:

| Grab | Picked by | Click (no move past the drag threshold) | Drag |
|---|---|---|---|
| `Point {node, point, kind}` | within the handle distance of a drawn point | `anim.path.point.select {pointIds: [point]}` (the declared default: a keyframe moves the current frame to it, F-60; SI-236) | `anim.path.point.set {pointIds: [point], x, y, z}`: the point moved in the view's two axes (Top X/Z, Side Z/Y, Camera in the node's own depth plane, as C6.1's moves) |
| `PathAt {node, frame}` | within the pick distance of the path, between points | `anim.path.point.add {nodeId, kind: "control", frame}`: the frame of the place picked (the path sampled four times a frame, as drawn), so the point lies on the curve where clicked and nothing is re-fitted (05 §9.5) | nothing |
| `Indicator {node}` | the current-frame indicator | `anim.path.point.add {nodeId, kind: "key"}` at the current frame and position | as a node drag |
| (the add-key modifier, anywhere: the alternate modifier, interim SI-237) | the modifier held | a keyframe at the current frame at the clicked position: the keyframing move of the first selected node from its indicator to the click (`anim.transform.set {target: "key", position, relative}`); `anim.keyExists` where a keyframe is (as `anim.path.point.add`) | none |
| (the node: its content, its indicator, the selection's box) | the content or the box under the press | selects it (as Select) | the keyframing tools' move (`anim.transform.set {target: "key", position, relative}`): the motion keyframe at the current frame moved, or created there at the new position (05 line 454) |

The temporary-select modifier makes the Motion tool act as Select (05 line 394); the Motion tool draws no box
furniture. Among coincident points (a path laid along the axis a view does not show) the first in path order is picked.
Each release is one command, one undo step; the press records its grab (design note 2 §7) and an agent's change during
the gesture waits (D-12), as C6.1's tools. Locked nodes, nodes without a path where a point is needed, and frames out of
the node's range refuse with the commands' own codes (`anim.frameInvalid`, `anim.keyExists`, `anim.pathEndConverted`
as a warning). **The drag's preview** follows F-33's rule for the plot: the window moves the grabbed square in view
pixels and reads the path as it would be (`scene_path_preview {view, grabId, x, y}` answers `{path}`: the release's
own command for the press, run as a dry run, and the path drawn from its staged document by the scene answer's
builder); never a command per move; the committed path equals the last preview (a three-way row in
`c62a_motion_tool`: the preview, the window's release with the grab, the agent's command; ruling F-62).

**Round 1 (ruling F-67 item 1, C62A-R1S-02).** The place a click on the path names is found on the drawn geometry, not by
time: `scene_overlay::path_place_near` searches each curve segment (32 samples, then a golden-section refinement) in
view pixels and answers `{segment, s}`; the press's grab is `{kind: "path", nodeId, segment, s}` and the release sends
`anim.path.point.add {kind: "control", at: {segment, s}}` (05 lines 709-711). The geometry is the path's own curve
carried to the sampled origin by the offset between the two at each keyframe, interpolated along the keyframe segment
(`PathGeometry`). A constant segment (05 §9.3: drawn, not travelled) is drawn from that geometry in the views' polyline
(its time samples all sit at its first keyframe); its dashed style is the window's (C6.2b). Tests: a constant segment,
and a segment travelled within one frame clicked an eighth of the way along.

## 3. Motion-point selection (`anim.path.point.select`, 05 §9.6)

`{pointIds?, nodeId?, relation?, moveCurrentFrame = true}`: `pointIds` selects those points (one node's; `channelId/
pointId` compound IDs, ID-03); `nodeId` with `relation` steps from the selected point (or from the current frame when
none is selected) to the next or previous one along the path. When the newly selected point is a keyframe and
`moveCurrentFrame` holds, the current frame moves to it (05 §9.6's design decision). The selection is the
`functionEditor` edit context's motion-point selection, so cut, copy, paste and delete act on it (01 §6.2; `edit_ops`
already reads it); it is announced as other selections are (`shell.selection`). Spec A declares no refusal
codes for it; the existing ones apply, as `anim.path.point.set` answers them: an unknown point, a node without a motion
path, or no point in the given direction (`anim.notFound`); points of two nodes, or neither `pointIds` nor `nodeId`
(`arg.invalid`).

## 4. The function editor's state (05 §11.1-§11.2)

One editor per window, the shell's state (`ui`, not the document):
`{nodeId, channel, projection, selectedFrames, syncFrame, view: {grid, zoomX, zoomY, showPanel, showToolbars,
panelSide}}` (F-61: `syncFrame` the sync flag; `view` the view state `view.set` answers as `state`), with the plot's
scroll and the editor's selected frame beside it, saved with the workspace's other panel state as the Timeline's view is
(M5).

- **`anim.functionEditor.open {nodeId?, channel, projection?}`**: the node (default: the current element), the channel
  (one the channel picker lists for the node, 05 §11.2's table; else `anim.channelUnsupported`), the projection (`x`,
  `y` or `z` for the motion path, `x` or `y` for the pivot path; required there and refused elsewhere with
  `arg.invalid`); shows the panel (`window.panel.show functionEditor`). Result `{editorId}`: the window's editor
  (`functionEditor:<windowId>`).
- **Following the selection** (05 §11.1): when the selected node changes, `nodeId` follows; the channel stays if the new
  node has it, else the first the picker lists; the projection stays where it applies. A document change that removes
  the node or the channel leaves the editor showing nothing (`nodeId` empty; the header says so).
- **`anim.functionEditor.get`** answers `{nodeId, channel, projection, selectedFrames, syncFrame, view}`: `syncFrame`
  the sync flag, `view` the view state object (ruling F-61; the generator's inference had typed them a number and a
  string by their names; `scripts/gen-command-declarations.py`'s `overrides` now makes them follow the sibling rows,
  and `view.set`'s `state` is the same object; no other declaration changes).
- **`anim.functionEditor.syncFrame.set {enabled}`**: Sync on or off (05 §11.2); on, the editor's frame follows the
  current frame and a click in the plot sets the current frame (`anim.frame.set` from the window).
- **`anim.functionEditor.view.set {fit?, grid?, zoomX?, zoomY?, showPanel?, showToolbars?, panelSide?}`**: `fit` sets the
  zoom and scroll so the curve fills the plot (computed by the kernel from the curve's extent and the last plot size the
  window reported); answers `{state}`, the view state object (F-61).
- **`shell.functionEditor`** announces each change; the window reads `anim.functionEditor.get` again (the Timeline's
  pattern).

**As built (§4).** `crates/executor/src/commands/function_editor.rs`; the state is the session's (`TimelineState`,
cleared when a project is installed), as the Timeline's view state is (it is not saved to disk either). The zooms are
magnifications of the fitted view (1: the whole curve fits; `fit` sets both to 1), so no plot size is needed to fit.
The default node (for `open` without `nodeId`, and when the selection changed since `open`): the first selected node in
the views, else in the Timeline, else the current element. A project always has a current element (a new one's
camera), so the editor shows nothing only when that node has no channels (a sound element): `.get` then refuses
`anim.notFound`. `projection` is `""` for a channel that is not the motion path (the declared type is a string). Tests:
`tests/c62a_function_editor.rs`.

**Round 1 (ruling F-67 item 2, C62A-R1S-03): Sync and the selected frames.** 05 line 835: Sync "keeps the editor's selected
frame and the scene's current frame synchronised"; the scene's current frame is the one state (plan §11: the editor holds
no frame of its own while synchronised). Settling (`function_editor::follow`, before the state is observed) keeps it:

- **Turning Sync on:** the selected frames become the current frame at that moment.
- **With Sync on, a change of the current frame** (any command): the selected frames become the new current frame.
- **The editor's selection** is the `functionEditor` edit context's (`edit.selection.set {context: "functionEditor"}`,
  `anim.path.point.select`; the plot's selection in the window sends the former): a change of it sets the selected
  frames to the scene frames of its keys and keyframes in the shown channel; with Sync on, the current frame moves to
  the first of them.
- **With Sync off** a change of the current frame leaves the selected frames.

No gap is left for the window: the plot's selection is `edit.selection.set` in the `functionEditor` context.

## 5. The plot answer (F-33)

A host read on the document thread, as the Timeline's and the Exposure Sheet's views (`ExecutorHandle::function_plot`,
a Tauri command beside `xsheet_view`): `{windowId, width, height}` for the window's editor, or `{nodeId, channel,
projection, frames: [from, to], width, height}` for a test or an agent's reading. It answers, in plot pixels from the
view state (zoom, scroll):

- `curve`: one sample a pixel column (frame → value through 05 §10.3's evaluation, the kernel's `anim_eval`, the
  path's projected coordinate for a path projection: the effective position, static offset plus animated, 05 §11.2);
  gaps where the node holds no value; constant segments flagged;
- `keys`: each key point's frame, value and pixel position, with its left and right handles in pixels (from the
  `{dt, dv}` offsets, `spline` only) and whether its segment is constant;
- `controlPoints` (path projections): each control point at its derived passage frame and value (only the value is
  editable, 05 §11.4);
- `currentFrame` and `selectedFrames` in pixels; the rulers' labels (frames; values in `staging.units.*`, degrees for
  angles, W/E, S/N, B/F on path projections);
- `preview` (optional parameter `{key | handle | controlPoint, to}`): the same answer as if the grabbed item were at
  `to`, so a drag previews through the read and the committed curve equals the last preview (F-33, a test).

Budget (the plan's §12): a 1,000-key channel at 1,000 columns at most 20 ms p95 (release, pinned both ways); at most 50
times the 10-key channel; CI shape 200 ms ceiling.

**As built (§5).** `ExecutorHandle::function_plot` (`crates/executor/src/commands/function_editor.rs` `plot`); the
Tauri binding is the window's (C6.2b). The curve, the key points and the control points come from
`anim.function.sample`'s evaluation, `anim.function.get` (whose path projections are `position.x`, `.y`, `.z`, keyframes
as key points) and `anim.path.get`: one implementation of 05 §10.3. Columns before frame 1 are gaps (`null`). The frame
range is the request's, else the keys' extent with a 5 % margin magnified by the view's horizontal zoom; the value
range the curve's, the keys' and a spline's handle tips with a 10 % margin, magnified by the vertical zoom. Ruler steps
are the nearest of 1, 2 and 5 times a power of ten to about 80 pixels (frames) and 40 pixels (values); the value labels
follow the Properties fields' rules (1 field = 1 inch = 2.54 cm, a direction letter for the sign when suffixes are
shown; degrees or radians). A preview runs `anim.function.key.set` as a dry run and plots its staged document, so the
committed curve equals the last preview (`c62a_function_plot`). **Budget** (release, pinned; receipts
`reviews/evidence/M6-C6.2a/f59-plot`): the 1,000-key channel at 1,000 columns 6.9 / 7.3 ms p50 / p95 on the performance
cores and 13.0 / 15.5 ms on the efficiency cores (at most 20 ms: met), 16.6 and 16.3 times the 10-key channel (at most
50: met). The CI shape (release, the properties job): at most 50 times, at most 200 ms.

**Round 1 (F-67 item 3, C62A-R1S-04; F-70 item 1, C62A-R1-02).** A path projection plots the effective position (05 line
836): the static offset's coordinate is added to the curve, the keys and the control points, and a previewed drag writes
the animated value that gives the dragged effective value (the offset subtracted). The sample count of a span that is a
whole number of steps keeps its end sample (a quotient within 1e-9 of a whole number counts as it; the last sample is
the range's end exactly): `anim.function.sample`, `anim.path.sample`, the views' path polyline and the plot's first
column share the rule (`anim_eval::step_count`).

## 6. Tests

- The Motion tool: each row of §2's table in each of the three views (press → grab, release → the command's effect on
  the document), with a locked node and a node without a path; the D-12 hold during a Motion drag; the preview equals the
  commit.
- `anim.path.point.select`: by IDs, next and previous from a point and from the current frame, the current frame moving
  only to a keyframe and only with `moveCurrentFrame`; the edit context's delete then removes the selected point.
- The editor: open on each channel kind (and the refusals), the selection following (the channel kept, replaced, the
  node removed), Sync, view.set's fit against the curve's extent, the state saved and restored with the workspace.
- The plot: the samples equal `anim.evaluate` at the columns' frames (a property test over random channels), the key
  and handle pixels equal the model's offsets mapped, the preview equals the commit; the budget's receipt.
- Three-way rows (agent command = gesture = expected document) for each Motion gesture; availability rows; the
  parity gate (`reads.json`) for the new reads.

## 7. What does not change

The commands' semantics (`anim.path.point.*`, `anim.function.*`: M3 C3.2's), the document format, the other tools'
gestures and priorities.

## 8. Questions for the orchestrator

1. **A click on a keyframe in the views.** 05 §5.6 says a click selects the point; 05 §9.6 moves the current frame when
   Previous / Next lands on a keyframe. Proposed: a click selects without moving the current frame
   (`moveCurrentFrame: false`); Previous / Next move it. Agree?
2. **The declared `anim.functionEditor.get` result** has no field for Sync and types `view` as a string (Spec A). Proposed:
   `view` is the view state as a JSON string that also carries `sync`, and `syncFrame` is the editor's selected frame.
   Or should a spec issue ask for `sync: bool` and `view` as an object (Spec A is the user's to edit)?
3. **The Motion drag's preview** through a host read (`scene_path_preview`) as F-33 rules for the plot, rather than the
   window moving only the square until the release. Agree?

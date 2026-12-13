# M6 C6.1 design note 2: the animation tools, picking, peg-only mode, the overlays

Status: before code (C6.1a kernel; the window's preview and drawing in C6.1b). Plan `reviews/M6-C6.1-plan.md` §7-§8;
rulings F-2 (Motion and Record are C6.2's), F-3 (the camera in Top / Side), F-4 (`anim.path.sample`). Builds on
`M4-design-gestures.md` §7, `M4-design-preview.md`, `scene_gesture.rs` (SI-150, SI-151).

## 1. What the spec says

- 05 §5.0 lines 389-401: the tool set (Select, Transform, Motion recording, Rotate, Skew, Scale, Motion, bone tools);
  exactly one scene tool; *cycle rotate tools* alternates Rotate and Skew; the temporary-select modifier makes Select
  active while held with Rotate, Scale, Skew, Transform, Motion, pan or zoom; the alternate modifier makes Skew active
  with Transform; selection sync; extend-click and rubber band (Select and Transform); keyframing tools key at the
  current frame (or the parent peg in peg-only mode); a keyframing drag keys only the channels it changes; live
  feedback, one undo step at release, Escape restores; locked elements are not picked.
- 05 §5.1-§5.5 lines 403-441: Select (static, box with handles); Transform (keys; furniture; pivot drag static);
  Rotate (a rotation circle around the rotation pivot; drag anywhere around it; pivot drag static or keyed when pivot
  keys exist; arms as handles); Skew (top/bottom horizontal shear, left/right vertical shear decomposed by §2.5); Scale
  (handles, constrain keeps proportions, scale pivot drag static or keyed; on a bone, length: C6.3).
- 05 §3.5 lines 345-360: two visible axes; arrow nudges (1 view pixel, ×10 coarse); 3-pixel threshold; 4-pixel
  tolerance; the pick priority; the cursor.
- 05 §4 lines 369-379: the display options and their picks (ghost drag, arm drag, frame-marker click).
- 05 §6.1 lines 470-476 (peg-only), §6.3 lines 483-488 (flip: static, or keyed when a keyframing tool is active).
- 05 §19.1 item 1 line 1174: every gesture has a numeric command; item 3 line 1184: commands never depend on the tool,
  the view or peg-only mode.

## 2. Tools (`anim.tool.set`, `shell.scene_tool`)

| Tool | C6.1 | `anim.tool.set` |
|---|---|---|
| select, transform | built (M4) | accepted |
| rotate, skew, scale | built here | accepted |
| motion, record | C6.2 (F-2) | refused `command.notImplemented`, hint "arrives with M6 C6.2", `details.owner` |
| boneCreate … boneParent | C6.3 | refused, owner M6 C6.3 |

**Cycle rotate** (`cycleRotate: true`): the scene tool becomes Skew when it is Rotate, Rotate when it is Skew, else
the given `tool` when that is Rotate or Skew, else Rotate (the parameter is required by the schema; with the cycle it
names where a cycle starts). One `anim.tool.changed` per change.

**Temporary tools** (gesture kernel, at the press; the stored tool never changes, SI-151): with the temporary-select
modifier held, Transform, Rotate, Skew and Scale act as Select; with the alternate modifier, Transform acts as Skew
(M4). The gesture record names the acting tool (M4 C4.3b), so a replay knows it.

## 3. Picking (`scene_pick.rs`)

One function answers "what is under view point v" for a scene view, in 05 line 354's order, each within 4 view pixels:

1. the current tool's furniture handle (§4), including the pivot marker, an arm's handle, a camera wedge handle (F-3:
   C6.1 picks it only to say its owner; the press commits nothing and the status line names M6 C6.2);
2. a motion point of a selected node — **C6.2** (drawn in C6.1, no action, so not a target yet);
3. a frame marker (frame markers on): the marker's frame;
4. a motion point of another displayed node — C6.2;
5. a path — C6.2 (a peg ghost is a path of an element: picked here when ghosts are on);
6. a bone — C6.3;
7. element content, front-most first (M4's `hits_in` in the Camera view; the segment outline in Top / Side);
8. a camera (its symbol in Top / Side; the frame outline of a selected non-current camera in the Camera view is not a
   target in C6.1).

**Locked and hidden** (D-79, D-80): a locked element is never a target in a scene view; a hidden one only when kept by
the selection. **Peg-only mode** (05 §6.1): an element target resolves to its direct parent when that is a peg; with no
parent peg the pick is refused `anim.pegOnlyNoPeg` (kind info, 05 line 1161): nothing is sent and the window's one
refusal line shows the message ("peg-only mode: this element has no parent peg"). A rubber band in peg-only mode
selects the parent pegs of the touched elements (each once) and skips elements without one; when none remains it
sends nothing and says why. Arrow nudges, flips and depth nudges act on the selection the pick made (the pegs).
**The selection in peg-only mode (C6.1b round 1, found by the F-47 real-input check).** One resolution
(`scene_gesture::peg_only_resolve`) serves the pick, the rubber band, a drag of the selection (its furniture and press
record) and the arrow and depth nudges: an element resolves to its direct parent peg; a peg or a camera is its own
target (a peg-only pick leaves the peg selected, and resolving it again must not climb to its parent); an element with
no parent peg is refused. When the mode is turned on with an element already selected, the furniture is its peg's and
a drag moves the peg, as a nudge does; a selected element with no parent peg has no furniture, so a press on it is a
pick, refused with the reason. Before the fix a drag moved the child while a nudge moved its peg, and a nudge right
after a peg-only pick refused the selected peg.

**A peg's box** (extends SI-150): the furniture box of a selected peg is the union of its visible descendants' boxes
(and a point box at its pivot when it has none), so a peg selected through a child, or in the Timeline, can be moved,
rotated and scaled by its furniture.

## 4. Furniture (in the answer, one function for drawing and hitting)

The answer's `overlays.furniture` (design note 1 §3; canvas form 1.3) is what the window draws and what the kernel hits:
`{tool, box, handles: [{kind, index, at}], pivot, circle, arms}` in the view's overlay space (camera output pixels in
the Camera view, view pixels in Top / Side). Per tool, in the Camera view:

| Tool | box | handles | pivot marker | circle |
|---|---|---|---|---|
| Select | the selection's union | corners, sides, skew handles, the rotation zones (SI-150, unchanged) | — | — |
| Transform | same | same | the first selected node's rotation pivot | — |
| Rotate | same, drawn thin | — | the rotation pivot | centre the pivot marker, radius half the box's diagonal + 12 px (min 24 px) |
| Skew | same | the four side midpoints and the skew handles | — | — |
| Scale | same | corners and sides | the scale pivot | — |

In Top / Side views (05 §3.5 line 347: a drag changes only the two visible axes) every tool's furniture is the box only
(a move inside it); rotation, scale and skew are Camera-view gestures (the channels are about Z and in the X/Y plane).
A Rotate, Skew or Scale drag in a Top / Side view that is not a move commits nothing and says so on the status line
("rotate, skew and scale act in the Camera view"). The camera symbol and wedge are drawn per design note 1 §3.

## 5. Overlays of the display options (`scene_overlay.rs`)

Built in the kernel for each scene view, windowed to the visible rectangle; every point already in the view's overlay
space:

| Overlay | When | Content |
|---|---|---|
| `paths` | for each displayed node (selected, path display on, or every peg with Show all pegs) | the motion path as a polyline (64 samples per segment, 05 §20 item 8), its motion points (`kind` key / control) and the current-frame indicator |
| `markers` | frame markers on | for each displayed path, one point per integer frame of the node's range: `{nodeId, frame, at}` |
| `pivotPaths` | pivot path on | for each displayed node with an animated or offset pivot: the pivot's world path per frame |
| `ghosts` | peg ghosts on | for each element attached to a displayed peg: `{elementId, pegId, points}` (the child origin per frame) |
| `arms` | arms on and the Rotate tool with a selected peg with ≥ 2 attached elements | `{pegId, from: pivot, to: [child origins], handles}` |
| `pivots`, `selectionBoxes` | as M4 | unchanged |

**One sampling function** (F-4): `scene_overlay::samples(doc, node, from, to, step, what, space)` computes the per-frame
world positions; `anim.path.sample` calls it, and so does every overlay; a test compares the command's samples with the
answer's markers and ghost points mapped back through the view (C6.1a, the condition of F-4).

**Frame ticks (ruling F-19 item 5, finding C61A-R1S-05; replaces the marker stride below).** A tick at every integer
frame of a node's keyed span (05 line 375), computed at answer time in the view: a tick is left out only where it would
lie within 2 view pixels of the tick kept before it on the same path, or outside the view; the ticks at a key and at the
current frame are always kept. The rule examines up to 100,000 integer frames per answer over all displayed paths (each
node an equal share; the parent-space positions are kept per node under its dependencies, so a frame is evaluated once
per document state); past that share a frame stride is taken, and past 10,000 kept ticks the ticks other than keys' and
the current frame's are cut evenly; either cut sets the answer's `capped`. The press picks the nearest kept tick within
4 pixels.

**Windowing and cost** (plan §11; the marker stride in it is superseded by the frame ticks above): paths only for displayed nodes; each path, its markers, its pivot path and its
ghosts drawn over the node's bar cut to its first and last motion keyframes (before the first and after the last the
node holds still, 05 §2.10, so every marker there lies on the end point); the markers' frame stride fixed before any
sampling from the total span of the view's paths, so at most about 10,000 markers are computed per view, and each
polyline gets its share of 40,000 samples (at most 2,000 per path, at least 16); `thinned` says so. (As built: the
first budgets run on the M5 §6.2 scene computed every frame of 9,999-frame bars.) Pegs with Show all pegs on a 200-peg scene: 200 paths;
measured in the budgets (§9).

**The caches** (as built, rulings F-14 and F-13's oracle; measured in `reviews/evidence/M6-C6.1a/`). Four, all per
document thread, all used only when the context reads the committed document (no transaction open, nothing staged),
and all compared with a fresh engine by `c61_views::the_cached_answers_equal_a_fresh_engines` after every step of a
command sequence (a mutation of a dependency fails it):

1. *The whole state's samples*, keyed by the project, the document revision (new on every commit, undo and redo
   included), the scene, the displayed nodes and the three display options that add samples: a pan, a zoom or a press
   after an answer samples nothing.
2. *Each node's samples and facts* (its bar, the span of its keys, its motion points; its polyline, markers and pivot
   path in the parent's space), kept under the node's **dependencies**: its own element, the scene's length, and with
   "use child drawing pivot" the scene's tree and its children; reused while the sampling parameters (markers' stride,
   the polyline's budget, the options) are the same. A ghost's world-space samples are kept under the child's element,
   its ancestors' and the tree. The document shares an untouched element's allocation across revisions and gives a
   changed one a new allocation; an entry holds weak references, so a compared address cannot be reused while it
   lives. The first answer after a commit re-samples only the nodes the commit touched.
3. *Each node's evaluator data* (its curves, read once by `NodeData::read`) under the same dependencies, handed to
   each answer's evaluator (`Evaluator::prime`, the data shared by `Rc`), with the current-frame indicator kept per
   frame: an answer at a new frame (playback) reads no node again.
4. *The render list* of a plain request (the current camera, every element, no override), keyed by the project, the
   revision, the scene, the frame, the output size, `never_wait` and whether the system fonts are read: shared by the
   three views of a frame and by a press, which builds none after an answer.

A press takes the overlay it picks in only (markers, ghosts, arms: `scene_overlay::build_for_pick`) and the Top / Side
composition without the overlays (`canvas::ortho_composition`), once, for the boxes, the wedge handles and the
segments' pick (`inspect::ortho_hits_in`).

## 6. Gestures and their commands (each a row of the gesture table, `crates/executor/src/gesture-table.json`)

| Press on | Tool | Release sends | Undo label (05 §17, SI-144) |
|---|---|---|---|
| empty (click) | any | `edit.selection.set {context: "staging", ids: [], mode: replace}` | none |
| content (click; extend toggles) | any | `edit.selection.set` with the pick (peg-only resolved) | none |
| empty (drag) | Select, Transform | rubber band `edit.selection.set {mode: replace \| add}` | none |
| empty (drag) | Rotate (Camera) | rotation about the pivot as below when a selection exists, else nothing | Rotate *kind* |
| empty (drag) | Skew, Scale | nothing | — |
| inside the box | Select, Transform; any tool in Top / Side | `anim.transform.set {position: delta, relative: true, target}` — Camera: X/Y at the node's depth; Top: X/Z; Side: Z/Y (the parent-space delta, design note 1 §2) | Move *kind* |
| corner / side | Select, Transform, Scale | `anim.transform.set {scale, relative}` (sides send one axis) | Scale *kind* |
| rotation zone | Select, Transform | `anim.transform.set {rotation, relative}` (constrain: 15°) | Rotate *kind* |
| anywhere around the circle | Rotate | `anim.transform.set {rotation, relative}` measured about the pivot marker (constrain: 15°) | Rotate *kind* |
| side / skew handle | Select, Transform (skew handles), Skew (sides and skew handles), temporary Skew | `anim.transform.set {skew}` or the decomposed vertical shear (M4) | Skew *kind* |
| pivot marker | Transform | static `rotationPivot` and `scalePivot` (M4) | Move Pivot *kind* |
| pivot marker | Rotate | static `rotationPivot`; keyed `pivot` when the node's `pivot.x`/`pivot.y` have keys (05 line 425) | Move Pivot *kind* |
| pivot marker | Scale | static `scalePivot`; keyed `pivot` when pivot keys exist (05 line 439) | Move Pivot *kind* |
| an arm handle | Rotate (arms on) | `anim.transform.set {nodeIds: [peg], rotation, relative}` about the peg's pivot | Rotate Peg |
| a ghost | any (ghosts on) | `anim.transform.set {nodeIds: [child], target: "static", relative: true, position}` in the child's parent space (05 line 373, 1178) | Move *kind* |
| a frame marker (click) | any (markers on) | `timeline.currentFrame.set {frame}` | none |
| a camera wedge handle | any | nothing; status line "the field-of-view handles arrive with M6 C6.2" (F-3) | — |
| the camera symbol (Top / Side) | Select / Transform | `anim.transform.set {nodeIds: [camera], position, relative}` (static / keyed) | Move Camera |
| Escape, engine restart | — | nothing | — |
| lost capture | — | nothing; the release's comparison, `gesture.targetChanged` on the status line when a target changed (F-45 item 1) | — |

**The selection sync (C6.3b round 2, ruling F-138 item 2, C63B-R2L-01).** §1 lists "selection sync" and 05 line 396
says "Selecting a node in a view selects it in the Timeline and shows its properties"; until round 2 the clicks and the
rubber band above sent the staging selection alone, so the Timeline's rows and the current element stayed on the
previous element (the live session found it with a bone tool; the scene tools had the same gap). One function,
`scene_gesture::view_selection`, now ends every selecting gesture of a view (the scene tools' click and rubber band and
the bone tools' click): it resolves the selection the gesture leaves (the pick combined with the staging selection by
replace, add or toggle) and sends, as the Timeline's own row click does, `element.select {elementIds: that selection,
mode: replace}`, then `element.current.set` with the clicked node when the click leaves it selected (the Properties
panel's Element page shows the current element), and last `edit.selection.set {context: "staging", ids: that
selection, mode: replace}`. `element.select` mirrors the Timeline's rows into the staging selection, so the gesture's
own add or toggle would apply twice: the last command replaces with the resolved selection (an empty click sends
`element.select {elementIds: []}` and the same empty replace). None of the three is an undo step. An agent's
`edit.selection.set` stays the staging selection alone (no sync), as before.

`target` is `static` for Select and `key` with `frame` = the current frame for the keyframing tools (Transform, Rotate,
Skew, Scale); a keyframing drag sends only the channels it changes (05 line 399).

**The constrain modifier on a rotation snaps the drag, not the result** (05 line 406, "snaps to 15° steps"; ruling F-46
item 3, C61B-R1-01 not a defect): the rotation a drag adds is a multiple of 15 degrees, sent as `{rotation, relative:
true}`; it is added to the node's rotation as it was, so a node at 90.37 degrees rotated by two steps ends at 120.37,
not at a multiple of 15. A lost capture asks the release's comparison and shows `gesture.targetChanged` when a target
changed (F-45 item 1); Escape and an engine restart send nothing and say nothing.

**The angle's sign.** A rotation drag measures the on-screen angle (anticlockwise positive, view y down) about the
pivot marker. When the node's plane is mirrored on screen (an odd number of negative scale factors on its chain, now
reachable with flips) the angle is negated, so the content turns with the pointer. The Transform tool's rotation zone
gets the same correction; no reviewer test rotates a mirrored node (the search rule's run is listed in the handoff).

**Arrow nudges** (05 line 350). The window computes no projection (CV3), so the answer's `overlays.nudge` carries, for
the selection's first node, the parent-space delta of one view pixel right and one view pixel up
(`{right: {x, y, z}, up: {x, y, z}}`, Top / Side and Camera alike, from the view's mapping at that node). An arrow key in
a focused scene view sends `anim.transform.set {nodeIds: selection, relative: true, position: ±right or ±up (×10 with
the coarse modifier), target}` — a plain command with the kernel's numbers; one undo step per press. An agent sends the
same command (05 line 1174).

## 7. The gesture rule, previews, the three ways

- **The press record** (`scene_gesture::Press`): the view, the acting tool, the modifiers, the mapping (`SceneMapping`)
  and the frame at the press; what the press grabbed (the furniture handle, or the ghost, arm, marker, camera symbol,
  content or empty space); the targets by id (the staging selection after the peg-only resolution, or the ghost's
  child, the arm's peg, the marker's node and frame); the furniture box and pivot marker; and each target's
  **outcome state**: existence, lock, scene visibility, parent id, the static transform block and the channels the
  gesture can key. A gesture's command is computed from the record (its targets, handle and mapping), never from a
  second hit test at the release (E-28).
- **The window's path.** The view's press calls the host's new `scene_press {view, sample, mods}` (document thread,
  never blocking) which keeps the record under a grab id (at most 8, oldest dropped, as the Timeline's grabs) and answers
  what was grabbed (the window's cursor and preview use it); the release sends the gesture as today
  (`pointer_in_window`) with the grab id beside it (a host-only member, never in the MCP `pointer` schema). An agent's
  `pointer` makes its record at its own `down` within the same request. A release without a known grab is refused
  `gesture.targetChanged` (`reason: "unknownGrab"`).
- **At the release** the record's targets' outcome state is read again from the present document; if any differs
  (a target deleted, locked, hidden without being kept, reparented, or its transform or keyed channels changed by
  another client since the press), the gesture is refused with `gesture.targetChanged` (E-23's rule in the scene views;
  the code is the views' own as `timeline.targetChanged` is the Timeline's) with a visible line, and nothing is sent —
  also when the capture is lost (the window's abort drops the grab). View coordinates are bounded (±10,000,000 px, M4)
  and the arithmetic saturates (E-31). The code joins the message catalogue with its help.
- **Previews** (D-53, C6.1b): the window's preview takes the same furniture from the answer and the same rule (the
  `preview.ts` pattern: an affine for the selection's occurrences, a translation of the segments in Top / Side); it
  holds until a frame draws the commit's revision, belongs to its view, and a refusal clears it at once. A drag shows in
  the other scene views too only after the commit (each view's preview is its own).
- **Three ways** (D-32, E-85): for each row of §6 in each scene view: the window's commit (its samples and the mapping
  recorded at the press), the headless replay of those samples on a fixture engine of its own **applied** (the replayed
  command invoked and the resulting state compared, E-87's strengthening), and the direct command; plans, envelopes and
  states equal (exactly where the replay's view maps the same, else within the stated tolerance with
  `geometryChanged`). In C6.1a they are kernel tests (`c61_three_way.rs`: the "window" side is the gesture kernel fed the
  recorded samples as the host feeds them); in C6.1b the window's rows join (`scripts/c61-scene-three-way.py`, the
  `scene gui` job, with real OS input on the workstation).

## 8. Keys

The default key map gains: cycle rotate tools (`anim.tool.set {cycleRotate: true, tool: "rotate"}`); the arrows in a
focused scene view (window-side, from `overlays.nudge`, as above); the depth nudges and flips are menu commands with
keys chosen in the window note. Keys in a scene view follow the text-field rule (D-69, D-73).

**The depth nudge's targets (C6.1b round 1, found by the F-41 D-39 row).** Move Forward / Backward
(`Primary+Alt+Up` / `Primary+Alt+Down`, the Animation menu items, the scene views' context) send `anim.depth.move
{direction}` with no nodes, and the kernel's completion (the one the key dispatch and every surface read, O-10) fills
them as the arrow nudge's: the staging selection, resolved in peg-only mode by the press's resolution, refused with its
reason where that resolution refuses (F-45 item 2). With nothing selected in the scene views the reference stays open
and the command's own default applies (the selected rows, else the current element, 05 §19.1.3). Before the fix the key
moved the Timeline's selected rows whatever the scene view had selected. An agent names its nodes (05 line 1174).

## 9. Invariants (one builder test each, `crates/executor/tests/c61_tools.rs`)

- **T1** every row of §6, each tool, each scene view: the command and parameters, with the spec line in the test name.
- **T2** the pick priority: overlapping marker and content pick the marker; a locked element is skipped; hidden only
  when kept.
- **T3** peg-only: an element with a parent peg selects the peg; one without is refused `anim.pegOnlyNoPeg` with
  nothing sent; the rubber band takes parent pegs once.
- **T4** the gesture rule: a target deleted, locked or reparented between press and release is refused, nothing sent.
- **T5** the cycle and temporary tools; Motion and Record refused with owner C6.2; the bone tools with C6.3.
- **T6** one sampling function: `anim.path.sample` equals the answer's markers and ghosts (F-4).
- **T7** the three ways with the applied replay for every row of §6 in the three views.
- **T8** a mirrored node turns with the pointer.

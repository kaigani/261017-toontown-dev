# M6 C6.1 design note 3: the 30 C6.1 commands in the kernel

Status: before code (C6.1a). Plan `reviews/M6-C6.1-plan.md` §3, §5, §9; rulings F-4 to F-6, F-10. Spec issues SI-225
to SI-231 (accepted as written), SI-232 and SI-233 (recorded with this note).

## 1. Modules and the common rules

`commands/anim_display.rs` (display options, the two toggles, the preferences), `commands/anim_node.rs` (node
read and options, path display, flip, depth, reset, stretch), `commands/anim_hierarchy.rs` (peg creation and the
hierarchy family), `commands/anim_view.rs` (the view state). Every command: its spec A row's schema (parameters and
result exactly as A states them), at least one example that runs against the sample fixture, a precheck that resolves
targets as the handler does (O-24: same refusal), an availability row, a row in the argument sweep. Every document
change is one staged commit and one undo step with a label that names the operation and the object kind (05 §17,
SI-144); display options, view state, tool and selection are not undoable (05 line 1137).

## 2. Display options, peg-only mode, snap last keyframe, preferences (05 §4, §6.1, §6.5, §16)

| Command | Stored in | Event |
|---|---|---|
| `anim.display.allPegs.set`, `.pivotPath.set`, `.pegGhosts.set`, `.arms.set`, `.frameMarkers.set`, `.envelopes.set` | the user settings store (`SettingsChange::LastUsed`, keys `staging.display.<option>`, as SI-209's rate; SI-226) | `anim.display.changed {option, value}` when the value changes |
| `anim.display.smoothPaths.set`, `.antialiasToolOverlays.set` | the 01 §7.3 keys `display.smoothMotionPaths`, `display.smoothToolOverlays` (SI-226) | same; and `prefs.changed` as `prefs.set` raises it |
| `anim.pegOnlyMode.set` | `staging.pegOnlyMode` | `anim.display.changed {option: "pegOnlyMode", value}` (05 line 1317: "a display option or preference of this area") |
| `anim.snapLastKey.set` | `staging.keyframes.snapLastFrame` (SI-231: the toggle; 05 §6.5's behaviour) | same, `option: "snapLastKey"` |
| `anim.prefs.set` | the `staging.*` keys below (05 line 1429) | `anim.display.changed` per changed member, `option` the A member name |

`anim.display.get` answers the nine members of A line 1229; `effects` is `fx.allEffects.set`'s value (M7; true until
then). `anim.prefs.get` answers A line 1310's ten members from the keys:

| A member | 01 §7.3 key |
|---|---|
| `defaultTension`, `defaultContinuity`, `defaultBias` | `staging.motionPoint.defaultTension`, `…Continuity`, `…Bias` |
| `units` | `staging.units.coordinate` |
| `displayUnits` | `staging.units.showSuffix` |
| `boxHighlighting` | `staging.selection.boxHighlight` |
| `keepSelectionVisible` | `staging.selection.alwaysVisible` |
| `linearByDefault` | `staging.keyframes.linearVelocity` (05 §10.2's *Create linear spline*; 01 describes the same toggle as "linear velocity"; the kernel's `default_shape` already reads it) |
| `constantKeysByDefault` | `staging.keyframes.constantByDefault` |
| `depthNudgeStep` | `staging.depthNudgeStep` |

**The selection display (SI-232).** The Camera view reads its selection display from the session's drawing aids
(`drawAid.selectionDisplay.set`, 02 §10.7), while 01 §7.3 has keys for the same three booleans that nothing reads; 05
line 1429 makes `anim.prefs.*` write those keys. C6.1a builds `anim.prefs.*` on the keys (one state with `prefs.set`,
tested). Making the keys the views' one home would change the default of *selection always visible* in the views from
off (the aid) to on (01, 05 §16; SI-117: 01 governs): put to the orchestrator before any change to the M4 path.

## 3. Node read and options (05 §8, §19.3)

- **`anim.node.get {nodeId, frame?}`** → `{id, kind, static, options, channels, loop, parentId, childIds}`: `static` the
  static values (`position`, `rotation`, `scale`, `skew`, `pivot`, `rotationPivot`, `scalePivot`, as NodeEval's
  `static`); `options` the members `anim.node.options.set` sets (with `pivotAppliesTo`, `role`, `deformable`); `channels`
  each channel present (`[{channel, keyCount, controlPoints, value}]`); `loop` `{loops, loopType, positionLoop,
  cycleLength}` (`cycleLength` null when not looped, 05 line 633); parent and children from the scene tree. `frame`
  (default: the current frame) is carried by `channels[]`: each entry's `value` is the channel's animated value at that
  frame (`anim.evaluate {include: ["animated"]}`'s, `c61_commands::node_get_reports_each_channel_at_the_frame_asked`).
  **Corrected by ruling F-19 item 1 (finding C61A-R1S-01):** this note first promised `animated` and `local` blocks;
  05 line 1235 gives the result as `{id, kind, static, options, channels[], loop, parentId, childIds[]}` and spec A is
  not extended (D-57), so there are none. The Properties panel's hint of F-5 reads the animated value through
  `anim.evaluate`.
- **`anim.node.options.set`** writes the element's fields: `orientToPath`, `keepProportions`, `rotateAboutPivot` (*use
  rotation pivot*), `pivotAppliesTo`, `useChildDrawingPivot`, `deformable`, `role` (`normal` | `background`, A's enum;
  04's four roles stay `element.properties.set`'s), `groupOnExport`, `compositeForExportGroup`, and `lockDepth` (the
  path's Constant Z flag, 05 line 600). A member not applicable to the node kind is refused `anim.channelUnsupported`
  (`deformable` on a peg, pivots on a camera). One undo step ("Set Options" + kind).
- **`anim.node.pathDisplay.set {nodeIds, visible}`**: session state per scene (`SessionState.path_display`), saved in
  `session.json` (SI-229); no undo; the scene answer's `paths` follow it.

## 4. Flip, depth nudge, reset, stretch (05 §6.3, §6.4, §8.4, §8.5)

- **`anim.flip.apply {nodeIds?, axis, target = "static", frame?}`**: horizontal negates scale X, vertical scale Y; the
  transform maths applies scale about the scale pivot (05 §2.3), so negation is "about the scale pivot". `static`
  negates the static value; `key` keys the animated `scale.x` / `scale.y` at `frame` with the negated evaluated value
  (05 line 486: "keyed at the current frame instead"). A camera is refused `anim.channelUnsupported` (rigid, 05 §2.6).
  One step for all nodes ("Flip Horizontal" / "Flip Vertical" + kind). The GUI picks `target: "key"` while a
  keyframing tool is the scene tool; the command never reads the tool (05 line 1184).
- **`anim.depth.move {nodeIds?, direction, steps = 1}`**: static Z += ±steps × `staging.depthNudgeStep` (05 §6.4); the
  result's `z[]` the new static Z per node; bounded by the position limit (`anim.valueOutOfRange`).
- **`anim.reset.apply {nodeIds?}`**: removes every channel, sets the static transform to its defaults (offset 0,
  rotation 0, scale 1, skew 0, every pivot 0) and the transform flags off (`orientToPath`, `keepProportions`,
  `rotateAboutPivot`, `useChildDrawingPivot`, `lockDepth`; `pivotAppliesTo` back to `rotation`, 05 §7.1); `role`,
  `deformable` and the export flags are not transform flags and stay. A camera's static position resets to the default
  camera's (0, 0, 16) and roll 0 (05 §2.7). Loops stay (timing, 04). One step.
- **`anim.stretch.apply {nodeId, duration}`**: every key of every channel at local frame k moves to
  round(1 + (k − 1)·(D' − 1)/(D − 1)) (D the current duration; with D = 1 every key stays at 1); within one channel a
  collision keeps the key that was later before re-timing (05 line 624); motion keyframes move the same way, control
  points keep their derived timing (their frames are computed from velocity); a spline key's handle `dt` scales by
  (D' − 1)/(D − 1); the node's duration becomes D' (a looped node's cycle length L becomes D' and its duration loops ×
  D', 05 §8.4). Result `{nodeId, movedKeys, mergedKeys}`. One step.

**Snap last keyframe** (05 §6.5): applies "whenever a node's channels are extended to a later end frame (duration
increase, extend-children-exposure, motion recording)" and a *new last motion keyframe* is created. Since M3 a duration
increase holds the last value without creating a key (05 §8.4's design decision), and extend-children-exposure changes
exposures only, so today no C6.1 path creates such a keyframe; the hook is placed in the one function that appends a
motion keyframe past the last one (`put_motion_key`, used by motion recording in C6.2), tested there in C6.2. C6.1
stores the toggle and its event.

## 5. Pegs and the hierarchy (05 §7.1-§7.2)

One operation per kind of change in `anim_hierarchy.rs`, called by both families (plan §9, SI-230); each family keeps
its own error codes (05 §18: `anim.noAttachTarget`, `anim.hierarchyCycle`; 04: `element.notParentable`,
`element.hierarchyCycle`).

- **`anim.peg.create {name?, parentId?, aboveId?, wrapIds?}`**: with `wrapIds`, `element.parentPeg.create`'s operation
  (05 line 527: the peg takes the place of the top-most selected node; one step). Otherwise a peg inserted directly
  above `aboveId` (default: the first selected node, else the top of the scene, 05 line 518) at its level, or under
  `parentId`; start the scene's first frame, duration the scene length, no keys, identity, pivot (0, 0), apply pivot to
  rotation. The default name is `element.create`'s for a peg. A test compares the documents `anim.peg.create`,
  `element.create {type: "peg"}` and `element.parentPeg.create` produce (05 line 1430).
- **`anim.hierarchy.attach {childIds, parentId: id | "next", index?, keepWorld = false}`**: `"next"` is 05 line 528's
  closest peg or effect above the child at its level (`anim.noAttachTarget` without one); a cycle is refused
  `anim.hierarchyCycle`; which nodes accept children is 04's parentable rule (05 line 530: "any peg, effect, skeleton
  skin group or element that accepts children"), a parent outside it refused `arg.invalid` with the 04 reason.
  Result `{childIds, parentId, approximated}`.
- **`anim.hierarchy.detach {nodeIds, keepWorld = false}`**: up one level, directly above the former parent (05 line 529,
  as `element.parent.remove`). Result `{nodeIds, approximated}`.
- **`keepWorld`** (05 line 531): before the change, each node's world matrix W at the current frame; after it, the new
  parent's world P'; the wanted local matrix L' = P'⁻¹·W. Its linear part is decomposed by 05 §2.5 into rotation, skew
  and scale; its translation, with the node's pivots, gives the position. The difference from the node's present
  effective local values is the **correction**, applied to the static values (additive for position, rotation, skew;
  multiplicative for scale). `approximated: true` when the recomposed matrix differs from L' by more than 1e-9 (a
  shear the single skew channel cannot hold). **SI-233:** 05 says "recomputes the child's static values (and offsets
  every key of its position, rotation, scale and skew channels by the same correction)"; for these channels the static
  and animated layers combine additively (multiplicatively for scale, 05 §1.5), so offsetting every key by the
  correction is the same change as offsetting the static value once, and doing both would apply it twice. Interim: the
  static values only; the world transform at the current frame is exact, as the sentence's purpose states.
- **`anim.hierarchy.get {sceneId?, rootId?}`** → `{nodes: [{id, kind, name, parentId, childIds}]}` depth-first in
  Timeline order; agent-only (F-6) with the test that it agrees with `element.hierarchy.get` node by node.
- **`anim.hierarchy.select {fromId?, relation}`**: `element.hierarchy.select`'s operation (05's relations map to 04's:
  `prevSibling` → previous sibling, `nextSibling` → next sibling); writes the staging and Timeline selections as 04's
  does; result `{selectedIds}`.
- **`anim.hierarchy.changed {sceneId, nodeIds}`**: raised once per accepted step by every command that changes the scene
  tree's attachment or order, in either family (one state, one event): attach, detach, peg creation, `element.parent.*`,
  `element.parentPeg.create`, `element.order.*`. The reviewer suites that count events (`c32_r2_events.rs` and the
  others naming `element.parent`) are run before and after (F-11).

## 6. View state (05 §3.1; design note 1 §5)

`anim.view.get`, `anim.view.slot.select`, `anim.view.type.set` (agent-only, F-6) over one slot state per window
(SI-228). Kind `ui`, not undoable; `view.list`'s and `shell.view`'s announcements as `view.type.set` makes them.

## 7. One state, one answer (plan §9; one test each, `crates/executor/tests/c61_one_state.rs`)

The nine pairs of the plan's §9, plus SI-232's selection display (three commands) and the hierarchy event in both
families. Each test changes the state through one command and reads it through every other command or query that
reaches it, then the reverse.

## 8. Budgets (F-10)

`examples/c61_budgets.rs` (release and debug, after idle, several runs; receipts under
`reviews/evidence/M6-C6.1a/`): the scene answer of a Top view and of a Camera view with markers and all pegs shown on
the M5 §6.2 scene (1,003 rows, 200 pegs × 100 keys) and on 10 elements; the pick; **release to commit** of a tool
drag (a static move, a keyed rotation), a flip, a depth nudge and a peg creation on the sample scene and on the §6.2
scene. The §6.2 numbers go to the orchestrator with the kernel handoff (F-10).

## 9. Tests (C6.1a)

`c61_commands.rs` (each command's parameters through the real path, D-27), `c61_one_state.rs` (§7), `c61_views.rs`
(design note 1 §8), `c61_tools.rs` and `c61_three_way.rs` (design note 2 §9), `c61_argument_sweep.rs` (the 30 commands
and `anim.tool.set`'s new members, the `c51_argument_sweep.rs` pattern), the availability inventory rows, the
registry's declared-status counts (no C6.1 command `NotImplemented`).

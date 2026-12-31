# Availability inventory

The completeness rule of command availability (ruling O-24; ADR-0021 decision 9; reviews/M4-design-availability.md).
Availability evaluates a command's static checks and its declared precheck; it is complete when every refusal a
GUI command's handler can give for a state reason is also returned by its precheck. This table classifies every
(command, refusal code) pair that `scripts/check-availability-inventory.py` finds in the handler of every command a GUI
surface can offer (every implemented command that is not agent-only) and in the executor functions it calls. The
script runs in the `lint` job and fails when a pair is missing here, when a row is stale, or when a pair marked
`precheck` cannot be reached from the command's declared precheck; its header states the scanner's limits.

Pairs whose code the command's static checks already return (`project.none` of a command that needs a project; the
codes of its enablement rule) are answered before the handler runs and are not listed. The same holds for
`inspect.behindCamera` of the 27 point-taking commands (`crates/executor/src/addressing.rs` `FIELDS` and `COLOUR`):
availability evaluates their common addressing check for every reference (`addressing::check`, the conversion the
call makes first; C4.3a round 1, C43A-R1-03), so a reference with points in a Camera view's pixels is unavailable
with that refusal while the addressed element's plane is at or behind the camera's near plane;
`crates/executor/tests/c42/addressing.rs` (`c43a_r1_03_…`) sweeps every one of them in both states.

## Classes

- **parameter**: the refusal depends on what the caller supplies (an explicit ID, a value out of range, the caller's
  role: an agent's confirmations, permissions and file-system roots).
- **precheck**: the declared precheck returns it. The states column names the state in which the refusal occurs and one
  in which it does not; `crates/executor/tests/c41/availability.rs` (`every_precheck_pair_refuses_and_passes_as_the_table_says`)
  builds both and checks availability against a dry run in each, or the column says why the state cannot be built.
- **asks-user**: one of the three refusals that keep the reference enabled because the user is asked (`project.pathRequired`,
  `project.unsavedChanges`; 01 §3.5; `sound.editorDirty`, ruling H-9: Commit, Discard or Cancel the editor's edits).
- **execution**: an outcome of doing the work that no state check can predict (a file system failure, an internal
  invariant, a cancelled job, a work budget reached during the work, a refusal of a job after the call returned).
- **deferred &lt;checkpoint&gt;**: a refusal whose state needs a view or a facility that does not exist yet; the owner is the
  checkpoint that builds it. The M4 merge note lists these rows.
- **unreachable**: the scanner over-approximates (it follows calls by name); the reason names the guard that makes the
  path impossible.

Where a precheck covers a pair's state refusal in part (it tests that the selection holds objects, while the handler
also reads the selected objects' kinds, which is not constant cost), the reason says so: those remaining cases are
"reported available but the handler refuses for a state reason", P3 under ruling O-24 item 4.

## States the sweep builds

All on the sample document (scene `Intro`, drawing element `Bob`) unless named otherwise:
`drawing` (Bob current at frame 1, which exposes a drawing); `no-drawing` (a new project: no element, no drawing);
`locked-drawing` (`drawing`, its drawing locked); `drawing-selected` (`drawing`, one of its objects selected);
`peg-current` (a peg made current); `element` (Bob current); `no-element` (a new project: no element);
`blank-cell` (Bob current at a frame past its exposure, after a blank insertion there); `element-selected` (Bob
selected in the Timeline); `cell-selected` (Bob's cell at frame 1 selected); `peg-selected` (a peg selected in the Timeline); `locked-element-selected` (Bob locked and
selected); `camera-selected` (the scene's only camera selected); `sound-current` (a sound element current, which has no
transformation); `no-camera` (a new project with a drawing element and no camera); `clipboard-empty` (nothing
copied); `clipboard-point` (Bob's keyframe at frame 24 copied, `anim.point.copy`; M6 C6.2a); `clipboard-keys` (Bob's
rotation keys copied, `anim.channel.copy`; M6 C6.2a); `point-pasted-special` (a paste special of the copied point's X
onto Bob's first keyframe, `anim.point.paste {properties}`; M6 C6.2a); `clipboard-cells` (Bob's frame-1 cell copied, Bob current); `clipboard-cells-no-element` (cells copied, then
the Camera view focused); `frame-3` (Bob current at frame 3); `blur-current` (the sample's Blur current), `snow-current` (its particle effect Snow
current at frame 1, its second block removed), `snow-two-blocks` (the same with both) and `snow-outside` (Snow
current at frame 60, past its block; M7 C7.3a); `frame-60` (Bob current at frame 60, after his motion path's last point); `no-project` (no project open); `drawing-view` (the
Drawing view window made active, M4 C4.2); `painted-zone-selected` (a closed rectangle on a new layer, its zone
painted and selected, no brush stroke; M4 C4.2); `drawing-view-as-camera` (the Drawing view window switched to the
Camera view type; M4 C4.2); `top-view` (the Top view window made active; M4 C4.3a); `drawing-view-as-top` (the
Drawing view window switched to the Top view type; M4 C4.3a); `locked-sound` (the sound element `Dialogue` locked),
`sound-editor-open` (the sound element editor open on `Dialogue`), `sound-editor-dirty` (the same after an envelope
edit in it), `sound-editor-dirty-locked` and `sound-editor-dirty-deleted` (that, then `Dialogue` locked or deleted)
and `second-sound` (a new sound element, `$sound2`; M8 C8.1a); `no-track` (the lip-sync tracks of `Dialogue` cleared) and `dialogue-late` (`Dialogue`'s placement moved to frames 50-57, past Bob's cells; M8 C8.2a). A JSON object after a state name gives the reference's parameters in that state.

## Every command

| command | code | class | reason |
|---|---|---|---|
| `*` | `anim.boneChained` | execution | a key the command would leave on a chained bone's `bone.x` or `bone.y` (05 line 933; ruling F-116 item 2): every key writer stages its channel edit through one check, so the refusal is known only when the edit is staged, and only for a chained bone's position channel |
| `*` | `anim.valueOutOfRange` | execution | a bone length key of 0.01 field or less the command would leave (05 line 989; ruling F-116 item 4): checked where every key writer stages its channel edit, so known only when the edit is staged, and only for a bone's `bone.length` |
| `*` | `anim.busyDeforming` | execution | a change staged to a skin drawing (or the skeleton's skin) while that skin's weights are computed by a job (05 §13.3; F-93): known only when the change is staged, and only while the job runs |
| `*` | `command.timeout` | execution | the caller's watchdog budget passed while the work ran |
| `*` | `confirmation.declined` | parameter | only agent callers are asked to confirm (11 §6.3); the GUI calls as the user |
| `*` | `confirmation.expired` | parameter | only agent callers are asked to confirm (11 §6.3); the GUI calls as the user |
| `*` | `confirmation.required` | parameter | only agent callers are asked to confirm (11 §6.3); the GUI calls as the user |
| `*` | `doc.limitExceeded` | execution | a document limit the change itself would pass, known once the change is computed: the revision counter exhausted (10 REV-01; cannot happen in practice), or an element made longer than a scene's maximum frame count (`timing::check_length`, the frame-array bound) |
| `*` | `fs.outsideRoots` | parameter | an agent's file-system roots (11 §6.2); the GUI calls as the user |
| `*` | `history.diverged` | execution | replaying an undo step met a document that diverged (an internal invariant) |
| `*` | `internal` | execution | an internal invariant failed (never a state the GUI can see) |
| `*` | `job.cancelled` | execution | the job the call waited for was cancelled |
| `*` | `limit.exceeded` | execution | a work or size budget reached while the work runs (11 §8 never-block rule) |
| `*` | `permission.denied` | parameter | an agent's permissions (11 §6.2); the GUI calls as the user |
| `*` | `project.pathRequired` | asks-user | Save asks the user for a location (01 §3.5) |
| `*` | `project.unsavedChanges` | asks-user | the user is asked to save, discard or cancel (01 §3.5) |
| `*` | `render.failed` | execution | rasterising or encoding failed |
| `*` | `text.glyphsUnavailable` | execution | the system fonts lack the glyphs (a property of the machine) |
| `anim.camera.set` | `anim.channelUnsupported` | parameter | a value the caller gives does not apply to the camera |  |
| `anim.camera.set` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.camera.set` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.functionEditor.get` | `anim.notFound` | precheck | the editor shows no node: the selected or current node has no channels | refuse: sound-current {} · pass: element {} |
| `anim.functionEditor.open` | `anim.channelUnsupported` | parameter | the channel the caller names is not one the editor lists for the node |  |
| `anim.functionEditor.open` | `anim.notFound` | precheck | no node given and none selected or current (or the node the caller names does not exist) | untestable: a project always has a current element (a new one's camera), so a node is always there by default; the node the caller names is the parameter case |
| `anim.functionEditor.open` | `arg.invalid` | parameter | a projection the caller gives for a channel that is not the motion path |  |
| `anim.functionEditor.view.set` | `arg.invalid` | parameter | a zoom the caller gives outside 0.01-1000 |  |
| `anim.functionEditor.syncFrame.set` | `anim.notFound` | unreachable | the selected key at the current frame is read on the node the editor shows, which the editor resolves from the document (no node: nothing to read) |  |
| `anim.key.list` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.camera.set` | `anim.notFound` | parameter | the camera the caller names does not exist |  |
| `anim.camera.set` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.camera.set` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.camera.set` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.path.point.select` | `anim.notFound` | precheck | no motion point in the given direction from the selected point or the current frame (or a point or path the caller names does not exist) | refuse: frame-60 {"nodeId": "scene:\"Intro\"/element:\"Bob\"", "relation": "next"} · pass: element {"nodeId": "scene:\"Intro\"/element:\"Bob\"", "relation": "next"} |
| `anim.path.point.select` | `anim.notTransformable` | parameter | the node the caller names has no transformation |  |
| `anim.path.point.select` | `arg.invalid` | parameter | neither points nor a node and a relation, points of two nodes, or a node alone |  |
| `anim.path.point.set` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.path.point.set` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.path.point.set` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.path.point.set` | `anim.keyExists` | parameter | a key exists at the frame the caller moves the point to |  |
| `anim.path.point.set` | `anim.notFound` | parameter | the motion point or path the caller names does not exist |  |
| `anim.path.point.set` | `anim.pathEndKey` | parameter | a value the caller gives for a path's end point that only an inner point takes |  |
| `anim.path.point.set` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.path.point.set` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `draw.viewMapping.get` | `anim.notFound` | parameter | only when the caller names a Camera view: the transform evaluation of the current element or the camera |  |
| `draw.viewMapping.get` | `anim.valueOutOfRange` | parameter | only when the caller names a Camera view: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `draw.viewMapping.get` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.viewMapping.get` | `drawing.noTarget` | parameter | only when the caller names a Camera view: no current drawing element (the Drawing view's mapping needs none) |  |
| `draw.viewMapping.get` | `drawing.notVectorElement` | parameter | only when the caller names a Camera view: the current element is not a drawing or annotation element |  |
| `draw.viewMapping.get` | `inspect.behindCamera` | parameter | only when the caller names a Camera view: the current element's plane is at or behind the camera's near plane (SI-145) |  |
| `draw.viewMapping.get` | `project.none` | parameter | only when the caller names a Camera view: no project is open (the Drawing view's mapping needs none) |  |
| `draw.viewMapping.get` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `draw.viewMapping.get` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `draw.viewMapping.get` | `view.notFound` | parameter | the view the caller names does not exist |  |
| `element.get` | `element.notFound` | parameter | an `elementId` the caller names does not exist |  |
| `ui.statusBar.get` | `project.none` | unreachable | every document read of the handler is guarded (`let Ok(doc) = cx.document() else …`): it always answers |  |

## By command

| command | code | class | reason | states |
|---|---|---|---|---|
| `agent.session.disconnect` | `agent.sessionNotFound` | parameter | the agent session the caller names does not exist |  |
| `agent.session.grant` | `agent.sessionNotFound` | parameter | the agent session the caller names does not exist |  |
| `agent.session.grant` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `agent.session.pause` | `agent.sessionNotFound` | parameter | the agent session the caller names does not exist |  |
| `agent.session.resume` | `agent.sessionNotFound` | parameter | the agent session the caller names does not exist |  |
| `anim.camera.create` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.camera.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `anim.camera.create` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `anim.camera.create` | `element.countOutOfRange` | parameter | the count is out of range |  |
| `anim.camera.create` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `anim.camera.create` | `element.nameTooLong` | parameter | the name is too long |  |
| `anim.camera.create` | `element.notCellBased` | parameter | a cell parameter given for an element type without cells (`element.create`) |  |
| `anim.camera.create` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `anim.camera.create` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `anim.camera.current.get` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `anim.camera.get` | `command.disabled` | execution | no current scene (the camera page's read, M6 C6.2b) | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `anim.camera.get` | `anim.frameInvalid` | parameter | the frame the caller gives is outside 1-100000 |  |
| `anim.camera.get` | `anim.notFound` | parameter | the camera the caller names does not exist |  |
| `anim.camera.get` | `anim.valueOutOfRange` | execution | the camera's evaluation at the frame reaches a value out of range |  |
| `anim.camera.current.set` | `anim.notFound` | parameter | the camera the caller names does not exist |  |
| `anim.camera.list` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `anim.camera.select` | `anim.notFound` | precheck | the current scene has no current camera | untestable: every scene is created with a camera that is current (05 §2.7), and a scene's last camera cannot be deleted (`anim.lastCamera`) |
| `anim.camera.select` | `command.disabled` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `anim.function.curveType.set` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.function.curveType.set` | `anim.curveTypeUnsupported` | parameter | the curve type the caller names does not apply |  |
| `anim.function.curveType.set` | `anim.notFound` | parameter | the function the caller names does not exist |  |
| `anim.function.curveType.set` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.function.curveType.set` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.function.key.add` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.function.key.add` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.function.key.add` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.function.key.add` | `anim.keyExists` | parameter | a key exists at the frame the caller names |  |
| `anim.function.key.add` | `anim.notFound` | parameter | the function the caller names does not exist |  |
| `anim.function.key.add` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.function.key.add` | `arg.invalid` | parameter | the key the caller gives a whole-number parameter of an effect holds a fraction (06 §3.2) |  |
| `anim.function.key.duplicate` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.function.key.duplicate` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.function.key.duplicate` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.function.key.duplicate` | `anim.keyExists` | parameter | a key exists at the frame the caller names |  |
| `anim.function.key.duplicate` | `anim.notFound` | parameter | the function or key the caller names does not exist |  |
| `anim.function.key.duplicate` | `arg.invalid` | parameter | the key the caller names holds a fraction of a whole-number parameter (a project written before such keys were refused) |  |
| `anim.function.key.remove` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.function.key.remove` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.function.key.remove` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.function.key.remove` | `anim.notFound` | parameter | the function or key the caller names does not exist |  |
| `anim.function.key.remove` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.function.key.remove` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.function.key.set` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.function.key.set` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.function.key.set` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.function.key.set` | `anim.keyExists` | parameter | a key exists at the frame the caller names |  |
| `anim.function.key.set` | `anim.notFound` | parameter | the function or key the caller names does not exist |  |
| `anim.function.key.set` | `anim.pathEndKey` | parameter | the motion-path point the caller names is an end key |  |
| `anim.function.key.set` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.function.key.set` | `arg.invalid` | parameter | the value the caller gives a whole-number parameter of an effect is a fraction (06 §3.2) |  |
| `anim.function.list` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.function.preset.apply` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.function.preset.apply` | `anim.curveTypeUnsupported` | parameter | the curve type the caller names does not apply |  |
| `anim.function.preset.apply` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.function.preset.apply` | `anim.notFound` | parameter | the function or key the caller names does not exist |  |
| `anim.function.preset.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.function.preset.apply` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.key.add` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.key.add` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.key.add` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.key.add` | `anim.notFound` | parameter | the node, function or key the caller names does not exist |  |
| `anim.key.add` | `anim.notTransformable` | precheck | the target element has no transformation | refuse: sound-current · pass: element |
| `anim.key.add` | `anim.valueOutOfRange` | execution | the curve's value at the frame lies outside the channel's domain (SI-101: a scale passing through 0), so no key can hold it; known only once the channel is evaluated there | refuse: `c62a_key_model` |
| `anim.key.add` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.key.add` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.key.add` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.key.move` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.key.move` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.key.move` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.key.move` | `anim.keyExists` | parameter | a key exists at the frame the caller names |  |
| `anim.key.move` | `anim.notFound` | parameter | the node or key the caller names does not exist |  |
| `anim.key.move` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.key.move` | `cell.frameOutOfRange` | unreachable | a keyframe's move moves no block |  |
| `anim.key.move` | `doc.unknownValue` | parameter | the block at the frame the caller names is of a particle type this version does not know |  |
| `anim.key.move` | `element.notFound` | unreachable | the node was found before its blocks are read |  |
| `anim.key.move` | `fx.notFound` | unreachable | only a node with blocks is moved this way, and the caller names no block |  |
| `anim.key.move` | `fx.wrongType` | unreachable | only a node with blocks is moved this way |  |
| `anim.key.remove` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.key.remove` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.key.remove` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.key.remove` | `anim.notFound` | parameter | the node, function or key the caller names does not exist |  |
| `anim.key.remove` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.key.remove` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.key.remove` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.loop.set` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.loop.set` | `anim.notFound` | parameter | the function the caller names does not exist |  |
| `anim.loop.set` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.loop.set` | `element.notLoopable` | parameter | the element the caller names cannot loop |  |
| `anim.path.lockDepth.set` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.path.lockDepth.set` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.path.lockDepth.set` | `anim.notFound` | parameter | the path the caller names does not exist |  |
| `anim.path.lockDepth.set` | `anim.notTransformable` | parameter | the node the caller names has no transformation |  |
| `anim.path.lockDepth.set` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.path.lockDepth.set` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.path.point.add` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.path.point.add` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.path.point.add` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.path.point.add` | `anim.keyExists` | parameter | a key exists at the frame the caller names |  |
| `anim.path.point.add` | `anim.notFound` | parameter | the path the caller names does not exist |  |
| `anim.path.point.add` | `anim.notTransformable` | parameter | the node the caller names has no transformation |  |
| `anim.path.point.add` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.path.point.add` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.bone.reach.apply` | `anim.channelUnsupported` | unreachable | a bone has a rotation channel, the only one a reach keys |  |
| `anim.bone.reach.apply` | `anim.frameInvalid` | parameter | the frame the caller gives (or the current frame) outside 1-100000 or a bone's range |  |
| `anim.bone.reach.apply` | `anim.frameNotInteger` | unreachable | the frame is an integer by its type, or the current frame |  |
| `anim.bone.reach.apply` | `anim.notFound` | parameter | the bone the caller names does not exist or is not a bone |  |
| `anim.bone.reach.apply` | `anim.valueOutOfRange` | parameter | the frame the caller gives is out of range |  |
| `anim.bone.reach.apply` | `arg.invalid` | parameter | `ik` without a target, `fk` without a rotation change, or a value that is not finite |  |
| `anim.bone.reach.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.bone.parent.set` | `anim.hierarchyCycle` | parameter | the parent bone the caller names is the bone itself or a bone of its chain |  |
| `anim.bone.parent.set` | `anim.notFound` | parameter | the bone or the parent bone the caller names does not exist or is not a bone |  |
| `anim.bone.parent.set` | `arg.invalid` | parameter | the parent bone is in another skeleton |  |
| `anim.bone.parent.set` | `element.notFound` | unreachable | the bone moved is checked first (anim.notFound) |  |
| `anim.bone.delete` | `anim.frameInvalid` | unreachable | a deleted bone's surviving chains move up keeping their world placement at the current frame, which is always within 1-100000 |  |
| `anim.bone.delete` | `anim.hierarchyCycle` | unreachable | a child chain moves to an ancestor bone or to the bone group, never inside itself |  |
| `anim.bone.delete` | `anim.lastCamera` | unreachable | the deleted nodes are bones, never a camera |  |
| `anim.bone.delete` | `anim.notFound` | parameter | a bone the caller names does not exist or is not a bone |  |
| `anim.bone.delete` | `arg.invalid` | unreachable | the bones and their chains are in one skeleton's scene, and no parameter element is named |  |
| `anim.bone.delete` | `element.notFound` | unreachable | every node moved or deleted is read from the bones' own subtrees |  |
| `anim.skeleton.set` | `anim.notFound` | parameter | the skeleton the caller names does not exist or is not a skeleton |  |
| `anim.skeleton.set` | `arg.invalid` | parameter | a bone colour that is not #RRGGBB or #RRGGBBAA |  |
| `anim.skeleton.delete` | `anim.frameInvalid` | unreachable | the world placement is kept at the current frame, which is always within 1-100000 |  |
| `anim.skeleton.delete` | `anim.hierarchyCycle` | unreachable | the skin elements move to the skeleton's own level, outside the skeleton |  |
| `anim.skeleton.delete` | `anim.lastCamera` | unreachable | a skeleton's subtree holds bones, its groups and drawing or image skin elements, never a camera |  |
| `anim.skeleton.delete` | `anim.notFound` | parameter | the skeleton the caller names does not exist or is not a skeleton |  |
| `anim.skeleton.delete` | `anim.valueOutOfRange` | parameter | keeping a skin element's world placement at the skeleton's level would need a value outside its range |  |
| `anim.skeleton.delete` | `arg.invalid` | unreachable | the skin elements and the deleted nodes are all in the skeleton's scene, and no parameter element is named |  |
| `anim.skeleton.delete` | `element.notFound` | unreachable | every node named is read from the skeleton's own subtree |  |
| `anim.skeleton.restPose.apply` | `anim.channelUnsupported` | unreachable | a bone has every channel the rest pose keys (rotation, bone.length, bone.x, bone.y) |  |
| `anim.skeleton.restPose.apply` | `anim.frameInvalid` | parameter | the frame the caller gives (or the current frame) outside a bone's range |  |
| `anim.skeleton.restPose.apply` | `anim.frameNotInteger` | parameter | a keyframe of the skeleton that is not a whole frame of every bone (bones with different bars) |  |
| `anim.skeleton.restPose.apply` | `anim.notFound` | parameter | the skeleton the caller names does not exist or is not a skeleton |  |
| `anim.skeleton.restPose.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.skeleton.restPose.apply` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.skeleton.skin.add` | `anim.frameInvalid` | unreachable | the world placement is kept at the current frame, which is always within 1-100000 |  |
| `anim.skeleton.skin.add` | `anim.hierarchyCycle` | unreachable | the skin group and the skeleton's level are never inside a skin element (skin elements are drawings or images, which take no children here) |  |
| `anim.skeleton.skin.add` | `anim.notFound` | parameter | the skeleton or an element the caller names does not exist |  |
| `anim.skeleton.skin.add` | `anim.valueOutOfRange` | parameter | keeping an element's world placement under the skin group would need a value outside its range |  |
| `anim.skeleton.skin.add` | `arg.invalid` | parameter | an element in another scene than the skeleton's |  |
| `anim.skeleton.skin.add` | `element.notFound` | unreachable | every node moved is checked in the skeleton's scene first (arg.invalid with its pointer) |  |
| `anim.skeleton.skin.remove` | `anim.frameInvalid` | unreachable | the world placement is kept at the current frame, which is always within 1-100000 |  |
| `anim.skeleton.skin.remove` | `anim.hierarchyCycle` | unreachable | the skin group and the skeleton's level are never inside a skin element (skin elements are drawings or images, which take no children here) |  |
| `anim.skeleton.skin.remove` | `anim.notFound` | parameter | the skeleton or an element the caller names does not exist |  |
| `anim.skeleton.skin.remove` | `anim.valueOutOfRange` | parameter | keeping an element's world placement at the skeleton's level would need a value outside its range |  |
| `anim.skeleton.skin.remove` | `arg.invalid` | parameter | an element that is not in this skeleton's skin group, or in another scene |  |
| `anim.skeleton.skin.remove` | `element.notFound` | unreachable | every node moved is checked in the skeleton's scene first (arg.invalid with its pointer) |  |
| `anim.skeleton.root.select` | `anim.notFound` | parameter | the node the caller names (or the current element) has no skeleton above it: not a bone, a skin element or a skeleton |  |
| `anim.bone.influence.set` | `anim.notFound` | parameter | the bone the caller names does not exist or is not a bone |  |
| `anim.bone.influence.set` | `arg.invalid` | parameter | a radius that is negative or not finite, a region of one or two points, or a region point that is not finite |  |
| `anim.path.point.remove` | `anim.notFound` | parameter | a motion point the caller names does not exist |  |
| `anim.path.point.remove` | `anim.frameInvalid` | execution | the integrity rule (05 §9.6) finds no free frame for the end point it converts to a keyframe |  |
| `anim.path.point.remove` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.path.point.remove` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.bone.create` | `anim.notFound` | parameter | the skeleton or the parent bone the caller names does not exist or is not of that kind |  |
| `anim.bone.create` | `arg.invalid` | parameter | a root given for a chained bone, neither a root nor a parent bone, a parent bone in another skeleton, a tip within 0.01 field of the root, or a coordinate that is not finite |  |
| `anim.bone.create` | `element.nameDuplicate` | parameter | the name the caller gives is taken in the skeleton's scene |  |
| `anim.bone.pose.set` | `anim.boneChained` | parameter | an x or y given for a chained bone (it starts at its parent's tip, 05 §13.2) |  |
| `anim.bone.pose.set` | `anim.channelUnsupported` | unreachable | a bone has every channel the pose keys (rotation, bone.length, bone.x, bone.y): the key writer's channel check never refuses here |  |
| `anim.bone.pose.set` | `anim.frameInvalid` | parameter | the frame the caller gives (or the current frame by default) outside 1-100000 or outside the bone's range |  |
| `anim.bone.pose.set` | `anim.frameNotInteger` | parameter | the frame the caller gives is not a whole frame of the bone (keys sit on whole frames) |  |
| `anim.bone.pose.set` | `anim.notFound` | parameter | a bone the caller names does not exist or is not a bone |  |
| `anim.bone.pose.set` | `arg.invalid` | parameter | a rotation, x or y that is not finite, or a length of 0.01 field or less |  |
| `anim.bone.pose.set` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.bone.rest.set` | `anim.boneChained` | parameter | a rest x or y given for a chained bone (05 §13.2) |  |
| `anim.bone.rest.set` | `anim.notFound` | parameter | the bone the caller names does not exist or is not a bone |  |
| `anim.bone.rest.set` | `arg.invalid` | parameter | a value that is not finite, or a length of 0.01 field or less |  |
| `anim.skeleton.create` | `anim.frameInvalid` | unreachable | the skin's world placement is kept at the current frame, which is always within 1-100000 |  |
| `anim.skeleton.create` | `anim.hierarchyCycle` | unreachable | the skin group is new: moving the skin elements into it makes no cycle |  |
| `anim.skeleton.create` | `anim.notFound` | parameter | a skin element the caller names does not exist |  |
| `anim.skeleton.create` | `anim.valueOutOfRange` | parameter | keeping a skin element's world placement under the skin group would need a value outside its range |  |
| `anim.skeleton.create` | `arg.invalid` | parameter | a parameter value element.create refuses (an empty name) |  |
| `anim.skeleton.create` | `command.disabled` | unreachable | a project always has a current scene: it is created with one, and no implemented command removes it |  |
| `anim.skeleton.create` | `element.countOutOfRange` | unreachable | one skeleton is created (element.create's count is 1) |  |
| `anim.skeleton.create` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `anim.skeleton.create` | `element.nameTooLong` | parameter | the name is too long |  |
| `anim.skeleton.create` | `element.notCellBased` | unreachable | no cell parameter is passed to element.create |  |
| `anim.skeleton.create` | `element.notFound` | parameter | the parent the caller names does not exist |  |
| `anim.skeleton.create` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `anim.skeleton.get` | `anim.frameInvalid` | parameter | the frame the caller gives is outside 1-100000 |  |
| `anim.skeleton.get` | `anim.notFound` | parameter | the skeleton the caller names does not exist or is not a skeleton |  |
| `anim.skeleton.get` | `anim.valueOutOfRange` | parameter | the frame the caller gives is out of range |  |
| `anim.record.options.set` | `arg.invalid` | parameter | a capture speed or smoothness the caller gives outside 05 §14.2's ranges |  |
| `anim.record.run` | `anim.channelUnsupported` | parameter | the node the caller names has no channel of the recorded kind |  |
| `anim.record.run` | `anim.frameInvalid` | parameter | the start frame the caller gives (or the current frame chosen by default) outside 1-100000 or inside a repeated loop cycle, or a recording that would end past frame 100000, or a drawing recorded past its range with auto-extend off |  |
| `anim.record.run` | `anim.frameNotInteger` | unreachable | the start frame is an integer (its type, or the current frame) |  |
| `anim.record.run` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.record.run` | `anim.notTransformable` | parameter | the node the caller names has no transformation |  |
| `anim.record.run` | `anim.samplesInvalid` | parameter | the sample list the caller gives: empty, not starting at t = 0, times decreasing, a value not finite, or a scale whose press lies on the pivot |  |
| `anim.record.run` | `anim.valueOutOfRange` | execution | an evaluated value of the node out of range, known once the node is evaluated |  |
| `anim.record.run` | `arg.invalid` | parameter | a capture speed or smoothness the caller gives outside 05 §14.2's ranges |  |
| `anim.record.run` | `cell.frameBeforeSelection` | unreachable | the exposure is extended only from a last exposed frame before the last recorded one |  |
| `anim.record.run` | `cell.frameOutOfRange` | parameter | a recording on a drawing (or a peg with drawing descendants) with auto-extend on that ends past frame 9999, the exposure commands' bound |  |
| `anim.record.run` | `cell.noTarget` | unreachable | the exposure extension names its element explicitly |  |
| `anim.record.run` | `cell.notApplicable` | unreachable | a drawing whose last exposed cell is blank is skipped (the refusal is caught: nothing to hold) |  |
| `anim.record.run` | `element.notFound` | unreachable | the duration extension names the recorded node, which exists |  |
| `anim.record.run` | `element.notLoopable` | unreachable | the duration extension sets no loop |  |
| `anim.record.run` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.record.run` | `fx.valueBelowMinimum` | unreachable | a recording lengthens an element's exposure; it gives no effect a shorter bar |  |
| `anim.channel.paste` | `anim.frameInvalid` | precheck | the frame, or the end of the pasted keys from it, is outside the target's range | refuse: clipboard-keys {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 40} · pass: clipboard-keys {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 20} |
| `anim.channel.paste` | `anim.frameNotInteger` | unreachable | the frame parameter is an integer (its type) |  |
| `anim.channel.paste` | `anim.notFound` | parameter | a node the caller names does not exist |  |
| `anim.channel.paste` | `anim.notTransformable` | parameter | a node the caller names has no transformation |  |
| `anim.channel.paste` | `anim.pasteIncompatible` | precheck | the clipboard holds no channel keys, none of the chosen channels, keys of a number of nodes other than 1 or the targets', or a channel a target kind does not have | refuse: clipboard-cells {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 1} · pass: clipboard-keys {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 1} |
| `anim.channel.paste` | `arg.invalid` | parameter | no node named |  |
| `anim.channel.paste` | `edit.clipboardEmpty` | precheck | the clipboard is empty | refuse: clipboard-empty {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 1} · pass: clipboard-keys {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "frame": 1} |
| `anim.channel.paste` | `element.notFound` | unreachable | `nodeIds` is required: the selection fallback of `nodes` is not taken |  |
| `anim.channel.paste` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.channel.cut` | `anim.channelUnsupported` | parameter | a channel the caller names is not one of a node kind's (or a motion path projection) |  |
| `anim.channel.cut` | `anim.frameInvalid` | execution | removing the copied motion points converts a control point left beyond an end and finds no free frame for it (`remove_point`) |  |
| `anim.channel.cut` | `anim.notFound` | precheck | the chosen channels have no keys in the range on any node (or a node the caller names does not exist) | refuse: element {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "channels": ["skew"]} · pass: element {"nodeIds": ["scene:\"Intro\"/element:\"Bob\""], "channels": ["rotation"]} |
| `anim.channel.cut` | `arg.invalid` | parameter | no channel named, or from after to |  |
| `anim.channel.cut` | `edit.clipboardInvalid` | unreachable | the copied keys and motion points are the document's own objects, valid by construction (`keyframes_clipboard`) |  |
| `anim.channel.cut` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.channel.cut` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.channel.copy` | `anim.channelUnsupported` | parameter | a channel the caller names is not one of the node kind's (or a motion path projection) |  |
| `anim.channel.copy` | `anim.notFound` | precheck | the chosen channels have no keys in the range (or the node the caller names does not exist) | refuse: element {"nodeId": "scene:\"Intro\"/element:\"Bob\"", "channels": ["skew"]} · pass: element {"nodeId": "scene:\"Intro\"/element:\"Bob\"", "channels": ["rotation"]} |
| `anim.channel.copy` | `arg.invalid` | parameter | no channel named, or from after to |  |
| `anim.channel.copy` | `edit.clipboardInvalid` | unreachable | the copied keys and motion points are the document's own objects, valid by construction (`keyframes_clipboard`) |  |
| `anim.segment.set` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.segment.set` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.segment.set` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.segment.set` | `anim.notFound` | parameter | the function or key the caller names does not exist |  |
| `anim.segment.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `anim.segment.set` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.segment.set` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.segment.uniform.apply` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.segment.uniform.apply` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.segment.uniform.apply` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.segment.uniform.apply` | `anim.notFound` | parameter | the function the caller names does not exist |  |
| `anim.segment.uniform.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.segment.uniform.apply` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.depth.move` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.depth.move` | `anim.notTransformable` | precheck | the target element has no transformation | refuse: sound-current · pass: element |
| `anim.depth.move` | `anim.valueOutOfRange` | parameter | the nudge the caller asks for takes the node past the position limit |  |
| `anim.depth.move` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `anim.depth.move` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.evaluate` | `anim.frameInvalid` | parameter | a frame value the caller gives is outside 1-100000 |  |
| `anim.evaluate` | `anim.notFound` | parameter | a node the caller names does not exist |  |
| `anim.evaluate` | `anim.notTransformable` | parameter | a node the caller names has no transformation |  |
| `anim.flip.apply` | `anim.channelUnsupported` | precheck | a camera among the targets (a camera is rigid, 05 §2.6) | refuse: camera-selected · pass: element |
| `anim.flip.apply` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 or outside the node's range |  |
| `anim.flip.apply` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.flip.apply` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.flip.apply` | `anim.notTransformable` | precheck | the target element has no transformation | refuse: sound-current · pass: element |
| `anim.flip.apply` | `anim.valueOutOfRange` | parameter | a value is out of range (the evaluator's refusal for the node the caller names) |  |
| `anim.flip.apply` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.flip.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.flip.apply` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.hierarchy.attach` | `anim.frameInvalid` | unreachable | the frame is the current frame (`scene_frame` without a value), always within 1-100000 |  |
| `anim.hierarchy.attach` | `anim.hierarchyCycle` | parameter | the parent the caller names would make a cycle |  |
| `anim.hierarchy.attach` | `anim.noAttachTarget` | parameter | the caller asks for the next object above and there is none at that level (05 line 528) |  |
| `anim.hierarchy.attach` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.hierarchy.attach` | `anim.valueOutOfRange` | parameter | only with `keepWorld`: the new parent's world matrix is singular, or the evaluator's refusal |  |
| `anim.hierarchy.attach` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `anim.hierarchy.attach` | `element.hierarchyCycle` | parameter | the parent the caller names would make a cycle |  |
| `anim.hierarchy.attach` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist) |  |
| `anim.hierarchy.attach` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `anim.hierarchy.detach` | `anim.frameInvalid` | unreachable | the frame is the current frame (`scene_frame` without a value), always within 1-100000 |  |
| `anim.hierarchy.detach` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.hierarchy.detach` | `anim.valueOutOfRange` | parameter | only with `keepWorld`: the new parent's world matrix is singular, or the evaluator's refusal |  |
| `anim.hierarchy.detach` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `anim.hierarchy.detach` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist) |  |
| `anim.hierarchy.select` | `command.disabled` | parameter | the relative the caller asks for does not exist (a root has no parent) |  |
| `anim.hierarchy.select` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.node.get` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 or outside the node's range |  |
| `anim.node.get` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.node.get` | `anim.notTransformable` | parameter | the node the caller names has no transformation |  |
| `anim.node.get` | `anim.valueOutOfRange` | parameter | a value is out of range (the evaluator's refusal for the node the caller names) |  |
| `anim.node.options.set` | `anim.channelUnsupported` | parameter | an option the caller gives does not apply to the node kind |  |
| `anim.node.options.set` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.node.options.set` | `anim.notTransformable` | precheck | the target element has no transformation | refuse: sound-current · pass: element |
| `anim.node.options.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.node.pathDisplay.set` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.node.pathDisplay.set` | `anim.notTransformable` | parameter | the node the caller names has no transformation |  |
| `anim.peg.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `anim.peg.create` | `command.disabled` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `anim.peg.create` | `element.countOutOfRange` | parameter | the count is out of range |  |
| `anim.peg.create` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `anim.peg.create` | `element.nameTooLong` | parameter | the name is too long |  |
| `anim.peg.create` | `element.notCellBased` | parameter | a cell parameter given for an element type without cells |  |
| `anim.peg.create` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist) |  |
| `anim.peg.create` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `anim.reset.apply` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.reset.apply` | `anim.notTransformable` | precheck | the target element has no transformation | refuse: sound-current · pass: element |
| `anim.reset.apply` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.reset.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.reset.apply` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.stretch.apply` | `anim.notFound` | parameter | the node the caller names does not exist |  |
| `anim.stretch.apply` | `anim.notTransformable` | parameter | the node the caller names has no transformation |  |
| `anim.stretch.apply` | `anim.valueOutOfRange` | parameter | a value is out of range (the evaluator's refusal for the node the caller names) |  |
| `anim.stretch.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `anim.stretch.apply` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `anim.view.get` | `anim.notFound` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.get` | `anim.valueOutOfRange` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.get` | `arg.invalid` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.get` | `render.noCamera` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.get` | `render.noScene` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.slot.select` | `anim.notFound` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.slot.select` | `anim.valueOutOfRange` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.slot.select` | `arg.invalid` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.slot.select` | `render.noCamera` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.view.slot.select` | `render.noScene` | unreachable | the view's scale falls back to the default camera's when the Camera chain cannot be built (`camera_view::pixels_per_unit`, `map_or_else`): the chain's refusals never leave it |  |
| `anim.transform.set` | `anim.channelUnsupported` | parameter | the channel the caller names does not apply to the node |  |
| `anim.transform.set` | `anim.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `anim.transform.set` | `anim.frameNotInteger` | parameter | a key frame must be an integer |  |
| `anim.transform.set` | `anim.notFound` | parameter | the node, function or key the caller names does not exist |  |
| `anim.transform.set` | `anim.notTransformable` | precheck | the target element has no transformation | refuse: sound-current · pass: element |
| `anim.transform.set` | `anim.valueOutOfRange` | parameter | a value is out of range |  |
| `anim.transform.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `anim.transform.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `anim.transform.set` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `app.frame.move` | `element.notFound` | unreachable | the drawing step names no element (`drawing_step(.., None, ..)`): the current element or the visible columns, which exist |  |
| `app.frame.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `app.mode.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `app.quit` | `project.none` | unreachable | `resolve_unsaved` returns at once without a project; nothing else reads it |  |
| `cell.clipboard.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.clipboard.apply` | `cell.clipboardEmpty` | precheck | the clipboard holds no cells | refuse: clipboard-empty · pass: clipboard-cells |
| `cell.clipboard.apply` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.clipboard.apply` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.clipboard.apply` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: clipboard-cells+sound-current · pass: clipboard-cells |
| `cell.clipboard.apply` | `cell.typeMismatch` | parameter | the copied cells do not fit the target columns (the copied items) |  |
| `cell.clipboard.apply` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `cell.clipboard.apply` | `command.notImplemented` | unreachable | `paste_elements` pastes an elements clipboard: this is a refusal of another kind's branch of `paste` |  |
| `cell.clipboard.apply` | `drawing.locked` | unreachable | `paste_elements` pastes an elements clipboard: this is a refusal of another kind's branch of `paste` |  |
| `cell.clipboard.apply` | `edit.clipboardEmpty` | unreachable | `paste_elements` runs only when the clipboard holds elements |  |
| `cell.clipboard.apply` | `edit.pasteNotAllowed` | parameter | clipboard content an agent set (`edit.clipboard.set`) naming an element that is not in the project; a copy carries the elements themselves |  |
| `cell.clipboard.apply` | `edit.wrongElementType` | unreachable | `paste_elements` pastes an elements clipboard: this is a refusal of another kind's branch of `paste` |  |
| `cell.clipboard.apply` | `element.notCellBased` | unreachable | `applicable` admits only cell-based kinds before the column lookup, and every cell-based element is a column of its scene (04 §13.20: a peg reports `cell.notApplicable`, E-67) |  |
| `cell.clipboard.apply` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.clipboard.apply` | `anim.notFound` | unreachable | it pastes a cells or elements clipboard only (`clipboard_cells`): the motion point branch of `paste` is not taken |  |
| `cell.clipboard.apply` | `anim.pasteIncompatible` | unreachable | it pastes a cells or elements clipboard only (`clipboard_cells`): the motion point branch of `paste` is not taken |  |
| `cell.clipboard.apply` | `anim.channelUnsupported` | unreachable | the cell clipboard pastes whole elements here, never element properties or a motion point (`edit_ops::paste_elements`) |  |
| `cell.clipboard.apply` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `cell.clipboard.apply` | `doc.readOnlyProperty` | unreachable | the cell clipboard pastes whole elements here, never element properties or a motion point (`edit_ops::paste_elements`) |  |
| `cell.clipboard.apply` | `doc.schemaViolation` | unreachable | the cell clipboard pastes whole elements here, never element properties or a motion point (`edit_ops::paste_elements`) |  |
| `cell.clipboard.apply` | `doc.structuralChange` | unreachable | the cell clipboard pastes whole elements here, never element properties or a motion point (`edit_ops::paste_elements`) |  |
| `cell.blank.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.blank.add` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.blank.add` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.blank.add` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.blank.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.blank.remove` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.blank.remove` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.blank.remove` | `cell.notBlank` | precheck | the cells to remove are not blank | refuse: element · pass: blank-cell |
| `cell.blank.remove` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.columnate.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.columnate.apply` | `cell.drawingNotFound` | parameter | the drawing name the caller gives is not in the column's bank |  |
| `cell.columnate.apply` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.columnate.apply` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.columnate.apply` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: peg-current · pass: element |
| `cell.columnate.apply` | `element.notCellBased` | unreachable | `applicable` admits only element kinds with a drawing bank, before `bank_of_element` |  |
| `cell.columnate.apply` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.cycle.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.cycle.create` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.cycle.create` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.cycle.create` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.drawing.duplicate` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.drawing.duplicate` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.drawing.duplicate` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.drawing.duplicate` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: peg-current · pass: element |
| `cell.drawing.duplicate` | `drawing.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `cell.drawing.duplicate` | `element.notCellBased` | unreachable | `applicable` admits only element kinds with a drawing bank, before `bank_of_element` |  |
| `cell.drawing.duplicate` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.exposure.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.exposure.add` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.exposure.add` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.exposure.add` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: sound-current · pass: element |
| `cell.exposure.add` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.exposure.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.exposure.remove` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.exposure.remove` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.exposure.remove` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: sound-current · pass: element |
| `cell.exposure.remove` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.exposure.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.exposure.set` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.exposure.set` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.exposure.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.fill.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.fill.apply` | `cell.frameBeforeSelection` | precheck | the target frame is before the first target cell | refuse: frame-3 {"toFrame": 2} · pass: frame-3 {"toFrame": 5} |
| `cell.fill.apply` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.fill.apply` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.fill.apply` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: peg-current · pass: element |
| `cell.fill.apply` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.label.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.label.set` | `cell.drawingNotFound` | parameter | the drawing name the caller gives is not in the column's bank |  |
| `cell.label.set` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.label.set` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.label.set` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: peg-current {"step": 1} · pass: element {"step": 1} |
| `cell.label.set` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `cell.label.set` | `element.notCellBased` | unreachable | `applicable` admits only element kinds with a drawing bank, before `bank_of_element` |  |
| `cell.label.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.note.set` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.note.set` | `cell.notApplicable` | parameter | the element the caller names is not of a kind that takes notes |  |
| `cell.note.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.range.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.range.add` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.range.add` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `cell.range.add` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: peg-current · pass: element |
| `cell.range.add` | `cell.notBlank` | unreachable | `sound_shift` reports it only for deleting blank cells (`SoundEdit::RemoveBlank`); insert cells moves a sound column with `SoundEdit::Insert` (E-67) |  |
| `cell.range.add` | `element.notCellBased` | unreachable | `applicable` admits only element kinds with a drawing bank, before `bank_of_element` |  |
| `cell.range.add` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.range.add` | `sound.outOfRange` | unreachable | `split_value` refuses a frame outside the placement; `sound_insert` splits only a placement the insertion falls strictly inside (`start < at ≤ stop`), and a placement pushed past the frame bound is refused by `check_length` (`doc.limitExceeded`) first |  |
| `cell.range.move` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.range.move` | `cell.clipboardEmpty` | parameter | the source cells the caller names hold a drawing without content to move |  |
| `cell.range.move` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.range.move` | `cell.linkNotPossible` | parameter | the columns the caller names cannot be linked |  |
| `cell.range.move` | `cell.noTarget` | parameter | the target the caller names has no scene |  |
| `cell.range.move` | `cell.notApplicable` | parameter | a column the caller names is not of a kind the move edits |  |
| `cell.range.move` | `cell.typeMismatch` | parameter | the copied cells do not fit the target columns (the copied items) |  |
| `cell.range.move` | `drawing.locked` | parameter | a drawing of the columns the caller names is locked |  |
| `cell.range.move` | `element.notCellBased` | parameter | the target the caller names is not an Exposure Sheet column |  |
| `cell.range.move` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.select` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `cell.select` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `cell.select` | `cell.noTarget` | parameter | the elements and frames the caller names select no cell |  |
| `cell.select` | `cell.notApplicable` | parameter | an element the caller names has no cells |  |
| `cell.select` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `cell.select` | `sound.placementNotFound` | parameter | a sound clip extent: no placement of the sound elements the caller names covers the caller's `from` frame |  |
| `colour.current.get` | `colour.notFound` | unreachable | a project always has a visible palette with a style: the last visible palette and a palette's only style are never deleted |  |
| `colour.current.set` | `colour.notFound` | parameter | the colour the caller names is in no palette |  |
| `colour.current.set` | `colour.paletteHidden` | parameter | the colour the caller names is in a hidden internal palette |  |
| `colour.editor.open` | `colour.notFound` | precheck | no colour given and the current palette is empty (or a colour the caller names does not exist) | untestable: the sweep has no state with an empty palette; c71_colour::prechecks builds it and checks the precheck and the handler agree |
| `colour.editor.open` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.fillMapping.get` | `colour.notMappable` | parameter | the object the caller names has no texture mapping |  |
| `colour.fillMapping.get` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `colour.fillMapping.get` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `colour.fillMapping.get` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `colour.fillMapping.get` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.fillMapping.get` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `colour.fillMapping.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.fillMapping.set` | `colour.clipboardEmpty` | precheck | the mapping `clipboard` without a copied mapping | untestable: a copied mapping needs a texture fill in a drawing, which the sweep's states do not build |
| `colour.fillMapping.set` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `colour.fillMapping.set` | `drawing.locked` | precheck | the target drawing is locked | untestable: the command maps a texture fill, which the sweep's states do not build (a stroke refuses `colour.notMappable`) |
| `colour.fillMapping.set` | `drawing.noTarget` | precheck | no current drawing | untestable: the command maps a texture fill, which the sweep's states do not build (a stroke refuses `colour.notMappable`) |
| `colour.fillMapping.set` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `colour.fillMapping.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.fillMapping.set` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | untestable: the command maps a texture fill, which the sweep's states do not build (a stroke refuses `colour.notMappable`) |
| `colour.fillMapping.set` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `colour.fillMapping.set` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `colour.gap.close` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.gap.close` | `colour.noGapFound` | parameter | no stroke ends near both ends of the drag the caller gives |  |
| `colour.gap.close` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `colour.gap.close` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `colour.gap.close` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.gap.close` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `colour.gap.close` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `colour.gap.close` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `colour.gap.close` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `colour.gap.close` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `colour.missing.list` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `colour.paint.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.paint.apply` | `colour.noCurrentColour` | precheck | the project has no colour to paint with | untestable: no implemented command removes palette colours, and a project is created with the default palette |
| `colour.paint.apply` | `colour.noTarget` | parameter | the given targets cover nothing to paint |  |
| `colour.paint.apply` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `colour.paint.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `colour.paint.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `colour.paint.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `colour.paint.apply` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `colour.paint.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.paint.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `colour.paint.apply` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `colour.paint.apply` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `colour.paint.apply` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `colour.paint.apply` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `colour.paint.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.paint.remove` | `colour.noTarget` | parameter | the given targets cover nothing to paint |  |
| `colour.paint.remove` | `colour.notFound` | parameter | the `sceneId` the caller names is no scene of the project (its styles are read: M7 ruling G-27) |  |
| `colour.paint.remove` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `colour.paint.remove` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `colour.paint.remove` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `colour.paint.remove` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `colour.paint.remove` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.paint.remove` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `colour.paint.remove` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `colour.paint.remove` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `colour.paint.remove` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `colour.paint.remove` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `colour.paintUnpainted.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.paintUnpainted.apply` | `colour.noCurrentColour` | precheck | the project has no colour to paint with | untestable: no implemented command removes palette colours, and a project is created with the default palette |
| `colour.paintUnpainted.apply` | `colour.noTarget` | parameter | the given targets cover nothing to paint |  |
| `colour.paintUnpainted.apply` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `colour.paintUnpainted.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `colour.paintUnpainted.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `colour.paintUnpainted.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `colour.paintUnpainted.apply` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `colour.paintUnpainted.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.paintUnpainted.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `colour.paintUnpainted.apply` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `colour.paintUnpainted.apply` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `colour.paintUnpainted.apply` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `colour.paintUnpainted.apply` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `colour.palette.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.palette.create` | `colour.imageLoadFailed` | parameter | a texture image the caller names (or the file holds) cannot be read or decoded |  |
| `colour.palette.create` | `colour.invalidValue` | parameter | a value the caller gives does not suit the swatch kind or passes its bound (SI-251) |  |
| `colour.palette.create` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.palette.create` | `colour.nameExists` | parameter | the name the caller gives is used by another palette, or by another style of the palette |  |
| `colour.palette.delete` | `colour.lastPalette` | precheck | the palette is the last visible one | refuse: no-drawing {"paletteId": "palette:#1", "confirm": true} · pass: drawing {"paletteId": "palette:#1", "confirm": true} |
| `colour.palette.delete` | `colour.needsConfirmation` | parameter | the caller does not pass confirm: true (the structured needs_confirmation answer, 03 §16.1 item 2) |  |
| `colour.palette.delete` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.palette.delete` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.palette.duplicate` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.palette.duplicate` | `colour.invalidValue` | parameter | a value the caller gives does not suit the swatch kind or passes its bound (SI-251) |  |
| `colour.palette.duplicate` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.palette.duplicate` | `colour.nameExists` | parameter | the name the caller gives is used by another palette, or by another style of the palette |  |
| `colour.palette.duplicate` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.palette.duplicate` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.palette.export` | `colour.fileExists` | parameter | the file the caller names exists and overwrite is false |  |
| `colour.palette.export` | `colour.invalidPath` | parameter | the path the caller gives is empty or not a file in an existing folder |  |
| `colour.palette.export` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.palette.export` | `colour.nothingToExport` | parameter | the caller names no palette |  |
| `colour.palette.export` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.palette.export` | `colour.writeFailed` | execution | the file system refuses the write |  |
| `colour.palette.get` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.palette.get` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.palette.import` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.palette.import` | `colour.imageLoadFailed` | parameter | a texture image the caller names (or the file holds) cannot be read or decoded |  |
| `colour.palette.import` | `colour.invalidFile` | parameter | the file the caller names is not a palette file, or is malformed or hostile (ruling G-9) |  |
| `colour.palette.import` | `colour.invalidPath` | parameter | the path the caller gives is empty or not a file in an existing folder |  |
| `colour.palette.import` | `colour.invalidValue` | parameter | a value the caller gives does not suit the swatch kind or passes its bound (SI-251) |  |
| `colour.palette.import` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.palette.import` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.palette.import` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.palette.import` | `colour.unsupportedVersion` | parameter | the file the caller names has a newer format version |  |
| `colour.palette.rename` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.palette.rename` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.palette.rename` | `colour.nameExists` | parameter | the name the caller gives is used by another palette, or by another style of the palette |  |
| `colour.palette.rename` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.palette.rename` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.palette.select` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.palette.select` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.pick` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.pick` | `colour.notFound` | parameter | the `sceneId` the caller names is no scene of the project (its styles are read: M7 ruling G-27) |  |
| `colour.pick` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"point": {"x": 0, "y": 0}, "space": "drawing"} · pass: drawing {"point": {"x": 0, "y": 0}, "space": "drawing"} |
| `colour.pick` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.pick` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `colour.pick` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `colour.pick` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `colour.pick` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `colour.recolour.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.recolour.apply` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `colour.recolour.apply` | `colour.protected` | parameter | the colour the caller names is protected |  |
| `colour.recolour.apply` | `scene.noTarget` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `colour.recovery.run` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `colour.sceneStyles.get` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.sceneStyles.get` | `render.noScene` | unreachable | a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |  |
| `colour.selection.apply` | `colour.noCurrentColour` | precheck | the project has no colour to paint with | untestable: no implemented command removes palette colours, and a project is created with the default palette |
| `colour.selection.apply` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `colour.selection.apply` | `colour.protected` | parameter | the colour the caller names is protected |  |
| `colour.selection.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `colour.selection.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `colour.selection.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `colour.selection.apply` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `colour.selection.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `colour.selection.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `colour.selection.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `colour.selection.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `colour.style.delete` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.style.delete` | `colour.lastStyle` | precheck | the palette's only style | refuse: no-drawing {"paletteId": "palette:#1", "styleId": "palette:#1/style:#1"} · pass: drawing {"paletteId": "palette:#1", "styleId": "palette:#1/style:#1"} |
| `colour.style.delete` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.style.delete` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.style.duplicate` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.style.duplicate` | `colour.invalidValue` | parameter | a value the caller gives does not suit the swatch kind or passes its bound (SI-251) |  |
| `colour.style.duplicate` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.style.duplicate` | `colour.nameExists` | parameter | the name the caller gives is used by another palette, or by another style of the palette |  |
| `colour.style.duplicate` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.style.duplicate` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.style.duplicate` | `render.noScene` | unreachable | a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |  |
| `colour.style.list` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.style.rename` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.style.rename` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.style.rename` | `colour.nameExists` | parameter | the name the caller gives is used by another palette, or by another style of the palette |  |
| `colour.style.rename` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.style.rename` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.style.select` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.style.select` | `render.noScene` | unreachable | a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |  |
| `colour.swatch.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.swatch.create` | `colour.imageLoadFailed` | parameter | a texture image the caller names (or the file holds) cannot be read or decoded |  |
| `colour.swatch.create` | `colour.invalidValue` | parameter | a value the caller gives does not suit the swatch kind or passes its bound (SI-251) |  |
| `colour.swatch.create` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.swatch.create` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.swatch.create` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.swatch.delete` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.swatch.delete` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.swatch.delete` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.swatch.delete` | `colour.protected` | unreachable | colour.swatch.delete takes the refusal: a protected colour keeps its uses, which stay orphaned (SI-061) |  |
| `colour.swatch.delete` | `scene.noTarget` | unreachable | the replacement's scope is the project, never a scene |  |
| `colour.swatch.get` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.swatch.get` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.swatch.list` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.swatch.move` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.swatch.move` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.swatch.move` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.swatch.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.swatch.set` | `colour.imageLoadFailed` | parameter | a texture image the caller names (or the file holds) cannot be read or decoded |  |
| `colour.swatch.set` | `colour.invalidValue` | parameter | a value the caller gives does not suit the swatch kind or passes its bound (SI-251) |  |
| `colour.swatch.set` | `colour.kindChangeNotAllowed` | parameter | the caller asks a texture swatch to become a colour, or the reverse |  |
| `colour.swatch.set` | `colour.nameEmpty` | parameter | the name the caller gives is empty after trimming |  |
| `colour.swatch.set` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.swatch.set` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.tintBlend.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.tintBlend.apply` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.tintBlend.apply` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.tintDialog.open` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.tintDialog.open` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.tintOffset.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `colour.tintOffset.apply` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `colour.tintOffset.apply` | `colour.paletteHidden` | parameter | the palette the caller names is a hidden internal palette |  |
| `colour.usage.list` | `colour.notFound` | parameter | a palette, style or colour the caller names does not exist |  |
| `doc.asset.embed` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `doc.asset.export` | `doc.blobTooLarge` | parameter | the file the caller names is too large |  |
| `doc.asset.export` | `ref.notFound` | parameter | an object the caller names does not exist |  |
| `doc.asset.relink` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `doc.asset.relink` | `asset.relinkFailed` | parameter | the file the caller names cannot be relinked |  |
| `doc.asset.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `doc.asset.remove` | `asset.inUse` | parameter | an asset the caller names is in use |  |
| `doc.asset.remove` | `ref.notFound` | parameter | an object the caller names does not exist |  |
| `doc.repair` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `doc.repair` | `asset.inUse` | parameter | an asset the caller names is in use |  |
| `doc.repair` | `ref.notFound` | parameter | an object the caller names does not exist |  |
| `doc.validate` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.arrange.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.arrange.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.arrange.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.arrange.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.arrange.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.arrange.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.arrange.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.breakApart.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.breakApart.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.breakApart.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.breakApart.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: text-selected |
| `draw.breakApart.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.breakApart.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.centreLine.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.centreLine.apply` | `drawing.centreLineOnFill` | precheck | the selection holds painted zones but no brush strokes | refuse: drawing+painted-zone-selected · pass: drawing-selected |
| `draw.centreLine.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.centreLine.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.centreLine.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.centreLine.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.centreLine.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.centreLine.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.cut.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.cut.apply` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.cut.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing {"rect": {"x": -1000, "y": -1000, "width": 2000, "height": 2000}} · pass: drawing {"rect": {"x": -1000, "y": -1000, "width": 2000, "height": 2000}} |
| `draw.cut.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"rect": {"x": -1000, "y": -1000, "width": 2000, "height": 2000}} · pass: drawing {"rect": {"x": -1000, "y": -1000, "width": 2000, "height": 2000}} |
| `draw.cut.apply` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.cut.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.cut.apply` | `drawing.nothingToDo` | parameter | the region the caller gives cuts nothing |  |
| `draw.cut.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.drawing.get` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.drawing.get` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.drawing.get` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.drawing.get` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.drawing.rename` | `drawing.nameExists` | parameter | the name the caller gives is taken |  |
| `draw.drawing.rename` | `drawing.nameInvalid` | parameter | the name the caller gives is invalid |  |
| `draw.drawing.rename` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.drawing.rename` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.drawing.render` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.drawing.render` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.drawing.render` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.ellipse.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.ellipse.add` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.ellipse.add` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `draw.ellipse.add` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.ellipse.add` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.ellipse.add` | `drawing.noTarget` | precheck | no current drawing | refuse: blank-cell {"createDrawing": false} · pass: blank-cell {} |
| `draw.ellipse.add` | `drawing.notVectorElement` | precheck | the addressed element is not a drawing or annotation element | refuse: peg-current · pass: drawing |
| `draw.ellipse.add` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.ellipse.add` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.ellipse.add` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `draw.envelope.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.envelope.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.envelope.apply` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.envelope.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.envelope.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.envelope.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.envelope.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.envelope.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.envelope.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.erase.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.erase.apply` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.erase.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing {"region": [{"x": -1000, "y": -1000}, {"x": 1000, "y": -1000}, {"x": 1000, "y": 1000}, {"x": -1000, "y": 1000}]} · pass: drawing {"region": [{"x": -1000, "y": -1000}, {"x": 1000, "y": -1000}, {"x": 1000, "y": 1000}, {"x": -1000, "y": 1000}]} |
| `draw.erase.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"region": [{"x": -1000, "y": -1000}, {"x": 1000, "y": -1000}, {"x": 1000, "y": 1000}, {"x": -1000, "y": 1000}]} · pass: drawing {"region": [{"x": -1000, "y": -1000}, {"x": 1000, "y": -1000}, {"x": 1000, "y": 1000}, {"x": -1000, "y": 1000}]} |
| `draw.erase.apply` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.erase.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.erase.apply` | `drawing.nothingToDo` | parameter | the region or path the caller gives erases nothing |  |
| `draw.erase.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.erase.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.erase.apply` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.flatten.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.flatten.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.flatten.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.flatten.apply` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.flatten.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.flatten.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.flatten.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.flatten.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.flip.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.flip.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.flip.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.flip.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.flip.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.flip.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.flip.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.group.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.group.create` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.group.create` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.group.create` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.group.create` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.group.create` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.group.create` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.group.create` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.group.delete` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.group.delete` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.group.delete` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.group.delete` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.group.delete` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.group.delete` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: group-selected |
| `draw.group.delete` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.group.delete` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.line.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.line.add` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.line.add` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `draw.line.add` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.line.add` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing {"from": {"x": 0, "y": 0}, "to": {"x": 50, "y": 50}} · pass: drawing {"from": {"x": 0, "y": 0}, "to": {"x": 50, "y": 50}} |
| `draw.line.add` | `drawing.noTarget` | precheck | no current drawing | refuse: blank-cell {"from": {"x": 0, "y": 0}, "to": {"x": 50, "y": 50}, "createDrawing": false} · pass: blank-cell {"from": {"x": 0, "y": 0}, "to": {"x": 50, "y": 50}} |
| `draw.line.add` | `drawing.notVectorElement` | precheck | the addressed element is not a drawing or annotation element | refuse: peg-current {"from": {"x": 0, "y": 0}, "to": {"x": 50, "y": 50}} · pass: drawing {"from": {"x": 0, "y": 0}, "to": {"x": 50, "y": 50}} |
| `draw.line.add` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing {"to": {"x": 50, "y": 50}, "continuePrevious": true} · pass: drawing {"from": {"x": 0, "y": 0}, "to": {"x": 50, "y": 50}} |
| `draw.line.add` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.line.add` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.line.add` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `draw.linesToBrush.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.linesToBrush.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.linesToBrush.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.linesToBrush.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.linesToBrush.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.linesToBrush.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: line-selected |
| `draw.linesToBrush.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.linesToBrush.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.linesToBrush.apply` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.linesToBrush.apply` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `draw.lock.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.lock.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.object.delete` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.object.delete` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.object.delete` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.object.delete` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.object.delete` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.object.delete` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.object.delete` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.optimize.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.optimize.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.optimize.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.optimize.apply` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.optimize.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.optimize.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.optimize.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.optimize.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.pivot.set` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.pivot.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.pivot.set` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.pivot.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.pivot.set` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.point.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.point.add` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.point.add` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-stroke {"strokeId": "$stroke", "at": {"x": 50, "y": 50}} · pass: stroke {"strokeId": "$stroke", "at": {"x": 50, "y": 50}} |
| `draw.point.add` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"strokeId": "s_local", "at": {"x": 50, "y": 50}} · pass: stroke {"strokeId": "$stroke", "at": {"x": 50, "y": 50}} |
| `draw.point.add` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.point.add` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.point.add` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.point.delete` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.point.delete` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.point.delete` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.point.delete` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: anchors-selected |
| `draw.point.delete` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.point.delete` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.point.move` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.point.move` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.point.move` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.point.move` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: anchors-selected |
| `draw.point.move` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.point.move` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.point.move` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `draw.point.move` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `draw.point.move` | `arg.invalid` | parameter | a parameter value or combination is invalid (scene-space points without a current element, or an element plane edge-on in scene X and Y, SI-146) |  |
| `draw.point.move` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `draw.point.move` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `draw.point.set` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-stroke {"strokeId": "$stroke"} · pass: stroke {"strokeId": "$stroke"} |
| `draw.point.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"strokeId": "s_local"} · pass: stroke {"strokeId": "$stroke"} |
| `draw.point.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.point.set` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.point.set` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.pointSelection.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.pointSelection.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.pointSelection.set` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.polyline.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.polyline.add` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.polyline.add` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `draw.polyline.add` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.polyline.add` | `drawing.noTarget` | precheck | no current drawing | refuse: blank-cell {"createDrawing": false} · pass: blank-cell {} |
| `draw.polyline.add` | `drawing.notVectorElement` | precheck | the addressed element is not a drawing or annotation element | refuse: peg-current · pass: drawing |
| `draw.polyline.add` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.polyline.add` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.polyline.add` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `draw.polyline.add` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `draw.polyline.add` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `draw.polyline.add` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `draw.polyline.add` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `draw.rectangle.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.rectangle.add` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.rectangle.add` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `draw.rectangle.add` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.rectangle.add` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.rectangle.add` | `drawing.noTarget` | precheck | no current drawing | refuse: blank-cell {"createDrawing": false} · pass: blank-cell {} |
| `draw.rectangle.add` | `drawing.notVectorElement` | precheck | the addressed element is not a drawing or annotation element | refuse: peg-current · pass: drawing |
| `draw.rectangle.add` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.rectangle.add` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.rectangle.add` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `draw.repositionAll.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.repositionAll.apply` | `drawing.invalidGeometry` | parameter | the caller's geometry is degenerate or out of range |  |
| `draw.repositionAll.apply` | `drawing.noTarget` | precheck | no current drawing | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `draw.repositionAll.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.repositionAll.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: empty-drawing-element · pass: drawing |
| `draw.rotate.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.rotate.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.rotate.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.rotate.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.rotate.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.rotate.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.rotate.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.selection.get` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.selection.get` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.segment.move` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.segment.move` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-stroke {"strokeId": "$stroke"} · pass: stroke {"strokeId": "$stroke"} |
| `draw.segment.move` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"strokeId": "s_local"} · pass: stroke {"strokeId": "$stroke"} |
| `draw.segment.move` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.segment.move` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.segment.move` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.selection.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.selection.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"by": "all"} · pass: drawing {"by": "all"} |
| `draw.selection.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.selection.set` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.selection.set` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `draw.selection.set` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `draw.selection.set` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `draw.selection.set` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `draw.smooth.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.smooth.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.smooth.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.smooth.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.smooth.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.smooth.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.smooth.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.smooth.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.stroke.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.stroke.add` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.stroke.add` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `draw.stroke.add` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing {"points": [{"x": 0, "y": 0}, {"x": 100, "y": 100}]} · pass: drawing {"points": [{"x": 0, "y": 0}, {"x": 100, "y": 100}]} |
| `draw.stroke.add` | `drawing.noTarget` | precheck | no current drawing | refuse: blank-cell {"points": [{"x": 0, "y": 0}, {"x": 100, "y": 100}], "createDrawing": false} · pass: blank-cell {"points": [{"x": 0, "y": 0}, {"x": 100, "y": 100}]} |
| `draw.stroke.add` | `drawing.notVectorElement` | precheck | the addressed element is not a drawing or annotation element | refuse: peg-current {"points": [{"x": 0, "y": 0}, {"x": 100, "y": 100}]} · pass: drawing {"points": [{"x": 0, "y": 0}, {"x": 100, "y": 100}]} |
| `draw.stroke.add` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.stroke.add` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.stroke.add` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `draw.stroke.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.stroke.set` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.stroke.set` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-stroke {"strokeId": "$stroke", "thickness": 3} · pass: stroke {"strokeId": "$stroke", "thickness": 3} |
| `draw.stroke.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"strokeId": "s_local", "thickness": 3} · pass: stroke {"strokeId": "$stroke", "thickness": 3} |
| `draw.stroke.set` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.stroke.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.stroke.set` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.stroke.set` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.stroke.set` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `draw.stroke.set` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `draw.text.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.text.add` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `draw.text.add` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.text.add` | `drawing.noTarget` | precheck | no current drawing | refuse: blank-cell {"createDrawing": false} · pass: blank-cell {} |
| `draw.text.add` | `drawing.notVectorElement` | precheck | the addressed element is not a drawing or annotation element | refuse: peg-current · pass: drawing |
| `draw.text.add` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.text.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.text.set` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.text.set` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-text {"textId": "$text", "text": "B"} · pass: text {"textId": "$text", "text": "B"} |
| `draw.text.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"textId": "n_local", "text": "B"} · pass: text {"textId": "$text", "text": "B"} |
| `draw.text.set` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.text.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.text.set` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.text.set` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.textFormat.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.textFormat.set` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `draw.textFormat.set` | `colour.notFound` | parameter | a colour the caller names is not in any palette |  |
| `draw.textFormat.set` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-text {"textId": "$text", "start": 0, "size": 20} · pass: text {"textId": "$text", "start": 0, "size": 20} |
| `draw.textFormat.set` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing {"textId": "n_local", "start": 0, "size": 20} · pass: text {"textId": "$text", "start": 0, "size": 20} |
| `draw.textFormat.set` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `draw.textFormat.set` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.textFormat.set` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.textFormat.set` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.transform.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.transform.apply` | `colour.staleZoneId` | parameter | a zone ID the caller names no longer exists |  |
| `draw.transform.apply` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `draw.transform.apply` | `drawing.noTarget` | precheck | no current drawing | refuse: no-drawing · pass: drawing |
| `draw.transform.apply` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.transform.apply` | `drawing.nothingToDo` | precheck | nothing selected in the drawing | refuse: drawing · pass: drawing-selected |
| `draw.transform.apply` | `drawing.objectNotFound` | parameter | an object ID the caller names is not in the drawing (selections are repaired to existing objects) |  |
| `draw.transform.apply` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.vectorize.preview` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.vectorize.preview` | `vectorize.thresholdOutOfRange` | parameter | the threshold is out of range |  |
| `draw.vectorize.preview` | `vectorize.unsupportedFile` | parameter | the file the caller names is not a supported bitmap |  |
| `draw.vectorize.run` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `draw.vectorize.run` | `drawing.locked` | execution | refused by the job when it commits, after the call returned its job (`commit_image`) |  |
| `draw.vectorize.run` | `drawing.noTarget` | execution | refused by the job when it commits, after the call returned its job (`commit_image`) |  |
| `draw.vectorize.run` | `drawing.notVectorElement` | parameter | the element the caller names is not a drawing or annotation element |  |
| `draw.vectorize.run` | `drawing.nothingToDo` | parameter | the given files or image element yield no paths |  |
| `draw.vectorize.run` | `drawing.staleRevision` | parameter | the caller's `expectRev` is older than the drawing |  |
| `draw.vectorize.run` | `vectorize.thresholdOutOfRange` | parameter | the threshold is out of range |  |
| `draw.vectorize.run` | `vectorize.unsupportedFile` | parameter | the file the caller names is not a supported bitmap |  |
| `draw.vectorize.run` | `anim.notFound` | unreachable | the function editor follows the result through `function_editor::keys_at`, which drops the refusal (`let Ok(data) = … else`) |  |
| `drawAid.background.set` | `arg.invalid` | parameter | the colour the caller gives is not `#RRGGBB` or `#RRGGBBAA` |  |
| `drawAid.onionSkin.set` | `tool.valueOutOfRange` | parameter | an onion-skin count the caller gives is outside 0-3 |  |
| `drawAid.onionSkinStyle.set` | `arg.invalid` | parameter | a colour the caller gives is not `#RRGGBB` or `#RRGGBBAA` |  |
| `edit.copy` | `command.disabled` | precheck | nothing selected, or no current scene | refuse: element · pass: element-selected |
| `edit.copy` | `edit.clipboardInvalid` | execution | a consistency check of content copied from a valid document |  |
| `edit.copy` | `edit.wrongElementType` | precheck | a picked cell belongs to an element without exposure: a sound column's frames, which `sound.range.select` and a click on a Timeline clip select, have no clipboard (M8 C8.1b: Delete empties them); a cell of another element the caller names in `objectIds` (the selection setter refuses those) | refuse: sound-cells-selected {"context": "xsheet"} · pass: cell-selected {"context": "xsheet"} |
| `edit.copy` | `anim.notFound` | unreachable | the motion point is resolved before it is copied (`pick`), so `point_item` finds it |  |
| `edit.cut` | `arg.invalid` | unreachable | handing a deleted bone's surviving chains up moves them within their own skeleton (ruling F-118 item 2): one scene, never another |  |
| `edit.cut` | `anim.frameInvalid` | unreachable | a deleted skeleton's skin elements that stay move out keeping their world placement at the current frame (ruling F-130 item 8), which is always within 1-100000 |  |
| `edit.cut` | `anim.hierarchyCycle` | unreachable | handing a deleted bone's surviving chains up moves them to their nearest surviving ancestor bone or the bone group (ruling F-118 item 2): an ancestor of the deleted bone, never one of the moved chain's own descendants |  |
| `edit.cut` | `anim.lastCamera` | precheck | the scene's only camera would go | refuse: camera-selected · pass: element-selected |
| `edit.cut` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `edit.cut` | `command.disabled` | precheck | nothing selected, or no current scene | refuse: element · pass: element-selected |
| `edit.cut` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing-selected {"context": "drawing"} · pass: drawing-selected {"context": "drawing"} |
| `edit.cut` | `edit.clipboardInvalid` | execution | a consistency check of content copied from a valid document |  |
| `edit.cut` | `edit.wrongElementType` | precheck | a picked cell belongs to an element without exposure: a sound column's frames, which `sound.range.select` and a click on a Timeline clip select, have no clipboard (M8 C8.1b: Delete empties them); a cell of another element the caller names in `objectIds` (the selection setter refuses those) | refuse: sound-cells-selected {"context": "xsheet"} · pass: cell-selected {"context": "xsheet"} |
| `edit.cut` | `element.locked` | precheck | a selected element is locked | refuse: locked-element-selected · pass: element-selected |
| `edit.cut` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `edit.cut` | `anim.notFound` | unreachable | the motion point is resolved before it is copied (`pick`), so `point_item` finds it |  |
| `edit.cut` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `edit.cut` | `sound.outOfRange` | unreachable | Cut refuses a sound column's cells before anything is deleted (no sound clipboard: `pick`), so the emptying of sound frames never runs |  |
| `edit.cut` | `sound.overlap` | unreachable | Cut refuses a sound column's cells before anything is deleted (no sound clipboard: `pick`), so the emptying of sound frames never runs |  |
| `edit.cutSpecial` | `arg.invalid` | unreachable | handing a deleted bone's surviving chains up moves them within their own skeleton (ruling F-118 item 2): one scene, never another |  |
| `edit.cutSpecial` | `anim.frameInvalid` | unreachable | a deleted skeleton's skin elements that stay move out keeping their world placement at the current frame (ruling F-130 item 8), which is always within 1-100000 |  |
| `edit.cutSpecial` | `anim.hierarchyCycle` | unreachable | handing a deleted bone's surviving chains up moves them to their nearest surviving ancestor bone or the bone group (ruling F-118 item 2): an ancestor of the deleted bone, never one of the moved chain's own descendants |  |
| `edit.cutSpecial` | `anim.lastCamera` | precheck | the scene's only camera would go | refuse: camera-selected · pass: element-selected |
| `edit.cutSpecial` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `edit.cutSpecial` | `command.disabled` | precheck | nothing selected, or no current scene; an agent's call in the staging context (rulings F-88, F-100: `reason: "useChannelCut"`, the user's origin unchanged; both origins in `c62b_cut_special_origin`) | refuse: element · pass: element-selected |
| `edit.cutSpecial` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing-selected {"context": "drawing"} · pass: drawing-selected {"context": "drawing"} |
| `edit.cutSpecial` | `edit.clipboardInvalid` | execution | a consistency check of content copied from a valid document |  |
| `edit.cutSpecial` | `edit.wrongElementType` | precheck | a picked cell belongs to an element without exposure: a sound column's frames, which `sound.range.select` and a click on a Timeline clip select, have no clipboard (M8 C8.1b: Delete empties them); a cell of another element the caller names in `objectIds` (the selection setter refuses those) | refuse: sound-cells-selected {"context": "xsheet"} · pass: cell-selected {"context": "xsheet"} |
| `edit.cutSpecial` | `element.locked` | precheck | a selected element is locked | refuse: locked-element-selected · pass: element-selected |
| `edit.cutSpecial` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `edit.cutSpecial` | `anim.notFound` | unreachable | the motion point is resolved before it is copied (`pick`), so `point_item` finds it |  |
| `edit.cutSpecial` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `edit.cutSpecial` | `arg.unknown` | parameter | the options the caller gives hold a member the operation does not have |  |
| `edit.cutSpecial` | `sound.outOfRange` | unreachable | Cut refuses a sound column's cells before anything is deleted (no sound clipboard: `pick`), so the emptying of sound frames never runs |  |
| `edit.cutSpecial` | `sound.overlap` | unreachable | Cut refuses a sound column's cells before anything is deleted (no sound clipboard: `pick`), so the emptying of sound frames never runs |  |
| `edit.delete` | `arg.invalid` | unreachable | handing a deleted bone's surviving chains up moves them within their own skeleton (ruling F-118 item 2): one scene, never another |  |
| `edit.delete` | `anim.notFound` | unreachable | handing a deleted bone's chains up reads its skeleton's bone group, which every skeleton holds (05 §13.1, the document rule of ruling F-118 item 1) |  |
| `edit.delete` | `anim.frameInvalid` | unreachable | a deleted skeleton's skin elements that stay move out keeping their world placement at the current frame (ruling F-130 item 8), which is always within 1-100000 |  |
| `edit.delete` | `anim.hierarchyCycle` | unreachable | handing a deleted bone's surviving chains up moves them to their nearest surviving ancestor bone or the bone group (ruling F-118 item 2): an ancestor of the deleted bone, never one of the moved chain's own descendants |  |
| `edit.delete` | `anim.lastCamera` | precheck | the scene's only camera would go | refuse: camera-selected · pass: element-selected |
| `edit.delete` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `edit.delete` | `command.disabled` | precheck | nothing selected, or no current scene | refuse: element · pass: element-selected |
| `edit.delete` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing-selected {"context": "drawing"} · pass: drawing-selected {"context": "drawing"} |
| `edit.delete` | `edit.wrongElementType` | parameter | a cell the caller names in `objectIds` belongs to an element without exposure that is not a sound element (a sound column's frames are emptied, M8 C8.1b); the selection setter refuses such cells (`ref.wrongType`) and an element's type never changes, so the selection cannot hold one |  |
| `edit.delete` | `element.locked` | precheck | a selected element is locked | refuse: locked-element-selected · pass: element-selected |
| `edit.delete` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `edit.delete` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `edit.delete` | `sound.outOfRange` | unreachable | a sound column's frames are emptied in runs of selected cells, each frame within 1-100000 and each run's end at or after its start |  |
| `edit.delete` | `sound.overlap` | unreachable | emptying frames shortens or removes placements and Delete closes no gap, so none meet |  |
| `edit.history.move` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `edit.paste` | `cell.clipboardEmpty` | parameter | clipboard content an agent set (`edit.clipboard.set`) without a copied drawing; a copy always carries its drawings |  |
| `edit.paste` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `edit.paste` | `cell.typeMismatch` | parameter | the copied cells do not fit the target columns (the copied items) |  |
| `edit.paste` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `edit.paste` | `command.notImplemented` | precheck | an image on the clipboard | untestable: an image clipboard comes from the system clipboard, which no command fills (image import: M10) |
| `edit.paste` | `drawing.locked` | precheck | the target drawing is locked | refuse: clipboard-objects+locked-drawing {"context": "drawing"} · pass: clipboard-objects {"context": "drawing"} |
| `edit.paste` | `edit.clipboardEmpty` | precheck | the clipboard is empty | refuse: clipboard-empty {"context": "xsheet"} · pass: clipboard-cells {"context": "xsheet"} |
| `edit.paste` | `edit.pasteNotAllowed` | precheck | the clipboard's kind does not paste here | refuse: clipboard-cells · pass: clipboard-cells {"context": "xsheet"} |
| `edit.paste` | `edit.wrongElementType` | precheck | the target or a selected element has no exposure | refuse: clipboard-cells+peg-current {"context": "xsheet"} · pass: clipboard-cells {"context": "xsheet"} |
| `edit.paste` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `edit.paste` | `anim.notFound` | unreachable | the targets are resolved and filtered to motion points before the paste (`resolve_objects`) |  |
| `edit.paste` | `anim.pasteIncompatible` | unreachable | the motion point branch runs on a motion point clipboard, onto targets filtered to motion points |  |
| `edit.paste` | `anim.channelUnsupported` | unreachable | a motion point is pasted with the properties its target's node has, and only those (`anim_clipboard::paste_point`) |  |
| `edit.paste` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `edit.paste` | `doc.readOnlyProperty` | parameter | the element properties an agent put on the clipboard (`edit.clipboard.set`) name a member that cannot be set this way; no copy makes them |  |
| `edit.paste` | `doc.schemaViolation` | parameter | the element properties an agent put on the clipboard (`edit.clipboard.set`) name a member that cannot be set this way; no copy makes them |  |
| `edit.paste` | `doc.structuralChange` | parameter | the element properties an agent put on the clipboard (`edit.clipboard.set`) name a member that cannot be set this way; no copy makes them |  |
| `edit.paste` | `arg.invalid` | parameter | the copied keys hold a fraction and the function pasted into takes whole numbers (06 §3.2) |  |
| `edit.pasteAsNewElement` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `edit.pasteAsNewElement` | `edit.clipboardEmpty` | precheck | the clipboard is empty | refuse: clipboard-empty · pass: clipboard-cells |
| `edit.pasteAsNewElement` | `edit.pasteNotAllowed` | precheck | the clipboard's kind does not paste here | refuse: clipboard-elements · pass: clipboard-cells |
| `edit.pasteSpecial` | `cell.clipboardEmpty` | parameter | clipboard content an agent set (`edit.clipboard.set`) without a copied drawing; a copy always carries its drawings |  |
| `edit.pasteSpecial` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `edit.pasteSpecial` | `cell.typeMismatch` | parameter | the copied cells do not fit the target columns (the copied items) |  |
| `edit.pasteSpecial` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `edit.pasteSpecial` | `command.notImplemented` | precheck | an image on the clipboard | untestable: an image clipboard comes from the system clipboard, which no command fills (image import: M10) |
| `edit.pasteSpecial` | `drawing.locked` | precheck | the target drawing is locked | refuse: clipboard-objects+locked-drawing {"context": "drawing"} · pass: clipboard-objects {"context": "drawing"} |
| `edit.pasteSpecial` | `edit.clipboardEmpty` | precheck | the clipboard is empty | refuse: clipboard-empty {"context": "xsheet"} · pass: clipboard-cells {"context": "xsheet"} |
| `edit.pasteSpecial` | `edit.noPreviousPasteSpecial` | precheck | no earlier paste special in the session | refuse: clipboard-cells {"context": "xsheet", "useLast": true} · pass: clipboard-cells {"context": "xsheet"} |
| `edit.pasteSpecial` | `edit.pasteNotAllowed` | precheck | the clipboard's kind does not paste here | refuse: clipboard-cells · pass: clipboard-cells {"context": "xsheet"} |
| `edit.pasteSpecial` | `edit.wrongElementType` | precheck | the target or a selected element has no exposure | refuse: clipboard-cells+peg-current {"context": "xsheet"} · pass: clipboard-cells {"context": "xsheet"} |
| `edit.pasteSpecial` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `edit.pasteSpecial` | `anim.notFound` | unreachable | the targets are resolved and filtered to motion points before the paste (`resolve_objects`) |  |
| `edit.pasteSpecial` | `anim.pasteIncompatible` | unreachable | the motion point branch runs on a motion point clipboard, onto targets filtered to motion points |  |
| `edit.pasteSpecial` | `anim.channelUnsupported` | unreachable | a motion point is pasted with the properties its target's node has, and only those (`anim_clipboard::paste_point`) |  |
| `edit.pasteSpecial` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `edit.pasteSpecial` | `arg.invalid` | parameter | an option the caller gives has a wrong type or value |  |
| `edit.pasteSpecial` | `arg.unknown` | parameter | the options the caller gives hold a member the operation does not have |  |
| `edit.pasteSpecial` | `doc.readOnlyProperty` | parameter | the element properties an agent put on the clipboard (`edit.clipboard.set`) name a member that cannot be set this way; no copy makes them |  |
| `edit.pasteSpecial` | `doc.schemaViolation` | parameter | the element properties an agent put on the clipboard (`edit.clipboard.set`) name a member that cannot be set this way; no copy makes them |  |
| `edit.pasteSpecial` | `doc.structuralChange` | parameter | the element properties an agent put on the clipboard (`edit.clipboard.set`) name a member that cannot be set this way; no copy makes them |  |
| `edit.undo` | `undo.notTop` | parameter | the step the caller names (`ifTop`) is not the most recent one |  |
| `element.annotation.set` | `element.notDrawing` | parameter | the element the caller names is not a drawing element |  |
| `element.annotation.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.childExposure.apply` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `element.childExposure.apply` | `cell.notApplicable` | parameter | the element the caller names is not a peg |  |
| `element.childExposure.apply` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.clone` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `element.clone` | `element.notCloneable` | parameter | the element the caller names cannot be cloned |  |
| `element.clone` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.collapsed.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.colour.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.colour.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.create` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `element.create` | `element.countOutOfRange` | parameter | the count is out of range |  |
| `element.create` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `element.create` | `element.nameTooLong` | parameter | the name is too long |  |
| `element.create` | `element.notCellBased` | parameter | a cell parameter given for an element type without cells |  |
| `element.create` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.create` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `element.current.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.delete` | `anim.frameInvalid` | unreachable | a deleted skeleton's skin elements that stay move out keeping their world placement at the current frame (ruling F-130 item 8), which is always within 1-100000 |  |
| `element.delete` | `anim.hierarchyCycle` | unreachable | handing a deleted bone's surviving chains up moves them to their nearest surviving ancestor bone or the bone group (ruling F-118 item 2): an ancestor of the deleted bone, never one of the moved chain's own descendants |  |
| `element.delete` | `anim.lastCamera` | precheck | the scene's only camera would go | refuse: camera-selected · pass: element-selected |
| `element.delete` | `anim.notFound` | unreachable | handing a deleted bone's chains up reads its skeleton's bone group, which every skeleton holds (05 §13.1, the document rule of ruling F-118 item 1) |  |
| `element.delete` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.delete` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.drawing.delete` | `drawing.inUse` | parameter | a drawing the caller names is exposed in a cell |  |
| `element.drawing.delete` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `element.drawing.delete` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.drawing.list` | `arg.invalid` | parameter | the thumbnail size the caller gives is out of the render's range |  |
| `element.drawing.list` | `drawing.noTarget` | unreachable | a thumbnail renders its drawing by `drawingId`, so the render never looks the target up from the context |  |
| `element.drawing.list` | `drawing.notVectorElement` | unreachable | a thumbnail renders its drawing by `drawingId`, so the render never resolves an element |  |
| `element.drawing.list` | `element.notCellBased` | parameter | the element the caller names has no drawing bank |  |
| `element.drawing.list` | `element.notFound` | parameter | an element the caller names does not exist |  |
| `element.drawing.duplicate` | `drawing.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `element.drawing.duplicate` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `element.drawing.rename` | `drawing.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `element.drawing.rename` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `element.drawingContent.delete` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | refuse: blank-cell · pass: element |
| `element.drawingContent.delete` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits (the current cell of a peg, image, media or sound element, E-67) | refuse: peg-current · pass: element |
| `element.drawingContent.delete` | `drawing.locked` | precheck | the target drawing is locked | refuse: locked-drawing · pass: drawing |
| `element.drawingContent.delete` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `element.drawingContent.delete` | `element.notFound` | unreachable | `bank_users` lists existing elements |  |
| `element.drawingLock.set` | `cell.noTarget` | precheck | no cell selection and no current element (or a blank current cell) | refuse: blank-cell · pass: element |
| `element.drawingLock.set` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits (the current cell of a peg, image, media or sound element, E-67) | refuse: peg-current · pass: element |
| `element.drawingLock.set` | `drawing.notFound` | parameter | a drawing the caller names does not exist (the current drawing always exists: the context is repaired) |  |
| `element.drawingLock.set` | `element.notFound` | unreachable | `bank_users` lists existing elements |  |
| `element.duplicate` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.duplicate` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.hierarchy.select` | `command.disabled` | parameter | the relative the caller asks for does not exist (a root has no parent) |  |
| `element.hierarchy.select` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.lock.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.lock.set` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `element.lock.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.mediaLength.set` | `cell.notApplicable` | parameter | the element the caller names is not a media element |  |
| `element.mediaLength.set` | `command.disabled` | deferred M8 C8.3 | without `length`, the natural length is the linked source's, read by the media decoder of M8 C8.3 |  |
| `element.mediaLength.set` | `drawing.fileMissing` | parameter | the media file of the element the caller names is missing |  |
| `element.mediaLength.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.note.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.order.move` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.order.move` | `element.notCellBased` | precheck | the target element has no cells | refuse: peg-current {"order": "xsheet", "to": "front"} · pass: element {"order": "xsheet", "to": "front"} |
| `element.order.move` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.order.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.order.set` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `element.order.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.parent.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.parent.remove` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.parent.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.parent.set` | `element.hierarchyCycle` | parameter | the parent the caller names would make a cycle |  |
| `element.parent.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.parent.set` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `element.parentPeg.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.parentPeg.create` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `element.parentPeg.create` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.properties.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.rename` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `element.rename` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.select` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `element.solo.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.timing.set` | `anim.notFound` | unreachable | `data_of` reads targets `targets` resolved (they exist) |  |
| `element.timing.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.timing.set` | `cell.frameOutOfRange` | parameter | a frame value is outside 1-100000 |  |
| `element.timing.set` | `cell.notApplicable` | precheck | the target element is not of a kind the command edits | refuse: element · pass: peg-current |
| `element.timing.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `element.timing.set` | `element.notLoopable` | parameter | a loop given for an element that cannot loop |  |
| `element.timing.set` | `fx.valueBelowMinimum` | parameter | the duration the caller gives leaves the particle effect's last block without a frame |  |
| `element.visibility.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `element.visibility.set` | `command.disabled` | precheck | nothing selected, or no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `element.visibility.set` | `element.notCellBased` | precheck | the target element has no cells | refuse: peg-current {"scope": "xsheet", "visible": false} · pass: element {"scope": "xsheet", "visible": false} |
| `element.visibility.set` | `element.notFound` | precheck | no element given, selected or current | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `job.cancel` | `job.notFound` | parameter | the job the caller names does not exist |  |
| `keymap.export` | `fs.exists` | parameter | the file the caller names exists |  |
| `keymap.import` | `fs.notFound` | parameter | the file the caller names does not exist |  |
| `keymap.import` | `keymap.invalidFile` | parameter | the file the caller names is not a keymap |  |
| `keymap.import` | `arg.invalid` | parameter | a binding in the file gives its command parameters that do not fit it |  |
| `keymap.reset` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `keymap.reset` | `arg.invalid` | parameter | the fixed parameters the caller gives do not fit the command |  |
| `lipsync.apply` | `arg.invalid` | parameter | neither a sound element nor a placement, a frame before 1 or an end before the start |  |
| `lipsync.apply` | `drawing.notFound` | parameter | a mapping value the caller gives names no drawing of the mouth element (SI-291) |  |
| `lipsync.apply` | `element.notCellBased` | unreachable | the mouth element is checked to be a drawing element first (`mouth_element`), and every drawing element has a bank |  |
| `lipsync.apply` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `lipsync.apply` | `lipsync.conflict` | precheck | `failIfOccupied` meets occupied cells in the span (the precheck runs the handler's plan, `prepare_apply`) | refuse: element {"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "overwrite": "failIfOccupied"} · pass: dialogue-late {"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "overwrite": "failIfOccupied"} |
| `lipsync.apply` | `lipsync.noDrawingElement` | parameter | the element the caller names is not a drawing element, in a scene without one |  |
| `lipsync.apply` | `lipsync.noTrack` | precheck | the placements have no lip-sync track (detection is M8 C8.2c) | refuse: no-track {"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "overwrite": "replace"} · pass: element {"soundElementId": "scene:\"Intro\"/element:\"Dialogue\"", "drawingElementId": "scene:\"Intro\"/element:\"Bob\"", "overwrite": "replace"} |
| `lipsync.apply` | `lipsync.notDrawingElement` | parameter | the element the caller names is not a drawing element of the sound's scene |  |
| `lipsync.apply` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `lipsync.apply` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `lipsync.mapping.get` | `element.notCellBased` | unreachable | the mouth element is checked to be a drawing element first (`mouth_element`), and every drawing element has a bank |  |
| `lipsync.mapping.get` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `lipsync.mapping.get` | `lipsync.noDrawingElement` | parameter | the element the caller names is not a drawing element, in a scene without one |  |
| `lipsync.mapping.get` | `lipsync.notDrawingElement` | parameter | the element the caller names is not a drawing element of the sound's scene |  |
| `lipsync.mapping.get` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `lipsync.mapping.mouth.set` | `arg.invalid` | parameter | both a drawing and a step, or neither |  |
| `lipsync.mapping.mouth.set` | `drawing.notFound` | parameter | the drawing the caller names is not one of the mouth element (SI-291) |  |
| `lipsync.mapping.mouth.set` | `element.notCellBased` | unreachable | the mouth element is checked to be a drawing element first (`mouth_element`), and every drawing element has a bank |  |
| `lipsync.mapping.mouth.set` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `lipsync.mapping.mouth.set` | `lipsync.noDrawingElement` | parameter | the element the caller names is not a drawing element, in a scene without one |  |
| `lipsync.mapping.mouth.set` | `lipsync.notDrawingElement` | parameter | the element the caller names is not a drawing element of the sound's scene |  |
| `lipsync.mapping.mouth.set` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `lipsync.mapping.set` | `drawing.notFound` | parameter | a mapping value the caller gives names no drawing of the mouth element (SI-291) |  |
| `lipsync.mapping.set` | `element.notCellBased` | unreachable | the mouth element is checked to be a drawing element first (`mouth_element`), and every drawing element has a bank |  |
| `lipsync.mapping.set` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `lipsync.mapping.set` | `lipsync.noDrawingElement` | parameter | the element the caller names is not a drawing element, in a scene without one |  |
| `lipsync.mapping.set` | `lipsync.notDrawingElement` | parameter | the element the caller names is not a drawing element of the sound's scene |  |
| `lipsync.mapping.set` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `lipsync.mouth.set` | `arg.invalid` | parameter | a frame before 1 or an end before the start |  |
| `lipsync.mouth.set` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound {"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "startFrame": 1, "mouth": "A"} · pass: element {"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "startFrame": 1, "mouth": "A"} |
| `lipsync.mouth.set` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `lipsync.mouth.set` | `lipsync.noTrack` | precheck | no placement with a track covers the frames (07 §7.3: disabled there) | refuse: no-track {"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "startFrame": 1, "mouth": "A"} · pass: element {"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "startFrame": 1, "mouth": "A"} |
| `lipsync.mouth.set` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `lipsync.mouth.set` | `sound.outOfRange` | unreachable | track edits change no timing: the list is settled as read (`Placements::settle` refuses only a list that grew, and stored placements are validated sorted and non-overlapping, 10 §4.14) |  |
| `lipsync.mouth.set` | `sound.overlap` | unreachable | track edits change no timing: the list is settled as read (`Placements::settle` refuses only a list that grew, and stored placements are validated sorted and non-overlapping, 10 §4.14) |  |
| `lipsync.track.clear` | `arg.invalid` | precheck | neither a placement nor a sound element given, and no sound element current | refuse: element {} · pass: sound-current {} |
| `lipsync.track.clear` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound {"elementId": "scene:\"Intro\"/element:\"Dialogue\""} · pass: element {"elementId": "scene:\"Intro\"/element:\"Dialogue\""} |
| `lipsync.track.clear` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `lipsync.track.clear` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `lipsync.track.clear` | `sound.outOfRange` | unreachable | track edits change no timing: the list is settled as read (`Placements::settle` refuses only a list that grew, and stored placements are validated sorted and non-overlapping, 10 §4.14) |  |
| `lipsync.track.clear` | `sound.overlap` | unreachable | track edits change no timing: the list is settled as read (`Placements::settle` refuses only a list that grew, and stored placements are validated sorted and non-overlapping, 10 §4.14) |  |
| `lipsync.track.clear` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `playback.rate.set` | `arg.invalid` | parameter | a rate outside 1-120 frames per second |  |
| `playback.start` | `arg.invalid` | parameter | a `sceneId` other than the current scene |  |
| `playback.state.get` | `command.disabled` | unreachable | the range read without a current scene is caught (`match current(cx)`: the range is `null`) |  |
| `prefs.reset` | `arg.missing` | parameter | a parameter the call needs is missing |  |
| `prefs.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `prefs.set` | `arg.unknown` | parameter | the options the caller gives hold a member the operation does not have |  |
| `project.backup.list` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `project.backup.list` | `project.none` | precheck | no project is open | refuse: no-project · pass: drawing |
| `project.backup.open` | `project.backupNotFound` | parameter | the backup the caller names does not exist |  |
| `project.backup.open` | `project.none` | unreachable | `resolve_unsaved` returns at once without a project; nothing else reads it |  |
| `project.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `project.create` | `name.empty` | parameter | the name the caller gives is empty |  |
| `project.create` | `name.invalidCharacter` | parameter | the name the caller gives has an invalid character |  |
| `project.create` | `name.tooLong` | parameter | the name the caller gives is too long |  |
| `project.create` | `project.none` | unreachable | `resolve_unsaved` returns at once without a project; nothing else reads it |  |
| `project.open` | `project.none` | unreachable | `resolve_unsaved` returns at once without a project; nothing else reads it |  |
| `project.open` | `anim.notFound` | unreachable | the function editor's selection follow (settling) reads the shown node's timing and keys and swallows their refusals (`selected_key_frames` answers no frames) |  |
| `project.recent.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `project.recovery.delete` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `project.recovery.delete` | `project.recoveryInUse` | parameter | the recovery entry the caller names belongs to a running engine |  |
| `project.recovery.delete` | `project.recoveryNotFound` | parameter | the recovery entry the caller names does not exist |  |
| `project.recovery.open` | `project.none` | unreachable | `resolve_unsaved` returns at once without a project; nothing else reads it |  |
| `project.recovery.open` | `project.recoveryInUse` | parameter | the recovery entry the caller names belongs to a running engine |  |
| `project.recovery.open` | `project.recoveryNotFound` | parameter | the recovery entry the caller names does not exist |  |
| `project.recovery.open` | `anim.notFound` | unreachable | the function editor's selection follow (settling) reads the shown node's timing and keys and swallows their refusals (`selected_key_frames` answers no frames) |  |
| `project.saveAs` | `project.pathInsideProject` | parameter | the path the caller gives is inside the project |  |
| `render.frame.run` | `anim.valueOutOfRange` | unreachable | the only site on the Top and Side views' path is the overlay's nudge vector, which drops its refusals (`if let (Ok(r), Ok(u))`) |  |
| `render.frame.run` | `anim.pegOnlyNoPeg` | unreachable | the only site on the scene views' path is the furniture's selection (`scene_gesture::selected`), which leaves out the elements peg-only mode refuses (`if let Ok(t) = resolver.resolve(..)`) |  |
| `render.frame.run` | `inspect.behindCamera` | unreachable | the Top and Side views' composition never projects through a camera; `camera_view::behind` is on the Camera view's paths, which a Top or Side render does not take |  |
| `render.frame.run` | `anim.notFound` | parameter | the camera the caller names does not exist |  |
| `render.frame.run` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `render.frame.run` | `drawing.noTarget` | precheck | `composition: "activeView"` with the Drawing view active and no current drawing | refuse: no-drawing+drawing-view {"composition": "activeView"} · pass: drawing+drawing-view {"composition": "activeView"} |
| `render.frame.run` | `export.fileExists` | parameter | the output file the caller names exists |  |
| `render.frame.run` | `render.emptyDrawing` | parameter | the drawing the caller names is empty |  |
| `render.frame.run` | `render.frameInvalid` | parameter | a frame value is outside 1-100000 |  |
| `render.frame.run` | `render.inlineTooLarge` | parameter | the inline image the caller asks for is too large |  |
| `render.frame.run` | `render.noScene` | precheck | the project has no scene | untestable: no implemented command deletes a scene, and a project is created with one |
| `render.frame.run` | `anim.notTransformable` | unreachable | the Top and Side views' composition reads the motion paths of elements that have one (`scene_overlay::has_path`) |  |
| `render.frame.run` | `ref.notFound` | unreachable | the scene is resolved first (`scene_param`) |  |
| `render.frame.run` | `render.noCamera` | precheck | the scene has no camera and the caller names none | untestable: every scene is created with a camera that is current (05 §2.7), and a scene's last camera cannot be deleted (`anim.lastCamera`) |
| `render.range.run` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `render.range.run` | `export.fileExists` | parameter | the output file the caller names exists |  |
| `render.range.run` | `render.compositionUnavailable` | parameter | the composition the caller names arrives later |  |
| `render.range.run` | `render.noScene` | precheck | the project has no scene | untestable: no implemented command deletes a scene, and a project is created with one |
| `timeline.currentFrame.move` | `element.notFound` | parameter | an `elementId` the caller names does not exist |  |
| `timeline.currentFrame.set` | `arg.invalid` | parameter | a `sceneId` other than the current scene |  |
| `timeline.effectParameterRows.set` | `arg.invalid` | parameter | an `elementId` that is not an effect element |  |
| `timeline.effectParameterRows.set` | `element.notFound` | parameter | an `elementId` the caller names does not exist |  |
| `timeline.rows.list` | `arg.invalid` | parameter | a window whose `to` is before its `from` (ruling E-26) |  |
| `timeline.rows.list` | `element.notFound` | unreachable | the rows are read from the scene's tree, whose every node is an element of the document |  |
| `timeline.transferOptions.set` | `arg.invalid` | parameter | an option value that is not a boolean, or `options` that is not an object |  |
| `timeline.transferOptions.set` | `arg.unknown` | parameter | the options the caller gives hold a member the operation does not have |  |
| `timeline.view.set` | `arg.invalid` | parameter | a zoom level outside the ladder, or a `revealElementId` outside the current scene |  |
| `timeline.view.set` | `element.notFound` | parameter | a `revealElementId` that does not exist |  |
| `tool.active.set` | `arg.invalid` | parameter | the tool id the caller gives is not a tool |  |
| `tool.brush.options.set` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `tool.brush.options.set` | `tool.notApplicable` | parameter | the pen the caller names is an eraser pen |  |
| `tool.eraser.options.set` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `tool.eraser.options.set` | `tool.notApplicable` | parameter | the pen the caller names is a brush pen |  |
| `tool.options.get` | `arg.invalid` | parameter | the tool id the caller gives is not a tool |  |
| `tool.pen.create` | `arg.invalid` | parameter | the name the caller gives is empty or longer than 128 characters, or a setting is unknown |  |
| `tool.pen.create` | `pen.nameExists` | parameter | the name the caller gives is taken |  |
| `tool.pen.create` | `pen.notFound` | parameter | the `fromPenId` the caller names does not exist |  |
| `tool.pen.create` | `tool.notApplicable` | parameter | the `fromPenId` the caller names is of the other family |  |
| `tool.pen.create` | `tool.valueOutOfRange` | parameter | a pen setting the caller gives is out of its range |  |
| `tool.pen.delete` | `pen.lastPen` | parameter | the pen the caller names is the last of its family (02 §6.1) |  |
| `tool.pen.delete` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `tool.pen.rename` | `arg.invalid` | parameter | the name the caller gives is empty or longer than 128 characters |  |
| `tool.pen.rename` | `pen.nameExists` | parameter | the name the caller gives is taken by another pen |  |
| `tool.pen.rename` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `tool.pen.select` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `tool.pen.select` | `tool.notApplicable` | unreachable | `tool.pen.select` passes no family, so `select_pen` never compares one |  |
| `tool.pen.set` | `pen.notFound` | parameter | the pen the caller names does not exist |  |
| `tool.pen.set` | `arg.invalid` | parameter | a setting the caller gives is unknown, or a tip shape that does not exist |  |
| `tool.pen.set` | `tool.valueOutOfRange` | parameter | a pen setting the caller gives is out of its range |  |
| `tool.symmetry.set` | `tool.valueOutOfRange` | parameter | a tool value is out of range |  |
| `ui.help.get` | `command.unknown` | parameter | the command the caller names does not exist |  |
| `ui.help.get` | `ui.unknownMessage` | parameter | the message the caller names does not exist |  |
| `ui.help.get` | `window.panelNotFound` | parameter | the panel the caller names does not exist |  |
| `ui.preferences.open` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `ui.tips.set` | `ui.unknownMessage` | parameter | the message the caller names does not exist |  |
| `view.pan.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `view.pan.set` | `arg.missing` | parameter | none of `centre`, `by` and `atPointer` is given |  |
| `view.pan.set` | `anim.notFound` | parameter | only for points the caller gives in scene space or a Camera view's pixels (`space`, `view`; M4 C4.3a): the transform evaluation of the element or the camera they pass through |  |
| `view.pan.set` | `anim.valueOutOfRange` | parameter | only for points the caller gives in scene space or a Camera view's pixels: a singular or out-of-range transform on the way (the evaluator's refusal) |  |
| `view.pan.set` | `render.noCamera` | parameter | only when the caller names a Camera view: its scene has no camera to look through (SI-147) |  |
| `view.pan.set` | `render.noScene` | parameter | only when the caller names a Camera view: the project has no scene |  |
| `view.rotation.set` | `arg.invalid` | parameter | both `degrees` and `steps` are given, or a value is not finite |  |
| `view.rotation.set` | `arg.missing` | parameter | neither `degrees` nor `steps` is given |  |
| `view.zoom.set` | `arg.invalid` | parameter | both `zoom` and `steps` are given, or a value is not finite |  |
| `view.zoom.set` | `arg.missing` | parameter | neither `zoom` nor `steps` is given |  |
| `window.toolbar.items.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `workspace.export` | `fs.exists` | parameter | the file the caller names exists |  |
| `workspace.import` | `fs.notFound` | parameter | the file the caller names does not exist |  |
| `workspace.import` | `workspace.invalidFile` | parameter | the file the caller names is not a workspace |  |
| `xsheet.currentCell.set` | `cell.frameOutOfRange` | parameter | a frame outside 1-100000 |  |
| `xsheet.currentCell.set` | `element.notFound` | parameter | an `elementId` the caller names does not exist |  |
| `xsheet.exposures.get` | `arg.invalid` | parameter | `to` before `from`, or another parameter value the caller gives is invalid |  |
| `xsheet.exposures.get` | `cell.frameOutOfRange` | parameter | a frame outside 1-100000 |  |
| `xsheet.exposures.get` | `command.disabled` | unreachable | no `sceneId` and no current scene: a project always has a current scene (it is created with one, and no implemented command deletes a scene or clears the current one) |  |
| `xsheet.exposures.get` | `drawing.noTarget` | parameter | only with `include: ["thumbnails"]`: the thumbnail's drawing render refuses a drawing it cannot target |  |
| `xsheet.exposures.get` | `drawing.notVectorElement` | parameter | only with `include: ["thumbnails"]`: the thumbnail's drawing render refuses a drawing of an element that is not a drawing or annotation element |  |
| `xsheet.exposures.get` | `element.notFound` | parameter | an element the caller names in `elementIds` does not exist |  |
| `xsheet.columnWidth.set` | `arg.invalid` | parameter | neither `width` nor `reset`, both, a width out of 20-1000, or an element that is not an Exposure Sheet column |  |
| `xsheet.columnWidth.set` | `element.noCurrent` | precheck | no `elementId` and no current element | untestable: a project always has a current element: a new project makes its first element current, another becomes current when it goes, and a scene's last camera cannot be deleted |
| `xsheet.columnWidth.set` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `xsheet.lightTable.add` | `arg.invalid` | parameter | an item gives both `frame` and `drawingId`, or names an element of another scene |  |
| `xsheet.lightTable.add` | `cell.notApplicable` | parameter | an item names an element that is not a drawing, image or annotation element (04 §13.20) |  |
| `xsheet.lightTable.add` | `command.disabled` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `xsheet.lightTable.add` | `drawing.noTarget` | precheck | no items and the selected cells expose no drawing (with items: the caller's cell is empty, a parameter) | refuse: drawing · pass: drawing+cell-selected |
| `xsheet.lightTable.add` | `drawing.notFound` | parameter | an item's `drawingId` is not in the element's bank |  |
| `xsheet.lightTable.add` | `element.notFound` | parameter | an item's element does not exist |  |
| `xsheet.lightTable.move` | `arg.invalid` | parameter | `index` past the last position |  |
| `xsheet.lightTable.move` | `command.disabled` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `xsheet.lightTable.remove` | `arg.invalid` | parameter | neither `itemIds` nor `all` is given |  |
| `xsheet.lightTable.remove` | `command.disabled` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `xsheet.lightTable.set` | `arg.invalid` | parameter | no `itemIds` with `apply` given or others |  |
| `xsheet.lightTable.set` | `command.disabled` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `fx.block.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.block.add` | `cell.frameOutOfRange` | parameter | the span the caller gives passes the longest scene |  |
| `fx.block.add` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.block.add` | `fx.blockStartExists` | parameter | a block begins at the frame the caller gives |  |
| `fx.block.add` | `fx.frameOutsideSpan` | parameter | a frame the caller gives is outside the effect's span |  |
| `fx.block.add` | `fx.notAnimatable` | parameter | the parameter the caller gives keyframes for takes none |  |
| `fx.block.add` | `fx.notFound` | parameter | the effect, block or sprite set the caller names does not exist |  |
| `fx.block.add` | `fx.particleTypeInvalid` | parameter | the caller names no particle type of the effect |  |
| `fx.block.add` | `fx.presetNotFound` | parameter | the preset the caller names does not exist |  |
| `fx.block.add` | `fx.presetTypeMismatch` | parameter | the preset the caller names is for another effect or particle type |  |
| `fx.block.add` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.block.add` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.block.add` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.block.add` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.block.add` | `fx.variantInvalid` | parameter | the caller names no variant of the particle type |  |
| `fx.block.add` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.block.defaults.apply` | `cell.frameOutOfRange` | unreachable | the defaults move no block |  |
| `fx.block.defaults.apply` | `doc.unknownValue` | parameter | the block the caller names is of a particle type this version does not know |  |
| `fx.block.defaults.apply` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.block.defaults.apply` | `fx.notFound` | parameter | the effect, block or sprite set the caller names does not exist |  |
| `fx.block.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.block.remove` | `cell.frameOutOfRange` | unreachable | the blocks that stay lie within the span the effect had |  |
| `fx.block.remove` | `command.disabled` | precheck | neither a block nor an effect given and no current element | untestable: a project always has a current element (a new one's camera), so an element is always there by default |
| `fx.block.remove` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.block.remove` | `fx.frameOutsideSpan` | precheck | no block of the current effect shows the current frame | refuse: snow-outside {} · pass: snow-two-blocks {} |
| `fx.block.remove` | `fx.lastBlock` | precheck | the effect has one block | refuse: snow-current {} · pass: snow-two-blocks {} |
| `fx.block.remove` | `fx.notFound` | precheck | the current element is not an effect (or the block or effect the caller names does not exist) | refuse: element {} · pass: snow-two-blocks {} |
| `fx.block.remove` | `fx.wrongType` | precheck | the current element is an effect without blocks | refuse: blur-current {} · pass: snow-two-blocks {} |
| `fx.block.seed.set` | `cell.frameOutOfRange` | unreachable | a seed moves no block |  |
| `fx.block.seed.set` | `doc.unknownValue` | parameter | the block the caller names is of a particle type this version does not know |  |
| `fx.block.seed.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.block.seed.set` | `fx.notFound` | parameter | the effect, block or sprite set the caller names does not exist |  |
| `fx.block.seed.set` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.block.seed.set` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.block.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.block.set` | `cell.frameOutOfRange` | parameter | the span the caller gives passes the longest scene |  |
| `fx.block.set` | `doc.unknownValue` | parameter | the block the caller names is of a particle type this version does not know |  |
| `fx.block.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.block.set` | `fx.notFound` | parameter | the effect, block or sprite set the caller names does not exist |  |
| `fx.block.set` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.block.set` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.block.set` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.block.set` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.block.type.set` | `cell.frameOutOfRange` | unreachable | a type moves no block |  |
| `fx.block.type.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.block.type.set` | `fx.notFound` | parameter | the effect, block or sprite set the caller names does not exist |  |
| `fx.block.type.set` | `fx.particleTypeInvalid` | parameter | the caller names no particle type of the effect |  |
| `fx.block.type.set` | `fx.variantInvalid` | parameter | the caller names no variant of the particle type |  |
| `fx.create` | `anim.frameInvalid` | parameter | a frame the caller gives is outside 1 to 100000 (the current frame is always inside) |  |
| `fx.create` | `anim.hierarchyCycle` | parameter | an element the caller names would go under itself |  |
| `fx.create` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.create` | `cell.frameOutOfRange` | parameter | the span the caller gives passes the longest scene |  |
| `fx.create` | `command.disabled` | precheck | no current scene | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `fx.create` | `doc.unknownValue` | unreachable | the blocks a call makes are of the types this version knows |  |
| `fx.create` | `element.countOutOfRange` | parameter | the count is out of range |  |
| `fx.create` | `element.nameDuplicate` | parameter | the name the caller gives is taken |  |
| `fx.create` | `element.nameTooLong` | parameter | the name is too long |  |
| `fx.create` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.create` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `fx.create` | `fx.invalidAttachment` | parameter | an element the caller names does not go there |  |
| `fx.create` | `fx.notAnimatable` | parameter | the parameter the caller gives keyframes for takes none |  |
| `fx.create` | `fx.presetNotFound` | parameter | the preset the caller names does not exist |  |
| `fx.create` | `fx.presetTypeMismatch` | parameter | the preset the caller names is for another effect type |  |
| `fx.create` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.create` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.dropShadow.transform.set` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.dropShadow.transform.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.dropShadow.transform.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.dropShadow.transform.set` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.dropShadow.transform.set` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.dropShadow.transform.set` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.get` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.get` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.get` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.keyframe.add` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.keyframe.add` | `doc.unknownValue` | parameter | the block the caller names is of a particle type this version does not know |  |
| `fx.keyframe.add` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.keyframe.add` | `fx.frameOutsideSpan` | parameter | a frame the caller gives is outside the effect's span |  |
| `fx.keyframe.add` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.keyframe.add` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.keyframe.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.keyframe.add` | `fx.notAnimatable` | parameter | the parameter the caller gives keyframes for takes none |  |
| `fx.keyframe.add` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.keyframe.add` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.keyframe.add` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.keyframe.add` | `cell.frameOutOfRange` | unreachable | a keyframe moves no block |  |
| `fx.keyframe.add` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.keyframe.remove` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.keyframe.remove` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.keyframe.remove` | `fx.frameOutsideSpan` | parameter | a frame the caller gives is outside the effect's span |  |
| `fx.keyframe.remove` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.keyframe.remove` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.keyframe.remove` | `anim.keyExists` | unreachable | only a call that moves a key of an effect in time returns it (`fx_keyframes::follow`), and this one moves none |  |
| `fx.keyframe.remove` | `arg.invalid` | unreachable | only a call that gives an effect's whole parameter a key returns it (`fx_keyframes::complete`), and this one gives none |  |
| `fx.keyframe.remove` | `cell.frameOutOfRange` | unreachable | a keyframe moves no block |  |
| `fx.paramElement.add` | `anim.frameInvalid` | parameter | a frame the caller gives is outside 1 to 100000 (the current frame is always inside) |  |
| `fx.paramElement.add` | `anim.hierarchyCycle` | parameter | an element the caller names would go under itself |  |
| `fx.paramElement.add` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.paramElement.add` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.paramElement.add` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.paramElement.add` | `fx.invalidAttachment` | parameter | an element the caller names does not go there |  |
| `fx.paramElement.add` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.paramElement.add` | `fx.slotNotFound` | parameter | the effect the caller names has no such parameter element |  |
| `fx.paramElement.remove` | `anim.frameInvalid` | parameter | a frame the caller gives is outside 1 to 100000 (the current frame is always inside) |  |
| `fx.paramElement.remove` | `anim.hierarchyCycle` | parameter | an element the caller names would go under itself |  |
| `fx.paramElement.remove` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.paramElement.remove` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.paramElement.remove` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.paramElement.remove` | `element.notParentable` | parameter | the parent the caller names cannot take children |  |
| `fx.paramElement.remove` | `fx.invalidAttachment` | parameter | an element the caller names does not go there |  |
| `fx.paramElement.remove` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.paramElement.remove` | `fx.slotNotFound` | parameter | the effect the caller names has no such parameter element |  |
| `fx.params.get` | `anim.frameInvalid` | parameter | a frame the caller gives is outside 1 to 100000 (the current frame is always inside) |  |
| `fx.params.get` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.params.get` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.params.get` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.params.get` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.params.set` | `anim.frameInvalid` | parameter | a frame the caller gives is outside 1 to 100000 (the current frame is always inside) |  |
| `fx.params.set` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.params.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.params.set` | `doc.unknownValue` | parameter | the block the caller names is of a particle type this version does not know |  |
| `fx.params.set` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.params.set` | `fx.frameOutsideSpan` | parameter | a frame the caller gives is outside the effect's span |  |
| `fx.params.set` | `fx.needsConfirmation` | parameter | the caller does not pass confirm: true (the structured needs_confirmation answer) |  |
| `fx.params.set` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.params.set` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.params.set` | `fx.notAnimatable` | parameter | the parameter the caller gives keyframes for takes none |  |
| `fx.params.set` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.params.set` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.params.set` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.params.set` | `cell.frameOutOfRange` | parameter | the span the caller gives passes the longest scene |  |
| `fx.params.set` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.preset.apply` | `anim.frameInvalid` | parameter | a frame the caller gives is outside 1 to 100000 (the current frame is always inside) |  |
| `fx.preset.apply` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.preset.apply` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.preset.apply` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.preset.apply` | `fx.notAnimatable` | parameter | the parameter the caller gives keyframes for takes none |  |
| `fx.preset.apply` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.preset.apply` | `fx.presetNotFound` | parameter | the preset the caller names does not exist |  |
| `fx.preset.apply` | `fx.presetTypeMismatch` | parameter | the preset the caller names is for another effect type |  |
| `fx.preset.apply` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.preset.apply` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.preset.apply` | `fx.frameOutsideSpan` | parameter | a keyframe the caller gives, or one of the preset the caller names, is outside the effect's span |  |
| `fx.preset.apply` | `fx.valueAboveMaximum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.apply` | `fx.valueBelowMinimum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.apply` | `cell.frameOutOfRange` | parameter | the span the caller gives passes the longest scene |  |
| `fx.preset.apply` | `fx.particleTypeInvalid` | parameter | the caller names no particle type of the effect |  |
| `fx.preset.apply` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.preset.apply` | `fx.variantInvalid` | parameter | the caller names no variant of the particle type |  |
| `fx.preset.create` | `anim.notFound` | parameter | the element the caller names does not exist |  |
| `fx.preset.create` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.preset.create` | `doc.unknownValue` | parameter | the block the caller names is of a particle type this version does not know |  |
| `fx.preset.create` | `element.notFound` | parameter | an element the caller names does not exist (selected and current elements always exist: the context is repaired) |  |
| `fx.preset.create` | `fx.frameOutsideSpan` | parameter | a frame the caller gives is outside the effect's span |  |
| `fx.preset.create` | `fx.needsConfirmation` | parameter | the caller does not pass confirm: true (the structured needs_confirmation answer) |  |
| `fx.preset.create` | `fx.notAnimatable` | parameter | the parameter the caller gives keyframes for takes none |  |
| `fx.preset.create` | `fx.notFound` | parameter | the element the caller names is not an effect |  |
| `fx.preset.create` | `fx.presetTypeMismatch` | parameter | the preset the caller names is for another effect type |  |
| `fx.preset.create` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.preset.create` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.preset.delete` | `arg.invalid` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.delete` | `fx.needsConfirmation` | parameter | the caller does not pass confirm: true (the structured needs_confirmation answer) |  |
| `fx.preset.delete` | `fx.notAnimatable` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.delete` | `fx.presetNotFound` | parameter | the preset the caller names does not exist |  |
| `fx.preset.delete` | `fx.presetReadOnly` | parameter | the preset the caller names is built in |  |
| `fx.preset.delete` | `fx.presetTypeMismatch` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.delete` | `fx.unknownParameter` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.delete` | `fx.wrongType` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.delete` | `fx.valueAboveMaximum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.delete` | `fx.valueBelowMinimum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.delete` | `fx.notFound` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.delete` | `fx.particleTypeInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.delete` | `fx.spriteSetIncompatible` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.delete` | `fx.variantInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.export` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.preset.export` | `fx.needsConfirmation` | parameter | the caller does not pass confirm: true (the structured needs_confirmation answer) |  |
| `fx.preset.export` | `fx.notAnimatable` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.export` | `fx.presetNotFound` | parameter | the preset the caller names does not exist |  |
| `fx.preset.export` | `fx.presetTypeMismatch` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.export` | `fx.unknownParameter` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.export` | `fx.wrongType` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.export` | `fx.valueAboveMaximum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.export` | `fx.valueBelowMinimum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.export` | `fx.notFound` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.export` | `fx.particleTypeInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.export` | `fx.spriteSetIncompatible` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.export` | `fx.variantInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.get` | `arg.invalid` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.get` | `fx.notAnimatable` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.get` | `fx.presetNotFound` | parameter | the preset the caller names does not exist |  |
| `fx.preset.get` | `fx.presetTypeMismatch` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.get` | `fx.unknownParameter` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.get` | `fx.wrongType` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.get` | `fx.valueAboveMaximum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.get` | `fx.valueBelowMinimum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.get` | `fx.notFound` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.get` | `fx.particleTypeInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.get` | `fx.spriteSetIncompatible` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.get` | `fx.variantInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.import` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.preset.import` | `fx.frameOutsideSpan` | parameter | a frame the caller gives is outside the effect's span |  |
| `fx.preset.import` | `fx.notAnimatable` | parameter | the parameter the caller gives keyframes for takes none |  |
| `fx.preset.import` | `fx.presetFileInvalid` | parameter | the file the caller names is not a preset file |  |
| `fx.preset.import` | `fx.presetNameExists` | parameter | the name the caller gives is used by another preset |  |
| `fx.preset.import` | `fx.presetTypeMismatch` | parameter | the preset the caller names is for another effect type |  |
| `fx.preset.import` | `fx.unknownParameter` | parameter | the effect type has no parameter of the name the caller gives |  |
| `fx.preset.import` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.preset.list` | `arg.invalid` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.list` | `fx.notAnimatable` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.list` | `fx.presetTypeMismatch` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.list` | `fx.unknownParameter` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.list` | `fx.wrongType` | parameter | the effect the caller names is of another type than the command takes |  |
| `fx.preset.list` | `fx.valueAboveMaximum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.list` | `fx.valueBelowMinimum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.list` | `fx.notFound` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.list` | `fx.particleTypeInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.list` | `fx.spriteSetIncompatible` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.list` | `fx.variantInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.rename` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.preset.rename` | `fx.notAnimatable` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.rename` | `fx.presetNameExists` | parameter | the name the caller gives is used by another preset |  |
| `fx.preset.rename` | `fx.presetNotFound` | parameter | the preset the caller names does not exist |  |
| `fx.preset.rename` | `fx.presetReadOnly` | parameter | the preset the caller names is built in |  |
| `fx.preset.rename` | `fx.presetTypeMismatch` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.rename` | `fx.unknownParameter` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.rename` | `fx.wrongType` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.rename` | `fx.valueAboveMaximum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.rename` | `fx.valueBelowMinimum` | unreachable | only the check of the built-in preset table returns it, and that check's refusals are dropped (`fx_preset::builtins`) |  |
| `fx.preset.rename` | `fx.notFound` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.rename` | `fx.particleTypeInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.rename` | `fx.spriteSetIncompatible` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preset.rename` | `fx.variantInvalid` | unreachable | only a fault of the program's own preset table returns it, and `c73_particles` reads every row of the table |  |
| `fx.preview.render` | `anim.notFound` | execution | the job's: an invariant of the evaluation failed while a frame was rendered |  |
| `fx.preview.render` | `arg.invalid` | unreachable | the picture's scale is one of three constants and its background the scene's |  |
| `fx.preview.render` | `fx.previewSizeUnavailable` | parameter | one picture of the size the caller asks for is larger than the preview cache |  |
| `fx.preview.render` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.preview.render` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.preview.render` | `job.notFound` | unreachable | the job stopped for the new one was read from the job table in the same call |  |
| `fx.preview.render` | `ref.notFound` | unreachable | each frame is rendered from a document the job has found its scene in |  |
| `fx.preview.render` | `render.frameInvalid` | unreachable | the current frame is always 1 to 100000 |  |
| `fx.preview.render` | `render.noCamera` | execution | the job's: the scene shows through no camera (a project keeps one: no command deletes the last) |  |
| `fx.preview.render` | `render.noScene` | unreachable | a project always has a scene: it is created with one, and no implemented command deletes one |  |
| `fx.preview.status.get` | `arg.invalid` | unreachable | the picture's scale is one of three constants |  |
| `fx.preview.status.get` | `fx.previewSizeUnavailable` | unreachable | a size that cannot be rendered is left out of the answer's list |  |
| `fx.preview.status.get` | `render.noScene` | unreachable | a project always has a scene: it is created with one, and no implemented command deletes one |  |
| `fx.preview.stop` | `job.notFound` | unreachable | the job stopped was read from the job table in the same call; another id answers stopped: false |  |
| `fx.renderer.options.set` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `fx.create` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.create` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.create` | `fx.frameOutsideSpan` | parameter | a keyframe the caller gives, or one of the preset the caller names, is outside the effect's span |  |
| `fx.create` | `fx.notFound` | parameter | the effect, block or sprite set the caller names does not exist |  |
| `fx.create` | `fx.particleTypeInvalid` | parameter | the caller names no particle type of the effect |  |
| `fx.create` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.create` | `fx.variantInvalid` | parameter | the caller names no variant of the particle type |  |
| `fx.dropShadow.transform.set` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.dropShadow.transform.set` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.preset.create` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.preset.create` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.preset.create` | `fx.particleTypeInvalid` | parameter | the caller names no particle type of the effect |  |
| `fx.preset.create` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.preset.create` | `fx.variantInvalid` | parameter | the caller names no variant of the particle type |  |
| `fx.preset.import` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.preset.import` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.preset.import` | `fx.notFound` | parameter | the effect, block or sprite set the caller names does not exist |  |
| `fx.preset.import` | `fx.particleTypeInvalid` | parameter | the caller names no particle type of the effect |  |
| `fx.preset.import` | `fx.spriteSetIncompatible` | parameter | the sprite set the caller names is not for the particle type |  |
| `fx.preset.import` | `fx.variantInvalid` | parameter | the caller names no variant of the particle type |  |
| `fx.renderer.options.set` | `fx.valueAboveMaximum` | parameter | a value the caller gives is out of its range |  |
| `fx.renderer.options.set` | `fx.valueBelowMinimum` | parameter | a value the caller gives is out of its range |  |
| `fx.types.get` | `fx.particleTypeInvalid` | parameter | the effect type the caller names has no such particle type |  |
| `fx.spriteSet.list` | `fx.particleTypeInvalid` | parameter | no particle type has the name the caller gives |  |
| `keymap.remove` | `arg.invalid` | parameter | the fixed parameters the caller gives do not fit the command |  |
| `keymap.set` | `arg.invalid` | parameter | the fixed parameters the caller gives do not fit the command |  |
| `sound.asset.relink` | `sound.fileNotFound` | parameter | the file the caller names does not exist |  |
| `sound.asset.relink` | `sound.importFailed` | parameter | the file the caller names cannot be decoded |  |
| `sound.asset.relink` | `sound.outOfRange` | unreachable | a relink only shortens placements (out point and stop frame clamped to the new length), so the placement count bound of `Placements::settle` is never passed |  |
| `sound.asset.relink` | `sound.overlap` | unreachable | a relink only shortens placements (`relink` clamps the stop frame), so no placement meets another |  |
| `sound.editor.close` | `element.locked` | precheck | a commit of the editor's edits to a sound element locked while it was open | refuse: sound-editor-dirty-locked {"commit": true} · pass: sound-editor-dirty {"commit": true} |
| `sound.editor.close` | `sound.editorNotOpen` | precheck | the sound element editor is not open | refuse: element {"commit": false} · pass: sound-editor-open {"commit": false} |
| `sound.editor.close` | `sound.notSoundElement` | precheck | a commit of the editor's edits to a sound element deleted while it was open | refuse: sound-editor-dirty-deleted {"commit": true} · pass: sound-editor-dirty {"commit": true} |
| `sound.editor.close` | `sound.outOfRange` | unreachable | the working copy is settled at every write (`Placements::write`), so the commit's settle finds it within the bounds |  |
| `sound.editor.close` | `sound.overlap` | unreachable | the working copy is settled at every write (`Placements::write`), so the commit's settle finds no overlap |  |
| `sound.editor.open` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `sound.editor.open` | `sound.editorDirty` | asks-user | the editor holds edits of another sound element: the window asks Commit, Discard or Cancel (SI-288; ruling H-9) |
| `sound.editor.open` | `sound.notSoundElement` | precheck | Edit Sound is enabled only on a sound element (07 line 370); the main menu's item is completed with the current element (M8 C8.1b) | refuse: element {"elementId": "scene:\"Intro\"/element:\"Bob\""} · pass: element {"elementId": "scene:\"Intro\"/element:\"Dialogue\""} |
| `sound.editor.open` | `sound.placementNotFound` | parameter | the placement the caller names is not one of the element's |  |
| `sound.editor.state.set` | `sound.editorNotOpen` | precheck | the sound element editor is not open | refuse: element {"currentFrame": 12} · pass: sound-editor-open {"currentFrame": 12} |
| `sound.editor.state.set` | `arg.invalid` | parameter | the caller gives a playback pointer with no placement selected (the window shows no pointer then) |  |
| `sound.editor.state.set` | `sound.outOfRange` | parameter | a frame, zoom or playback pointer the caller gives is out of range |  |
| `sound.editor.state.set` | `sound.placementNotFound` | parameter | the placement the caller selects is not in the editor |  |
| `sound.element.streamed.set` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound {"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "enabled": true} · pass: element {"elementId": "scene:\"Intro\"/element:\"Dialogue\"", "enabled": true} |
| `sound.element.streamed.set` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `sound.element.streamed.set` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `sound.element.streamed.set` | `sound.outOfRange` | unreachable | the placement count bound refuses only a list that grew (`Placements::settle`); the flag changes no placement |  |
| `sound.element.streamed.set` | `sound.overlap` | unreachable | stored placements are validated sorted and non-overlapping (`tt_model::validate`, 10 §4.14), and the flag changes no timing |  |
| `sound.envelope.point.add` | `sound.outOfRange` | parameter | a time or level the caller gives is out of range |  |
| `sound.envelope.point.move` | `sound.outOfRange` | parameter | the point index or a level the caller gives is out of range |  |
| `sound.envelope.point.remove` | `sound.outOfRange` | parameter | the point index the caller gives is out of range |  |
| `sound.fade.apply` | `sound.outOfRange` | parameter | a fade length the caller gives is not more than 0 |  |
| `sound.fade.apply` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.import` | `arg.invalid` | parameter | a parameter value or combination is invalid |  |
| `sound.import` | `command.disabled` | unreachable | a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |  |
| `sound.import` | `element.countOutOfRange` | unreachable | `sound.import` creates exactly one element (`element_create` with the default count) |  |
| `sound.import` | `element.locked` | parameter | the element the caller names is locked (a locked current element is passed over: a new element receives the sound) |  |
| `sound.import` | `element.nameDuplicate` | parameter | the new element name the caller gives is taken (the default name is made unique) |  |
| `sound.import` | `element.nameTooLong` | parameter | the new element name the caller gives, or the file name it defaults to, is too long |  |
| `sound.import` | `element.notCellBased` | unreachable | `sound.import` creates its element without cell parameters |  |
| `sound.import` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `sound.import` | `element.notParentable` | unreachable | `sound.import` creates its element without a parent |  |
| `sound.import` | `sound.fileNotFound` | parameter | the file the caller names does not exist |  |
| `sound.import` | `sound.importFailed` | parameter | the file the caller names cannot be decoded |  |
| `sound.import` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `sound.import` | `sound.outOfRange` | parameter | the frame the caller gives, with the sound's length, passes the frame bound |  |
| `sound.import` | `sound.overlap` | parameter | with `onOverlap: "reject"` the sound lands on another placement at the caller's frame |  |
| `sound.import` | `sound.tooLarge` | parameter | the file the caller names passes the length bound and `allowLarge` is not given |  |
| `sound.placement.list` | `command.disabled` | execution | no `elementId` or `sceneId` and no current scene (the sound element editor's read, M8 C8.1b) | untestable: a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |
| `sound.placement.list` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `sound.placement.list` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `sound.placement.move` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound · pass: element |
| `sound.placement.move` | `sound.outOfRange` | parameter | the caller's start frame, with the placement's length, passes the frame bound |  |
| `sound.placement.move` | `sound.overlap` | parameter | with `onOverlap: "reject"` the caller's start frame lands on another placement |  |
| `sound.placement.move` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.placement.remove` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound · pass: element |
| `sound.placement.remove` | `sound.outOfRange` | unreachable | the count bound refuses only a list that grew (`Placements::settle`); a removal shrinks it |  |
| `sound.placement.remove` | `sound.overlap` | unreachable | stored placements are validated non-overlapping (`tt_model::validate`), and a removal moves none |  |
| `sound.placement.remove` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.placement.set` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound · pass: element |
| `sound.placement.set` | `sound.outOfRange` | parameter | a value the caller gives is outside what the placement allows (07 §1.2) |  |
| `sound.placement.set` | `sound.overlap` | parameter | the caller's start frame lands on another placement |  |
| `sound.placement.set` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.placement.split` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound {"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "frame": 5} · pass: element {"placementId": "scene:\"Intro\"/element:\"Dialogue\"/placement:#1", "frame": 5} |
| `sound.placement.split` | `sound.outOfRange` | parameter | the frame the caller gives is not after the placement's first frame and within it |  |
| `sound.placement.split` | `sound.overlap` | unreachable | the pieces of a split fill exactly the frames of the placement they replace (`split_value`), so they meet no other placement |  |
| `sound.placement.split` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.placement.trim` | `element.locked` | precheck | a locked sound element plays but cannot be edited (07 line 252) | refuse: locked-sound · pass: element |
| `sound.placement.trim` | `sound.outOfRange` | parameter | a point or stop frame the caller gives is outside what the placement allows (07 §1.2) |  |
| `sound.placement.trim` | `sound.overlap` | unreachable | `retime` clamps the stop frame to the frame before the next placement and keeps the start, so a trim cannot reach another placement |  |
| `sound.placement.trim` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.play` | `arg.invalid` | parameter | more than one target given |  |
| `sound.play` | `command.disabled` | unreachable | a project always has a current scene: it is created with one, and no implemented command deletes a scene or clears the current one |  |
| `sound.play` | `element.notFound` | parameter | the element the caller names does not exist |  |
| `sound.play` | `sound.assetMissing` | unreachable | `sound.play` turns a missing sound into silence with the warning (`sound_play::ready`); the refusal of `loaded_now` is never answered |  |
| `sound.play` | `sound.notSoundElement` | parameter | the element the caller names is not a sound element |  |
| `sound.play` | `sound.outOfRange` | parameter | the frames the caller gives are outside 1..the frame bound or out of order |  |
| `sound.play` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.range.select` | `cell.noTarget` | unreachable | `select_cells` reads back the selection it has just written, which holds the placement's frames |  |
| `sound.range.select` | `sound.outOfRange` | parameter | the frame the caller gives is out of range |  |
| `sound.range.select` | `sound.placementNotFound` | parameter | the placement the caller names does not exist |  |
| `sound.recent.list` | `arg.invalid` | parameter | the caller's limit is outside 1-50 |  |
| `sound.recent.list` | `project.none` | unreachable | the project's assets are read with `cx.document().map(..).unwrap_or_default()`: without a project the list is answered without asset ids |  |
| `tool.pencil.options.set` | `arg.invalid` | unreachable | the only site is the check of the tool's id, and the command gives its own (`tool::set_options`) |  |
| `tool.polyline.options.set` | `arg.invalid` | unreachable | the only site is the check of the tool's id, and the command gives its own (`tool::set_options`) |  |
| `tool.select.options.set` | `arg.invalid` | unreachable | the only site is the check of the tool's id, and the command gives its own (`tool::set_options`) |  |
| `tool.text.options.set` | `arg.invalid` | unreachable | the only site is the check of the tool's id, and the command gives its own (`tool::set_options`) |  |

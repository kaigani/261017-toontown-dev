# M6 C6.2a design note 7: motion recording (05 §14; F-35's third step)

Status: built (§2 `anim.record.run` and the options, §3 the Record tool, §4 the dots read `ExecutorHandle::record_dots`; the window's tool, panel and dots are C6.2b's); §7's questions ruled (F-64, F-65). Plan: `reviews/M6-C6.2-plan.md` §9; ruling F-34 (the dots from the kernel's resampling,
read as the drag goes; at the release the committed keys equal the dots of the last read on the full sample list, a
three-way row). Questions: §7.

## 1. Scope (kernel; the window is C6.2b's)

| Part | What lands in C6.2a |
|---|---|
| `anim.record.options.get` / `.set` | the three options (05 §14.2) per user in the settings store with the user's view settings, as SI-226's display options (F-64; SI-238 open for the user: no 01 §7.3 key) |
| `anim.record.run` | 05 §14.4 exactly, one undo step, `anim.record.completed {nodeId, firstFrame, lastFrame}` |
| The Record tool | `anim.tool.set {tool: "record"}` accepted; its press (translate inside the box, scale on a box handle, rotate on the rotation zone) and its release, which turns the window's samples into `anim.record.run` (parent space through the press's mapping) |
| The dots (F-34) | a host read `record_dots {view, grabId, samples}`: the frames and view positions §14.4's resampling gives for the samples so far, the ones the release would key |

The declared schemas are Spec A's (`declared.json`); prechecks equal the handlers; availability rows; examples.

## 2. `anim.record.run` (05 §14.4)

`{nodeId, kind, handle = "corner", startFrame?, samples: [{t, x, y}], captureSpeed?, smoothness?, autoExtendExposure?}`
(options not given come from the stored options). F0 is `startFrame`, else the current frame.

1. r = scene frame rate × capture speed; N = floor(t_last × r); p_k = the samples linearly interpolated at k ÷ r (k = 0
   … N). The samples must start at t = 0 and increase (`anim.samplesInvalid`, 05's code), with at least one sample.
2. Start values: the node's evaluated values at F0 (`anim.evaluate`'s, parent space). translate: position_k =
   position_start + (p_k − p_0) on X and Y (Z kept); rotate: rotation_k = rotation_start + the unwrapped angle of p_k
   around the rotation pivot (in parent space: the position plus the rotation pivot) minus that of p_0, accumulated
   beyond ±180°; scale: factor_k = |p_k − c| ÷ |p_0 − c| (c the scale pivot, both axes) for `corner`, the ratio of the
   X (`horizontal`) or Y (`vertical`) distances for a side handle; scale_k = scale_start × factor_k, kept at |scale| ≥
   0.001 (a ratio with |p_0 − c| = 0 refuses `anim.samplesInvalid`).
3. Smoothing: h = round(smoothness ÷ 10); each value but the first and the last becomes the mean of values k−h … k+h
   clipped to 0 … N.
4. The recorded channel's keys on frames ≥ F0 are removed (translate: the motion path's keyframes and the control points
   after F0; rotate: `rotation`; scale: `scale.x`/`scale.y`, both for `corner`, one for a side), then one key per
   frame F0 + k with linear segments: position keyframes as motion keyframes with tension 1 (the path's straight
   segments, 05 §9.1), rotation and scale as 1-D keys with the `linear` easing on an `interpolation` channel. The node's
   duration is extended to cover F0 + N if needed; with *snap last keyframe* on (05 §6.5) the new last motion keyframe
   takes the X and Y of the keyframe before it.
5. With auto-extend exposure on, the drawing exposures of the node (or of a peg's drawing descendants) are extended to
   F0 + N (04's extension: the last exposed drawing held).
6. The current frame becomes F0 + N.

All of it is one transaction ("Record Motion"); `anim.record.completed` follows the commit; the result is `{firstFrame:
F0, lastFrame: F0 + N, keyCount, channels}`. Through `ChannelEdit` (the typed edit, F-29) and the key fast path.

## 3. The Record tool (05 §14.3)

The press: inside the selected node's box → translate; a corner or side handle → scale (`corner`, `horizontal`,
`vertical`); the rotation zone or the rotation handle → rotate; elsewhere a click selects as Select does. The drag shows
nothing the kernel commits until the release (F-34: the dots are a read). The release sends `anim.record.run {nodeId,
kind, handle, startFrame: the current frame, samples}` with each pointer sample's time (the gesture's `t_ms`, from the
press) and its point in the node's parent space: for translate the drag's delta in parent space from the press (the
algorithm uses p_k − p_0); for rotate and scale the point relative to the pivot's view position mapped to parent space
plus the pivot's parent-space position. One undo step; during the recording an agent's change waits (D-12); the
press records its grab as every scene tool's.

## 4. The dots (F-34)

`record_dots {view, grabId, samples: [{t, x, y}]}` (view pixels, as the window has them) answers `{dots: [{frame, at}]}`:
the frames F0 + k and, for each, the pointer's view position at k ÷ r (§14.4 step 1 on the view samples, before the
mapping): one dot per recorded keyframe (slow movement, dense dots). At the release the keys the command writes are at
exactly those frames, and their values are §14.4 step 2 on the same p_k (a three-way row: the last read's dots, the
window's release, the agent's command on the same samples).

**As built.** The Record tool acts in the Camera view only (a Top or Side view refuses `arg.invalid`, reason
`orthographicView`: it shows the depth axis, and a recording takes X and Y in the parent space). Its furniture is the
box's corners and sides and the rotation zone, no skew handles; the Motion tool's furniture has no handles. A drawing's
range is its exposure: with auto-extend on, the last exposed drawing (of the node itself when it is a drawing, and of a
peg's drawing descendants) is held out to the last recorded frame (`cell.fill.apply`); a last exposed cell that is blank
holds nothing and is left; a peg's duration is extended with `element.timing.set` keeping its keys. The motion path
before the start frame is kept up to its last keyframe before it (the control points after that keyframe shaped the
segment toward the keys replaced). Tests: `tests/c62a_record.rs` (05 §14.4 read independently in the test, F-65's
test), `tests/c62a_record_tool.rs` (the tool, F-34's row).

## 5. Tests

`anim.record.run`: each kind (translate, rotate with a wrap past 180°, scale corner and each side), the resampling
count and values against a hand computation, the smoothing window, the overwrite from F0 (keys before kept), the
duration extension and snap last keyframe, auto-extend on and off, the current frame at F0 + N, one undo step, the
event; refusals (`anim.samplesInvalid`, a locked node, a node without a transform). The options: get, set, persisted
across a restart of the session. The tool: each press kind in the Camera view and the release's command; the dots read
against the committed keys (F-34's row).

## 6. What does not change

The document format; the other tools; `anim.key.*` and `anim.path.*`'s semantics.

## 7. Questions for the orchestrator

1. **The options' storage (SI-238).** 01 §7.3 has no keys for 05 §14.2's options. Proposed: three keys beside the other
   staging settings, `staging.recording.captureSpeed`, `staging.recording.smoothness`,
   `staging.recording.autoExtendExposure`, with 05's defaults. Agree?
2. **Linear segments.** 05 §14.4 step 4 says "linear segments". Proposed: motion keyframes with tension 1 (straight path
   segments; the timing stays the velocity's), 1-D keys with the `linear` easing. Or should the recorded motion path also
   be constant-speed between keyframes (velocity keys)?

## 8. Question after round 1 (F-67 item 4, C62A-R1S-05)

A recording writes 1-D keys with the `linear` easing (F-65), which a `velocityBased` channel ignores: between two
recorded frames its value follows the node's velocity progress (05 line 766), not time. The curve type is one value per
channel and no key can override it. With no key before the start frame the channel is made `interpolation` (built; the
recorded keys then evaluate linearly and nothing earlier changes). With keys before it the choice is the
orchestrator's: (A) make it `interpolation` anyway, reshaping the earlier segments to their stored easing; (B, proposed)
refuse the recording (`anim.curveTypeUnsupported`, the hint: change the channel's curve type first, `anim.function.
curveType.set`), changing nothing; (C) keep `velocityBased`, exact at the recorded frames, with a spec issue.

# M6 C6.2a design note 8: the motion-point and channel clipboard (05 §15; F-35's fourth step)

Status: built (`commands/anim_clipboard.rs`; the dialogs are C6.2b's); §8's question ruled (F-66; SI-239). Plan: `reviews/M6-C6.2-plan.md` §1.1, §3, §10, §11 (paste special's choices and Paste Special Again:
the kernel's last choice, one state). Questions: §8.

## 1. Scope (kernel; the dialogs are C6.2b's)

| Command | Spec A | What it does |
|---|---|---|
| `anim.point.copy {pointId}` | line 587 | puts one motion point on the clipboard (kind `motionPoint`) with, for a keyframe, the rotation, scale and pivot values at its frame (05 §15 row 2) |
| `anim.point.paste {targetPointIds, properties?, again}` | line 588 | pastes all of it (paste), the chosen properties (paste special), or the last choice (`again`, paste special again) onto the target points |
| `anim.channel.copy {nodeId, channels, from?, to?}` | line 534 | puts the chosen channels' keys of a node on the clipboard (kind `keyframes`) |
| `anim.channel.cut {nodeIds?, channels, from?, to?}` | line 535 | cut special: copy, then remove those keys (one undo step) |
| `anim.channel.paste {nodeIds, frame, channels?, mode}` | line 536 | pastes copied channel keys at a frame, merged or replacing |

**One implementation per pair.** The generic commands already act on motion points and keys in the `functionEditor`
context (`edit_ops`, M1): `edit.copy` of a selected motion point and `anim.point.copy` build the same clipboard (one
function); `edit.paste` and `edit.pasteSpecial` with a motion point on the clipboard and `anim.point.paste` run the same
paste (one function), so the window's Edit menu and an agent's typed command agree. The remembered choice is one state:
the session's `pasteSpecialMotionPoint` options and the `edit.pasteSpecial.motionPoint` preference (SI-201; `edit.
pasteSpecial {useLast}` and `anim.point.paste {again}` read the same entry). The Timeline's key copy (`edit.copy` of
keys) and `anim.channel.copy` write the same item shape (05 §19 item 21: "the Timeline keyframe clipboard of section 04
uses the same data").

## 2. The motion point clipboard

**Content.** `{kind: "motionPoint", sourceContext: "functionEditor", itemCount: 1, items: [{channel: "position",
elementId, point, values?}]}`: `point` the motion point object as stored (section 10); `values` only for a keyframe:
`{rotation, scaleX, scaleY, pivotX, pivotY}`, each the source node's channel value at the keyframe's frame (the value a
key there would hold: the channel's evaluated curve, its default 0 or 1 when the channel has no keys), present for the
channels the source node kind has (a camera has `rotation` only). `validate_clipboard` admits `values` with those five
number members, so `edit.clipboard.set` round-trips the content (the reviewer contract `c12_r2_contracts`).

**`anim.point.copy`.** Resolves the point (`anim.notFound` otherwise); stores the content; answers `{pointId,
isKeyframe}`; emits `edit.clipboard.changed`. Not undoable (`ui`).

**`anim.point.paste`.** The properties: `x`, `y`, `z`, `tension`, `continuity`, `bias` (always available) and
`rotation`, `rotationPivot`, `scaleX`, `scaleY`, `scalePivot` (05's table). Which are pasted:

- `properties` given: those (paste special; the choice is remembered as the last, in the one store above);
- `again: true`: the last choice (`edit.noPreviousPasteSpecial` before any paste special in the session, 01 §6.3);
  `properties` and `again` together refuse `arg.invalid`;
- neither: all eleven (a plain paste; it does not change the last choice).

Per target point, a property is written when it is available, else skipped with a reason:

| Property | Skipped when (reason) |
|---|---|
| `rotation`, `scaleX`, `scaleY`, `rotationPivot`, `scalePivot` | the copied point is a control point (`copiedControlPoint`); the source node kind has no such channel (`notCopied`); the target is a control point: its keys need a frame (`targetControlPoint`); the target node kind has no such channel (`targetChannel`) |
| `rotationPivot` | the target's pivot does not apply to rotation: a peg or skeleton whose *apply pivot to* is `scaling` (`pivotNotForRotation`) |
| `scalePivot` | the target's pivot does not apply to scaling: a peg or skeleton whose *apply pivot to* is `rotation` (`pivotNotForScaling`) |

(05 §2.3: a drawing, image, media or annotation element's animated pivot applies to both; a camera has none.) Both
pivot properties write the same `pivot.x` / `pivot.y` keys, so either one available writes them. The writes are
`anim.path.point.set`'s on each target (position and TCB on the point; `rotation`, `scale.*`, `pivot.*` keys at the
target keyframe's frame), so the velocity and the key fast path are its; all targets are one transaction ("Paste Motion
Point"). A clipboard of another kind refuses `anim.pasteIncompatible` (05 §15), an empty one `edit.clipboardEmpty`; a
target that is not a motion point refuses `anim.pasteIncompatible` naming it.

**Result** (§8 question 1): `{applied: [property], skipped: [{property, reason, pointIds: [id]}]}`: `applied` the
properties written to at least one target, in the table's order; `skipped` one entry per property and reason with the
targets it was skipped on.

## 3. The channel clipboard

**Channels.** Names of 05 §1.6 the node kind has (`scale` and `pivot` stand for their two axes, as `anim.key.*`); the
motion path is `position` (its projections are not channels here: `anim.channelUnsupported`). `from` / `to` are scene
frames (default: the whole channel); `from > to` refuses `arg.invalid`.

**Content.** `{kind: "keyframes", sourceContext: "timeline", items: [...]}`: for a 1-D channel (including `velocity`)
one item per key in the range, `{channel, elementId, key}` (the key object as stored: local frame, value, handles,
easing); for `position` one item per motion point, `{channel: "position", elementId, point}`: the keyframes in the
range and the control points between the first and the last of them, in path order. `validate_clipboard` admits a
`point` item for the `position` channel.

**`anim.channel.copy`.** One node; answers `{keyCount}` (keys and motion points copied). Nothing in the range refuses
`anim.notFound` (`what: "keys"`) and leaves the clipboard as it was.

**`anim.channel.cut`.** The nodes (default: the selection, else the current element, as `anim.key.*`); the copy, then
the removal of exactly the copied keys and points, one undo step ("Cut Special"). Motion points are removed through
`remove_point` (`anim.path.point.remove`'s: the velocity pin merges, the end rule converts a control point left beyond
an end, with the warning `anim.pathEndConverted` in the envelope); 1-D keys through the channel edit. Nothing in the
range on any node refuses `anim.notFound`, nothing changed.

**`anim.channel.paste`.** The clipboard holds `keyframes` (else `anim.pasteIncompatible`; empty: `edit.clipboardEmpty`).
`channels` filters the clipboard's channels (default all). Sources and targets: the clipboard's items grouped by
`elementId` in their order; one source goes to every target, n sources to n targets in order, other counts refuse
`anim.pasteIncompatible`. A channel the target kind does not have refuses `anim.pasteIncompatible` (the content does not
fit). Frames: the earliest local frame on the clipboard lands on the target's local frame of `frame` (`anim.frameInvalid`
outside the target's range), the rest keep their offsets.

- **1-D channels.** `merge`: a pasted key replaces a key at the same frame, other keys stay; `replace`: the target's
  keys from the first to the last pasted frame are removed first. New keys get new IDs.
- **`position`.** Keyframes go in as `put_motion_key` puts them (a keyframe at the same frame takes the pasted point's
  position, TCB and flags; a new one is inserted in frame order, splitting the velocity there). `replace` first removes
  the target's keyframes in the pasted span and the control points whose passage frame is in it (`remove_point`). The
  clipboard's control points go between their two pasted keyframes when those are neighbours in the result; in `merge`,
  a target keyframe between them keeps the target's segment, and those control points are not pasted.

Answers `{keyCount}` (keys and points written); one undo step ("Paste Keyframes").

**The generic paste of keys.** `edit.paste` of a `keyframes` clipboard (the function editor's key paste, M1) keeps its
behaviour for 1-D keys; a clipboard with motion points refuses there `edit.pasteNotAllowed` with the hint to use
`anim.channel.paste` (it pastes into one function).

## 4. Availability and prechecks

Prechecks equal the handlers (the clipboard's kind, `again` without a previous paste special, the targets' kinds, the
channel names); the availability inventory gets the five commands' rows (precheck rows with refuse and pass states, the
parameter rows); the examples run on the sample project (Bob's keyframes and rotation keys).

## 5. What changes for existing commands

`edit.pasteSpecial` and `edit.paste` with a motion point clipboard now paste the rotation, scale and pivot values when
the copied point is a keyframe (01 §6.3's table); before C6.2a they were always reported not applied (`edit.
optionNotApplied`), since the copied content had no values. The skipped properties of a generic paste are reported as
`edit.optionNotApplied` warnings (as before, now with the reasons). `c12_edit_ops::motion_point_paste_special_pastes_
selected_values` (a builder test) is updated for it; the reviewer tests that use the path (`c12_r2_contracts` case 2,
`c41_r3_review`, `c41/settings`) keep passing unchanged (the search rule: run first and listed in the handoff).

## 6. Tests

`tests/c62a_clipboard.rs`: copy of a keyframe and a control point (the values at the frame, read against
`anim.function.sample`); a paste, a paste special, again (and its refusal before any), the skipped table row by row
(a control point source, a control-point target, a camera target, a peg with *apply pivot to* `rotation` and
`scaling`); one state with `edit.pasteSpecial {useLast}` (one after the other in both orders); the generic and typed
paths giving the same document; channel copy, cut (undo restores, the clipboard keeps the keys) and paste (merge and
replace on 1-D keys and on the path, offsets, n-to-n and one-to-many, refusals); a Timeline key copy pasted by
`anim.channel.paste`; prechecks against handlers.

**As built.** The paste writes through one narrow function (`put_values`: the point's own members, then the 1-D
keys at a keyframe target's frame through `put_key`, the key fast path's), one channel edit per node and one
transaction for all targets, rather than calling `anim.path.point.set` per target (whose time moves and unlocking a
paste never needs). A copied value outside its channel's domain (a spline passing through scale 0 between keys) is left
out of the copy, so the clipboard validates; `edit.clipboard.set` refuses such a value (`edit.clipboardInvalid`). The
availability inventory has the five commands' rows (three new sweep states: `clipboard-point`, `clipboard-keys`,
`point-pasted-special`). Tests: `tests/c62a_clipboard.rs` (10); `c12_edit_ops` updated as §5 says; the reviewer
files `c12_r2_contracts`, `c41_r3_review` and `c41` pass unchanged.

## 7. What does not change

The document format; the clipboard kinds; the cell, element and drawing clipboards.

## 8. Questions for the orchestrator (ruled: F-66 accepted the proposal; SI-239 for the user)

1. **`anim.point.paste`'s result.** Spec A gives `{applied[], skipped[]}` without item types (the generated
   declaration guesses `applied: [bool]`, `skipped: [[id]]`). Proposed, as the owning section reads (05 §15:
   "unavailable properties are … skipped and reported in the result"): `applied: [property]`, `skipped: [{property,
   reason, pointIds}]` (the handler's schema; the generated declaration falls away once the command is implemented).
   Built on the proposal meanwhile.

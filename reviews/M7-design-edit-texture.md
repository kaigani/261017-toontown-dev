# M7 design note 2: the Edit Texture tool

Status: C7.1a builds the kernel part. C7.1b builds the window part, extending this note where it says so. No approval
is needed (plan §12). Rulings G-1 to G-9 are in `reviews/M7-C7.1-plan.md` §13.

## 1. What the spec asks

| Spec | Lines | Requirement |
|---|---|---|
| 03 §8.7 | 659-676 | A click selects the front-most object filled with a gradient or texture and shows its manipulator. A solid or unpainted object shows none. The handles depend on the fill kind (table in §4). The change is applied on release, as one step "Edit Fill Mapping". While the tool is active, the canvas context menu offers *Copy Fill Mapping*, and Paste applies it to the selected objects. The temporary-select modifier works as in §8.1. |
| 03 §7.2 | 532-545 | Each painted zone, brush stroke or line with a gradient or texture stores a 2×3 matrix from unit space to drawing space. The tool edits that matrix. |
| 02 §7.3.7 | 616-627 | The same as 03 §8.7. The object's texture matrix is updated on release. |
| 02 §13.3 | 1219 | Agent equivalent: handle drags on an object are `colour.fillMapping.set {objectIds: [id], mapping}`. |
| 02 §5.2 | 340 | Edit Texture is in the temporary-select list (already in `gesture::effective_tool`). |
| 03 open questions | 1113 | The exact handle set and its modifiers are left to UX design: "As in §8.7". |
| A | `tool.active.set` `editTexture`; `colour.fillMapping.get {objectId, toClipboard}`; `colour.fillMapping.set {objectIds, mapping: object \| "default" \| "clipboard"}` | The commands already exist (M2) and are implemented. No new command is needed. |

## 2. State and who owns it

| State | Owner | Undo | Persisted |
|---|---|---|---|
| Each object's fill matrix | Document (the zone's `fill.matrix`, the stroke's `matrix`) | "Edit Fill Mapping" | yes |
| The object whose manipulator is shown | The kernel's drawing selection (`draw.selection.get`): 03 §8.7 says the click *selects*. The manipulator is the front-most object of the selection whose fill is a gradient or texture. | no (a selection) | no |
| The copied mapping | The kernel's tool memory (`colour.fillMapping.get {toClipboard: true}`, M2) | no | no |
| A drag's preview matrix | Not stored. Each move asks the kernel for the commands the release would send, as a dry run (the bone and motion previews' form, rulings F-62 and F-131), so the held matrix is the released one by construction. | — | — |

The window keeps no copy that an agent's command would not change. An agent selecting objects with
`draw.selection.set` moves the manipulator. An agent's `colour.fillMapping.set` moves the handles at the next
scene answer.

## 3. The gesture: press, drag, release

- **Targets are fixed by id at the press** (the gesture rule: E-23, E-28, E-32, E-82 item 4).
  - The press records the selected object's id, its drawing, its colour, its kind and its matrix at that moment.
  - The press also records which handle it hit.
  - At release the kernel reads the object again. If it is gone, its colour kind has changed, or its matrix is not
    the one recorded, the gesture is refused with `gesture.targetChanged`, a visible line and nothing sent. This is
    the code the other tools use.
- **Click or drag:** `gesture::is_click_path` decides (F-137), in the one place it is decided.
- **A click** (anywhere, on or off a handle) sends `draw.selection.set {drawingId, by: "ids", ids}`. `ids` is the
  front-most object under the point whose fill is a gradient or texture, by the final renderer's draw order, front
  last. When there is no such object, `ids` is `[]`: the manipulator goes, and nothing else changes.
- **A drag starting on a handle** of the shown manipulator sends one command at release:
  `colour.fillMapping.set {drawingId, objectIds: [id], mapping: {matrix}}`. The matrix comes from §4.
  - The command uses the `matrix` form whatever the kind, so the radial second axis (elliptical) and the texture
    skew can be expressed.
  - If the matrix equals the stored one, nothing is sent: no step, no event.
- **A drag that does not start on a handle** sends nothing. The window shows no feedback for it. 03 gives such a drag
  no meaning. This is the interim, logged "not a stop" (F-69).
- **Hit radii, in view pixels:**
  - point handles use `gesture::HANDLE_PX` (6);
  - the texture frame's rotation zone uses `gesture::ROTATE_PX` (18), outside each corner;
  - the linear axis and the texture frame's inside count as "move", ranked below every point handle.
  - The handles are tested front to back: point handles first, then rotation, then move.
- **Locked and hidden drawings** follow the one person rule (D-69, D-73):
  - a click selects;
  - a drag on a locked drawing's handle is refused at release, with the command's own `drawing.locked`, and nothing
    changes.
- **Bounds** (E-31, F-127):
  - every sample coordinate is bounded by `gesture::MAX_COORD`, as for every tool;
  - each axis of a result matrix keeps a length of at least `gesture::MIN_SCALE` drawing units, so the matrix never
    collapses;
  - arithmetic saturates;
  - a non-finite result is refused with `arg.invalid` before anything is sent.
- **As built (C7.1a).** The window's press is recorded by the host call `fill_press {view, x, y, modifiers?}`
  (`{grabId, handle, objectId}`), kept with the scene presses' numbering (the newest eight), and sent with the release
  through `pointer_in_window_grab`; `scene_abort` drops it. A headless `pointer` call takes the press at its first
  sample. The refusal of a changed target carries `reason: "captureLost"`, and an unknown grab `reason: "unknownGrab"`,
  as the scene tools' do. A click selects what was under the press.

## 4. Handles and the matrix after a drag

Write the stored matrix as `M = [a, b, c, d, e, f]`: unit `(u, v)` goes to `(a·u + c·v + e, b·u + d·v + f)`. Its axes
are `X = (a, b)` and `Y = (c, d)`, and its origin is `O = (e, f)`. The unit conventions are M2's (`colour::default_matrix`,
`drag_matrix`, SI-074):
- linear: the position runs along unit `u`, and the axis is the unit square's middle line `v = 0.5`;
- radial: the unit square's centre `(0.5, 0.5)`, with radius `|X|/2` along X;
- texture: the image fills the unit square, row 0 at `v = 0`.

`p` is the drag's release point in drawing space and `q` the press point. Constrain is Shift; alternate is Alt or
Option. Both are held at the press. A handle moves by the drag `p − q`, not to `p`: a press anywhere within the hit
radius does not make the handle jump to the pointer. A drag that ends where it began gives the stored matrix itself, so
nothing is sent (built in C7.1a; the table's "to `p`" reads "by `p − q`").

| Kind | Handle (drawing point) | Drag | New matrix |
|---|---|---|---|
| Linear | start `S = M(0, 0.5)` | the start moves to `p`; the end stays | `X' = E − p`; `Y'` = `X'` turned a quarter (the same turn as `drag_matrix`), keeping the old ratio `|Y|/|X|`; `O' = p − Y'/2` |
| Linear | end `E = M(1, 0.5)` | the end moves to `p` | as above with `S` fixed and `X' = p − S` |
| Linear | the axis (within `HANDLE_PX` of segment `S–E`, not on an end) | move | `O' = O + (p − q)` |
| Radial | centre `C = M(0.5, 0.5)` | move | `O' = O + (p − q)` |
| Radial | radius `R = M(1, 0.5)` | resize and rotate about `C` | the rotation and scale taking `R − C` to `p − C` are applied to `X` and `Y`; `O'` keeps `C` fixed |
| Radial | second axis `T = M(0.5, 1)` | scale along `Y` only (elliptical) | `Y'` = `Y` scaled by `((p − C)·Ŷ) / |T − C|`, at least `MIN_SCALE` long; `X` is unchanged; `O'` keeps `C` fixed |
| Texture | corner `M(0,0)`, `M(1,0)`, `M(0,1)`, `M(1,1)` | scale about the opposite corner | each axis is scaled by the drag's component along it; with constrain, one factor (the larger) for both, and at least the factor that keeps the shorter axis `MIN_SCALE` long, with its sign (ruling G-16 item 10) |
| Texture | side midpoint `M(0.5,0)`, `M(0.5,1)`, `M(0,0.5)`, `M(1,0.5)` | stretch the axis across the side, about the opposite side | that axis only; with alternate, skew instead: the other axis gains the drag's component along the side |
| Texture | rotation zone outside a corner | rotate about the frame's centre `M(0.5,0.5)` | both axes are turned by the angle from `q − centre` to `p − centre`; with constrain, the angle snaps to 15° steps |
| Texture | inside the frame | move | `O' = O + (p − q)` |

The skew modifier: 03 names one but does not say which key. Alternate is the only free one on the side handles,
because constrain keeps proportions on the corners. This is the interim, logged "not a stop" and settled in UX
design (03 line 1113).

The formulae live in one kernel function, `fill_drag(kind, M, handle, q, p, mods) -> [f64; 6]`. Both the release and
the preview's dry run call it (§2), and the C7.1b window draws the handles from the matrix the scene answer carries,
never from a formula of its own.

## 5. What the window draws (C7.1b; the kernel part is the data)

- **The scene answer** gains an overlay record, `fillMapping`: `{drawingId, objectId, kind, matrix, locked}`. It is
  present only while Edit Texture is the active tool and the selection has a gradient- or texture-filled object.
  The handle points are derived from `matrix` as in §4. `docs/canvas-format.md` gains it in a new minor form; the
  kernel part writes the record and its documentation.
- **The overlay is a manipulator, not part of the picture.** The fill itself is drawn by the existing gradient and
  texture slots, with M4's stated tolerance against the final renderer. G-7 (a) applies to a texture past the
  device's largest side.
- **The context menu** adds *Copy Fill Mapping* and *Paste Fill Mapping* while the tool is active, on the existing
  one context-menu component.
  - Copy sends `colour.fillMapping.get {objectId, toClipboard: true}`. It is enabled when the manipulator is shown.
  - Paste sends `colour.fillMapping.set {objectIds: <the selection>, mapping: "clipboard"}`. It is enabled when a
    mapping was copied and the selection is not empty.
  - Disabled rather than hidden, each with its reason.
- **Keys:** none of its own. Escape during a drag cancels it, as for every tool. The temporary-select modifier is
  `effective_tool`'s.

## 6. Tests

**Kernel, C7.1a: the `c71_gesture` binary, modules `c71a_*`, in `check properties`.**
- **Three ways, kernel side** (D-32, E-85 item 2):
  - for each row of §4's table, the gesture's samples go through the interpreter's applied replay
    (`common::applied_replay`) on a fixture of their own;
  - the result must equal `colour.fillMapping.set {mapping: {matrix}}` called directly on another fixture;
  - the plan, the envelope outcomes and `colour.fillMapping.get`'s answer are compared;
  - the fixture's objects are painted first with a linear gradient, a radial gradient and a texture.
- **The formula against hand-worked tables.** Each handle on an axis-aligned matrix gives the expected matrix, and
  each constrain and alternate row is checked. Drags that would collapse an axis are held at `MIN_SCALE`.
- **Click:**
  - the front-most gradient or texture object is selected;
  - a solid object, an unpainted zone and empty space select nothing (`ids: []`);
  - `draw.selection.get` agrees with the overlay record (one state, one answer).
- **The gesture rule:**
  - the object is recoloured solid between the press and the release (in the replay, by a command between two
    pointer calls): refused `gesture.targetChanged`, nothing sent, and the matrix unchanged;
  - the object's matrix is changed by an agent between the press and the release: the same refusal.
- **One step:** a drag is one step "Edit Fill Mapping". A drag back to the start sends nothing, so there is no step.
- **Locked:** a handle drag on a locked drawing is refused with `drawing.locked` and changes nothing.
- **Bounds:** coordinates at `MAX_COORD` are accepted and one past it refused, at the pointer call's, the press's and
  the preview's validation (JSON has no non-finite number). A result axis is held at `MIN_SCALE` (the formula tests).
- **The preview equals the release:** the dry run of the commands at a mid-drag point gives the matrix the release
  at that point commits. The preview is the host call `fill_preview {grabId, x, y, samples?}` (`{commandId, matrix}`).

**As built (C7.1a):** `crates/executor/tests/c71_gesture.rs`, module `c71a_edit_texture`: `formula` (5 tests),
`three_way` (13 rows), `rules` (7 tests). The overlay record is `docs/canvas-format.md` §20 (form 1.10).

**Window, C7.1b:**
- D-39 rows in the OS and MCP forms for every handle;
- the held picture equals the released one, with selection marks;
- the window's commit joins the three-way script family.

These are listed here so that the kernel data serves them.

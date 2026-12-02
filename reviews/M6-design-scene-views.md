# M6 C6.1 design note 1: the Top and Side views (mapping, composition, pointer)

Status: before code (C6.1a kernel; §7 is C6.1b's window part). Plan `reviews/M6-C6.1-plan.md` §6. Builds on the M4
notes `M4-design-views.md`, `M4-design-camera-view.md`, `M4-design-pointer.md` and `docs/canvas-format.md` §11. Spec
issue SI-227 (the scale and the readings), SI-228 (the slots).

## 1. What the spec says

- 05 §3.1 lines 300-309: the Camera, Top and Side views are canvas views like the Drawing view; any view window switches
  between the four types; generic navigation (01 §6.5) applies to all; each window keeps two view-state slots A and B
  (type, zoom, pan, rotation) and *switch active view* swaps them.
- 05 §3.3 lines 330-337 (Top): orthographic from above; screen right = +X (E), screen up = −Z (B), so the camera is
  toward the bottom looking up; elements appear as horizontal line segments covering their world X extent at their
  world Z depth (cels edge-on); the camera as a symbol with its horizontal FOV wedge, whose edges carry handles (§12.4);
  motion paths projected onto X/Z; the selection highlighted. Uses: depth placement, moving and animating the camera.
- 05 §3.4 lines 339-343 (Side): from the right; screen right = −Z (B), screen up = +Y (N); the camera at the left
  looking right; the same content projected onto Z/Y; the wedge shows the vertical FOV.
- 05 §3.5 lines 345-360: a drag changes only the two visible axes (Top X/Z, Side Z/Y); arrow nudges along the view's
  axes, 1 view pixel in fields, ×10 coarse; the 3-pixel drag threshold; pick tolerance 4 view pixels and the pick
  priority; pickable items; the cursor shows the operation.
- 05 line 1234 `anim.view.coords.get {viewId, points, from: "scene"|"view", depth = 0}`; 05 line 1233 `anim.view.get`;
  11 §7.6 line 354 `pointer {view, space: view|drawing|scene|camera}`.

## 2. The mapping (`ortho_view.rs`, `scene_mapping.rs`)

**Plane coordinates.** Each orthographic view has a 2-D document space in fields, y up, as the Drawing view and the
Camera view have (so pan, zoom and rotation are the same `ViewTransform` and `doc_to_view_matrix`):

| View | plane u (right) | plane w (up) | the axis it does not show (depth) |
|---|---|---|---|
| Top | X | −Z | Y |
| Side | −Z | Y | X |

`scene_to_plane(p) = (p.x, −p.z)` (Top), `(−p.z, p.y)` (Side); `plane_to_scene(u, w, depth) = (u, depth, −w)` (Top),
`(depth, w, −u)` (Side). `plane_to_view = doc_to_view_matrix(transform, size, ppf)` with **ppf = the project's camera
output width ÷ 12** (SI-227: at zoom 1 a field has the size the Camera view gives the table plane through the default
camera; 05 §1.2), so a person switching between the views sees comparable sizes. The view's centre starts at the plane
origin (the scene origin).

**`SceneMapping`** is `Camera(Chain)` or `Ortho(Ortho)` with:

| Method | Camera (M4, unchanged) | Ortho |
|---|---|---|
| `scene_to_view(p: [f64; 3]) -> Option<Point>` | projection through the camera, `None` behind the near plane | `plane_to_view(scene_to_plane(p))`, always `Some` |
| `view_to_scene(v, depth) -> Option<[f64; 3]>` | the plane Z = depth (M4's `anim.view.coords.get` rule) | `plane_to_scene(view_to_plane(v), depth)` |
| `delta_to_parent(cx, node, a, b) -> (dx, dy, dz)` | M4's `parent_delta` at the node's depth (dz = 0) | the view delta through the inverse linear part to plane, to world (Top: `(du, 0, −dw)`; Side: `(0, dw, −du)`), to the parent's linear inverse; a vector, never a difference of converted points (D-28's note) |
| `visible_rect()` | the view's corners at the table plane | the view's corners in plane coordinates |
| `pixels_per_field()` | the chain's | ppf × zoom |

Every path that maps a scene view takes the mapping from one function, `scene_mapping::of(cx, w)`, which builds the
chain for a Camera view and the ortho mapping for a Top or Side view. The Camera arm is the M4 code moved, not
rewritten: the C4.3 tests (`c43.rs`, the reviewer's) must give the same answers bit for bit.

**What leaves the M6 C6.1 refusals** (`camera_view::staging_owner`): `canvas_scene` for a Top / Side window (§3),
`anim.view.coords.get` (§5), `view.coordinates.convert` with `scene` (`from`/`to: "scene"` maps the plane at depth 0;
`drawing` refuses in Top / Side: there is no drawing plane there), `inspect.hitTest` with a Top / Side `view` (the pick
of §4), the scene-tool gestures and `pointer` (§6). **What keeps refusing** in a Top / Side view, with a new message
that names the reason instead of a milestone (`inspect.notApplicable`-style refusal `arg.invalid` with
`details.viewType`): drawing tools and `draw.viewMapping.get` (05 line 322 makes drawing tools a Camera and Drawing view
matter), `view-space` addressing for drawing commands (`camera_view::addressing`), the Camera-view `drawing` and `camera`
pointer spaces.

## 3. The composition (`canvas_scene`, form 1.3; normative text in `docs/canvas-format.md` §12)

A Top / Side window's answer has `viewType: "top" | "side"`, `frame`, `background` (the scene background colour with
`display.sceneBackground.stagingViews`, as the Camera view), `grid` absent (the field guides are camera-frame guides,
02; a Top / Side grid is not specified), `entries: []` (no drawing geometry is loaded: cels are seen edge-on),
`ortho: {planeToView: matrix, pixelsPerField}` and the records:

- `segments`: one per element the render list has in the scene with a drawing and bounds, verdicts Drawn, OutOfFrame,
  BehindCamera (the Top / Side views show the whole scene, not the camera's frame), plus a Hidden one kept by the
  selection (02 §10.7, as the Camera view's D-85 rule); each `{elementId, outline: [4 points], selected, locked,
  current}`: the four corners of the drawing bounds through the element's world matrix, projected to the plane and
  mapped to view pixels. For a cel facing the camera the four points lie on a line (the "horizontal line segment" of
  05 line 334); for a cel rotated in depth they are a quadrilateral; the window draws the polygon's outline either way.
  Order: the render list's back-to-front order (the front-most is drawn last and picked first).
- `cameras`: each camera of the scene `{elementId, current, position: point, wedge: [left edge end, right edge end],
  handles: [point, point], selected}` in view pixels: the camera's world position on the plane, the wedge edges at a
  fixed length of 2 × the camera distance (fields) along the FOV edges (horizontal FOV in Top, the vertical FOV
  `2·atan(tan(h/2)·H/W)` in Side, 05 §2.6), the handles at the edges' ends. The wedge is drawn in C6.1; its handles are
  dragged in C6.2 (plan question 3).
- `overlays`: the shared overlay object of design note 2 §5 (paths, motion points, frame markers, pivot paths, ghosts,
  arms, pivots, the selection box in view pixels, the tool's furniture), the same members in all three scene views; in
  the Camera view they extend the form 1.1 `overlays` (in camera output pixels there, as the existing members).

The window computes no projection (CV3 extended): every point arrives in view pixels (Top / Side) or output pixels
(Camera) with the matrix that maps them. The answer is built from the same render list a render builds (CV1 extended
as **CV6**: each segment's points equal `anim.evaluate`'s world bounds corners at the frame mapped through
`anim.view.coords.get`, a test).

## 4. Picking in the Top and Side views

The pick priority of 05 §3.5 (design note 2 §3) over the Top / Side records: the current tool's handles; motion points;
frame markers; paths; element segments (distance from the view point to the polygon's outline ≤ 4 px, front-most
first); the camera symbol (a disc of 8 px around the camera position, and its wedge edges within 4 px). Locked
elements are not picked (05 §6.6); hidden ones offer no target unless kept by the selection (D-79).

## 5. `anim.view.coords.get`, `anim.view.get`, the slots

- `anim.view.coords.get` in a Top / Side view: `from: "scene"` maps `{x, y, z}` (a missing coordinate of the two shown
  is refused `arg.invalid`; the depth axis is ignored); `from: "view"` answers `{x, y, z}` with the depth axis set to
  `depth` (Top: y = depth; Side: x = depth; SI-227). The Camera view keeps M4's behaviour.
- `anim.view.get {viewId}`: `{type, zoom, pan: {x, y}, rotation, visibleRect, slot}`: `pan` is the view transform's
  centre (document point at the view centre: drawing units, camera space or plane coordinates by type), `rotation`
  the view rotation, `visibleRect` the axis-aligned box of the view's corners in that document space, `slot` `"A"` or
  `"B"`. For a Drawing view too (05 says "a scene view"; 01's view windows are one family; the Drawing view answers
  its own space).
- **Slots (SI-228).** `ViewWindow` gains `slots: [Option<Slot>; 2]` (`Slot {ty, transform}`) and `active_slot`. A plain
  type switch (`view.type.set {type}`, `anim.view.type.set`) first stores the current `(ty, transform)` in the
  *other* slot, then shows the new type in the active slot with that type's last transform (M4's per-type memory).
  `anim.view.slot.select {slot}` stores the current state in the active slot and restores the chosen one (`other` by
  default; choosing the active slot restores it, a no-op); a first use with the other slot empty copies the current
  state to both (05 line 308). `view.type.set {type: "previous"}` is `anim.view.slot.select {slot: "other"}`. So M4's
  behaviour (previous returns to the type before, with its zoom, pan and rotation) is the same state seen two ways; the
  reviewer tests that pin `previous` are run first (the search rule) and must still pass.

## 6. `pointer` and the gesture kernel in the Top and Side views

`pointer {view}` accepts a Top / Side window. Spaces: `view` as given; `scene`: the event's `x`, `y` are the plane's
visible axes in scene values (Top: X and Z; Side: Z and Y), mapped with `scene_to_view` (SI-227); `drawing` and
`camera` refuse (`arg.invalid`, `details.viewType`). A press captures the mapping (the `Ortho` value, as the Camera
view's press captures the chain: G3 of the gestures note), every sample is mapped with it, and the gesture record names
it so a replay reproduces it (the three ways, design note 2 §7). The drawing family never runs in a Top / Side view: a
press with a drawing tool active acts as the scene family's Select (the view shows no drawing to edit) — the window
shows the scene tools there, so the person's press is the scene family's; an agent's `pointer` with a drawing `tool` in
a Top / Side view is refused `arg.invalid`.

## 7. The window (C6.1b; before its code in `reviews/M6-design-staging-window.md`)

`PanelBody` shows `CanvasView` for every view window (the Top and Side placeholders go). `CanvasView` follows
`viewType`; a Top / Side answer is parsed (rules R11-R14 in `docs/canvas-format.md` §12.5) and drawn by `ortho.ts`:
the background, segments (thin lines, the selected in the highlight colour, the locked dimmed), cameras (symbol, wedge,
handles), then the overlays; through `planeToView` composed with nothing (the points are already in view pixels) — the
window applies only the device-pixel ratio. A pan or zoom redraws from a new answer (the kernel's view state); between
the command and the answer the canvas shows the previous picture transformed by the pending view change (as the Camera
view does today).

## 8. Invariants (one builder test each, `crates/executor/tests/c61_views.rs`)

- **V-T1** The Camera view's answers, `anim.view.coords.get`, `view.coordinates.convert` and the gestures are unchanged
  by the move to `SceneMapping` (the C4.3 fixtures, byte-equal answers).
- **V-T2** Top / Side: `scene_to_view` and `view_to_scene` round-trip; the axes and signs are 05 §3.3-§3.4's (+X right
  in Top, +Z down in Top, −Z right in Side, +Y up in Side) at zoom 1, rotation 0, centre 0.
- **V-T3** (CV6) every segment equals the world bounds corners of `anim.evaluate` mapped by `anim.view.coords.get`.
- **V-T4** pan, zoom and rotation change `planeToView` as `doc_to_view_matrix` says; `anim.view.get` reads them.
- **V-T5** the slots: a type switch then `previous` restores type and transform; `slot.select` and `previous` reach one
  state; a first use copies to both.
- **V-T6** the refusals that remain name the view type; the M6 C6.1 milestone message is gone from every path.

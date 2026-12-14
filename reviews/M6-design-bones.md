# M6 C6.3a design note 11: bones and skeletons in the kernel (05 §13; the C6.3 plan, rulings F-92 to F-98)

Builder: Claude Opus 5.5. Written before C6.3a's code (the standing rule). It covers the kernel half of
`reviews/M6-C6.3-plan.md`: the structure in the document, kinematics, the 16 commands, skinning in the kernel, the bone
tools in the gesture kernel, the scene answer's bone overlay, E4's bone part, and the tests. How the window draws a
deformed skin is design note 12 (`reviews/M6-design-skinning.md`, F-92 item 1), written before the window code and
before its canvas-format section.

## 1. The structure in the document (what exists, what C6.3a writes)

- **A skeleton** is an element of type `skeleton` with a `SkeletonBlock` (05 §13.6: bone colour, show track / root /
  bones / influence, vector quality, deformation enabled) and a peg's transform (its static values and channels: the
  skeleton node moves like a peg, 05 §13.1).
- **Its two groups** are effect-parameter elements under it with the slots `bones` and `skin` (`ParamSlot::Bones`,
  `ParamSlot::Skin`, model `element.rs`). They are the bone group and the skin group of 05 §13.1 and A's
  `{boneGroupId, skinGroupId}`.
- **Bones** are elements of type `bone` with a `BoneBlock` (rest `{x, y, rotation, length}`, influence `{type,
  lengthRadius, widthRadius, region}`). A chain is the element hierarchy: a chained bone's parent element is its parent
  bone; a root bone's parent is the bone group. Creation order is the group's order, front first (05 §13.1).
- **Skin elements** are drawing and image elements whose parent is the skin group.
- **The persisted format does not change** (F-98 item 4): every block above is already in the model and in data format
  10 (line 454; §4.6). C6.3a writes only values the format already has. The handoff states this with a test that a
  C6.2-era file opens unchanged.

## 2. Kinematics (`crates/anim/src/bones.rs`; 05 §13.2)

- **Channel values are absolute.** A bone's `bone.x`, `bone.y`, `rotation` and `bone.length` at a frame are its keys'
  values, or its rest value where the channel has no keys (05 line 935: "A channel with no keys uses the rest value").
  The bone's own bar (start, duration, loops) maps the scene frame to its local frame, as for any node (05 §8.4).
- **The bone matrix, in skeleton space:**
  - a root bone: B = T(x, y, 0) · R(θ), θ from the skeleton's +X axis;
  - a chained bone: B = B_parent · T(L_parent, 0, 0) · R(θ), θ relative to the parent's direction; its position
    channels are not used;
  - root (0, 0) to tip (L, 0) along the bone's local +X.
- **World:** W(skeleton) · B, with W the skeleton node's world matrix from the existing evaluator.
- **Rest matrices** are the same formulas over the rest values only (skinning's B_i,rest, §4).
- **`anim.evaluate` covers bones** (closing SI-097's refusal): `local` is B, `world` is W · B, `bounds` the root-to-tip
  segment's box, `screen` through the camera as for other nodes. The evaluator memoises per (document revision, frame)
  as it does for nodes (F-29's rule: work on what changed).
- **A chained bone's position channels:** keying or setting them is refused with `anim.boneChained` (05 line 1156) by
  `anim.bone.pose.set` and `anim.bone.rest.set` (rest x / y of a chained bone are refused the same way: they are not
  used). `anim.transform.set` on a bone stays refused (bones are posed with `anim.bone.*`), its message unchanged.

## 3. The commands (A lines 517-523, 599-607; D-57: no row changes)

Each has its schema from the row, examples, a precheck that is the handler's checks (D-35), availability rows, and the
argument sweep. Undo labels follow the existing pattern ("Create Bone", "Pose Bones", ...).

| Command | Rules (05 §13) | Refusals beyond the common ones |
|---|---|---|
| `anim.skeleton.create` | a skeleton with its two groups, under `parentId` or at the scene's top; `skinIds` moved into the skin group keeping their world placement | `element.notFound`; a skin element that is no drawing or image (`ref.wrongType`); `element.templateEditRestricted` |
| `anim.skeleton.delete` | removes the skeleton, its groups and bones; `keepSkin` moves the skin elements out to its level keeping their world placement, else deletes them | `ref.wrongType` |
| `anim.skeleton.get` | 05 §19.4's `Skeleton` at a frame (rest and current values, root and tip in world) | — |
| `anim.skeleton.set` | the `SkeletonBlock` members given | `arg.invalid` |
| `anim.skeleton.skin.add` / `.remove` | into / out of the skin group (out: to the skeleton's level), world placement kept | `ref.wrongType`; `anim.busyDeforming` (§4.4) |
| `anim.skeleton.restPose.apply` | keys every bone's channels with its rest values at the frame, or at every frame where any bone of the skeleton has a key (05 line 936) | — |
| `anim.skeleton.root.select` | selects the skeleton of the current (or `fromId`) bone or skin element in the staging context | `anim.notFound` (no skeleton above) |
| `anim.skeleton.deform.get` | §4's deformation of given rest-space points with their normalised weights | `anim.busyDeforming` never (a query computes or reads the weights it needs) |
| `anim.bone.create` | a bone chained to `parentBoneId` (its root at the parent's tip; `root` refused) or freestanding at `root`; rest from root and tip; influence `infinite`; name "Bone N" | `anim.notFound`; `arg.invalid` (zero length: tip at root) |
| `anim.bone.delete` | removes bones; `children: reparent` hands each child chain to the deleted bone's parent (keeping world rest pose), `delete` removes the subtree | — |
| `anim.bone.rest.set` | the rest values given; rest x / y on a chained bone refused | `anim.boneChained`; `arg.invalid` (length ≤ 0.01) |
| `anim.bone.pose.set` | keys at the frame per bone; `rotationSpace: skeleton` converts to the bone's local angle | `anim.boneChained` (x / y on a chained bone) |
| `anim.bone.reach.apply` | `ik`: CCD to `target` (§5); `fk`: `rotationDelta` with follow-through (§5); keys `rotation` of every changed bone; `{reached, error}` | `arg.invalid` (a mode's member missing) |
| `anim.bone.influence.set` | type, radii, region (a polygon of at least three points, in rest space) | `arg.invalid` |
| `anim.bone.parent.set` | onto a bone: the chain becomes its child, the root snaps to its tip, the rest rotation converted so the direction is kept; `null`: a root bone keeping its rest position and direction | `anim.hierarchyCycle` |

Where a row cannot express what 05 needs, a spec issue is raised and the interim built under F-69 (F-98 item 1).

## 4. Skinning in the kernel (`crates/anim/src/skin.rs`; 05 §13.3)

### 4.1 The algorithm, step by step, as 05 writes it

1. D_i = B_i,current · S(L_current ÷ L_rest, 1) · B_i,rest⁻¹ (the stretch along the bone only).
2. Weights per skin point p in its rest position (skeleton space), d_i the distance from p to bone i's rest segment:
   - `infinite`: w_i = 1 ÷ (d_i² + 0.01)²;
   - `elliptical`: the ellipse centred on the rest midpoint, a = length radius along the bone, b = width radius across
     (defaults 0.75 × and 0.35 × rest length); q = √((x′/a)² + (y′/b)²); w_i = (1 − q)² if q < 1, else 0;
   - a custom region (replacing the ellipse): inside, w_i = 1 ÷ (d_i² + 0.01)²; outside, 0.
3. Weights normalised to sum 1; a point of total weight 0 is not deformed (it moves rigidly with the skeleton).
4. p′ = Σ w_i · D_i · p, then the skeleton's world transform.
5. Discretisation: a vector drawing's Bézier segments sampled 4, 8, 16 or 32 times by the vector quality (low, medium,
   high, highest); a bitmap triangulated on a regular grid of 1/8, 1/16, 1/32 or 1/64 of its larger side.
6. An element with *deformable* off moves rigidly with the skeleton; deformation off per skeleton draws the skin
   undeformed (and rigid).

### 4.2 What is computed once and what per frame

- **Once per (skeleton revision, skin drawing revision, quality):** the discretised geometry (step 5) and each point's
  weights (steps 2 and 3). They depend on the rest values, the influences and the drawing only, so posing never
  recomputes them. They are cached by that key, bounded in memory, and charged to the work account.
- **Per frame:** the matrices D_i (step 1, one per bone) and the sum (step 4).
- This split is the one design note 12 sends to the window (F-92 (B)): the window gets the once-part and the per-frame
  matrices and applies step 4. The kernel applies the same step for renders, exports, the hit test and
  `anim.skeleton.deform.get`, so one implementation of steps 1-3 and 5 exists (F-92 item 2).

### 4.3 Renders and exports

The renderer (`tt-render`, 09) draws a skin element's deformed geometry: the render-list compiler (06 §6) receives the
deformed discretised paths (vector) or the deformed textured mesh (bitmap) in place of the element's own. A skinned
case joins `raster determinism` (all three systems).

**As built (step 3, `commands/render_skin.rs`):**
- **Which elements.** An element is drawn deformed when it is in a skeleton's skin group, is deformable, and its
  skeleton's deformation is on. Otherwise it is drawn rigidly: its world matrix already includes the skeleton's.
- **Deformable on joining.** 05 line 583 says "Deformable | bool | on for skin-group members". An element entering a skin
  group (`anim.skeleton.create`'s `skinIds`, `anim.skeleton.skin.add`) is made deformable in the same step. Leaving
  the group keeps the flag. Built on the proposal (F-69), not a stop.
- **Vector geometry.** The drawing's items are built in drawing units as for any element. Each point is taken into the
  skeleton's rest space (W_skeleton⁻¹ · W_element), deformed, and drawn on the skeleton's plane. Every segment is
  sampled by the quality, straight ones too (a degenerate Bézier), so a straight edge bends with the skin.
- **Bitmaps.** An image paint is triangulated on the quality's grid over the image. Each triangle is filled with the
  image under the affine map that its three deformed corners fix.
  - Triangles sharing an edge inside a pixel would each cover it in part, and the two partial covers composite to less
    than the image (the conflation of antialiased edges): an 8 × 4 image drew 35 % too pale.
  - So each shared edge is moved out by 0.75 output pixel, and neighbours overlap under their own maps. The image's
    border edges stay, so nothing spills past it. The test image then draws exactly.
- **Gradients and textures follow their swatch's *deformable* flag (03 §7.5).** An earlier version of this bullet kept
  every such fill rigid and said 05 does not say how a paint follows a deformed shape. 03 §7.5 does, and that was
  found while writing the C6.3a handoff:
  - **Off:** "the fill keeps its undeformed mapping and the deformed shape moves over it". Its unit square stays
    through the element's rest placement; only the geometry deforms.
  - **On:** "the fill warps with the deformed geometry". The fill's rings are triangulated in rest space, and each
    triangle is drawn at its deformed corners with the paint's unit square carried by the affine map those corners fix,
    as a bitmap grid's triangles are (shared edges grown alike). A vertex the triangulation adds where rings cross gets
    weights of its own.
  - The flag comes from the render list's tags (each item's colour), so it is part of the colours in the key (design
    note 12 §3).
  - Tests: `c63a_skin_render`, "a_gradient_whose_swatch_is_not_deformable_keeps_its_mapping" (the fixture's Sky) and
    "a_gradient_whose_swatch_is_deformable_warps_with_the_skin" (its Glow, each pixel against the undeformed render at
    the rest place; it fails with the warp switched off).
- **Strokes deform as their outline** (design note 12 §1): the stroke's line is sampled by the quality, its round-capped,
  round-joined pieces are built, every point deformed, and the pieces filled (each turned counter-clockwise again, so a
  fold cannot cancel their union). A stretched bone thickens a line along its length, as the view will draw it.
- **The render list's box** of a deformed element is its bounds' edges deformed (sampled at the quality's rate), so the
  frame verdict and the inspection read the deformed place.
- **The weights cache** (§4.2) is per thread, keyed by the pose's rest signature (the skeleton, each bone's rest frame
  and zone, in order) and the point's exact rest place. It keeps the four most recent signatures, each bounded to
  2^20 points. A pose change reuses the weights; a rest or zone change gathers them again.
- **The geometry kept per key** (§4.2, built for F-96's per-frame budget): a render list keeps, per thread, the eight
  most recent skins' rest-space geometry (each point once, with its weights, and the fills, outline pieces and grids as
  point indices), under the skin's key (design note 12 §3). A frame at a new pose only sums each point's deformation
  and builds the paths from the deformed points. The first receipts (geometry and weights rebuilt from the walk each
  frame) gave 4.45-4.77 ms on the efficiency cores against the 4 ms bound; with the kept geometry, 2.95-3.06 ms in four
  receipts of five (the handoff has all five).
- **The key covers the colours and the opening.** A render's paints are resolved colours, so the key holds the palette
  stamp and the scene's palette styles (design note 12 §3). Revisions repeat across a reopen (C61A-R1S-04), so a kept
  geometry also names the drawing it was built from (a weak reference to the document's allocation, which every edit
  and every opening makes anew, and which cannot be reused while it is held): a reopen at the same revision with other
  content builds again (test `c63a_skin_render`).
- **Not yet:** nothing of §4.3. The job for long weight computations (§4.4), hit testing on the deformed skin and the
  skinned raster golden are built (see their sections and the handoff).
- **Determinism.** All the bone and skin maths use `tt_anim::num`'s functions (ADR-0019). Run 47659979826's macOS
  check found std's `atan2` / `hypot` giving `anim.bone.reach.apply` a different last bit.

### 4.4 Long weight computations (F-93)

- A weights computation estimated over the frame budget runs as a cancellable job (01 §9: progress in the status bar).
- Until it ends, operations that change the skeleton's skin content answer `anim.busyDeforming` (05 line 1160): skin
  add or remove, and edits of the skin drawings.
- Posing never waits: the weights do not depend on the pose.
- While the weights are not ready, and after a cancel, the views draw the skin undeformed with a visible line saying
  so (not blank, not a stale deformation). Design note 12 says how.
- An export waits for the weights (as a job step); it never renders an undeformed skin silently.

## 5. Inverse and forward natural movement (05 §13.4)

- **CCD** (`ik`): over the bones from the dragged bone up to its chain root, at most 20 iterations, bones processed
  from the dragged bone toward the root, stopping when the tip is within 0.001 field of the target; lengths unchanged;
  keys `rotation` of every changed bone. `{reached}` says whether the tolerance was met, `{error}` the final distance.
- **Follow-through** (`fk`): a rotation change Δ of the dragged bone adds −Δ · 0.5ᵏ to the local rotation of each
  descendant at depth k (k = 1 for direct children); keys `rotation` of all changed bones.
- Tests compute both from 05's text in the test, with the sentence quoted (F-98 item 2).

## 6. The bone tools in the gesture kernel (05 §13.4; Camera view only)

One press with a recorded grab and one release command each (design note 2 §7), previewed through a dry run of the
release command (F-62's rule), as the Motion tool.

| Tool | Press grabs | Release |
|---|---|---|
| Bone creator | the press point (root; the selected bone's tip when one is selected and no new-chain modifier) | `anim.bone.create`; with an element selected and no skeleton active, `anim.skeleton.create {skinIds}` and the bone in **one undo step**, and a cancelled drag (Escape) leaves no skeleton (F-98 item 3) |
| Bone setup | the body (rotate), the round tip handle (length and rotation), the square root handle (root bones: move) | `anim.bone.rest.set` |
| Bone manipulator | the same handles | `anim.bone.pose.set` at the current frame |
| Natural movement, inverse | a bone's tip | `anim.bone.reach.apply {mode: "ik", target}` |
| Natural movement, forward | a bone's body | `anim.bone.reach.apply {mode: "fk", rotationDelta}` |
| Bone influence | an elliptical zone's handles; a custom region's vertices | `anim.bone.influence.set` |
| Bone parent | a bone, released on another bone or on empty space | `anim.bone.parent.set` |
| Scale tool on a bone | the bone's tip | `anim.bone.pose.set {length}` (05 line 440) |

- **The pick order** (05 line 355) puts "bone" after paths and before element content; the scene answer's furniture
  carries the bones' handles in view pixels for the window and the rows.
- **"Active skeleton"** for the Bone creator: the skeleton of the selected or current bone or skin element; otherwise
  none (a selected skeleton counts as its own). Raised as SI-247.
- **The new-chain modifier:** 05 names no key; interim the alternate modifier (as SI-237 did), raised as SI-246.
- A held bone-tool drag answers `gesture.targetChanged` at the release when its target changed (the existing rule).
- **A click** (C6.3 fix pass, ruling F-131 item 2) with any bone tool, the Bone creator included, and with the Scale
  tool on a bone's tip, is a selection click: the scene tools' rule (05 line 397). The bone the press grabbed, else
  the pickable bone whose tip, then body, lies under the press, replaces the staging selection (`edit.selection.set`,
  no undo step); the extend modifier toggles it. A click in empty space clears the selection, or with the extend
  modifier sends nothing. The creator's click creates nothing; it selects the bone the next one chains to.
  Tests: `c63b_bone_click.rs`.

**As built (step 4, `bone_gesture.rs`).**
- **Activation.** `anim.tool.set` takes the seven bone tools (F-2's refusal removed). They act in the Camera view
  only; in the Top and Side views a bone tool's drag does nothing.
- **The pick.** It reads each bone's root and tip at the frame through the skeleton's plane: the points
  `staging.bones` carries (§7). The order is:
  1. the active tool's handles of the selected bone (Setup and Manipulator: the root, for root bones, then the tip;
     Influence: an elliptical zone's two radius handles or a custom region's vertices);
  2. any bone's tip;
  3. any bone's body (4 view pixels).
- **The Bone creator.**
  - Chained to the selected bone (or current bone), or freestanding with the alternate modifier (interim, as
    SI-237).
  - The gesture is drawn at the frame's pose and the bone is made in rest space. So the release point is taken
    relative to the parent's frame now and put in its rest frame, and the new (unkeyed) bone shows its tip at the
    release point.
  - With no skeleton active and a drawing or image selected: `anim.skeleton.create` (at the element's level, the
    element in its skin, named "Skeleton N") and `anim.bone.create` naming it by path, in one batch, one undo step.
- **Bone setup** computes from the rest frames; the **Bone manipulator** from the frame's pose, keyed with
  skeleton-space rotations. Inverse and forward natural movement send `anim.bone.reach.apply`. CCD stops after 20
  iterations (05 line 974), so a far target may be met within a pixel or two, not exactly.
- **The gesture table** has the seven Camera rows; the parity battery drives each. The bone commands the gestures
  send are bound by them and no longer deferred; the others stay deferred to C6.3b.
- **The furniture.** The answer does not yet list the bone tools' handles in `furniture`: the current window refuses
  handle kinds it does not know (R12 of form 1.8). They come with C6.3b's window, which reads form 1.9. The kernel picks
  from the same root and tip points the overlay carries.
- Tests: `c63a_bone_tools.rs` (11), each expectation from the gesture's geometry in view pixels.

## 7. The scene answer's bone overlay (a canvas-format section first, F-56)

A new form of the scene answer (`docs/canvas-format.md` §19.6, form 1.9, written before the code) carries, for each shown skeleton: its
bones (root and tip in the view's overlay space, selected, chained), their handles for the active bone tool, the
skeleton root marker, and the influence zones when shown (05 §13.6 show influence; the envelope display option, 05
line 377). The deformed skin itself is design note 12's (F-92).

## 8. E4's bone part (11 §14 E4; SI-097; F-95)

C6.3a runs E4 numerically: body-part elements, pegs and a two-chain skeleton created by commands, posed with
`anim.bone.pose.set` at three keyframes, and `anim.evaluate`'s world transforms checked within 1e-6 against matrices the
test computes from 05 §13.2's formulas (not from the product's answer). C6.3b runs it interactively (F-95).

## 9. Tests

- Kinematics against matrices computed in the test from 05 §13.2.
- Each weight formula, the normalisation, a zero-weight point, the stretch along the length only, the discretisation
  counts per quality, the bitmap grid and deformable off, against values computed in the test from 05 §13.3's text,
  each with the sentence quoted (F-98 item 2).
- CCD's cap, tolerance, order and unchanged lengths; follow-through's −Δ · 0.5ᵏ.
- The parent tool's kept direction and its refused cycle; the Bone creator's one undo step and its Escape.
- Prechecks equal to handlers over every node kind (matrix); the argument sweep; availability rows; the search rule
  first (F-98 item 5): every reviewer test naming the 16 commands' `command.notImplemented`, the bone tools' F-2
  refusal or `anim.evaluate`'s bone refusal is run before the change and listed in the handoff.
- E4 numeric; a skinned raster determinism case; the budgets of plan §12 pinned both ways (F-96).

## 10. Order of work (F-97)

1. Kinematics and `anim.evaluate` for bones (everything stands on them).
2. The skeleton and bone commands.
3. Skinning in the kernel, its cache and the job (F-93), renders and exports.
4. The bone tools in the gesture kernel, the canvas-format section and the scene answer's overlay.
5. E4 numeric, the budgets, the C6.3a handoff (`reviews/M6-C6.3a-handoff.md`).

## 11. Questions

None that stop work. The spec issues likely (plan §16) are raised when met, from SI-245.

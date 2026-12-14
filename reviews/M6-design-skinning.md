# M6 C6.3 design note 12: the deformed skin in the interactive views (05 §13.3; ruling F-92 (B))

Builder: Claude Opus 5.5. Branch `m6-staging-animation`. Status: **proposed**; its formats are in `docs/canvas-format.md`
§18 (TTSK 1.0) and §19 (scene form 1.9). F-92 item 1 asks for this note to be
pushed before the window code and before the canvas-format section. It answers three questions:

- what the kernel sends once (the weights, and the rest-space points they belong to);
- what it sends per frame (the matrices D_i);
- exactly which geometry the window deforms.

Design note 11 §4 is the kernel half, and its §4.3 records what is built: renders and exports deform skin elements in
`commands/render_skin.rs`.

## 1. One discretisation, in the kernel

F-92 item 2: "The window deforms the kernel's own discretised geometry. It does not tessellate, sample curves or compute
weights."

- **The skin geometry** of a skin element is built once per key (§3) from the drawing's render items, the same items
  the final renderer draws (`draw_render::Builder`):
  - each point is taken into the skeleton's rest space (W_skeleton^-1 · W_element, in the skeleton's drawing units);
  - every segment, straight or cubic, is sampled by the skeleton's vector quality (4, 8, 16 or 32 samples a
    segment, 05 §13.3 step 5).
- **Fills.** Each fill's sampled rings are triangulated in rest space (the existing lyon fill, with the rings as
  polylines). Triangulating adds no point on a ring, so the mesh's boundary is the sampled outline, point for point.
- **Strokes** (pencil lines and the like) become their outline pieces in rest space (the existing `stroke_pieces`,
  round joins and caps at the quality's sampling), then are triangulated as fills.
- **Bitmaps.** An image is cut on the quality's regular grid (1/8, 1/16, 1/32 or 1/64 of its larger side, step 5)
  and carried as one mesh of the grid's vertices in the image's texture slot. A TTRD bitmap reference means the whole
  image's corners and cannot stand for a cell. The grid's image coordinates come with bitmap pixel transport (SI-137),
  in a later TTSK version. Until then the view draws the mesh in the image's mean colour, as it draws every bitmap.
- **The kernel's renders change to match, so one answer holds (F-92 item 3).** Today `render_skin` strokes a
  deformed centreline at a fixed width. It will deform the stroke's outline instead, the same outline the window
  deforms, so a stretched bone thickens a line along its length in the render as in the view.
  - This is the one change to step 3's renders. The render tests gain a stroked case.
  - Fills are unchanged: the render deforms the same sampled rings and then fills them.

## 2. What the kernel sends once: the skin payload

A new binary payload per skin element, **TTSK 1.0**, fetched by a new host command `canvas_skin` (as `canvas_load`
fetches a drawing's TTRD). Its layout goes in `docs/canvas-format.md` before the code (F-56). In outline:

- a header: the skin element, the skeleton, the drawing and its revision, the rest signature (§3), the vector
  quality, the bone count `B`, and the vertex count;
- the colour table and the mesh records of TTRD 1.0 (§3-§4 there), unchanged in layout: solid and gradient meshes (no
  bitmap reference). Their coordinates are rest-space skeleton drawing units, not the drawing's own;
- the weights: `B` × `f32` per vertex, in vertex order across the records. They are normalised as 05 §13.3 step 3 says, all zero for a point no bone reaches. They are dense: an
  `infinite` zone is never zero, so a sparse list would be as long. They come from `tt_anim::skin::weights`, the
  function `anim.skeleton.deform.get` and the renders use.

TTRD stays at 1.0 and the drawing's own payload is unchanged. A skin element drawn deformed loads TTSK instead.

## 3. When the payload changes

The key is the skin element, its drawing and revision, the element's rest placement in the skeleton
(W_skeleton^-1 · W_element at the frame, its exact bits), the rest signature (the skeleton and each bone's rest frame
and zone, in bone order) and the quality.

**As built:** the key also holds the colours, the palette stamp (as the scene answer's `paletteStamp`) and the scene's
palette styles. The payload's colour table and its gradient records carry resolved colours, and the kernel's renders
draw resolved paints, so a colour change must give a new key. No M6 command changes a palette (`colour.swatch.set` is
M7 C7.1); the test saves the skinned project twice, once with a swatch recoloured, and the two stamps differ
(`c63a_skin_render`). The kernel's own caches by key (the finished payloads here, the render list's kept geometry in
design note 11 §4.3) also name the drawing they were built from, as a weak reference to its allocation: revisions
repeat across a reopen (C61A-R1S-04), allocations do not while held. The stamp the window sees is the same across such
a reopen, as TTRD's drawing revision is; the window's loads follow TTRD's rule there (C6.3b).

- A pose change keys nothing: the weights do not depend on the pose (05 §13.3 step 2).
- A rest, zone, quality, drawing or placement change gives a new key, so a new payload.
- The scene answer names the key's stamp per skin entry (§4). The window loads a payload once per stamp, as it does
  per drawing revision.

## 4. What the kernel sends per frame: scene answer form 1.9

The section in `docs/canvas-format.md` (form 1.9) holds the details. In outline:

- **`skeletons`**: per skeleton with a drawn skin:
  - `id`;
  - `plane`: the skeleton's drawing units → camera output pixels, the same affine map the final renderer uses for the
    skeleton's plane (`plane_to_pixel`), so CV3 stands (F-92 item 5);
  - `d`: B matrices `[a, b, c, d, e, f]`, D_i in the skeleton's drawing units, in the payload's bone order (05 §13.3
    step 1).
- **A skin entry**: an entry (an occurrence, §11.3) whose element is drawn deformed carries
  `skin: {skeletonId, stamp, state}`:
  - its `matrix` is absent: `plane` takes its place after the deformation;
  - `state` is `ready` (the payload exists), `pending` (its weights are being computed, §5) or `cancelled`.
- **Undeformed skin elements** (deformable off, deformation off, or no bone) are ordinary entries with their own
  `matrix`, as today. Their world matrix already includes the skeleton's.
- **`skeletons` is sent whole** in every answer, as form 1.4 sends its small members: six numbers per bone. The heavy
  part, the payload, is already loaded once per key.

**The window's part** (C6.3b) is the one sum: each vertex p of a skin payload is drawn at
`plane · Σ_i w_i · D_i · p`, with p itself when every weight is zero.

- The WebGL back end does it in the vertex stage: the weights in a float texture, the B matrices as uniforms or a
  texture.
- The 2D back end does it per vertex before drawing.

Nothing else changes in how a mesh is drawn: the colour slots, gradients (their unit map applied to the rest-space
point, so a gradient follows the skin). A skin carries no bitmap reference (§1).

**Correction (C6.3a):** an earlier version said the window's gradient always follows the skin "as in the kernel's
render". At the time the kernel's render kept every gradient rigid, so the two disagreed, and neither honoured 03 §7.5.
A swatch's *deformable* flag chooses:
- **On:** the fill warps with the skin (the unit map on the rest-space point, as written above).
- **Off:** it keeps its undeformed mapping (the unit map on the deformed point).

The payload says which with TTSK 1.1's rigid-fill bit (`docs/canvas-format.md` §18.2, written before its code; test
"the_payload_flags_a_gradient_record_whose_swatch_is_not_deformable"). The kernel's renders follow the same flag
(design note 11 §4.3).

## 5. Long weight computations (F-93)

- **When a job starts.** Building a payload is estimated in work units: the sampled points times the bones. Past the
  frame budget, `canvas_skin` answers `pending` with a job ID, and the payload is built on the job's thread. Progress
  shows in the status bar (01 §9), and the job can be cancelled.
- **What the view draws meanwhile.** The scene answer's entry has `state: pending`. The window draws the drawing's own
  TTRD undeformed, placed rigidly (the entry carries the element's own `matrix` while pending), with the view's notice
  line "Deforming the skin…". It never draws a blank or a stale deformation.
- **After a cancel:** `state: cancelled`, drawn the same way with "Skin deformation cancelled". The next change of
  the key starts a job again.
- **The refusal.** While the job runs, an operation that would change that skeleton's skin content answers
  `anim.busyDeforming` (05 line 1160): `anim.skeleton.skin.add` / `.remove`, and any staged change to a drawing
  shown by an element in that skin group. The check sits where changes are staged, so every drawing command is
  covered. Posing never waits.
- **The end.** When the job ends, `canvas.changed` names the skin entry, and the window loads the payload.
- **Exports and renders** never wait on a job: they compute what they need inside their own work account, and refuse
  with `limit.exceeded` past it (built in step 3). They never draw an undeformed skin silently.
- **As built, the records kept across a rest change.** The payload's rest-space records (the walk, sampled and
  tessellated in the skeleton's rest space) do not depend on the bones. The registry keeps the four most recent by their
  own key (the payload's key without the rest signature; the drawing's allocation as above), so a rest or zone change,
  as the Bone setup tool makes at every step of a drag, computes only the weights again (test `c63a_skin_render`).
  - Measured on the 10,095-vertex receipt skin (30 bones): 11.3 ms a rest change before, 3.2 ms after (performance
    cores, unpinned).
  - Before it, the tessellation made the plan's CI shape (§12: the 10,000-vertex skin over a 1,000-vertex one, ≤ 15)
    15.1. The shared tessellator grows faster than the vertices when one line gets denser at the same size (more edges
    cross each sweep line): 0.28 µs a vertex at 1,040 vertices, 0.77 at 10,095. The weights themselves grow linearly
    (0.26 µs a vertex).
  - A drawing edit still tessellates, as the drawing's own TTRD payload does.
  - Now the shape is 5.5-10.5 over five pinned receipts (`tests/c63a_budget_shapes.rs` in CI).
- **As built, the receipt's ratio.** The first receipts compared `anim.skeleton.deform.get` on 10,000 and 1,000 points
  with the ≤ 15 shape and gave up to 15.2. That command's answer names 30 weights for every point (300,000 numbers at
  10,000 points), so its JSON grows the ratio, not the weights. The receipt now keeps it for reference only, with no
  bound, and compares the payload's weights, where §12 puts the shape.

**As built (kernel, `skin_jobs.rs`).**
- **The estimate.** `canvas_skin` builds a payload's records on the calling thread (the walk and the tessellation are
  cheap), then counts vertices × bones. Up to 60,000 the weights are computed inline. Past it they are computed in a
  `JobTable` job: cancellable, its progress "Deforming the skin" reported per 4,096 vertices. `canvas_skin` answers
  `canvas.pending {jobId}` until the job ends, then the payload (the last 16 kept by stamp).
- **The refusal.** While the job runs, the context's staging refuses any change to the skin's drawing with
  `anim.busyDeforming {jobId}`, so every drawing command is covered; `anim.skeleton.skin.add` / `.remove` refuse for
  the skeleton. Posing is not refused. The availability inventory classifies the code for every command (`*`,
  execution).
- **After a cancel** the skin is free at once; the next ask for the key starts a job again. The scene answer's
  `cancelled` state comes with form 1.9's code, which lands with C6.3b's window reading it: until the window reads
  form 1.9, a skin entry without a `matrix` would be refused by its R4.
- Tests: `c63a_skin_jobs.rs` (a job, the refusals during it, posing, the payload after; a cancel).

## 6. One state, one answer (F-92 item 3)

These agree on the deformed place of every point, within the renderer's tolerance:
- the kernel's hit test (on the render list's deformed items);
- `anim.skeleton.deform.get`;
- the export;
- the Camera view.

The three-way raster row (C6.3b) runs at several poses, among them a joint at 120° or more and a stretched bone. It
runs at two vector qualities, for a vector skin and for a bitmap skin.

**Where they may differ, said beforehand.**
- **Overlaps.** At a sharp bend the inner side of the joint overlaps itself.
  - The kernel covers an overlapped region once.
    - As first built, it filled each deformed ring under non-zero winding. A fold reverses the folded part's
      direction, so where it lies over the rest of the skin the windings cancel to 0, and the export left a hole
      there. The raster row found this at the 130° bend (C6.3b).
    - Now each fill is triangulated at rest under its own rule (once per geometry, as the deformable gradients'
      triangles already were). It is drawn as one non-zero fill of its deformed triangles, each turned
      counter-clockwise again: their union, covered once, in one antialiased pass. Strokes already worked this
      way.
    - Test: `c63b_skin_fold.rs`, which fails on the ring fill (231 folded points over paper).
  - The window draws each triangle, so a region covered by two folded triangles is drawn twice.
  - For opaque colours the pixels are the same. For a translucent colour the overlap is darker in the view.
  - The row uses opaque colours plus one translucent case, and reports the translucent case's difference with its
    figure. If that difference is outside the tolerance, F-92 item 4 applies to translucent skins: (A) for them,
    stated with the figures.
- **Seams.** The bitmap mesh's seams are handled in the kernel by growing shared edges (design note 11 §4.3). The
  window draws the quads as one mesh with shared vertices, so it has no seams to grow.
- **Bitmap pixels.** The view does not yet draw a bitmap's pixels: a TTRD bitmap quad is drawn in its mean colour until
  pixels are transported (SI-137). Until then the bitmap case of the three-way row compares coverage (where the
  deformed image is), not colour, and the handoff says so.

## 7. Order of work

1. This note, pushed.
2. The kernel render's stroke change (§1), with its test.
3. The canvas-format sections (TTSK 1.0, scene form 1.9), pushed before their code.
4. The kernel: `canvas_skin`, the payload, the job and `anim.busyDeforming` (§5), the scene answer's `skeletons` and
   skin entries, with the bone overlay of design note 11 §7.
5. The window (C6.3b): loading TTSK, the sum in both back ends, the notice line, and the three-way row.

## 8. Questions

None that stop work. The stroke change (§1) alters what step 3's renders draw for a stroked skin under stretch. It is
built on this proposal (F-69), because it makes the kernel and the view one answer; undoing it is an hour's work.

## 9. Bounded skins (C6.3 fix pass; ruling F-127)

**What failed.** In C6.3b's F-93 window script (600 bones, a 4,800-point line), a rest change restarted the weights
job. The view then drew nothing new for 61 s, and the agent connection dropped. TTSK 1.x held every vertex's `B`
weights, so that payload was hundreds of megabytes. The cause of the drop (memory in the page or the host, or a
message size limit) is found after the GUI hold (F-129) and stated in the handoff; this section removes the size.

**Where dense tables were held** (F-127 item 4), all three now sparse:
- **The job** (`skin_jobs.rs`) collected `N × B` `f32` before encoding.
- **The kernel's own renders** (`render_skin.rs`'s `SkinGeometry`: `render.frame.run`, the export, hit testing)
  kept `points × B` `f64` per key.
- **`canvas_skin`'s inline path** collected the same table as the job; it is bounded by `INLINE_WORK` (60,000), so it
  was never large.

**The format** (`docs/canvas-format.md` §18, TTSK 2.0; §19).
- **Sparse weights.** Each vertex lists its non-zero `f32` weights as (bone index, weight) pairs: exact, no threshold
  (F-127 item 1).
- **The bound.** At most 8,388,608 weights in all (§18.6).
  - The kernel stops at the vertex that would pass it, and builds no payload.
  - The scene answer names that key `tooLarge`, so the window never asks for it.
  - `canvas_skin` refuses it with `canvas.tooLarge {elementId, stamp, weights, limit}`.
  - The notice line says "Skin too large to deform (over 8,388,608 bone weights): drawn undeformed".
- **Every skin entry carries `matrix`** (form 1.9, amended), so the window can draw any entry undeformed. It does so
  when its payload is refused or fails to decode, with the notice "Skin could not be loaded: drawn undeformed", and
  does not ask for that stamp again (F-127 item 6).

**The figure.** 2^23 pairs:
- 64 MiB of payload weights, decoded in the window into one `Uint32Array` and one `Float32Array` of that length
  (64 MiB);
- in the kernel's geometry, 96 MiB (a `u32` and an `f64` per pair, in two arrays);
- the kernel's per-point cache (used by hit tests and single points) is bounded apart, at 2^20 pairs per signature
  (16 MiB; four signatures), as it already was at 2^20 points.

2^21, then 2^22, were written first. C6.3a's own job test passed both: a 1,200-point pencil line under 60 bones with
infinite zones (a new bone's) stopped at 2,097,180 and then 4,194,360 pairs, and that skin drew before. Its stroke
is a union of round-joined outline pieces, triangulated: 80,080 vertices, 4,804,800 pairs. Infinite zones list every
bone at every vertex, so the bound has to leave room for that rig: it is 57% of 2^23. A sparse pair takes 8 bytes against a
dense weight's 4, so with infinite zones the payload is twice 1.x's; it is bounded, which 1.x was not.

The window's side of the figure (that it loads a payload at the bound and stays responsive) is measured after the
GUI hold. If it does not, the bound is lowered and the handoff says to what and why.

C6.3b's 600-bone line with small elliptical zones lists a few weights per vertex: well under the bound, so the
restarted job should end and the skin be drawn deformed (F-127 item 5, shown after the hold). A skin with infinite
zones lists every bone at every vertex: 600 bones pass the bound at about 14,000 vertices.

**The kernel's renders over the bound** draw the skin undeformed through the element's placement, with the warning
`render.skinTooLarge` (not silently, §5). Their bound is counted over their own points (fills' rings and strokes' outline
pieces), which are not the payload's vertices. Near the bound the two can therefore disagree, as they already do
while a job is pending or cancelled; the notice line says which the view shows.

**The window** (after the hold).
- `skin.ts` decodes 2.0: S11 and S12, and the bound checked before the pairs are read.
- The sum loops over a vertex's pairs.
- A failed load is caught, kept per stamp, drawn undeformed and noticed.

**Tests.**
- Kernel: a skin over the bound (600 bones, infinite zones, about 4,000 vertices) answers `tooLarge` in the scene,
  `canvas.tooLarge` from `canvas_skin`, and draws undeformed with the warning in `render.frame.run`.
- The encoder: byte-for-byte equality with the 2.0 corpus.
- Window (after the hold): the corpus with S11 and S12; a refused load leaves the entry drawn and the notice shown.
- The 600-bone window script's last step passes.

## 10. The translucent fold (C6.3 fix pass; ruling F-125)

F-125 does not accept the doubled overlap of §6. It offers two ways:
- **(a)** draw a skin fill's triangles as one union in the view, with a stencil pass in both back ends;
- **(b)** F-92 item 4: send kernel-deformed geometry for any skin fill whose paint is not opaque.

**Chosen: (a), by cost.**
- **(b)'s cost.**
  - A translucent skin would need a new TTRD payload at every pose: during playback, one round trip and one kernel
    tessellation per frame.
  - On the 10,000-point receipt skin, the tessellation alone is several milliseconds (§5's figures). That spends
    the 8 ms playback budget the window path now meets in about 4 ms.
  - It also needs a new form member, and a second drawing path for one paint property.
- **(a)'s cost.**
  - About half a day per back end, and the frame cost is unchanged: one draw per record, as now.
  - Both back ends draw into offscreen multisampled targets (WebGL2 `renderbufferStorageMultisample`; WebGPU
    `sampleCount`). Each gains an 8-bit stencil attachment of the same sample count.

**The rule, per record.** It applies to a solid record (fill or stroke), and to a gradient record with the rigid-fill
bit.
- The record is drawn with stencil test "not equal r" and operation "replace with r", where r is the record's
  number (1-255, cycling; the stencil is cleared when r wraps and at each frame).
- A sample is therefore written by the first triangle of the record that covers it, and by no other.
- The record's pixels are its union, covered once at every sample. That is the kernel's non-zero union of the record's
  counter-clockwise triangles (§6), antialiased by the same samples.
- One draw, no second pass.
- A record is one walk item: the payload tessellates each fill and each stroke on its own
  (`SkinPlacement::records`), so two translucent fills of one colour that overlap in the drawing still overlap in the
  view, as in the kernel.

**Left as they are, in both kernel and window:**
- deformable gradients (the warp, drawn triangle by triangle in the kernel too, `warped`);
- bitmap meshes (`mesh_items`).

They are each a set of separately mapped triangles, so a fold overlaps them the same way in both. With a
translucent paint, the kernel's grown seams (`SEAM_PX`) also show as thin lines that the window does not draw. That
is an existing difference; it is stated in the handoff with its figure from the raster row, not changed here.

**The raster row.**
- The translucent case is judged on colour, under a tolerance fixed before the run: at most 2 levels (0-255) per
  channel at every pixel outside the 2-pixel edge band.
- Inside the band, the coverage test stays as it is.
- The tolerance is written into the row's script before the run, and the handoff gives the figure (F-125 expects
  about 0).

**As built.**
- **Which records.** Each back end's mesh marks a skin's solid record and its rigid gradient `once`; deformable
  gradients are not marked.
- **Where the stencil lives.** The scene and group targets (the ones drawings are drawn into) carry a stencil with
  the colour's sample count:
  - WebGL2: a `DEPTH24_STENCIL8` renderbuffer on the framebuffer drawn into;
  - WebGPU: a `stencil8` texture.
- **The record number.** Each target keeps its last record number. When the numbers pass 255 the stencil is cleared,
  so a number is never reused without a clear.
- **WebGL2.** `drawMeshes` sets the test per record in the same pass.
- **WebGPU.**
  - A pass's depth-stencil attachment must match every pipeline drawn in it. So a skin drawing is drawn in a pass of
    its own, with the target's stencil and two mesh pipelines (`meshOnce`: not-equal, replace; `meshAny`: always,
    keep), and the plain pass then resumes.
  - That is two pass breaks per skin drawing, and none for any other drawing. The frame cost is measured by the
    receipt's retake (F-128).
- **The raster row** (`scripts/c63b-skin-raster.py`) judges the vector and translucent skins on colour,
  `colourMaxDiff <= 2` outside the 2-pixel band, and gains F-126's outline case. Both rules are in its docstring.

## 11. The outline-only form (C6.3 fix pass; ruling F-126)

**What happens now.** The Camera view's outline-only form (02 §10.2) loads a skin entry's TTRD outline payload
(`canvas_load {outline: true}`). It draws that payload through the entry's `matrix`, undeformed, and never asks for
TTSK (`model.ts`: `e.skin?.state === 'ready' && !e.outline`). F-126: it must be drawn deformed.

**Chosen: kernel-deformed outline geometry.** F-126 accepts it if window deformation costs more than about half a day,
and it does.
- **What the window form would take.** The outline form strokes every path at `tolerance(bucket) × 4`: a width in
  view pixels, by zoom bucket.
  - A window form would need a TTSK outline variant per stamp *and* per bucket, each with its own weights job, kept
    and loaded per bucket.
  - Its rest-space hairlines would also widen and narrow as bones stretch, unlike every other outline in the view.
  - That is a day or more.
- **The kernel form.** `canvas_load` takes the skin's element and builds the outline payload from the deformed paths,
  in the skeleton's drawing units.
  - It walks the skin's drawing and samples each path at the skeleton's quality: fill rings and stroke centre lines,
    as `outline_of` keeps them.
  - It moves each point by §18.3's sparse weights at the current pose: the same `tt_anim::skin` sum
    `anim.skeleton.deform.get` uses.
  - It strokes the moved paths at the bucket's outline width.
  - The scene answer's skin entry, in the outline form, carries the pose in its key. Its `matrix` is the skeleton's
    `plane`, and the window reloads at each new key.
  - About half a day.

**Its cost.** A payload per pose: during playback in the outline form, one load per frame. That is measured after
the hold and stated. The outline form is a working view, not a playback one; if the measure misses the frame budget,
the handoff says by how much and no budget is claimed for it.

**Test.**
- A kernel model test: the outline payload's centre-line points at a bent pose equal
  `anim.skeleton.deform.get`'s answer for the same rest points (within 1e-4 drawing units).
- An outline case in the raster row, if its comparison can be made on the outline form. The row's other cases use
  the full form.

**As built** (canvas-format §19.7).
- **The scene answer.** An outline entry of a `ready` skin carries `skinOutline {skeletonId, pose}` and keeps its own
  `matrix`, so the undeformed form stays drawable. `pose` hashes the stamp and the D_i bits (`render_skin.rs`
  `pose_key`).
- **The payload.** `canvas_load {drawingId, bucket, outline: true, elementId, pose, viewId?}` goes to
  `Executor::canvas_skin_outline`.
  - It walks the skin's drawing (`skin_walk`) and keeps stroke centre lines and non-zero fill rings
    (`deformed_outline`; even-odd fills are left out, as `outline_of` leaves planar fills).
  - It samples each path at the skeleton's quality and moves each point by the sparse weights.
  - It strokes the moved paths at `tolerance(bucket) × 4` and tessellates them as flag 1.
  - An old pose is refused with `canvas.stale {elementId, pose}`.
- **The window.**
  - Rule R28 is in `scene.ts`; the deformed outline's resident key is `skinOutlineKey`: drawing, element and pose.
  - The model asks for the undeformed outline and the pose together, and draws the pose through the skeleton's plane
    once it is resident.
  - While a new pose loads, it keeps drawing the last pose loaded (no flicker between poses). The replaced pose is
    dropped when the new one arrives.
  - A stale refusal asks for the scene again. Any other failure draws undeformed, and that pose is never asked again.
- **Tests.** `crates/executor/tests/c63b_skin_outline.rs`:
  - every vertex of the payload lies within half the stroke width of the reference deformed centre line, and every
    reference point within half a width of the payload (a 130° bend);
  - a new pose is a new key and the old one is stale;
  - with deformation off there is no `skinOutline`.

  `desktop/src/canvas/skinOutline.test.ts` covers the load, the held pose, a stale pose and a failed pose. The
  `scene.test.ts` corpus has one valid answer and three corrupt R28 answers.

## 12. The preparation inside the job (C6.3 fix pass; ruling F-132's question)

**What the 600-bone fixture's "about 40 seconds" was.** The rest-space tessellation, on the calling thread, before any
job existed. §5's estimate built a payload's records on the calling thread, the scene answer's included ("the walk and
the tessellation are cheap"), and only then counted vertices × bones to choose inline or a job.
- Measured on the window script's fixture (a pencil line of 4,800 points, thickness 8, at the highest quality; debug
  build): the walk 3 ms; the tessellation 1.7 s at medium and past the 60 s command budget at the highest. The first
  scene answer timed out (`command.timeout`); in the release build it took about 40 s, the "transient canvas request
  timeout" of live B.
- The cause is the stroke's outline at the highest quality: 32 samples per segment and per round join, all filled as
  one non-zero path. The shared tessellator grows faster than its vertices when one line gets denser (§5).

**Chosen: the tessellation moves into the job when it is not small (F-93).**
- The calling thread (the scene answer, `canvas_skin`) keeps only the walk. It estimates the tessellation's sampled
  points from the walked paths: each path element times the quality's samples, a stroke's twice (its two sides), a
  bitmap's grid.
- Up to 4,000 estimated points, the records are built inline as before, and the weights inline or in a job by §5's
  rule (vertices × bones against 60,000).
- Past it, the job is started at once and builds the records first, with the progress step "Preparing the skin",
  then the weights ("Deforming the skin"). The records are kept by their own key as before (§5), so a rest change
  after it computes only the weights again.
- A cancel during the preparation is seen when the tessellation returns (it is not divided); the skin is marked
  cancelled as for a cancel during the weights.
- No canvas request waits for a tessellation past the bound: the scene answer says `pending`, and the view draws the
  skin undeformed with its notice line (§5).

**Tests.** `c63b_skin_prepare.rs`: on a dense line at the highest quality (the window fixture's line under one bone),
the first scene answer names the entry `pending` within a second's work where the inline tessellation took more than
60 s, and the job ends with the payload deformed; a small skin is still `ready` in its first answer. The 600-bone
window script's last step on the release build.

## 13. The fill grid (C6.3b round 2; ruling F-138 item 1, C63B-R2L-03)

**The finding.** The live review drew a bar 6 x 0.6 fields with a 2-unit line, filled, on a chain bent 60 degrees at
Hand's root. The selected outline (§11) was bent, but the fill ran up to 15 pixels past it on the bend's inner side,
in the window and in the export alike.

**The cause.** The outline was right: it is the fill's ring and the line, sampled by the quality and deformed point by
point. The fill was not. Since the fold fix (§6, §10), a fill is drawn as the union of its deformed rest triangles. Its
rings were triangulated whole, and the triangulator (a sweep along y) joins a long horizontal bar's two ends with long
thin triangles. A triangle's sides stay straight under the deformation, so at the bend those sides became chords
across it, and the union covered the inside of the bend. The pose asked, the bones, the plane and the cached pose were
all the same for the fill and the outline. The kernel's export and the window's payload share the triangulation, so
both showed it.

**The fix.** 05 line 956: "Vector drawings are discretised before deformation". A fill is now cut by a grid before it
is triangulated, both for the export (`SkinPlacement::geometry`) and for the payload (`SkinPlacement::records`, §18.2):
- The grid is the skin's, one for all its fills. Its side is the larger side of its fills' rest bounds (control points
  included) over the quality's grid divisions, the bitmap grid's (05 §13.3 step 5: 8, 16, 32 or 64), and its lines
  are the multiples of the side. Its points are bounded as a bitmap's grid is, (divisions + 1)^2 plus the crossings.
- Each ring is first split where it crosses a grid line (the crossing put on the line exactly). Then for each cell it
  meets, every ring is clipped to the cell (Sutherland-Hodgman, which keeps the winding number at every point of the
  cell), and the cell's pieces are triangulated on their own under the fill's rule. Cells on either side of a line put
  their shared vertices at the same places, and each vertex is added to the geometry once, so the cut adds no seam.
- A fill past 2^14 cells (not reached inside the skin's own bounds) is triangulated whole, as before.
- In the payload's records, the cells share their corners and crossings: a fill's record keeps one vertex per place
  (bit for bit), as the export's geometry does, so the window weighs and deforms each place once. Before (the first
  push of the grid), each cell kept its own: a 150-unit square at the highest quality had 16,384 fill vertices; now
  4,225, the grid's 65 x 65.
- The preparation's estimate (§12) counts the grid apart from the paths' samples: the cells each vector fill's rest
  bounds cover, against 8,192 (`INLINE_CELLS`), since each cell is tessellated on its own and the cost grows linearly.
  Counted as samples against §12's 4,000 (a bound set for one dense stroke's superlinear tessellation), every filled
  skin at the highest quality (65 x 65 grid points) went to a job; the square's whole payload takes 14 ms inline on a
  release build.

**No seams (ruling F-140 item 2).** The cells never show:
- The export draws a skin's fill as the union of its deformed triangles, one path under the fill's rule, so no edge
  between two cells is drawn on its own, and the window draws a solid record as one mesh of shared vertices (by a
  stencil for a translucent fill, §10). An opaque fill has no paper pixel along any grid line, and a translucent one
  one colour across them, away from folds (at a fold §10's single coverage holds).
- The gradient warp (below): where the weights blend every triangle has its own map. Its first form grew the edges
  between two maps by `SEAM_PX` and drew the triangles over each other, so a translucent paint was drawn twice on
  every grown seam: on a Glow square bent between two blending bones, a lattice over the whole bend, 21 levels at
  medium. It is now one mosaic (`tt_render::Item::Mosaic`): every triangle grown, each group replacing what the earlier
  ones drew where it covers (the renderer's copy compose, which mixes by coverage at an antialiased edge), and the
  whole composited once through the union of the ungrown triangles, whose edge is the only antialiased one. The worst
  figure is now the rest render's own, 1 level (the tests below).

**The line and the outline on the grid (the raster row's first run on the final build).** The grid gave a fill's edge
vertices where it crosses a grid line, and the line and the outline (§11) did not have them: they deformed the path's
own samples only (the quality's `samples` per segment, 8 at medium on a 600-unit side). On the review's rig, the free Leg
below the bar's middle holds the bottom edge back while Hand turns the rest, so the exactly deformed edge
(`anim.skeleton.deform.get` every 0.02 field) has a dent about 0.6 field long right of the joint. It is not a fold: the
deformation's Jacobian is positive all around the joint (0.75 to 5). The fill's edge followed the dent through its grid
crossings; the line and the outline cut straight across it, 13 pixels off the fill's edge at medium and 5 at highest
at 0.4 pixels a unit. The rule is now one for every path of a skin with a fill grid: a stroke's centre line and the
outline's ring, as a fill's ring, are split where they cross a grid line (in the rest space; the crossing placed on the
path by the same parameter, the rest map being affine), and a closed one samples its closing segment as a fill's ring
does. The fill's edge, the line and the outline then pass through the same deformed points. A skin without a vector
fill has no grid and its strokes are sampled as before. Ruling F-140 approved the rule and raised SI-249 (05 line 956 fixes the samples
per segment by the quality alone); interim: built so.

**The warp.** A deformable gradient or texture (03 §7.5) is drawn triangle by triangle, each under the map its deformed
corners fix, its shared edges grown by `SEAM_PX` (§10). With the grid, a fill has many more shared edges, and a
translucent paint darkened every grown seam. Triangles under the same map (to 1e-6 of the linear part and 1e-3 units
of the translation) are now drawn as one path under that map, each turned counter-clockwise. A region one bone moves
alone, or a rigid move, is drawn without a seam. Where the weights blend, the groups are the tiles of one mosaic (no
seams, above).

**The held drag.** The review also saw the outline change at the release of a held Bone manipulator drag with the skin
selected. Its captures show the skin, its outline and the selection box moved by the drag's own delta, (+10, -20), while
held: the selection's move preview applied over the dry run. That is C63B-R2S-02's cause; F-137 item 2 removed it (a bone
grab takes the dry run alone, `sceneDragPreview`).

**Tests.**
- `c63b_fill_grid.rs`: on the review's bar and rig, at medium, high and highest, points 4 pixels inside each long side
  are the fill and points 4 pixels outside are paper, unless the densely deformed edge (an independent
  `anim.skeleton.deform.get` every 0.02 field) has them inside it or within 3 pixels. The payload's fill triangles fit in
  a cell. Both fail with the grid off.
- `c63a_skin_render.rs`: the deformable gradient's warp, sampled along the stretched square, still matches the rest
  render within 4 levels; it failed on the grid's seams before the grouping.
- The raster row (`scripts/c63b-skin-raster.py`) gains the filled-shape outline case on the same bar, judged against the
  export's skin edge away from the bend. The review's step 20 captures fail that judgement by 26 pixels; its first run
  on the final build failed it by 13 pixels at medium (the line and the outline off the grid, above). The case finds the
  outline's pixels as the pixels the outline changes by more than 16 levels (32 left short runs undetected where it
  runs over the drawing's own blue-grey line, 20 to 30 levels apart). With the rule, both back ends pass at medium and
  highest within 2 pixels; without it, medium fails by 13.
- `c63b_fill_grid.rs`: the outline's ring passes through every grid crossing of the fill's edge.
- `c63b_fill_grid.rs` (F-140 item 2): on the bar, at rest and bent, at medium and highest, opaque and translucent,
  every pixel the deformed grid lines pass through more than 3 pixels inside the edge has the fill's colour within 1
  level, as the cells' centres do. The gradient warp's seams where weights blend: the largest difference of a pixel from
  its four neighbours' mean inside a Glow square bent 30 degrees between two blending bones, against the rest render's
  own (the figure is in the handoff). The payload keeps each fill vertex once.
- The raster row (F-140 item 2): every judged pixel of the `vector` and `translucent` cases (inside the skin, outside
  the edge and line bands) has its image's fill colour within the colour tolerance, in the view and in the export, at
  rest, bent and stretched (`seams`).
- The window's deformation check fixtures (`deform-check`) are regenerated from the new payload; the window still
  deforms it as the kernel does.

**Known limits (ruling F-146; none is built).**
- **The edge is the sampled polygon.** A fill's deformed edge is the polygon through the deformed samples and grid
  crossings, not the densely deformed curve (05 line 956). On the review's rig (Hand 60 degrees, the free Leg), the
  largest distance from the dense curve (every 2 units) to that polygon, at 80 pixels a field: low 22.86 pixels
  (0.2857 field), medium 5.51 (0.0689), high 3.22 (0.0402), highest 1.09 (0.0136), the worst on the bottom side right
  of the joint (`c63b_fill_grid`, `the_fill_s_edge_is_the_sampled_polygon_and_its_gap_to_the_dense_curve`; the
  headless session's case 1 found the same medium and highest figures independently). This is the quality's sampling
  (SI-249's measured consequence): the live session's paper gaps (C63B-R3L-01) are it.
- **Zero-area rest triangles, and the fill past the outline by a sagitta.** Where a straight side has three or more
  points in one cell (samples and crossings), the cell's triangulation can give zero-area triangles: A, B, C collinear,
  B between (the headless session's case 10: bar 4 at medium and 18 at highest, the ring 8 and 38, the cubic ellipse
  none). From the code: `rest_triangles` keeps every triangle `tessellate_with` gives a cell, each piece's vertices on the
  ring; the deformed fill is the non-zero union of its deformed triangles, each turned counter-clockwise again (§10),
  in the export and in the window alike. Measured on the payload, every zero-area triangle's middle point lies strictly
  inside an edge of a triangle with area (the chord), alone (the ring: 8 chords for 8) or with others of its chain
  under one chord (the bar: 2 chords for 4, 6 for 18). So the reading holds with that correction: after the
  deformation the union's edge there is the outer hull of the chord A'C' and the polyline through the hidden points;
  where a hidden point B' lies on the inner side of the chord (the chord's triangle's side), the fill passes outside
  the outline's polygon (which goes through B') by that point's distance from the chord, the sagitta. All the points are in
  one cell (case 10's cell fit), so the sagitta is bounded by the deformed side's deviation from a straight line across
  one cell. The worst, at 80 pixels a field: the bar 0 (its zero-area triangles are on its ends, which move rigidly);
  on the review's rig skinning the ring (outer 600 x 200 units, inner 440 x 100), Hand turned 130 degrees, 1.52 pixels
  at medium and 0.10 at highest, the inner rectangle's top side (`c63b_fill_grid`,
  `a_zero_area_rest_triangle_lies_on_a_chord_and_its_sagitta_is_bounded`, which also asserts below 2 pixels); on the
  headless session's rig (the free bone's zone tiny) 1.69 pixels at medium (the second joint at 130 degrees) and 0.12
  at highest, every bend of its cases 2 to 4 (30, 60, 90, 130 and -60 degrees, either joint, the stretch). The
  triangulation is not changed now.
- **A curved skin at rest is its samples' polygon.** A skin is discretised before the deformation (05 line 956) at
  rest too, so a curved drawing whose bones are all at rest differs from the same drawing outside a skin (drawn with
  the renderer's own curve flattening): the headless session's cubic ellipse, 1,284 pixels over 1 level at medium
  (largest 218) and 1,168 at highest (largest 59); judged against its own sampled polygon within 2 pixels, 0 wrong.
  Straight-sided drawings agree within 1 level. This dates from C6.3a. SI-249 asks the user whether a skin whose bones
  are all at rest should be drawn undeformed exactly, at the cost of a visible change when a bone first moves; interim:
  as built.

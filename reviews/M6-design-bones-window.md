# M6 C6.3b design note 13: bones and skeletons in the window (05 §13; the C6.3 plan; rulings F-92, F-110 to F-115)

Builder: Claude Opus 5.5. C6.3b is the window half of the C6.3 plan (its table's C6.3b row). It also holds the kernel
parts that only the window can show working (F-111, F-114). It builds on:

- design note 11 (`reviews/M6-design-bones.md`): the kernel, the bone tools, the bone overlay;
- design note 12 (`reviews/M6-design-skinning.md`): the deformed skin in the interactive views;
- `docs/canvas-format.md` §18-§19: TTSK 1.1, scene form 1.9, the bone overlay.

Its review is static and live (F-97). No GUI hold starts before its handoff.

## 1. The kernel part (F-111, F-114; in C6.3b's handoff as its kernel part)

1. **Scene form 1.9's skin members** (canvas-format §19.1-§19.3; design note 12 §4):
   - `sceneForm: "1.9"` for a Camera view answer;
   - `skeletons` (each skeleton with a drawn skin: `id`, `plane`, and the per-bone matrices D_i of the frame);
   - each deformed entry's `skin` (`skeletonId`, `stamp`, `state`: `ready` / `pending` / `cancelled`; `matrix` while
     not ready).

   The stamp is the one `canvas_skin` answers (C6.3a). The `cancelled` state needs a fact the kernel keeps today only
   inside the job: the skin-job registry records a cancelled stamp until its key changes. The validation rules R24-R27
   and the golden answers of §19's fixture list are written with it (`camera-1.9-skin.json`,
   `camera-1.9-skin-pending.json`, `camera-1.9-bones.json`, a corrupt answer per rule).
2. **The host command `canvas_skin`** in `src-tauri`, beside `canvas_load`: `{elementId, stamp}` → the TTSK bytes as
   a binary answer, its refusals passed through (`canvas.stale`, `canvas.pending`, `ref.notFound`).
3. **The bone tools' furniture** (canvas-format §19.6's second row; R12 of form 1.9):
   - `boneRoot` and `boneTip` with a bone tool active and a bone selected;
   - `zoneLength` and `zoneWidth` (or `regionVertex`) with Bone influence.

   A press is already picked from the overlay's points (C6.3a). The handles make the same points visible, so the
   furniture rule holds: a press lands on what is drawn.
4. **The Scale tool on a bone** (05 line 980, §5.5; plan §3: `anim.bone.pose.set`; F-114). With the Scale tool and a
   bone selected, a drag along the bone scales its length (keys `bone.length`). A bone has no `scale` channel (05
   §13.1's channels), so its length is what scales. The tool's handles on a bone are its tip only (a bone has no box).
   Kernel leg in `scene_gesture.rs`, window furniture alike. 05 line 980 stays bold in the line-by-line table until
   it is built.

## 2. The Bone tools in the window

- **The palette.** The seven bone tools of 05 §13.4 join the Animation tools palette after Motion, in 05's order:
  Bone creator, Bone setup, Bone manipulator, Natural movement (inverse), Natural movement (forward), Bone influence,
  Bone parent. The envelope display toggle (05 line 978) is the menu's existing *Bone Envelopes* item
  (`anim.display.envelopes.set`), not a tool.
  Each sends `anim.tool.set` with its id (C6.3a's mapping).
- **The pointer.** The tools act in the Camera view only (05 line 967). In the Top and Side views the cursor shows the
  tool as unavailable, and a press does nothing (as the kernel already answers).
- **Alt on Windows (F-113, SI-246).** The new-chain modifier is Alt. Pressed and released alone, Windows wakes the
  native menu bar on Alt's release, and the next key goes to the menu. The window has no Alt handling for this yet
  (none was needed: SI-237's add-key Alt is a click, and was not checked for it).
  - **The fix:** when Alt was held through a canvas pointer gesture, its key-up is consumed, so the menu bar stays
    asleep. This serves SI-237's Alt click too.
  - **To check first:** whether WebView2 passes Alt's release to the native menu at all, in a real-input row before
    any code.
  - **Evidence:** the handoff says what a person sees after an Alt drag: no menu highlight, and the next key reaches
    the canvas. A D-39 key row checks it (an Alt drag, then a tool key, and the tool changes).
  - **Round 2 (ruling F-138 item 3, C63B-R2L-02): the consumed release removed.** The live session found the first
    Alt alone after an Alt drag waking no menu (the second did). A real-input probe on the release build
    (`scripts/c63b-alt-menu.py`'s sequences; the menu read as `GetGUIThreadInfo`'s `GUI_INMENUMODE`, the page's key
    events logged) found:
    - The cause is the consumed release itself. WebView2 passes a key the page leaves alone to the host window, so the
      window's default handling (the application's own UI thread) saw Alt's key-down and never its key-up. Its
      Alt-alone state was left half done; the next Alt press cleared it instead of starting it, so that press woke
      nothing. The same happens with no gesture at all: an Alt alone whose key-up the page prevents makes the next Alt
      alone fail. Preventing Alt's key-down instead leaves no such state.
    - The check that was to come first was never run, and it answers the original question: Windows itself keeps the
      menu bar asleep after Alt held through a pointer gesture. A mouse button pressed or released while Alt is down
      cancels the Alt-alone activation. This holds for an Alt drag and an Alt click with the Bone creator and the
      Select tool, and for Alt pressed in the middle of a drag. In each case the release woke no menu and Shift+R
      reached the view (the tool became Rotate). The consumed release only ever added the stale state.
    - A mask key (an unassigned virtual key sent while Alt is held, AutoHotkey's method) also clears the state, but it
      sends input on the person's behalf, and nothing needs it.
    - **The change:** the guard is removed (`altRelease.ts` and its tests). The window holds no Alt state; Alt's key
      events are never prevented by the canvas. F-130 item 4's disarming rules (blur, a fresh press, a move without
      Alt, AltGr) go with it.
    - **Evidence:** `scripts/c63b-alt-menu.py` on the final build, in the OS form only (only real keys reach the native
      menu). It runs the live session's step 10 sequence: Alt alone wakes the menu; Escape; an Alt drag with the Bone
      creator makes a freestanding bone and wakes no menu; Shift+R reaches the view; then Alt alone wakes the menu, the
      first time and every time after. The D-39 Alt row stays as it is.

## 3. The overlay drawn (from the scene answer; no geometry of the window's own)

- **Bones:** from `staging.bones`. Each bone is drawn as a tapered shape from root to tip in the skeleton's bone
  colour (05 §13.6; the interface preference when unset). A selected bone is drawn in the selection colour. A chained
  bone's root sits at its parent's tip, as the answer gives it.
- **The root marker:** `rootMarker`, when present (*show root*).
- **Zones:** `zones`, outlined (*show influence*, or the envelope display option).
- **Handles:** the furniture's `boneRoot` (square), `boneTip` (round), `zoneLength` / `zoneWidth` / `regionVertex`,
  drawn as the existing handles are (view pixels).
- **Read gates:** the overlay is part of the scene answer, so it follows the answer's existing read gate (desktop
  async reads, the read gate memory).

## 4. The deformed skin drawn (design note 12 §4; F-92 (B))

- **Loading.** For each entry with `skin.state: ready`, the window loads the TTSK payload once per stamp with
  `canvas_skin` and keeps it while the stamp is unchanged (§19's loading rule), as it keeps TTRD per drawing revision.
  A refused load (`canvas.stale`) asks for the scene again.
- **Drawing.** Each vertex p is drawn at Σ w_i · D_i · p (05 §13.3 step 4, with the frame's D_i from `skeletons`),
  then the skeleton's plane.
  - **As built (C6.3b; built on the proposal, not a stop, F-69):** the sum is computed on the CPU (`canvas/skin.ts`
    `deformSkin`, each vertex's non-zero weights kept sparse) once per scene answer, and written to a second vertex
    stream that both back ends (WebGPU and WebGL2; there is no 2D back end) draw from. The vertex shader draws the
    stream's point and hands the gradient map the rest point or the deformed one (the rigid-fill bit).
  - **Why not the shader:** a weight texture per skin, and the same code twice (GLSL and WGSL), for a sum the CPU does
    in well under a millisecond at the corpus sizes; one function serves both back ends and the Vitest check below, so
    the check tests the code that draws. The skinned-playback budget (plan §12) measures it; if it misses, the sum
    moves to the shader.
- **Gradients:** the rigid-fill bit of TTSK 1.1 (03 §7.5) picks the point the unit map takes: the rest-space point
  (bit clear) or the deformed one (bit set).
- **Pending and cancelled:** the entry's own TTRD, drawn rigidly with its `matrix`, and the notice line ("Deforming the
  skin…" / "Skin deformation cancelled").
- **Status bar:** a running `canvas_skin` job shows its progress there (01 §9), as other jobs do.
- **One state, one answer:** the window's skin and the kernel's render deform the same rest-space vertices with the
  same weights. A Vitest case decodes the corpus payload, deforms it with a fixture's D_i, and compares with the
  kernel's `anim.skeleton.deform.get` on the same points (within 1e-4 du).

## 5. Properties (plan §7; 05 §13.5, §13.6)

`ElementPage` gains two branches beside peg and camera:

- **The bone page.** It carries Name, start and duration (04). Below them sit the bone's own fields:
  - position X / Y, for root bones only;
  - length (> 0.01);
  - rotation;
  - influence: type, length radius, width radius, and a region (shown as a vertex count with a clear button);
  - Function editor… (the bone's channels).

  With the Bone setup tool active, the fields show and edit rest values (`anim.bone.rest.set`). Otherwise they show
  the animated values at the current frame and editing keys them (`anim.bone.pose.set`). This is 05 §13.5's design
  decision. The page's title says which ("Rest values" / "At frame N").
- **The skeleton page:**
  - the peg page's fields: transform, pivot, apply pivot to, Constant Z, orient to path, loops, Velocity…;
  - bone colour, show track, show root, show bones, show influence, vector quality and deformation enabled
    (`anim.skeleton.set`);
  - Copy Rest Pose to Current Frame and Copy Rest Pose to All Keyframes (`anim.skeleton.restPose.apply`).
- Both pages read `anim.skeleton.get` (one read per skeleton, kept until its revision changes) and follow the read gate.

## 6. The Timeline (plan §8; 05 §13.1)

- **Rows.** The skeleton's row holds its two parameter rows (C6.3a's structure):
  - the bone group: one row per bone, a chain nested child under parent, freestanding bones directly under the group,
    creation order front first;
  - the skin group.

  `timeline.rows.list` already lists parameter rows and their children. C6.3b checks it orders bone rows as 05
  §13.1 says, and fixes the kernel there if not.
- **Drops:**
  - an element row dropped into the skin group → `anim.skeleton.skin.add`;
  - a skin element dropped out of it → `.remove`;
  - a bone row dropped onto another bone row → `anim.bone.parent.set`;
  - a bone row dropped onto the bone group → `anim.bone.parent.set {parentBoneId: null}`.

  The existing drop interpreter (the timing-gesture kernel) gains these targets, with rows in its gesture table.
- **The child-keyed indicator:** on a collapsed skeleton row, as on a collapsed peg (05 line 973).

## 7. Menus (plan §3)

- **Animation:** Select Skeleton Root (`anim.skeleton.root.select`), Copy Rest Pose to Current Frame and Copy Rest Pose
  to All Keyframes (`anim.skeleton.restPose.apply`), in a group after Select. Each takes its enabled state from its
  precheck (availability).
- **Element › Add › Skeleton** stays `element.create {type: skeleton}`: it makes the same skeleton with its two groups
  as `anim.skeleton.create` without skins. This is 04's Add menu. Built on the proposal (F-69), not a stop.
- **Element › Select › Skeleton Root** stays `element.hierarchy.select` (04). Animation's item is 05's
  `anim.skeleton.root.select`. Both select the same skeleton. A test checks that they agree on a bone and on a skin
  element.
- **The scene and Timeline context menus:** Select Skeleton Root, and Delete for bones and skeletons (the existing
  Delete, which routes by selection).

## 8. Rows, budgets, E4, manual

- **D-39 rows** (family `scene`): every control in both forms (OS and MCP):
  - the palette's seven buttons;
  - the bone page's and the skeleton page's fields in both modes;
  - the menu items;
  - the Timeline drops;
  - the Alt key row (§2).
- **Three-way rows:** each bone tool's gesture from the window (real drag), the MCP tools (`pointer` in attached mode)
  and the kernel (the gesture table). The three give the same commands and the same document.
- **Budget:** Camera view playback of the receipt's skinned character at 24 fps, work per frame ≤ 8 ms p95 (C6.1's
  form; the cadence rule of D-33), pinned both ways (F-39). The receipt's skin (10,095 vertices, 30 bones) is loaded
  once, then 48 frames of a posed cycle are played.
- **E4 interactive** (plan §9; F-95):
  - the C6.3a rig built and posed with the bone tools;
  - in the OS form, real drags; in the MCP form, `pointer` gestures in attached mode;
  - checked through `anim.evaluate` within 1e-6 of the angles the gestures were computed to make (from the gesture's
    geometry in the test).
- **Manual script:** `reviews/manual/M6/` gains 05 §13.7's workflow: select the artwork, create bones from the back, set
  rest values, set zones, pose at frames.

## 9. Order of work

1. This note; the kernel part (§1.1-§1.3) with canvas-format's fixtures, and the host command.
2. The palette and the overlay drawn (§2, §3); the Alt handling.
3. The skin drawn (§4), WebGL and 2D, with the Vitest deformation check.
4. The bone and skeleton pages (§5).
5. The Timeline rows and drops (§6); the menus (§7).
6. The Scale tool on bones (§1.4).
7. The rows, the budget, E4 interactive and the manual script (§8).
8. **F-115** goes in C6.3a's fix round, not here: the Windows `check` split.

## 10. Questions

None that stop work. Spec issues are raised when met, from SI-248.

## 11. The live redraw during a bone drag (C6.3 fix pass; ruling F-131 item 1, finding C63B-R1A-05)

05 §13.4 has every bone tool act while the pointer moves: a bone follows the drag, its children follow its tip, and the
skin follows its bones. C6.3b drew nothing between the press and the release. The fix uses the Motion tool's preview
pattern (ruling F-62; design note 6 §2): the release's own commands run as a dry run, and the window draws from the
staged document's reading. So the committed result equals the last preview.

- **The host read `scene_bone_preview {view, grabId, x, y, modifiers, samples?}`** (`host.rs`, beside
  `scene_path_preview`; a window read in `src-tauri`). The stored press and the point give the commands a release
  there would send (`bone_gesture::commands`). **Click or drag** (ruling F-137 item 4, C63B-R2S-04): `samples` is the
  stroke's view points since the press (at most 10,000, `gesture::MAX_EVENTS`), and the preview takes the release's
  own rule, `gesture::is_click_path` over the press, the samples and the point, the one function `Stroke::is_click`
  calls. A stroke that crossed the click distance and came back is a drag, as at the release; a stroke within it is a
  click, which the preview answers as the scene is (the click's selection is the release's). Without `samples` the rule
  reads the press and the point alone. They run as one staged dry run; nothing is committed. The answer is read from
  the staged document in scene form 1.9's own shapes (canvas-format §19.1, §19.6):
  - `bones`: the Camera view's bone overlay (`staging.bones`'s form);
  - `furniture`: the bone tools' furniture (`staging.furniture`'s form), so the handles follow the bone;
  - `skins`: each skin entry's `{elementId, skeletonId, stamp}`;
  - `skeletons`: each skinned skeleton's `{id, plane, d}` (the frame's D_i).

  It starts no skin job: the render list is built from the staged document, and no skin state is asked
  (`skin_jobs::ensure` is not called). A drag that sends nothing (a click, a release on the dragged bone itself, a
  Top or Side view) answers the scene as it is. A refused dry run answers its error; the window keeps the last good
  preview, and the release reports the refusal (item 7: on the status line).
- **The skin.** Each skin entry is redrawn with the preview's D_i only while the preview's stamp for it equals the
  stamp of the payload the window holds. Pose drags (the manipulator, natural movement, Scale on a bone) keep the
  stamp, so the skin follows the pointer. A rest or influence drag (Bone setup, Bone influence, Bone parent, the
  creator) changes the stamp: the entry stays as the last scene answer drew it, the held payload with its own matrices
  (F-130 item 1's rule: a payload is never deformed with another stamp's matrices). The skin follows once the release's
  scene answer brings the new payload.
- **Coalescing.** The window's read gate (desktop async reads): one preview request in flight per view. A move while one
  is waiting replaces the point it will send next, so only the newest point is asked. An answer for a press that is no
  longer live is dropped. `LatestAsk` guarantees order and the stop (ruling F-137 item 5): with one read in flight an
  answer is drawn before the next is sent, so no answer is drawn after a later one, and after `stop()` (the release,
  Escape, a lost capture) no answer is drawn at all (`motionPreview.test.ts`: "positions asked while a read is in flight
  collapse to the newest, sent when it answers", "after stop, nothing more is sent and a late answer is ignored").
- **A move before the press answers** (ruling F-137 item 3, C63B-R2S-03). The scene press answers asynchronously; until
  it does, the window does not know the grab is a bone's. Each move keeps the newest point and its modifiers; when the
  press answers as a bone grab with the button still down, that point is asked at once, so a pointer resting after
  such a move is previewed without another move.
- **Furniture drawn once** (ruling F-137 item 2, C63B-R2S-02). The preview's furniture is already where the release
  puts it. A bone grab therefore takes the dry run alone: no scene tool's own preview transform (Scale's box scale,
  Rotate's turn) is applied on top of it, whatever tool grabbed the bone.
- **Escape** cancels the gesture as now (`scene_abort`). The window drops the preview and draws the last scene answer
  again, with no kernel read.
- **Rows** (both forms): mid-drag OS captures for the manipulator, the creator and one natural-movement tool. Each
  shows the bone, its children and the skin at the pointer before the release.
- **Cost.** Each move costs the dry run, the staged render list (no weights: the payload is the window's) and the
  window's CPU deformation (`deformSkin`). Both are measured per move on the receipt's skin (10,095 vertices, 30 bones),
  pinned both ways (F-39), on the receipt with the other C6.3b budgets.
- **Tests (kernel):** the preview's overlay equals the scene answer read after the release at the same point, for each
  bone tool. A pose drag keeps the stamp, and its D_i equal the committed answer's; a rest drag changes the stamp. A
  preview starts no job and commits nothing (the history and the revision are unchanged). A refused dry run answers its
  code.

## 12. The selection's outline and box during a bone drag (C6.3b round 3; ruling F-145 item 1, C63B-R3L-02)

The live session held a Bone manipulator drag of Hand with the skin Bob selected (box highlighting and Show outline on
selection on). The fill and the bones followed the pointer; Bob's outline and box stayed at the rest pose until the
release, 5,672 pixels between the held and the released pictures. 05 line 400 has the views update live during a drag,
and F-126 has the outline form follow the deformation. §11 previewed the bones, the furniture and the skin's D_i, and
nothing else:
- the box is the scene answer's `overlays.selectionBoxes` (the selected entries' `pixel_box`, a skin's from its
  deformed rest bounds);
- the deformed outline is a TTRD the kernel builds for the outline entry's `pose` (canvas-format §19.7), and
  `canvas_load` refuses any pose but the committed document's.

**The rule.** While a bone drag's preview is drawn, a selected skin's outline and its box are drawn at the preview's
pose, so the held picture equals the released one.

- **The box: answered by the dry run.** The preview's answer gains `selectionBoxes` and `selectionUnion`, read from
  the staged render list by the same function the scene answer's overlays use (`canvas::selection_boxes`), so the held
  box is the one the release's answer draws. The window draws the overlay from the scene with the preview's bones,
  furniture and these two members in place (`withBonePreview`). The window does not bound the previewed outline
  itself: the outline arrives a load later than the answer, and a box from it would lag the bones.
- **The outline: its pose answered, its payload loaded at that pose.**
  - The preview's answer gains `outlines: [{elementId, pose}]`: each selected skin entry's outline key computed in
    the staged document, as the scene answer computes `skinOutline.pose`. It is given only with box highlighting and
    Show outline on selection both on.
  - The kernel keeps, per element, the staged skin placements of the last eight previewed poses (in the session; a
    placement is the skeleton's plane, its pose's D_i behind an `Arc`, and the colours' key).
  - `canvas_load {…, elementId, pose}` (`canvas_skin_outline`) answers a pose kept so, when the element's stamp is
    still the kept one: the same drawing walk deformed by the kept placement. Any other pose is still `canvas.stale`.
    The drawing and the stamp are those of the committed document, which a pose drag does not change. A rest or
    influence drag changes the stamp, so its outline, like its fill (§11), keeps its last drawing until the release.
  - At the release the committed pose is the last previewed one, bit for bit (the same commands on the same document),
    so the released answer names the pose already loaded, and the picture does not change.
- **The window.**
  - While a preview lasts, each outline entry of an element the preview names takes the preview's pose (the model
    keeps the answer's pose to restore at the preview's end, Escape included).
  - The model's usual machinery loads it: one outline load in flight per element, so a continuous drag asks only the
    newest pose when the previous load returns. A load of a pose the preview has moved past is drawn as the held
    outline until the newer one arrives, as a skin keeps its last vertices (§19.2).
  - A preview pose refused as stale (the kernel keeps eight) asks no new scene answer.
  - A scene answer arriving during the preview is drawn with the preview applied again: the skins' D_i and the outline
    poses, where before the skins briefly took the answer's matrices.
  - What is drawn is never dropped: the dropping of outlines no entry shows keeps every entry's drawn resident and the
    answer's poses kept for the restore.
- **Not affected.** The Motion tool's and the scene tools' drag previews (`sceneDragPreview`), and every view with no
  bone preview. `withBonePreview` with no preview is the scene itself.
- **Tests.**
  - Kernel (`c63b_bone_preview`): for the manipulator and natural movement, the preview's `selectionBoxes`,
    `selectionUnion` and `outlines` equal the scene answer's after the release at the same point. The outline payload
    loaded at the preview's pose before the release equals, byte for byte, the one loaded at the committed pose after it.
    A pose not previewed stays `canvas.stale`.
  - Window: the model's preview pose, its load, the held outline while a newer pose loads, no scene re-ask, and the
    restore (`skinOutline.test.ts`); `withBonePreview`'s boxes and union (`bonePreview.test.ts`).
  - E4's OS form, new rows:
    - the skin selected with its outline and box shown, a held Bone manipulator drag, then the release without moving
      the pointer: 0 pixels between the held and the released Camera view;
    - the same with a natural movement (inverse movement) drag.
    The Bone creator's drag cannot move a skin at a held equal to its release: a new bone changes the skin's weights
    (its stamp), so the skin is re-weighted after the release by design (§11).

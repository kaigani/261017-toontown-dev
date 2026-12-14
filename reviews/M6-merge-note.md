# M6 merge note: Staging and animation

Branch `m6-staging-animation` off `main` at `d602880b` (the M5 merge `3a1f4355`, tag `m5`). Builder: Claude Opus 5.5.
Plans, each with its ruling ledger: `reviews/M6-C6.1-plan.md` (from F-1), `reviews/M6-C6.2-plan.md` (C6.2a and C6.2b,
to F-109), `reviews/M6-C6.3-plan.md` (C6.3a and C6.3b, from F-110; the last F-148). Design notes:
`reviews/M6-design-*.md` (fourteen).

**Final (rulings F-136, F-144, F-148, F-149).** Every section is complete for the whole of M6: C6.3b passed with F-148,
and M6 with it. **Two merge commits on `main`:** the first, `5c73bc54` ("Merge M6: staging and animation", the branch at
`b2d09528`, run 49234217807 42 of 42), whose `main` run 49250029106 was red on `cargo deny` alone (serde 1.0.229 yanked
after the branch's run; §6); and the second, "Merge M6: serde 1.0.230 after the yank of 1.0.229" (F-149), the branch
with the lockfile's three serde entries at 1.0.230. **The tag `m6` is on the second.** `5c73bc54` stays on `main` as it
is. The second merge's runs follow this note's commit; they are in the merge's report to the orchestrator (§7's last
row).

## 1. Checkpoints and closures

| Checkpoint | Scope | Closure |
|---|---|---|
| C6.1a | kernel: the 30 C6.1 commands, the Top / Side mapping, the scene answer form 1.3, the new tools in the gesture kernel | **passed (ruling F-26;** product head `2268bf42`, run 46856967420 40 of 40): round 1 five P2 and one design-note correction, round 2 (headless closure) clean; no P1; reviewer file edited under ruling: F-12 only; the round 2 binaries `c61a_r2_*` joined CI unchanged |
| C6.1p | kernel: the commit path (E-44, E-73 pulled forward from M11 C11.1 by F-13): the shared object index, stamping in place, the memory bounds counting what a kept document holds alone, the commit oracle | **passed (ruling F-39,** on the kernel jobs of run 47065986389): round 1 one P1 and four P2, round 2 one P2 fixed and one closed by explanation, one finding withdrawn (F-36); reviewer file edited under ruling: `c61p_r1_revisions.rs` (F-36) |
| C6.1b | window: the Top / Side views, the Animation tools palette and menu, the scene views' context, display options, the Properties transform fields | **passed (ruling F-55;** head `ad602a6e`, run 47243645273 42 of 42): round 1 seven P2 and one P3, round 2 four P2 (three fixed, one closed as consistent), no P1; two round 1 findings rejected as the brief's misreadings; the builder's own OS-form runs found five product defects across the two handoffs; rulings F-40 to F-55; reviewer file edited under ruling: `c44a-r1-live.py` (F-11). **Not met, owner C6.1c (F-49):** the Top / Side navigation, release to the frame showing the commit, an undo's frame (§3) |
| C6.1c | kernel and window: F-40's fourth step (the scene answer's trip; the Top / Side overlay in scene units), and the status bar's description for every native menu item (F-55) | **passed (ruling F-84;** head `8688a9ec`, run 47572038498 42 of 42): three rounds, round 1 two P2 static and one P2 and one P3 live, round 2 three P2, round 3 none; no P1 in any round. Delivered beyond F-49's scope, owed since M4: §2. Not met, owner M11 C11.1, with the ranges of `reviews/M6-C6.1c-handoff-r3.md` §4: release to frame on the plan scene; an undo's frame on the plan scene (not reliably met); navigation work on the plan scene (F-76). The sample scene's release to frame: met on the performance cores, at the target on the efficiency cores (handoff r2 §7) |
| C6.2a | kernel: F-29 (the typed channel edit, the key fast path, the undo of key edits), the Motion and Record tools, the function editor's state and plot, motion recording, the motion-point and channel clipboard, the wedge drag, Select Current Camera | **passed (ruling F-72; head `c6af0ff0`, run 47471687036 42 of 42; round 1 six P2, round 2 clean; F-32's key-edit bound recorded as not met, F-59)** |
| C6.2b | window: the function editor panel, the motion path UI, the camera page, recording's options and dots, paste and cut special dialogs | **passed (ruling F-109;** head `864d4217`, run 47691805504 42 of 42): four handoffs. Findings: round 1 static six P2 and the unbuilt parts of 05 §11, live A two P2, live B seven P2; round 2 static two P2, live C four P2, live D none and one gap (several motion points); round 3 two P2; round 4 none. No P1 in any round. Delivered beyond the first handoff's scope: §2. Budgets: the plot read of a 1,000-key channel 26 to 30 ms on the efficiency cores against the 33 ms window bound (F-85), met; the 1,000-key drag preview reported only (F-86). Open for the user: SI-241, SI-243, SI-244, SI-245; the manual scripts under `reviews/manual/M6/C6.2b-*` |
| C6.3a | kernel: bones and skeletons (the 16 commands), kinematics, skinning in renders and exports, the TTSK payload and its job, the bone tools in the gesture kernel, the bone overlay, E4's bone part | **passed (ruling F-122;** head `1b2d5448`, run 47799006281 42 of 42): three handoffs. Findings: round 1 static one four P2 and one P3, static two four P2, headless one P1 (bones moved out of their skeleton by a generic attach); round 2 one P2 (a cut chain could not be pasted). All closed: 05 §13.1 is a rule of the document, with a registry walk over every command and a repair on open. Reviewer binaries in the suite: `c63a_r1_kinematics`, `_commands`, `_skin`, `_robust`, `c63a_r2_fixes`, `_gestures`, `_skin` (one authorised one-line diff, F-119). Budgets met, one deformation receipt of five at 4.11 ms against 4 ms recorded (F-112). Left for C6.3b by ruling: the Scale tool on bones (F-114), form 1.9's skin members and `canvas_skin` (F-111), the furniture handle kinds, the lock rule's D-39 rows and live step (F-120), the generic moves' rest conversion (F-123). Open for the user: SI-246, SI-247, SI-248 |
| C6.3b | window: the Bone tools palette, the bone overlay and the deformed skin drawn, the bone and skeleton pages, the Timeline's skeleton rows, the Animation menu's items; E4 interactive | **passed (ruling F-148;** product head `2bf7fc65`, run 49218624731 42 of 42): four handoffs, no P1 in any round. Handoff r1 on product head `f3b9c9ea` (run 49107230475 42 of 42); round 1 (a static reading, live A 18 of 24 steps, live B 24 of 25), no P1: four of the handoff's own questions ruled fixes (F-125 the translucent fold, F-126 the deformed outline, F-127 a very large skin's payload: TTSK 2.0, F-128 the budget skin's line), the static reading's nine items (F-130), live A's seven (F-131), live B's three (F-132); F-133 to F-135 on the fix round's questions. Handoff r2 on `2139c6b0` (run 49155504967 42 of 42; `reviews/M6-C6.3b-handoff-r2.md` at `2c6ec71d`); round 2 (a static reading, a live session, a headless session), no P1: the static reading's four fixes and one line (F-137), the live session's three (F-138: the deformed outline off the skin's edge, found to be the fill's triangulation and fixed by the fill grid; a bone click's Timeline selection and page; the first Alt alone after an Alt drag), the headless session none (F-139); F-140 to F-143 on the fix pass's questions. Handoff r3 on `153af04d` (run 49199056596 42 of 42; `reviews/M6-C6.3b-handoff-r3.md` at `382ae7a0`); round 3 (a live session, a headless session), no P1: the live session's one fix (F-145: a selected skin's outline and box drawn at a bone drag's preview pose) and the headless session none (F-146: three observations ruled not defects, recorded under SI-249 and design note 12 §13). Handoff r4 on `2bf7fc65` (run 49218624731 42 of 42; `reviews/M6-C6.3b-handoff-r4.md` at `23527eba`); the closure live check (F-147, `reviews/M6-C6.3b-review-r4-live.md`, merged at `0d78fbd3`): four of four steps, no finding; C63B-R3L-02 closed by its own measure (0 differing Camera pixels between held and released, the outline within 1.42 pixels of the fill's edge at ten points). After the pass, F-147's two riders: the recording rows set their own layout (the scene and Motion group 15 of 15, OS form; `reviews/evidence/M6-C6.3b-r4/rows-scene-os-f147`) and Windows `check`'s next split (§7). Every review branch merged unchanged. Reviewer files edited under ruling: `c63a_r2_skin.rs` case 12 and `c63b_r2_surfaces.rs` case 09b, one expectation each (F-141); `c63b_r2_sparse.rs` case 04/05's memory read on Windows only (F-143); `c63b_r3_invariants.rs` case 10's nondegeneracy assertion removed and case 14's ellipse judged against its sampled polygon (F-146). Reviewer binaries in the suite: `c63b_r2_sparse`, `_surfaces`, `_structure` (F-142), `c63b_r3_geometry`, `_invariants` (F-146), all in `check properties`. Budgets met (handoff r4 §9); one target missed and recorded, a densely filled skin's playback at the highest quality (F-144; §3 item 14). Open for the user: SI-249 |

**M6 passed (ruling F-148):** C6.1a with F-26, C6.1p with F-39, C6.1b with F-55, C6.1c with F-84, C6.2a with F-72,
C6.2b with F-109, C6.3a with F-122, C6.3b with F-148.

CI grew from 40 jobs (M5) to 42: `scene gui` on both systems (C6.1b: the D-39 table's scene, animation and bone rows,
split from `desktop gui` by the rows' family). `check properties` carries whole binaries moved from the `check`
jobs' workspace step (F-63's split): C6.3a's ten (F-115), C6.3b's eleven with its three round 2 reviewer binaries
(F-142), its two round 3 reviewer binaries (F-146), and `tt-executor`'s `c42`, `c42b_r1_review` and `c12_r1_contracts`
(F-147: Windows `check` at 54.3 minutes on a slow runner; 121 tests, one skipped by its module path). Each binary moves
whole and `check` skips its tests by exact name: nothing is dropped.

## 2. What M6 delivered

- **Staging's kernel (C6.1a).** The 30 commands of C6.1 (display, views and nodes), each with its schema, example,
  precheck equal to its handler and availability row; the Top and Side views' mapping (SI-227) in every path that maps
  a view; the scene answer form 1.3 (the Top and Side composition, the display options' overlays in all three views);
  the gesture kernel for Rotate, Skew, Scale, the cycle and temporary tools, 05 §3.5's pick priority, peg-only mode,
  frame-marker picks, ghost and arm drags and the arrow nudges.
- **The commit path (C6.1p; E-44 and E-73 pulled forward from M11 C11.1 by F-13).** One object index shared between
  versions, revision stamping in place, the memory bounds counting what a kept document holds alone, and a commit
  oracle that computes every commit a second time by the general path in every debug test build (§8: what each commit
  still copies).
- **The staging window (C6.1b, C6.1c).** The Top and Side views beside the Camera view, with their navigation (the
  list below); the Animation tools palette and menu; the scene views' context menus and display options; the
  Properties transform fields (SI-225); the scene answer in the commit's trip and the Top / Side overlay in scene units
  (F-40, F-75); the status bar's description for every native menu item (F-55 to F-57, F-73 on macOS).
- **Animation's kernel (C6.2a).** The typed channel edit with the key fast path and its undo (F-29; §8 for what
  remains); the Motion and Record tools; the function editor's state and plot; motion recording (05 §14; F-64, F-65);
  the motion-point and channel clipboard; the wedge drag; Select Current Camera.
- **The animation window (C6.2b).** The function editor panel with its handles, lists, fields, pan, zoom and readout;
  the motion path UI with several selected points (SI-245); the camera page; recording's options and dots; the Paste
  Special and Cut Special dialogs (SI-244); and what it built beyond its first handoff's scope (below).
- **Bones and skin, the kernel (C6.3a).** The skeleton with its bone and skin groups as a rule of the document (05
  §13.1, a registry walk over every command and a repair on open); the 16 bone and skeleton commands; kinematics and
  both natural movements; skinning in renders and exports; the TTSK payload and its job; the seven bone tools in the
  gesture kernel and the bone overlay; the Scale tool on a bone's length (F-114).
- **Bones and skin, the window (C6.3b).** The Bone tools palette and the bone overlay, with a click with any bone tool
  selecting (F-131); the deformed skin drawn on both back ends, each solid record once per sample (F-125), its
  outline deformed too (scene form 1.9's `skinOutline`, F-126); the views following a bone drag live (design note 13
  §11); TTSK 2.0's sparse weights, with a skin past 2^23 non-zero weights drawn undeformed with its notice (F-127,
  F-133); the skin's preparation inside its job, with progress and a Cancel acknowledged at once (F-93, F-134); the bone
  and skeleton pages; the Timeline's skeleton rows and drops; the Animation menu's skeleton items; E4 by real input.
  From round 2's fix pass:
  - a skin's fills are cut by one grid per skin, so a bent fill stays inside its deformed edge, and its line and outline
    pass through the same deformed points (F-140; SI-249);
  - a warped translucent paint is composited once, so no cell boundary shows (F-140 item 2);
  - a click with a bone tool or a scene tool selects the Timeline's rows, makes its node current and shows its page
    (F-138 item 2);
  - Alt's release is left to the system, so the first Alt alone after an Alt drag wakes the menu bar (F-138 item 3);
  - a skin whose new payload fails is drawn undeformed, never in an older pose, and Scale's bone preview is
    transformed once (F-137).
- **Parity and coverage.** The 13 deferred entries M6 owned are all built (§3). The D-39 table covers every new
  control with rows or a reason (CI's `scene gui`); every new command has its recorded example result, and every new
  message code its help line.

**What earlier milestones owed and M6 built** (ruling F-84). C6.1c's fix rounds found these never built since M4, by
the real-input rows of C61C-R1-01, C61C-R1-02 and C61C-R2-02 (`reviews/M6-C6.1c-handoff-r2.md` §4, §5;
`reviews/M6-C6.1c-handoff-r3.md` §3):

- **The navigation tools in the Top and Side views** (02 line 660, 05 §3.1): the Grabber and the Zoom tool chosen
  last act on the view there, as in every view; before, a press in these views always went to the scene tool.
- **The Zoom tool's double click** (02 line 659): it resets the zoom about the double click in all four view types.
  No view type had it.

- **The temporary-pan key** (01 line 831): holding Space at a press pans the view in every view, whatever tool is
  active. No window or kernel code held the key.
- **View › Centre on Pointer** (01 line 595): the command's GUI note named the item, but the menu had none, and the
  kernel knew the pointer only during a gesture. The item now exists, and the window reports the pointer's last
  position over a canvas (`ShellReport.viewPointer`).
- **The hovered control's description** (01 line 876): no toolbar button or tool ever reported one. The status bar's
  description segment was fed only by the native menu. The hovered control now gives its tool tip, cleared when the
  pointer leaves. A test walks the toolbar and tool inventory.

**What C6.2b delivered beyond its first handoff's scope** (ruling F-109; `reviews/M6-C6.2b-handoff-r2.md` §6,
`-r3.md` §5, `-r4.md`): the function editor's handle fields, pan, lock in time, readout, and the panel's show, hide and
side; the pivot path's projection; the mouse wheel and the generic View commands on the plot and on the Timeline (the
Timeline's View › Zoom In / Out, 04 line 650, was declared but not built before); Edit › Paste Special Again, missing
everywhere before (no menu item, key or Timeline item); the motion point page's actions row; several motion points
selected by the extend click (SI-245).

## 3. The deferred list by owner (D-31)

At the start: 31 entries in `desktop/src/ui-bindings/deferred.json`, 13 owned by M6 (1 by C6.1, 12 by C6.2), 18 by
later milestones (M5 merge note §3). **At the merge: 18, none owned by M6** (all 13 built and bound):

| Owner | Entries | Commands |
|---|---|---|
| M7 C7.1 | 6 | `colour.fillMapping.get`, `colour.fillMapping.set`, `colour.missing.list`, `colour.recolour.apply`, `colour.recovery.run`, `colour.selection.apply` |
| M8 C8.1 | 1 | `timeline.soundWaveforms.set` |
| M8 C8.3 | 5 | `doc.asset.embed`, `doc.asset.export`, `doc.asset.list`, `doc.asset.relink`, `doc.asset.remove` |
| M9 C9.1 | 2 | `element.drawing.delete`, `element.drawing.duplicate` |
| M10 C10.1 | 2 | `render.frame.run`, `render.range.run` |
| M10 C10.2 | 2 | `draw.vectorize.preview`, `draw.vectorize.run` |

The work deferred by ruling, by owner:

- **Owned by M6 C6.1c (ruling F-49), closed there:** three of the Top / Side view budgets C6.1b did not meet on the
  plan's scene, pinned both ways (performance / efficiency cores): navigation work p95 20.1 / 31.1 ms and long
  intervals 1.0 / 6.7 % (8 ms, 1 %), release to frame p95 175.9 / 312.3 ms (100 ms), an undo's frame p95 202.7 /
  317.0 ms (150 ms) (`reviews/M6-C6.1b-handoff-r2.md` §3). Drags meet (0.5 / 0.6 ms). C6.1c cut each of them; what it
  did not meet passed to M11 C11.1 by F-75 and F-76 (the next two entries, with their figures).
- **Owned by M11 C11.1 (ruling F-76):** the Top / Side navigation at a thinning-bucket crossing (§8): an incremental
  join of the anchored overlay's items so a crossing frame does not rebuild, join and upload every still item (about
  4 ms of such a frame on the plan's scene). With it (F-75 item 3, design note 4 §8.5): the scene answer written to
  text directly instead of through a JSON value (8 / 19 ms on the plan's scene), not contained while the plane
  conversion and the cut are transforms of the value.
- **Owned by M11 C11.1 (ruling F-75 item 6):** release to frame on the plan's scene. With the scene answer in the
  commit's trip (F-75; design note 4 §8.5) it is 72.7 to 111.6 / 122.5 to 216.8 ms p95 (P / E cores, eight receipts,
  the person's input) against 100 ms. **An undo's frame on the plan scene: not reliably met on either core type**
  (ruling F-83 item 4): 83.1 to 150.1 / 104.0 to 210.4 ms p95 against 150 ms, over the builder's four receipts on the
  final build and the round 2 reviewer's one (`reviews/M6-C6.1c-handoff-r3.md` §4). The sample scene is at
  its 50 ms target: 34.5 / 47.7 and 32.6 / 55.1 ms over two receipts. What remains is the window applying the scene's
  answer after it arrives: on the plan scene 54 to 88 / 120 to 172 ms p95 (`reviews/M6-C6.1c-handoff-r2.md` §7).
- **Owned by M11 C11.1 (ruling F-59; with F-28 and F-37, one family: sharing inside an entry between versions):** F-32's
  bound for `anim.key.add` and `anim.key.remove` on the plan's 200 pegs of 75 to 100 keys (500 ms p95 and 1.5 times the
  unkeyed case), not met; F-29's result accepted as it stands (§8). The five candidates of design note 5 §7.3, with
  their estimates on the performance cores: channels shared between an element's versions (about 290 ms; a model change
  under every channel reader), checks local to the keys changed (about 100 ms), an incremental index update for key
  operations (about 80 ms), change records without serialising each new key twice (about 60 ms), dropped snapshots
  freed off the document thread (up to 97 ms).

- **Owned by M11 C11.1, the small items (ruling F-84):** after a native menu closes with Escape while the pointer
  rests over a toolbar button, the status bar's description stays empty until the pointer moves; 01 line 876 would
  have it name the button under the pointer (C6.1c round 3, step 5; an observation, not a finding).
- **Owned by M11 C11.1, the small items (ruling F-109):** in the function editor's plot, an Alt-click that adds a key
  leaves the previously selected key selected, so a Delete right after it removes the old key, not the new one. 05
  line 847 does not ask for the new key to be selected (C6.2b round 4, step 9; an observation, not a finding; no change
  in M6).
- **Owned by M11 C11.1, the small items (ruling F-124):** `anim.depth.move`'s precheck grows with the selection's size,
  about 12 ms per call at 10,000 selected; c41's steady availability pass is 64 ms against its 100 ms ceiling (C6.3b
  handoff §3).
- **Owned by M11 C11.1, the small items (ruling F-134 item 4):** a skin's preparation (its rest tessellation, design
  note 12 §12) cannot be interrupted, and it grows worse than linearly with a dense stroke. One pencil line of 4,800
  points at the highest quality fills as one non-zero path of 811,180 vertices in 39.0 s on the performance cores and
  63.4 s on the efficiency cores. A Cancel during it takes effect when it returns; the window says "Cancelling…" at
  once (F-134 item 1).
  - **The growth** (`c63b_preparation`, one bone): 600, 1,200, 2,400 and 4,800 points take 0.31, 0.69, 3.5 and
    39.0 s. Each doubling costs 2.2, 5.1 and 11.1 times as long, about vertices^1.75.
  - **The plan's receipt skin** (10,095 vertices, 30 bones) prepares and weighs in 13.6 to 21.2 ms.
  - **The fix:** divide the fill, or make the tessellator cheaper for a dense outline (C6.3b handoff r2 §10).

- **Owned by M11 C11.1, a target (rulings F-144, F-96): a densely filled skin's playback at the highest quality.**
  F-140's filled band (a closed pencil band of 2 × 240 points, 600 × 80 units, painted inside, 30 bones) takes 10.3 /
  18.4 ms p95 of the view's work per frame in playback at the highest quality (performance / efficiency cores) against
  the 8 ms target; at medium 2.7 / 4.8 ms. 77 % of its 70,139 vertices are its own closed line, sampled 32 a segment;
  the fill grid adds 2.5 % of the weight pairs (`reviews/M6-C6.3b-handoff-r3.md` §4). No bound.

- **Owned by M9 (ruling F-94): the skeleton motion templates.** 05 §13.7: "The application SHOULD ship ready-made
  skeleton motion templates (library, section 08) for human and animal rigs in front, side and three-quarter views,
  covering at least walking, running, jumping, dancing, waving, sitting, stretching and idle head movements. The content
  is to be authored fresh." They go with M9's library.

- **Owned by M11 C11.1 (ruling F-85 option b):** a smaller function plot answer. The window's plot read of a
  1,000-key channel at 1,000 columns carries about 190 KB (the curve once a column, the keys with their handles); the
  curve as rounded or binary numbers would cut the transfer and the host's serialisation. The read's bound is 33 ms
  (F-85); C6.2b measured 27.5 to 30.3 ms p95 on the efficiency cores (`reviews/M6-C6.2b-handoff.md` §6).

**The M11 C11.1 list, in one place** (each item's figures are in the entry named):

| # | Item | Ruling | Where |
|---|---|---|---|
| 1 | Top / Side navigation at a thinning-bucket crossing: an incremental join of the anchored overlay; the scene answer written to text directly | F-76, F-75 item 3 | above; §8 |
| 2 | Release to frame on the plan's scene; an undo's frame there (not reliably met) | F-75 item 6, F-83 item 4 | above |
| 3 | `anim.key.add` / `.remove` on 200 heavily keyed pegs against F-32's bound: the five candidates of design note 5 §7.3 | F-59 (with F-28, F-37) | above; §8 |
| 4 | A commit on a single very large entry: diff and change records from the staged patch | F-28 | §8 |
| 5 | Each commit's three per-version copies: shared pages behind `Arc` | F-37 | §8 |
| 6 | A smaller function plot answer | F-85 option b | above |
| 7 | A lost graphics context re-created, with a message | F-79 | §8 |
| 8 | Playback's reads per frame: one per-frame notice of the current cell's facts | F-82 item 4 | §8 |
| 9 | The status bar's description after a native menu closes with Escape over a toolbar button | F-84 | above |
| 10 | The function editor's Alt-click: the new key selected | F-109 | above |
| 11 | `anim.depth.move`'s precheck growing with the selection | F-124 | above |
| 12 | A skin's preparation: interruptible, and cheaper for a dense outline | F-134 item 4 | above |
| 13 | The macOS `lint` job's IPC boundary test near its 120 s bound | proposed (§6) | §6 |
| 14 | A densely filled skin's playback at the highest quality (a target, no bound) | F-144 | above |

## 4. The open spec issues for the user (SI-092 first, then those M6 raised, SI-225 onward)

Each is built on its interim decision; the user's answer changes the item named. Full text: `plan/spec-issues.md`.
SI-234 was withdrawn (C6.1a: the scene had its camera). No spec issue was raised after SI-249.

| SI | Interim decision | Question for the user |
|---|---|---|
| **SI-092** (M3 C3.1; the first open question of M6) | M3's decision stands (F-42): the 04 commands take only pegs, cameras, skeletons, bones and effects as parents (`element.notParentable`); a limb that carries another gets its own peg. Documents whose trees already hang elements under drawings stay valid. The cut-out puppet script follows it (`reviews/manual/M6/C6.1b-cut-out-puppet.md`) | may a drawing element carry attached nodes, as 05 §7.4 step 2 and 10 §4.6 say, or only pegs, cameras, skeletons, bones and effects, as 04 line 517 and §9.2 say? Then align 04 §9.2 or 10 §4.6 |
| SI-225 | the Properties transform fields edit static values (05 §8) | keyed (04 §6.1) or static (05 §8)? |
| SI-226 | two display options in their 01 keys, six in the settings store, `effects` from `fx` | add six keys to 01 §7.3? |
| SI-227 | the Top / Side scale, scene points and depth readings | confirm the readings |
| SI-228 | one slot state for Switch Active View | one command? |
| SI-229 | the per-node path display in `session.json` | a spec A read-back member? |
| SI-230 | one hierarchy operation for both families | equivalents, or retire one? |
| SI-231 | snap last keyframe behaves as 05 §6.5 | correct 01's description? |
| SI-232 | ruled F-15: one state in the 01 §7.3 keys; "always visible" default kept off (c43a_r1_review case 6 pins it; sent) | open for the user; the default awaits the orchestrator |
| SI-233 | `keepWorld` corrects the static values only | what do key offsets add? |
| SI-235 | the in-session `doc.diff` reports net changes only, as M1 built it (ruling F-36) | carry revision-only changes too, and make it agree with D11's cross-session form? |
| SI-236 | a click on a keyframe moves the current frame to it, as Previous / Next do (ruling F-60; `moveCurrentFrame` defaults to true) | should a click leave the current frame? |
| SI-237 | the add-key modifier is the alternate modifier (Alt / Option) | which key, and the function editor's remove, duplicate and timing modifiers? |
| SI-238 | the recording options per user in the settings store, no 01 §7.3 key (ruling F-64) | add three keys to 01 §7.3? |
| SI-239 | `anim.point.paste` answers `applied: [property]`, `skipped: [{property, reason, pointIds}]` (ruling F-66) | confirm the element types of the row's two arrays? |
| SI-240 | a recording onto a `velocityBased` channel with earlier keys keeps the curve type, exact at each recorded frame (ruling F-68) | refuse, convert or keep? |
| SI-241 | the function editor's remove, duplicate and timing modifiers: Alt+click removes, primary+drag duplicates, Shift+drag moves in time (interim) | which keys? |
| SI-242 | View › Centre on Pointer from the native menu takes the pointer's last position over the view's canvas; a key bound to the command takes the point under the pointer (ruling F-83 item 5) | which point should the menu form take: the last position over the canvas, the point last clicked, the selection's centre, or none (a key only)? |
| SI-243 | Add Default Keyframe is 05's Add keyframe (`anim.key.add` at the row's or the clicked frame) | or the channels' default values? |
| SI-244 | Cut Special in the scene: the window sends `anim.channel.cut`; an agent's `edit.cutSpecial` in the staging context refuses, naming it; the user's origin unchanged, so the behaviour differs by origin (rulings F-88, F-100, interim) | should `edit.cutSpecial` take channels there, or refuse? |
| SI-245 | several motion points are selected with the Motion tool by a click with the extend modifier (Shift), adding or removing a point of the same path; a point of another path starts a new selection (ruling F-107 item 1, interim) | which gesture selects several motion points (05 lines 457, 702 ask for them and name none)? |
| SI-246 | the Bone creator's new-chain modifier is the alternate modifier (Alt / Option), as SI-237's add-key modifier; on Windows the menu bar stays asleep after Alt held through a drag, as Windows itself keeps it (rulings F-69, F-113, F-138 item 3; interim) | which key is the new-chain modifier? |
| SI-247 | the Bone creator's active skeleton is that of the first selected (else the current) skeleton, bone or skin element (ruling F-113; interim) | is that what 05 line 971 means by "no skeleton is active"? |
| SI-248 | a root bone's position keys are kept and ignored when it is chained, acting again if it is unparented; every writer refuses to change them (ruling F-116 item 2; interim) | should chaining remove them in the same step, or refuse while it has them? |
| SI-249 | a skin with a vector fill takes the bitmap grid's lines as sample points too: its fills are cut by one grid per skin (the larger side of the fills' rest bounds over 8, 16, 32 or 64), and its fills' rings, strokes' centre lines and the outline pass through the quality's samples plus the grid crossings; up to 10.75 units from the samples-only polygon at medium on the review's rig (ruling F-140; interim). Measured consequence (F-146): the edge is that polygon, 5.51 pixels (0.0689 field) from the dense curve at medium and 1.09 (0.0136 field) at highest at 80 pixels a field. A curved skin at rest is its samples' polygon: a cubic ellipse 1,284 pixels over 1 level at medium (largest 218) against the same drawing outside a skin (interim: as built) | should 05 §13.3 step 5 name the grid's crossings as samples of a vector skin, or keep a fill on the quality's samples alone? Second (F-146): should a skin whose bones are all at rest be drawn undeformed exactly, at the cost of a visible change when a bone first moves? |

## 5. Other questions for the user (not spec issues)

| Question | Interim (ruling) | Where |
|---|---|---|
| The concrete key for Move Forward: `Primary+Alt+Up` | accepted for now; no collision in any mode of the default key map (F-41) | `crates/executor/src/keymap-default.json`; D-39 row "Animation keys › Move Forward" |
| The concrete key for Move Backward: `Primary+Alt+Down` | as above (F-41) | D-39 row "Animation keys › Move Backward" |
| The concrete key for Cycle Rotate Tools: `Shift+R` | as above (F-41) | D-39 row "Animation keys › Cycle Rotate Tools" |
| The macOS native menu's hover descriptions: a person's check that the status bar names the highlighted item | open (F-84) | `reviews/manual/M6/C6.1c-macos-menu-descriptions.md` |

## 6. Tests that failed on a run later made green, and what was done (the M11 list)

| Test (owner) | Runs | Done |
|---|---|---|
| the reviewer's `tests/adversarial/c43b-r2s-static.py` (parity counts: `total == action + read + agent + deferred`) on both `check` jobs; `lint` and `desktop diagnostics` clippy (`-D warnings`: a function not yet used) | 46786294097 (on `f12d288b`, cancelled once superseded) | **defects of that intermediate commit, not margins:** the parity manifest (`desktop/src/ui-bindings/parity.json`) was regenerated only in `e97588cd` (the worktree had no `node_modules` until then), and `anim_display::peg_only` was used only from `e97588cd`. Locally on the later head: 86/86 reviewer Python suites, clippy clean. No reviewer file touched |
| the builder's `scripts/mcp-conformance.py` ("pointer in the top view answers notImplemented"), `headless without a display (ubuntu)`: it pinned the Top view's old refusal | 46797655221 (on `46dd7835`) | `cb5550aa`: the check asserts the new behaviour (an ok answer, a hover with no drawing point); the same pin in `crates/mcp/tests/protocol.rs`, `c33_render`, `c42` updated |
| the builder's `c12_registry::stubs_and_declarations_name_their_owners` (its example stub `anim.flip.apply`, implemented in C6.1a) on both `check` jobs; Prettier on five desktop files on both `lint` jobs | 46800684897 (on `cb5550aa`) | `12f3b628`: the example is `anim.bone.create`; the files formatted |
| the builder's `c41` `kernel::the_catalogue_covers_01_section_7_3` (F-15's kept default against 01 §7.3) and `availability::passes_stay_constant_on_a_large_project` (steady pass 198 ms against 11.6 ms with every element selected) on both `check` jobs; rustfmt on the four F-12 lines of `c43a_r1_review.rs` on both `lint` jobs; the builder's `crates/registry/tests/declared.rs` samples `anim.prefs.set` and `anim.flip.apply` (found locally) | 46813929315 (on `12f3b628`) | **a defect of C6.1a, not a margin:** the host's completion copied the staging selection for every reference of every pass, and `anim.hierarchy.attach`'s cycle check rebuilt the parents map for each child; fixed (the copy only for its three commands, the cycle check over the parent's chain once, both prechecks memoised by revision, O-24); the catalogue test names F-15's one exception; the F-12 lines formatted (no other line); the registry samples moved to still-declared commands |
| `cargo deny --locked check` on `check (macos-latest)`: "detected yanked crate" (`pin-project-lite` 0.2.17, through tokio and tracing) | 47025685299 (on `fc37faa2`, cancelled once superseded) | **not the product:** the registry yanked the version during the run; `a6b70a7b` moves the lockfile to 0.2.19 (no manifest change); `cargo deny` passes locally and on 47029839310 |
| the builder's `tt-desktop` `tests::diagnostics_build_registers_the_m0_commands` on `desktop diagnostics (macos-latest)` (and Windows): it compared the first 26 registered names to a list of 27 | 47041121239 (on `68a731a1`, C6.1b) | **a defect of C6.1b's test change:** `scene_gesture` was added to the expected list without widening the slice (the registration was right); the slice is 27. The diagnostics job (clippy and tests with `m0-diagnostics`) was not in my local gates; it is now |
| the builder's D-39 row "main toolbar › playStop" on `desktop gui (windows-latest)`: past its 60 s bound (70.3 s, then 148.3 s; 39.4 s on the run before C6.1b), its reads during playback waiting (13 s before C6.1b, 25 s, then 51 s) | 47041121239 (on `68a731a1`), 47065986389 (on `b2f914d2`) | **the row passes on 47088760226 (`12a3c8ae`) under 30 s, with no rerun of a failed job.** Found in C6.1b's code: the Properties transform fields re-read the node and the hint on every frame change during playback (fixed in `43383432`, Vitest); the second failure came after that fix. Not reproduced on the workstation in any form (full speed, the GPU off, four efficiency cores, the row alone and the whole share: the build before C6.1b and C6.1b's within 5 %, Play/Stop 4 to 8 s). The Windows runner's own speed varied: the same share took 1,344.7, 1,428.4, 1,494.9 and 975.9 s on the four runs (macOS 952 to 1,032 s); the playback row is the most sensitive to it (its history: 18.5 s, 385 s, 507 s, 39.4 s). Cause beyond the fixed reads not established |
| the `lint` format gate on both systems: the three C6.1p round 2 reviewer files are not rustfmt-clean | 47065986389 (on `b2f914d2`) | merged unchanged under F-38; named in `scripts/check-rust-format.py`'s reviewer list (`7bd5c50d`, declared CI edit) |
| `desktop gui (macos-latest)`: the C4.1 e2e's "the OS window has the requested size, which the kernel holds" and "the window geometry persisted" (the kernel reported a 1,024 x 677 screen and the 860 x 600 window maximized; after the restart a 1,920 x 1,080 screen) | 47440993699, attempt 1 (on `8fdf36ac`) | **a runner fault**, as M5's run 46557338648 (the runner's display changed size within the job; C6.2a does not touch window geometry): the failed job rerun alone (attempt 2) |
| the builder's `frontend_schemas::commands_module_is_current`, then `c21_example_results` (`check`, both systems) | 47346145649, 47359903111 (C6.2a) | **missed regeneration:** a command added without `commands.ts`, then without its recorded example results; regenerated (the six steps are now a checklist) |
| the reviewer's `c31_r1_selection_budget` (`check (windows-latest)`: the worker busy after a cancelled 100,000-cell selection) | 47409294395 (on `e0804f4c`), 47416204177 (on `3c80f4b7`) | **a product defect of C6.2a, fixed:** the function editor's default node, read before and after every command, copied the selections and parsed each cell reference (76 ms, then 25 ms a call); borrowed lists and a prefix test (`3c80f4b7`, `6abfa6e5`): a read after the selection 4 ms, the worker free 20 to 28 ms after a cancellation. The reviewer file unchanged |
| the `lint` format gate on both systems: `crates/executor/src/commands/mod.rs` out of rustfmt's module order | 47437643328 (on `6abfa6e5`, cancelled once superseded) | **a format fault:** a script-added module line; formatted (`8fdf36ac`) |
| the builder's three D-39 rows of the C6.2b fix round that read the page in the MCP form (`scene gui`, both systems) | 47629812473 (on `ccc6ff11`) | **the rows, not the product:** the MCP form has no page; they now read the kernel's facts there (`reviews/M6-C6.2b-handoff-r2.md` §1, §7) |
| `c21_example_results` (`check (macos-latest)`: `anim.bone.reach.apply`'s recorded result differed in the last bits); `c12_kernel_state` (`check properties`, both systems: the `skin.remove` example without Bob in the skin); the registry's `owners` and `tests/declared.rs` samples (`check (windows-latest)`) | 47659979826 (on `279e194f`) | **C6.3a step 2's commands, stale before C6.2b round 2:** the bone maths moved to `tt_anim::num`'s deterministic functions (ADR-0019) and the result recorded again; the example's preparation added to `c12_kernel_state`; a prefix owner rule for bones and skeletons; remaining stubs as the registry's samples (`reviews/M6-C6.2b-handoff-r3.md` §4) |
| `check-message-help.py` (`check`, both systems: the new code `canvas.stale` without help) | 47683083752 (on `62494298`) | **a gate not run before the push:** the help line added; the gate stops the job before the workspace tests, so the round's tests first ran on 47691805504 (`reviews/M6-C6.2b-handoff-r4.md` §1) |
| `c62a_key_model::the_key_edits_agree_with_an_independent_editor` (`check (macos-latest)`; a random sequence found it) | 47707954704 (on `0a9fe494`) | **a product defect (C6.2a code):** `anim.key.add` stored a `scale.x` key of 0, outside SI-101's domain that `anim.function.set` refuses; `anim.key.add` now refuses it; the case as a deterministic test (`reviews/M6-C6.3a-handoff.md` §9.2) |
| the reviewer's `c12_r2_contracts::standalone_m1_element_types_roundtrip_undo_redo` (`check`, both systems) | 47747023810 (on `2fdaa60d`) | **a product change met an M1 oracle:** a bone pasted alone went to the top level, which F-118's structure rule refuses; it now joins its skeleton's bone group; the reviewer's test passes unchanged (`reviews/M6-C6.3a-handoff-r2.md` §1) |
| `cargo deny --locked check` (`check`, both systems): RUSTSEC-2026-0649 and -0650 against serde_json 1.0.154 | 47781614965 (on `f259b050`) | **advisories published since the last green run:** serde_json updated to 1.0.157 in `Cargo.lock` (`reviews/M6-C6.3a-handoff-r3.md` §1) |
| the builder's `tt-desktop` `tests::diagnostics_build_registers_the_m0_commands` (`desktop diagnostics`, both systems): it compared the first 31 host commands, and `canvas_skin` made 32 | 49081536248 (on `4825983e`, C6.3b) | **a defect of C6.3b's test change**, as C6.1b's (above): the slice is 32 (`bf927769`) |
| the builder's `c41` `availability::passes_stay_constant_on_a_large_project` (`check (windows-latest)`: steady pass 123.5 ms against 100) | 49093170603 (on `795b91ec`, cancelled once superseded) | **a product defect of C6.3b:** the Animation menu's three skeleton prechecks built a map of the whole scene per step in every availability pass; a node's parent and ancestors now come from one walk of its scene's tree (`00fc72cd`; `reviews/M6-C6.3b-handoff.md` §3) |
| the builder's eight bone-tool D-39 rows, MCP form (`scene gui`, both systems) | 49098814481 (on `00fc72cd`) | **the table's own faults** (undo labels; a bone placed below the view), fixed locally before the run in `6be494c3`; green on 49107230475 |
| `desktop/src/ipc/boundary.lint.test.ts` "the committed source tree is clean and no deeper than the per-depth rules cover" (`lint (macos-latest)`): timed out at its 120 s bound (the file took 152 s) | 49129521391 (on `971572d8`, a design note commit) | **a margin, not a defect: not rerun, not changed.** `desktop/src` was unchanged since the green run 49107230475 (`f3b9c9ea`), where the same test took 92.4 s on the macOS runner; after it 102.6 s (49141459812) and 37.9 s (49155504967); on Windows in the red run itself 53.4 s. It lints the whole committed tree in one test; proposed for M11 C11.1 (§3 item 13): split it by directory or raise its bound with a measured margin. No product commit during C6.3b's round 2 (F-136) |
| the reviewer's `c63a_r2_skin` case 12 (`check`, both systems: the exact `4 * n` fill vertex count); the builder's byte gate's scene click (`drawing byte gate`, both systems: one command expected); the D-39 Timeline row "sheet: a click on a cell selects it and makes it current" (`timing gui (macos-latest)`: no `xsheet.grid` after 5 s) | 49178353744 (on `3556bc77`, C6.3b round 2's fix pass) | **the fix pass's own changes met two pins, and one margin:** the fill grid adds fill vertices, so case 12's count was extended to "every ring sample is a fill vertex, every fill vertex in the square" (F-141, one expectation); F-138 item 2's click sends three commands, now the gate's expectation (`dea98a2d`). The sheet's wait is 20 s (`timingCheck.ts`); its cause is not established (Windows passed the case in the same run) |
| the reviewer's `c63b_r2_sparse` case 04/05 (`check properties (macos-latest)`: `powershell.exe` not found) | 49186908799 (on `dea98a2d`, the first run after F-142's split) | **a Windows-only read in a reviewer case that had never run on macOS** (before the split, `check` stopped at an earlier failing binary): its peak memory read and bound run on Windows only (F-143, `153af04d`); every other assertion runs on both systems |
| `desktop gui (macos-latest)`: the D-39 row "drawingView chrome › sceneBackground" read the control disabled in the window's tree | 49234217807, attempt 1 (on `b2d09528`, the branch's final head) | **a runner timing fault, not the product:** product code unchanged since `2bf7fc65`, where the row passed; the failed job rerun alone (F-148 item 4) passed on attempt 2 |
| `cargo deny --locked check` (`check`, both systems; every test passed): "detected yanked crate" for `serde`, `serde_core` and `serde_derive` 1.0.229 | 49250029106 (on `main`'s first merge `5c73bc54`) | **yanked after the branch's green run:** the lockfile's three entries moved to 1.0.230 (F-149; no other change, no manifest change); `cargo deny` passes locally; the branch merged into `main` a second time |

## 7. CI: the long jobs' durations (ruling F-63)

`check (windows-latest)`, the longest job: its limit is 85 minutes since F-63 (from 65, O-4's hang guard). When a warm
Windows run passes 55 minutes, its test step is split into two jobs by crate or test-binary prefix (F-63 condition 1).

| Run | Cache | Build (to the first test binary) | Test step | Job | Result |
|---|---|---|---|---|---|
| 47301977966 (`7f0452ab`) | warm (`0a449f5a`) | about 13 min | 40.9 min | 44.8 min | green |
| 47380086739 (`dc266554`) | cold (rust-cache's environment hash changed to `e1b6a3b4`, same `rustc 1.98.1`) | about 30 min | over 31 min, cancelled | 65 min (the old limit) | cancelled, no test failed |
| 47396925888 (`9706ad83`), the first after F-63 | cold (`e1b6a3b4`, saved after it in 2.7 min) | in the test step | 52.8 min (the build and the tests) | 59.9 min | green |
| 47409294395 (`e0804f4c`) | warm (`e1b6a3b4`) | 17.0 min | stopped after 27.1 min: `c31_r1_selection_budget` failed (the read after a 100,000-cell selection took 76 ms on the workstation: the function editor's default node parsed every cell reference of the Timeline selection, before and after each command; fixed by skipping cell references, the binary passes four runs out of four) | 30.9 min | red, fixed |
| 47416204177 (`3c80f4b7`) | warm (`e1b6a3b4`) | (not read) | stopped at `c31_r1_selection_budget` again: on the runner the selection passed the 200 ms budget and the worker stayed busy 177 ms after the cancellation (the full selection 292 ms). Measured on the workstation with a budget that cancels: every call after a 100,000-cell selection still paid about 25 ms in the function editor's default node (the selections copied, each reference's frame parsed); fixed by borrowing the lists and a prefix test: a read after the selection 40 to 4 ms, the worker free 20 to 28 ms after a cancellation (the full selection 87 ms) | 23.5 min | red, fixed |
| 47440993699 (`8fdf36ac`) | warm (`e1b6a3b4`, full match) | 16.5 min | 48.5 min | 52.0 min | green (under F-63's 55 minutes, close to it) |
| 47450550508 (`613f1055`, C6.2a's product head) | warm (`e1b6a3b4`, full match) | (not read) | 43.3 min | 47.5 min | green |
| 47471687036 (`c6af0ff0`, C6.2a round 1's fixes) | warm | (not read) | (not read) | 50.9 min | green |
| 47481626884 (`c5fbd39a`, F-72's merge of round 2 and its record) | warm | (not read) | (not read) | 53.7 min | green, 42 of 42 (under F-63's 55 minutes) |
| 47489330152 (`a96a8e69`, C6.1c's anchored part and item 3) | warm | (not read) | (not read) | 37.3 min | red, 39 of 42: `lint` on both systems (Prettier's check on four new canvas files; fixed in `44b0d7df`, and the check is now in the pre-push steps) and `desktop gui (windows-latest)` (D-39 "main toolbar › playStop" past its 60 s bound, 70.6 s, its reads while playback ran 28.5 s; the share 1,458.8 s against 1,071.3 s on 47481626884; locally the row alone 3.8 s at full speed and 7.5 to 7.6 s on four efficiency cores with the GPU off, as C6.1b's 4 s and 7.1 to 8.3 s: no product change reproduced; not rerun) |
| 47505139207 (`e626883f`, C6.1c's head: item 3 on macOS, F-73) | warm | (not read) | (not read) | 46.9 min | green, 42 of 42 (the macOS delegate test ran headless, 7 checks) |
| 47717668928 (`aac36e5f`, C6.3a's handoff) | warm | 19.3 min | 53.6 min | 57.1 min | green, 42 of 42 (past F-63's 55 minutes: the split, F-115) |
| 47766315410 (`f4a3355e`, C6.3a round 2, after F-115's split) | warm | (not read) | (not read) | 46.5 min | green, 42 of 42; `check properties` 31.5 min with C6.3a's ten moved binaries |
| 47799006281 (`1b2d5448`, C6.3a's closing head) | warm | (not read) | (not read) | 53.6 min | green, 42 of 42; `check properties` 34.4 min |
| 49107230475 (`f3b9c9ea`, C6.3b handoff r1) | warm | (not read) | (not read) | 49.3 min | green, 42 of 42; `check properties` 39.3 min |
| 49141459812 (`04f87151`, C6.3b's fix round) | warm | (not read) | (not read) | 47.8 min | green, 42 of 42; `check properties` 26.0 min |
| 49155504967 (`2139c6b0`, C6.3b handoff r2) | warm (restored in 25 s) | (in the test step) | 52.9 min | 56.2 min | green, 42 of 42; `check properties` 36.6 min. **Past F-63's 55 minutes:** C6.3b's binaries moved to `check properties` (F-142) |
| 49186908799 (`dea98a2d`, C6.3b round 2's fix pass, the first after F-142's split) | warm | (not read) | 50.8 min | 54.0 min | 41 of 42: `check properties (macos-latest)` red (F-143; §6); `check properties` Windows 38.2 min |
| 49199056596 (`153af04d`, C6.3b handoff r3) | warm | (not read) | 37.2 min | 40.0 min | green, 42 of 42; `check properties` 45.0 min (Windows), 33.1 min (macOS); `check (macos-latest)` 42.5 min |
| 49218624731 (`2bf7fc65`, C6.3b handoff r4) | warm (full match) | 19.0 min | 51.0 min | 54.3 min | green, 42 of 42 (under F-63's 55 minutes, close to it: a slower runner, the build and the tests about 40 % longer than 49199056596's with fewer tests); `check properties` 28.2 min (Windows), 30.9 min (macOS); `check (macos-latest)` 40.8 min |
| the branch's final head (F-148, with F-147's split) and `main`'s merge | | | | | in the merge's report to the orchestrator (F-148 item 7) |

## 8. Known limits

M5's §8 limits stand (the commit cost on heavy scenes, keying cost as keys accumulate). M6's, newest last:

- **A lost graphics context is reported and not restored (ruling F-79; M11 C11.1).** When the WebGL2 context or the
  WebGPU device of a canvas view is lost, the canvas's summary reports it at once (`lastError`, from the
  `webglcontextlost` event or the `device.lost` promise; C6.1c's fix round) and nothing is re-created. The view goes
  blank, later edits never appear in it, no message is shown to the person, and only a restart of the application gives
  it a new context. Verified: a forced WebGL2 loss (`WEBGL_lose_context`) in the running application on Windows: the
  report within 58 ms, the blank view before and after an edit (`reviews/evidence/M6-C6.1c/context-loss`); the code
  paths of both back ends (no restore handler, no message). Not verified: a loss from the driver or the device (only the
  forced loss was run), the WebGPU back end's loss in the running application, and macOS.
- **Playback's reads per frame (ruling F-82 item 4; M11 C11.1).** While playback runs the window sends about eleven
  reads per played frame (about 270 a second at 24 fps). On the workstation, counted over 5 s of playback through the
  debugging port, with the default layout (`reviews/M6-C6.1c-handoff-r2.md` §1):
  - `cell.selection.get` 3.3 a frame and `ui.statusBar.get` 1.4;
  - once a frame each: `element.get`, `xsheet.exposures.get`, `element.drawing.list` and `draw.viewMapping.get`;
  - the camera list's `anim.camera.list` and `anim.camera.current.get`, removed in C6.1c's fix round;
  - the UI tree report, once a frame.

  The components that show the current cell re-read it on every frame by E-84's design. Carrying the current cell's
  facts in one per-frame notice, in place of several reads, changes that design and goes to M11 C11.1. On a GPU-less
  runner the D-39 playStop row's time ranged from 9.7 to 503.1 s. C6.2b bounds the queue (one read in flight per
  component and kind, F-82 item 3); this item is the cut in the reads themselves.
- **The function editor's drag preview on a very long channel (ruling F-86).** A key drag previews through one read a
  move. On a 1,000-key channel that read takes about 43 ms p95 on the efficiency cores (about 22 ms on the performance
  cores), so the preview shows every second or third move; the newest position always wins, so it never falls behind.
  At the sample scene's size (10 keys) it is within one display frame (5 ms).
- **Top / Side navigation at a thinning-bucket crossing (ruling F-76; M11 C11.1).** On the plan's scene the work per
  frame while navigating is **not reliably met on either core type** (ruling F-83 item 4): 6.4 to 9.0 / 9.7 to 15.7 ms
  p95 (performance / efficiency cores) against 8 ms. That spans the builder's receipts (C6.1c handoff §4: 8.4 / 12.9;
  handoff r3 §4: four receipts) and the round 2 reviewer's 9.0 / 15.7. No long intervals (design note 4 §8.4). A pan or a zoom within the bucket keeps every anchored item;
  a zoom that crosses a power-of-two bucket (half the measured zoom steps, by design, `docs/canvas-format.md` §14.2)
  rebuilds, joins and uploads every still item, about 4 ms of such a frame (the navigation profile). No Worker
  (F-50); an incremental join is the ticket's.
- **A correction to M5's known limits (ruling F-27, C6.1p).** M5's §8 believed that the undo history's memory grows
  with the square of the keys added, because a key added to a curve changes its key list's length and the model's diff
  then replaces the whole list; its fix, a key-list diff by frame, was listed for M11 C11.1 (M5 §3, E-44). Measured in
  C6.1p (`reviews/M6-C6.1p-handoff.md` §3, §7 question 1; `reviews/M6-design-commit-path.md` §10): the model's diff
  of a keyed array (`keyed_array_diff`, since M1 C1.2) already records one operation per added or removed key, so a
  step is about 4.8 KB at 2,500 keys on one peg and does not grow with the keys; the 20 GB came from the revision log's
  and the history's whole-document copies before C5.2a's bounds and C6.1p's sharing, not from the undo record. The
  key-list diff is dropped (F-27). What remains: a key **move** keeps the list's length, so its diff compares the list
  item by item (one operation per key whose position changed). `anim.key.add`'s own cost with many keys is C6.2a's
  (F-29).
- **A commit on a single very large entry stays slow (ruling F-28; M11 C11.1, with M4's very large drawings, M4 §5).**
  A commit that touches the 20,000-stroke drawing took 145 ms p95 before C6.1p and 128 ms after: what remains is
  proportional to the drawing, not the document (parsing and validating the staged drawing, serializing it before and
  after for the verified diff and the change records, rebuilding its own index shard). Proposed with the ticket, not
  built: compute the verified diff and the change records from the staged patch operations instead of re-serializing
  the drawing before and after, and update the drawing's index shard for the objects the patch names instead of
  rebuilding it; neither changes a format or a behaviour, and both keep the commit oracle. Nothing in M6 stands on it.
- **Each commit copies three per-version structures (ruling F-37, C6.1p round 2; M11 C11.1, beside F-28).** Every
  revision the session keeps owns its own copy of the index's entry tree, the document's entry collection trees and
  its validated-entry map; the revision log and the history count them (F-30), so the memory bound holds. Measured
  (release, 200 clones each, mean / p95; `tt-model` `document::index::measurements::index_tree_clone`):

  | Per-version copy | 20,000 entries | 200,000 entries |
  |---|---|---|
  | The index's entry tree | 0.65 / 0.78 ms | 9.3 / 11.2 ms |
  | The entry collection trees | 0.40 / 0.48 ms | 5.0 / 8.6 ms |
  | The validated-entry map | 0.39 / 0.44 ms | 11.3 / 13.9 ms |

  Together about 1.4 ms a commit and 3.4 MB per kept revision at 20,000 entries (the product's 256 MiB keeps about 79
  revisions there). Proposed with the ticket, not built: share the three in pages behind `Arc` (a persistent tree of
  fixed fan-out, copy on write per page, no new dependency), so a commit copies only the pages it touches and a kept
  revision holds only those. **For the user:** a document of about 200,000 entries pays about 26 ms a commit for these
  copies today.
- **Keying many heavily keyed pegs at once takes a second or two (ruling F-59; M11 C11.1, beside F-28 and F-37).** In
  plain words: keying 200 pegs that each hold about 100 keys takes about one second on the performance cores and two on
  the efficiency cores; one peg takes 5 to 10 ms. Removing a key on those 200 pegs takes about 1.4 s and 2.5 s; moving a
  key on one of them 13 and 24 ms; undoing or redoing any of these costs no more than the edit (F-59 item 3). Measured
  (release, the plan's scene, pinned, p50 / p95 ms; `reviews/M6-design-channel-edit.md` §7):

  | Command on the 200 keyed pegs | Performance cores | Efficiency cores | Before C6.2a (performance / efficiency, p50) |
  |---|---|---|---|
  | `anim.key.add` | 992 / 1,077 | 1,816 / 1,996 | 7,216 / 11,866 |
  | `anim.key.remove` | 1,315 / 1,360 | 2,383 / 2,473 | not measured |
  | `anim.key.move`, one peg | 13.0 / 13.9 | 22.8 / 25.5 | not measured |

  F-32's bound (500 ms p95, 1.5 times the unkeyed case) is not met for add and remove. The time left grows with the keys
  each peg holds, not with the keys touched: each commit copies every channel of each element it touches (the fast
  path's edit, revision stamping, the key edits), checks whole channels and rebuilds the element's index entries. The
  five candidates are listed in §3 under M11 C11.1; with all five the efficiency cores would still take about 730 ms.
  A CI shape test (`c62a_key_shape`) and a debug test that the key fast path is taken keep the result from slipping
  back.

- **A skin's preparation cannot be interrupted (ruling F-134; M11 C11.1, §3 item 12).** The first job on a skin
  tessellates its rest shape before the weights. Past 4,000 estimated points this runs inside the job, with the step
  "Preparing the skin"; a Cancel reads "Cancelling…" at once and takes effect when the tessellation returns. At the
  plan's receipt size (10,095 vertices, 30 bones) that is 13.6 / 21.2 ms (performance / efficiency cores); one pencil
  line of 4,800 points at the highest quality takes 39.0 / 63.4 s, growing about as vertices^1.75. The application
  answers meanwhile: only an edit of that skin's drawing, or adding or removing a skin element, is refused
  (`anim.busyDeforming`) (`reviews/M6-C6.3b-handoff-r2.md` §10 item 2).
- **A skin past 2^23 non-zero weights is drawn undeformed (ruling F-127, by design).** TTSK 2.0 carries sparse weights
  (8 bytes each), so a payload stays under about 70 MB; past the bound the job ends with state `tooLarge`, and the view
  draws the skin at rest with its notice line "Skin too large to deform". The kernel's renders draw it undeformed
  too, with the warning `render.skinTooLarge` in their result (`c63b_skin_bound`).
- **The bitmap skin is drawn in its image's mean colour in the window (SI-137),** as every bitmap is until bitmap
  pixel transport. Renders and exports draw its pixels, deformed.
- **The deformed outline keeps its last loaded pose while the next one loads (ruling F-135).** With box highlighting
  and Show outline on selection, the outline of a skin follows its deformation (scene form 1.9's `skinOutline`); for
  the moment between a pose change and the new outline's arrival the previous pose's outline shows, and the plain
  outline stands in for a skin whose outline has never loaded.
- **The skeleton motion templates are not built** (05 §13.7, SHOULD; ruling F-94): M9 with the library (§3).
- **A skin with a vector fill is drawn through its fill grid (SI-249, ruling F-140; interim).** Its fills are cut by one
  grid per skin, and its fills' rings, lines and outline pass through the quality's samples plus the grid's crossings,
  so a bent fill stays inside its deformed edge. The result can differ from the samples-only polygon by up to 10.75
  units at medium on the review's rig. Its cost on F-140's filled band (30 bones), with the grid against without,
  performance / efficiency cores p95: fill vertices 3,973 against 3,840 at medium and 16,255 against 15,360 at the
  highest quality; the preparation 13.5 / 23.5 against 12.5 / 19.9 ms at medium and 92.1 / 147.6 against 81.1 / 142.4 ms
  at the highest; the deformation per frame 3.1 / 5.1 against 2.9 / 4.5 ms at medium and 17.9 / 25.5 against 15.5 /
  25.2 ms at the highest (`reviews/M6-C6.3b-handoff-r3.md` §4).
  The edge is the polygon through the deformed samples and crossings: on the review's rig 5.51 pixels (0.0689 field)
  from the densely deformed curve at medium and 1.09 (0.0136 field) at highest, at 80 pixels a field (F-146). Where a
  straight side has several points in one cell, a zero-area rest triangle can let the fill pass the outline by the
  sagitta across one cell: at most 1.69 pixels at medium on the fixtures measured (design note 12 §13). A curved skin at
  rest is drawn as its samples' polygon, not as the drawing outside a skin (SI-249's second question; interim as built).
- **A densely filled skin plays past the 8 ms target at the highest quality** (ruling F-144, a target): 10.3 / 18.4 ms
  p95 of the view's work per frame on F-140's filled band; at medium 2.7 / 4.8 ms (§3 item 14).

**`commit-oracle` in the release properties job (ruling F-67 item 6).** The step "Keyed key add shape (release)"
(`c62a_key_shape`, `c62a_function_plot`) runs without the feature on purpose: it measures timing shapes (the keyed add
against the unkeyed one, the undo against the add, the plot of 1,000 keys against 10), and the oracle computes every
commit a second time by the general path, which would inflate the measured times and change the ratios its bounds were
set from (D-45). The oracle runs where correctness is the point: every debug test build (`check`, both systems) and the
release differential step (`c62a_key_differential`, 256 cases, `--features test-hooks,commit-oracle`).

## 9. Checks only a person can make

Twelve scripts in `reviews/manual/M6/`, each written with its window part's handoff and carrying that round's lines.
Each names what CI checks and leaves to a person what only a person can judge (feel, a tablet, a trackpad, display
scaling, macOS).

| Script | Part | Steps | About | What a person checks |
|---|---|---|---|---|
| `C6.1b-cut-out-puppet.md` | C6.1b | 7 | 12 min | 05 §7.4's cut-out puppet built by hand (SI-092's interim: a limb that carries another has its own peg) |
| `C6.1b-scene-views-mouse-and-trackpad.md` | C6.1b | 9 | 12 min | the Top and Side views with a mouse and a trackpad |
| `C6.1b-tools-keyboard.md` | C6.1b | 9 | 10 min | the scene tools and the keyboard: nudges, temporary tools, Space |
| `C6.1b-display-scaling.md` | C6.1b | 5 | 5 min | the scene views at display scales: picks within 4 pixels |
| `C6.1b-agent-and-person.md` | C6.1b | 5 | 7 min | an agent and a person editing together: a gesture whose target changed is refused |
| `C6.1b-macos.md` | C6.1b | 6 | 6 min | the staging window on macOS: Command, Option, the native menu |
| `C6.1c-macos-menu-descriptions.md` | C6.1c | 6 | 5 min | macOS: a highlighted menu item's description on the status bar (open, §5) |
| `C6.2b-function-editor-mouse-and-tablet.md` | C6.2b | 16 | 10 min | the function editor with a mouse and a tablet |
| `C6.2b-motion-path-camera-and-clipboard.md` | C6.2b | 10 | 10 min | the motion path, the camera page and the point clipboard |
| `C6.2b-motion-recording.md` | C6.2b | 7 | 8 min | a motion recorded at 60 Hz and 240 Hz input |
| `C6.2b-macos.md` | C6.2b | 6 | 6 min | the animation window's menu items, dialogs and drags on macOS |
| `C6.3b-bones-and-skin.md` | C6.3b | 14 | 25 min | 05 §13.7's workflow by hand: bones, poses, the skin following live, the outline (also during a held bone drag, F-145), the translucent fold, no seam in a bent fill, a bone click selecting its row, the menu bar after an Alt drag, the long job's Cancel, a locked bone, a skin too large; on each system |

**The macOS checks owed.** CI's runners have no real input on either system: CI plays the D-39 rows in their MCP form
(`scene gui`, `desktop gui`) and the Timeline's through the window's event path (`timing gui`). The rows' OS form (real
input) and E4's ran on the Windows workstation only. So a person's run of these is M6's only real-input check on macOS:
- `C6.1b-macos.md` (the staging window: Command, Option, the native menu);
- `C6.1c-macos-menu-descriptions.md` (open, §5);
- `C6.2b-macos.md` (the animation window's menu items, dialogs and drags);
- `C6.3b-bones-and-skin.md` run on macOS as well (⌘ for Ctrl, ⌥ for Alt: the Bone creator's new chain with Option;
  step 2's menu-bar check is Windows only).

About two hours and a quarter in all, with the C6.3b script on both systems.

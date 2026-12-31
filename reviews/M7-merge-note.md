# M7 merge note: Colour and effects complete

Branch `m7-colour-effects` off `main` at `53a37b3a` (the M6 merge, tag `m6`). Builder: Claude Opus 5.5. One plan for the
whole milestone, with its ruling ledger: `reviews/M7-C7.1-plan.md` (C7.1 in detail, C7.2 and C7.3 in outline; rulings
G-1 to G-68). Design notes: `reviews/M7-design-*.md` (seven).

**Complete but for CI (ruling G-68).** Drafted during C7.3b's first round (G-62) and finished at its closure. What waits on
CI is marked **waits**: the first full green CI run after the sign-in (which closes C7.1b to C7.3b), the long jobs'
durations of §7, and the merge to `main` with its tag. The tables of §6 and §8 have been kept since the first C7.1a run.

Merged into main as ccf5ace8 (tag m7) on run 52913576646 attempt 2 (81021dfa, 44/44); main run 52931659009 attempt 2, 44/44.

## 1. Checkpoints and closures

| Checkpoint | Scope | Closure |
|---|---|---|
| C7.1a | kernel: the colour model (palettes, styles, tints, swatches, textures), the palette file, the Edit Texture tool's kernel, the 35 commands and events of C7.1 | **passed (ruling G-26;** product head `18f05442`, run 49537384131 44 of 44): round 1 as three sessions (static A, static B, headless), 2 P1, 15 P2, 10 P3; round 2 (headless) none. The round 2 branch merged unchanged, its three binaries in `check` |
| C7.1b | window: the Colour panel, the colour editor, the palette dialogs, the Edit Texture tool in the views | **passes on one condition (G-42, G-44):** three handoffs; round 1 static ten P2 (G-25), live A and B (one raised to P1, G-27); round 2 static (G-34) and live (G-37); round 3, the closure (G-41), its diff read without finding (G-42). The condition: the first full green CI run after the sign-in (G-54, G-60). **Waits** |
| C7.2a | kernel: the render pipeline (effect scopes, Colour Transform, Flatten, Clipping and masks, Drop Shadow, Blur, the line blur, Shake), the 38 commands and events of C7.2 | **passes on the same condition (G-42, G-44):** round 1 static nine findings and one (G-35), headless (G-36); round 2 (G-40). `draw.feather.apply` stays `NotImplemented` with its owner (G-3). **Waits** |
| C7.2b | window: the Effect tools, an effect's page with its keyframes and presets, the parameter rows in the Timeline, the shadow's handles, the renderer options, Effects in Views and the fallback picture | **closed on the same condition (G-54):** round 1 static five P2 (G-46), live P1 1, P2 9, P3 1 (G-47); round 2 static three P2 (G-51), live (G-52); the closure fixes read without finding (G-53). **Waits** |
| C7.3a | kernel: the twelve particle types and their presets and sprite sets, blocks, the preview jobs, the 23 commands and events of C7.3 | **closed on the same condition (G-60):** the contact sheets looked at (G-55); round 1 static P1 1, P2 5 (G-56), headless six findings (G-57); round 2 P2 2 (G-59); the closure read without finding (G-60). If the Windows `check` job passes its limit, `c73a_r2_fixes` and `c73a_r2_rest` move to `check properties` without asking (G-60) |
| C7.3b | window: the particles in the views on both back ends, a block's page, the blocks on the Timeline's bar, the Effect preview panel | **passes on two conditions (G-68):** handoff `420e37d6` (G-62); round 1 static four P2 and one observation (G-63), live two P2 (G-64); round 2 static P2 1, P3 1 (G-66), live two P2 (G-67); the closure read G-67's diff whole and found one P3, fixed without a new round (G-68 item 1). The condition: the first full green CI run after the sign-in. Commits stay local until then (the sign-in is lost). **Waits** |

The first full green CI run after the sign-in judges C7.1b, C7.2a, C7.2b, C7.3a and C7.3b together (G-44, G-54, G-60, G-68). CI grew
from 42 jobs (M6) to 44: `colour gui` on both systems (G-4), from the push that added it.

## 2. What M7 delivered

- **Colour's kernel (C7.1a).** Palettes, styles with their tints, swatches of solid, gradient and texture colour, the
  current colour (one, G-2), the scene's styles; the palette file with its import and export, read as an attack
  surface (G-9, G-16); a swatch's recovery copies (03 §5.4); colour events from undo and redo, derived from what
  changed (G-17); the Edit Texture tool's mapping. The import's file work runs without holding the document (G-11).
- **Colour's window (C7.1b).** The Colour panel (virtualised list, G-6), the colour editor with its pending edit and
  the five conditions of G-5, the palette and tint dialogs, the Edit Texture tool's handles in the views, textures in
  both back ends within their bounds (G-7, G-37).
- **The render pipeline and effects' kernel (C7.2a).** Effect scopes in the one renderer that decides the picture,
  each of 06's effects, keyframes of every animatable parameter (G-35, G-36), presets, the renderer options, the
  parameter rows; the nine conditions of G-10.
- **Effects' window (C7.2b).** The Effect tools, an effect's Properties page with its keyframe and preset buttons, the
  parameter rows' edits in the Timeline, the Drop Shadow's handles, the renderer options in Preferences, Effects in
  Views, the held picture equal to the released one, and the fallback picture.
- **Particles' kernel (C7.3a).** The twelve types of 06 §4 with nine presets each and their looks in three strengths
  (G-55), sprite sets and custom sprites, the shatter of a drawing, particle blocks with seeds, the effect preview's
  jobs; randomness only from seeds, maths deterministic across systems.
- **Particles' window (C7.3b).** The kernel's places drawn by instancing on both back ends, in every effect scope;
  a held slider, peg, colour or shadow moves them as the release does; a block's page; the blocks on the Timeline's
  bar with their edges, split and remove; the Effect preview panel; the view keeps the last ready frame while a far
  frame steps.
- **Counts.** Of the 97 commands and events M7 owned at the start (plan §1.1), 96 are built; `draw.feather.apply`
  stays `NotImplemented` (G-3, SI-077). The window's deferred list holds no entry of M7: 12 are left, of M8 (6),
  M9 (2) and M10 (4).

## 3. The deferred list by owner (D-31)

| What | Owner | Where named |
|---|---|---|
| `draw.feather.apply` | the first checkpoint after the SI-077 decision | G-3; C7.2a handoff |
| Template paste with the auto colour update (03 §11.3) | M9 C9.1 | C7.1a handoff §9 |
| The live check of two scenes with different palette styles | M9 (needs `storyline.scene.create`, C9.2) | G-37; §8b |
| Vector export of effects (06 §6.11) | M10 | C7.2b handoff §11 |
| Particles in a movie and in a vector file (06 lines 584, 705-706, 915-931) | M10 | C7.3a §11; C7.3b §12 |
| The running sum for a blur along a line; final frames of 3840 x 2160 over 100 ms | M11 C11.1 | G-31; C7.2b §11 |
| The kernel's answers past M6's 20 ms bound on the efficiency cores | M11 C11.1 | G-45 item 2; C7.2b handoff §5 |
| The M11 items of §8a | M11 | each with its ruling |
| A Timeline row for each effect parameter's value | the user (SI-266) | C7.2b handoff §11 |
| A block's values in the function-curve editor (06 lines 234-235) | the user (SI-275) | C7.3b handoff §12 |
| The palette file commands as jobs in spec A | the user (SI-256, §4) | G-11 |

## 4. The open spec issues for the user (SI-250 onward)

Each has an interim built and tested; none stopped the work. SI-250 and SI-255 are withdrawn (numbers kept). The texts
are in `plan/spec-issues.md`, M7 section; the rows proposed for spec A are its "Spec A additions proposed by M7" (none
built but those it marks, D-57).

| Issue | Subject | Interim |
|---|---|---|
| SI-251 | Sizes 03 leaves unbounded | bounds of plan §7; textures past a back end's side drawn downscaled in the view (G-7) |
| SI-252 | The colour editor's pending edit and `colour.editor.close {commit}` | G-5's five conditions |
| SI-253 | Undo labels 03 does not name | "Edit Palette", "Auto Colour Update" |
| SI-254 | No query reads the swatch-names state | kept in the window state; a query proposed for spec A |
| SI-256 | The palette file commands are actions and pass 100 ms | atomic actions, file work off the document (G-11, G-13); `job` proposed for spec A |
| SI-257 | Depth sorting against compositing effect scopes | members sorted among themselves; the scope placed as one |
| SI-258 | The Drop Shadow's parent colour transform mode under a flattening parent | the mode applies under non-flattening parents only |
| SI-259 | The blur kernel | three box passes per axis fitted to a Gaussian |
| SI-260 | The per-drawable colour transform on gradients and textures, zero alpha | stops transformed, stops inserted at crossings |
| SI-261 | Additions to spec A's shapes for effects | `role: "mask"`; the parent-mode warning |
| SI-262 | `colour.usage.list`'s first call passes 100 ms | a query, as declared (G-12); M11 |
| SI-263 | Two codes for one bad colour value; the empty export path | both stand (G-18) |
| SI-264 | Codes the kernel answers that 03 §15.1 does not list | they stand as built |
| SI-265 | Effect parameters, presets, renderer options and the render list where 06 and A leave a choice | each choice in the issue |
| SI-266 | A Timeline row for each effect parameter's value | not built (Q13) |
| SI-267 | Which handle of the shadow manipulator scales and which skews | as the issue says |
| SI-268 to SI-270, SI-272 | A block's seed; the particles' place in depth; the types' constants; intensity where a type fills or breaks | as design note 6 says |
| SI-271 | A gradient between stops of different alpha | as the issue says |
| SI-273 | An effect's keyframes in the Timeline's rows | as the issue says |
| SI-274 | A keyframe of all parameters on another parameter's eased segment | G-38 |
| SI-275 | A block's keyframed values and the function editor | not in the function editor |
| SI-276 to SI-280 | A region's place; a shatter outside the second drawing; a type of another version (G-56 item 1); a drifting sprite leaving its region (G-57 item 2); sprites that fly as what they are (G-55) | as each issue says |

## 5. Other questions for the user (not spec issues)

None open. The questions of M7 (Q1 to Q20) are ruled in the ledger (plan §13).

## 6. Tests that failed on a run and what was done (the M11 list)

Each row names the test, the run and commit, the cause, and the fix. No failure was rerun in the hope that it would pass.

| Test | Run (commit) | Cause | Fix |
|---|---|---|---|
| `c23_contracts::the_contract_covers_every_new_mutation` (`check`, both systems) | 49342284378 (`b1321ec6`) | The C7.1a colour mutations had no case in the drawing contract. | They have their own contract, `c71_colour::c71a_contract`: dry run, stale revision, rollback, one revision, undo and redo, save and reopen. `c23_contracts` leaves the same list to it (`f2d4da3a`). |
| `crates/mcp/tests/c22_r1_surface.rs::record_checkpoint_command_contracts_and_deferred_owners` (local, before a push) | none (`b1321ec6`) | The reviewer test counts the implemented colour commands: 17 at C2.2, now 52. | Minimal edit: the count and a comment. Declared in the C7.1a handoff. |
| `tests/adversarial/c23-r2-audit.py::test_derived_contract_inventory_has_no_gaps` (`check`, both systems) | 49349960212 (`f2d4da3a`) | The audit fixes the drawing contract at 28 commands. A `colour.swatch.delete` case made it 29. | The case moved to the palette contract. Its locked-drawing skip got its own test, `c71a_swatches::delete_with_replacement_skips_a_locked_drawing_and_leaves_its_uses_orphaned`. No reviewer file was edited. |
| `tests/adversarial/c14-r3-measurements.py::test_no_new_product_allow_attributes_since_round_two` (`check (windows-latest)`) | 49349960212 (`f2d4da3a`) | The audit reads the product diff in the runner's Windows code page. A product comment in `crates/colour/src/hsb.rs` had superscript characters (10 to the minus 6), which that code page cannot decode. | The comment now writes `1e-6`. The whole product diff decodes in that code page again (checked locally). Lesson: product comments use plain characters that the Windows code page can decode. |
| `c24_oracle_routes::break_apart_leaves_the_line_layer_to_the_oracle_and_makes_one_group_per_glyph` (`check properties (windows-latest)`) | 49349960212 (`f2d4da3a`, a test-only commit) | The runner's first font scan took longer than one call's 20 s wait (E-43). `draw.text.add` answered `command.timeout` (`fontsLoading`). The reviewer's twin of this test failed the same way in M5 (merge note M5, E-79). | This builder test now waits up to 300 s for the font list before its property runs, as the C1.3 job helpers do. The reviewer's twin is unchanged. |
| `c71_gesture` (`check properties (macos-latest)`, compile) and `c71_palette_file` (`lint (macos-latest)`, clippy) | 49365202531 (`9e33c6bf`) | The binary named its modules through an inline module, `#[path = "../c71/gesture/formula.rs"]` inside `mod c71a_edit_texture`, which resolves from the folder `tests/c71a_edit_texture/`. That folder does not exist. Windows resolves `../` lexically; macOS needs the folder. `c71_palette_file` had the same form; the macOS lint job's clippy stopped on it. | Both binaries name a `mod.rs` (`tests/c71/gesture/mod.rs`, `tests/c71/file/mod.rs`) that declares the modules. Lesson: never name a path through an inline module's folder. |
| `scripts/test_c43_d44_inventory.py` (`lint (windows-latest)`) | 49412490725 (`f910ce0a`) | The C7.1b colour dialogs and questions (Export Palette and its existing-file question, Delete Palette, Replace Uses of a Colour, Missing Colours) had no D-44 rows or reason. Tint Offset and Tint Blend (step 3f) would have failed next. | `scripts/c43_d44_coverage.py` names their rows (default No for the file question, Cancel for Delete Palette, D-49). The rows themselves are written with C7.1b's D-44 flows; until then the flows' end check names them as not run. |
| `scripts/check-message-help.py` (`check (windows-latest)`) | 49412490725 (`f910ce0a`) | The window's own message ids `colour.deletePalette` (the question) and `colour.editorFailed` (the editor window's notice) had no help. | Both have help in `crates/executor/src/help.rs`. |
| `scripts/check-diagnostics-gating.py` (`bundle (windows-latest)`) | 49412490725 (`f910ce0a`) | The scan looks for each registered command's name in the release executable. The optimised handler compared the 20-character name `colour_editor_target` as integers and kept no copy of it. | The host keeps its registry list (`COMMANDS`) in the executable (`std::hint::black_box` in `invoke_handler`), and the script's description says the list is what it reads. Lesson: a name match in optimised code is not a copy of the name. |
| `scripts/test_c43_d39_inventory.py` (`lint`, both systems) | 49416431831 (`3b5980d9`) | The C7.1b controls (the Colour panel, its menu and prompts, the colour editor, texture properties, the bone colour's chooser) had no D-39 row or reason. The step runs the D-44 inventory first, so its failure in the run before hid this one; the bone colour's old reason had been removed with the chooser (step 3d). | The dialogs' submit buttons name their D-44 rows; the other controls carry the reason `C71B` (the window part is in progress; its rows come with C7.1b's colour CI share, G-4), listed by `c71b_pending()`, which must be empty at the C7.1b handoff. Lesson: after a red step, run every later command of the job locally. |
| `c21_measurements::hundred_thousand_stroke_edit_undo_redo_and_dry_run_are_measured` (`headless release (windows-latest)`) | 49436394001 (`b1b4665e`) | Live bytes over the last seven edit rounds grew 26.2 % (1,291,831,460 to 1,630,165,350), past the test's 25 % allowance. The commit changed documents only over `27417dbc`, whose run 49421142018 passed the same test on the same code: the runner's allocator, not a change. No earlier failure is on record. | None to the test (M2's bound stands). Not rerun; the next run (49470706816, `6dd5856f`) runs it again, and a second failure is a question, not a widened bound. |
| D-39 `Colour panel › Edit Colour…` (`colour gui (macos-latest)`, MCP form) | 49436394001 (`b1b4665e`) | The command was sent exactly (`colour.editor.open`); the state read 0.8 s after the click did not yet hold the editor window's controls. It is the run's first editor open, whose window is created cold; the context menu's same row, later, passed. | The two rows that open the editor wait 3 s before the state read (`EDITOR_WAIT`, `scripts/c43-d39-bindings.py`). |
| D-39 `Drawing view context menu › Copy Fill Mapping` and `› Paste Fill Mapping` (`colour gui`, both systems, MCP form) | 49475062052 (`d1f750cd`), the rows' first complete CI run | The runner, not the window: for a canvas menu the MCP form ran the parity manifest's static reference, which names no object (`{toClipboard: true}`, `objectIds: []`). The item names the object the Edit Texture tool selected, which only the open menu knows. | The two rows open the menu with the agent's Shift+F10 and read the live item's reference from the window's tree, as the Colour panel's menu rows do. |
| `c43 parity::d35_declared_reads_and_call_sites_agree_both_ways` (`check (windows-latest)`) | 49499732714 (`d5e62a51`) | The Colour panel's new read of one changed swatch (`colour.swatch.get`, G-21 item 4) was not declared in `reads.json`. | Declared as plumbing with its reason: it follows a change and is not sent when a surface opens. Lesson: a new query call in the window needs the `c43` parity tests before the push, not only the front end's. |
| `tests/adversarial/c14-r3-measurements.py` (`check (windows-latest)`) | 49636063339 (`8ebd3f51`) | As on 49349960212: the audit reads the product diff in the runner's Windows code page, and a comment in `fx_params.rs` held a superscript 6 that the page cannot decode. | The comment says 10^6. |
| The headless dependency check (`headless release (windows-latest)`) | 49636063339 (`8ebd3f51`) | `sysinfo`, new in `tt-persist` for the computer's memory, linked `shell32.dll` into the headless program. | The desktop host reads the memory and tells the kernel at start; the headless program tells nothing (SI-265). |
| `c72_effects::c72a_commands::renderer_options_are_one_state_with_the_preferences` (`check properties`, both systems; `c33 render release (windows-latest)`) and `c21_example_results::every_implemented_example_has_a_retained_executed_result` (`check`, both systems) | 49640931270 (`bfcd3f47`) | With the memory no longer read in the kernel, the first still expected a figure, and the retained example held the memory of the computer that recorded it. | Both tell the kernel a fixed memory first; the first also checks the answer before it is told (`null`, 512 MB). |
| `c42::budgets::a_gesture_reaches_its_command_quickly` (`check properties (windows-latest)`) | 49662780216 (`f8634133`) | An absolute bound of M4: 20 ms for a 100-sample drag in a debug build, 20.8 ms measured while the binary's 78 tests ran beside it. The last green run had 3.7 ms on Windows and 6.3 ms on macOS, so the bound was under D-45's factor of four. Converted as D-45 says: CI asserts the shape (100 samples against 10, 1.3 on the workstation, at most 6) and a 100 ms ceiling; the 20 ms hold is a workstation figure (2.6 ms, `TT_BUDGET_RECEIPT=1`). No product code involved |
| The layout check's rows "Colour editor, a texture" (first and least size) and "Colour chooser, Properties, a skeleton's bone colour at 100 percent" (`timing gui (macos-latest)`) | 49670771834 (`37a29fdf`) | The check's first run on macOS found two faults of the product, both also present on Windows, where the geometry hid them. The texture page's picture had no name: on Windows the line above it stands within the rule's 8 px. It has its name now, "Image". And the docking layout's dividers (layer 99, in no stacking context of their own) lay above the menus and choosers the application floats (40 to 60): where one crossed the colour chooser it took the press. The layout is a stacking context now. The check has a row for it that needs no chance crossing, at 100 and 150 percent, and a control with the fix taken away |
| `View › a highlighted item's description` (`desktop gui`, both systems) | 49670771834 (`37a29fdf`) | The row's example of a disabled menu item was Effects in Views, disabled while its command was to come. The kernel part C7.2a brought the command, so the item is available, as it should be. The row takes the first item of View that the window shows disabled now, and makes sure there is one. No product code involved |
| `c24_aggregate::aggregate_break_apart_and_size_limit_render_raw_observations` (`measurements release (windows-latest)`) | 49685466170 (`8d33daa6`) | The runner's first font scan took longer than one call's 20 s wait (E-43), as in `c24_oracle_routes` above: the test's setup adds a text of 100,000 characters and was answered `command.timeout` (`fontsLoading`). The product is as ruled. The third test this cause has reached. | The shared helper `tests/common/mod.rs::ok` waits up to 300 s for the font list before it adds a text, so every test that adds one through it is covered, the reviewers' that use it too (no reviewer file is edited). `c51b_font_scan`, which tests the wait itself, does not add a text through `ok`. |
| `check properties (windows-latest)`: no test failed, the job was stopped at its 55 minutes in its last step | 49688211350 (`945ce9da`) | Time, not a hang: the seeded topology step took 34 minutes on this runner (23 to 34 in the earlier green runs, which ended at 37 to 52), and the part C7.2a added three. As G-26 says, binaries moved between jobs: `c24_route_domains` (13 minutes here) and `c24_r1_topology` (5) run whole, in debug and with their 256 cases, in `m3 properties release`, which took 3 of its 20 minutes; its limit is 60 now. Nothing dropped, no test changed |
| `src/colour/TintDialog.test.tsx`, "only the newest answer is drawn while dry runs are in flight" (`lint (windows-latest)`) | 49805318777 (`8807d19f`) | The test, not the window: it typed its first value while the dialog's opening request could still be unanswered. On this slow runner it was, so the value 10 was superseded unsent, as the rule says, and the test waited for a dry run that never came. The product's rule is right. | The test waits for the opening request, and for 10 to be in flight, before it types on. No product file changed. |
| The layout check's rows "Colour editor, a texture, at its first size" and "a solid, at its least size" (`timing gui (macos-latest)`) | 49809265021 (`9d256491`), attempt 4 | The check, not the product. It refuses the name of the form it finds and presses OK. The Texture Properties form it found had not yet read its swatch: its name was still empty, so typing an empty name changed nothing, and 50 ms later, the swatch read, OK had nothing to keep and closed the editor, as it should. The row for the texture waited its 20 s for a window that was gone. The next row made the editor anew, and there the first judgement, of a form also not read yet, waited 20 s for a refusal that could not come. The report's beats say so: the second window counts its answers from 0, and the first one the main window took from it is 6, the least it accepts after the 4 the first window had left; had one window only been held up by a change of swatch, its count there would have been 8 or more. The same commit's file passed in runs 49702273413 and 49786323658. **Attempt 5** (rows "a gradient" and "a texture, at its first size") is the same fault seen from the other side: the main window changed the swatch in the middle of a judgement, twice running. The beats fit exactly: the solid was accepted at beat 1; the judgement running at the change to the gradient (beat 2) waited its 20 s for a refusal of a name that was no longer in the field, and so did the one running at the change to the texture (beat 3); the next row, which needs a beat two past the last one it saw, was accepted at 5. In each of the two rows the window's wait began less than a second before the main window's own, so that no second answer could come in time. The beats alone do not say whether the form of beat 3 had changed or was not read yet; the correction ends both. | A form is judged once it has been read, from its start to its end: every wait ends when another form or swatch takes its place, nothing is typed or pressed there, and no answer is put (`editorForm.ts`, `editorForm.test.ts`; ruling G-43). An answer names its window, so a new one's count is not compared with the last one's. Diagnostics only; no product file changed. |
| D-39 `shortcut editor › Import` (OS form, workstation; not a CI run) | C7.2b's first handoff run (`2a8a5e2b`) | The question after the system's open dialog was not there when the row looked for it. Not found again (G-45 item 3): with a logger of the foreground window and its focused control, six runs alone at `3751d11f` and one inside the whole share, seven passes. In each logged run the open dialog has the focus in its name field within 30 ms of coming up, and the application's window is in front again within 30 ms of the dialog's closing; no other program comes between | The row says from now on which class of window is in front when there is no file dialog to read the path back from. |
| `c41::transport::refusals_create_no_worker_and_lingering_is_capped` (`tt-mcp`, builder's, M4) | none (local, `5b8d1dd8`, beside other work) | A race of the test: its helper sends a second request as soon as the first is answered, and with room for one connection the first one's worker may not have ended yet, so the server answers 503 as it should. | The helper waits for the worker to end. 60 of 60 runs. |
| `c73_particles::every_type_has_nine_presets_and_its_look_in_three_strengths` (builder's) and clippy, both forms | none (local, `2f3e1c64`) | The test asked one sprite set of a type's three strengths; G-55 item 2 gives Light Fog its own. Clippy: a tuple type too complex in `fx_blocks.rs`, and the reviewer's `c73a_r1_preview` compiled without the test hooks it uses. | The test excepts Light Fog, and `c73a_looks::light_fog_lets_more_of_the_scene_through` judges it by the picture; the tuple is a struct; the suite has `required-features` and runs in the test-hooks step. |
| `c43 parity::d35_declared_reads_and_call_sites_agree_both_ways`, `c12_registry::ui_binding_manifest_parity` and clippy on `c73b_window` | none (local, before `e0d47c5e`) | The Effect preview panel's two reads were declared for its own surface and not for the three that the parity host renders it in; `fx.spriteSet.list` had left the deferred list without its place in the window; a tuple type too complex and a clone for a slice in two new tests. | Declared, named and written otherwise; each ran again green. |
| `shell/actedSurface.test.tsx`, the three View rows (builder's, M6; Vitest, the whole suite) | none (local, `e0d47c5e`) | The test's fake engine answered envelopes without `warnings`, which every kernel envelope has; C7.3b's status line for particle blocks reads it after each command. | The fake has `warnings: []`. The whole suite: 1,852 tests, all pass. |
| `c33_render::sizes_scale_and_limits` (`check (windows-latest)`; builder's, M3) | 52809834970 (`e8e9f449`) | `render.limits.get` names `maxBatchParticleSteps` since C7.3a (`37c8a47c`, G-56 item 2), which came after the last CI run; the test's expected answer lacked it. C7.3a's search rule ran the reviewer tests that name the command, not this builder test. | The expectation names the limit, with its ruling (`c334c049`, G-69 item 1). |
| `c12_kernel_state::jobs_run_off_the_document_thread` (`check properties (windows-latest)`; builder's, M1) | 52809834970 (`e8e9f449`) | A margin, not a block: `job.wait` waits on its caller's thread by design (C12-R1-04), and the runner answered `app.state.get` meanwhile in 1,916 ms against a bound of 250 (its timing record); here 0.9 ms, 0.8 to 3.8 ms pinned to 2 and 4 cores. | The test judges by order: the job is held by the test, the state answers while it still runs (`job.list`), then it is let go; a 10 s bound with the reason (`dc5e75aa`, G-69 item 2). |
| `swarm_jobs::tests::a_request_steps_no_more_than_its_bound` (`check (macos-latest)`; builder's, C7.3a) | 52809834970 (`e8e9f449`) | The test, not the bound: it read the shared step counter, which also counted the job started for the far needs while it ran beside the request's own walk (2,400 steps with the job; the request's own are 240). On Windows and here the job had not stepped yet when the counter was read. | The request counts its own steps; a test asks a request whose job runs to the end and shows that the counter holds the job's steps and the request's own stay within the bound (`f4feb83c`, G-69 item 3). |
| The layout check's rows "Effect preview, a kept frame / rendering, … at 150 percent" (six), "Particle page, ten presets of …, the Default workspace at 150 percent" (twelve) and "…, Properties alone in its column at 100 percent" (twelve) (`timing gui (macos-latest)`) | 52809834970 (`e8e9f449`) | The rows' first macOS run. The runner gave the window a view of 1280 x 642, not 1280 x 800, so at 150 percent it was 428 high: the Effect preview's picture area kept 120 px in a panel 83 high, and Properties' view (142) held five presets of ten. The last twelve: the dock is rebuilt on each arrangement change and Properties mounts again on its first page; where the answer to the last panel change comes before the rebuild, the check's click chooses the Element page on the panel about to go (not seen on Windows, where the rebuild came first; the Vitest test makes that order). | The check asks both systems for a view of 1280 x 640 and says it in a row of its own; at that size Windows failed 16 of the rows too. The picture area is never taller than its panel, a Properties view under 200 px shows smaller pictures and one-line names, and the wait for a block's type chooses the Element page again while the panel there does not show it (G-69 item 4). |
| `c42b_r2_review::seeded_script_profile_receipt` (`check (windows-latest)`; reviewer's, M4 C4.2b) | 52875910717 (`06d6a081`) | The seeded script's document changed in `3ac983b0` (C7.3a, after run `e4219674`): the sample document's three particle blocks hold `maxParticles` 0, accepted by ruling G-48 item 1; the only difference of the two heads' 36 saved entries. | Under ruling G-70 item 1, the expected values only: `A2-release.sha256` and `A2-debug.sha256` (`96d1e8f5`... to `345eef2d`...), `release-project` saved again by a release run (the three values), and a comment in the test; the events unchanged; debug and release pass. |
| `c41 availability::passes_stay_constant_on_a_large_project` (`check (macos-latest)`; builder's, M4) | 52875910717 (`06d6a081`) | Not M7: with 10,101 elements selected or copied, M6's nudge and hierarchy references are completed with every selected node and prechecked (F-45 item 2, F-120), so those steady passes are 4.4 times the small project's, the same at the M6 merge, `e4219674` and this head (40 to 46 ms pinned to the performance cores). The runner then stalled: 111.5 ms for the clipboard, 50.4 ms for the selection, the same work. The 100 ms ceiling had under D-45's headroom for them. | These two figures have four times 50.4 ms (200 ms), with the reason; their ratio and every other bound stay (G-70 item 2). The cost is an M11 item (§8a). |
| `c42b_r1_review::scene_and_load_are_repeatable_pure_queries` (`check properties (macos-latest)`; reviewer's, M4 C4.2b) | 52875910717 (`06d6a081`) | The event was `shell.fontsLoading`: the font list's wait observer is the process's, so another test's wait for the list (read in 499 ms during these tests) reached this test's subscriber. No query emitted anything. | Under ruling G-70 item 3 the test reads the font list first; once it is read nothing is told and every event is still refused. `c51b_font_scan` shows a second engine told of the first one's wait, and nothing told once the list is read. |
| The layout check's row of the main window's size (`timing gui`, both systems) and the twelve ten-presets rows at 150 percent (`timing gui (macos-latest)`) | 52875910717 (`06d6a081`) | Asked for 1280 wide, the Windows runner gave 1536 and the macOS runner 1024 (its screen); the row judged both sizes. At 1024 x 640 on macOS (682 x 426 at 150 percent) Properties' view was 141 high and the presets kept their large form, though the same size here showed the small one. | The row judges the height (`mainViewProblems`, its test fails with the old rule); the check asks for 1024 x 640 on both; the small presets also follow the window's height (a media query), shown here without the panel's size query; a failure of the rule now says the rows, the heights and the picture width (G-70 item 4). |
| The layout check's row "Particle page, drawings for sprites, 160 wide at 150 percent" (`timing gui (macos-latest)`; builder's, C7.3b) | 52899782744 (`203e96e8`) | Not the product: the row before ended at frame 7 and this row moved to 6 and then 7; the runner drew the two changes as one, the page's frame stayed 7, nothing was read, and the row waited for the read. The other 355 rows passed, the size row and the twelve ten-presets rows among them. | Each of the two rows moves to a frame of its own (6, then 7) in one change and waits for the read of that frame; `particleLayout.test` fails with the old frames (7 after 7). |

Run 49786323658 (`e4219674`, the product files of both handoffs): 44 of 44 jobs green at the first attempt. No product
file was changed for it.

## 6a. Jobs run again for want of a runner

| Run (commit) | Job | What happened |
|---|---|---|
| 49702273413 (`f267204f`) | `check (macos-latest)` | Cancelled with no step run: no runner was assigned. Run again alone (`--failed`), green. The other 43 jobs were green at the first attempt. |
| 52809834970 (`e8e9f449`) | `desktop diagnostics`, `review properties release`, `lint`, `measurements release` and `sheet gui` (`macos-latest`) | Cancelled with no step run, during a runner incident. Not run again alone: the next push's run has them (G-69 item 5). |
| 52875910717 (`06d6a081`) | `desktop diagnostics (macos-latest)` | Cancelled with no step run again; the next push's run has it. |

## 7. CI: the long jobs' durations (ruling F-63)

**Waits** for the first full green run after the sign-in.

## 8. Known limits

| Limit | Ruling | Figures |
|---|---|---|
| A palette import's document part holds the document: a query from the window or an agent waits for it (its file's read, parse, checks and texture work do not: G-11, built). | G-13 item 3; SI-256 open for the user | about 430 ms at 10,000 swatches; about 3 s at the 65,536 bound (release, median of five, `c71a_file::measure`) |
| One swatch's commit grows with its palette (the model's general patch path rewrites the palette entry); the edit stays an action. | G-21 item 3 | one commit passes 100 ms between 3,000 and 4,000 swatches on the efficiency cores (77 ms p95 at 3,000; 101 and 122 at 4,000 on two runs) and between 4,000 and 10,000 on the performance cores (58 ms at 4,000, 154 at 10,000); 25 ms at 1,000 and 4 ms at 120 (the default palette's size). Undo and redo of the edit are within 9 ms of it up to 4,000 and 22 ms at 10,000 (handoff r2 §9) |
| A swatch's delete walks every drawing for its recovery copies (`keep_removed`). | G-20 item 3 (b) | 10.6 ms p95 with 1,000 drawings, 128 ms with 10,000 (efficiency cores; 67 ms on the performance cores); `c71_budgets removalWalk` |
| An open of a project re-creates a missing swatch from a drawing's copy at load (03 §5.4), so `colour.missing.list` right after an open does not name it. | G-26 | none |
| The first `colour.usage.list` call over a large project counts every drawing. | G-12 | 157 ms on the performance cores, 262 ms on the efficiency cores (1,000 drawings, 10,000 painted zones) |
| A link retargeted between an agent's roots check and the read (by a program that can write in the root) reads outside the roots. | G-16 | none |
| Open for the user, with the interim built: SI-251 to SI-254, SI-256, SI-262 to SI-264. | G-26 | none |
| A drawing's thumbnail in the Exposure Sheet shows each palette's first style, and a style change or a swatch edit does not renew it until the drawing changes. | G-27 item 2 | design note 1 §8.1 |
| The GPU timer of `scripts/c72b-window-measure.py` (WebGL2, a scene without particles) spans the wait for the display's next frame on this workstation: a 60 Hz display (16.7 ms), and another program holding 22.3 of the GPU's 24.5 GB (left alone; the GPU otherwise idle, 0 % in use). Every scope's p50 is that wait (14.4 to 16.7 ms) where C7.2b measured 0.8 to 5.9, and the C7.2b head reads the same as C7.3b's: the change is the machine, not the code. Blur's p95 is over 16.7 on both heads; the other scopes are under it. Redraws still come every 16.9 ms at p95. Measured again at C7.3b's closure (G-68 item 2), both heads the same hour, pinned both ways | G-68 item 2; an M11 item (§8a) | p95 ms, performance / efficiency cores. C7.3b's head (`6e318228`, with G-68's store fix): Blur 18.0 / 17.4, nested 17.2 / 17.7, Flatten 16.4 / 14.9, clip 16.5 / 14.8, shadow 16.4 / 14.9, line blur 16.5 / 14.8, colour 0.54 / 0.54. C7.2b's head (`f07712a8`): Blur 19.1 / 19.0, nested 18.6 / 18.5, Flatten 16.4 / 14.9, clip 16.5 / 15.1, shadow 16.4 / 14.9, line blur 16.4 / 15.1, colour 0.54 / 0.54. Bounds 16.7 a scope, 33 nested. `reviews/evidence/M7-C7.3b/g68/plain-*.json`; C7.3b's handoff measured Blur 18.6 / 18.0 and the C7.2b head 17.9 / 18.4 |

## 8a. Items for M11

| Item | Ruling | Fixture or measure |
|---|---|---|
| `colour.usage.list`'s first call over a large project (157 ms on the performance cores, 262 ms on the efficiency cores) | G-12 | `examples/c71_budgets.rs`, the usage scene (1,000 drawings, 10,000 painted zones) |
| A bulk palette-add fast path in the model, under the commit oracle's rules, to shorten the import's document part: at 10,000 swatches 77 ms of staging, 230 ms in the model's general patch path and about 120 ms of commit; about 3 s at the 65,536 bound. Not built in M7. | G-13 item 2 (Q6 (B)) | `c71a_file::measure` |
| Render in bands, pixel-identical, to lift the 768 MiB offscreen bound | G-10, condition 4 | C7.2a's nesting table |
| Availability passes linear in a large selection: M6's depth nudge, hierarchy and peg references are completed with every selected node and prechecked on every pass (about 13 ms for each of the three depth nudges at 10,101 nodes, debug), so a steady pass is 4.4 times a small project's | G-70 item 2 | `c41 availability::passes_stay_constant_on_a_large_project`; `reviews/evidence/M7-C7.3b/g70/availability.txt` |
| A file read after an agent's roots check is the object checked: the check resolves links and junctions, but the read reopens the name, so a link retargeted between the two (by another program with the root's write access) reads a file outside the roots. Hold the opened handle from the check to the read (palette import and its preparation, texture intake). Not a defect in M7 (finding SB-06). | G-16 | the review's sequence (`reviews/M7-C7.1a-review-r1-static-b.md`, SB-06) |
| The project's own colour walks (the bundle export's and the lint's) find colour ids in drawings by their `col_` text; a palette import now keeps a file's ids whatever their text (SB-03), so a kept id of another text is missed there. Walk the model's colour references instead. | G-16 item 3 | a palette file with id `colour-2` painted, then bundle export and lint |
| A commit to its frame on the sample scene: 58.4 ms p95 for a swatch (efficiency cores; bound 50), 81.4 ms for a drawing. The host's general commit path, beside M6's release-to-frame tickets. | G-21 item 1 | `scripts/c71b-window-measure.py`, `commitSample` and `commitDrawing` |
| A one-swatch patch path in the model under the commit oracle's rules, with the bulk palette-add path above. | G-21 item 3 | `examples/c71_budgets.rs replay` |
| Drawing thumbnails of the Exposure Sheet in the scene's style, renewed by a palette change (the cache key would take the palette stamp; the cost of rendering the visible thumbnails again after each swatch commit is to be measured first). | G-27 item 2 (proposal) | `crates/executor/src/thumbnails.rs` |
| 16 bits per channel for the offscreen image of a flattened Colour Transform that adds alpha (the 8-bit image loses the colour at the clear end of a soft edge: up to 255 levels at alpha + 255, 21 of 256 pixels; within 4 levels without an added alpha). | G-24 (Q11) | `crates/render/tests/c72_render.rs`, the 8-bit worst case |
| The running sum for a blur along a line, and final frames of 3840 x 2160 over 100 ms | G-31 (Q15) | C7.2b step 2's list of rasterising commands with their worst times |
| The kernel's scene answers past M6's 20 ms bound on the efficiency cores (after a commit 21.0 / 29.3 ms, a displayed peg's key 23.4 / 26.3 ms, a new frame 22.5 / 27.4 ms, Top / Camera view, p95) | G-45 item 2 | `c61_budgets`, the plan's largest scene |
| A large answer to the page (a 54 MB sprite sheet) holds back the host's other messages while it is carried: the playback's frame notices stopped 334 to 392 ms on a cold first run. The host's transfer of large answers, and the next block's artwork fetched ahead in playback (deferred by G-64 item 3) | G-64 item 3 | `scripts/c73b-cold-playback.py`, case `fog` |
| A soft sprite sheet asked finer than its sprites' own pixels (step 1, 1.41 texels a pixel, 2,904 x 3,496) for a fog particle near the camera: a soft sheet capped at its sprites' size would be about half | G-64 item 3 (observation, for a ruling) | the same, its `sheet` headers |
| The GPU timer of a redraw: a timer that waits for nothing (the query now spans the display's wait), then Blur's GPU time against its 16.7 ms on a quiet machine. Both heads read over on this workstation as it is (§8). | G-68 item 2 | `scripts/c72b-window-measure.py`, the C7.2b scene; `reviews/evidence/M7-C7.3b/g68/` |

## 8b. Items for M9

| Item | Ruling | Fixture or measure |
|---|---|---|
| The live check of two scenes with different palette styles: the views, the thumbnails and the editor after a scene switch and an undo across it. It needs `storyline.scene.create` (C9.2). | G-37 (step 3 of C7.1b's second live session) | `crates/executor/tests/c71/scene_styles.rs` covers the kernel until then |

## 9. Checks only a person can make

Five scripts in `reviews/manual/M7/`, each written with its part and carrying that round's lines. Each names what CI
checks and leaves to a person what only a person can judge.

| Script | Part | Steps | About | What a person checks |
|---|---|---|---|---|
| `C7.1-colour-panel.md` | C7.1b | 8 | 25 min | the Colour panel and the colour editor by eye, on Windows and macOS |
| `C7.1-edit-texture.md` | C7.1b | 9 | 20 min | the Edit Texture tool with a mouse and a tablet |
| `C7.1-palette-file.md` | C7.1a, C7.1b | 5 | 10 min | a palette file across the two systems |
| `C7.2-effects.md` | C7.2b | 10 | 25 min | the sliders and the shadow's handles by feel, a line under a blur with a pen, no flash at a release, the fallback on a 4K screen |
| `C7.3-particles.md` | C7.3a, C7.3b | 8 | 20 min | the look of each type (its contact sheets) and the particles in motion in the window |

**The macOS checks owed.** CI plays the D-39 rows in their MCP form only; the OS form (real input) ran on the Windows
workstation. A person's run of the first four scripts on macOS is M7's only real-input check there. About an hour and
three quarters in all, with the colour scripts on both systems. C7.3b's rounds added no lines: their checks are D-39 rows
and the layout check's rows, which run here and on CI.

## 10. Merged

C7.3b closed (G-68). `m7-c73b` is merged into `m7-colour-effects` locally by fast-forward (G-68 item 3): its head is the
commit that records G-68. **Waits:** the push after the sign-in, the first full green CI run, then the merge to `main` and
the tag `m7`; neither is made before CI is green.

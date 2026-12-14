# M7 merge note (in progress)

Kept from the first C7.1a run on. The final merge note completes it at the milestone's end.

## Tests that failed on a run and what was done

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

## Known limits

| Limit | Ruling | Figures |
|---|---|---|
| A palette import's document part holds the document: a query from the window or an agent waits for it (its file's read, parse, checks and texture work do not: G-11, built). | G-13 item 3; SI-256 open for the user | about 430 ms at 10,000 swatches; about 3 s at the 65,536 bound (release, median of five, `c71a_file::measure`) |

## Items for M11

| Item | Ruling | Fixture or measure |
|---|---|---|
| `colour.usage.list`'s first call over a large project (157 ms on the performance cores, 262 ms on the efficiency cores) | G-12 | `examples/c71_budgets.rs`, the usage scene (1,000 drawings, 10,000 painted zones) |
| A bulk palette-add fast path in the model, under the commit oracle's rules, to shorten the import's document part: at 10,000 swatches 77 ms of staging, 230 ms in the model's general patch path and about 120 ms of commit; about 3 s at the 65,536 bound. Not built in M7. | G-13 item 2 (Q6 (B)) | `c71a_file::measure` |
| Render in bands, pixel-identical, to lift the 768 MiB offscreen bound | G-10, condition 4 | C7.2a's nesting table |

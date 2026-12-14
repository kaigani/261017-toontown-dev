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

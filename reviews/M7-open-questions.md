# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11 and Q5 by G-12 (`reviews/M7-C7.1-plan.md` §13).

## Q6 — G-11's condition: the palette import's document part is not short today (SI-256; not a stop)

- **What the executor does today.** Every command runs on the one document thread, so a query waits for an import's
  whole run.
- **Where 10,000 swatches' 470 ms go** (release, median of five; `c71a_file::measure` and a temporary split of the
  handler, removed):
  - read, parse and value checks: **39 ms**. No document is needed.
  - ids, names and the swatch objects: **77 ms**.
  - `patch_entries`, the model's general patch path: **230 ms**. Each swatch's JSON passes the full object input path
    (normalisation, schema, checks) and the entry is diffed.
  - the commit after the handler (change records, history, events): **about 120 ms**.
  - One 4,096-square texture: almost all of its 506 ms is its decode and re-encode, which needs no document.
- **What it would take:**
  - **(A) Off-thread preparation, about half a day.** `ExecutorHandle::serve` runs the import's document-free part on
    the caller's thread before posting it: read, parse, checks, and texture decode and re-encode. The handler then gets
    the prepared file and only stores and stages. Inside a batch or a dry run the preparation stays on the document
    thread. Queries would wait only for the document part: about 430 ms at 10,000 swatches, about 3 s at the 65,536
    bound, and about 5 ms for the large texture.
  - **(B) A short document part: a bulk palette-add fast path in the model, 1 to 2 days.** It would be like the
    stroke-append and key fast paths (C42B-R1-04, F-52): the typed palette is built once and checked as a whole, and in
    test builds the general path runs beside it as the commit oracle. The commit's 120 ms would need the same look. It
    is model work under the commit oracle's rules.
- **Interim, built on (not a stop):** (A) is built. The handle checks the path's roots on the document thread, prepares
  the file on the caller's thread, and the handler takes the prepared file by path (`PreparedImports` in the session).
  Tests: `c71a_file::concurrency::queries_are_answered_while_an_import_reads_its_file` holds the import inside its
  preparation with a test hook; a window query and an agent query are both answered, then the import commits as one
  step. It fails with the preparation turned off (tried: the queries wait 60 s for the hook). The second test,
  `a_prepared_import_and_an_import_in_a_batch_give_the_same_palettes`, also checks that a dry run imports nothing.
  (B) goes on the M11 list with its fixture unless you rule it in.
- **Please rule:** (A) now and (B) at M11; or both now; or (A) alone with the document part's wait accepted.


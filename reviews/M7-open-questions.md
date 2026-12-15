# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13 and Q7 by G-19 (`reviews/M7-C7.1-plan.md`
§13). The next question is Q8.

## Q8 (open; not a stop): two C7.1b window budgets, and one swatch's commit in a 10,000-swatch palette

Receipts: `reviews/evidence/M7-C7.1b/window-1-pcores/` and `-ecores/` (`scripts/c71b-window-measure.py`, 60 runs, pinned
both ways, F-39) and `swatch-set-pcores.json` / `-ecores.json` (`c71_budgets swatchSet`, 30 samples). Worse core first.

1. **Swatch commit to frame on the sample scene (plan §6: 50 ms p95): not met on the efficiency cores.** 58.4 ms p95
   (performance cores 31.6). The kernel's part is 1.1 ms; the run_command answer is 30.4 ms p95, then the change event,
   the scene pull and the draw take 2 to 4 frames. A drawing commit on the same scene (`draw.rectangle.add`, measured
   beside it) is slower: 81.4 ms p95 (answer 29.6). The time is the host's general commit path, not colour work; it is
   the class of the M6 merge note's C11.1 tickets (release to frame). **Proposal:** reported, not claimed; an M11 item
   with this fixture (`commitSample`, `commitDrawing`). The alternative, now: the window's colour commits take the
   commit's scene trip (F-75, today undo and redo only), which saves the event and the pull (about one frame) but not
   the answer's 25 to 30 ms.
2. **The colour editor's preview move (plan §6: 16.7 ms p95 to a drawn frame).** 18.9 ms p95 (efficiency 17.8); counted
   in frames, 59 of 60 moves are drawn in the first display frame after the move, on both core types. The milliseconds
   include the wait for that frame and the frame's work, so a draw in the next frame cannot be under one frame period
   at p95. **Proposal:** the bound is read as "drawn in the next display frame" (at least 95 % in the first frame), and
   it is met; the milliseconds are reported beside it.
3. **`colour.swatch.set` grows with the palette (rule: work over 100 ms is a job).** One swatch's commit: 1.1 ms with
   3 swatches, 27 ms with 1,000, 301 ms with 10,000 (p95, efficiency cores; performance 159). The handler sends one
   replace of `/swatches/<i>`; the model's general patch path rewrites the whole palette entry (the cause G-13 named
   for the import's document part). Ruling G-6's figures with 10,000 swatches: the panel's mount 767 ms p95, a scroll
   32 ms, one commit to the panel's row 567 ms (canvas frame 419). **Proposal:** a known limit beside G-13 item 3 (one
   edit as a job is the wrong shape for an edit dialog's OK), and an M11 item with the bulk palette-add fast path: a
   one-swatch patch path in the model under the commit oracle's rules, same fixture.

**Interim (not a stop):** built on the three proposals; the C7.1b handoff reports these figures as stated here.

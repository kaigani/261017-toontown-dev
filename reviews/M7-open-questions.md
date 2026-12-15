# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19 and Q8 by G-21
(`reviews/M7-C7.1-plan.md` §13). The next question is Q10.

## Q9 (open; not a stop): undo and redo in a 10,000-swatch palette, and the undo of a move

Asked by rulings G-20 item 1 and G-21 item 5: `palette_events` is linear now; this is what is left, and why. Receipts:
`reviews/evidence/M7-C7.1a-r2/replay-{pcores,ecores}.json` (`c71_budgets replay`, 30 samples, pinned both ways). P95 in
ms on the efficiency cores, the worse of the two, at 10,000 swatches (bound 100):

| Step | Commit | Undo | Redo |
|---|---|---|---|
| one swatch edit | 319 | 333 | 333 |
| a tint offset | 591 | 590 | 629 |
| a move (the middle swatch to the front) | 406 | **2,386** | 561 |

1. **The edit and the tint: the undo and redo cost what the commit costs.** The time is the model's staged commit, which
   writes the whole palette entry to JSON, patches it, reads it back and compares the two. The colour events take 5 to 7
   ms of it (an unpinned profile). It is the limit of G-21 item 3; a one-swatch patch path (that ruling's M11 item)
   shortens the edit. Nothing more is proposed.
2. **The move's undo: the model's list comparison, M1 code** (`diff_collection`, `crates/model/src/change.rs`, commit
   `f4f37088`), not this part's. In the same profile 1.8 s of the undo's 2.2 s were there. It walks the new order and
   moves each item that is not in its place to it. A swatch that moved earlier is one move. A swatch that moved later
   (the undo of a move to the front) displaces every swatch it passes, so the walk writes one move for each of them,
   5,000 here, and searches the list for each. The result is right and the cost is quadratic. Every list of the model
   shares it: the same undo in a long drawing or element list pays the same.

**Proposal:** a reorder that one move explains is written as that one move, found from both ends of the two orders (the
linear rule `colour_model::single_move` now uses, with its test against the quadratic one); any other reorder keeps
today's walk. The move's undo should then cost about what its redo does (561 ms). It changes a public change record: one
`move` where there were thousands, with the same result. So it is an M1 rule's change, under the search rule and the
commit oracle. Built in C7.1b on your word, or an M11 item beside the one-swatch path. I recommend building it now: the
change is small and 2.4 s is a visible stop.

**Interim (not a stop):** not built; handoff r2 reports the figures as not met.

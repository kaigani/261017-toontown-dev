# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21 and
Q9 by G-22 (`reviews/M7-C7.1-plan.md` §13). The next question is Q11.

## Q10 (open; not a stop): a whole palette put in another order holds the document for seconds

Found while measuring ruling G-22. Item 7 of that ruling keeps the model's quadratic walk for a reorder that one move
does not explain; no figure existed then. This is the figure. `colour.palette.set` in replace mode with the swatches
reversed (`c71_budgets reversal`, three samples, p95 ms, `reviews/evidence/M7-C7.1a-r2/reversal-{pcores,ecores}.json`):

| Swatches | | P-cores | E-cores |
|---|---|---|---|
| 1,000 | commit / undo / redo | 103 / 92 / 93 | 212 / 184 / 188 |
| 10,000 | commit / undo / redo | 7,091 / 6,936 / 6,878 | 14,615 / 14,699 / 14,030 |

An agent can ask for it in one call, and the document thread is held throughout (a window's query waits). Ten times the
swatches cost about 70 times the time, so at the command's bound of 65,536 swatches I estimate about 5 minutes on the
performance cores and 10 on the efficiency cores (an estimate, not measured). A smaller case has the same shape: the
undo of a batch that moved two swatches.

**Cause:** for each item out of its place the walk searches the rest of the list for it, and makes both ids' text again
at every step (`diff_collection`, `crates/model/src/change.rs`).

**Proposal:** the same patch, operation for operation, with the search replaced by an index of positions (a map from id
to its place and a counted tree for the items already taken), so the cost grows with n log n. No change record changes,
so no reader does. G-22's oracle test becomes the proof: the new function must equal the earlier one on every input, not
only where the one-move path does not apply. I recommend building it now, in the C7.1a round 2 handoff: it is one
function, and what it removes is a stop of minutes that one valid call can cause.

**Interim (not a stop):** not built. It is on the M11 list and the known limits (G-22 item 7), and handoff r2 reports
the figures as not met.

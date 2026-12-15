# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12 and Q6 by G-13 (`reviews/M7-C7.1-plan.md`
§13).

## Q7 (open; not a stop): `case27_no_recovery_grey` contradicts ruling G-18 item 1

- **The conflict.** The reviewer's `c71a_r1_picture::case27_no_recovery_grey` clears a drawing's recovery list with
  `doc.object.patch`, *then* deletes the swatch, and expects grey. Under G-18 item 1 the deletion itself writes the
  swatch's definition into that drawing's list in the same step, so the picture keeps the colour and the test fails.
  The test can pass only if the rule is broken. It is not one of G-18's three authorised edits.
- **Proposal.** Authorise one edit: move the `doc.object.patch` that clears the list to after the delete (delete,
  clear, render). That tests the same fallback (a missing colour with no copy draws grey), now in the only order in
  which a document can reach that state. The builder's own `missing_render::without_a_copy_...` test takes the same
  order.
- **Interim.** Built on the proposal, not a stop: the rule is built as G-18 says, and the builder's test is reordered.
  The reviewer's test is left unchanged, and it is the one expected failure in `c71a_r1_picture` until this is ruled.

# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21,
Q9 by G-22, Q10 by G-23, Q11 by G-24 and Q12 by G-28 (`reviews/M7-C7.1-plan.md` §13). The next question is Q14.

## Q13 (not a stop): a Timeline row for each effect parameter's value, with scrub

Raised by the effects window note (`reviews/M7-design-effects-window.md` §11, for approval before code; commit of this
entry). The brief's conventions want a parameter's value to scrub by dragging on its Timeline row, where the spec has the
command and the behaviour. `fx.params.set` exists. The rows do not: in 04 §2.9 and 06 §2.8 a parameter row is a parameter
element (a mask, sprites). A row for a value would need a place in the row list agents read (`timeline.rows.list`), a shown
or hidden state, and keys per parameter, where 06 line 222 makes one keyframe hold them all.

- **Proposal, and the interim:** not built. The scrub is the slider on the effect's Properties page, one step per drag, its
  value drawn in the view while it moves. The rows go on the list for the user (SI-266).
- The alternative is window-only rows under an expanded effect. An agent's Timeline would then differ from the person's.

The note also asks to confirm one reading of G-10 condition 9 (its §7.4): when a view cannot draw the effects itself, the
whole view shows the final renderer's picture with one label in the view, not one label for each scope.

## For your information (not a stop): a texture fill was drawn as its mean colour in the views

Found while building G-28 item 3. Both canvas back ends draw a texture-filled object in its image's mean colour, held and
released, so a held texture mapping cannot show (SI-137's interim, "until bitmap pixels are transported"). Design note 1
§6.1 and ruling G-7 (a) give the textures to C7.1b's window part; its first build did not have them and
`reviews/M7-C7.1b-handoff.md` did not say so. That was my omission.

I am building it now, as part of item 3: texture records in the canvas payload, their pixels, both back ends, Tile on and
off, with a stated tolerance and cache bound (design note 3 §6.1). Bitmap nodes keep the mean colour (SI-137). The
round two handoff names it as a change of its own, for the live session to judge.

# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21,
Q9 by G-22, Q10 by G-23, Q11 by G-24, Q12 by G-28, Q13 by G-30, Q14 and Q15 by G-31 (`reviews/M7-C7.1-plan.md` §13). The next question is
Q17.

## Q16 (not a stop): the front end's tests during the hold

The brief's GUI hold forbids pnpm and Vitest. G-32's list for this hold names application windows, OS-form rows and pinned receipts,
and gives C7.2b's parts that need no window to it. Those parts have TypeScript in them (the shadow's handles, next).

- **Question:** may I run the type check, the lint and single Vitest files during this hold, as G-25 allowed Vitest? They open no window
  and use no pointer or keyboard, but they take processor time from the live session.
- **Until you answer:** I run none of them. I do the kernel parts first, and write the window's code untested.

## For your information (not a stop): a texture fill was drawn as its mean colour in the views

Found while building G-28 item 3. Both canvas back ends draw a texture-filled object in its image's mean colour, held and
released, so a held texture mapping cannot show (SI-137's interim, "until bitmap pixels are transported"). Design note 1
§6.1 and ruling G-7 (a) give the textures to C7.1b's window part; its first build did not have them and
`reviews/M7-C7.1b-handoff.md` did not say so. That was my omission.

I am building it now, as part of item 3: texture records in the canvas payload, their pixels, both back ends, Tile on and
off, with a stated tolerance and cache bound (design note 3 §6.1). Bitmap nodes keep the mean colour (SI-137). The
round two handoff names it as a change of its own, for the live session to judge.

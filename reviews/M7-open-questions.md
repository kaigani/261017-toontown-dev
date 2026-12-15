# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21,
Q9 by G-22 and Q10 by G-23 (`reviews/M7-C7.1-plan.md` §13). The next question is Q12.

## Q11 (C7.2a): how far a colour change on an 8-bit offscreen image can be off. Not a stop

Ruling G-10 condition 5 asked for the worst case of a Colour Transform that works on a scope's own image (flatten on),
which holds 8 bits per channel, premultiplied. Measured over one soft gradient of 256 pixels, in levels of 255 against
the same formula worked in full precision:

| Change | Largest difference | Pixels more than 4 levels off |
|---|---|---|
| alpha x 4 | 3.44 | 0 of 256 |
| alpha + 64 | 64.5 | 7 of 256 |
| alpha + 255 | 255 | 21 of 256 |

The large differences lie at the clear end of a soft edge only: a pixel that rounds to fully clear has lost its colour,
and an added alpha makes it opaque black instead. The spec ends the multipliers at 1, so only an added alpha reaches
this. Without flatten nothing is lost, because the colours are changed before they are drawn.

**Interim, built:** 8-bit offscreen images, with these figures held by a test.
**Proposal for M11:** 16 bits per channel for the image of a flatten whose transform adds alpha, which doubles the
memory of that one image. C7.2a goes on with the interim.

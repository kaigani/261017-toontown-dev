# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21,
Q9 by G-22, Q10 by G-23, Q11 by G-24, Q12 by G-28 and Q13 by G-30 (`reviews/M7-C7.1-plan.md` §13). The next question is
Q16.

## Q15 (not a stop): a frame with effects takes up to 4.3 s on the document thread

Measured for the pipeline note's §11, and told at once as F-134 asks. `render.frame.run` is declared a query. It renders on the
document thread, as M3 built it, so nothing else is answered while it runs. Release build, the efficiency cores (the worse), the whole
command, every scope as large as the frame:

| The frame | 1920 x 1080 | 3840 x 2160 |
|---|---|---|
| no effect (M3's figure) | 62 ms | 227 ms |
| clip, flatten or shadow | 73 to 98 ms | 272 to 376 ms |
| blur in all directions, radius 100 | 198 ms | 788 ms |
| blur along a line, radius 100 | 590 ms | 4,283 ms |
| every effect nested | 428 ms | 1,717 ms |

The window does not call it: its fallback picture is drawn off the document thread (design note 5 §7.4). Agents do.

- **Proposal:** the command stays a query with the same answer. The document thread makes the snapshot and the render list, and the
  pixels and the PNG are made on the caller's thread, as the palette file's work is (G-13). The document then waits only for the
  list. I build this in C7.2b's step 2, with the fallback picture, since both need the same split.
- **Also proposed:** the blur along a line samples once for each pixel of its radius. A running sum along the line would
  make its cost independent of the radius, as the other blur's is. It changes pixels within rounding, so it
  would be M11's (C11.1), with the goldens.
- **Until then:** as it is. A caller that renders large frames with blurs makes the others wait.

## Q14 (not a stop): who accepts the particle presets' art

Raised by the particle note (`reviews/M7-design-particles.md` §15, for approval before code). About 150 presets and their
sprites are content, not behaviour.

- **Proposal, and the interim:** I make the whole set to the spec's coverage list, look at the contact sheet myself, and
  hand it over as a check for a person, not as a condition of C7.3a's review. A preset the person does not like is changed
  in its table, with its golden hash, until M11.

## For your information (not a stop): a texture fill was drawn as its mean colour in the views

Found while building G-28 item 3. Both canvas back ends draw a texture-filled object in its image's mean colour, held and
released, so a held texture mapping cannot show (SI-137's interim, "until bitmap pixels are transported"). Design note 1
§6.1 and ruling G-7 (a) give the textures to C7.1b's window part; its first build did not have them and
`reviews/M7-C7.1b-handoff.md` did not say so. That was my omission.

I am building it now, as part of item 3: texture records in the canvas payload, their pixels, both back ends, Tile on and
off, with a stated tolerance and cache bound (design note 3 §6.1). Bitmap nodes keep the mean colour (SI-137). The
round two handoff names it as a change of its own, for the live session to judge.

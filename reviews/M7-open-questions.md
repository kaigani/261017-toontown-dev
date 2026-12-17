# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21,
Q9 by G-22, Q10 by G-23, Q11 by G-24, Q12 by G-28, Q13 by G-30, Q14 and Q15 by G-31, Q16 by G-33, Q18 by G-48
(`reviews/M7-C7.1-plan.md` §13). The next question is Q20.

## Q19 (open; with the design note of C7.3b, which waits for its ruling): a Colour Transform's opacity over particles

A particle that fades is one picture: its overlapping fills do not show through (G-31 item 5). The renderer applies a Colour Transform without
flatten to each fill of a sprite, so under an opacity of 50 % a flake's overlaps show. 06 line 296 transforms "each drawable", and one particle is one
render item.

*Proposal:* `multAlpha` multiplies the opacity of each place, so a particle stays one picture and the view needs one image of each sprite for every frame
of a fade. Red, green, blue and `addAlpha` stay with the fills. Of the 32 goldens it can change `half-clear` alone.
*Without it* the views make the sprites' images again for each frame of a fade: 5 ms for most types, 40 to 90 ms for fog, flames and shatter.
The note has the rest in its §15.

## Q17 (answered by G-38: the proposal stands; SI-274): a completed key on an eased segment

Rulings G-35 item 2 and G-36 ask that a completed key have "the value it already has there, added the way
`anim.function.key.add` adds a key on a curve", and that the picture at every whole frame stay the same within that
command's tolerance. On a held, a straight and a spline segment both hold: the curve is what it was at every frame.

On an **eased** segment they cannot both hold. Half of an ease is not one of the eases a segment can have, and
`anim.function.key.add` itself gives the new key the shape new keys get, so its curve keeps the value at the new frame
and at the old keys and changes between them. I follow the command: the completed key does the same.

The other way is to turn such a segment into a spline when it is split (the eases are cubic, so a split one is exact).
The whole curve would become a spline then, since the curve type is the function's, and its preset would no longer be
shown on the segment. I propose to leave it.

A parameter that takes whole numbers (the colour offsets) gets a whole completed key: at most half a level from its
curve at that frame.

## For your information (not a stop): a texture fill was drawn as its mean colour in the views

Found while building G-28 item 3. Both canvas back ends draw a texture-filled object in its image's mean colour, held and
released, so a held texture mapping cannot show (SI-137's interim, "until bitmap pixels are transported"). Design note 1
§6.1 and ruling G-7 (a) give the textures to C7.1b's window part; its first build did not have them and
`reviews/M7-C7.1b-handoff.md` did not say so. That was my omission.

I am building it now, as part of item 3: texture records in the canvas payload, their pixels, both back ends, Tile on and
off, with a stated tolerance and cache bound (design note 3 §6.1). Bitmap nodes keep the mean colour (SI-137). The
round two handoff names it as a change of its own, for the live session to judge.

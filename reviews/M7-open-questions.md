# M7 open questions

Each question is pushed when it arises (the brief's process rules). An entry marked "not a stop" goes on with its
interim; an answered entry is removed when its ruling is recorded in the plan's ruling section.

Q1 to Q3 were answered by rulings G-2 to G-4, Q4 by G-11, Q5 by G-12, Q6 by G-13, Q7 by G-19, Q8 by G-21,
Q9 by G-22, Q10 by G-23, Q11 by G-24, Q12 by G-28, Q13 by G-30, Q14 and Q15 by G-31, Q16 by G-33 (`reviews/M7-C7.1-plan.md` §13). The next question is
Q19.

## Q18 (not a stop): one line in two reviewer tests, for the sample document's particles

C7.3a draws particles, and the sample document (`crates/model/src/fixture.rs`) has three particle blocks, snow, fog and an explosion, which drew nothing
until now. I set their `maxParticles` to 0, so that every picture golden and picture test of M3 to M7 stays as it is. With particles in the sample those
would all change, the reviewers' among them.

Two reviewer tests pin the whole canonical text of a document made from the sample by its length and SHA-256: `c32_r2_c21_golden.rs` and
`c32_r2_c22_golden.rs`. They fail now, by 7 bytes, the digits of 1500, 40 and 3000. They already put one old spelling back before they compare (the
field of view of C3.2).

**I ask for one added line in each,** after `let old_spelling = sa.replace("41.11209043916693", "41.1121");`, every assertion and every constant unchanged:

```rust
    let old_spelling = ["1500", "40", "3000"].iter().fold(old_spelling, |s, n| s.replacen("\"maxParticles\": 0", &format!("\"maxParticles\": {n}"), 1));
```

**Tried on copies of the two files:** both pass, so the pinned lengths (206,566 and 115,371) and hashes come back exactly, and the three numbers are all that
changed. The second comparison of each test is with my own recordings, `c21-determinism.json` and `c22-determinism.json`; I recorded their digest
and byte count again (the drawing and the planar graph in them are unchanged).

Without the line the two tests stay red in CI. Nothing else of C7.3a waits for this.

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

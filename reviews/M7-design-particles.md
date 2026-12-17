# M7 design note 6: the particle engine and the effect preview (C7.3)

Status: **approved for C7.3a code by ruling G-31, with eleven conditions, amended here before any code.** §1 to §11 are the kernel part
C7.3a; §12 outlines the window part C7.3b, whose own note follows. §15 lists the spec issues and the answered question, §16 each condition of
G-31 with its section and its test.

## 1. What the spec asks

| 06 lines | Requirement | Here |
|---|---|---|
| 451-470 (§3.8.1) | Two effect types, twelve particle types; particles in front of the effect's ordinary children | §6, §8 |
| 472-489 (§3.8.2) | Blocks: consecutive, split and merged, never none | §4 |
| 491-533 (§3.8.3, §3.8.4) | 15 static and 8 animatable parameters of a block | §4 |
| 535-582 (§3.8.5) | Each type's behaviour; at least 9 presets a type; sprite sets | §6, §7 |
| 584-600 (§3.8.6) | Custom sprites; the shatter rule | §7 |
| 602-620 (§3.8.7, §3.8.8) | Drawing order, size, fade, background; edge cases | §8 |
| 624-697 (§4) | State, emitters, domains, actions, the step, determinism | §3, §5 |
| 699-734 (§5) | The effect preview: cache, budget, invalidation, a job | §10 |
| 978-995, §8.2 | The agent's commands, snapshots, the job | §9 |
| 1153, 1170 (§9) | 100 particle units = 1 field; no platform maths | §3 |
| 03 lines 812-815 | A preset's palettes are added to the project, ids kept | §7 |

The 23 commands and events of C7.3 are those of the plan's §1.1.

## 2. Modules

`crates/fx`, a pure library without document access:

| File | Holds |
|---|---|
| `rng.rs` | the generator and its streams |
| `domain.rs` | the ten domains: a random point, a test, a crossing for surfaces |
| `actions.rs` | the eleven actions of §4.4 |
| `engine.rs` | groups, the step, the state, snapshots, checkpoints |
| `types/*.rs` | one file a particle type: emitters, forces and kill rules in a table, with a birth hook where one is needed |
| `shatter.rs` | the pieces' outlines |
| `catalogue.rs`, `resources/` | presets and sprite sets |

In the executor: `fx_block.rs` (the block commands), `particles.rs` (a block's inputs from the document, the cache, the batches for the
render list), `fx_preview.rs` (§10). In `tt_render`: nothing new but a batch item (§8).

## 3. Determinism

- **The generator** is our own code: xoshiro256**, seeded by SplitMix64. Its first 1,000 values for three seeds are a golden in the
  crate, so a change is seen.
- **Streams.** 06 line 686 seeds from (seed, block index, group index). Each *birth* gets a stream of its own from those three and its
  number in the group. A particle's choices then do not move when another type of choice is added or when the cap discards its
  neighbour. Within a birth the order of draws is fixed and written in the type's file.
- **The mixing, exactly** (G-31 condition 4). All on `u64`, wrapping. `G = 0x9E3779B97F4A7C15`. `fin(x)` is SplitMix64's finaliser:
  `x ^= x >> 30; x *= 0xBF58476D1CE4E5B9; x ^= x >> 27; x *= 0x94D049BB133111EB; x ^= x >> 31`.
  ```
  h = fin(seed + G)
  h = fin(h + G + block index)      (0-based)
  h = fin(h + G + group index)      (0-based; what a block draws for itself, as a shatter's cells, is group 0xFFFF_FFFF)
  h = fin(h + G + birth number)     (0-based in its group, discarded births counted)
  state[i] = fin(h + (i + 1) * G)   i = 0, 1, 2, 3
  ```
  Each input passes a whole finaliser before the next one is added, so inputs that differ by one share nothing. A state of four
  zeros, which the generator cannot leave, is replaced by `[G, 0, 0, 0]`.
  **Tests:** golden states for (seed, block, group, birth) at (0,0,0,0), each input one further in turn, and the largest of each; over 10,000
  consecutive births the first draw's mean within 0.015 of one half (five standard errors), its correlation with the next birth's under
  0.05, and the pairs (birth n, birth n + 1) on a 16 x 16 grid within a chi-square of 360 for 255 degrees. A control with the state `seed + birth`
  put into the generator unmixed must fail the pairs' test.
- **Arithmetic:** f64 with `+ - * /` and `sqrt` only, in a fixed order; sine and cosine from `tt_anim::num`. No fused
  operations, no threads, no hash-map order. Particles live in a `Vec` in birth order; a removal keeps the order.
- **Frame N from any direction:** the state at N is a pure function of the block's inputs and N. The engine always steps from
  the start of the simulation or from a checkpoint, and a checkpoint is the whole state, streams' counters and the fractional
  rate included. Tested: for each preset, frame N asked for first, after N + 50, and in a run 1 to N gives equal bytes, with
  and without the cache.
- A block's index is part of its seed by the spec's words, so removing an earlier block changes a later block's picture (SI-268).

## 4. Blocks

- A block's frames are absolute. The effect's span is the union of its blocks; `fx.timing.set` and the Timeline's stretch on a particle
  effect change the last block's length, a move shifts every block, its `simulationStart` and its keyframes.
- **Add at a frame** (06 lines 478-481; G-31 condition 1) splits the block there. **The new block** starts with the defaults of the type of the
  block it was split from and a new seed. It has no keyframes: none move into it. (`type`, `variant`, `presetId` and `seed` of the command then
  set what they name.) **The old block** keeps its picture on every frame it keeps. Its keyframes from the cut on go. Where one of them shaped the
  curve before the cut, the curve keeps its values up to the cut, by the same cropping as C7.2a's shortened effect and SI-265's preset: a
  keyframe at the last kept frame with the value the curve had there, and the handles that give the same curve before it. The warning
  `fx.keyframesDropped` names the block and the frames of the keyframes that went.
- **Add just past the end** appends 24 frames, or up to the scene's end when that is nearer and more than 0.
- **Remove** gives the frames to the block before, or after when it is the first. The removed block's keyframes go with it.
  - *Not the first:* the block before grows. Its keyframes and its `simulationStart` stay, and its picture on its old frames is unchanged.
  - *The first* (G-31 condition 2): the next block starts earlier, at the removed block's first frame. Its keyframes are absolute and stay
    where they are; before the first of them its value holds, as before any first keyframe. Its `simulationStart` moves with its first frame, so its simulation starts
    earlier and **its picture changes**. Its index, and so its seeding, changes too (SI-268). The warning `fx.blockPictureChanged` names each
    block whose picture changes and why (an earlier start, another index).
- **The bar's left end dragged** (G-31 condition 2): the first block's first frame moves, and with it its `simulationStart`, so the pre-roll
  keeps its length. Its keyframes are absolute and stay; those before the new start go by the split's rule, and are named. A start past the first
  block's last frame is refused (`fx.valueBelowMinimum`, the least duration 1): blocks are removed by name and not by a drag.
- **`simulationStart` goes with its block** wherever a first frame moves: a move, a stretch, a removed neighbour, an earlier block
  made longer or shorter. Only `fx.block.set {simulationStart}` changes the pre-roll's length.
- **Typed limits:** the caps of 06 line 512 (3,000, and 50 for fog and cloud) clamp with the name in `clamped`; everything else is refused
  below or above its range unless `clamp: true`. `speedMin` and `speedMax` push each other. A `firstFrame` before
  `simulationStart` moves the start.
- **New seeds** come from the engine's id source, once, at the creation, and are stored; undo and redo keep them.
- Keyframes follow 06 §2.10 for one block; a block's animatable values are the eight of `DYNAMIC_PARAMS`.
- An unknown type in a file keeps its block, draws nothing, and is reported by `fx.block.get` (06 line 581).

## 5. The step

For a block, at frame `f`, from its simulation start:
1. The eight dynamic values at `f` (before the first keyframe, its value: the pre-roll uses it).
2. The type's actions in 06 line 671's order: emit, forces, bounce and friction, speed limit, move, expire, remove or wrap.
3. The snapshot: position, velocity, size, rotation, alpha, tint, age, variant, birth number.

- **Emission:** the rate is added to a stored fraction, and the whole part is born. A birth over the cap is discarded and still uses its
  number, so raising the cap does not change who the first ones are.
- **Intensity where a type fills or breaks** (G-31 condition 3; SI-272). Intensity is particles born a frame for every type, and 0 gives none
  (06 line 600), as a cap of 0 does. The background is still drawn.
  - *Fog and cloud* are born inside the region and wrap, so nothing leaves. The region is full from the start because the first step bears
    24 frames' worth at once: `intensity at the start of the simulation x 24`, rounded, up to the cap. Every later step bears `intensity`
    more, up to the cap. At 0 the region stays empty; an intensity that rises from 0 later fills it from then on, at its rate.
  - *Shatter* bears its pieces at the first simulated frame, all of them, up to the cap in order of their distance from the impact point, when
    the intensity there is above 0. At 0 there nothing breaks and nothing is drawn. Later values do nothing, and the descriptor says so.
- **Speeds** are units per frame; gravity and the terminal speeds are constants of the type, in units per frame, and are in the type's descriptor
  for agents to read.
- **Fade:** over the last quarter of a lifetime, and over 12 frames after landing.
- A region of size 0 on an axis is a plane or a line on it.

## 6. The twelve types

Each is a table over §5: what is born where and how fast, its forces, how it ends, and how its sprite turns.

| Type | Born | Forces | Ends | Sprite |
|---|---|---|---|---|
| rain | across the top, staggered within the step so drops do not come in rows | gravity to a terminal speed; wind | at the floor, with an optional small bounce | along the velocity |
| snow | across the top | a slow terminal speed, drift, a sway of its own phase | rests and fades at the floor | turns slowly |
| hail | across the top | gravity | bounces with friction until it rests, then fades | spins until it rests |
| fog, cloud | filling the region at the start | slow drift | wraps at the faces (cloud: at the sides) | still |
| eruption | a small disc at the bottom | up in a cone, gravity | bounces, then its lifetime | spins |
| shatter | all pieces at the first frame | away from the impact point, gravity, bounce, friction | below the floor or out of the region | spins with its piece |
| magic | glitter across the top; bubbles at the floor; stars at the centre | light gravity; buoyancy with sway; none; an orbit | lifetime | per variant |
| explosion | a point; sparks along a path; rockets from the floor | drag and growth; jumps along the path; a second group at the burst | lifetime | per variant |
| splash | a point on the floor | up and out, gravity | fades on the floor | along the velocity |
| fire | a line at the floor | rising, shrinking; growing and drifting; fast and short | lifetime | upright |
| celestial | a centre; across the top for meteors | outward; diagonal, with a trail group | lifetime | along the velocity |

**The cap is the block's** over all its groups (06 line 638): a firework's stars take the room its rockets leave.

## 7. Sprites and presets

- **Sprite sets are vector drawings** in our own format, committed as a resource and made by `scripts/gen-sprites.py` from shapes written for
  this product, so the art is fresh and can be made again. At least 3 variants a set, 20 for fog and cloud. The resource is at most 1 MB; a test reads
  every set, checks the counts, and draws each variant.
- **Their colours** are palettes with fixed ids. Applying a preset or creating the effect adds the palette it needs if the project does not have it,
  in the same undo step (03 line 815). Sprites then take the project's colours, in the scene's style. A deleted palette's colours come
  from the drawing's own copy, as any missing colour does (03 §11.2).
- **Presets:** at least 9 a type, 15 for the six natural ones (three strengths and six stylised, 06 lines 566-570) and the coverage of lines 571-575:
  about 150. They are one table in the crate with fixed ids, checked by a test against each line of the spec's coverage list. Each has a
  thumbnail, drawn by our renderer at a stated frame when it is asked for, as C7.2a's are.
  **A palette the project already has** (G-31 condition 11) is kept as it is: the same id is taken as the same palette, and a person's edits of it
  stay. So applying a preset twice adds nothing the second time, and no step of undo holds a palette then.
- **Custom sprites:** what stands under `sprites` replaces the set for every block. Each distinct drawing exposed in the
  effect's span is a variant, in Timeline order and then by first exposed frame. Its own place is ignored (06 line 593).
- **What counts as a sprite** (G-31 condition 9):

  | Under `sprites` | Is a variant |
  |---|---|
  | a drawing or image element, locked or not | each distinct drawing it exposes in the span; a lock guards edits, not use |
  | a hidden element, or one under a hidden parent | no: as a hidden mask shapes nothing (C7.2a) |
  | a peg or an effect with elements in it | the elements in it count, in Timeline order. The peg's place and the effect's work do nothing: only artwork is used (06 line 593) |
  | an empty drawing | no: a particle that cannot be seen would only thin the others out |
  | a deleted drawing | no: its cells are gone. Undo brings it back as it was |
  | nothing of the above left | the block's own sprite set, as with nothing attached |

  **An edit of a sprite's drawing reaches the next picture.** A batch holds the variants' drawing ids with their revisions and the colours'
  revision, as every drawing in the list does, so there is no second copy that could be stale. The simulation depends on the number of variants
  alone, so an edit of artwork keeps the snapshots and a variant added or removed drops them. A shatter depends on the artwork: its stamp holds
  the first two drawings' revisions.
- **Shatter:** the first drawing is broken, the second one's closed shapes are the pieces. Without a second, the pieces are cells around random points of
  the block's stream, whose size the preset sets, at most 400. The drawing's fills and strokes are cut by the pieces with the kernel's planar
  code, once for a drawing's revision and an outline set, and kept. A bitmap keeps its pixels under a cut outline.

## 8. In the render list and the final renderer

- **A batch** is one draw of §3.1's tree: `Draw::Particles {effect, block, key}`. A scope above it (a blur over rain, a clip) holds it as any
  drawing. A Colour Transform without flatten reaches each particle.
- **Its place in depth:** 06 lines 467-470 draw the particles in front of the effect's own children. So its key is the largest tier and Z of those children, just in front of their highest
  rank; with no children, the effect's own place (SI-269).
- **One particle:** the effect's world matrix × its position (100 units a field) × its turn × its size, then the camera. So depth gives perspective, and
  a peg above moves the whole region. Back to front by depth from the camera, ties in birth order.
- **Background:** a vertical gradient over the whole frame, behind the batch's particles, at the batch's place.
- **`tt_render`:** `Item::Batch {variants: [[Item]], places: [{matrix, variant, alpha, colour}]}`. Each place draws its variant's items through the rasteriser
  already there.
- **A fading particle is one picture** (G-31 condition 5): its overlaps do not show through. Each variant is told once whether two of its items can
  overlap (their boxes meet). Where they cannot, the alpha goes into each item's paint, which is exact. Where they can, and the place's alpha is
  below 1, the sprite is drawn into **one image that the whole batch uses in turn**, as large as that particle's box, and the image goes onto
  the frame at the alpha. One image is held at a time, never one a particle, and it is counted in the offscreen bound. A place whose alpha is 1 draws
  directly. The golden is a sprite of three overlapping fills at alpha 0.5, beside the same sprite drawn as a drawing under a flatten at 0.5:
  equal within 1 level; its control, the alpha given to each fill, must differ.
- **No shortcut for small sprites at first** (G-31 condition 6). The first build draws every sprite and is measured. Only if 3,000 far drops pass
  the budget is a shortcut written. It stays only if no pixel differs by more than 4 of 255 from drawing the sprite, and an animated scale that
  passes the limit shows no jump (each frame's step within 4 of the step without it). Otherwise it is dropped and the handoff gives the cost.
- **The box of a scope over a batch** (G-31 condition 8) is the union of every place's own box: its variant's bounds, strokes included, through the place's
  matrix, as a drawing's are; with a background, the whole frame. So a blur, a clip and a shadow over particles lose nothing at the frame's edge. One
  test for each of the three, with particles half outside the frame, against the same scope with a box of the whole frame and its reach: the same bytes.
- The render work budget counts each place's items; a frame past it is refused by name, as today.
- `describe_frame` names the batch once with its count. `fx.renderList.get` gives a `particles` row, and with `includeParticles` its places.
  A hit on a particle answers the effect.

## 9. Long work, caches and bounds

| Size | Bound |
|---|---|
| Particles of a block | the type's cap |
| Steps to a frame | 999 of pre-roll and the block's frames |
| Pieces of a shatter | 400 made, 3,000 drawn by a person |
| Kept snapshots and checkpoints | 128 MB over all blocks, least recently used first; a checkpoint every 24 frames |
| `fx.particles.get` `limit` | 1 to 3,000 |
| Preview cache | 50 to 4,000 MB |

- **The document thread never steps a block and never waits for one** (F-134; G-31 condition 7). It takes the block's inputs, with their stamp, out of
  the document. The steps run elsewhere:

  | Who asks | Where the steps run | The answer |
  |---|---|---|
  | a view | a worker; playback asks one frame ahead | may be `pending`: the view shows the block's last ready frame, as pending skins do, and asks again at the notice |
  | a render, an export, `view.screenshot`, `fx.particles.get`, `fx.renderList.get` | the caller's own thread or the job's, after the document thread has given the snapshot (Q15's split) | complete, or refused with its reason (the time limit, a cancel, a bound). Never `pending`, never an older block |
  | `fx.simulation.run` | a job | progress, a Cancel answered at once |

- The answer carries the revision it was made from. A test holds the worker by a hook, asks for each of the five from one caller and runs a query and an
  edit from another: both are answered within 100 ms, and the five then answer complete, at their own revision.
- A change of a block's parameters, seed, type, timing or sprites drops that block's cache only. The cache's key is a stamp of exactly those inputs, so a stale
  snapshot cannot be used.

**To be measured before C7.3a's handoff** (both core types, the worse): one step at 3,000 particles for each type; a cold frame 240; a frame of 1920 x 1080 with 3,000
rain drops and with 50 fog sprites; the fracture of the sample drawing. A measure past 100 ms on the document thread is told to you at once.

## 10. The effect preview (kernel part)

- `fx.preview.render` is a job over `single`, the playback range, or from the current frame to its end, at a quarter, half or the full size. It renders with
  `render.frame.run`'s own code, so its pixels are the export's. One job at a time; a new one stops the last.
- **The cache** holds RGBA pictures by scene, frame and size, least recently used first out, in `previewCacheMB`. `fx.preview.status.get` gives its use.
- **Invalidation: a commit drops the scene's pictures unless it is shown not to reach them** (06 line 728 allows the whole scene; G-31 condition 10). The running job goes
  on from the new state, and a frame that was being rendered when the change came is not kept. The commits that keep them are those whose
  whole change is in this list:

  | Change | Why it cannot reach the picture |
  |---|---|
  | an element's name, note, lock, or colour in the Timeline | no renderer reads it |
  | a palette's or a swatch's name, its order in its palette | colours are found by id |
  | a sound element, its timing and its level | the picture has no sound; but a sound added or removed as a child of something drawn is not on the list |
  | markers and the project's own facts (title, author) | no renderer reads them |
  | anything of another scene that this scene does not show | a scene shows its own elements only; drawings and palettes are the project's and are not "another scene's" |

  What is not a commit (a selection, the current frame, a panel) does not come here at all. Undo and redo are judged by the same change sets.
  **Tested both ways:** for every command on the list the pictures stay and a fresh render of each kept frame has the same bytes; and every
  implemented command that commits, run on its example, either drops them or has only changes of the list. A new kind of change is not on the
  list, so it drops.
- The five window commands hold their state in the kernel, as M4's window commands do, so an agent and the panel agree.

## 11. Tests

| What | How |
|---|---|
| Engine | per domain and per action against hand-worked numbers; the streams' golden; each type's own rules (drops end at the floor, fog stays in its box, a cap is never passed) |
| **Determinism** | a hash of the snapshot at three frames for every preset, committed, compared on both systems in debug and release; the order-of-requests test of §3; saved, reopened by another engine and stepped again; with the cache and without |
| Pictures | one golden for each type and variant (26), one under a blur, one clipped, one with custom sprites, one with each background; the same bytes twice |
| Commands | `c73_particles` with every command of §9 and 06 §8.2, undo and redo, the argument sweep, bounds at and one past |
| Coverage | the preset table against 06 lines 563-582, line by line |
| Preview | range, size, stop, invalidation during a render, eviction at the budget |

Four builder binaries at most (G-8): `c73_particles`, `c73_goldens`, `c73_preview`, `c73_argument_sweep`. The crate's unit tests stay in `tt-fx`.

## 12. The window (C7.3b, its own note)

Particles live in the Camera view: the sprite variants as resident drawings, the places as one small binary payload a frame, drawn by instancing on both back
ends, under §7 of design note 5 with a stated tolerance. The Effect preview panel. A block's page with its type, presets (ten a type without scrolling, 06 line 450),
parameters and keyframes. The blocks on the Timeline's bar.

## 13. Order of work

1. The generator, domains, actions, the step; rain, snow, hail; blocks and their commands.
2. The batch in the render list and the renderer; sprite sets; the first goldens; the first measurements.
3. The other nine types, shatter last.
4. Presets with the coverage test; custom sprites; palettes.
5. The cache, the workers, the job; the preview.

## 14. What a person must judge

The look of each preset (06 line 1156: values "authored fresh to match each preset's described look") and of the sprite art: a hand script with a
contact sheet of every preset at three frames, `reviews/manual/M7/C7.3-particles.md`.

## 15. Question and spec issues

**Q14, answered by G-31 as proposed: who accepts the art.** About 150 presets and their sprites are content, not behaviour. I make the whole set to the
spec's coverage, look at the contact sheet myself, and hand it over with C7.3a. The orchestrator looks at it too, and the user judges last. It is no
condition of C7.3a's review. A preset the person does not like is changed in its table, with its golden hash, until M11.

| SI | Subject | Interim |
|---|---|---|
| SI-268 | 06 §4.6 seeds a block from its index, so removing an earlier block changes the later ones' pictures | as the spec says; `fx.block.remove` warns by name |
| SI-269 | The particles' place in depth against other elements | in front of the effect's own children, else the effect's own place (§8) |
| SI-270 | Physical constants (gravity, terminal speeds, sway, friction) are not in 06 | constants of the type, in its descriptor (§5) |
| SI-272 | What intensity means for a type that fills its region or breaks an image at the start | fog and cloud: 24 frames' worth at the first step; shatter: whether it breaks (§5) |

G-31 accepts SI-268 to SI-270 as interims.

## 16. Ruling G-31: each condition, where it is met, its test

| Condition | Section | Test |
|---|---|---|
| 1. A split block's keyframes | §4 | the old block's snapshots on its kept frames before and after the split, byte for byte, with a keyframe past the cut that shaped the curve; the new one has the type's defaults, another seed and no keyframes; the warning's frames |
| 2. Removing and stretching | §4 | the first, a middle and the last block removed; the bar's left end out, in, and past the block's end; the pre-roll's length after each |
| 3. Intensity 0 and a cap of 0 | §5 | every type: no particles at any frame, the background drawn; intensity rising from 0 later |
| 4. The streams | §3 | golden states of neighbouring inputs; the first draw of 10,000 births; the unmixed control fails |
| 5. A fading particle is one picture | §8 | the golden of three overlapping fills at half alpha, against a flatten, and its control |
| 6. The small-sprite shortcut | §8 | none unless the measurement asks for it; then 4 of 255 and no jump |
| 7. Waiting | §9 | the held worker: a query and an edit within 100 ms; the five answers complete or refused |
| 8. A scope over a batch | §8 | a blur, a clip and a shadow with particles at the frame's edge |
| 9. What counts as a sprite | §7 | one case a row of the table; an edited sprite in the next render, without a new simulation |
| 10. The preview cache | §10 | the list and every other committing command, both ways |
| 11. A preset's palettes | §7 | an edited palette kept; the second application adds nothing, its undo step too |

## 17. As built (C7.3a): where the code says something else, or more exactly, than the sections above

| Section | As built | Why |
|---|---|---|
| §5, rates | A block's first step bears 24 frames' worth for the types that fill their region (fog, cloud) **and for those that burst** (the blast, fireworks, the two celestial bursts). Every later step bears the intensity | A blast whose first frame bears six particles is no blast. The number is in the descriptor as `openingFrames` |
| §5, constants | Every number of a type that is no parameter is in its descriptor with its meaning (SI-270) | So an agent reads what a person sees |
| §5, the floor | The default floors stand above the region's bottom for the types that land, at the lower edge of a 16:9 picture of the region's width | The region is taller than that picture: what lands on its bottom is never seen |
| §6, ends | The region's sides end a particle, but not on an axis without size, and for fire never: its region's width and depth are those of its base | A wind along an axis of size 0 would end every particle in its first frame, and one across a fire would cut the flames off in a straight line |
| §6, glitter | Born in the whole region and not at its top only | Glitter lives 48 frames and falls slowly: from the top it would never reach the picture's lower half |
| §7, the counts | The most particles of a type or preset that bears all along stand above what it holds at its own rate, so its cap never binds. Fog, cloud and shatter are their count | A block at its cap discards its births until many particles end at once: the fall stops, the picture empties, and it comes back. The contact sheets showed it in Fine Hail |
| §6, births' ages | A type with a lifetime bears particles up to a quarter of it old | Else a burst ends in one frame |
| §7, shatter | The renderer **clips** the first drawing by each piece's outline, as a clip does. There is no cut geometry and nothing to keep for it. How many pieces there are is `maxParticles`, at most the 400 of §7 and §9 for cells the program makes and 3,000 for shapes a person draws; the type's default is 160 | The clip is exact for strokes, textures and bitmaps alike, and has one rule for an edge; a person who asks for more pieces gets them |
| §7, shatter | What lies outside the second drawing's shapes is not drawn (SI-277) | |
| §8, a batch | `Item::Batch` has a transform, a variant and an alpha for each place, and no colour. A Colour Transform without flatten is in the batch as one value for all its places | No type tints its particles one by one |
| §8, the list | A block is stepped where the picture is painted, off the document thread; the list holds its inputs. The description of a frame and the hit tests read the same list | So nothing on the document thread waits for a simulation |
| §8, hits | A hit on a particle, and on the sky of a block with a background, is a hit on its effect | What is seen there is the effect's |
| §9, the cache | The states of a simulation at each frame asked for and at every 24th on the way, 128 MB over all, least recently used out first. A state is found by **comparing the whole input** of the simulation, not by a stamp or a hash | An input that differs anywhere finds nothing, so a stale state cannot be used |
| §9, who steps | A query steps a block on a thread of its own. A pointer gesture's hit test, which answers from the document thread, uses a block's kept state, and passes over a block that has none | The frame under the pointer has been drawn, so its state is kept as a rule |
| §9, the job | `fx.simulation.run` steps every frame from the start, kept states or not, and leaves the states it passes; it answers the frames it stepped and the most particles there were. Cancelled, it keeps what it did | The counts are the block's own and do not depend on who asked before |
| §10, what keeps a frame | The change's list is written as what no renderer reads of each kind of entry: of an element its name, notes, the notes of its cells, locks, colour, whether its row is folded and its column's width; of the project its name and its dates; of a palette and a scene the name or the date; of each the fields no version has yet. An entry that differs in anything else drops | A new member of an entry is not in the list, so it drops |
| §10, a frame overtaken by an edit | It is begun again from the new state, three times at most, and then left out: the job goes on | Someone who drags a slider without a pause cannot hold the job at one frame |
| §10, the events | `fx.preview.invalidated` names the frames a commit dropped, or those that had to go for room. The last `fx.preview.frameRendered` is out before the job's end is | A panel never shows a frame the cache has let go |
| §10, the job's stop | The job's cancellation is seen by every piece of work on its thread (`tt_vector::work::with_stop`), in the middle of a frame too | A frame can take a second |
| §6, fog and cloud | The first places are even over the region with its overhang (G-55 item 1): of every 2^k sprites in a row of births one starts in each of 2^k equal parts of the width, the height and the depth, and one in each of 2^k equal rectangles of width and height. The order of the parts is the block's seed's (`crates/fx/src/spread.rs`). A number of cells equal to the number of sprites would give each birth another place when the cap is raised, and a raised cap must keep the first births | Places by chance left a third of the picture empty |
| §6, fire | The flames of the outer 210 units of the base (at most half of it) are down to 0.45 of the size and speed of the middle's (`rim`, `rimSize` in the descriptor) | The fire was as high at its sides as in its middle, with a straight edge |
| §7, how sprites fly | A set may say it: along their way, tumbling, rising (SI-280). It is part of the simulation's input, in `Kind`, so another set may be another simulation | Petals in rain, sparks and smoke from a vent |
| §7, the sets | 52: driven snow, night clouds, mist veils and haze are new (G-55 items 2, 3 and 7) | |

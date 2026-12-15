# M7 design note 6: the particle engine and the effect preview (C7.3)

Status: **for approval before code** (the brief; rulings G-1 and G-24). §1 to §11 are the kernel part C7.3a; §12 outlines the window part
C7.3b, whose own note follows. §15 lists the spec issues and one question.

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
- **Arithmetic:** f64 with `+ - * /` and `sqrt` only, in a fixed order; sine and cosine from `tt_anim::num`. No fused
  operations, no threads, no hash-map order. Particles live in a `Vec` in birth order; a removal keeps the order.
- **Frame N from any direction:** the state at N is a pure function of the block's inputs and N. The engine always steps from
  the start of the simulation or from a checkpoint, and a checkpoint is the whole state, streams' counters and the fractional
  rate included. Tested: for each preset, frame N asked for first, after N + 50, and in a run 1 to N gives equal bytes, with
  and without the cache.
- A block's index is part of its seed by the spec's words, so removing an earlier block changes a later block's picture (SI-268).

## 4. Blocks

- A block's frames are absolute. The effect's span is the union of its blocks; `fx.timing.set` and the Timeline's stretch on a particle
  effect change the last block's length, a move shifts every block and its keyframes.
- **Add at a frame** splits the block there: the new one has the type's defaults and a new seed; keyframes at or after the split
  go with the new block's frames only if its type is kept, which it is, so they move. Just past the end, it appends 24 frames or
  to the scene's end, whichever is more than 0.
- **Remove** gives the frames to the block before, or after when it is the first.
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
- **Custom sprites:** what stands under `sprites` replaces the set for every block. Each distinct drawing exposed in the
  effect's span is a variant, in Timeline order and then by first exposed frame. Its own place is ignored (06 line 593).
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
  already there. A variant smaller than two pixels is drawn as one filled box of its coverage, so 3,000 far drops do not cost 3,000
  paths; the limit and the largest difference it makes are stated with the code and tested.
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

- **Nothing steps on the document thread for more than one frame's work** (F-134). A view's answer takes a block's places from the cache. When they are not there it says `pending`,
  a worker steps the block, and the view asks again at the notice; the view then shows the block's last ready frame, as pending skins do.
  Going forward in playback costs one step a frame.
- `fx.simulation.run` is the job for a person or an agent, with progress and a Cancel answered at once. `fx.particles.get`, a render and an export step in their
  own worker and wait for it.
- A change of a block's parameters, seed, type, timing or sprites drops that block's cache only. The cache's key is a stamp of exactly those inputs, so a stale
  snapshot cannot be used.

**To be measured before C7.3a's handoff** (both core types, the worse): one step at 3,000 particles for each type; a cold frame 240; a frame of 1920 x 1080 with 3,000
rain drops and with 50 fog sprites; the fracture of the sample drawing. A measure past 100 ms on the document thread is told to you at once.

## 10. The effect preview (kernel part)

- `fx.preview.render` is a job over `single`, the playback range, or from the current frame to its end, at a quarter, half or the full size. It renders with
  `render.frame.run`'s own code, so its pixels are the export's. One job at a time; a new one stops the last.
- **The cache** holds RGBA pictures by scene, frame and size, least recently used first out, in `previewCacheMB`. `fx.preview.status.get` gives its use.
- **Invalidation:** every commit that changes the scene's render, a palette it uses, or a drawing it shows drops that scene's pictures (06 line 728 allows the whole
  scene), and the running job goes on from the new state. A frame that was being rendered when the change came is not kept.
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

**Q14 (not a stop): who accepts the art.** About 150 presets and their sprites are content, not behaviour. I propose: I make the whole set to the
spec's coverage, look at the contact sheet myself, and hand it over as a check for a person, not as a condition of C7.3a's review. A preset the person
does not like is changed in its table, with its golden hash, until M11.

| SI | Subject | Interim |
|---|---|---|
| SI-268 | 06 §4.6 seeds a block from its index, so removing an earlier block changes the later ones' pictures | as the spec says; `fx.block.remove` warns by name |
| SI-269 | The particles' place in depth against other elements | in front of the effect's own children, else the effect's own place (§8) |
| SI-270 | Physical constants (gravity, terminal speeds, sway, friction) are not in 06 | constants of the type, in its descriptor (§5) |

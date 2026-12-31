# M7 design note 7: particles in the window (C7.3b)

Written before any code, for approval (ruling G-54). It covers 06 §3.8 as a person meets it (a block's page, the blocks on the Timeline, particles drawn
live), §5 (the Effect preview panel) and what an agent sees of the same. The kernel is note 6 and C7.3a. Line numbers are of 06 unless another file is
named. The numbers in §3 and §4 come from scratch tools run on this workstation; their results are in
`reviews/evidence/M7-C7.3b/note-measurements.txt`, and the tools are not committed. §14 has the line table, §15 the questions.

**In short**

- The kernel decides every place and every sprite's picture. The window computes neither.
- A block's places for a frame travel as 32 bytes each: 96 KB for 3,000 particles, under 2 ms to make and send at the slower cores.
- Each sprite is drawn once by the **final renderer** into a picture, and the view lays that picture at the places in one instanced call a block, the same way
  on both back ends. A fading sprite whose fills overlap is right by construction.
- Measured over the 150 built-in presets: 99 of 100 pixels inside a shape are within 2 of 255 of the final renderer, and at the edges the picture is nearer to it
  than a view's ordinary drawing is, 4 times on the median.
- Nothing is simulated on the document thread or in the window. A frame that is not ready shows the last ready one, and the view says so.

## 1. What the spec asks, and where it goes

| 06 (or other) lines | Requirement | Here |
|---|---|---|
| 451-467 (§3.8.1) | Two effects that draw new content, in front of the effect's ordinary children | §4, §9 |
| 469-482 (§3.8.2) | Blocks: add, remove, the page follows the block under the frame, a changed length moves the later ones | §6, §7 |
| 484-527 (§3.8.3, §3.8.4) | Fifteen settings, the type and the seed among them, and eight keyframed values | §6 |
| 568-569 (§3.8.5) | An unknown type keeps its block, with an icon of its own | §6.5, §7 |
| 571-584 (§3.8.6) | Custom sprites override the set | §4.1, §6.3 |
| 586-602 (§3.8.7, §3.8.8) | Drawn live in the interactive views, back to front, with each particle's opacity | §3, §4 |
| 238-249 (§2.11) | A page at the current frame; a slider and a field for each number; one step a drag | §6 |
| 216-237 (§2.10) | Keyframes of a block | §6.4, §7 |
| 448-449 (§3.7) | Presets grouped by particle type, ten a type without scrolling | §6.2 |
| 699-731 (§5) | The fidelity levels and the Effect preview panel | §8 |
| 958-998 (§8.1) | What an agent reads and does | §11 |
| 01 line 356; 04 lines 207-209 | The panel in the catalogue; the sprites' row; keyframes on the effect's track | §7, §8 |

## 2. State

| State | Owner | The window |
|---|---|---|
| Blocks, their settings, values, keyframes, seeds | the document | reads; no copy that an agent's command would not change |
| The simulation's states | the kernel, 128 MB (note 6 §9) | never sees one |
| The places of a block at a frame | made by the kernel from a kept state, for one request | holds what the frames it shows need (§3.3) |
| The sprites' pictures | made by the kernel, not kept there | one store for each canvas, by the artwork's stamp (§4.2) |
| A drag's value before its release | the kernel's hold `fx_preview` (note 5 §2) | a third command in it, `fx.block.set` (§6.4) |
| The preview's pictures, its options, whether it renders | the kernel (C7.3a) | reads them at the events of §8 |
| Which preset groups are open on the page | the page, for as long as it is shown | gone with it |

**Whose it is** (rulings G-47 item 1, G-49, G-51). Every key in the window's two stores is the engine's generation, the project's `opening` number and the kernel's stamp.
A revision or a stamp is never compared alone. `leaveProject` empties both stores and drops what is in flight, and so does a new
generation; that code stands beside the other stores' in `CanvasModel`, outside any condition on measuring. An answer that names another
opening or generation than the model's is dropped when it arrives. The panel and the page read through `state/readGate.ts`; they show nothing
of a project from the moment `project.opened` or `project.closed` arrives. The presets' pictures come from the one store that the
effect pages have (`presetPictures.ts`).

## 3. The places

### 3.1 In the scene answer: form 1.12

The reserved member gets its content. `draws` is sent whenever a block shows at the frame (today a scene whose only effect is a particle effect has no tree), and a
block's draw is

```
{ particles: { effectId, blockId,
               stamp,          the places: what they depend on, as a number of 64 bits
               sprites,        the artwork: the same for the sprites' pictures (§4.2)
               count?,         particles at the frame, when they are ready
               background?,    two colours, top and bottom; the gradient itself is the renderer's (§4.5)
               live },         as an entry's: false where the display fades what is not selected
  colour?, copy? }             as an entry's
```

- `stamp` covers the simulation's whole input, the frame, the matrix from the effect's space to the scene, a shadow's map, the camera and the output size.
  `sprites` covers the set or the attached drawings with their revisions, the colours they resolve to, and for a shatter its pieces.
- The same block in a shadow's copy or a mask is a draw of its own with a stamp of its own, because a map of the scene moves places at other depths by other amounts. The
  artwork is the same one.
- The kernel keeps the inputs of the draws it has sent, by stamp, for the last answer and the one before of each view. They are references to the document as it was, not copies.
- New rule **R36**: the two ids are not empty, `stamp` and `sprites` are unsigned 64-bit numbers, `count` is 0 to 3,000, `background` two colours, a `copy` as R31
  has it. Corpus files, valid and corrupt. An older reader passes the draw over, as it does today.

### 3.2 The payload

`canvas_particles {viewId, stamps, opening, generation}` is a host command, answered off the document thread. It takes the stamps of one scene answer, because a
frame shows whole. The answer is binary (**TTPP**): a header of 40 bytes with the generation, the opening and the number of blocks, a 24-byte entry for each block
(stamp, its state, how many places, where they begin), then the places, 32 bytes each:

| Bytes | What |
|---|---|
| 24 | the sprite's plane to the camera's output pixels, six 32-bit floats |
| 4 | `k`: how much nearer than the effect's origin the place is, as the scale of its plane over the origin's (a 32-bit float) |
| 2 | the variant |
| 2 | the opacity, 0 to 65,535 |

They come from the same function that feeds the final renderer (`particles::stamps`), in its order, back to front. So the order, the
perspective and the opacity are the renderer's and no second copy of the maths exists. A 32-bit float holds a place in a 4K frame to 1/4,096 of a pixel.

| At 3,000 places | P-cores | E-cores |
|---|---|---|
| The step to the next frame, the costliest kind (C7.3a) | 0.22 ms | 0.28 ms |
| Projecting, sorting and writing the bytes (median, p95) | 0.56, 0.58 ms | 0.91, 1.05 ms |
| 96 KB to the window at the 128 to 172 MB/s of C0.3 | 0.6 to 0.8 ms | the same |

A request takes 64 stamps and 65,536 places at most (2 MB, 12 to 16 ms): that is 21 full blocks in one frame. Past it the view shows the final renderer's picture
(§4.6), as it does past the 65,536 draws of note 5.

`k` is there for a **held move**. While a peg above an effect is dragged, the view has one map `D` for the drag at the effect's own plane. A place nearer to the
camera travels further: with `C` the frame's middle and `D(p) = A·(p - C) + C + t`, a place goes to `A·(p - C) + C + k·t`. That is exact for every move,
turn and scale in the scene's plane, which is all a Camera view's drag can do.

### 3.3 Who steps, and when a frame is not ready

The request's own worker steps the block (`runs::at`), with nothing locked between steps, and the newest request of a view ends the one before it.

| Case | What the view shows |
|---|---|
| Ready, or at most 100 ms away | the frame, whole: the canvas keeps the frame it has until scene and places are both here, so the particles never lag behind the rest |
| Not here after 100 ms | the new scene, with the block's **last ready frame**: the last places it has of the same block and artwork. With none, nothing for the block. The view's notice line says "Particles: frame 900 is being simulated" |
| More than 750,000 steps of a particle away (about 100 ms at the E-cores: frame 240 of 2,980 flakes is 72 ms) | at once as in the row above, and the kernel submits the simulation as a **job**, as a large skin's preparation is one: in the Jobs window with its progress and Cancel (F-134), under the name of `fx.simulation.run`. One job for a view; a new frame that the running job passes waits for it, any other ends it |
| The person cancels that job | the last ready frame stays, and the line says "not simulated (cancelled)". It is asked for again when the frame, the block or the view changes, not before |
| The kernel refuses it (a shatter's drawing past its bounds) | nothing for the block, and the line has the refusal's text |

The number of steps counts from the nearest kept state, so a scrub back costs at most 24 steps and the job is seldom: a first look at a late frame of a long block, or
a long pre-roll (999 frames of 3,000 particles are 3 million steps, 0.3 s).

**In playback** each played frame asks for its scene and its places. After it has answered frame `f` the worker steps to `f + 1`, and if another block of a
shown effect begins within the next 24 frames it prepares that block's first frame too. The single step is cheap anyway (0.28 ms). What this is for is a
block's first frame with a pre-roll, 40 to 72 ms for 240 frames, which is more than the 41.7 ms a frame has. At the end of a played
range the first frame's state is kept from the first pass. Neither ahead-of-time step sends anything or delays a request.

## 4. Drawing them

### 4.1 One way for every sprite: its own picture, by the final renderer

Two ways were considered.

| | **Pictures at the places** (proposed) | The sprite's triangles at the places |
|---|---|---|
| A fading sprite whose fills overlap | right by construction: the overlap is resolved in the picture | needs a target or a stencil pass for each place; 3,000 places do not go into one call |
| Gradients, strokes, textures, bitmaps of a custom sprite | all, with no code in the window | a pipeline for each, instanced |
| A shatter's pieces | cut by the renderer's own clip | the cut has to be made as geometry, which note 6 §17 gave up |
| Edges | smooth | hard by default, as a drawing's |
| Calls | one for each block | one for each part of each variant |
| Its price | memory, and softness when a sprite is shown much larger than its picture | - |

So the kernel draws each variant of a block's artwork, and for a shatter each piece, with `render_nodes` into a picture of its own, premultiplied, and lays the
pictures out in one image (an atlas) with a margin of 2 texels at the smallest size, its halvings included. Each halving is drawn by the renderer again and not averaged. The view draws one
quad for each place: one instanced call a block on WebGL2 and on WebGPU, the same blending, the instances in the payload's order. Both back ends are built, as everything since M4.

**Reading the picture.** Four bilinear reads a pixel from the halving that has at least two texels a pixel, the finest there is where none has. Fewer reads are twice as far from the renderer
at raindrop size (mean 11 against 6), nine reads only a little nearer (4).

### 4.2 The pictures' payload, its size and its memory

`canvas_sprites {viewId, sprites, scale, opening, generation}`, binary (**TTSP**): a header, for each variant its place in the image and in the sprite's own units, then the pixels.
It works off the document thread, and the newest request for an artwork ends the older.

**How large.** `scale` is in steps of the square root of two, from the largest place shown, in the view's device pixels.

| Artwork | Asked for | Why |
|---|---|---|
| Any with an edge | 2 to 2.8 texels a pixel | the table below |
| Soft: every item is a gradient that ends clear (the fogs, smokes, glows, rays) | 0.5 to 0.7 | nothing in it is finer: at 0.3 to 0.5 the worst pixel of 100 is 2 levels off |

It is then lowered, a step at a time, until the image is at most **64 MiB**. A view goes up a step when it must and down only after two, so a slow zoom does not ask at every turn of the wheel. The first
request for an artwork asks for at most 4 MiB, and the full one follows, so something right is there at once.

| At 1920 x 1080 | Image with its halvings | To draw it |
|---|---|---|
| Rain, snow, hail, magic, splash | at most 2.6 MB | at most 5 ms |
| Eruption, celestial | at most 14 MB | 38 ms |
| Blast, smoke, flames | at most 26.5 MB | 70 ms |
| Fog, cloud: 20 pictures | up to 31 MB, the bound of that run | 84 ms |
| A shatter, up to 400 pieces | 9 to 22 MB at one texel a pixel | 88 ms |

The transfer is what a person could wait for: 64 MiB take 0.4 to 0.5 s once for each artwork, and 4 MiB 25 to 33 ms. That is why the small one goes first.

**Bounds.** 64 MiB for a block's image. All images of a canvas count with the targets of note 5 §7.4 against its one bound of 256 MiB (`scopesFit`), the least
recently shown go first, and a need that does not fit, or that the device refuses, is the memory cause of the fallback. **Each artwork's part** (ruling G-67 item 2): the artworks the view shows
have equal parts of what the scope targets leave of the bound, and an artwork's pictures are asked within its part (less its cells' texture), lowered by the
kernel a step at a time as for 64 MiB; equal parts make what is kept independent of the order in which answers arrive. A picture that comes is taken only
when it fits beside what is kept (those not shown go first, then shown ones larger than their part, the largest first), else it is not taken and the artwork
is the memory cause; when the room shrinks the view lets go of what no longer fits at once. An artwork that its part holds below the least density of the
paragraph below goes to the final renderer's picture for memory, and nothing is asked again while the parts stay: the sheets and the targets stay within
256 MiB at all times, with no going back and forth. Places: 96 KB for each block shown and as much for the frame before it. The kernel
keeps no image. A canvas in a floating window has its own store. `c72_texture_account`'s counterpart in the window counts every byte made and freed (a test opens and closes a view 50 times).

**Sharp artwork shown below half a texel a pixel**, and soft below an eighth, goes to the final renderer's picture (§4.6): a forest at a zoom of 200 % in a view of 1920 pixels, for example. Until then it is drawn softer, and the bounds of §5
are stated for at least one texel a pixel.

**A colour being chosen** in the colour editor can be in a custom sprite. The editor's held value goes with `canvas_sprites` (`held: {colour, value}`), so the particles show it before the release as the other drawings do, and the held
picture is the released one (D-53). The newest only.

### 4.3 In each scope

A block's quads are drawn where its draw stands in the tree, into whatever target is open, as note 5 §7.3 draws an entry.

| Scope | Particles |
|---|---|
| None | onto the view's target |
| Colour | `x mult + add` in the fragment shader on the straight colour, as for a drawing; the opacity part as §15 Q19 says |
| Flatten | into its image, then the pipeline note's formula; the overlap of two particles is one picture there |
| Clip, content | into its image, cut by the mask |
| Clip, mask | their opacity is the mask's coverage (a mask takes any drawn content) |
| Shadow | the copy's own places (§3.1) into the shadow's image. No sky, as in the renderer |
| Blur | into its larger target. Places outside the frame are sent too, so what stands just outside it bleeds in; the sky goes past the edges as in the renderer |
| Shake, a peg | in the places themselves |

Every one is a pixel row of §13, alone and nested, with a control that must fail.

### 4.4 Working on an element near particles

Note 5 §7.5 holds. A held line under a blur that also has particles redraws them from the places already here: no new request, because neither the frame nor the block changed. Dragging a peg above
the effect uses `k` (§3.2); a shadow's handle and a slider go through the kernel's hold, which gives new stamps. Particles are not selectable (594): a click on one selects its effect, which the kernel's hit
test already answers. The selection's box of an effect stays as it is.

### 4.5 The sky

`background` is two colours; the view draws the vertical gradient over the frame and past its edges with the linear gradient it has for swatches. Tolerance 2, as any gradient.

### 4.6 The fallback picture

Note 5 §7.4 stands unchanged and covers particles without more work: the kernel draws the view's list, particles included, off the document thread. Its
causes get two members: the places past §3.2's bound, and §4.2's images. The label's text names the reason ("the particles' pictures are larger than this view can hold"). In playback the last picture stays, and the label says
that it is not updated while it plays. On a software context the speed cause already counts every redraw of a scene with effects; a scene with a block is one now.

## 5. The tolerance against the final renderer

**Measured** for this note on the CPU: all 150 presets at frames 24 and 60, the image drawn by the renderer, read with four bilinear reads, blended in 8 bits as a target does, against the
renderer's own picture of the same block.

| | 640 x 360 | 1920 x 1080 |
|---|---|---|
| Inside shapes (the final picture flat for two pixels around): 99 of 100 pixels | 2 | 2 |
| Every pixel with a particle, mean, the worst preset | 14.2 (Light Snow, flakes of 4 to 8 pixels); the next type 10.6 | 8.6 |
| The same shapes with hard edges, as a view draws a drawing by default | up to 59.8 | - |
| Nearer than hard edges by a factor of | 4.0 on the median, 1.2 at the least (soft sprites, where both are within 4) | - |

The worst single pixels (up to 212) are the edges of thin, layered flakes. The renderer lays each fill's half-covered pixels over the last one's, so a small
sprite's outline is not the same as that outline drawn large and reduced. A tighter figure there would need a picture for each size of each sprite.

**Proposed bounds**, judged in the window by `scripts/c72b-effect-views.py` (the script of note 5 §7.3; both back ends, 640, 960 and 2,560 device pixels, interactive antialiasing off and on; a
view's own setting does not change a particle):

| Judged | Bound |
|---|---|
| Inside shapes, 99.5 of 100 pixels | 3 |
| Every pixel with a particle, mean, at one texel a pixel or more | 16 at 640, 11 at 960 and 2,560 |
| The same against the hard-edged picture, presets whose hard mean is over 5 | at most half of it |
| In each scope of §4.3, inside shapes | that scope's bound of note 5 §7.3, plus 1 |
| WebGL2 against WebGPU | 2, every pixel |
| A held value, a held move, against the released picture | 1, every pixel |

The controls: the block one frame later, one sprite's opacity counted twice, the order reversed, the depth scale left at 1 under a held move. Each must fail. If the GPU's figure is worse than these, I say so before I change a bound.

## 6. The page of a particle effect

The Element page shows `ParticleFields` for the two types where it shows `EffectFields` for the others, with the same rows, the same slider and field, and the same styles (`.effect-row`, its container rule at 310 px).

### 6.1 What it reads

`fx.params.get` answers the live count, which can need a simulation. The page must not wait for that to show a value. So it reads one host query, `effect_page {effectId, frame}`, made of the functions behind
`fx.block.get`, `fx.params.get` and `fx.keyframe.list`: the block under the frame, or the nearest one; its place and how many there are; the values at the frame; whether it is a keyframe; the neighbouring keyframes; the attached
drawings' number; and the count if it is ready, else `null`. A test compares it with the three commands field by field. It is read at rest and after the events of `EffectFields`, through the read gate, never for a played frame (E-84).

### 6.2 From top to bottom

| Part | Controls | Sends |
|---|---|---|
| **Block** | "Block 2 of 3, frames 25 to 48"; previous and next block; **Split Here**, or **Add Block** one frame after the last; **Remove Block** | `timeline.currentFrame.set`; `fx.block.add {effectId, frame}`; `fx.block.remove {blockId}` |
| **Type** | Six buttons, an icon over a name, the block's one pressed (the "type buttons" of 974); Variant as a list where the type has variants | `fx.block.type.set {blockId, type, variant?}` |
| **Presets** | A heading for each particle type, the block's open and the others closed; its buttons as the other effects' | `fx.preset.apply {presetId, effectId, blockId}`; Save, the menus and the dialogs of note 5 §5.3 |
| **Keyframes** | previous, Add or Remove, next, and the line that says what a change does | `fx.keyframe.add`, `.remove {effectId, frame}` |
| **Motion** | Intensity, Scale (%), Bounciness (%), Min speed, Max speed, East-west, North-south, Front-back | `fx.params.set {effectId, frame, values}` |
| **Particles** | Max objects, Lifetime (frames; -1 reads "unlimited"), Fade, Sprite set, "128 at this frame" | `fx.block.set {blockId, values}` |
| **Region** | Width, Height, Depth, Floor height (particle units) | the same |
| **Time** | First frame, Duration, Start of simulation | the same |
| **Look** | Background: Transparent, Dark sky, Light sky | the same |
| **Seed** | a whole number and **New Seed** | `fx.block.seed.set {blockId, seed?}` |
| | **Reset to Defaults** | `fx.block.defaults.apply {blockId}` |

- **Six type buttons for six types**: the effect decides which (459-462). A change of type loads the new type's defaults; keyframes that go are named by the command's warning on the status line.
- **Ten presets without scrolling** (448-449). The Properties panel is 330 px wide by default: four columns of 72 px, three rows for a type's nine or ten, about 220 px high, four for
  the fifteen that seven of the types have. The presets stand above the values so that block, type and ten presets fit the panel's default height. At 160 px two columns hold ten in five rows, 350 px. The layout check measures both.
  *Ruling G-64 item 2:* the block's own type's heading comes first, the others after it in their order, so its group starts under the type buttons whichever type it is; the columns are at least 52 px (five at 330 px, two at 160), the picture as wide as its column up to 64 px and a name on two lines at most, so that ten stand in two rows, 142 px with the heading, which also fits the Default workspace's Properties at 150 percent (190 px of view).
  *Ruling G-69 item 4:* in a lower window the view is less: 136 px at 150 percent in a window whose view is 640 high (the macOS runner's, 642). A Properties view under 200 px high (a size query on the panel) shows the pictures at most 36 px wide and each name on one line (the whole of it in the button's title), so that ten stand in two rows under their heading there too. The layout check judges every row in a view of 1280 x 640 on both systems.
- Opening another type's heading changes nothing; a preset from it sets the type too (441-443), and its title says so.

### 6.3 Each control's rules

- **Ranges, units, caps** come from `fx.types.get`'s descriptor (C7.3a), so the page and the check cannot disagree. A type's cap is the field's: 50 for fog and cloud. A number typed over the cap is clamped, as 496 and 599 ask, and the field shows what it
  became; every other number out of range is refused with its minimum or maximum, as the page's other fields are.
- **Both**, a slider and a field, for every number of Motion, Particles and Region and for Start of simulation (242). The sliders end at 300 for the intensity, 100 for a speed and 240 for the lifetime; the fields go on to the spec's
  ends. First frame and Duration have the field alone: their slider is the block on the Timeline. The seed has the field alone: 4 billion values are no slider's.
- **Min and Max speed** push each other in the kernel (519), and the page shows both from its answer.
- **Sprite set** lists the sets that fit the type (`fx.spriteSet.list {particleType}`). With drawings attached it is disabled, with the reason "The drawings on the Sprites row are used: 3".
- **The page outside every block** (247-248) shows the nearest block, every control disabled with "Move the current frame into the effect to change it." The block buttons and Previous and Next still work.
- **Disabled, never hidden**: Remove Block with one block ("An effect keeps at least one block"), Split on a block's first frame (`fx.blockStartExists`), Bounciness for a type that does not bounce, all from the kernel's availability where it has the reason.
- **The function editor's button** beside each Motion value is there and disabled: "A block's values run straight from keyframe to keyframe and have no curve to edit." That is SI-275, a question for the user; lines 234-235 ask for the editor (§14).

### 6.4 A slider's drag

As note 5 §5: the press names the effect to the kernel, the moves go to the hold, the release is one command and one undo step. The hold takes a third command, `fx.block.set`, and the press compares the effect's blocks too. A held value that does not change the
simulation (scale does, the background does not) keeps its places. One that does starts it again from its first step: 22 to 72 ms at frame 240. The newest only, and past §3.3's 100 ms the last ready frame stays under the moving slider with the notice line. The release then
shows the released value's own frame.

### 6.5 An unknown type (568-569)

Ruling G-56 item 1 keeps the block in the kernel. The page shows its head with a question mark in a square as its icon, "Unknown type: aurora. It draws nothing; choose a type to use this block.", no type button pressed, the presets' headings all closed, and every value
field disabled with that reason. The Timeline shows the same icon. `fx.block.type.set` and a preset make it a known one; Undo brings it back.

### 6.6 At 160 px and at the default width (ruling G-47 item 11)

Every label whole, above its field when it does not fit beside it; a checkbox beside its label at every width; no text cut or over another. The rows are `EffectFields`' own, which meet this. New to check are the type
buttons (three a line, six from 480 px; *ruling G-64 item 2:* a button is never narrower than its whole name, and a line that cannot hold them wraps), the block's head (its buttons wrap under the line), and the preset headings. Every state joins `--layout-check` at 100 and 150 %, at 160 px and at 330 px: a block with each type, an unknown
type, outside its blocks, attached drawings, a refusal under a field.

### 6.7 The two buttons that make them

`particleNature` and `particleImpact` in the Effect tools, the Timeline's two add menus and their icons (a drop with a flake, a burst) lose their owner. `fx.create` names the types `natureParticles` and `actionParticles` and the rows name the elements `particleNature` and `particleImpact`:
one function maps them (`effectRow.ts`), and the icon test covers both names, because the row's icon is looked up by the element's today and would stay empty.

## 7. Blocks on the Timeline

No new command. The kernel's row answer gets one additive member beside `effect {active, frames, why}`: `blocks: [{blockId, start, end, type}]`, for a particle effect only, at most 1,000. An unknown type has its own text there. And the row's `keyframes` get the
blocks' keyframes, which it does not list today (it reads function curves alone; 04 line 209 asks for them).

| Gesture on the bar | Sends | Rules |
|---|---|---|
| Drag the line between two blocks | `fx.block.set {blockId: the right one, values: {firstFrame}}` | The block before ends where it begins, every other block stays. One frame at least is left to both. The preview moves the line alone |
| Drag the bar's right end | `element.timing.set`, as today | The last block's length (C7.3a's `retimed`) |
| Drag the bar's left end, its body | as today | |
| Right click, **Split Block Here** | `fx.block.add {effectId, frame}` | disabled on a block's first frame, with the kernel's reason |
| Right click, **Remove Block** | `fx.block.remove {effectId, frame}` | disabled for the only block. The block under the pointer, its frames named in the item: "Remove Block (25 to 48)" |

- **Who decides.** The kernel's interpreter (`timing_gesture`) gets one target, `BlockEdge {row, element, block, frame}`. Its zone is the line's column with the end handle's width on either side. A keyframe's symbol and the bar's own ends win over it, the body loses.
  The block is fixed by id at the press, and a release that finds its neighbours changed is refused with the line E-23 has. Its geometry cases go into `timeline-geometry-cases.json`, which both sides read.
- **Drawn:** a line through the bar at each inner start, and the type's icon at the block's left where the block is at least 24 px wide. A block's name is in the tip, which is the kernel's hover answer.
- **Keys:** the two menu items are commands, so they take shortcuts in the keymap; none by default.
- **Keyframes that a shorter block loses** are cropped as C7.3a does, and the warning names their frames on the status line. The same undo step.
- The three-way rows of D-32 take the new edge drag: the window, the headless replay and the direct command.

## 8. The Effect preview panel

The panel `effectPreview` gets its content, at the default size that the catalogue has for it. It computes nothing: each picture is the kernel's `fx.preview` cache, whose pixels are the export's.

| Control (06 §5.2) | Here | States | Sends |
|---|---|---|---|
| Render, with the range | A button **Render** and beside it the range: Current frame, Playback range, From current frame | The range is the remembered one. No project: disabled with its reason | `fx.preview.options.set {defaultRange}` at the choice; `fx.preview.render {}` |
| Stop | The same button while a render runs, whoever started it, with "Frame 12 of 96" and a bar | Pressed once, it says "Stopping" and is disabled until the job has ended | `fx.preview.stop` |
| Size | Quarter (480 x 270), Half (960 x 540), Full (1920 x 1080): the pixels come from the scene's camera | remembered | `fx.preview.options.set {size}` |
| Clear cache | **Clear Cache (12 %)** | 0 %: disabled, "The cache is empty." | `fx.preview.cache.delete` |
| Follow current frame | a checkbox, on by default | remembered | `fx.preview.options.set {followCurrentFrame}` |
| Image area | The picture fitted to the area, never enlarged past its own pixels, over the scene's background | "No preview of frame 12 at this size yet." in its place; "Frame 12" under it | reads |

- **Which frame.** Following: the current frame, also while it plays and scrubs. Not following: the frame it showed when the box was cleared, until a render finishes one; then each frame as it is finished, so a person who watches a range sees it come. The box is the person's at the click (ruling G-67 item 1): the panel follows the value clicked
until a read of the options begun after the command's answer says what the kernel holds, so a picture read in flight at the click, which lands before that
answer, does not take the place of the frame shown.
- **The picture's way.** `fx.preview.frame.get` answers a PNG inline and serves an agent. A PNG of a full frame takes 27 ms and more to write, so the panel reads the cached pixels raw by a host command, `preview_picture {frame, size, opening, generation}`, in note 5's picture form (TTPX). Raw at 128 to 172 MB/s: a quarter 4 ms, a half 12 to 16 ms, a full frame 48 to 65 ms. So a quarter and a half keep up with 24 frames
  a second; at full size playback shows the newest it can and skips the others, never a late one. `fx.preview.frame.get` stays the panel's picture where no host command is there (the browser test document), and an agent's.
- **Reads.** `fx.preview.status.get` and `.options.get` when it mounts and again once subscribed, then at `fx.preview.frameRendered`, `fx.preview.invalidated`, the job's progress, `project.opened` and `project.closed`, through gates. A change that another caller makes (an agent's `options.set`) reaches it by the event that C7.3a sends with the panel's state; if a test finds one that does not, the kernel sends it.
- **An invalidated frame** goes from the area at once and the text takes its place; it is not kept as an old picture. Editing goes on during a render, and the running job renders the rest from the new state (726-730).
- **Project change and engine restart:** the picture, the frame and the percentage go at once (§2), and "Frame 12 of 96" too. A late picture of the project before is dropped by its opening.
- **Playback** (E-84): the image area is one component on the allow-list, "shows the frame". The controls render once when playback starts and once when it stops.
- **Open and close:** Window > Effect Preview runs `fx.preview.open`, the panel's tab closes with `fx.preview.close`. `window.panel.set` still does both.
- **Narrow:** the controls wrap; at 160 px each label stands whole over its control, as §6.6.
- **Low:** the image area has at least 120 px, by scrolling, and never more than the panel's own height, so that once scrolled to, the picture and its caption show whole in a low panel too (ruling G-69 item 4: 83 px at 150 percent in a view 640 high).

The nine bindings and the six `fx.block.*` of §6 end the 15 deferred entries of `M7 C7.3`. Preferences' cache size loses "used from M7 C7.3".

## 9. The other views

| View | Particles |
|---|---|
| Camera view and its floats | live, as above |
| Drawing view | none: one drawing (note 5 §7.1). A sprite's drawing is drawn there as any |
| Top and Side | the effect has no drawing of its own and no mark there, as today |
| Thumbnails, the Exposure Sheet | none |

The effect's ordinary children (465-467) are entries and draw behind the block's draw, in the kernel's order. "Effects in Views" off hides the particles, and the attached sprites stay hidden (583).

## 10. Budgets

The measure is the release build, pinned to each core type, the worse counted (F-39), by `scripts/c72b-window-measure.py` with a new scene: 3,000 snowflakes at 1920 x 1080, 24 frames a second, 10 s.

| Measure | Bound | Known now |
|---|---|---|
| The places' request to its answer in the window, 3,000 places, the state one step away | 8 ms p95 | 2.2 ms of work at the E-cores (§3.2), plus the host's round trip (p95 2 to 11 ms at C0.1, which this must beat or I say so) |
| A played frame shown complete | by its due time for 99 of 100 frames on both core types, none over 2 frames late | to measure |
| The GPU's own time for one block | 2 ms | 0.02 to 0.74 ms for 3,000 places of 12 x 40 to 200 x 200 px; 0.32 ms for 50 fog sprites of 1900 x 1000 px, on the workstation's GPU |
| A redraw with 3,000 particles and every scope nested | 33 ms p95, note 5 §7.6's | 9.1 ms without them |
| The block's first frame after a seek to frame 240 | 100 ms p95 to the shown frame | 22 to 72 ms of steps |
| The main thread for one frame's particles | 1 ms p95 | an upload of 96 KB and one call, 0.1 ms (p95 0.3) |
| A scene without particles | every bound of M4 to C7.2b, unchanged | |

A slow GPU is not this workstation's. 50 screen-filling fog sprites are 95 million pixels with four reads each: at a fortieth of its speed 13 ms, still a frame. A software context goes to §4.6 by its own rule.

## 11. What an agent sees that a person sees

| A person sees | An agent reads or does |
|---|---|
| The particles in the view | `fx.particles.get`, exact numbers; `inspect.screenshot` of the window, or of a headless session, drawn by the final renderer; `render.frame.run` |
| "Being simulated", the job | the jobs an agent lists, waits for and cancels; its own answers wait and are whole (G-31 item 7). `inspect.screenshot` of a window says in its warnings that particles are pending or that the last ready frame is shown |
| The block's head and values | `fx.block.list`, `fx.block.get`, `fx.params.get` with the count |
| The type buttons, presets, every field | the command in the control's tooltip, the same one (the parity gate) |
| The blocks on the bar | `timeline.rows.list`, the same member |
| The Effect preview panel | `fx.preview.status.get`, `.options.get`, `.frame.get` |

The three new host reads (`canvas_particles`, `canvas_sprites`, `preview_picture`) and `effect_page` answer nothing an agent cannot read through the commands named; none is visible to an MCP client (tested, as `canvas_picture` is). The session's count, the notice and the label are in the window's accessibility tree with ids.

## 12. Where the code goes

| Part | Where |
|---|---|
| Kernel: the draw, its kept inputs, the two payloads, the job | `effect_scene.rs`; new `particle_view.rs` (places), `sprite_view.rs` (images) |
| Kernel: the row's blocks and keyframes, the edge | `commands/timeline.rs`, `timing_gesture.rs` |
| Host | `ipc.rs`, four commands and their permissions |
| Window, pure | `canvas/particles.ts` (both decoders, the stores, which frame to show), `canvas/sceneDraws.ts` |
| Window, back ends | `canvas/webgl2Particles.ts`, `canvas/webgpuParticles.ts` |
| Page, Timeline, panel | `effects/ParticleFields.tsx`, `effects/particleModel.ts`; `timeline/draw.ts`; `panels/EffectPreviewPanel.tsx`, `panels/effectPreviewModel.ts` |
| Documents | `docs/canvas-format.md` §25 (form 1.12, TTPP, TTSP) |

`crates/render` and the simulation do not change, except what Q19 decides.

## 13. Tests, and the order of work

| What | How |
|---|---|
| The payloads | a new builder binary `c73b_window` in `check properties`: every place equals `fx.particles.get` in the scene's space through the camera; byte for byte the renderer's stamps; order; a shadow's copy; a mask; R36 and the corpus; each bound at it and one past it; the sweep's arguments |
| Who waits | the held worker of `c72b_window`: 750,000 steps and one more; the job's progress and Cancel; the newest request ends the older; another caller answered within 100 ms |
| The window's store | Vitest with the recording back end: pending, the last ready frame, the 100 ms, a late answer of another frame, of another opening, of another generation; leaving the project with and without measuring (G-49); the image's steps up and down; bytes freed |
| The pixels | §5, with its controls |
| The page, the panel, the Timeline | Vitest for each control, its refusal and its reason; the layout states of §6.6; D-39 rows for each control, OS and MCP forms, in the `effects` share; D-44 flows for the preset dialogs from a block; three-way rows for the edge |
| Playback | `playbackRenders.test.tsx` with the panel and the page shown; the budget run of §10 |
| Reopen and restart | `scripts/c72b-reopen-views.py` with a block: two projects with the same ids and revisions show their own particles |

Order: 1. the draw, the places and their corpus; 2. the images and both back ends, the pixel rows; 3. the waiting states and playback with the budgets; 4. the page; 5. the Timeline; 6. the panel; 7. rows, layout, captures looked at, the OS run, the handoff. Parts 1, 2 and 4 to 6 do
not depend on Q19.

Reviewer tests that name what changes (the search rule): the scene answer's form, the Timeline's rows, the gesture table's zones. They are run before and after each part.

## 14. 06 line by line

| 06 lines | Requirement | C7.3b | Its test |
|---|---|---|---|
| 455-462 | Two effects, their six types, the default type | built | D-39: each tool button makes its effect; `ParticleFields.test`: six buttons, the default pressed |
| 464-467 | Its own content in front of the ordinary children | built | pixel row: a drawing under the effect behind its particles |
| 471-473 | Blocks one after another, the span their union | built | `TimelinePanel.test`: the lines of three blocks |
| 474-477 | Add: split at the frame, append after the last, the two refusals | built | page and menu rows; `c73b_window`: the availability's reasons |
| 478-480 | Remove; the last one stays | built | the same; "An effect keeps at least one block" |
| 481 | The page shows the block under the frame | built | `ParticleFields.test`: the frame crosses a boundary; a D-39 row |
| 482 | A changed duration moves the later blocks | C7.3a; shown | D-39: Duration, then the bar's lines |
| 490-504 | Each of the fifteen settings | built | a Vitest case and a D-39 row for each; the sky by a pixel row |
| 506-507 | Where the region stands; pegs above move it | C7.3a (SI-276); shown | pixel row under a turned and scaled peg; a held peg against the released |
| 511-527 | Eight keyframed values; the two speeds; the direction | built | one case and one row each |
| 216-233, 236 | Keyframes: add, remove, what an edit does | built | the Keyframes rows for a block; the bar's symbols |
| 234-235 | Those values in the function-curve editor | **not built**: SI-275, the user's question; the button is there with its reason | its reason's case |
| 240-246 | Values at the current frame; a slider and a field; one step a drag; typed text | built | note 5's slider tests, for a block |
| 247-248 | Outside every block: the nearest, disabled | built | `ParticleFields.test`; a layout state |
| 534-549 | Each type's look in the view | built | §5 over every preset, both back ends |
| 553-563 | Nine presets a type and their coverage | C7.3a | the grid shows what the kernel lists |
| 448-449 | Presets with pictures, grouped by type, ten without scrolling | built | `--layout-check`: ten buttons inside the panel at its default size |
| 564-566 | The sprite sets | C7.3a; the list on the page | a set chosen on the page changes the view |
| 567 | Every preset has a thumbnail | built | the grid's pictures come, `presetPictures.test` |
| 568-569 | An unknown type: its icon, draws nothing, can be changed | built | page, Timeline and view with a file that has one (G-56 item 1) |
| 573-577 | Attached drawings override the set, each a variant | built | pixel row with three drawings; the disabled list and its reason |
| 578-580 | The shatter rule | built | pixel rows: a set's picture, one drawing, two drawings |
| 581-583 | Sprites with their own colours; never drawn as layers | built | pixel row; a held colour against the released |
| 584 | The SWF line | M10 | - |
| 588-590 | Place, size, depth, turn, opacity | built | `c73b_window`: places against `fx.particles.get` |
| 591-592 | Background first, then back to front, equal depths by birth | built | the order's control in §5; G-56 item 3 |
| 593 | Live in the views | built | §5, §10 |
| 594 | Not selectable one by one | built | a click on a particle selects the effect, OS row |
| 598-602 | The edge cases | C7.3a; what the page does with them built | typed text reverted; 5000 typed for fog shows 50; intensity 0 with a sky |
| 703-704 | Level 1: real time, approximations allowed, the all-effects switch | built | §5, §10; the switch off: no particles |
| 705-706 | Levels 2 and 3 are final renders | C7.3a; M10 | `a_kept_frame_is_the_exports` |
| 710 | A dockable panel with final pictures | built | D-39: open, dock, float, close |
| 714 | Render with its range, remembered; Stop; frame n of m | built | a row for each range; Stop during a long range; the text at two moments |
| 715 | Size with its pixels, quarter by default, remembered | built | the three texts for two camera sizes; a restart |
| 716 | Clear cache with the usage | built | the percentage before and after |
| 717 | Follow | built | on: a scrub and a playback; off: the frame stays |
| 718 | The picture, or that there is none | built | both, and the picture's bytes against the export's |
| 722-723 | The two ranges' ends | C7.3a; shown | "Frame n of m" for a free range and for none |
| 724-725 | The budget, the oldest go | C7.3a; the preference's row | the percentage at a budget of 50 MB |
| 726-728 | An edit drops the frames | C7.3a; shown | the area changes to the text at the event |
| 729-730 | Editing goes on; the rest from the new state | C7.3a; shown | an edit through the window during a range |
| 731 | Each size its own frames | built | a change of size and back |

## 15. Questions and spec issues

**Q19: the opacity of a Colour Transform above a particle effect.** Ruling G-31 item 5 makes a particle that fades one picture: its overlapping fills do not show through. The renderer applies a Colour Transform without flatten to each *fill* of a sprite, so under an
opacity of 50 % a flake's overlaps do show. Line 296 speaks of "each drawable", and a render item of 06 is one particle (1045 with `includeParticles`), not one fill.
*Proposal:* `multAlpha` multiplies the place's opacity, so a particle stays one picture and the view is right with one image for every frame of a fade. The red, green and blue parts stay as they are. `addAlpha` stays with the
fills and is drawn in the view's shader, right wherever a sprite's fills do not overlap half clear; the note's tolerance names that case. It is one line in the kernel; of the 32 goldens it can change `half-clear` and no other; I will name what does.
*Without it:* the sprites' image depends on the opacity too and is made again for each frame of a fade: at most 5 ms for most types, 40 to 90 ms for fog, flames and shatter, which then would not keep up in playback.

No other question. Choices made, for the ruling to change where it disagrees: pictures and not triangles (§4.1); 64 MiB an image and the steps of §4.2; the sharpness at which the final picture takes over; 100 ms and 750,000 steps (§3.3); the job started by the view itself; the `effect_page` read; the preset headings; the sliders' ends; the raw read for the panel.

Spec issues: none new. SI-275 stays open and is why the editor of lines 234-235 is not built for a block; SI-278 is free for G-56 item 1.

## 16. Rulings met from the start

| Ruling | Section |
|---|---|
| G-30 condition 10 (the reserved draw) | §3.1 |
| G-31 items 5, 7, 9 (one picture a particle; never on the document thread; bounds) | §4.1, Q19; §3.3; §3.2, §4.2 |
| G-47 item 1 (a project's identity in every key), G-49 (leaving is not a measuring matter), G-51 (gates, one picture store, a new generation forgets) | §2, §8 |
| G-47 item 4 (the label while the picture is not yet of the held value) | §4.6, §6.4 |
| G-47 item 11 (the page's widths) | §6.6 |
| G-55, G-56, G-57 | C7.3a's fixes. The page's unknown type (§6.5) needs G-56 item 1; the order of equal depths in §3.2 is item 3's; the sets of G-55 will change, so §5 is measured again on them |
| E-84 item 3 (a played frame), F-134 (long work is a job), D-53 (held is released), E-23 (targets fixed at the press) | §8, §6.1; §3.3; §4.2, §5; §7 |
| D-57 (spec A is the user's) | no new command, event or parameter; additive members of two query answers and host reads only |

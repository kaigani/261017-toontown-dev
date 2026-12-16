# M7 design note 3: the render pipeline with effects (C7.2a)

Status: **approved for code in C7.2a by ruling G-10, with nine conditions, amended here before any code** (brief:
"the render pipeline of C7.2 ... needs its note approved before code"; plan §10, ruling G-1). C7.2a builds what this
note fixes; C7.2b's window note (`M7-design-effects-window.md`) builds on §9. Spec issues SI-257 to SI-261 are raised
with it (§12). §14 lists each G-10 condition, the section that meets it and its test; the C7.2a handoff names the
tests again with their results.

## 1. What the spec asks

| Spec | Lines | Requirement |
|---|---|---|
| 06 §6.1 | 737-760 | One compositor builds a render list per frame (world transforms, accumulated colour transform, clip, flatten and blur scopes, particle batches). Every back end reads the same list. The list is readable (`fx.renderList.get`). Each back end supports clip scopes (with an inverted flag), flatten scopes and blur scopes (radial or directional). |
| 06 §6.2 | 762-784 | Hidden elements and elements under parameter elements are not drawn. Effect scopes open when the compositor reaches an effect inside its span and nest inside out; the table of what each effect does. All-effects off skips every scope except the Skeleton, draws masks as drawings, and makes no particles. |
| 06 §2.4 | 116-133 | An effect applies to its whole sub-tree; a child effect is applied first and its result is one child of the parent effect. |
| 06 §2.6 | 161-178 | Outside its span an effect does nothing (parameter-element content is still never drawn). Effect-local frame, looping. |
| 06 §2.9 | 206-214 | The all-effects switch is display state; it never changes final renders; `render_frame` draft honours it. |
| 06 §3.2 | 272-305 | The colour transform formula on straight colour, zero alpha untouched; flatten off per drawable, flatten on per composite; nesting `mult = m2 x m1`, `add = a2 + m2 x a1`, clamped only where a flatten scope makes an image. |
| 06 §3.3 | 307-329 | Clipping: the union of the mask sub-tree's coverage; antialiased with proportional visibility in the final renderer; inverted; empty mask; all-effects off. |
| 06 §3.4 | 331-360 | Drop shadow: a flattened constant-colour silhouette through the shadow transform, then the normal pass unless hidden; the parent colour transform mode. |
| 06 §3.5 | 362-382 | Blur: an intermediate image padded by the radius, a Gaussian-like separable blur on premultiplied colour, or a directional blur of length = radius; the radius in output pixels, scaled with the render size; radius 0 is no blur. |
| 06 §3.6 | 384-410 | Shake: a translation in the children's transform, by the given formula; deterministic. |
| 06 §6.5 | 815-833 | Colour-transform kinds and the evaluation order base -> `x mult + add` -> wash -> fade -> clamp; skipped at zero alpha. |
| 06 §6.6, §6.10 | 835-843, 900-914 | Per back end: the interactive renderer may use hard clip edges, approximate flatten and omit blur; the final-quality renderer is exact and antialiased. |
| 06 §6.7 | 845-863 | Layers (drawing, clip, flatten, blur, containers); at least 16 coverage samples; byte-identical output on the same machine and build; identical across machines is a SHOULD. |
| 06 §6.8 | 865-875 | Hit results match the visible geometry. |
| 06 §8.1 items 7-9, §8.4 | 984-995, 1077 | `render_frame` final = all effects; draft = the interactive view. The render list item shape `{order, elementId, drawingId?, kind, scope?, effectId?, worldMatrix, colourTransform}` with `scopeBegin` and `scopeEnd`. |
| 05 §2.8, §2.9 | 261-283 | Composite back to front by world Z, ties by Timeline order; step 5: "apply effects, project, depth-sort and composite". |

Brief: "One renderer decides the picture": the final renderer is the reference, and a view that draws an effect agrees
with it within a stated, tested tolerance or shows the final renderer's picture with a label.

## 2. What exists (M3, M6)

- `render_list::build` makes a flat list of content entries (drawing, image and annotation elements), each with a world
  matrix, a verdict and a drawing-to-pixel affine, sorted by `composite_order` (tier, world Z with the 1e-6 tie, rank).
- `render_list::items` turns the drawn entries into `tt_render::Item::Layer {transform, items}`; skins are mosaics.
- `tt_render` rasterises `Fill`, `Stroke`, `Layer` and `Mosaic` items with a single-threaded scalar rasteriser into a
  premultiplied RGBA8 pixmap, f32 pipeline. Renders, `describe_frame`, `hit_test` and the contact sheet read the list.
- Effect elements exist in the model (`ElementType::ColourTransform`, `Clipping`, `DropShadow`, ...), with records in
  `entities/effect.rs`; the compositor skips them today.

The M3 to M6 goldens have no effects. Every rule below leaves a scene without effects drawn exactly as today, so those
goldens do not change (a test checks the whole golden set at C7.2a).

## 3. The render list becomes a tree

### 3.1 Nodes

```
Node = Content(Entry)                        // as today: one drawn element
     | Scope { effect, kind, children: [Node], key }
kind = clip { mask: [Node], inverted }       // Clipping
     | flatten { transform: CT }             // Colour Transform with flatten on
     | blur { radius_px, angle: None|Some }  // Blur
     | shadowPass { colour, opacity, matrix } // Drop Shadow's silhouette pass (its normal pass is plain children)
```

- **Non-compositing effects add no node.** A Colour Transform with flatten off pushes `(mult, add)` onto the
  colour-transform context of every entry below it (§5.1). Shake appends its translation to the world matrix of every
  node below it (05 §2.9 step 2 already composes the chain; Shake is one more factor, 06 §6.2 line 768). A Skeleton
  is M6's and unchanged.
- **Compositing effects** (06 §2.2 line 92: Clipping, Blur, Colour Transform with flatten; and the Drop Shadow's
  silhouette, which 06 §3.4 line 353 says is "composited as one flattened image") make a `Scope` node over their
  sub-tree. A Drop Shadow makes `[Scope(shadowPass, children'), children...]`: the silhouette, then the normal pass
  unless *hide elements*. `children'` are the same nodes with the shadow matrix appended to their world matrices.
- **Nesting inside out** (06 §2.4): a scope's children are built first; a child scope is one child of its parent.
- **Outside its span** an effect adds nothing; its children are drawn as if it did not exist, and its parameter
  elements' content is still not drawn (06 §2.6 line 174).
- **Parameter elements.** The mask sub-tree of a Clipping is built as nodes, never drawn as content; a particle
  effect's sprites likewise (C7.3). With the all-effects switch off (draft and the window only), a mask's content is
  drawn as ordinary content at its own place (06 §3.3 line 328).

### 3.2 Order: depth sorting with scopes (SI-257)

05 §2.8 sorts every visible node by world Z; 06 §2.4 makes a compositing effect's sub-tree one child. These meet when
a member of a scope has a Z between two elements outside it: a sort over everything would split the scope's image.

**Proposal (interim, SI-257):**
1. The members of one scope are sorted among themselves with today's rule (`composite_order`: tier, Z with the 1e-6
   tie, rank).
2. A scope is placed among its siblings as one node whose key is the **effect element's own** tier, world Z of its
   origin and Timeline rank. This is how a peg-free group behaves: the effect is the parent row (04: a parent's row is
   above its children), and its origin's Z is where an artist reads its depth.
3. Content not inside any compositing scope is sorted exactly as today. A scene without compositing effects keeps
   today's order bit for bit.

The alternatives are listed in SI-257 for the user: (b) the scope sorts at its members' smallest Z; (c) members keep
their global place and the scope is split (06 §2.4 forbids it for Blur and Flatten, so (c) is not proposed).

### 3.3 Spans, local frames, loops

Each effect is evaluated at its effect-local frame (06 §2.6 line 176) with the M6 evaluator for its animatable
channels. The C7.2a parameter commands own the values; the compositor only reads them.

### 3.4 `fx.renderList.get`

The tree is flattened depth first into spec A's item list (06 §8.4 line 1077): a scope gives `scopeBegin {scope,
effectId}`, its children, `scopeEnd`; the mask of a clip is emitted inside the clip scope first, its items with
`kind` of their content and a member `role: "mask"`. `colourTransform` is the entry's accumulated `(mult, add)`;
`worldMatrix` is the entry's world matrix (shake and shadow matrix included). `order` counts from 0, back to front.
`quality: "draft"` gives the list the window draws: with the all-effects switch off, no scope opens and masks are
content (06 §2.9). The extra member `role` is an addition to spec A's shape: listed for the user (SI-261).

## 4. The final renderer: offscreen layers in `tt_render`

### 4.1 New item

```rust
Item::Scope { kind: ScopeKind, bounds: [i32; 4], items: Vec<Item> }
enum ScopeKind {
    Clip { mask: Vec<Item>, inverted: bool },
    Flatten { transform: ColourTransform },     // CT = mult[4], add[4]
    Blur { radius_px: f64, angle_deg: Option<f64> },
    Silhouette { colour: [u8; 3], opacity: u8 },
}
```

This replaces the plan's list (§3.1: `Clip`, `Group`, `ColourTransform`, `Blur`, `DropShadow`). A colour
transform without flatten needs no layer, because it is applied to paints (§5). A drop shadow is a `Silhouette` scope
followed by its children. A flatten scope is the plan's `Group`.

`bounds` is the scope's pixel box (`[x0, y0, x1, y1]`, integers) intersected with the frame grown by the scope's
reach (the blur's reach, §4.4; nothing for the others), computed by the compositor from its members' pixel boxes. Each scope is
rendered as follows, all in one thread, in a fixed order:

1. A child render context of the size of `bounds` draws `items` (translated by `-x0, -y0`) into a transparent
   premultiplied RGBA8 pixmap, with the same rasteriser settings as the frame (so antialiasing is the frame's: 16+
   samples, 06 §6.7).
2. The pixmap is processed by the scope's operation (§4.2 to §4.5), in this crate's own code: integer or f32 scalar
   arithmetic in a fixed order, no threads, no platform intrinsics, so the output is the same on every machine.
3. The result is composited into the enclosing context **as a premultiplied image at an integer offset with nearest
   sampling**: each pixel lands on one pixel, so the composite is the rasteriser's own source-over and adds no
   resampling.

A scope with an empty `bounds` draws nothing and costs nothing.

**Why a scope is this crate's own pass and not the rasteriser's own layer** (G-10 condition 8). `Item::Mosaic` uses the
rasteriser's layer with a clip path and a copy blend. That layer offers a clip path, an opacity, a blend mode and a
mask image, but it records its commands and draws them at the flush, so a layer's pixels cannot be read between its
push and its pop. Flatten (a clamp on straight colour), blur and the silhouette all need those pixels. A clip could use
the layer, but a clip under a flatten or a blur would then be drawn by a different path from the same clip alone. So all
four kinds use this one pass, with one byte bound and arithmetic this crate fixes.

**The integer-offset step** (G-10 condition 3). Step 1 relies on the rasteriser giving the same pixels for content drawn
at an integer offset as for the same content drawn in place. C7.2a tests that directly before any scope uses it
(`c72_render::an_integer_offset_draws_the_same_pixels`). It covers a fill, a stroke, a linear and a radial gradient, a
texture and a mosaic, each at offsets (0, 0), (1, 0), (0, 1), (-37, 53) and (4,095, -2,048), compared pixel by pixel
with the direct render. **Result:** this note records the result as an amendment before the C7.2a handoff: identical,
or the largest difference in levels and the paints and pixels where it occurs. If a paint is not identical, its scope
content gets the sub-pixel-free form that is (the paint's transform composed with the offset before the paint is
made). If no form is identical, the difference goes to the orchestrator before any golden is cut.

### 4.2 Clip

The mask items are drawn after the content into an **8-bit alpha buffer** of the same bounds, one byte a pixel
(G-10 condition 4). Each mask item writes its coverage times its paint's alpha, and a bitmap or texture paint writes its
sampled alpha. A scope inside the mask, such as a blurred mask (a feathered clip), holds its own RGBA pixmap like any
scope and is counted the same way. Its alpha is then composited into the buffer. The content's every channel is
multiplied by the mask's alpha `m / 255` (inverted: `(255 - m) / 255`), rounded half up. The buffer is freed when the
multiply is done. Partial mask coverage gives proportional
visibility (06 §3.3 line 325). An empty mask (no mask element, or no coverage at the frame) is all zero: the clipped
content is invisible, or fully visible when inverted (line 327). Nested clips multiply.

### 4.3 Flatten (Colour Transform with flatten on)

Per pixel of the composite, on straight colour (06 §3.2 line 291):
- alpha `A = 0`: unchanged (line 293);
- else `c = C x 255 / A` per colour channel, then `c' = clamp(c x mult + add, 0, 255)` for R, G, B and
  `A' = clamp(A x multA + addA, 0, 255)`, and the result is premultiplied again, each step rounded half up;
- `add` is in the 0-255 scale as spec A stores it; `mult` has three decimals.
The clamp here is the "clamping applied ... where a flatten scope forces an intermediate image" of line 302.

### 4.4 Blur

- **Radial (SI-259):** three successive box passes in x then in y on premultiplied colour, whose sizes give a Gaussian
  of standard deviation `sigma = radius_px / 3`, so the visible reach is about the radius (06 §3.5 "Gaussian-like
  separable"). Box widths come from the standard three-box fit; a fractional width weights its two end taps by the
  fraction, so an animated radius changes the picture smoothly rather than in steps. Accumulation is in u32 with one
  rounding per pass. The cost per pixel does not depend on the radius.
- **Motion:** a one-dimensional box of length `radius_px` along `angle` (0 = east, counter-clockwise, in output pixels
  with y down, so the direction is `(cos a, -sin a)` with `tt_anim::num`): each output pixel is the mean of samples at
  unit steps along the line, bilinear between pixels, with the end samples weighted by the fraction. Samples outside the
  bounds are transparent.
- `radius_px` is the stored radius times `render width / scene output width` (06 §3.5 line 378). Zero: the scope draws
  its content unprocessed (no intermediate image).
- **Padding is the kernel's real reach, not the radius** (G-10 condition 1). A radial blur's bounds grow on each side
  by the sum of its three passes' half-widths, the fractional end taps included, rounded up. That sum is how far one
  pixel's colour can travel, so the blurred image reaches alpha 0 inside its bounds on every side and nothing is cut.
  The three-box fit's reach is not exactly the radius, so the padding can be larger than 06 line 374's "padded by the
  radius" (SI-259 says so). A motion blur grows by its own reach along each axis: `ceil(radius_px x |cos a|) + 1` in x
  and `ceil(radius_px x |sin a|) + 1` in y, on both sides; the 1 covers the bilinear taps. The grown box is then
  intersected with the frame grown by the same reach, so content just outside the frame bleeds in as it should.
- Test: `c72_render::a_blurred_square_fades_to_zero_inside_its_bounds`. An opaque square is blurred at radius 4.5 and
  100, and by a motion blur at 0, 30 and 90 degrees. The outermost row and column of the scope's pixmap on every side
  have alpha exactly 0. One pixel nearer the content has alpha above 0, so the padding is not oversized either. A
  control with the padding set to `ceil(radius_px)` fails.

### 4.5 Silhouette (the Drop Shadow's pass)

Every pixel's colour becomes the shadow colour premultiplied by the pixel's alpha times `opacity / 100`: the source
alpha shape is kept and overlaps do not accumulate, because the pass is one composite (06 §3.4 line 353).

### 4.6 Bounds (F-127)

| Size | Bound | Refusal |
|---|---|---|
| Nesting of scopes | 32 deep | `limit.exceeded` `{limit: "effectNesting", max: 32, actual}` from the compositor, before any pixel |
| Offscreen bytes held at once in one render: each open scope's RGBA pixmap, 4 bytes a pixel, plus a clip's 8-bit mask, 1 byte a pixel, while it is applied. A pixmap is freed when it is composited. The frame's own pixmap is not counted. | 805,306,368 bytes (768 MiB; G-10 condition 4) | `limit.exceeded` `{limit: "offscreenBytes", max, held, next, effectId}`, as the held-texture bound (design note 1 §6.1) |
| Blur radius, the parameter | 0 to 100 of the scene's output pixels (06 §3.5) | the parameter commands' `fx.valueAboveMaximum` |
| Blur radius, the kernel: the parameter at the picture's scale | 51,200 of the picture's pixels (`scope::MAX_KERNEL_RADIUS`) | `limit.exceeded` `{limit: "blurRadiusPixels", max, actual, effectId}` before any pixel |
| Work | the existing render work budget, 200,000,000 units of 1,024 pixel operations: each scope's image once for its operation and once for its compositing, a clip twice, a blur in all directions six passes, a blur along a line one for each of its samples at the picture's scale (`scope::work`) | `limit.exceeded` as today |

Each bound is tested at the bound and one past it, with a test hook that lowers the byte bound (the C7.1a pattern),
so the tests stay small.

**The kernel's bound is not the parameter's** (ruling G-29 item 1). 06 line 53 scales a radius with the picture, "so the
look is size-independent". The first build scaled it and then cut it to 100 of the picture's own pixels, so a radius of
100 rendered at twice the size was the blur of 50, with no word. Now:
- The kernel takes 100 times the largest scale a render can ask for. The widest picture is 8,192 pixels and the narrowest
  camera 16, so that is 512 times, 51,200 pixels. A view can pass it only by zooming into a picture of the narrowest
  cameras. One pixel past it is refused by name; a blur is never drawn with less.
- **The sums fit 32 bits there.** A box pass at 51,200 has 17,066 whole pixels on each side, so its weight is 8,738,304 +
  2 x end and its largest sum, rounding included, 2,232,702,080 of 4,294,967,295. A blur along a line weighs each sample
  4,096 up to about 4,090 pixels long, and less beyond, so that 255 times the weights' sum fits; at the product's usual
  sizes the weights are what they were, and no golden changes.
- **The work is charged at the scaled length.** A box pass costs the same at every radius. A blur along a line costs its
  samples at every pixel, and a frame past the budget is refused, as one with too much geometry is.
- In practice the byte bound below is met first: an image grows by the blur's reach on each side.
- **Test:** `c72_effects` `goldens::the_largest_blur_looks_the_same_at_every_size`. One scene with a radius of 100, in all
  directions and along a line, at half, once and twice its size: each picture agrees with the next one reduced by two
  within 2 of 255 in every channel, along a line within 6 (its samples are read between pixels, which softens across the
  line by a part of a pixel at any size). The control is what the cut drew, and it must differ by more than four times that. Beside it,
  `scope::tests::the_sums_fit_at_the_widest_blur`, `a_blur_is_bounded_at_the_bound_and_one_past` and
  `the_work_of_scopes_counts_their_passes`.

**The offscreen bound** (G-10 condition 4) is a bound, not an allocation: bytes are counted as pixmaps open and
close, and nothing is reserved. A full-frame scope at 8,192 x 8,192 (10 line 339's largest camera) holds 256 MiB and
its mask 64 MiB. So two nested full-frame scopes and a mask (576 MiB) fit, and so do three nested full-frame scopes
with no mask open (768 MiB, at the bound). A render or an export that would pass the bound is refused with the code
and the `effectId` of the scope whose pixmap or mask would pass it. It never returns a picture without the effect. By
the arithmetic, the deepest nesting of full-frame scopes that fits is:

| Frame | One pixmap | Deepest full-frame nesting (no clip open) | With the innermost a clip |
|---|---|---|---|
| 1920 x 1080 | 7.9 MiB | 32 (the nesting bound) | 32 |
| 3840 x 2160 | 31.6 MiB | 24 | 24 |
| 8,192 x 8,192 | 256 MiB | 3 | 2 |

The C7.2a handoff gives the same table measured by
`c72_render::the_deepest_full_frame_nesting_fits_and_one_more_is_refused`, which runs at each frame size with the real
bound.
- M11 item: render in bands of rows, pixel-identical to the whole frame, to lift the bound (merge note).

### 4.7 As built (C7.2a step 1; `crates/render/src/scope.rs`, tests in `crates/render/tests/c72_render.rs`)

Where the code settles or differs from §4.1 to §4.6; the rest is as written there.

- **The integer-offset result** (G-10 condition 3): identical, 0 pixels, for all seven paints and shapes at all five
  offsets. No paint needed another form.
- **The tree is its own type.** `scope::Node` is either plain items or a scope, and a frame with effects is a list of
  nodes (`render_nodes`). §4.1 made the scope an `Item`. As an item it could have stood inside a layer or a mosaic, whose
  space is not the frame's, and every walk of a drawing's items would have needed an arm for a case it never meets.
  `render`, for a scene without effects, draws in one pass as before.
- **Compositing.** What was drawn so far and the scope's image go onto the target together, then the image is freed and
  the next content starts a new pass over the target. So a picture with scopes is rounded to 8 bits once for each scope,
  and scopes beside one another do not add up in the byte count.
- **A clip draws its mask first**, in an RGBA image that is reduced to alpha and freed before the content's image opens.
  The count is then 5 bytes a pixel for an open clip, as the table of §4.6 has it.
- **Flatten keeps a straight colour's fraction** until it is premultiplied again (§4.3 rounded each step). Only stored
  values are rounded, which is closer to the formula; the identity gives back every pixel exactly.
- **The motion blur is centred on the pixel:** half its length each way. Its taps are merged into whole-number weights by
  pixel offset. It reads one image while it writes another, so it counts a second image while it is applied. A length of
  1 or less covers only the pixel itself, so it is no blur.
- **The padding** is `Kernel::reach`, computed from the kernel's own weights, so it is exact (condition 1). §4.4's
  motion-blur formula was larger than needed. §4.4's test asked for alpha 0 in the outermost row and above 0 one row in;
  in 8 bits a kernel's last taps can round to 0 over several rows, so that test would judge the rounding. The test now
  proves what the condition is for: the reach equals the support of the three passes combined, a larger box gives the
  same picture, and every pixel past the reach is clear. For some radii the kernel goes further than the radius rounded
  up, so padding by the radius would cut it (the control).

### 4.8 As built (C7.2a, the compositor and the commands; `render_tree.rs`, `render_list.rs`, `fx*.rs`)

**The tree (§3)**
- A frame's list holds the tree (`draws`), and beside it each element once, in the drawn order (`entries`). Hit tests and
  `describe_frame` read the entries; the renderer draws the tree. One walk makes both, so they cannot disagree.
- **A Colour Transform without flatten above a compositing scope** (§5.1 said "up to the nearest scope"):
  - It passes through a Clip to the clip's content. The mask does not get it: a mask's shape is not a colour.
  - Over a Blur or a shadow's pass it wraps that scope in a flatten with the same transform. The blurred image is the
    drawable the transform reaches, and transforming its members first would give another picture.
  - Over a Flatten it is combined with that flatten's own transform (the nesting formula), so one image is made.
- **A Blur at radius 0 and a Flatten with the identity keep their scope.** An animated radius that passes 0 then does
  not change the depth order or the rounding of its members for one frame. The picture may differ from the one without
  the effect by the one 8-bit rounding a scope costs (§4.7; at most 1 level, `c72a_compositor`).
- **A shadow's place (SI-257).** The silhouette's key is the smallest tier and the smallest Z of its members, just behind
  the lowest of their ranks, so it is behind every element that casts it.
- **An element composition** (`render_frame {composition: element}`, `only`): the effects above a listed element apply to
  it. A mask element outside the list is skipped, so the clip keeps what the listed masks cover.

**The list for agents (§3.4)**
- `fx.renderList.get` gives a scope's rows the effect's id as `elementId`, with `scope` and `effectId`. A mask's rows
  have `role: "mask"` (SI-261).
- A row does not repeat an effect's own values (a clip's inversion, a blur's radius and angle, a shadow's colour):
  `fx.params.get` with the row's `effectId` and the frame answers them.
- `includeParticles: true` is refused with `command.notImplemented`, owner M7 C7.3.

**Colours (§5.2, SI-260)**
- A gradient is exact for every fragment, clear ends included: the builder inserts the stops at which a channel crosses
  its bound, and a stop of alpha 0 beside an additive alpha is split into the clear stop and the first colour that is
  not clear. SI-260's difference is left only for texels, between a clear texel and one that is not.
- Transformed texels are kept for the render that made them and counted in its held-texture bound. A render past the
  bound is refused with `limit.exceeded`. Nothing is evicted, because nothing is kept between renders: an animated
  transform cannot fill a cache that lasts one frame. This meets G-10 condition 6 in another way than §5.2 planned.

**Keyframes (06 §2.10 lines 218 to 220; rulings G-35 item 2, G-36; `fx_keyframes.rs`)**
- An effect's keyframe holds a value of every animatable parameter. One place keeps it so: `ChannelEdit::stage`, which
  every command that changes a curve goes through (`fx.*`, presets, `anim.function.*`, `anim.key.*`,
  `anim.channel.*`, the keys of `edit.delete`, `.cut` and `.paste`), and the end of `doc.object.patch` for a patched
  key. The Function editor's drags and key commands are these commands.
- **A frame a command brings** (an added key, a whole animation, a paste, a preset) is completed: each other parameter
  gets a key there with the value its curve has. The new key goes on as its segment does on a held or a straight one
  and splits a spline, so the curve is what it was at every frame. On an eased segment it has the curve's value at its
  own frame and starts a segment of the kind new keys get, as `anim.function.key.add` does; the values between change.
  A whole parameter's completed key is rounded, at most half a level from its curve.
- **A key moved in time** takes the keyframe along, with each parameter's own value and easing; onto another keyframe it
  is refused with `anim.keyExists`. **A key removed** takes the keyframe. Nothing is completed in either case, so no
  curve is bent by it.
- A value and an easing stay the function's own.
- A parameter given one value for its whole length, while the others have keyframes, has that value in each of them.
- A project whose curves were keyed apart (written before this rule) is brought together by the first change of them.
- Each is one undo step. `anim.changed` names every function changed, and so does the answer: a command that was told
  which functions to change names the others in `alsoChanged`.

**Shadow and hit tests (§6, §7)**
- `fx.shadowDegenerate {effectId}` is in `result.warnings` of the render and a warning of `fx.renderList.get`'s answer. No
  silhouette is drawn; the elements are.
- An element whose colour transforms leave it an opacity of 0 is missed as a whole; any other by the alpha at the
  point (§7).

**The 8-bit worst case (§10, G-10 condition 5).** Against the same formula in f64: an alpha multiplier of 4 differs by at
most 3.44 levels, and no pixel of 256 by more than 4. An *added* alpha is the worse case, since a nearly clear pixel
keeps few bits of its colour: added 64 differs by up to 64.5 levels on 7 of 256 pixels, and added 255 by up to 255
levels on 21 of 256, all at the clear end of a soft edge. Ruling G-24 accepts it as a known limit. The 16-bit
intermediate that would remove it is on the M11 list.

**The deepest nesting of full-frame scopes (§4.6, measured)** equals the table of §4.6: 32 at 1920 x 1080, 24 at
3840 x 2160 and 3 at 8,192 x 8,192; with the innermost a clip 32, 24 and 2.

**Goldens (§10).** Twenty pictures of 480 x 270 and their index (`crates/executor/tests/golden/c72/`), drawn through
the render command from the sample project (`c72_effects`, module `c72a_goldens`). They are compared byte for byte on
Windows and on macOS, in debug (`check properties`) and in release (`c33 render release`). `raster determinism` runs the
scopes themselves against committed hashes (`c72_render`). Each is drawn twice, and no two may be alike, so a
golden that shows nothing of its effect fails; the one exception allowed is radius 0 beside the plain picture.
A nested project is saved, reopened by another engine and drawn again to the same bytes.

### 4.9 Output pixels and the event of a step (ruling G-40)

**Output pixels** are the picture's. `inspect.coordinates.convert`, `anim.projection.get` and the screen part of
`anim.evaluate` read one camera (`render_tree::output_camera`: the evaluator's, displaced by the Shakes above it) and
stand an element where the Shakes above it have it (`shift_above`). A point given to `anim.projection.get` is one of the
scene's and is not displaced. The world part, the bounds, the camera's values, the paths, the handles and the camera's
furniture are the evaluator's, without a Shake. Tests: `c72a_output_pixels`.

**One `anim.changed` a step.** When the executor accepts a step it compares the curves and the constants of every
existing element the step changed, before and after it (`run.rs`, `anim_common::animation_events`), and merges what it
finds with what the commands announced. So no command can write a curve or a constant in silence, whichever path it
takes. The constants are named as the commands that own them name them: `transform`, `options`, `params`, `camera`,
`bone.rest`, `bone.influence`, `skeleton`, `loop`; a parameter that takes or loses its curve is named by the curve. A
curve's event names the frames its changed keys reach; with a constant, or with a bar that changed, every frame is meant
and no frames are named. An undo and a redo replay the step's event. What each writer does is listed in
`reviews/M7-C7.1b-C7.2a-closure.md`. Tests: `c72a_change_events`, and the example sweep in `c12_kernel_state`, which fails
for any command whose example changes a curve or a constant without its name in the event.

## 5. Colour transform without flatten, per drawable (06 §3.2, §6.5)

### 5.1 The context

Every entry carries the combined `(mult, add)` of the non-flattening Colour Transforms above it up to the nearest
flatten, clip, blur or silhouette scope (06 §3.2 line 301: no clamp between them). A flatten scope's own transform
applies to its image (§4.3) and is not passed into it. Identity is `mult = 1, add = 0`; an entry with identity draws
exactly as today.

**What a transform without flatten does on its way down** (`render_tree::tint`; ruling G-29 item 2). 06 lines 120 to 124
apply a child effect to its own sub-tree first, and make its result "a single child of the parent effect". So a transform
goes on through what stays a set of drawables and stops at what has become one picture:

| Below the transform | What it does there | Why |
|---|---|---|
| A drawing | joins the drawing's own transform, `t after own` | each drawable is transformed (06 line 296) |
| A clip | goes on to what the clip holds; the mask is left alone | a clip cuts and makes no new picture; a mask's colour is never seen |
| A flattening transform | joins that transform, `t after own`, on the flatten's image | the image is the one child; §4.3 |
| A blur or a shadow | its whole picture is transformed as one, by a flatten scope of the transform's own effect around it | the blurred image, or the shadow with its content, is the one child (the shadow's parent mode, §5.3, says which pass is in it) |
| A drawing its shadow's parent mode keeps from it | nothing | §5.3 |

**What is clamped, and when** (06 lines 301 to 303). A clamp to 0 to 255 happens only where a picture is stored in 8 bits:
- transforms without a flatten between them are combined first, `mult = m2 m1`, `add = a2 + m2 a1`, and the combined one
  is applied and clamped once, at the drawable's paint;
- a transform **without** flatten above one **with** it: the content is drawn into the flatten's image, where it is clamped
  as any picture is. Then the two transforms are combined and applied to that image in one step, clamped once, at the
  end. There is no clamp between the two, because nothing is stored between them: an inner result above 255 that the
  outer one halves comes back into range and keeps its difference;
- a transform **with** flatten above one without it: the inner one is applied and clamped at each drawable, because the
  outer one's image stores the result, and the outer one is clamped a second time on that image;
- a transform without flatten above a blur or a shadow: the inner effect's image is stored and clamped, then the transform
  is applied to it and clamped.


### 5.2 Applied to each paint

The context is applied to the paint the builder makes, per fragment colour as 06 §6.5 orders it:
- **Solid:** the colour is transformed once (the formula of §4.3 on one straight colour; alpha 0 unchanged).
- **Gradients (SI-260):** the stops are transformed, and where a transformed channel crosses 0 or 255 between two stops
  a stop is inserted at the crossing, so the clamped piecewise-linear result is the per-fragment result exactly. The
  zero-alpha rule is applied at the stops: a stop of alpha 0 stays alpha 0, and fragments between it and an opaque stop
  are interpolated, where per fragment they would take the additive alpha. The difference is bounded to the band whose
  interpolated alpha is below `addA`, and SI-260 asks the user whether that is acceptable.
- **Textures and bitmaps:** the texels are transformed once per (image, transform) pair and kept in the texture cache
  with the held-texture bound of design note 1 §6.1. Sampling then interpolates transformed texels, which differs from
  transforming sampled colour only where the clamp is reached between two texels (SI-260). An animated transform makes
  a new entry every frame, so entries are evicted oldest first when the bound is reached (G-10 condition 6). Test:
  `c72_render::an_animated_transform_keeps_the_texel_cache_within_its_bound`. With the bound lowered by the test hook,
  100 frames of an animated transform over one texture never hold more than the bound, the evictions are oldest first,
  and every frame's pixels equal those of a run with an unlimited bound.
- **Wash, fade** (light table, onion skin) are window-only (06 §6.10: overlays are never drawn in final renders) and stay
  in the window's draw.

### 5.3 The Drop Shadow's parent mode (SI-258)

`parentColourTransformMode` decides which of the two passes inherits the context of §5.1: `drawingsOnly` the normal
pass, `shadowOnly` the silhouette, `drawingsAndShadow` both. A parent Colour Transform **with flatten** transforms the
flatten image whole, after both passes are in it; the mode cannot apply there. Proposal (SI-258): the mode is ignored
under a flattening parent, and `fx.params.get` reports `parentColourTransformModeApplies: false` there.

## 6. Shake and the shadow transform

- Shake's displacement `d(t)` (06 §3.6 line 401) is computed with `tt_anim::num::sin_deg` (never std trigonometry),
  in fields, per enabled axis, and appended as a translation in the effect's local space. `fx.shake.displacement.get`
  reads the same function. `z` changes depth and so the perspective scale, as 05 §2.6 does for any Z.
- A camera under a Shake is moved by it, through pegs, as a drawing is (ruling G-35 item 1). One function,
  `render_tree::picture_camera`, gives the camera a picture is drawn through: the evaluator's, displaced by the active
  Shakes above it, `z` included. Renders, the contact sheet, the render list, hit tests, the conversions to and from a
  picture's spaces and the Camera view's chain take it from there; a blur's radius is in pixels of the output size
  (§4.4) and needs no camera. With the effects switch off, drafts and the views have no displacement.
  - Between an element's own spaces and the picture's (`inspect.coordinates.convert`, the Camera view's pointer), the
    element too stands where the picture shows it. A scene point stays the evaluator's, because a command that takes
    scene points writes the document, which no effect moves.
  - What the camera's and the pegs' handles, paths and read-backs show is undisplaced: where they stand.
- The shadow transform is an affine in effect-local space (fields); the compositor appends it to each member's world
  matrix for the silhouette pass. A singular transform (zero determinant) draws no silhouette and adds the warning
  `fx.shadowDegenerate` (proposed code; SI-261 lists it).

## 7. Hit testing (06 §6.8)

Hit results match the visible picture:
- A clipped element is hit only where the mask's coverage at the point is above zero (inverted: below full). The test
  reads the mask's coverage from the same mask items, rasterised for the one pixel.
- A silhouette is not pickable (the shadow manipulator is a window handle, C7.2b).
- Blur does not change what is hit: the unblurred geometry decides (a blurred edge has no edge to click).
- Shake: the displaced geometry is hit, as drawn.
- A colour transform whose result has alpha 0 at the point makes that point miss, as a transparent bitmap pixel does
  (line 873; ruling G-35 item 3). The alpha is the one at the point: of the object's own paint (a solid, a gradient
  between its stops, the texel of a texture or a bitmap under the point, as for a transparent bitmap pixel: the
  picture's smoothing can show a trace up to half a texel beside it) under the transforms without a flatten, and of the one
  flattened picture of the pixel under a transform with it, so two thin squares over each other are hit where they are
  seen together. An object whose paint was clear before any transform is hit as without effects.
- With the all-effects switch off (the window), the draft list decides.

## 8. Draft, final and the all-effects switch

| Reader | List | Effects |
|---|---|---|
| `render_frame` final, export, rendered previews, effect preview | final | all, always |
| `render_frame` draft (headless) | draft | the switch honoured; the final rasteriser draws it (today's `render.draftAsFinal` warning stays) |
| The window's views | draft (scene answer) | the switch honoured; §9 |
| `hit_test`, `describe_frame` | the list of the request's quality, final by default | as the list |

## 9. The window's draw against the final renderer (per back end; C7.2b builds it)

| Scope | WebGL2 and WebGPU draw | Tolerance against the final renderer, tested by rows on both back ends |
|---|---|---|
| Colour transform, flatten off | the paint's colours transformed in the shader by the same formula | M4's drawing tolerance, unchanged (the paint is the same; only its colours differ) |
| Shake | the kernel's world matrix | M4's drawing tolerance |
| Clip | an offscreen mask texture, sampled per fragment (antialiased) | M4's drawing tolerance plus 1/255 per channel |
| Flatten | an offscreen render target, then the §4.3 formula in a fragment shader | M4's drawing tolerance plus 2/255 per channel (8-bit round trips) |
| Silhouette | an offscreen render target, recoloured | as Flatten |
| Blur | the same three-box (or motion) passes in shaders on an offscreen target | 2/255 per channel, or the final renderer's picture of the scope with the label "Blur shown from the final render" where a back end cannot hold the target. The label is drawn in the view itself, at the scope, not only on the status line (G-10 condition 9). |

These tolerances are approved in principle (G-10 condition 9); C7.2b's rows prove them on both back ends. The scene
answer carries the scopes and each entry's context in a new form (documented by C7.2b in `docs/canvas-format.md`). A row that compares pictures judges filled shapes, strokes and translucent areas, with a
control case that must fail (F-135, F-138).

## 10. Determinism (06 §6.7)

- The rasteriser path is unchanged (scalar, single-threaded). The new passes are scalar Rust in a fixed order; the only
  trigonometry is `tt_anim::num`'s. No hash-map order: scopes and contexts are built in tree order.
- Goldens (`raster determinism` job, both systems): one frame per scope kind (clip, inverted clip with a translucent
  mask, flatten with alpha 0.5 over overlapping children, flatten off over the same children, radial blur at radius 0,
  4.5 and 100, motion blur at 30 degrees, drop shadow in each parent mode, shake at a keyframe and three frames later)
  and one with every scope nested. Each judges fills, strokes and translucent areas, and a control case fails. Same bytes
  on a second run and after a restart; across systems within the M3 rule.
- Goldens added by G-10 condition 7:
  - a clip whose mask is under a blur (a feathered clip);
  - a clip partly outside the frame;
  - a blur at the frame's edge, with content just outside the frame bleeding in;
  - a scope with empty bounds, which draws nothing and equals the frame without it;
  - nesting at 32, which renders, and at 33, which is refused with `effectNesting` and no picture.
- **The 8-bit worst case** (G-10 condition 5). Intermediates are premultiplied RGBA8, and the identity round trip is
  exact. One golden takes what should be the worst case: a flatten with an alpha multiplier of 4 over an antialiased
  edge and a soft gradient. At an edge pixel of premultiplied alpha `A`, the straight colour is known to `255 / A`.
  After `x 4` the error shows at four times the alpha, so the expected error is about 2 levels a channel. The golden
  reports the largest step between neighbouring pixels along the gradient and the edge, against an f64 reference of
  the same formula. If the step bands visibly, I tell the orchestrator before the C7.2a handoff.
- Golden update rule: as plan §8.3 (a changed golden is named in the handoff with its changed-pixel count).

## 11. Budgets (measured in C7.2a before they are stated)

The plan's §6 put the effect render times in this note. They can only be measured once the passes exist, so C7.2a adds
them to this note as an amendment, with their receipts, before the C7.2a handoff.

Measured on a release build pinned to the performance and to the efficiency cores (`scripts/pinned-receipt.ps1`), the
worse compared: the sample scene at 1920 x 1080 with each scope alone and all nested, and a radius-100 radial and
motion blur over the full frame. The three-box blur costs about 24 additions per channel per pixel whatever the radius
(about 200 million at 1920 x 1080); the motion blur up to `radius` samples per pixel. If a single frame with effects
passes 100 ms on the plan's largest fixture, I measure it and tell you at once (F-134), as with SI-256.

**Amendment (C7.2a, measured).** Receipts: `reviews/evidence/M7-C7.2a/c72-budgets-pcores.json` and `-ecores.json` (`crates/executor/examples/c72_budgets.rs`, release
build, 15 samples a case, medians). The whole of `render.frame.run` is timed: the list, the geometry, the pixels and the PNG
file. Every scope covers the whole frame, so these are the worst cases of the size. The efficiency cores were the worse in every
case, and their figures are given.

| The frame | 1920 x 1080 | added | 3840 x 2160 | added |
|---|---|---|---|---|
| plain | 62 ms |  | 227 ms |  |
| clip | 81 ms | +19 ms | 305 ms | +78 ms |
| colour, no flatten | 61 ms | +-1 ms | 229 ms | +2 ms |
| flatten | 98 ms | +36 ms | 376 ms | +148 ms |
| drop shadow | 73 ms | +12 ms | 272 ms | +45 ms |
| blur, all directions, radius 100 | 198 ms | +137 ms | 788 ms | +561 ms |
| blur along 30 degrees, radius 100 | 590 ms | +528 ms | 4283 ms | +4056 ms |
| every effect nested | 428 ms | +367 ms | 1717 ms | +1490 ms |

No bound is stated for `render.frame.run` itself before Q15 is answered (it renders on the document thread). The view's own
budgets are the effects window note's §7.6.

## 12. Spec issues raised with this note (`plan/spec-issues.md`)

| SI | Subject | Interim |
|---|---|---|
| SI-257 | Depth sorting (05 §2.8) against compositing scopes (06 §2.4) | §3.2: members sorted inside; the scope at the effect element's tier, Z and rank |
| SI-258 | The Drop Shadow's parent mode under a flattening Colour Transform | §5.3: ignored there, reported by `fx.params.get` |
| SI-259 | "Gaussian-like" blur: the kernel, sigma and the motion blur's sampling | §4.4: three boxes, sigma = radius / 3; motion box with fractional ends; padding by the kernel's real reach, which can be larger than 06 line 374's "padded by the radius" (G-10) |
| SI-260 | Per-drawable colour transform of gradients and textures, and the zero-alpha rule between stops or texels | §5.2: transformed stops with clamp crossings; texels transformed once |
| SI-261 | Additions to spec A's shapes: `role: "mask"` in `fx.renderList.get` items; the warning `fx.shadowDegenerate`; `parentColourTransformModeApplies` | as §3.4, §5.3, §6 |

G-10 condition 9 accepts the interims as written. SI-257's alternatives go to the user as listed.

## 13. Tests (C7.2a; at most four builder binaries, ruling G-8)

- `c72_render` (`check properties`): each scope's operation against hand-worked pixels (a 4 x 4 premultiplied patch
  through clip, inverted clip, flatten, silhouette, box and motion blur); the composite at an integer offset equals
  drawing the content directly when the operation is identity; the bounds at and one past each limit; nesting.
- **A scope's box is conservative** (G-10 condition 2): `c72_effects`,
  `c72a_compositor::a_scope_around_a_golden_draws_it_unchanged`. The
  content of every M3 to M6 golden scene is wrapped in a clip with a full-frame opaque mask, and separately in a
  flatten with the identity transform. Each must equal the direct render within 1 level at every pixel. Fixtures added
  for the box's edge cases: wide strokes with round caps and mitre joins, a textured pencil line, a rotated bitmap, a
  deformed skin, and content partly outside the frame. A control that computes the box from the geometry without the
  stroke's reach fails.
- `c72_effects`, module `c72a_compositor` (planned as a binary of its own, `c72_compositor`; one binary holds the
  compositor, the parameters, the commands and the goldens, ruling G-8): the render tree for every effect kind, spans and loops, parameter elements never drawn, the
  all-effects switch on draft only, SI-257's order (a member deeper than an outside element), the colour-transform
  nesting formula, the parent modes; `fx.renderList.get` against hand-written lists; hit tests through clips and
  shakes; a scene without effects gives today's list and today's bytes for every M3 to M6 golden.
- The goldens of §10 (§4.8 says where they run), and `c72_argument_sweep` for every C7.2 command.

## 14. Ruling G-10: each condition, where it is met, its test

| Condition | Section | Test (C7.2a; named again in its handoff with the result) |
|---|---|---|
| 1. Blur padding by the kernel's real reach | §4.4, §4.7, SI-259 | `c72_render::a_blurs_reach_is_its_kernels` |
| 2. A scope's box is conservative | §13 | `c72_effects`: `c72a_compositor::a_scope_around_a_golden_draws_it_unchanged` |
| 3. The same pixels at an integer offset | §4.1 | `c72_render::an_integer_offset_draws_the_same_pixels`; identical (§4.7) |
| 4. 8-bit masks, pixmaps freed when composited, a 768 MiB bound, refused with the effect named | §4.2, §4.6 | `c72_render::the_deepest_full_frame_nesting_fits_and_one_more_is_refused`, and the bound at and one past it with the lowered bound |
| 5. The 8-bit worst case | §10, §4.8 | `c72_render::the_eight_bit_worst_case_is_within_its_stated_step` (f64 reference), and the golden `colour-added-alpha`; accepted by ruling G-24 |
| 6. The transformed-texel cache under an animated transform | §5.2, §4.8 | met differently: texels live for one render, inside its held-texture bound; `c72_render::an_animated_transform_keeps_the_texel_cache_within_its_bound` |
| 7. Five more goldens | §10, §4.8 | `c72a_goldens::effect_goldens_match_byte_for_byte`; nesting at 32 and 33: `c72a_compositor::scopes_nest_to_their_bound`; empty bounds: `c72a_goldens::an_empty_scope_changes_nothing` |
| 8. Why a scope is this crate's own pass | §4.1 | — |
| 9. Interims accepted; window tolerances for C7.2b; the fallback label in the view | §9, §12 | C7.2b's rows |

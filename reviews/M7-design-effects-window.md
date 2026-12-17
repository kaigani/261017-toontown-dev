# M7 design note 5: effects in the window (C7.2b)

Status: **approved for C7.2b code by ruling G-30, with ten conditions, amended here before any code.** It builds on the render
pipeline note (`M7-design-render-pipeline.md` §9, approved in principle by G-10 condition 9) and on the C7.2a kernel. §12
lists each G-30 condition, the section that meets it and its test.

## 1. What the spec asks, and where it goes

| 06 (or other) lines | Requirement | Here |
|---|---|---|
| 141-142 (§2.5); 01 lines 363, 466 | Create an effect from the menu, an effects palette, the Timeline's add control, and the Exposure Sheet's context menu (Drop Shadow at least) | §3 |
| 148-151 (§2.5) | In drawing mode, a warning that does not block | §3 |
| 180-193 (§2.7) | Effect rows: a type icon, dimmed when inactive; bar, keyframes, loops | §4 |
| 195-204 (§2.8); 04 line 202 | Parameter-element rows shown or hidden; children attached by dropping rows | §4 |
| 206-215 (§2.9) | The all-effects switch | §3, §7 |
| 216-237 (§2.10) | Add and remove a keyframe at the current frame; the curves in the function editor | §5.2 |
| 238-252 (§2.11) | A page for each effect type, values at the current frame, a slider and a field for each number, one step per drag | §5 |
| 350-355 (§3.4) | The shadow's handles in the Camera view; Reset Position | §6 |
| 412-450 (§3.7) | Presets as one-click buttons with pictures; save, rename, delete, import, export | §5.3 |
| 835-843, 900-914 (§6.6, §6.10) | What an interactive view may approximate | §7 |
| 877-899 (§6.9) | Renderer options in Preferences | §5.4 |

Particles (their page, their live picture) and the Effect preview panel are C7.3b's. Their buttons and entries name it.

## 2. State

| State | Owner | The window |
|---|---|---|
| An effect's values, keyframes, timing, slots | the document | reads `fx.get`, `fx.params.get` at the current frame; no copy that an agent's command would not change |
| Presets | the preset library (C7.2a) | `fx.preset.list`, read again at `fx.preset.changed` |
| The all-effects switch, the renderer options, parameter rows shown | the kernel (preference or view state) | the kernel's `checked` and `params` facts |
| **A drag's value before its release** | the kernel, beside the session's other transient state: `fx_preview {effectId, frame, values}`, one at a time | a host command, as the colour editor's substitution is. It is in no undo step, in no file, and no MCP client can see or set it (tested) |

**Why the preview is in the kernel.** One compositor decides what an effect does to a frame: a clip's or a shadow's place in
the order, a flatten's image, a shake's depth. The kernel keeps the **command the release would send** (`fx.params.set` or
`fx.dropShadow.transform.set`, no other), and the view asks for its scene answer as it does after a commit: the command runs as a dry run
and the answer is read from the document it would leave, as a bone's drag preview is (design note 13 §11). So the held
picture is the released one by construction, at the same frame, a keyframe made by the release included.

*Amended when built:* the approved text replaced the effect's values where the compositor reads them. The dry run needs no second way
to write a value, and it refuses what the release would be refused for, at once.

No document change tells the view of a held value, so the page tells it: each time the kernel has taken, refused or dropped one, the
window's Camera views ask for their scene again (`effects/heldEffect.ts`).

**Who reads it** (G-30 condition 1, amended by G-47 item 2). Two requests of the window: its own scene answer (`canvas_scene`, the Camera view) and
its fallback picture (`canvas_picture`, §7.4). No other reads the hold: `fx.params.get` with its `derived`,
`fx.renderList.get`, `render.frame.run`, `inspect.hitTest`, `fx.hitTest.run`, `inspect.frame.describe`, and `inspect.screenshot` of a headless
session, whose virtual view is the committed document. With a window attached, `inspect.screenshot` is a picture of that window (11 line
627): it shows what the person sees, a held value included, and the command's description says so. A list made
in a dry run is never kept (`render_list::shared` keeps lists of the committed document only), so none reaches a reader
without the hold. The answer carries the document's own revision.

**What clears it** (G-30 condition 2): the commit's own step; a refusal; Escape; the drag's surface going; a change of the
same effect by anyone; undo and redo; a change of the current frame or the current scene; the effect's deletion; the
project's close. It names its frame and scene, and a list of another frame or scene does not take it. After a change by
someone else the release is compared with what the press saw, and refused with a visible line when it differs (the
gesture rule, E-23).

*The kernel compares, not the window* (ruling G-46 item 1). A slider's press asks `fx_preview {effectId, frame, press: true}` and gets a number.
The kernel keeps, under that number, the effect as it was found: its values, animation, frames and what the scene gestures compare, without
revisions, so a change and its undo are no change. That stays when the hold is cleared, until the release or the next press. The release
is the ordinary command with the number beside it, host data as the colour editor's session is: no parameter, and no MCP client can name
one. In the release's own call the kernel refuses (`gesture.targetChanged`) an effect that differs from the press's, another current
frame, or a press it no longer knows, and changes nothing. A later move makes no new comparison point, and another effect's change refuses nothing.
A slider held by a key follows the same rule. The window sends press, values and release in their order, one at a time (`HeldEffect`), and
compares nothing itself.

## 3. Creating effects

**The Effect tools palette** (`effectTools`; live, owner text removed). Its buttons are commands, not modes:
- six creation buttons, with the type's icon and name: Colour Transform, Clipping, Drop Shadow, Blur, Shake and, disabled
  with the owner `M7 C7.3`, the two particle types. A Skeleton stays in the Bone tools (M6);
- Effects in Views (a toggle); Parameter Rows, the parameter rows of the current effect (a toggle, 06 §2.8).

**What a creation button sends:** `fx.create {type}`. One effect, the kernel's default name and timing, at the kernel's
default place. It parents no selected element (06 line 133). The new effect becomes the current element and the
Properties panel comes to its page, as a click on a node does (F-138 item 2).

**Every route of a person does that** (ruling G-47 item 10), in one place: `effectMade` in `shell/makeActions.tsx`'s `run`, after any command that made an effect. Where
the Properties panel stands in a window of its own, the host hands the page on (`properties_page`). An agent's `fx.create` moves no panel.

**Other places** send `element.create {type}`, which can also say above which row (`above`; `fx.create` has no such
parameter) and makes the same effect: Element menu › Add Effect ›, the Timeline's Add and row menu, the Exposure Sheet's column
header menu and the menu of its empty grid (Drop Shadow; the kernel's default place in both).
*The Timeline's Add* (ruling G-47 item 5; 04 line 226, 06 line 137) opens a list of every element type, the particle types disabled with their owner until
C7.3b. Beside it stand quick-adds for a drawing, a peg, a parent peg and an effect; the last opens the list of effect types. "New Elements…" keeps its count and name form (`element.create`) and lists
the effect types already.

**In drawing mode** the answer's `fx.notVisibleInDrawingMode` is shown on the status line with how to switch, and the
button's tooltip says it before: both say that it shows in Staging Mode only and where to switch (View › Staging Mode; ruling G-47 item 7). No message box.

## 4. The Timeline

Built by M5 and kept: the bar with its drag, stretch and loops; keyframe marks; parameter-element rows by the kernel's
row list; dropping a row onto an effect. C7.2b adds:
- **an icon for each effect type**, dimmed when the effect does nothing at the current frame: the effect or its parameter
  element hidden, outside its span, or the all-effects switch off. Its title says which. The kernel's row gives the fact, as an
  additional member of an effect's row in `timeline.rows.list` (ruling G-43): `effect {active, frames, why}`. `active` and `why` are those of
  the answer's current frame; `frames` are the frames it acts at, or none, so the window follows the playhead without another read
  and works nothing out itself. A parameter element counts whether or not its row is listed. The rows are read again when the
  switch changes (`anim.display.changed`);
- **dropping onto a parameter element's row, or between its rows,** sends `fx.paramElement.add`; dragging a row out of one onto a row
  that can be a parent, or directly above the effect, sends `fx.paramElement.remove`. Elsewhere `element.parent.set` places it,
  as for every row. Over a mask that does not take the row (a sound) the pointer shows the no-drop sign, and a release
  there says the kernel's reason;
- **the row menu of an effect** that has parameters to animate (Colour Transform, Blur, Shake): Add Keyframe, Remove Keyframe (at the
  current frame, each disabled with its reason), and the function editor. The cell menu's two keyframe items do the same at
  the clicked frame. They are `fx.keyframe.add` and `.remove`, as the page's button;
- **a keyframe mark of an effect** is one glyph of its own, a cross, since it holds every parameter together (06 line 222). It is
  told apart from a peg's by shape, not colour alone. Until now `timeline.rows.list` left an effect's keyframes out
  (SI-273). Dragging one moves every parameter (`anim.key.move`).

**One row for each parameter value, with scrub, is not built** (§11, Q13).

## 5. Properties

### 5.1 An effect's page

The Element page shows the current effect's fields after Name, Start and Duration. Ranges, units, defaults and which
parameter can be animated come from `fx.types.get`, so a field and the kernel's check cannot disagree.

| Type | Fields |
|---|---|
| Colour Transform | Multiply R, G, B, Alpha; Add R, G, B, Alpha; Flatten |
| Clipping | Inverted; what stands in its mask (names, read only) |
| Drop Shadow | Colour (the shared chooser, without alpha: 06 ignores it); Opacity; Hide Elements; Parent colour transform, with a line where it does not apply (SI-258); Offset X, Y; Scale X, Y; Skew; Reset Position |
| Blur | All directions; Radius; Angle, disabled with its reason while the blur is in all directions |
| Shake | Axis; Wave Time; Half-life; Amplitude |
| All that loop | Loops |

- **The width** (G-30 condition 9). Every row is: the label, the slider, the field, the function editor's control, in one line at
  the panel's default width, 340 pixels. The eight of a Colour Transform are two groups, Multiply and Add, of four rows
  each, Red, Green, Blue and Alpha, so a label is one word and the slider keeps at least 120 pixels. A narrower panel puts the slider
  on a line of its own; nothing is cut and nothing scrolls sideways.
- **At 160 pixels** (rulings G-45 item 2 and G-47 item 11), on every page of the Properties panel: a label is whole. It stands above its field when it
  does not fit beside it, and a box to tick stands beside its words at every width. The layout check judges each page, docked and 160 wide, at
  100 and 150 %: "no label is cut by the control beside it", "a box stands beside its words", nothing reaches sideways out of the page. Each rule has a planted defect that it
  must find.
- **A slider's ends** (G-47 item 12): the thumb reaches both ends of its track. A range control has none of a text field's padding.
- **A slider's move** (G-30 condition 8): the newest value only. One preview is on its way at a time and the next one sent is
  the last move's. Escape during the drag gives the thumb and the view the committed value back and sends nothing.
- **A number** is a slider and the shared numeric field. The field commits on Enter or on leaving it, as everywhere. The
  slider previews while it moves and commits once at the release; a slider moved by keys commits when the key is
  released. A field whose bounds are far apart for a slider (Wave Time and Half-life, to 999) has a slider to 60 and the
  field to the bound.
- **The shadow's numbers** (ruling G-46 item 3): Offset X and Y, Scale X and Y and Skew are sliders too. A move holds `fx.dropShadow.transform.set` through
  `fx_preview`, as a handle's drag does, and the release is one commit under the rule of §2. The sliders reach -12 to 12 fields, -4 to 4 without
  resting on 0, and -80 to 80 degrees; the fields keep their own bounds.
- **Refused values**: the shared numeric field (D-61) goes back to the kernel's value and says the allowed least and most under
  it. A slide that came to nothing says why under its row as well as on the status line, because a panel in a window of its
  own has none.
- **Outside the effect's span** the page shows the nearest frame's values and says which frame they are from. An edit goes there
  (06 line 248).
- **During playback** the page reads nothing for a frame; it reads once when playback stops (E-84 item 3). It joins the allow-list
  of `playbackRenders.test.tsx` with that reason. The preset grid below the fields does not change with the frame and does not render for it.
  *Found by that test:* every surface that shows commands rendered again when any other surface's answers changed, because they share one map of
  answers. A surface now renders for its own references only (`shell/useAvailability.ts`), and the keyframe button asks for the frame its values
  are of, so a played frame asks the kernel nothing.

### 5.2 Keyframes and the function editor

- One button shows whether the current frame has a keyframe and adds or removes it; outside the span it is disabled with the reason.
  Next to it, the previous and the next keyframe of the effect (`timeline.currentFrame.set` to a frame of `fx.get`).
- Each animatable parameter has the function editor's control beside it: `anim.functionEditor.open {nodeId, channel}`, the
  parameter's name being the channel, then the panel is shown. The editor's channel list names an effect's parameters by the page's
  labels.
- An edit at a frame without a keyframe follows the kernel's `keyMode: auto`. The page says beforehand which of the three it will
  do, beside the button: "no keyframes", "at a keyframe", "adds a keyframe".

### 5.3 Presets

Below the fields, for the types that have them: a grid of buttons, picture over name, built-in presets first. The pictures
are `fx.preset.get {includeThumbnail: true}`, read for the buttons in view only. *Amended* (ruling G-51 item 1): a preset has no revision in
the list, so the pictures and what makes them stale are one store of the window (`effects/presetPictures.ts`). It hears `fx.preset.changed` as
long as the window lives, also while no grid is shown; a change drops the preset's picture, and the answer to an older question is not written.
- A click sends `fx.preset.apply`, one step.
- **Save as Preset…** asks for a name, prefilled and selected (R1B's rule). A name that is taken asks Replace, Keep Both or Cancel, Cancel the
  default (D-49).
- A preset's context menu: Apply, Rename…, Export…, Delete…. The last asks, Cancel the default. For a built-in preset
  Rename and Delete are disabled with the reason. *Why Rename was not at first* (ruling G-47 item 8): the menu's reference has no name yet, since the dialog asks for it,
  and the kernel judged a reference that is not complete by its static checks alone. Its precheck runs too now, and a refusal counts when it is about
  a parameter that the reference gives (design note `M4-design-availability.md`).
- The grid's menu: Import…, Export All of Mine….

### 5.4 Renderer options

Preferences › Display has the seven interactive options already (`display.*`, one state with `fx.renderer.options`, SI-265). C7.2b adds a
group "Final pictures": High quality textures; Texture cache size, with the recommended size from
`fx.renderer.capabilities.get` and the hint of 06 line 893; Effect preview cache. An option that is kept but drives nothing yet says
which milestone uses it. An option that needs a restart says so in its line. `overlayBuffering` (06 line 890) starts to
work here: off, a frame draws the picture again instead of reusing it under the overlay (SI-265 gives it to C7.2b).

## 6. The shadow's handles (Camera view)

**When:** the current element is a Drop Shadow, the all-effects switch is on, the frame is in its span, and the Transform tool is
active. The kernel gives the furniture in the scene answer, as it gives the transform box.

**What:** the shadow's box in the effect's own space, drawn as a quadrilateral around the silhouette:

| Handle | Drag |
|---|---|
| inside | moves the shadow |
| a corner | scales about the opposite corner |
| the middle of a side | scales along one axis, about the opposite side |
| a round handle beyond the top side, and one beyond the right side | skews along that side |

- **Constrain** keeps a move or a skew on one axis, and a corner's scale on one factor for both. Escape or a secondary click
  cancels; nothing is sent.
- *The secondary click* (ruling G-46 item 5). While the first button is down a browser tells a second one as a move whose `buttons` hold both, not as a
  press, and the menu event comes after it. The Camera, Top and Side views now have one rule for whatever a scene tool holds:
  the secondary press cancels it as Escape does, no menu opens, and the first button's release sends nothing. For each gesture:

  | Held | What the spec names as its cancel | Before | Now |
  |---|---|---|---|
  | a shadow's handle | Escape or a secondary click (06 line 349) | the drag went on; its release committed | cancelled |
  | the transform box and the other scene tools | Escape (05 line 399) | the same | cancelled |
  | the bone tools, the motion points | no secondary click named | the same | cancelled, by the same rule |
  | a drawing tool's stroke, a pan, a zoom | nothing | the stroke or pan goes on, no menu | unchanged |
- The release sends one `fx.dropShadow.transform.set {effectId, matrix}`.
- **A click inside the box** (G-30 condition 4) is a press and release that `gesture::is_click_path` calls a click. It picks what is under
  it, as a click inside the transform box does: M4's rule, "a click picks content, also inside the selection's box"
  (`scene_gesture.rs`, the pick at a press). A silhouette is not pickable, so the click reaches the element or the empty
  scene behind it.
- **The drag is one map in the effect's own space, in fields** (G-30 condition 3). The box is the silhouette's bounds in that
  space, drawn at the depth of the effect's origin, and the pointer is read at that depth. Children at different depths have
  different pixel scales, so one map in pixels would be right for one of them only. The answer gives each copy its own plane
  (§7.2), and the window makes each copy's pixel map from the new matrix and that plane. No trip to the kernel is needed while the
  pointer moves. The three-way test compares the plan, the matrix and the pixels with the command's; a pixel test holds two
  children at clearly different Z, held against released, and its control, one shared map, must fail.
- A map that would flatten the shadow to a line stops at a scale of 0.01, and the status line says so.

## 7. The effects' picture in the views

### 7.1 Which views

| View | Effects |
|---|---|
| Camera view and its floats | all, as below |
| Drawing view | none: it shows one drawing with its light table (06 line 127) |
| Top and Side | a shake's displacement, which is part of an element's place; nothing else, because elements are edge-on |
| Thumbnails | none: a drawing, not a composition |

### 7.2 The scene answer, form 1.11

Today's `entries` stay: each element once, so selection, hit tests, outlines and older readers do not change. The new member `draws` is the
picture's tree, back to front:

```
draw  = { entry, copy?, colour? }                           an entry; `colour`: {mult[4], add[4]};
                                                            `copy`: [{effectId, plane}] for a shadow's copy, inner to outer
      | { scope: "clip", effectId, inverted, mask: [draw], draws: [draw] }
      | { scope: "flatten", effectId, colour, draws }
      | { scope: "blur", effectId, radius, angle?, draws }   radius in output pixels
      | { scope: "shadowPass", effectId, matrix, rgb, opacity, draws }
      | { particles: { effectId, blockId, stamp }, colour? }  reserved for C7.3b
```

*Added when built:* `effectOnly` on an entry (it only shapes a clip or casts a shadow, so a hit test, the selection and a reader without
`draws` leave it out), and `drawsLimit` (`effectNesting` or `draws`) in place of `draws` when the picture passes a bound below: the view then
goes to §7.4. `docs/canvas-format.md` §24 is the exact form.

- **A shadow's copy** is drawn through `plane x matrix x plane^-1` after the entry's own matrix, for each shadow around it.
  `matrix` is the shadow's transform in fields, and `plane` maps the effect's own space to output pixels at that element's
  depth.
- **Particles** (G-30 condition 10): the last form is fixed now and has the meaning it will have, one block's batch at its place
  in the order. C7.2b's kernel never sends it, and its reader skips it as it skips a drawing that is not resident.

- Absent when the scene has no effect acting: the window draws `entries` as today, at today's cost, and a scene without effects keeps
  every M4 to M6 view picture.
- The kernel writes it from the same `RenderList` the renderer draws, pruned the same way. With effects off it has no scope
  and the masks are content.
- **"Current on top"** (02 §10.5) moves the outermost part that holds the current drawing to the end, whole: a drawing in a
  clip comes forward with its clip. The kernel does it, in this answer and in its own capture (`inspect.screenshot` without a window),
  which had left the switch out until now, so the two agree.
- **Validation:** an entry index in range, every entry not faded out used at least once or declared hidden, matrices finite with a
  non-zero determinant, `mult` in 0 to 1 and `add` in -255 to 255, radius 0 to 100, nesting at most 32, at most 65,536
  draws; a copy names only shadows around it. A refused answer keeps the last picture (§11.5 of the format). Each bound is
  tested at it and one past it. Corpus files for each scope.
- A skin in a shadow is the same deformed payload through the copy's map. No second payload is asked for.

### 7.3 Drawing it (both back ends)

`layers.ts` walks the tree and calls the back end with `push(scope)` and `pop()`; one recording implementation tests the order.
- **Targets.** A scope draws into an RGBA8 premultiplied target of the view's size, taken from a pool. A blur's target is larger on each
  side by the kernel's reach, so what stands just outside the view bleeds in. *As built:* inside a scope every drawing goes through the
  views' group target first, which has the samples and the stencil, and then into the scope's image. The images have one size
  for a frame, the widest scope's, or the size they have already while that is large enough, at most twice the pixels and under the bound
  of §7.4: a slider on a blur's radius asks for another size at every few moves (§7.6). They go when no scope was drawn for 120 redraws.
- **Colour** of a drawable: in the fragment shader, `× mult + add` on the straight colour after the gradient or the texture, nothing
  at zero alpha, then the display's own fade (06 line 828's order).
- **Clip:** the mask's target, its alpha multiplied into the content's. **Flatten:** the pipeline note's §4.3 formula. **shadowPass:** colour replaced,
  alpha times opacity.
- **Blur:** the kernel's own weights (`Kernel`), given to the shader as a table, so the view and the renderer use one
  kernel. In all directions: six passes of at most 64 reads each. A wider kernel is run on the image reduced by two as often as needed, with the
  reduction's own spread taken off the kernel. Along a line: the merged taps of the kernel, reduced the same way.
- **The display's fade** of unselected elements and the selection's outlines keep their place: the fade on each drawable, the
  outlines after the tree.

**Tolerance,** against the final renderer, each channel, both back ends:

| Part | Judged | Measured, at worst | Bound |
|---|---|---|---|
| No effect | inside shapes: a view's edges are not smoothed by default (06 line 884) | 2 | 2 |
| Colour without flatten, shake, clip | inside shapes | 2 | 3 |
| Flatten, shadow | inside shapes | 3 | 4 |
| Every effect nested | inside shapes | 4 | 4 |
| Blur, antialiasing off, as the view is by default | every pixel, against the final renderer's kernel on the view's own shapes | 4.4 below a radius of 2 device pixels, 2.7 from there on (4.1 for radius 1.0 to 1.5) | 6 below 2 pixels, 4 from there on |
| Blur, antialiasing on | against the final picture: the table below | | |

Levels of 255, the worst channel of the worst pixel, 228 rows: both back ends, the frame 640, 960 and 2,560 device pixels wide
(`scripts/c72b-effect-views.py`). The controls, the same view judged against no effect or half the radius, are 50 to 220 where the edges
take part, and 8 at the least (a radius of a third of a pixel).

A blur against the final picture, every pixel, edges included, the worse back end (a radius is in device pixels):

| Radius | All directions, antialiasing on | off | Along a line, antialiasing on | off |
|---|---|---|---|---|
| 0.3 to 1.5 | 98 | 186 | | |
| 2.7 to 4 | 23 | 43 | 35 | 71 |
| 10 to 15 | 7 | 18 | 15 | 35 |
| 33 to 50 | 3 | 8 | 6 | 16 |
| 133 | 2 | 3 | 3 | 5 |
| **Bound, antialiasing on** | from 8: 9, from 14: 7, from 30: 4 | | from 8: 18, from 14: 14, from 30: 8, from 100: 5 | |

**Why a blur needs its figures by radius** (G-30 condition 6). A view places a shape's edge on a whole pixel with antialiasing off, and on
a quarter of one with it on. The final renderer places it exactly. A blur spreads that error over about its radius, so it falls as the radius grows,
and along a line it stays at the edges that lie in the line's direction. *Amended when measured:* half a pixel
at the edge of a 50 pixel blur is still 3 levels, and where several edges lie near each other they add up (8). So the target of 2
is not met by any radius under 133 against the final picture. The blur itself meets it nearly everywhere: run by the script on the view's own
shapes, the renderer's kernel gives the view's picture within 2.7. The error is the edges', as it is without a blur, and turning interactive antialiasing on
removes most of it.

A line narrower than a device pixel may cover no pixel's centre. A view without antialiasing then lacks it, as since M4, and its blur too.

**Gradient stops** of different opacity were blended straight by the views and by the colour editor, and premultiplied by the final
renderer, up to 31 levels apart inside a shape. The first pixel row found it (SI-271). Both follow the renderer now.

### 7.4 When a view cannot draw it

The view then shows **the final renderer's picture**: the kernel draws this view's list at the view's size, as `inspect.screenshot`
does (with the held preview, §2). The canvas puts its overlays over it. A label is **in the view**, at its lower edge:
"Effects shown from the final render", and the reason. The picture is asked for when the view rests, off the document thread, the
newest request only. During playback and **during a gesture on the canvas** the last one stays, and the label says "not updated while it plays" or "not
updated while you drag". **A value held on the page** (a slider, a shadow's field) is no such gesture: the picture is asked for with the held
value, the newest only, as §2 says. While the picture shown is not yet of the value held, the label says "updating" (ruling G-47 item 4).

It is the whole view's picture and not one scope's, because a scope stands between others in depth, and a picture laid over
the canvas would be in the wrong order. G-30 confirms this reading of G-10 condition 9.

**When it starts and when it ends** (G-30 condition 5):

| Cause | Context | Starts | Ends |
|---|---|---|---|
| Memory: the targets this answer needs at this view size pass 256 MiB, or the device refuses one | any | before the frame is drawn: the need is computed from the answer and the size | with the first answer or size whose need fits. The same scene and size always give the same verdict |
| Speed | a **software** context only, told by its own report when the canvas is made | after three redraws in a row over 100 ms, of a picture with a scope | when the scene shown has no scope, or the view's size changes. Then it counts from zero. It does not end because a later frame was fast, so it cannot go back and forth |

A hardware context is never measured for this: a busy machine makes it slow, not different. Both edges of both rows are tested
through the hooks that lower the byte bound and name the context software.

**As built** (`canvas/effectFallback.ts` holds the states, pure; `CanvasView.tsx` asks and shows):

- *The device refuses.* The images are made before the frame that needs them (`Renderer.scopesFit`). On WebGL2 the answer is
  there at once; on WebGPU it comes a moment later, and the canvas keeps the frame it has until then. A refused need is
  remembered: that much or more is not asked of the device again, less is. So the same scene and size still give one verdict.
- *Software* is the browser's own report: a WebGL2 context asked for with `failIfMajorPerformanceCaveat` is refused, or the WebGPU
  adapter says it is the fallback one. No name of a driver is read. Where neither report exists the context counts as hardware.
- *A slow redraw* is timed to the end of the device's work, and only in a software context that draws a scope.
- *Until the first picture is here* the view keeps its own last draw when that still is the scene (speed), else it shows the scene without its effects,
  and the label says that the final render is being made.
- *The picture follows a pan and a zoom* through the mapping it was made under, so it stays under the overlays; the label says
  "updating". Of another scene, project or engine it is dropped at once, the one that is being made too (the engine's: ruling G-51 item 3).
- *While a value is held on the page* the label says "updating" from the move itself, before the kernel has taken the value and the scene answer with it is here
  (`EFFECT_HOLDING_EVENT`, `effectFallback.test.ts`).
- *While a colour is being chosen* in the colour editor (its value is in this window only) the picture counts as during a drag.
- *What is asked again:* the picture's content alone counts (the revision, the frame, the tree, the entries, the mapping, the size): a
  selection asks for nothing. A view that changes while a picture is being made asks anew after 150 ms of rest, and the kernel
  ends the older request (`canvas.stale`).
- *The window's test hook* is `--canvas-effect-bytes <n>`, the bound in place of 256 MiB.

Measured with `scripts/c72b-effect-views.py --fallback` on both back ends: 228 views (every case of §7.3 at 640,
960 and 2,560 px, antialiasing off and on), 180 of them the final renderer's picture: **0 or 1 level from the file that
`render.frame.run` writes, at every pixel above the label**, and every control fails (a blur of 1 px against half of it
differs by 6). The bound is 2; it was 6 at the first run, which let that control through. A blur scope of radius 0
still draws through an image, so it shows the picture too.

**If the final renderer refuses the picture too** (`limit.exceeded`), the view draws the scene without its effects, the masks left out, and the label
says "Effects not shown" with the refusal's line. An empty picture, or one of an earlier revision without its label, is never shown.

### 7.5 Working on an element that stands under an effect (G-30 condition 7)

| Work in the Camera view | While the button is down | At the release |
|---|---|---|
| Drawing a stroke or a shape under a Colour Transform, a Clipping, a Blur or a Flatten | The line is drawn in its element's place, through the same colour, clip and blur. Where a mask hides it, a thin line on the overlay shows where the pen is | The thin line goes. The shape stays in its place until the frame that has the commit, and that frame replaces it |
| Painting a fill | Nothing until the click is done, as today | The frame that has the commit, through the effects |
| Moving, scaling, turning an element or a peg | The moved entries through the drag's map, in their scopes; a mask's elements too, so the clip moves with them; a shadow's copies follow through their planes | The same picture, then the commit's frame |
| Selecting and moving a part of a drawing | The part and the rest, both inside the entry's scopes | The same |
| Dragging a shadow's handle, a slider | §6, §5.1 | The same |

- **The rule at the release** is E-84's and F-138's: what is held stays until a frame draws the scene at the commit's revision, both change in one frame, and the held picture is
  compared with the released one on pixels. A held stroke keeps its existing difference, the smoothing at the release.
- **The cost:** a held line under an effect makes every move a redraw of the picture and not only of the overlay (06's overlay buffering). The
  budget below for a frame that redraws is the bound for it. An element under no effect keeps today's path.
- In the fallback of §7.4 the line is drawn over the picture, unaffected, and the label says so.
- *As built.* A drawing tool's ink (brush, pencil, polyline, rectangle, ellipse, line, close gap) is `FrameInput.held`: both back ends draw it
  after the current drawing at each place the tree has that drawing, shadow copies and masks included, through the same colour, copy and
  scopes (`layers.ts`, `currentUnder` and the walk's `held`). An eraser's path, a cutter's and a marquee show a way, not ink, and stay on
  the overlay. *Amended:* the thin line is drawn along the whole way, not only where a mask hides it, when the drawing stands in a clip,
  is itself a mask, or is made wholly clear by a colour: the window does not read back which pixels a mask hides.
  Held ink covers each sample once, by the stencil that skins use, so a half-clear colour does not darken where its triangles overlap. An
  element the picture does not show itself (a mask's, one that only casts a shadow) keeps its box and handles while it is selected.
- *The ink's width* (ruling G-52 item 1) has one place, `gestureOverlay`: the pen's size in the drawing's units through the map that the points have.
  Under a map that scales unevenly (a peg of 1.5 by 0.6) the held line is wider across one direction than the other, as the released one is.
  The Camera view reads that map (`draw.viewMapping.get`) again at each scene answer, also one whose picture is the one shown: the current
  element can change between two that have nothing drawn, and only its map differs then.
- *The first stroke* (ruling G-46 item 2). A current drawing that has nothing to draw yet (new, empty at this frame, or not exposed) keeps its place
  in the tree: a stand, `{current: true, copy?, colour?}` without an `entry`, in its scopes, also inside a mask. Held ink goes there, and nothing else
  draws for it. It is sent only when an effect acts on the scene and the current drawing has no entry, so every other answer is unchanged
  (`docs/canvas-format.md` §24.1, R31).
- The Drawing view shows no effects, so nothing changes there.

### 7.6 Budgets (measured with the code, then stated; F-39, G-21 item 2)

| Measure | Proposed bound |
|---|---|
| A frame that redraws the picture, the sample scene with each scope alone, view 1920 x 1080 | 16.7 ms p95 on the workstation's GPU |
| The same with every scope nested | 33 ms p95 |
| The scene answer with `draws`, the plan's largest fixture | today's bound for the answer, plus 5 ms |
| A slider's move to the frame that shows it | 33 ms for 95 % of moves |
| A scene without effects | today's budgets, unchanged |

**Measured** (`scripts/c72b-window-measure.py`, the release build, pinned both ways, both back ends; every figure is the 95th percentile of the worst of the four
runs, the GPU's time the WebGL2 back end's, a view of 1,920 x 1,080 device pixels, 60 Hz):

| Effects over the scene | Draw calls | The GPU's own time | From one redraw to the next | Redraws in 6 s | A slider's move to the frame that shows it |
|---|---|---|---|---|---|
| Colour | 6 | 0.5 ms | 18.2 ms | 339 | 17.6 ms |
| Flatten | 8 | 3.9 ms | 18.2 ms | 340 | 17.7 ms |
| Clip under a colour | 10 | 4.2 ms | 18.2 ms | 339 | 17.6 ms |
| Shadow | 11 | 4.1 ms | 18.2 ms | 339 | 17.7 ms |
| Blur | 14 | 5.9 ms | 18.2 ms | 339 | 17.8 ms |
| Line blur | 9 | 4.1 ms | 18.2 ms | 340 | 17.6 ms |
| Nested | 33 | 9.1 ms | 18.2 ms | 339 | 17.6 ms |

The window at rest gets a frame every 18.4 ms at p95 on this display, so no redraw was late: the interval is the display's own, and the GPU's time says how much of it
a redraw takes. *Amended when measured:* this was to be timed by a pan. A pan moves the finished picture and draws nothing again, so a slider's drag is timed, whose every move
draws the whole picture. That run found the WebGPU back end drawing 69 pictures in 6 s while a blur's radius moved (§7.3, the images' size). The other rows of the table
are in the C7.2b handoff §5.

### 7.7 Pictures off the document thread (ruling G-31, question Q15)

A command that answers a picture held the document thread while it drew: 0.9 s for a 4K frame, 6.4 s with a motion blur. Called
through the engine's handle it now runs in three parts (`crates/executor/src/offload.rs`): the **plan** on the document thread (the
parameters checked, the document taken by reference count, the list made where it is short), the **work** on a thread of its own
while the caller waits, and the **answer** on the document thread, where the handler runs as it always did and takes the finished
picture. The answer carries the revision the picture was made from. The time limit covers the three parts together; a
cancellation, the limit and a panic stop the work as they stop a command. Of the four commands that make one large
picture, two work at once; a further call waits within its own limit.

Every command that rasterises, its worst case found, and what another caller waited meanwhile
(`crates/executor/examples/c72_pictures.rs`, pinned both ways, the worse of the two here; receipts in `reviews/evidence/M7-C7.2b`):

| Command | Case | On the thread before | The call now | Another caller waits |
|---|---|---|---|---|
| `render.frame.run` | a frame of 3840 x 2160 | 842 ms | 889 ms | 5.6 ms |
| `render.frame.run` | a frame of 8192 x 8192 | 2,345 ms | 2,459 ms | 7.7 ms |
| `inspect.contactSheet.render` | 24 frames of 240 pixels, 1,212 strokes each | 9,116 ms | 9,316 ms | 8.7 ms |
| `draw.drawing.render` | a drawing of 1,200 strokes at 8192 x 8192 | 2,411 ms | 2,536 ms | 6.8 ms |
| `draw.vectorize.preview` | a picture of noise, 256 x 256 | 2,503 ms | 2,403 ms | 4.4 ms |
| `element.drawing.list` | 200 thumbnails of 512 pixels | 3,182 ms | 3,229 ms | 5.4 ms |
| `xsheet.exposures.get` | 200 thumbnails of 64 pixels | 1,156 ms | 1,241 ms | 13 ms |
| `doc.object.get` | 200 derived thumbnails | 872 ms | 739 ms | 2.3 ms |
| `colour.palette.get` | 1,024 swatches of 256 pixels | 3,195 ms | 3,273 ms | 6.6 ms |
| `colour.swatch.get` | a texture of 4096 x 4096 at 512 pixels | 349 ms | 353 ms | 1.3 ms |
| `fx.preset.get` | a built-in preset's picture | 4.2 ms | 1.1 ms | 1.5 ms |
| `inspect.hitTest` | a point of 1,200 strokes, no clip | 370 ms | 377 ms | 4.9 ms |
| `inspect.hitTest` | a point under a clip, its mask 1,200 blurred strokes | 410 ms | 428 ms | 2.4 ms |
| `render.frame.run` | a frame of 3840 x 2160 with a motion blur | 6,319 ms | 6,474 ms | 9.6 ms |

`inspect.screenshot` drew its picture off the thread already (M4 C4.1). A preset's picture takes 1 ms and stays where it is. The hit test's time is
mostly the search through 1,200 strokes, as before this milestone; a press in the Camera view does the same search on the document thread and
keeps it (a note for M11).

**When the project changes meanwhile** (ruling G-46 item 4): a picture made of a project that was closed or replaced is not the answer. The call is planned
again on the document thread and its work runs off it again, within the same time limit and keeping its place among the two. The
document thread never makes such a picture itself.

**What still holds the thread:** a picture inside `edit.batch` is made in place, because a batch is one step of the document from its
first command to its last. The motion blur's running sum, which would shorten its 6.4 s, is an M11 item (G-31).

Tested in `c72b_window`, `pictures`: with each picture held at a gate, another caller's query and edit are answered within 100 ms (the figure is asserted as a
workstation receipt, CI has D-45's ceiling); the answer names the older revision; the time limit, a cancellation and a panic while
the work runs; the two at once; a batch; the same bytes either way.

## 8. Commands and their controls

All 21 deferred entries of `M7 C7.2` are bound: §3 (`fx.create`, `fx.types.list`), §4 and §5.2 (`fx.keyframe.add`, `.remove`,
`fx.paramElement.add`, `.remove`), §5 (`fx.get`, `fx.params.get`, `fx.params.set`, the eight `fx.preset.*`), §5.4 (the three
`fx.renderer.*`), §6 (`fx.dropShadow.transform.set`). The host commands `fx_preview` and `canvas_picture` are the window's
alone; an agent has `render.frame.run` and `inspect.screenshot`. No new command, event or parameter of spec A is needed, except as §11
lists.

## 9. Tests

| What | How |
|---|---|
| The answer's tree | `c72b_window` (one new builder binary, `check properties`): every scope, spans, loops, effects off, current on top, skins in a shadow, bounds; the same list as `fx.renderList.get {quality: draft}` |
| The preview | the window's answer with a preview equals the one after the commit, for every parameter; cleared by each of §2's causes, one test each; with a preview held, each other answer of §2 equals the one before it, byte for byte |
| Shadow handles | kernel gesture tests for each handle, constrained and not; three-way rows (D-32); the argument sweep's gesture cases |
| The press and its release | a change after the last move, while a preview is out, with a move after it, and a change with its undo; another effect's change; another frame; a press replaced; both commands; no agent's call names a press |
| The secondary click | `secondaryClick.test.tsx`: the mounted view, the browser's own order of events on both systems; a drawing tool as the control |
| The first stroke | `c72b_window`, `first_stroke`: ten scenes, each with two kinds of empty drawing, the stand where the stroke's entry comes; a corpus file; pixel rows under a Blur, a Clipping and a Colour Transform |
| The walk | Vitest with the recording back end; format corpus, valid and invalid |
| **The pixels** | `scripts/c72b-effect-views.py`, both back ends with no fallback: each scope alone, every scope nested, at three zooms, over fills, strokes and translucent areas, against the final renderer, at §7.3's tolerances. Controls that must fail: the effect off, the blur at half its radius, the silhouette without its opacity. A slider's held picture against the released one |
| The fallback | both causes, started and ended through the hooks; the label is in the view, the picture is the final renderer's, the overlays are over it; a refusal of the final renderer |
| Working under an effect | pixel rows for a stroke under each scope, held against released, and a move of a mask's element |
| Pages, palette, presets | Vitest for each field, refusal and reason; D-39 rows for each control in a new `effects` share of `colour gui` (G-4), OS and MCP forms; D-44 flows for Save as Preset and its conflict, Rename, Delete, Import, Export |
| Layout | every page, the palette, the preset grid and the dialogs join `--layout-check` at 100 and 150 percent, at the panel's default width; captures of each, looked at, in the handoff |
| Playback | `playbackRenders.test.tsx`, with the default arrangement and with an effect's page shown; the answer's budget with effects |

## 10. Order of work

1. The answer's tree and its corpus; the walk; Colour, Shake and Clip on both back ends, with their pixel rows.
2. Flatten, shadow and blur; the fallback; the budgets.
3. The preview; the pages with keyframes and the function editor's control.
4. Presets; renderer options.
5. The palette, the menus, the Timeline's icons and drops.
6. The shadow's handles.
7. D-39, D-44, layout rows; the OS-form run; the handoff.

Each step is pushed on its own.

While a live session runs the window is held. Then come the parts of steps 1 and 3 that need none: the answer's tree and its corpus,
the walk with the recording back end, the preview in the kernel (G-30).

## 11. Question answered and spec issues

**Q13 (answered by G-30: as proposed): a Timeline row for each parameter's value, scrubbed by dragging on it.** Not built, in the kernel's
list or in the window alone. In 04 §2.9 and 06 §2.8 a "parameter row" is a parameter *element* (a mask, sprites). A row for a
value would need a place in the row list that agents read, a shown or hidden state, and keys drawn per parameter, where 06
line 222 makes one keyframe hold them all. The scrub is the slider on the effect's page.

**SI-266** (new, for the user): the rows of Q13.

**SI-267** (new, for the user): 06 §3.4 gives the shadow handles that "scale or skew", not which handle does which. Interim: §6's table.

Open and used as interims: SI-257 to SI-261, SI-265. G-30 accepts SI-265 to SI-267 as interims.

## 12. Ruling G-30: each condition, where it is met, its test

| Condition | Section | Test |
|---|---|---|
| 1. Only the window's answer and its fallback read the preview; a list made with it is never kept | §2 | `c72b_window`: with a preview held, every other answer equals the one before |
| 2. More causes that clear it; never at another frame | §2 | `c72b_window`, one test a cause |
| 3. The shadow drag's map for each copy, from its own plane | §6, §7.2 | two children at different Z, held against released, on pixels; one shared map fails |
| 4. A click in the shadow's box picks what is under it | §6 | gesture test; a D-39 row |
| 5. The fallback's causes and both edges; a refusal of the final renderer | §7.4 | the hooks, Vitest and a pixel row |
| 6. The blur's tolerance by radius, measured, with its cause | §7.3 | `scripts/c72b-effect-views.py`; the table goes into §7.3 |
| 7. Working under an effect | §7.5 | pixel rows, held against released |
| 8. The slider sends the newest move only; Escape restores | §5.1 | Vitest; a D-39 row |
| 9. Layout | §5.1 | `--layout-check`; captures in the handoff |
| 10. Room for particles in form 1.11 | §7.2 | a corpus file with a `particles` draw, which the reader skips |

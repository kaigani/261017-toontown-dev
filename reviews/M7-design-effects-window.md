# M7 design note 5: effects in the window (C7.2b)

Status: **for approval before code** (ruling G-24). It builds on the render pipeline note (`M7-design-render-pipeline.md`
§9, approved in principle by G-10 condition 9) and on the C7.2a kernel. §11 has one question and the spec issues.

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
the order, a flatten's image, a shake's depth. The preview replaces the effect's values where the compositor reads them
(`render_tree::look`), and the view asks for its scene answer as it does after a commit. So the held picture is the
released one by construction, at the same frame. The preview is cleared by the commit's own step, by a refusal, by Escape,
and when the drag's surface goes. An agent's change of the same effect during a drag clears it too; the release is then
compared with what the press saw and refused with a visible line when it differs (the gesture rule, E-23).

## 3. Creating effects

**The Effect tools palette** (`effectTools`; live, owner text removed). Its buttons are commands, not modes:
- six creation buttons, with the type's icon and name: Colour Transform, Clipping, Drop Shadow, Blur, Shake and, disabled
  with the owner `M7 C7.3`, the two particle types. A Skeleton stays in the Bone tools (M6);
- Effects in Views (a toggle); Show Effect Parameters of the selected effects (a toggle, 06 §2.8).

**What a creation button sends:** `fx.create {type}`. One effect, the kernel's default name and timing, at the kernel's
default place. It parents no selected element (06 line 133). The new effect becomes the current element and the
Properties panel comes to its page, as a click on a node does (F-138 item 2).

**Other places,** each the same reference: Element menu › Add Effect ›, the Timeline's add control and row menu, the
Exposure Sheet's context menu (Drop Shadow). "New Elements…" keeps its count and name form (`element.create`) and lists
the effect types already.

**In drawing mode** the answer's `fx.notVisibleInDrawingMode` is shown on the status line with how to switch, and the
button's tooltip says it before. No message box.

## 4. The Timeline

Built by M5 and kept: the bar with its drag, stretch and loops; keyframe marks; parameter-element rows by the kernel's
row list; dropping a row onto an effect. C7.2b adds:
- **an icon for each effect type**, and a dimmed one when the effect does nothing at the current frame: the effect or its
  parameter element hidden, outside its span, or the all-effects switch off. The kernel's row gives the fact; the window does not
  work it out;
- **dropping onto a parameter element's row** sends `fx.paramElement.add`, dragging a row out of one sends
  `fx.paramElement.remove`. Both are refused before the drop with the kernel's reason (a sound in a mask);
- **the row menu of an effect:** Add Keyframe, Remove Keyframe (at the current frame, each disabled with its reason), and the function
  editor. They are `fx.keyframe.add` and `.remove`, as the page's button;
- a keyframe mark of an effect is one glyph of its own, since it holds every parameter together (06 line 222). It is
  told apart from a peg's by shape, not colour alone.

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

- **A number** is a slider and the shared numeric field. The field commits on Enter or on leaving it, as everywhere. The
  slider previews while it moves and commits once at the release; a slider moved by keys commits when the key is
  released. A field whose bounds are far apart for a slider (Wave Time and Half-life, to 999) has a slider to 60 and the
  field to the bound.
- **Refused values** keep the typed text and the reason under the field, with the allowed least or most (`fx.valueBelowMinimum`,
  `fx.valueAboveMaximum`).
- **Outside the effect's span** the page shows the nearest frame's values and says which frame they are from. An edit goes there
  (06 line 248).
- **During playback** the page reads nothing for a frame; it reads once when playback stops (E-84 item 3). It joins the allow-list
  of `playbackRenders.test.tsx` with that reason.

### 5.2 Keyframes and the function editor

- One button shows whether the current frame has a keyframe and adds or removes it; outside the span it is disabled with the reason.
  Next to it, the previous and the next keyframe of the effect (the existing timeline commands).
- Each animatable parameter has the function editor's control beside it: `anim.functionEditor.open {nodeId, channel}`, the
  parameter's name being the channel, then the panel is shown. The editor's channel list names an effect's parameters by the page's
  labels.
- An edit at a frame without a keyframe follows the kernel's `keyMode: auto`. The page says beforehand which of the three it will
  do, beside the button: "no keyframes", "at a keyframe", "adds a keyframe".

### 5.3 Presets

Below the fields, for the types that have them: a grid of buttons, picture over name, built-in presets first. The pictures
are `fx.preset.get {includeThumbnail: true}`, read for the buttons in view only and kept by preset id and revision.
- A click sends `fx.preset.apply`, one step.
- **Save as Preset…** asks for a name, prefilled and selected (R1B's rule). A name that is taken asks Replace, Keep Both or Cancel, Cancel the
  default (D-49).
- A preset's context menu: Apply, Rename…, Export…, Delete…. The last asks, Cancel the default. For a built-in preset
  Rename and Delete are disabled with the reason.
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
- The release sends one `fx.dropShadow.transform.set {effectId, matrix}`. A click moves nothing and sends nothing
  (`gesture::is_click_path`).
- **The drag's picture** needs no trip to the kernel: the window multiplies the drag's map onto each silhouette copy (§7.2
  `through`), and the silhouette, or the blur around it, is drawn again. Its three-way test compares the plan, the matrix
  and the pixels with the command's.
- A map that would flatten the shadow to a line stops at a scale of 0.01, and the status line says so.
- A press on the shadow where no handle is picks what is under it: a silhouette is not pickable (pipeline note §7).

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
draw  = { entry, through?, colour? }                        an entry; `through`: a shadow copy's map, in output pixels,
                                                            after the entry's own matrix; `colour`: {mult[4], add[4]}
      | { scope: "clip", effectId, inverted, mask: [draw], draws: [draw] }
      | { scope: "flatten", effectId, colour, draws }
      | { scope: "blur", effectId, radius, angle?, draws }   radius in output pixels
      | { scope: "shadowPass", effectId, rgb, opacity, draws }
```

- Absent when the scene has no effect acting: the window draws `entries` as today, at today's cost, and a scene without effects keeps
  every M4 to M6 view picture.
- The kernel writes it from the same `RenderList` the renderer draws, pruned the same way. With effects off it has no scope
  and the masks are content.
- **"Current on top"** (02 §10.5) moves the outermost part that holds the current drawing to the end, whole: a drawing in a
  clip comes forward with its clip. The kernel does it, so the window and `view.screenshot` agree.
- **Validation:** an entry index in range, every entry not faded out used at least once or declared hidden, matrices finite with a
  non-zero determinant, `mult` in 0 to 1 and `add` in -255 to 255, radius 0 to 100, nesting at most 32, at most 65,536
  draws. A refused answer keeps the last picture (§11.5 of the format). Each bound is tested at it and one past it. Corpus files for each scope.
- A skin in a shadow is the same deformed payload through the copy's map. No second payload is asked for.

### 7.3 Drawing it (both back ends)

`layers.ts` walks the tree and calls the back end with `push(scope)` and `pop()`; one recording implementation tests the order.
- **Targets.** A scope draws into an RGBA8 premultiplied target of the view's size, taken from a pool. A blur's target is larger on each
  side by the kernel's reach, so what stands just outside the view bleeds in.
- **Colour** of a drawable: in the fragment shader, `× mult + add` on the straight colour after the gradient or the texture, nothing
  at zero alpha, then the display's own fade (06 line 828's order).
- **Clip:** the mask's target, its alpha multiplied into the content's. **Flatten:** the pipeline note's §4.3 formula. **shadowPass:** colour replaced,
  alpha times opacity.
- **Blur:** the kernel's own weights (`Kernel`), given to the shader as a table, so the view and the renderer use one
  kernel. In all directions: six passes of at most 64 reads each. A wider kernel is run on the image reduced by two as often as needed, with the
  reduction's own spread taken off the kernel. Along a line: the merged taps of the kernel, reduced the same way.
- **The display's fade** of unselected elements and the selection's outlines keep their place: the fade on each drawable, the
  outlines after the tree.

**Tolerance,** as approved in principle, inside shapes (a view's edges are not smoothed by default, 06 line 884):

| Part | Against the final renderer, each channel, both back ends |
|---|---|
| Colour without flatten, shake, clip | the drawing tolerance of M4, plus 1 |
| Flatten, shadow | plus 2 |
| Blur, at every radius and zoom | 2 of 255, edges included, because a blurred picture has none |

If the reduced blur misses 2 of 255 at some radius, that radius uses the full kernel; if a back end cannot, §7.4.

### 7.4 When a view cannot draw it

The scope targets of one canvas take at most 256 MiB. Past it, or when a target cannot be made, or when the context is a software one that
misses the frame budget three times running, the view shows **the final renderer's picture**: the kernel draws this view's list at the
view's size, as `view.screenshot` does. The canvas puts its overlays over it. A label is **in the view**, at its lower edge: "Effects shown from the final
render". It is asked for when the view rests, off the document thread, the newest request only. During a drag or playback
the last one stays with the label "…, updating when you stop". The label's text says the reason (memory or speed).

It is the whole view's picture and not one scope's, because a scope stands between others in depth, and a picture laid over
the canvas would be in the wrong order. G-10 condition 9 asked for the label at the scope; a whole picture has one place
for it. I ask you to confirm this reading with the approval.

### 7.5 Budgets (measured with the code, then stated; F-39, G-21 item 2)

| Measure | Proposed bound |
|---|---|
| A frame that redraws the picture, the sample scene with each scope alone, view 1920 x 1080 | 16.7 ms p95 on the workstation's GPU |
| The same with every scope nested | 33 ms p95 |
| The scene answer with `draws`, the plan's largest fixture | today's bound for the answer, plus 5 ms |
| A slider's move to the frame that shows it | 33 ms for 95 % of moves |
| A scene without effects | today's budgets, unchanged |

## 8. Commands and their controls

All 21 deferred entries of `M7 C7.2` are bound: §3 (`fx.create`, `fx.types.list`), §4 and §5.2 (`fx.keyframe.add`, `.remove`,
`fx.paramElement.add`, `.remove`), §5 (`fx.get`, `fx.params.get`, `fx.params.set`, the eight `fx.preset.*`), §5.4 (the three
`fx.renderer.*`), §6 (`fx.dropShadow.transform.set`). The host commands `fx_preview` and `canvas_picture` are the window's
alone; an agent has `render.frame.run` and `view.screenshot`. No new command, event or parameter of spec A is needed, except as §11
lists.

## 9. Tests

| What | How |
|---|---|
| The answer's tree | `c72b_window` (one new builder binary, `check properties`): every scope, spans, loops, effects off, current on top, skins in a shadow, bounds; the same list as `fx.renderList.get {quality: draft}` |
| The preview | the picture with a preview equals the picture after the commit, byte for byte, for every parameter; cleared by each of §2's causes; absent from every MCP answer |
| Shadow handles | kernel gesture tests for each handle, constrained and not; three-way rows (D-32); the argument sweep's gesture cases |
| The walk | Vitest with the recording back end; format corpus, valid and invalid |
| **The pixels** | `scripts/c72b-effect-views.py`, both back ends with no fallback: each scope alone, every scope nested, at three zooms, over fills, strokes and translucent areas, against the final renderer, at §7.3's tolerances. Controls that must fail: the effect off, the blur at half its radius, the silhouette without its opacity. A slider's held picture against the released one |
| The fallback | the target bound lowered by the test hook: the label is in the view, the picture is the final renderer's, the overlays are over it |
| Pages, palette, presets | Vitest for each field, refusal and reason; D-39 rows for each control in a new `effects` share of `colour gui` (G-4), OS and MCP forms; D-44 flows for Save as Preset and its conflict, Rename, Delete, Import, Export |
| Layout | the pages and dialogs join `--layout-check` |
| Playback | `playbackRenders.test.tsx`; the answer's budget with effects |

## 10. Order of work

1. The answer's tree and its corpus; the walk; Colour, Shake and Clip on both back ends, with their pixel rows.
2. Flatten, shadow and blur; the fallback; the budgets.
3. The preview; the pages with keyframes and the function editor's control.
4. Presets; renderer options.
5. The palette, the menus, the Timeline's icons and drops.
6. The shadow's handles.
7. D-39, D-44, layout rows; the OS-form run; the handoff.

Each step is pushed on its own.

## 11. Question and spec issues

**Q13 (not a stop): a Timeline row for each parameter's value, scrubbed by dragging on it.** The brief's conventions want it
where the spec has the command and the behaviour. The command is there (`fx.params.set`). The rows are not: in 04 §2.9 and 06
§2.8 a "parameter row" is a parameter *element* (a mask, sprites). A row for a value would need a place in the row list that
agents read (`timeline.rows.get`), a shown or hidden state, and keys drawn per parameter, where 06 line 222 makes one
keyframe hold them all.
- **Proposal:** not built. The scrub is the slider on the effect's page, one step per drag, with the value drawn in the view
  while it moves. The rows go on the list for the user as SI-266.
- The alternative, window-only rows under an expanded effect, would show an agent a different Timeline from the person's.

**SI-266** (new, for the user): the rows of Q13.

**SI-267** (new, for the user): 06 §3.4 gives the shadow handles that "scale or skew", not which handle does which. Interim: §6's table.

Open and used as interims: SI-257 to SI-261, SI-265.

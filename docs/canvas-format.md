# TTRD 1.1: the interactive canvas's render-list format

Status: normative (ruling D-18, M4 C4.2b). This document is the single source for the byte layout, the validation
rules, the version rule and the numeric rules. The encoder (`crates/render/src/canvas.rs`, `encode`), the decoders
(`desktop/src/canvas/format.ts`, `decodeDrawing`; `crates/render/src/canvas.rs`, `decode`, used by the tests) and the
transport note (`reviews/M4-design-render-transport.md` §2, §8) cite it; where they differ from it, this document holds
and the difference is a defect.

**1.1 (M7 C7.1b fix round, ruling G-28 item 3)** gives two reserved fields a meaning, under §7's rule for a minor
version: a gradient record may name an image and is then a texture mesh (§4.5), and a gradient or texture record's flags
carry its object's tag (§4.6). The encoder writes minor 1 only for a payload that uses either; every other payload is
1.0's, byte for byte.

One payload is one drawing at one revision, tessellated for one zoom bucket of one view (ADR-0007 decisions 1, 2 and
4). It travels as the binary answer of the host command `canvas_load` (transport note §9).

## 1. Conventions

- **Byte order:** every multi-byte integer and float is little endian.
- **Offsets** are from the first byte of the payload.
- **Types:** `u8`, `u16`, `u32`, `u64` unsigned integers; `i16` a two's-complement signed integer; `f32` an IEEE 754
  binary32 float. `bytes[n]` is `n` raw bytes.
- **Alignment:** the header is 80 bytes; every colour-table entry and every record is a multiple of 4 bytes long, so
  each section and record starts on a 4-byte boundary. Text (ids) is followed by zero bytes up to the next multiple of
  4 ("padded to 4"); a text of a length already a multiple of 4 has no padding.
- **Reserved** fields and bits are written as zero by the encoder and ignored by a reader (never refused), so a later
  minor version may give them a meaning (§7).
- **Padding** bytes are written as zero and are not checked by a reader.
- **Text** (colour ids, image ids) is UTF-8 as written by the encoder. Readers do not validate it; a reader that meets
  invalid UTF-8 decodes it with replacement characters. The drawing id is ASCII and is validated (V10).

## 2. Header (80 bytes)

| Offset | Size | Type | Field | Meaning |
|---|---|---|---|---|
| 0 | 4 | `bytes[4]` | magic | the ASCII bytes `TTRD` (`54 54 52 44`) |
| 4 | 2 | `u16` | major | 1 |
| 6 | 2 | `u16` | minor | 0, or 1 when a record is a texture mesh or carries an object tag (§4.5, §4.6; §7: any minor is read by a 1.x reader) |
| 8 | 2 | `u16` | header length | 80 |
| 10 | 2 | `i16` | zoom bucket | log2 of the bucket's top zoom (§8.4); the host asks for buckets -8 to 8 |
| 12 | 4 | `u32` | colour slot count | the number of colour-table entries (§3) |
| 16 | 8 | `u64` | engine generation | the engine generation the payload was built on (0 at start, +1 per restart; D-7b) |
| 24 | 8 | `u64` | drawing revision | the drawing's revision (10 REV-02) the payload shows |
| 32 | 26 | `bytes[26]` | drawing id | the drawing's ULID: 26 characters of the Crockford base-32 alphabet `0-9 A-H J K M N P-T V-Z` (upper case); the drawing's id is `dr_` followed by these characters |
| 58 | 2 | `u16` | flags | bit 0 (1): the outline-only form (02 §10.2); bit 1 (2): approximate pencil strokes, round caps without round joins (`display.fastPencilRendering`, 01 §7.2); bits 2-15 reserved |
| 60 | 4 | `u32` | record count | the number of records (§4) |
| 64 | 16 | 4 × `f32` | bounds | min x, min y, max x, max y of every vertex and bitmap corner, in drawing units; `0, 0, 0, 0` when there are no records |

The colour table follows at offset 80.

## 3. Colour table

`colour slot count` entries, one per colour id the drawing uses, in slot order (slot 0 first). Each entry:

| Offset in entry | Size | Type | Field | Meaning |
|---|---|---|---|---|
| 0 | 2 | `u16` | id length `L` | the colour id's length in bytes |
| 2 | 1 | `u8` | kind | 0 solid, 1 gradient, 2 texture or bitmap; any other value is refused (V8) |
| 3 | 1 | `u8` | reserved | |
| 4 | 4 | 4 × `u8` | RGBA | straight (not premultiplied) 8-bit red, green, blue, alpha: a solid colour's value; a gradient's first stop; a texture's or bitmap's mean colour (SI-137) |
| 8 | `L` | `bytes[L]` | colour id | the palette colour's id, UTF-8 |
| 8 + `L` | 0-3 | | padding | to 4 |

An entry is `8 + L` bytes rounded up to a multiple of 4. A vertex or bitmap names its colour by slot number (0 to
`colour slot count` − 1), so a change of a solid colour's value changes the colour table only, not the geometry (06
§6.3).

## 4. Records

`record count` records follow the colour table, in painter order: the first record is drawn first (back), the last on
top (06 §6.1, the final renderer's walk). Each record starts with an 8-byte record header:

| Offset in record | Size | Type | Field | Meaning |
|---|---|---|---|---|
| 0 | 2 | `u16` | kind | 1 solid mesh, 2 gradient mesh, 3 bitmap reference; any other value is refused (V8) |
| 2 | 2 | `u16` | record flags | bits 1-15 of a gradient or texture mesh: its object's tag (1.1, §4.6); every other bit reserved |
| 4 | 4 | `u32` | record length | the whole record's length in bytes, its header included (at least 8) |

The record body follows at offset 8. The next record starts at the record's first byte plus its record length.

### 4.1 Mesh body (used by kinds 1 and 2)

| Offset in mesh body | Size | Type | Field |
|---|---|---|---|
| 0 | 4 | `u32` | vertex count `V` |
| 4 | 4 | `u32` | index count `I` |
| 8 | 12 × `V` | | vertices, each 12 bytes: `x` (`f32`), `y` (`f32`), slot (`u16`), vertex flags (`u16`) |
| 8 + 12 `V` | 4 × `I` | `u32` each | indices |

- `x, y` are in drawing units (02 §2: y up).
- The slot is the vertex's colour slot (§3). All vertices of one triangle carry the same slot.
- Vertex flags: bit 0 (1) the vertex belongs to a stroke (a pencil line); bits 1-15 reserved.
- Indices name vertices of this record (0 to `V` − 1); every three consecutive indices are one triangle. `I` is a
  multiple of 3. Triangle winding carries no meaning (the meshes are drawn without face culling).
- The mesh body fills the rest of its record exactly: `8 + 12 V + 4 I` bytes.

### 4.2 Kind 1: solid mesh

Record header, then a mesh body (§4.1). Each triangle is filled with its slot's RGBA.

Record length = 8 + 8 + 12 `V` + 4 `I`.

### 4.3 Kind 2: gradient mesh

| Offset in record | Size | Type | Field | Meaning |
|---|---|---|---|---|
| 8 | 1 | `u8` | gradient kind | 0 linear, 1 radial; any other value is refused (V8) |
| 9 | 1 | `u8` | stop count `S` | 0 to 255 |
| 10 | 2 | `u16` | image slot | 0, or (1.1) 1 + the slot of the image a texture mesh draws (§4.5); reserved in 1.0 |
| 12 | 24 | 6 × `f32` | drawing → unit space `a, b, c, d, e, f` | a point `(x, y)` in drawing units maps to `u = a x + c y + e`, `v = b x + d y + f` |
| 36 | 8 × `S` | | stops, each: position (`f32`), RGBA (4 × `u8`, straight) | |
| 36 + 8 `S` | | | mesh body (§4.1) | the area the gradient fills |

Record length = 36 + 8 `S` + 8 + 12 `V` + 4 `I`.

Each fragment of the mesh is coloured per fragment from its unit-space point `(u, v)`: `t = u` for a linear gradient,
`t = 2 · sqrt((u − 0.5)² + (v − 0.5)²)` for a radial one; `t` is clamped to 0-1 and the stops are interpolated
linearly between neighbours in their stored order (before the first stop: the first stop's colour; after the last:
the last's). Alpha is interpolated linearly, and a colour weighted by its alpha (premultiplied), as the final renderer
does (SI-271; until M7 C7.2b the views weighted the colours alike, which differs where two stops' alphas do). The vertices' slots name the gradient's colour slot (kind 1). The stored positions are not required to be
sorted or in 0-1; the product writes them as the palette stores them. The back ends evaluate the first 16 stops (a
preview limit; 06 §6.10).

### 4.4 Kind 3: bitmap reference

| Offset in record | Size | Type | Field | Meaning |
|---|---|---|---|---|
| 8 | 2 | `u16` | width | the image's width in pixels |
| 10 | 2 | `u16` | height | the image's height in pixels |
| 12 | 32 | 8 × `f32` | quad | the image's corners in drawing units: top-left `x, y`, top-right, bottom-right, bottom-left |
| 44 | 2 | `u16` | image id length `L` | |
| 46 | 2 | `u16` | slot | the colour slot holding the image's mean colour (§3) |
| 48 | `L` | `bytes[L]` | image id | UTF-8 |
| 48 + `L` | 0-3 | | padding | to 4 |
| 48 + pad4(`L`) | 4 | `u32` | reserved | |

Record length = 52 + pad4(`L`), exactly (V4). Until bitmap pixels are transported, the quad is drawn with its slot's
colour (SI-137).

### 4.5 Texture mesh (1.1; M7 design note 3 §6.1)

A texture fill is a kind 2 record (§4.3) whose *image slot* names an entry of the colour table. It is a texture mesh
when all of these hold, and the gradient §4.3 describes otherwise:

- the image slot is not 0, and entry `image slot − 1` exists and has kind 2; its id is the image entry's id;
- the stop count is 2, and both stop positions are whole numbers from 1 to 65,535.

| Field of the record | Meaning in a texture mesh |
|---|---|
| gradient kind | 0 the image once, over the unit square; 1 tiled |
| drawing → unit space | a point in drawing units to the image's unit space: `(0, 0)` to `(1, 1)` is the image, `v` rising from its first row to its last |
| stop 0, stop 1 | the image's width and its height in pixels, as the positions; both colours are the image's mean colour |
| mesh body | the area filled; its vertices keep the fill's own colour slot |

- **A 1.0 reader** ignores the image slot and draws a gradient of one colour: the mean colour, which is what 1.0 drew
  for the fill (SI-137). Nothing 1.0 accepts is refused by 1.1, and nothing 1.0 refuses is accepted.
- **The pixels** travel apart (§23). Until they are there, and when they are refused, the mesh is drawn in the mean
  colour.
- **Sampling**, as the final renderer samples a texture: premultiplied; linear between texel centres, or the nearest
  texel with `display.smoothBitmaps` off; tiled, the image repeats in both directions; once, the part of the mesh inside
  the unit square alone is drawn, its edge antialiased over a pixel.
- **Tolerance**: with the image at its full size, each channel within 6 of 255 of the final renderer's picture, more
  than a pixel from an edge, on both back ends.

### 4.6 The object tag (1.1)

Bits 1-15 of the flags of a gradient or texture mesh hold the *tag* of the object the fill belongs to: with `h` the
32-bit FNV-1a hash of the object's local id (UTF-8), `((h >> 16) xor h) and 0x7fff`, and 1 where that is 0. A tag of 0
(1.0's) says nothing.

The window reads it for one thing: while a drag of the Edit Texture tool is held, the records whose tag is the
manipulated object's (§20.2) are drawn through the held mapping. Two objects of one drawing may share a tag (1 in 32,767
for a pair); both then follow the drag until its release, and the released picture is right. `object-tags.json` of the
corpus holds ids and their tags for both sides.

## 5. Payload length

The payload is exactly the header, the colour table and the records: nothing may follow the last record (V5).

## 6. Numeric rules

- **Floats:** every `f32` field (bounds, vertex coordinates, gradient matrix and stop positions, bitmap corners) is
  finite; NaN and infinities are refused (V9).
- **64-bit integers:** the format has exactly two, the engine generation and the drawing revision (header offsets 16
  and 24). They are identities, compared for equality, never used as numbers:
  - the TypeScript decoder returns them as `bigint` (`DataView.getBigUint64`), Rust as `u64`;
  - the same two identities also travel in the JSON answer of `canvas_scene` (`generation`, and each entry's `rev`):
    the host writes them as JSON integers, the window parses that answer losslessly (`parseWireJson`: an integer
    beyond 2^53 − 1 stays a `bigint`) and validates both as unsigned 64-bit integers (`scene.ts`, `u64`), so the canvas
    compares a payload's generation and revision with the scene's exactly (T1, T6; C42B-R1-20).
  - No other 64-bit value crosses the canvas transport: the scene's `paletteStamp` is masked to 53 bits by the kernel,
    and coordinates, opacities and the view mapping are floating numbers.
- **Counts** (`u32`) are checked against the bytes present without overflow: a count whose bytes would run past its
  section is refused, however large (V4 inside a record, V5 for the header and the colour table).

## 7. Versions

- **Major** (offset 4): a reader reads exactly one major version, 1, and refuses any other (V2). A change of layout,
  of a field's size, offset, type or meaning, of the header length, or of a validation rule is a new major version.
- **Minor** (offset 6): a 1.x reader accepts every minor version and reads the payload as 1.0. A later minor version
  may only give a meaning to what 1.0 reserves (reserved fields, header flag bits 2-15, vertex flag bits 1-15, record
  flags), each with a value of zero meaning 1.0's behaviour; a 1.0 reader ignores them and draws the 1.0 picture. Minor
  1 gives one to a gradient's reserved field (§4.5) and to its record flags (§4.6). A reader tells them by their
  values, not by the minor.
- **Trailing fields:** there are none in 1.x. The header length is 80 in every 1.x payload (V3), a record's length is
  its kind's exact length (V4 for meshes and bitmap references), and nothing follows the last record (V5); so a reader
  never meets unknown trailing bytes it should skip: any it meets are refused under those rules.

## 8. Validation

A reader validates the whole payload before giving any of it to a renderer, and refuses it with the first rule it
breaks, in the order below (the order fixes which rule a payload that breaks several is refused under).

1. Fewer than 4 bytes, or the first 4 bytes are not `TTRD`: **V1**.
2. Fewer than 8 bytes: **V3**.
3. Major version (offset 4) other than 1: **V2**.
4. Fewer than 80 bytes, or header length (offset 8) other than 80: **V3**.
5. The header's fields are read in offset order. The drawing id (offset 32) is not 26 characters of the alphabet of §2:
   **V10**. A bounds value is not finite: **V9**.
6. The colour table is read entry by entry. An entry, its id or its padding runs past the payload: **V5**. A kind other
   than 0, 1 or 2: **V8**.
7. The records are read one by one. For each:
   1. its 8-byte record header runs past the payload: **V5**;
   2. its record length is less than 8, or the record would end past the payload: **V5**;
   3. its kind is not 1, 2 or 3: **V8**;
   4. inside the record, a field runs past the record's end: **V4**;
   5. gradient mesh: a gradient kind other than 0 or 1: **V8**; a matrix value or stop position not finite: **V9**;
   6. mesh body: `12 V + 4 I` differs from the bytes left in the record after the two counts, or `I` is not a multiple
      of 3: **V4**; then each vertex in order: a coordinate not finite: **V9**; a slot not less than the colour slot
      count: **V7**; then each index in order: not less than `V`: **V6**;
   7. bitmap reference: a corner not finite: **V9**; a slot not less than the colour slot count: **V7**; the record's
      length differs from 52 + pad4(`L`): **V4**.
8. Bytes follow the last record: **V5**.

| Rule | What it refuses |
|---|---|
| V1 | not a TTRD payload (magic) |
| V2 | another major version |
| V3 | a payload shorter than the header, or another header length |
| V4 | a record whose content does not match its length: counts against bytes, a field past the record's end, an index count not a multiple of 3, a bitmap reference of the wrong length |
| V5 | the sections against the payload length: a truncated header field, colour table or record, a record length under 8 or past the payload, bytes after the last record |
| V6 | an index out of range |
| V7 | a colour slot out of range |
| V8 | an unknown colour-slot kind, record kind or gradient kind |
| V9 | a non-finite float |
| V10 | a drawing id that is not 26 Crockford base-32 characters |

**1.1 adds no rule and changes none.** An image slot that names no image, or stops that are no size, make an ordinary
gradient (§4.5), as a reader of 1.0 reads them.

## 9. Meaning for a renderer

- Coordinates are drawing units; the view's drawing → view mapping (`draw.viewMapping.get`, `shell.view`) places them.
- **Zoom bucket:** curves are flattened to 0.25 view pixels at the bucket's top zoom, `2^bucket` (SI-137): the
  tolerance in drawing units is `0.25 / 2^bucket`. Under a layer transform, curves and round caps and joins are
  flattened in the item's own coordinates to the tolerance that maps to that one (C42B-R1-01).
- **Painter order inside a record:** triangles are drawn in index order, each over what is already drawn (source-over
  with its slot's colour). One record may hold the triangles of several consecutive items of the walk.
- **Strokes** are already triangulated: the encoder unions a stroke's segment quads and round caps and joins (non-zero)
  before triangulating, so one stroke's triangles do not overlap and a translucent stroke never blends twice (ADR-0007
  decision 7).
- **Outline-only form** (header flag 1): brush outlines and pencil centre lines as strokes one view pixel wide at the
  bucket's top zoom, planar fills left out (02 §10.2's outline style; SI-139); the same layout.

## 10. Golden corpus

`desktop/src/canvas/testdata/`: valid payloads with the JSON of what they decode to, payloads that vary every header
field, and one corrupt payload per rule V1-V10 (`corrupt.json` lists each file and the rule it must be refused
under). `cargo test -p tt-render --test c42_canvas` encodes the valid ones byte for byte and refuses the corrupt ones;
`desktop/src/canvas/format.test.ts` decodes the same files. `paints.ttrd` with `paints.json` is 1.1's: a linear fill and
two textures with their tags, whose gradient reading is checked too; `object-tags.json` lists ids with their tags.

## 11. The scene answer (`canvas_scene`), form 1.2 (M4 C4.3, C4.4b; ruling D-24)

TTRD (§1-§10) is the format of one drawing's geometry, with versions of its own: the Camera view draws the same payloads. What
the Camera view adds is in the **scene answer**, the JSON the canvas pulls with `canvas_scene` (render-transport note
§9): which drawings to draw, how, and where. This section is that answer's normative definition. The C4.2b answer of
the Drawing view is form 1.0; form 1.1 adds the Camera view and the `sceneForm` member. Ruling D-24 asked for "TTRD
1.1"; the occurrence table belongs here because the scene answer, not the payload, says where each drawing is drawn
(camera-view note §2-§3).

### 11.1 Conventions

JSON, parsed losslessly (§6: `generation` and every `rev` are exact unsigned 64-bit integers). A point is `[x, y]`, a
box `[minX, minY, maxX, maxY]`, a matrix `[a, b, c, d, e, f]` mapping `(x, y)` to `(a x + c y + e, b x + d y + f)`,
colours straight-alpha RGBA8 `[r, g, b, a]` (integers 0-255). Drawing-view coordinates are drawing units (y up);
Camera-view coordinates are camera output pixels (origin at the top-left of the camera frame, y down, 05 §2.6).

### 11.2 Members

The answer is `{generation, scene}`; `scene` has:

| Member | Type | Form | Meaning |
|---|---|---|---|
| `sceneForm` | string `"1.2"` | 1.1 | Absent in form 1.0 (`"1.1"` from C4.3, `"1.2"` from C4.4b). A reader of form 1.x reads the members it knows and ignores others (R1). |
| `viewId` | string | 1.0 | The view (`drawingView`, `cameraView`, or a float of either). |
| `documentRev` | u64 | 1.1 | The document revision the scene was built at (C43B-R3S-02): a gesture's preview gives way only when a scene at its commit's revision is resident. Absent from earlier answers (read as unknown). |
| `viewType` | `"drawing"` or `"camera"` | 1.1 | Absent: `"drawing"`. |
| `background` | RGBA8 | 1.0 | 02 §10.7. |
| `grid` | `{visible: bool, type: "normal"\|"field12"\|"field16", overlay: bool}` | 1.0 | 02 §10.1. |
| `entries` | array, back to front | 1.0 | The drawings to draw (§11.3). |
| `colours` | object: colour id → RGBA8 | 1.0 | Every solid colour slot's value, in the style the scene shown uses (§22). A key `<drawingId>/<colourId>` is that drawing's own value of a colour no palette defines, read first (§21). |
| `paletteStamp` | number | 1.0 | Changes when a palette, style or swatch changes, and when the scene shown uses another style of a palette (§22). |
| `drawingPivot` | point or null | 1.0 | Drawing view: the current drawing's pivot (drawing units). Camera view: null. |
| `selection` | object or null | 1.0 | Drawing view: the current drawing's selection (frame-loop note §7.1). Camera view: null. |
| `frame` | integer ≥ 1 | 1.1 | Camera view: the scene frame shown. |
| `camera` | object or null | 1.1 | Camera view: `{elementId: string, size: [width, height] (integers ≥ 1, output pixels), cameraToView: matrix}`; null when the scene has no current camera (SI-147). Absent in the Drawing view. |
| `overlays` | object | 1.1 | Camera view (§11.4). Absent in the Drawing view. |
| `contours` | object | 1.2 | Both view types, while the Contour Editor is the active tool with a current drawing (§11.8); else absent. |
| `toolBox` | object | 1.2 | Both view types, while Perspective or Reposition All is the active tool and its box exists (§11.9); else absent. |
| `textEdit` | object | 1.2 | Both view types, while the Text tool's edit session is open on the current drawing (§11.10); else absent. |
| `textBoxes` | array | 1.2 | Both view types, every text box of the current drawing while the Text tool is active (§11.10); else absent. |
| `currentColour` | string | 1.2 | Both view types: the current colour (03 §2.4), for a canvas that mounts after it was chosen (ruling D-85 item 2); absent without one. |

### 11.3 Entries

| Member | Type | Form | Meaning |
|---|---|---|---|
| `drawingId` | string | 1.0 | The drawing; its payload is `canvas_load`'s. |
| `rev` | u64 | 1.0 | The revision the payload must have. |
| `role` | `"current"\|"onion"\|"autoLight"\|"staticUnder"\|"staticOver"` | 1.0 | Drawing view: 02 §4.2 layers 3-7. Camera view: `"current"` for the current element's drawing, else `"staticUnder"` (no meaning beyond the overlay's highlighting, §11.4). |
| `opacity` | number 0-1 | 1.0 | Coverage multiplier. |
| `tint` | RGBA8 or null | 1.0 | Colour replacement keeping coverage (SI-139). |
| `shade` | bool | 1.0 | 40 % opacity wash (SI-139). |
| `outline` | bool | 1.0 | Outlines only (02 §10.2); the payload of the outline form. |
| `elementId` | string | 1.1 | Camera view: the element this occurrence draws. |
| `matrix` | matrix | 1.1 | Camera view: drawing units → camera output pixels, the final renderer's `to_pixel` for this element at `frame` (camera-view note §2). Absent in the Drawing view, where the view's own `drawingToView` applies. |

In the Camera view the entries are the **occurrences**: one per drawn element in the final renderer's order, so a
drawing may appear in several entries; the canvas loads it once (CV2).

### 11.4 Overlays (Camera view)

All in camera output pixels: `cameraFrame` (box, always `[0, 0, width, height]`), `pivots` (array of points: each
selected node's pivot), `selectionBoxes` (array of boxes: each selected element's box), `selectionUnion` (box or null),
`otherCameras` (array of four-point arrays: selected non-current cameras' frames on the table plane), `selectionDisplay`
(`{outlineOnSelection: bool, boxHighlighting: bool, keepSelectionVisible: bool}`, 02 lines 959-961, as
`drawAid.selectionDisplay.set` sets them), `currentOnTop` (bool, 02 line 946).

### 11.5 Validation (the window's `parseSceneAnswer`)

Form 1.0's checks (every member's type, the known enumerations) stay. Form 1.1 adds:

- **R1** `sceneForm`, when present, is `"1.0"` or `"1.1"` or a later `"1.x"`; a major other than 1 is refused.
- **R2** `viewType`, when present, is `"drawing"` or `"camera"`.
- **R3** With `viewType: "camera"`: `frame` is an integer ≥ 1; `camera` is null or has a non-empty `elementId`, a
  `size` of two integers ≥ 1 and a `cameraToView` of six finite numbers with a non-zero determinant `a d − b c`.
- **R4** With `viewType: "camera"` and a camera: every entry has a non-empty `elementId` and a `matrix` of six finite
  numbers with a non-zero determinant; with `camera: null`, `entries` is empty.
- **R5** With `viewType: "camera"`: `overlays` is present; its boxes have `min ≤ max` on both axes and finite values;
  its points and corners are finite; `selectionDisplay` has the three booleans.
- **R6** With `viewType: "drawing"` (or absent): no entry has `matrix`, and `camera` and `overlays` are absent.
- **R7** Every member §11.2-§11.4 gives a domain is checked against it (C4.3a round 1, C43A-R1-20): an entry's
  `opacity` is in 0-1; every RGBA8 (`background`, an entry's `tint`, each value of `colours`) has four integers 0-255;
  `generation` and every `rev` are unsigned 64-bit integers; `grid.type` and an entry's `role` are from their
  enumerations. With `viewType: "camera"`: a `role` is `"current"` or `"staticUnder"`; `drawingPivot` and `selection`
  are null (or absent); with a camera, `overlays.cameraFrame` is `[0, 0, width, height]` of `camera.size`.

- **R8** (form 1.2) `contours`, when present: a non-empty `drawingId`, a boolean `locked`, and `strokes`, each with a
  non-empty `strokeId`, a string `layer`, booleans `closed` and `partner`, `anchors` a non-empty array of six finite numbers each, and
  `selected` an array of distinct integers, each a valid index into `anchors`, ascending; a partner selects nothing.

- **R9** (form 1.2) `toolBox`, when present: `tool` is `"perspective"` or `"repositionAll"`, `box` four finite numbers
  with `min <= max` on both axes, `locked` a boolean, `mapping` (when present) `"auto"`, `"projective"` or `"bilinear"`.

- **R10** (form 1.2) `textEdit`, when present: a non-empty `textId`, a string `viewId`, `anchor` and `caretIndex`
  non-negative integers, `quad` four points, `caret` and `handles` two points, `highlight` an array of four-point
  quads, `size` a positive number; `drawingId` (the edited object's drawing) and `format` (the Text panel's values over
  the highlight or at the caret, `null` where they differ, as the `shell.textEdit` notice's) added by ruling D-85 item
  2, for a surface that mounts after the session began (readers accept an answer without them); `textBoxes`, when present, an array of `{textId (non-empty), quad (four points)}`.

`viewId`, `paletteStamp` and the booleans have a type and no narrower domain (a float window's id is any view id).

A refused answer is not applied: the canvas keeps its previous picture and asks again (§8's rule for payloads).

### 11.6 What a form 1.0 reader does with a 1.1 answer

A Drawing view answer of form 1.1 differs from 1.0 only by `sceneForm` and `viewType: "drawing"`, which a 1.0 reader
ignores: it draws the same picture. A Camera view answer is never sent to a 1.0 reader (the host and the window ship
together, and the 1.0 window has no Camera view canvas); were it read, its entries would be drawn without their
matrices, which R6 in a 1.1 reader refuses.

### 11.7 Golden corpus

`desktop/src/canvas/testdata/scene/`: valid answers (a Drawing view answer of each form; a Camera view answer with
several occurrences of one drawing, a rolled camera, overlays; a Camera view without a camera) with what they decode
to, and one corrupt answer per rule R1-R6 and per member R7 names (and per R5 member: corners, boxes, the display
flags); the test names the field each is refused for. The Rust side writes the valid answers from the kernel's types
(`crates/executor/tests/c43.rs`) and fails when they change; Vitest decodes every file.

### 11.8 The Contour Editor's overlay (form 1.2; M4 C4.4b, design note 3 §4)

**Visibility (ruling D-79; 02 §1.2, §10.7, 04 §10.1).** In the Camera view `contours`, `toolBox`, `textEdit` and
`textBoxes` are absent when the view would not draw the current element (its render verdict is hidden, behind the
camera, or it is not in the camera's scene): an element hidden in the scene shows no drawing-tool overlay and offers no
hit target, unless "Selection always visible" shows it (an element selected in the Timeline, the Exposure Sheet or the
Camera view's staging selection; SI-198); "Show outline on selection" draws only its outline, which is not
editable. Visibility is the element's, not its ink's: an empty drawing or one of invisible strokes only is shown (round
1 live probes l3b 7 and l1b 8). The
Drawing view shows the current drawing whatever the scene's visibility.

`contours` is `{drawingId, locked, strokes}` in drawing units, in both view types (the Camera view maps it with
`draw.viewMapping.get`'s matrix, as it maps its gesture input). `strokes` holds the **shown** strokes back to front: a
stroke is shown when it is in the drawing's object selection or holds a selected anchor; an invisible stroke only
while Show Strokes is on. Each is `{strokeId, layer, closed, partner: false, anchors: [[x, y, inX, inY, outX, outY]],
selected}`: `layer` is an opaque key naming the stroke's layer, handles are offsets from their anchor, `closed` is the path as the contour commands number its segments,
`selected` the selected anchors' indices. After them come the **partners** (`partner: true`): the same-layer strokes
with an anchor at a shown anchor's exact coordinate, which `draw.point.move` moves together with it; the preview reads
them, nothing draws or hits them. `locked` draws the overlay grey with no preview. The kernel's gesture driver tests
hits against the same shown strokes (one function serves both).

A form 1.1 reader ignores `contours` (R1) and draws the same picture without the overlay.

### 11.9 The Perspective and Reposition All box (form 1.2; M4 C4.4b, design note 4 §2)

`toolBox` is `{tool, box: [minX, minY, maxX, maxY], locked, mapping?}` in drawing units (`mapping`, Perspective only:
the option its gestures send, so the preview takes the command's branch). Perspective's box is the bounds of what
`draw.envelope.apply` maps with no `ids` (the selection's objects; a zone stands for its strokes, a group counts its
invisible strokes); Reposition All's is the current drawing's bounds, invisible strokes included (SI-189). The kernel's
gesture driver hits handles on the same box: eight handles at its corners and side midpoints, 6 view px, and for
Reposition All the rotation zone outside a corner. `locked`: the tool's command is refused now (Perspective: the drawing
is locked; Reposition All: nothing can move), drawn grey with no preview. A form 1.1 reader ignores it.

### 11.10 The Text tool (form 1.2; M4 C4.4b, design note 5 §5; SI-192)

The kernel is the only layout: the window derives no glyph metric. `textEdit` is the edit session in drawing units:
`{textId, viewId, anchor, caretIndex, quad, caret, highlight, handles, size}`: the edited box's corners (top-left
first, clockwise on screen), the caret's top and bottom, one quad per highlighted line, the width handles at the middle
of the box's left and right edges, and the run size at the caret (the editor's pre-edit size). `textBoxes` lists
every text box of the current drawing (`{textId, quad}`) for frames and cursors. The window draws the caret (steady),
the highlight and the edited box's frame and handles through each view's drawing-to-view mapping, and focuses its
editor in the session's view only. A form 1.1 reader ignores both.

## 12. Form 1.3: the Top and Side views and the staging overlays (M6 C6.1; design notes M6-design-scene-views §3, M6-design-scene-tools §4-§5)

`sceneForm` is `"1.3"` from M6 C6.1. A form 1.2 reader reads the members it knows (R1): a Camera view answer of form
1.3 is drawn as before without its staging overlays; a Top or Side answer is never sent to a 1.2 reader (the host and
the window ship together).

### 12.1 Members added

| Member | Type | Views | Meaning |
|---|---|---|---|
| `viewType` | adds `"top"`, `"side"` | — | 05 §3.3-§3.4. |
| `ortho` | `{planeToView: matrix, pixelsPerField: number}` | Top, Side | Plane coordinates (fields, y up: Top (X, −Z), Side (−Z, Y)) → view pixels; the view pixels per field at zoom 1 (the project camera's width ÷ 12, SI-227). |
| `segments` | array, back to front | Top, Side | Each element the render list shows (drawn, out of frame, behind the camera; a hidden one kept by the selection): `{elementId, outline: [4 points], selected, locked, current}`, the outline in **view pixels** (the drawing bounds' four corners through the world matrix, projected to the plane): four collinear points for a cel facing the camera. |
| `cameras` | array | Top, Side | `{elementId, current, selected, position: point, wedge: [point, point], handles: [point, point]}` in view pixels: the camera's position, the ends of its field-of-view wedge's edges (horizontal FOV in Top, vertical in Side), the wedge handles. |
| `staging` | object | Camera, Top, Side | The display options' overlays and the tool's furniture (§12.2). |

In a Top or Side answer `entries` is empty, `camera` and `overlays` are absent, `grid.visible` is false, `colours` is
empty and `paletteStamp` 0 (no drawing geometry is loaded: cels are seen edge-on), `frame` is the scene frame shown.

### 12.2 `staging`

All points are in the view's **overlay space**: camera output pixels in the Camera view (mapped by `cameraToView`, as
§11.4's overlays), view pixels in the Top and Side views; except `furniture`, which is in **view pixels** in every view
(its handles have fixed sizes on screen).

| Member | Type | Meaning |
|---|---|---|
| `paths` | array | Each displayed node's motion path (05 line 371): `{nodeId, points: [point], motionPoints: [{id, kind: "key"\|"control", frame, at}], current: point \| null}`. |
| `markers` | array | Frame ticks (05 line 375): `{nodeId, frame (integer), at}`, in frame order per node. A tick at every integer frame of the node's keyed span, left out only within 2 view pixels of the tick kept before it on its path or outside the view; the ticks at a key and at the current frame are always present (M6 ruling F-19 item 5). The press picks from these, the nearest within 4 pixels. Empty when the option is off. |
| `pivotPaths` | array | `{nodeId, points}` (05 line 372). |
| `ghosts` | array | `{elementId, pegId, points}` (05 line 373). |
| `arms` | array | `{pegId, from: point, to: [point], elementIds: [string]}` (05 line 374): with the Rotate tool only. |
| `nudge` | object or null | `{nodeId, right: {x, y, z}, up: {x, y, z}}`: the parent-space delta of one view pixel right and up of the first node the nudge moves (the staging selection resolved as a press resolves it: in peg-only mode the parent peg, M6 ruling F-53 item 1) (05 line 350; the arrow keys send it, the window computes nothing). |
| `furniture` | object or null | `{tool, box: [minX, minY, maxX, maxY], handles: [{kind: "corner"\|"side"\|"skew", index, at}], pivot: point \| null, circle: {centre, radius} \| null}`: the scene tool's furniture over the selection as the kernel hits it. Null without a selection, or in a Camera view running a drawing tool. |
| `display` | object or null | The display options of 05 §4 the overlay was built with, `anim.display.get`'s members (`allPegs`, `pivotPath`, `pegGhosts`, `arms`, `frameMarkers`, `effects`, `envelopes`, `smoothPaths`, `antialiasToolOverlays`): one state with the query and the display items' check marks (M6 ruling F-44); the window smooths the paths by `smoothPaths` and the furniture by `antialiasToolOverlays` (F-45 item 4). |
| `thinned` | bool | Something was left out: a frame tick within 2 view pixels of a kept one, a point of a path, pivot path or ghost within 2 view pixels of the last kept one where the polyline turns by 30 degrees or less (M6 ruling F-40 step 1), or a list cut to 10,000 points. A path's points at its keys are never left out: the path is sampled at each key's frame and the line passes through each key's square (M6 ruling F-53 item 4). |
| `capped` | bool | A safety ceiling cut frame ticks the 2-pixel rule would have kept: more than 100,000 integer frames to examine (a frame stride was taken) or more than 10,000 ticks kept (the ticks other than keys' and the current frame's cut evenly). The ticks at keys and at the current frame are never cut. |

### 12.3 Validation (the window's `parseSceneAnswer`, C6.1b)

- **R11** With `viewType` `"top"` or `"side"`: `ortho` is present with a `planeToView` of six finite numbers and a
  non-zero determinant and a positive finite `pixelsPerField`; `segments` and `cameras` are arrays; `entries` is
  empty; `camera` and `overlays` are absent.
- **R12** Every point of `segments`, `cameras` and `staging` is two finite numbers; every `frame` of `markers` is an
  integer ≥ 1; `kind` of a motion point is `key` or `control`; a handle's `kind` is `corner`, `side` or `skew` and its
  `index` 0-3.
- **R13** `staging`, when present, has every member of §12.2 (`nudge`, `furniture` and a path's `current` may be null).
- **R14** With `viewType: "camera"` or `"drawing"`: `ortho`, `segments` and `cameras` are absent.
- **R15** The ceilings (M6 ruling F-45 item 6), checked before anything is built from a list: a polyline (a path's or
  pivot path's `points`, a ghost's `points`, an arm's `to`, a path's `motionPoints`) at most 10,000 items (the kernel cuts
  every placed list to it); `markers` at most 100,000 (the frames the kernel examines per answer); `segments`,
  `cameras`, `paths`, `pivotPaths`, `ghosts` and `arms` at most 100,000 each (the kernel bounds them only by the
  scene's elements: a safety ceiling). An answer over one is refused whole.

### 12.4 Golden corpus

`desktop/src/canvas/testdata/scene/valid/camera.json` carries a `staging` member from C6.1a; C6.1b adds a valid Top
answer, a valid Side answer and one corrupt answer per rule R11-R14 (and per member R12 names), with what they decode
to, as §11.7 describes.

## 13. Form 1.4: an answer cut down to what changed (M6 C6.1c step (b); design note M6-design-staging-window §8.4)

`sceneForm` is `"1.4"` from M6 C6.1c. On the plan's scene a Top view answer was 1.88 MB, of which the staging paths were
1.62 MB and the segments' outlines 0.20 MB, and its size drove the trip from the host to the page (the text encoding,
the transfer, the decode, the model's comparison). An answer of form 1.4 sends those parts only when they changed.

### 13.1 The request

`canvas_scene {viewId, known?}`. `known`, when given, names the parts the window holds, each by the stamp its answer
gave it: `{paths: {<nodeId>: <stamp>}, segments: <stamp>}` (both members optional). Without `known` (the window's first
ask, a new generation, a refused answer) every part is sent whole.

### 13.2 Stamps and kept parts

- A **stamp** is a string of 16 lower-case hexadecimal digits: a hash of the part's content as the answer sends it (the
  kernel's choice of hash; the window compares stamps for equality only). Equal content gives an equal stamp; a stamp
  says nothing about the content's age.
- **`staging.paths`**: each item is either the path whole with its stamp, `{nodeId, stamp, points, motionPoints,
  current}`, or kept, `{nodeId, kept: <stamp>}`, when `known.paths[nodeId]` equals the stamp the path would have. The
  list's order and membership are the answer's as before: a node whose path is no longer displayed is absent; a kept
  item stands exactly for the item of that stamp the window holds.
- **`segments`** (Top, Side): either the array as before with `segmentsStamp: <stamp>` beside it in the answer, or
  `{kept: <stamp>}` when `known.segments` equals it.
- Every other member is sent whole in every answer (together under 0.1 MB on the plan's scene).

### 13.3 Validation (the window's `parseSceneAnswer`, C6.1c)

- **R16** A kept part names a stamp the window holds for that part (the path of that node, the segments); an answer with
  a kept part the window does not hold is refused whole, and the window asks again without `known`.
- **R17** A Top or Side answer is of form 1.4: an older form there is refused whole (not half-read). A Camera or Drawing
  view answer of an older form is read as before (R1), its paths whole.
- **R18** A stamp is 16 lower-case hexadecimal digits; a whole path or segments list carries one.
- **R15** holds for the answer as the window assembles it (the kept parts replaced by the parts they stand for): the
  ceilings on `paths`, `segments` and each polyline are checked on the assembled lists, and an answer over one is
  refused whole.

### 13.4 Golden corpus

C6.1c adds a valid Top answer with kept paths and kept segments (and the held parts it is read against), and one corrupt
answer per rule R16-R18, as §11.7 describes.

## 14. Form 1.5: the Top and Side overlay in plane units (M6 C6.1c step (a); design note M6-design-staging-window §8.4)

`sceneForm` is `"1.5"` from M6 C6.1c step (a). Until form 1.4 a Top or Side answer gave its geometry in view pixels, so
every pan or zoom step changed every point, every part's stamp (§13) and every triangle the window had built. From form
1.5 that geometry is in **plane units** (fields, y up: Top (X, −Z), Side (−Z, Y); §12.1's plane), and the answer's
`ortho.planeToView` maps it to view pixels, applied by the window's vertex stage. A pan, or a zoom within the thinning
bucket below, changes no part: with §13's stamps every part is kept, the answer carries the new mapping, and the window
redraws what it holds with it.

### 14.1 What is in plane units (Top, Side)

- `segments[].outline`; `cameras[]` `position`, `wedge`, `handles`;
- in `staging`: every point of `paths` (`points`, `motionPoints[].at`, `current`), `markers[].at`, `pivotPaths`,
  `ghosts`, `arms` (`from`, `to`);
- in `staging.furniture`: `handles[].at`, `pivot`, `circle.centre`, and `corners` in place of `box`: the box the kernel
  hits is axis-aligned in view pixels, which through a rotated view is no axis-aligned box in the plane, so a Top or Side
  answer sends its four corners `[[x0, y0], [x1, y0], [x1, y1], [x0, y1]]` (the view box's order) in plane units, and the
  window maps them back and takes their extent: the kernel's box under any mapping (C61C-R1S-01). The furniture's sizes
  stay in view pixels: a handle's size and `circle.radius` (a Top or Side mapping is a uniform scale with a rotation and
  a flip, so a radius in view pixels needs no conversion).

What the window draws keeps its sizes in view pixels whatever the zoom: line widths, a key's square, a tick's length, a
handle, a disc (an offset added after the mapping; §14.3).

### 14.2 The thinning bucket

`ortho.thinnedAt` (a positive finite number): the view pixels per field the answer's thinning used (the 2-pixel rules
of §12.2: path points, ticks). The kernel thins at the zoom's power-of-two bucket (`pixelsPerField × 2^floor(log2
zoom)`: the zoom table's values two by two, so the 2-pixel rule is at most 3 pixels on screen), not at the zoom itself, so a zoom within a bucket keeps the parts and their stamps; the window asks as before
and the answer, its parts kept, is small. Past a bucket the parts are thinned again and sent whole.

### 14.3 Meaning for the window

Each item is built once in plane units with its offsets in view pixels taken at the mapping's rotation (the offsets'
directions; a Top or Side mapping has no rotation of its own, only the view's), and drawn as `planeToView × anchor +
offset`. An answer whose `planeToView` differs only by scale and translation redraws the items it keeps; a new rotation
rebuilds them.

### 14.4 Validation

- **R19** A Top or Side answer of form 1.5 has `ortho.thinnedAt` (positive finite); R17 reads "form 1.5" for these views
  from step (a): an older form is refused whole.
- R12's points are two finite numbers in plane units for these views (unchanged rule, new unit); R15's ceilings
  unchanged.
- **R20** A Top or Side answer of form 1.5 whose `staging.furniture` is not null gives `corners` (four points) and no
  `box`; a Camera view's furniture gives `box` (view pixels) and no `corners`. Either refused whole.

### 14.5 Golden corpus

The valid Top answers of §13.4 move to form 1.5 (plane units, `thinnedAt`), with one corrupt answer for R19; a valid
Top answer with furniture under a rotated mapping (`top-1.5-rotated.json`) and one corrupt answer for R20 (a Top
furniture with `box`).

## 15. Form 1.6: the selected motion points (M6 C6.2b step 3; design note M6-design-anim-window §4)

`sceneForm` is `"1.6"` from M6 C6.2b. The Motion tool selects motion points (`anim.path.point.select`, the
`functionEditor` context's selection), and 05 line 446 draws the selection in the selection accent. The answer says
which drawn points are selected.

### 15.1 Member added

| Member | Type | Meaning |
|---|---|---|
| `staging.pointSelection` | array of strings | The ids of the selected motion points that the answer draws: each is the `id` of a `motionPoints` item of a path in the same answer. Points selected on a path not drawn are not listed. Empty when none is selected. |

It is not stamped (§13.2): a short list, sent whole, and compared with the rest of the staging overlays (a selection
change rebuilds the path overlay). A form 1.5 reader ignores it (R1). A Top or Side answer still gives its points in
plane units (§14); the member holds ids only.

### 15.2 Validation

- **R21** In an answer of form 1.6, `staging.pointSelection` is present (when `staging` is), an array of at most 10,000
  strings, each naming a `motionPoints` id of a path in the same answer as the window assembles it (R16's kept parts
  replaced). An answer naming another id is refused.
- R17 and R19 read "form 1.5 or later" for the Top and Side views.

### 15.3 Meaning for the window

A selected point is drawn in the selection accent (a keyframe's filled square, a control point's hollow one), over
the path's own ink. Nothing else changes.

### 15.4 Golden corpus

One valid Top answer of form 1.6 with a selected keyframe and a selected control point (`top-1.6-point-selection.json`)
and one corrupt answer for R21 (a selected id that no drawn path has).

## 16. Form 1.7: the build sequence (M6 C6.1c fix round 3, ruling F-83 item 6; design note M6-design-staging-window §8.5)

`sceneForm` is `"1.7"` from C6.1c's fix round 3. Two answers of the same `documentRev` can describe different states:
a change that makes no revision (an agent's `view.zoom.set`, a frame or selection change) comes between them. Since
F-75 an answer can reach the window by two channels: a view's own `canvas_scene` request, and the window's commit,
undo or redo trip. Neither channel orders an answer against the other. A trip's answer, built before the change,
can arrive after the answer the change's notice asked for.

### 16.1 Member added

| Member | Type | Meaning |
|---|---|---|
| `buildSeq` | unsigned 64-bit integer | The order in which the engine built its answers: every scene answer the engine builds takes the next number, for any view and by either channel. Answers are built one at a time on the engine's thread, so a higher number describes a later state. |

### 16.2 Validation and meaning

- **R22** In an answer of form 1.7, `buildSeq` is present and an unsigned 64-bit integer (as `generation`, R7).
- **Meaning for the window:** of two answers of the same generation, the one with the lower `documentRev`, or the
  same `documentRev` and the lower `buildSeq`, is older. A view drops an older answer whichever channel brought it
  (design note 4 §8.5). An answer without `buildSeq` (an older form) is ordered by `documentRev` alone, as before.

### 16.3 Golden corpus

The valid Top answer of form 1.6 moves to 1.7 with a `buildSeq` (`top-1.7.json`), with one corrupt answer for R22 (a
negative `buildSeq`).

## 17. Form 1.8: the Record tool's rotation handle (M6 C6.2b fix round, ruling F-102 item 2; design note M6-design-recording §3)

`sceneForm` is `"1.8"` from the C6.2b fix round. 05 §14.3 item 1 gives the Record tool's box "scale handles and a
rotation handle", and item 2 records rotation from "the rotation handle or a corner rotation zone". Before this form the
furniture listed the scale handles only; the rotation zone (outside a corner) was hit but not drawn, so a person could
not find it (C62B-R1B-02). The kernel now lists the rotation handle, and the window draws it from the answer.

### 17.1 Member changed

| Member | Change |
|---|---|
| `staging.furniture.handles[].kind` | May be `"rotate"`: the Record tool's rotation handle, index 0, at a point above the box's top side (the kernel places it 24 view pixels above the top side's midpoint). A press within the handle size of it records rotation, as the rotation zone does. Only the Record tool's furniture lists it, at most once. |

A form 1.7 reader refuses the new kind (R12), so the form changes; nothing else does.

### 17.2 Validation

- **R12** reads, for an answer of form 1.8 or later: a handle's `kind` is `corner`, `side`, `skew` or `rotate`. In an
  older form `rotate` is refused as before.
- **R23** In an answer of form 1.8, a `rotate` handle has index 0, and a furniture lists at most one. An answer with
  another index or a second one is refused.

### 17.3 Meaning for the window

The window draws the rotation handle as a disc on a stem from the box's top side. A press on it is the kernel's to
resolve (`Handle::Rotate`), like every handle.

### 17.4 Golden corpus

One valid Camera answer of form 1.8 with the Record tool's furniture and its rotation handle (`camera-1.8-record.json`),
and one corrupt answer for R23 (a `rotate` handle with index 1).

## 18. TTSK 2.0: a skin element's deformable geometry (M6 C6.3; design note M6-design-skinning §1-§3)

Status: normative (design note 12, ruling F-92 (B)), written before its code (F-56). One TTSK payload is one skin
element's drawing at one revision, discretised once in the kernel by the skeleton's vector quality (05 §13.3 step 5),
in the skeleton's rest space, with each vertex's bone weights (steps 2 and 3). The window deforms its vertices (§19);
it does not tessellate, sample curves or compute weights. It travels as the binary answer of the host command
`canvas_skin {elementId, stamp}` (§19.4).

TTSK reuses TTRD 1.0's conventions (§1), colour table (§3), records (§4) and numeric rules (§6). It differs in the
header, in the coordinates (the skeleton's drawing units in the rest pose, not the drawing's), and in the weights
section that follows the records.

**TTSK 2.0 (C6.3 fix pass; ruling F-127).** The weights section lists each vertex's non-zero weights only (§18.3), and
a skin has at most 8,388,608 of them (§18.6). 1.x held every vertex's `B` weights, `N × B × 4` bytes: a 600-bone skin
of some tens of thousands of vertices was hundreds of megabytes, and the window did not survive loading it. F-127 named
the change 1.2; §7 makes a change of layout a new major version, so it is 2.0 (built on that rule, not a stop: the
payload is never stored, only sent by the kernel to its own window, so no 1.x payload outlives a build). A 2.0 reader
refuses 1.x under S2.

### 18.1 Header (152 bytes)

| Offset | Size | Type | Field | Meaning |
|---|---|---|---|---|
| 0 | 4 | `bytes[4]` | magic | the ASCII bytes `TTSK` (`54 54 53 4B`) |
| 4 | 2 | `u16` | major | 2 (1 until the C6.3 fix pass: dense weights) |
| 6 | 2 | `u16` | minor | 0; a 2.x reader reads any minor, §7's rule. (1.1 added §18.2's rigid-fill flag, which 2.0 keeps.) |
| 8 | 2 | `u16` | header length | 152 |
| 10 | 1 | `u8` | vector quality | 0 low, 1 medium, 2 high, 3 highest (05 §13.6); any other value is refused (S8) |
| 11 | 1 | `u8` | reserved | |
| 12 | 4 | `u32` | colour slot count | as TTRD (§3) |
| 16 | 8 | `u64` | engine generation | as TTRD |
| 24 | 8 | `u64` | drawing revision | the skin drawing's revision |
| 32 | 26 | `bytes[26]` | drawing id | the skin drawing's ULID, as TTRD (V10's alphabet) |
| 58 | 2 | `u16` | flags | reserved |
| 60 | 4 | `u32` | record count | as TTRD (§4) |
| 64 | 4 | `u32` | bone count `B` | at least 1: the skeleton's bones, in the order of `anim.skeleton.get` (depth first, the bone group's order) |
| 68 | 4 | `u32` | vertex count `N` | every mesh vertex of every record, in record order (§18.3) |
| 72 | 16 | 4 × `f32` | bounds | min x, min y, max x, max y of every vertex and corner, rest-space skeleton drawing units |
| 88 | 26 | `bytes[26]` | element id | the skin element's ULID (its id is `el_` followed by these characters) |
| 114 | 2 | | padding | |
| 116 | 26 | `bytes[26]` | skeleton id | the skeleton's ULID |
| 142 | 2 | | padding | |
| 144 | 8 | `bytes[8]` | stamp | the payload's key (design note 12 §3) as 8 bytes; the scene answer writes it as 16 lower-case hexadecimal digits, byte 144 first |

The colour table follows at offset 152, then the records, then the weights.

### 18.2 Records

TTRD 1.0's mesh records (§4.1-§4.3: kinds 1 and 2) in painter order, with every coordinate in the skeleton's
rest-space drawing units (y up). TTSK holds no bitmap reference (kind 3, refused under S7):

- **Fills** are the drawing's fills, their rings sampled by the quality and triangulated in rest space (kind 1 or 2),
  cell by cell of the skin's fill grid (C6.3b round 2, ruling F-138 item 1; design note M6-design-skinning §13): the
  grid's lines are the multiples of its side, the larger side of the skin's fills' rest bounds over the quality's grid
  divisions (8, 16, 32 or 64, the bitmap grid's), and no fill triangle is wider than a cell, so a triangle's straight
  sides do not cut across a bend. A fill's triangles may span several records of its kind. The record layout is
  unchanged. A gradient's matrix maps a rest-space point to unit space, so a gradient follows the skin.
- **The rigid-fill flag (TTSK 1.1; 03 §7.5).** A gradient record's flags bit 0 (1) set: the fill's swatch has its
  *deformable* flag off, so "the fill keeps its undeformed mapping and the deformed shape moves over it". The window
  then applies the gradient's matrix to the deformed point (05 §13.3 step 4's p′, in the skeleton's drawing units,
  before the plane). Clear (1.0's meaning, §7): the matrix applies to the rest-space point, and the fill warps with the
  skin (the swatch's flag on). Only gradient records (kind 2) carry it; a solid record's bit 0 is written 0. A texture
  slot is drawn in its mean colour until pixel transport (SI-137), so the flag changes nothing for it yet. The kernel's
  renders follow the same flag (design note 11 §4.3).
- **The object tag** (M7 C7.1b): bits 1-15 of a gradient record's flags, as §4.6, so a drag of the Edit Texture tool in a
  Camera view holds a skin's fill too. A TTSK record is never a texture mesh: §4.5's image slot is written 0 and, as
  2.0 reserves it, ignored by a reader. A skin's texture fill stays in its mean colour.
- **Strokes** are their round-capped, round-joined outline pieces (the pieces the kernel's render deforms), unioned
  in rest space, then triangulated (kind 1, vertex flag 1).
- **Bitmaps** are cut on the quality's grid and carried as one solid mesh (kind 1): the grid's vertices row by row from
  the image's top-left, two triangles per cell, every vertex in the image's texture slot. It is drawn in the slot's
  mean colour, as TTRD draws a bitmap reference until bitmap pixels are transported (SI-137). A kind 3 record means
  the whole image's corners and cannot stand for a cell, so the image coordinates of the grid come with pixel
  transport, in a later major version.

### 18.3 Weights

Immediately after the last record, vertex by vertex (the vertices in record order and, within a record, in vertex
order):

| Size | Type | Field | Meaning |
|---|---|---|---|
| 4 | `u32` | count `k` | the vertex's non-zero weights, 0 to `B` |
| `k` × 8 | `k` × (`u32`, `f32`) | pairs | each a bone index (0 to `B − 1`, in the header's bone order) and its weight; the bone indices strictly increase |

A vertex's weights are 05 §13.3's normalised weights at its rest position, written as `f32`. The pairs list exactly
the bones whose `f32` weight is not zero: no threshold, so a bone the vertex's weights reach with any non-zero value is
listed, and a listed weight is never 0. The listed weights sum to 1 (within 1e-5); a vertex no bone reaches has
`k = 0` and is drawn at its rest place, moved rigidly by the skeleton. Every unlisted weight is 0.

The payload ends with the last vertex's last pair (S5).

### 18.4 Validation

A reader validates the whole payload and refuses it with the first rule it breaks, in this order:

1. Fewer than 4 bytes, or the magic is not `TTSK`: **S1**.
2. Fewer than 8 bytes: **S3**. Major other than 2: **S2**.
3. Fewer than 152 bytes, or a header length other than 152: **S3**.
4. The header in offset order:
   - a drawing, element or skeleton id is not 26 characters of V10's alphabet: **S10**;
   - a vector quality above 3: **S8**;
   - a bone count of 0: **S4**;
   - a bounds value not finite: **S9**.
5. The colour table and the records under TTRD's rules (§8 steps 6 and 7), reported as TTRD's V4-V9; then a record of
   kind 3: **S7**.
6. The vertex count differs from the vertices the records hold: **S4**.
7. The weights, vertex by vertex, each vertex's checks in this order:
   - the bytes end inside the vertex's count or pairs: **S5**;
   - a count above `B`: **S11**;
   - the counts read so far sum to more than 8,388,608 (§18.6): **S12**, before the vertex's pairs are read, so a
     reader never holds more than the bound;
   - a bone index of `B` or more, or not above the vertex's previous one: **S11**;
   - a weight not finite, 0 or less, or above 1: **S9**;
   - a vertex with `k > 0` whose weights do not sum to 1 within 1e-5: **S6**.

   Then bytes after the last vertex: **S5**.

| Rule | What it refuses |
|---|---|
| S1 | not a TTSK payload (magic) |
| S2 | another major version |
| S3 | a payload shorter than the header, or another header length |
| S4 | a bone count of 0, or a vertex count that does not match the records |
| S5 | a weights section of the wrong length (truncated, or bytes after the last vertex) |
| S6 | a vertex's listed weights that do not sum to 1 |
| S7 | a bitmap reference (kind 3), which TTSK does not hold |
| S8 | an unknown vector quality |
| S9 | a non-finite float, or a listed weight that is not above 0 and at most 1 |
| S10 | an id that is not 26 Crockford base-32 characters |
| S11 | a vertex's count above `B`, or a bone index out of range, repeated or out of order (2.0) |
| S12 | more than 8,388,608 weights in all (§18.6; 2.0) |

### 18.5 Golden corpus

`desktop/src/canvas/testdata/skin/`: one valid payload for a vector skin (with a gradient record carrying the
rigid-fill bit, and vertices listing one, two and no weights) and one for a bitmap skin, each with the JSON it decodes
to (`recordFlags` beside the records; `weights` as each vertex's pairs), and one corrupt payload per rule S1-S12
(`corrupt.json`; S12's is a header and counts only, not 64 MiB of pairs). `cargo test -p tt-render --test c63_skin`
encodes the valid ones byte for byte and refuses the corrupt ones; `desktop/src/canvas/skin.test.ts` decodes the same
files.

### 18.6 The size bound (ruling F-127)

A skin's payload holds at most **8,388,608** (2^23) non-zero weights in all. So its weights section is at most
64 MiB plus 4 bytes per vertex; the records are as large as the drawing's own TTRD payload at that quality. (A
1,200-point pencil line under 60 bones with infinite zones, a new bone's, lists 4,804,800 over 80,080 vertices: 57% of
the bound. Infinite zones list every bone at every vertex.)

- **The kernel computes the weights vertex by vertex and stops** when the next vertex would take the total past the
  bound. It does not build the payload: the key is **too large**. That holds until the key changes (a pose keeps it,
  design note 12 §3), and an explicit ask (`canvas_skin`) does not start it again. A smaller drawing, fewer bones or
  smaller influence zones change the key.
- **The kernel's own renders** (`render.frame.run`, the export, hit testing) hold each point's non-zero weights the
  same way, under the same bound over their own points. A skin over it is drawn undeformed in those renders, with the
  warning `render.skinTooLarge` (design note 12 §9).
- **No table of `N × B` weights is held anywhere,** in the kernel or the window: a vertex's `B` weights are computed
  and dropped before the next vertex's.

## 19. Form 1.9: the deformed skin (M6 C6.3; design note M6-design-skinning §4-§5)

`sceneForm` is `"1.9"` from C6.3. 05 §13.3 deforms a skeleton's skin every frame. The Camera view draws a deformed skin
element from its TTSK payload (§18), loaded once per key, and from the per-frame matrices this form adds.

### 19.1 Members added

| Member | Type | Meaning |
|---|---|---|
| `skeletons` | array | Camera view, when at least one entry is a skin entry (§19.2) in state `ready`; else absent. One item per such skeleton: `{id: string, plane: matrix, d: [matrix]}`. `plane` maps the skeleton's drawing units to camera output pixels: the final renderer's map for the skeleton's plane. `d` holds D_i (05 §13.3 step 1) per bone in the skeleton's drawing units, in its payloads' bone order, so `d` has `B` items. The member is sent whole in every answer: a few numbers per bone. |
| `entries[].skin` | object | Camera view: the entry's element is drawn deformed (in a skin group, deformable, under a skeleton with deformation on). `{skeletonId: string, stamp: string of 16 lower-case hexadecimal digits, state: "ready"\|"pending"\|"cancelled"\|"tooLarge"}`. |

**A skin entry's `matrix`** is present in every state (from the C6.3 fix pass, F-127 item 6; before it, a `ready`
entry had none): the element's undeformed placement, as an ordinary entry's.
- `ready`: the window draws the TTSK payload of `stamp`, each vertex p at `plane · Σ_i w_i · D_i · p` over the
  vertex's listed weights, or `plane · p` when it lists none. Until the payload is loaded, and if loading it fails, it
  draws the drawing's own TTRD payload through `matrix`, undeformed (§19.2).
- `pending` (the payload's weights are being computed, design note 12 §5), `cancelled` (that computation was
  cancelled) or `tooLarge` (the key is over §18.6's bound): the window draws the drawing's own TTRD payload through
  `matrix`, undeformed, as an ordinary entry, and does not ask for the TTSK payload.

### 19.2 Meaning for the window

- **Loading.** The window loads a TTSK payload with `canvas_skin {elementId, stamp}` once per stamp, and keeps it
  while the stamp is unchanged; a pose change keeps the stamp (design note 12 §3). An answer for a stamp that is no
  longer current is refused with `canvas.stale`, and the window asks for the scene again.
- **A failed load.** Any other refusal (`canvas.tooLarge` among them), a payload the decoder refuses (S1-S12), or a
  transport failure: the window keeps the stamp as failed, draws the entry undeformed through its `matrix`, and does
  not ask for that stamp again; a new stamp is asked for as usual. The view, the window and the agent connection carry
  on (F-127 item 6).
- **The notice line.** The first that applies, over every skin entry:
  1. one is `pending`: "Deforming the skin…";
  2. one is `tooLarge`: "Skin too large to deform (over 8,388,608 bone weights): drawn undeformed";
  3. one failed to load: "Skin could not be loaded: drawn undeformed";
  4. one is `cancelled`: "Skin deformation cancelled".

  Otherwise it shows none. A smaller drawing, fewer bones or smaller influence zones bring a too-large skin under
  the bound (manual, C6.3b step 14).
- **Unchanged.** Everything else about a mesh is drawn as TTRD's: slots, gradients, painter order and bitmap quads.
  Hit testing stays the kernel's: a press goes to the kernel, whose render list deforms the same geometry.

### 19.3 Validation (the window's `parseSceneAnswer`)

- **R24** `skeletons`, when present:
  - an array whose items each have a non-empty `id`;
  - a `plane` of six finite numbers with a non-zero determinant;
  - a `d` that is a non-empty array of matrices of six finite numbers;
  - the `id`s are distinct.
- **R25** An entry's `skin`, when present:
  - it has a non-empty `skeletonId`, a `stamp` of 16 lower-case hexadecimal digits, and a `state` of `ready`,
    `pending`, `cancelled` or `tooLarge`;
  - `matrix` is present;
  - with `state: "ready"`, `skeletonId` names an item of `skeletons`.
- **R26** `skeletons` and `skin` appear only with `viewType: "camera"` and a form of 1.9 or later.

Form 1.9 changes the form: a 1.8 reader would draw a ready skin entry through its `matrix`, undeformed, without a
word. The fix pass's changes to 1.9 (`tooLarge`; `matrix` in every state) keep the form at 1.9: no 1.9 answer has
left the branch that builds it.

### 19.4 The host command `canvas_skin`

`canvas_skin {elementId, stamp}` answers the TTSK payload of the element's current key when its stamp equals `stamp`,
as a binary answer like `canvas_load`'s. It refuses with:
- `canvas.stale` when the key's stamp differs (the scene moved on);
- `ref.notFound` for an element that is not drawn deformed;
- `canvas.pending` while the payload's job runs;
- `canvas.tooLarge` when the key is over §18.6's bound (`details: {elementId, stamp, weights, limit}`, `weights` the
  count reached when the kernel stopped). The ask does not start it again.

The scene answer never names a stamp as `ready` before its payload exists, and names a too-large key `tooLarge`, so
the window does not ask for it.

### 19.7 A skin's outline entry (C6.3 fix pass; ruling F-126; design note 12 §11)

In the Camera view an outline entry (`outline: true`: a selected occurrence drawn again as outlines in the highlight
colour, "Show outline on selection", 02 lines 959-961) of a skin entry in state `ready` is drawn deformed, as the skin
is (05 lines 956-958 make no exception for a display form).

| Member | Type | Meaning |
|---|---|---|
| `entries[].skinOutline` | object | Camera view, an outline entry whose element's skin entry is `ready`: `{skeletonId: string, pose: string of 16 lower-case hexadecimal digits}`. `pose` keys the deformed outline: the skin's stamp (§18.1) and the frame's D_i. |

- **The payload.** `canvas_load {drawingId, bucket, outline: true, elementId, pose}` answers a TTRD payload of the
  outline-only form (header flag 1, §3): the drawing's brush outlines and pencil centre lines (planar fills left out),
  each path sampled at the skeleton's vector quality (§18.2's samples), each point moved by its non-zero weights,
  `Σ_i w_i · D_i · p` (§18.3; `p` itself when it has none), in the skeleton's drawing units, then stroked one view
  pixel wide at the bucket's top zoom. The window draws it through the skeleton's `plane` (§19.1's `skeletons`).
- **A stale pose.** `canvas_load` refuses with `canvas.stale` (`details: {pose}`, the current one) when `pose` is no
  longer the element's; the window asks for the scene again.
- **The window** keys the payload by drawing, element, bucket and pose: a new pose loads again. Until it is loaded the
  entry is drawn from the last pose loaded for it, through the skeleton's current `plane`, as a skin keeps its last
  vertices while a new stamp loads (§19.2; F-130 item 1); with no pose loaded, or when loading it fails, it is drawn as
  an ordinary outline entry: the drawing's outline payload through its `matrix`, undeformed. A failed pose is not asked
  for again.
- **Absent** for an outline entry whose skin entry is `pending`, `cancelled` or `tooLarge`: drawn undeformed through
  its `matrix`, as the skin is.
- **Validation (R28).** `skinOutline`, when present: the entry has `outline: true` and a `matrix`; `skeletonId` is
  non-empty and names an item of `skeletons`; `pose` is 16 lower-case hexadecimal digits; `viewType` is `"camera"` and
  the form 1.9 or later.

The form stays 1.9, as §19.3 says of the fix pass's other changes.

### 19.6 The bone overlay (design note M6-design-bones §6-§7)

05 §13.4: "All bone tools act in the Camera view". The kernel picks a bone tool's press from this overlay's
geometry, so a press lands on what the window draws (the furniture rule).

| Member | Type | Meaning |
|---|---|---|
| `staging.bones` | array | Camera view; absent in the Top and Side views. One item per skeleton whose bones are shown (05 §13.6 *show bones*), in camera output pixels (overlay space, §12.2): `{skeletonId, colour: RGBA8, rootMarker: point \| null, bones: [{boneId, parentBoneId: string \| null, root: point, tip: point, selected: bool}], zones: [{boneId, points: [point]}]}`. `colour` is the skeleton's bone colour (05 §13.6), or the interface preference `interface.elementColours.bone` when it has none (C6.3b, design note 13 §3). `rootMarker` is the skeleton's origin, when *show root* is on. `zones` lists each elliptical bone's zone, when *show influence* or the envelope display option (05 line 377) is on, and the selected bone's whatever they say while the Bone influence tool is active (05 line 976; ruling F-131 item 4): the ellipse sampled at 32 points, or the custom region's vertices. `bones` lists the bones depth first, as `anim.skeleton.get` does. |
| `staging.furniture.handles[].kind` | string | With a bone tool active and a bone selected, also: `boneRoot` (the square root handle, a root bone's only), `boneTip` (the round tip handle). With the Bone influence tool: `zoneLength` and `zoneWidth` (an elliptical zone's radii, on its axes), or `regionVertex` (each vertex of a custom region, `index` its place). In view pixels, like every handle. The furniture's `box` is the selected bone's segment box; with the Bone influence tool, its zone's bounding box (the 32 samples' or the region's; the segment box for an infinite zone). |

**Validation.**
- **R27** `staging.bones`, when present: an array of items, each with a non-empty `skeletonId`, a `colour` that is an
  RGBA8 (four integers 0-255), a `rootMarker` that is a point or null, `bones` items with a non-empty `boneId`, a `parentBoneId` that is a string or null, two points and a
  boolean `selected`, and `zones` items with a `boneId` and at least three points.
- **R12** reads, for an answer of form 1.9 or later: a handle's `kind` is one of `corner`, `side`, `skew`, `rotate`,
  `boneRoot`, `boneTip`, `zoneLength`, `zoneWidth`, `regionVertex`.

**Meaning for the window** (C6.3b): it draws each bone as a tapered segment from root to tip in the skeleton's bone
colour (05 §13.6), the selected one accented, the root marker as a cross, the zones as outlines. A press goes to the
kernel, which picks in this order:
1. a handle of the active bone tool;
2. a bone's tip, then its body (within 4 view pixels of the segment);
3. empty space.

### 19.5 Golden corpus

One valid Camera answer of form 1.9 with a ready skin entry and its skeleton (`camera-1.9-skin.json`). One with a
pending entry (`camera-1.9-skin-pending.json`), one with a too-large entry (`camera-1.9-skin-too-large.json`). One with the bone overlay and a bone tool's furniture
(`camera-1.9-bones.json`). One with an outline entry's deformed outline (`camera-1.9-skin-outline.json`, §19.7). One
corrupt answer per rule R24-R28.

## 20. Form 1.10: the Edit Texture tool's manipulated object (M7 C7.1a; design note M7-design-edit-texture §5)

`sceneForm` is `"1.10"` from M7 C7.1a. 03 §8.7 shows a manipulator on the gradient- or texture-filled object the Edit
Texture tool selected. The kernel holds which object it is (the front-most such object of the drawing selection) and
its matrix; this form carries both, so the window draws the handles from the kernel's state and keeps no copy.

### 20.1 Member added

| Member | Type | Meaning |
|---|---|---|
| `fillMapping` | object | Drawing and Camera views, while Edit Texture is the active tool and the current drawing's selection holds an object whose fill is a linear gradient, a radial gradient or a texture; else absent. `{drawingId: string, objectId: string, kind: "linearGradient"\|"radialGradient"\|"texture", matrix: matrix, locked: bool}`. `objectId` is the object's local id (a zone, a brush stroke or a pencil line). `matrix` maps unit space to drawing units, as `colour.fillMapping.get` answers it. `locked`: the drawing is locked. |

### 20.2 Meaning for the window (C7.1b)

- **Handles.** The handle points are unit points through `matrix` (design note §4): linear `(0, 0.5)` and `(1, 0.5)`;
  radial `(0.5, 0.5)`, `(1, 0.5)` and `(0.5, 1)`; texture the four corners and four side midpoints of the unit
  square. The window draws them and the frame; it computes no matrix of its own. A Camera view maps drawing units to
  view pixels as it maps the drawing's ink.
- **Locked.** The manipulator is drawn grey; a handle drag is refused at the release with `drawing.locked`.
- **A press.** The window records it with the host call `fill_press {view, x, y, modifiers?}`, which answers `{grabId,
  handle, objectId}` (`handle` is `{handle, index?}` or null). It sends the gesture at the release with the grab id
  (`pointer_in_window_grab`); `scene_abort` drops a press (Escape, a lost capture).
- **The preview.** `fill_preview {grabId, x, y, samples?}` answers `{commandId, matrix}`: the command a release at the
  point would send (null for none) and the object's matrix after it, from a dry run of that command. The window draws
  the handles of that matrix while the pointer is down; the released matrix is the last previewed one.
- **The fill follows the handles** (ruling G-28 item 3). With `M` the matrix of the scene answer and `H` the previewed
  one, every gradient or texture record of `drawingId`, at the revision shown when the pointer went down, whose tag is
  `objectId`'s (§4.6) is drawn through `inverse(H) · M · D`, `D` its own drawing → unit matrix. A payload of another
  revision draws its own matrices, so the held picture gives way to the committed one in the frame that draws it.
- **Tolerance.** The fill is drawn as §4.3 and §4.5 say, each with its tolerance.

### 20.3 Validation (the window's `parseSceneAnswer`, C7.1b)

- **R29** `fillMapping`, when present: non-empty `drawingId` and `objectId`, a `kind` of the three, a `matrix` of six
  finite numbers, a boolean `locked`; the form is 1.10 or later.

Form 1.10 changes the form: a 1.9 reader would show no manipulator for a selected gradient. The window reads the
member from C7.1b; until then it ignores it (R1). The golden corpus gains one Drawing answer with each kind in C7.1b.

## 21. A drawing's own colour entries (M7 C7.1a fix round 3; ruling G-16 item 6; no new form)

A colour no palette defines is drawn from the recovery copy of the drawing that uses it (M7 design note 1 §8). Two
drawings may hold different copies of one colour, and the final renderer draws each in its own. The scene answer's
`colours` therefore also holds, for every shown drawing with a solid copy of such a colour, the key
`<drawingId>/<colourId>` with that drawing's value. A colour id has no `/`, so no such key is a colour id.

- **Meaning for the window.** A solid slot of a drawing takes `colours["<drawingId>/<colourId>"]` when present, else
  `colours[<colourId>]` (`slotValueOf`, both back ends). The plain key keeps the first drawing's copy, for readers of
  the colour alone (the brush cursor's ink).
- **Older readers.** A reader that does not know the rule draws every drawing in the plain key's value, as before; the
  keys are valid colour-table entries (RGBA8), so no answer is refused.
- **Tests.** `c71_colour` `missing_render::two_drawings_with_different_copies_each_draw_their_own` (two drawings, the
  canvas entries and the final renderer's pictures per drawing); Vitest `gradientStops.test.ts` (the lookup order).

## 22. The scene's styles (M7 C7.1b fix round; ruling G-27 item 1; no new form)

A colour is drawn in the style the scene shown selects for its palette (03 §1.5, lines 116-119), else in the palette's
first style. One kernel function resolves it (`colour_model::styles_in`) for the final renderer, every view's scene
answer (`colours`), a drawing's payload (its gradient stops and mean colours, onion skin and light table drawings
included) and a skin's payload. The current scene is the scene shown in every view.

- **`paletteStamp`** covers every palette's styles and swatches by their revisions, and the style each palette is drawn
  in. So another style chosen for the scene, its undo and redo, and a change to a scene with other styles each give
  another stamp, though a change of scene changes nothing in the document. The same styles give the same stamp again.
  A style chosen for a scene not shown leaves the stamp. It stays under 2^53.
- **Reader.** A payload holding a gradient or texture slot is current only while the scene answer's stamp is the stamp
  of the answer it was asked for. A payload that was on its way while the stamp changed is asked for again.
- **A skin's `stamp`** (§18, §19.1) hashes the same palette stamp, so it changes with the scene's style too.
- **Tests.** `c71_colour` `scene_styles` (a solid, a linear, a radial and a texture fill and a skin, in the Drawing and
  Camera views, against the export); `model.test.ts` (the payload on its way).

## 23. An image's pixels: TTIM 1 and `canvas_image` (M7 C7.1b fix round; ruling G-28 item 3)

A texture mesh names its image (§4.5). The window asks the host for the pixels once, with the host command
`canvas_image {image, maxSide}`: the image entry's id, and the longest side in pixels the canvas takes. The answer is
binary:

| Offset | Size | Type | Field | Meaning |
|---|---|---|---|---|
| 0 | 4 | `bytes[4]` | magic | the ASCII bytes `TTIM` |
| 4 | 2 | `u16` | version | 1; a reader refuses any other |
| 6 | 2 | `u16` | reserved | |
| 8 | 4 | `u32` | width `W` | at least 1 |
| 12 | 4 | `u32` | height `H` | at least 1 |
| 16 | 4 × `W` × `H` | `u8` | pixels | red, green, blue, alpha, premultiplied; rows from the image's first |

- **Size.** The image's own when its longer side is at most `maxSide` (0 counts as 1), else both sides reduced by one
  factor to that side, each at least 1. A pixel of a reduced image is the premultiplied mean of the image's pixels it
  covers. A reduced image has no pixel tolerance against the final renderer.
- **Refusals.** `no.project`; `ref.notFound` with `details.ref` for an id the project holds no readable image of, the
  bounds of the final renderer's texture reads included. The document thread hands out the project's blob store only;
  reading, decoding and reducing run on the host's worker.
- **The canvas's cache.** One GPU texture for each image a resident drawing uses, dropped with the last of them. The
  side asked for is the least of the device's largest, `display.bitmapPreviewMaxSize` when it is set, and the side at
  which all images of the view stay within 256 MiB (halved until it fits).
- **Not sent.** A bitmap node (§4.4) and a skin's texture fill and bitmaps (§18.2) are still drawn in their mean colour
  (SI-137).
- **Tests.** `c71_colour` `view_paints` (payloads against `colour.fillMapping.get`, sizes at and past the bound, unknown
  images); `canvas_image.rs`'s own; Vitest `textureCache.test.ts`; on pixels, `scripts/c71b-fill-hold.py`.

## 24. Form 1.11: the picture with its effects (M7 C7.2b; design note M7-design-effects-window §7; ruling G-30)

`sceneForm` is `"1.11"` from M7 C7.2b. The Camera view's answer gains the tree of what is drawn, written from the same
list the final renderer draws, before anything outside the camera's frame is dropped (the view shows the table around
the frame).

### 24.1 Members added

| Member | Type | Meaning |
|---|---|---|
| `draws` | array of draws | Camera view: the whole picture, back to front. Absent when no effect changes it: the window then draws `entries` as before. |
| `drawsLimit` | `"effectNesting"` \| `"draws"` | Effects act and the answer cannot hold their tree: scopes nested deeper than 32, or more than 65,536 draws. Never beside `draws`. |
| `entries[].effectOnly` | `true`, else absent | The entry shapes a clip, or only its shadow is shown. It is drawn where `draws` says so, and not at all without `draws`. |

A draw is one of:

| Form | Members |
|---|---|
| an entry | `entry`: an index of `entries`; `copy`, for a shadow's copy: `[{effectId, plane}]`, the shadows around it, the innermost first; `colour`, when it changes something: `{mult: [4], add: [4]}`, red, green, blue, alpha |
| the current drawing's place | `current: true`; `copy` and `colour` as an entry's. The current element under effects while it is empty at the frame or has no drawing there: it is no entry, and nothing is drawn at its place but the ink a tool holds (ruling G-46 item 2) |
| `scope: "clip"` | `effectId`, `inverted`, `mask: [draw]`, `draws: [draw]` |
| `scope: "flatten"` | `effectId`, `colour`, `draws` |
| `scope: "blur"` | `effectId`, `radius` in camera output pixels, `angle?` in degrees (0 = east, counter-clockwise; absent: in all directions), `draws` |
| `scope: "shadowPass"` | `effectId`, `matrix` (the shadow's transform in the effect's own space, fields), `rgb: [3]`, `opacity` 0 to 1, `draws` |
| `particles` | a particle block at the frame, from form 1.12 (§25.1) |

### 24.2 Meaning for the window

- **The order is `draws`'s.** The kernel has already brought the current drawing forward when `overlays.currentOnTop` is
  set: the outermost part that holds it moves to the end, whole. Entries with `outline` are not in `draws`; they are
  drawn after it, as before.
- **A colour:** `c × mult + add` on the straight colour, 0 to 255, after a gradient or a texture gave it, and nothing
  at alpha 0. Then the entry's own `opacity`, which is the display's. Inside a `mask` the entry's `opacity` counts as 1.
- **A copy** is drawn through `P × M × P⁻¹` after the entry's own matrix, for each item of `copy` in turn: `P` its
  `plane`, which maps the effect's own space in fields, at the copied element's depth, to camera output pixels, and `M` the
  `matrix` of the `shadowPass` it names. A skin's copy is the same deformed payload through the same map.
- **A scope** is drawn as the final renderer draws it (`crates/render/src/scope.rs`): the parts into an image of their
  own, the operation on that image, the image over what is below it.
- **Without `draws`, with `drawsLimit`,** the final renderer refuses the scene too. The view draws the entries that are not
  `effectOnly` and says that effects are not shown.

### 24.3 Validation (the window's `parseSceneAnswer`)

- **R30** `draws`, `drawsLimit` and `effectOnly` only in a Camera view answer of form 1.11 or later, never `draws` with
  `drawsLimit`; `drawsLimit` one of its two values.
- **R31** An entry's draw: `entry` an index of `entries` whose item is no outline; `copy` names exactly the shadows
  around the draw, the innermost first, each `plane` six finite numbers with a non-zero determinant; `colour` with `mult` in 0
  to 1 and `add` in -255 to 255. The current drawing's place: `current` is `true`, without `entry`; `copy` and `colour` by
  the same rule; and no entry that is no outline has the role `current`.
- **R32** A scope: a known `scope`, a non-empty `effectId`, a boolean `inverted`, `radius` in 0 to 100, a finite `angle`, `rgb`
  three integers in 0 to 255, `opacity` in 0 to 1, `matrix` six finite numbers with a non-zero determinant; nested at
  most 32 deep; at most 65,536 draws in all, scopes included.
- **R33** Every entry that is no outline and not `effectOnly` is drawn in place once; one that is `effectOnly` is never
  drawn outside a mask or a shadow.
- **R34** `staging.shadow` (§24.7) only in a Camera view answer of form 1.11 or later, with `furniture` `null`: a non-empty
  `effectId`, `matrix` and `plane` six finite numbers with a non-zero determinant, `bounds` with the least before the greatest, four
  `corners`, at most ten `handles`, each a known `kind` with an `index` of it.

### 24.4 Golden corpus

In `desktop/src/canvas/testdata/scene/`. The kernel writes `valid/camera-1.11-effects.json` (a clip under a shadow, a blur and a
flatten, a drawing with a colour of its own beside them), `camera-1.11-blur-line.json` and `camera-1.11-skin-shadow.json`
(`c72b_window`, `TT_UPDATE_GOLDEN=1`), and fails when its answers are no longer theirs. `camera-1.11-limit.json` is the
first one with `drawsLimit` for `draws`. The particles' are §25.5's.
`camera-1.11-first-stroke.json` is the kernel's answer for an empty current drawing under a shadow and a clip. The files
`corrupt/R30-*` to `R34-*` each break one part of those rules (`camera-1.11-shadow-handles.json` is R34's valid answer; `corrupt/R35-opening.json` is §24.8's); `scene.test.ts` names the field each is refused for.

### 24.5 When the view does not draw the tree itself

A view whose scopes need more than 256 MiB of images, or more than its device gives, or that a software context draws too
slowly, draws the final renderer's picture in place of the entries and the tree, over the background and a grid under the
drawings, under the outline entries, a grid over them and the overlays. The kernel sends the same scene answer; the window decides
(design note M7-design-effects-window §7.4) and says so in the view.

### 24.6 `canvas_picture`: the final renderer's picture of a Camera view (TTPX)

Request, the host command's `json`: `{viewId, width, height, scale}`. `width` and `height` are the canvas in device pixels, 1 to
8,192 each; `scale` the device pixels of one view unit, 0.05 to 16. The picture is what `inspect.screenshot` draws of the view without its window:
the scene answer's frame through its camera, effects as the view has them, a drag's held value (`fx_preview`) in it.

Binary, little-endian:

| Offset | Type | Field |
|---|---|---|
| 0 | 4 bytes | `TTPX` |
| 4 | u32 | version, 1 |
| 8 | u64 | engine generation, as in the scene answer |
| 16 | u64 | `documentRev` the picture was made from |
| 24 | u32 | the frame shown |
| 28 | u32 | width |
| 32 | u32 | height |
| 36 | u32 | 0 (§25.9 has flags here) |
| 40 | width × height × 4 bytes | RGBA, 8 bits a channel, premultiplied, on nothing; the first row on top |

Refusals: `arg.invalid` (a member out of its range, or a view that is no Camera view), `view.notFound`, `canvas.stale` (the view has asked for
a newer picture: one request of a view is made at a time, the newest), `limit.exceeded` (the renderer's own), `command.timeout`.

### 24.7 `staging.shadow`: a Drop Shadow's handles

Present in a Camera view's answer when the Transform tool acts and the current element is an unlocked Drop Shadow that acts at the
frame; `staging.furniture` is then `null`, because the shadow's box stands in the selection's place. Absent otherwise.

| Member | Type | Meaning |
|---|---|---|
| `effectId` | string | the Drop Shadow |
| `matrix` | 6 numbers | its transform in the effect's own space, in fields: the `matrix` of its `shadowPass` |
| `plane` | 6 numbers | the effect's own space at the depth of its origin → camera output pixels |
| `bounds` | 4 numbers | the elements' box in that space before the transform: left, bottom, right, top |
| `corners` | 4 points | the box's corners in view pixels: top-left, top-right, bottom-right, bottom-left |
| `handles` | array | `{kind, index, at}` in view pixels: `corner` 0 to 3 as `corners`, `side` 0 to 3 from the top clockwise, `skew` 0 (the top) and 1 (the right). Those of an axis without length are left out |

A press answers `{kind: "shadow", effectId, handle, index}`, `handle` also `inside`. A drag is one map in the effect's own space: the
pointer's way through the inverse of `plane`, then `shadow_gesture::dragged`. The window's `shadowDrag.ts` is the same map, and
draws the held shadow by putting the new matrix in the `shadowPass` of the same `effectId`, so each copy keeps its own `plane`.
An axis stops at a length of 0.01.

### 24.8 `opening`: which opening of which project (ruling G-47 item 1)

A revision is the project's own, and a file opened again starts at the revision it was saved at. The ids an engine makes follow
from the project and its revision. So two saves of one project that went different ways hold the same ids at the same
revisions with other content, and neither a revision nor an id with a revision says which project an answer is of.

| Member | Type | Meaning |
|---|---|---|
| `opening` | unsigned 64-bit integer | The number of the project's opening. Each project that is made or opened takes the next one, the same file again too; none is used twice while the engine runs. 0 without a project |

- **R35** `opening`, when present, is an unsigned 64-bit integer. The host writes it beside `buildSeq` in every answer.
- **Meaning for the window:** of two answers of the same generation, the one with the lower `opening` is older, whatever
  its revision; §16.2's order holds within one opening. The first answer of a higher opening ends everything the canvas
  holds: drawings, skins, pictures, a held preview, a gesture. A drawing asked for before that is dropped when it arrives.
  Whatever the window keeps by a revision is kept by the opening too, or ends with the notices `project.opened` and
  `project.closed`.
- **The window's reads** (ruling G-51 item 2): a command's answer carries no `opening`. So the two notices end every read of
  a project that is under way in the window: its answer is not shown, and the read that follows starts without waiting for it
  (`state/readGate.ts`, told by the engine mirror before any surface hears the notice). Every surface that shows a project reads it again
  at the notice. A read of what is no project's (a preference, an effect type, the application's presets) is kept.

## 25. Form 1.12: particles in the picture (M7 C7.3b; design note M7-design-particles-window §3)

`sceneForm` is `"1.12"` from M7 C7.3b. A particle block at the answer's frame is one draw of `draws` (§24.1). The answer says
which particles are shown, never where each is: the window asks for the places by the draw's stamp, so an answer is as fast
with particles as without.

### 25.1 The draw

`{particles: {effectId, blockId, stamp, sprites, opacity, background?}, copy?, colour?}`

| Member | Type | Meaning |
|---|---|---|
| `effectId`, `blockId` | strings | the particle effect and the block the frame lies in |
| `stamp` | 16 lower-case hexadecimal digits | what the places depend on: the block's whole input, the frame, the way from the effect's space to the camera's output pixels, and for a shatter the artwork. Equal stamps have equal places |
| `sprites` | 16 lower-case hexadecimal digits | what the sprites' pictures depend on: the set with the project's values of its colours, or the attached drawings' revisions with the project's colours, and for a shatter its pieces |
| `opacity` | number, 0 to 1 | the display's, as an entry's |
| `background` | 2 colours, else absent | the sky behind the block, over the whole frame: RGBA8 at the top and at the bottom, linear between. Absent in a shadow's copy |
| `copy` | as an entry's (§24.1) | the shadows around the draw, the innermost first. The places of `stamp` **have gone through them already**; the planes, at the depth of the effect's origin, let the window move the places while a shadow is dragged |
| `colour` | as an entry's | applied to each sprite after its own colours |

An effect without a block at the frame, or whose block shows no particle there, has no draw. The kernel sends no count: it knows one
only after a simulation, and an answer does not wait for one.

### 25.2 `canvas_particles`: where the particles are

Request, the host command's `json`: `{viewId, stamps, opening, generation}`. `stamps` are those of the view's scene answer, at most 64;
`opening` and `generation` are the answer's own. Only the window's host has the read; an agent reads the same particles through
`fx.particles.get`.

The kernel keeps what the view's last two answers were made from, so a stamp can be asked for after a newer answer, also when the
document has changed. The simulation runs off the document's thread; an edit does not wait for it.

A request steps its blocks itself while that takes at most 750,000 steps of a particle (one a frame and one a particle the block may hold, from the
nearest state kept). What is further is `pending`: the kernel simulates it in a job (`fx.simulation.run` among the jobs), one for a view, and one
for all views that need the same. **The job is the view's**: no action, no undo step. It goes on while the view's answers show the block at a frame that it
passes or goes on to, and its requests name it, so a request names every block that is missing. It ends with another need, with the effect, the effects' switch, the view's window and the project. After a person
cancels it the block is `cancelled` until the view needs another simulation or another frame of it.

A request never steps more than that itself (ruling G-63 item 1): it steps from a state it holds from the moment it counted, whatever the kept
states lose meanwhile. A job's end holds the state of each frame a view asked for, past the bound of the kept states and counted apart, until no
view needs it; the requests that follow take it with no step. A frame the job did not reach is like any other: the request steps it within its bound and a job beyond it (ruling G-66 item 2). A frame whose one
state is over that bound by itself is refused (state 1) with its reason, and no job starts for it again until the view needs another.

While a scene plays, an answer for a Camera view has the particles of the next frame stepped beside it, and the first frame of a block that
begins within 24 frames, the range's first one included when it plays again.

Refusals: `canvas.stale` (another engine or opening, a stamp of neither of the two answers, or a newer request of the same
view has taken this one's place), `arg.invalid` (a stamp that is not 16 such digits, or more than 64 of them), `limit.exceeded` (more than
65,536 places in all), `command.timeout`.

### 25.3 TTPP, the answer

Binary, little-endian:

| Offset | Type | Field |
|---|---|---|
| 0 | 4 bytes | `TTPP` |
| 4 | u32 | version, 1 |
| 8 | u64 | engine generation |
| 16 | u64 | opening |
| 24 | u32 | blocks, *b* |
| 28 | u32 | places in all, *p* |
| 32 | u64 | bytes in all |
| 40 | *b* × 24 bytes | the blocks, in the order asked for |
| 40 + 24*b* | *p* × 32 bytes | the places, block after block |
| then | bytes | the texts, UTF-8, block after block |

A block: `stamp` u64; `state` u32; `count` u32, its places, or the bytes of its text; `offset` u64, where they begin.

| State | Its text |
|---|---|
| 0: places | none |
| 1: refused | why; the final renderer refuses the block for the same reason |
| 2: pending | the id of the job that simulates it |
| 3: cancelled | none, `count` 0 |

A place:

| Offset | Type | Field |
|---|---|---|
| 0 | 6 × f32 | the sprite's own space, drawing units about its middle, to the camera's output pixels |
| 24 | f32 | `nearer`: the depth of the effect's origin over the place's own; 0 when that origin is not in front of the camera |
| 28 | u16 | the sprite: its number in the artwork |
| 30 | u16 | the opacity, 65,535 whole |

The places are in the order the final renderer draws them. A held move of the effect that carries a point `p` at its origin's
depth to `A(p - C) + C + t`, with `C` the middle of the frame, carries a place `p` to `A(p - C) + C + nearer × t`.

### 25.4 Validation

- **R36** A particle draw: only in an answer of form 1.12 or later, beside no `entry`; a non-empty `effectId` and `blockId`; `stamp` and
  `sprites` 16 lower-case hexadecimal digits; `opacity` in 0 to 1; `background` two colours of four integers in 0 to 255; `copy` and
  `colour` by R31.
- **R37** `staging.carried` (§25.8): only in a Camera view answer of form 1.12 or later; each item a non-empty `nodeId`, a `pivot` of two
  finite numbers and at most 100,000 `elements`, each a non-empty `elementId` and a positive `nearer`.
- `decodePlaces` refuses a payload whose magic, version, counts, offsets or length are not those of §25.3.

### 25.5 Golden corpus

The kernel writes `testdata/scene/valid/camera-1.12-particles.json` (a block on a sky, with a colour, and its shadow) and the answer to
its two stamps, `testdata/places.ttpp`, and its artwork at step -4, lowered from -3 to 40,000 bytes, `testdata/sheet.ttsp` (`c73b_window`, `TT_UPDATE_GOLDEN=1`).
`corrupt/R36-*` each break one part of R36. `valid/camera-1.12-carried.json` is the kernel's too (`c73b_carried`), and `corrupt/R37-*` break R37.

### 25.6 `canvas_sprites` and TTSP: the sprites' pictures

Request, the host command's `json`: `{viewId, sprites, step, mostBytes, held?, opening, generation}`. `sprites` is a draw's. `step` is -20 to 20: the
pictures have the square root of two to that power texels a drawing unit. `mostBytes` is 1 to 67,108,864: the kernel lowers the step, one at a
time, until the pixels fit it and a side of 4,096. Refusals as §25.2; `limit.exceeded` when no step fits. The newest request of a view for an
artwork ends the older one, and the kernel keeps no picture.

`held` are the colours being chosen in the colour editor, at most 16 `{colour, value}`, a value as a swatch has it (`{rgba}` or `{stops}`). The
scene's own drawings are drawn in them as the release would make them; a value of another kind than its swatch's changes nothing.

The final renderer draws every sprite of the artwork once, for a shatter every piece, about its own origin, into one image with three halvings,
each drawn anew and not averaged. Binary, little-endian:

| Offset | Type | Field |
|---|---|---|
| 0 | 4 bytes | `TTSP` |
| 4 | u32 | version, 1 |
| 8 | u64 | engine generation |
| 16 | u64 | opening |
| 24 | u64 | the artwork, as a draw's `sprites` |
| 32 | i32 | the step it has |
| 36 | u32 | flags: 1 it is soft, nothing in it is finer than a gradient that ends clear; 2 the sprites are the scene's own drawings |
| 40 | 2 x u32 | width and height, multiples of 8, at most 4,096 |
| 48 | u32 | levels, 4 |
| 52 | u32 | sprites, *s* |
| 56 | u64 | bytes in all |
| 64 | *s* x 16 bytes | the cells: left, top, width, height (u16 each, multiples of 8, the margin of 16 texels included, so a side is at least 40; all 0, the origin too, for a sprite that draws nothing), then the sprite's origin in texels (2 x f32) |
| then | bytes | the levels, each half the size of the one before, RGBA8 premultiplied, the first row on top |

`decodeSheet` refuses a payload whose magic, version, bounds, cells or length are not these: a cell off the grid of 8, outside the sheet, with
one side 0 and the other not, a drawing's under 40 texels a side, or one that draws nothing with anything but 0 in it (ruling G-63 item 3).

### 25.7 How a canvas draws a block

1. **The size.** The view asks for the step that gives the largest place in the frame, after the view's zoom, 2 texels a device pixel or a little
   more, for a soft artwork half a texel. The first request for an artwork takes at most 4 MiB, so that something right is there at once; a second
   with the whole bound follows where that was too little. It goes up a step when it must and down only after two.
2. **A place** is a quad of its sprite's cell, through its `transform`, in the answer's order, all of a block in one instanced call.
   A mirrored place turns its quad over; nothing is culled.
3. **A pixel** reads the level `clamp(floor(log2(d / 2)), 0, 3)`, where `d` is the texels a device pixel along the place's longest way, four times
   between the texels, a quarter of a pixel from its middle each way, inside the cell.
4. **The colour** of the draw applies to what was read, on the straight colour, then the place's opacity multiplies it.
   A quad ends 1.1 device pixels and 1.5 texels of the level it reads outside its sprite, so that a pixel its border only touches has nothing to show,
   with antialiasing and without; a read past the cell stays at its clear rim.
5. **The sky** is the draw's two colours, linear from the top of the frame to its bottom, and goes past the edges.

**Until the places are here** the canvas keeps the frame it has, for 100 ms at most; then it shows the scene with the last places of the same
block, artwork and camera size, and nothing for a block that has none. The sky shows at once. A pending or cancelled block does not make the scene
wait. The view asks for a pending one again every 50 ms, and for a cancelled one with its next answer. While the shown scene lacks a block's own places or pictures a notice line
says which of these it is ("Particles: frame 900 is being simulated"), and it goes with its cause.

**A colour being chosen.** While the colour editor holds a value, the view asks again for the pictures of the artworks that are the scene's own
drawings, with `held`, one request an artwork at a time and the newest value next. Let go, they stay 250 ms: the release made an artwork of its own,
and without one the committed colours are asked for.

**Memory.** The pictures count with the images of the scopes (§24.5) against one bound of 256 MiB; those shown longest ago go first. When they
do not fit, when the largest place has less than half a texel a pixel (a soft artwork's an eighth), or when a scene has more places than one
answer holds, the view shows the final renderer's picture (§24.6) and says why.

**Where it may differ from the final renderer** (ruling G-58, Q19). A Colour Transform without flatten multiplies a particle's opacity once, in both.
One with an `addAlpha` other than 0 stays with each paint of a sprite in the final renderer, as it does for a drawing; a canvas applies it to the
picture of the whole sprite. So the two differ where paints of one sprite overlap, and at edges, which a canvas sees as partly clear paint. The pixel row
of `scripts/c72b-effect-views.py` measures that case; flatten makes both the same.

### 25.8 `staging.carried`: what the selection carries

Present in a Camera view's answer when a selected, unlocked node that does not carry the current camera has elements under it: for each such
node `{nodeId, pivot, elements}`, `pivot` its pivot in view pixels, `elements` a list of `{elementId, nearer}`: every element below it, at any depth
of the hierarchy, that the answer draws, and every particle effect and Drop Shadow. `nearer` is the depth of the node's origin over that of the
element's. At most 100,000 elements in all.

A held move of the node shows them before the release. With `p -> A(p - M) + M + t` the move on the screen at the depth of the node, `M` the middle of
the frame, an element goes by `A(p - M) + M + nearer t`, and a place of its particles by the same with its own `nearer` on top, as §25.2 has it. A shadow in the
list takes its map with it: the copy is made in the space that moved. With no drawing in the selection the box of the drag is `furniture.box`.

The box of a Drop Shadow's handles (§24.7) is that of its drawings; a shadow of particles alone, which have no box, has the camera's frame.

### 25.9 `preview_picture`: a kept frame of the effect preview (TTPX)

Request, the host command's `json`: `{frame, size}`: a frame of the current scene, 1 to 100,000, and `quarter`, `half` or `full`. The answer is the
picture that `fx.preview.frame.get` gives an agent as a PNG, not encoded. Nothing is rendered for it.

The form is §24.6's, with the member at 36, which is 0 there, as flags:

| Flag | Meaning |
|---|---|
| 1 | a kept picture: RGBA, 8 bits a channel, **not** premultiplied, over the scene's background |
| 2 | none is kept of this frame in this size: no pixels follow, and the width and height are those a render would have |

Any other value is refused. `documentRev` is the document's when the picture was read; a commit that reaches the scene drops its kept
pictures (`fx.preview.invalidated`), so a kept one is always of the document as it is.

Refusals: `arg.invalid`, `project.none`, `fx.previewSizeUnavailable` (a picture of this size cannot be made or kept), `command.timeout`.

// A view's composition as `canvas_scene` answers it: the scene answer of docs/canvas-format.md §11-§12, form 1.3 (the
// Drawing view, M4 C4.2b; the Camera view, M4 C4.3; the Contour Editor's overlay, M4 C4.4b; the Rust type is
// `tt_executor::canvas::Scene`; the Top and Side views and the staging overlays, M6 C6.1, §12). Validated here, rules
// R1-R10 of §11.5 and R11-R14 of §12.3 included (R7: every member with a domain is
// checked against it): a malformed answer is refused, never half-applied.
//
// 64-bit identities (the engine generation and drawing revisions, u64 in Rust) are carried exactly as `bigint`
// (docs/canvas-format.md §6): the host's JSON is parsed losslessly (`parseWireJson`), and an integer the parser kept
// as a number is converted. Coordinates and opacities stay floating numbers.

import {
  orthoCamerasOf,
  orthoOf,
  segmentsOf,
  stampOf,
  toViewPixels,
  stagingOf,
  type PlaneParts,
  type SceneOrtho,
  type SceneOrthoCamera,
  type SceneSegment,
  type StagingOverlay,
} from './sceneStaging';
import type { Anchor6, SceneContours } from './contour';
import { drawsLimitOf, drawsOf, type DrawsLimit, type SceneDraw } from './sceneDraws';
import type { Box, Pt, SceneSelection } from './selection';

export type Rgba = [number, number, number, number];

export interface SceneEntry {
  drawingId: string;
  /** The drawing's revision (u64, exact). */
  rev: bigint;
  role: 'current' | 'onion' | 'autoLight' | 'staticUnder' | 'staticOver';
  /** Coverage multiplier 0-1 (SI-139). */
  opacity: number;
  /** A tint replacing the colour (SI-139), or null. */
  tint: Rgba | null;
  shade: boolean;
  outline: boolean;
  /** Camera view: the element this occurrence draws (§11.3). */
  elementId?: string;
  /** Camera view: drawing units → camera output pixels, the final renderer's plane matrix (§11.3); a skin entry's too,
   *  in every state (its undeformed placement, form 1.9 as amended by F-127 item 6, §19.1). */
  matrix?: Matrix;
  /** Form 1.9 (§19.1): the entry is drawn deformed from its TTSK payload. */
  skin?: SceneSkin;
  /** Form 1.9 (§19.7; ruling F-126): an outline entry of a ready skin, drawn from its deformed outline at `pose`. */
  skinOutline?: SceneSkinOutline;
  /** Form 1.11 (§24.1): the entry shapes a clip, or only its shadow is shown; drawn where `draws` says so, never
   *  without it. */
  effectOnly?: true;
  /** The canvas model's choice for a ready skin entry (never on the wire; §19.2): the resident it draws and the matrix
   *  it draws it through. The payload of the entry's stamp through the skeleton's plane; a payload of an earlier stamp
   *  still held, with its own last matrices (F-130 item 1: never deformed by another stamp's D_i); or, while the payload
   *  loads or after it failed, the drawing's TTRD through `matrix`, undeformed. */
  drawn?: { key: string; matrix: Matrix };
}

/** A skin entry's payload key and state (form 1.9, §19.1). */
export interface SceneSkin {
  skeletonId: string;
  /** 16 lower-case hexadecimal digits. */
  stamp: string;
  state: 'ready' | 'pending' | 'cancelled' | 'tooLarge';
  /** A ready entry's skeleton plane (the parser copies it from `skeletons`): its deformed vertices, the skeleton's
   *  drawing units, are drawn through it (§19.1). */
  plane?: Matrix;
}

/** An outline entry's deformed outline (form 1.9, §19.7). */
export interface SceneSkinOutline {
  skeletonId: string;
  /** 16 lower-case hexadecimal digits: the skin's stamp and the frame's D_i. */
  pose: string;
  /** The skeleton's plane (the parser copies it from `skeletons`): the deformed outline is drawn through it. */
  plane: Matrix;
}

/** A skeleton with a ready skin entry (form 1.9, §19.1). */
export interface SceneSkeleton {
  id: string;
  /** The skeleton's drawing units → camera output pixels. */
  plane: Matrix;
  /** D_i per bone (05 §13.3 step 1), the skeleton's drawing units, in its payloads' bone order. */
  d: Matrix[];
}

/** An affine `[a, b, c, d, e, f]`: `(x, y) → (a x + c y + e, b x + d y + f)`. */
export type Matrix = [number, number, number, number, number, number];

/** The Camera view's camera (§11.2). */
export interface SceneCamera {
  elementId: string;
  /** Output size in pixels. */
  size: [number, number];
  /** Camera output pixels → view pixels. */
  cameraToView: Matrix;
}

/** The Camera view's overlays, in camera output pixels (§11.4). */
export interface SceneOverlays {
  cameraFrame: Box;
  pivots: Pt[];
  selectionBoxes: Box[];
  selectionUnion: Box | null;
  otherCameras: [Pt, Pt, Pt, Pt][];
  selectionDisplay: { outlineOnSelection: boolean; boxHighlighting: boolean; keepSelectionVisible: boolean };
  currentOnTop: boolean;
}

export interface SceneGrid {
  visible: boolean;
  type: 'normal' | 'field12' | 'field16';
  overlay: boolean;
}

export interface Scene {
  viewId: string;
  /** The document revision the scene was built at (u64, exact; C43B-R3S-02). `null` from an answer without it. */
  documentRev: bigint | null;
  /** The project's opening (docs/canvas-format.md §24.8, ruling G-47 item 1): a higher one is another project, or the same
   *  file opened again, whatever the revisions say. `null` in an answer without it. */
  opening: bigint | null;
  /** Form 1.7 (docs/canvas-format.md §16; ruling F-83 item 6): the engine's build order of its answers; `null` in an
   *  older form. Two answers of the same `documentRev` are ordered by it. */
  buildSeq: bigint | null;
  background: Rgba;
  grid: SceneGrid;
  entries: SceneEntry[];
  /** Solid colour id → RGBA. */
  colours: Record<string, Rgba>;
  paletteStamp: number;
  /** The current drawing's pivot (drawing units), or null (frame-loop note §7.1). */
  drawingPivot: Pt | null;
  /** The current drawing's selection, or null (frame-loop note §7.1). */
  selection: SceneSelection | null;
  /** The answer's form (§11.2): `1.0` when absent. */
  sceneForm: string;
  /** `drawing` (absent), `camera`, or (form 1.3) `top` or `side`. */
  viewType: 'drawing' | 'camera' | 'top' | 'side';
  /** Camera view: the scene frame shown. */
  frame: number | null;
  /** Camera view: the camera, `null` without a current camera (SI-147); `null` in the Drawing view too. */
  camera: SceneCamera | null;
  /** Camera view: the overlays; `null` in the Drawing view. */
  overlays: SceneOverlays | null;
  /** Form 1.2, both view types: the Contour Editor's overlay (§11.8); `null` when absent. */
  contours: SceneContours | null;
  /** Form 1.2, both view types: the Perspective or Reposition All tool's box (§11.9); `null` when absent. */
  toolBox: SceneToolBox | null;
  /** Form 1.10, Drawing and Camera views: the Edit Texture tool's manipulated object (§20); `null` when absent. */
  fillMapping?: SceneFillMapping | null;
  /** Form 1.2: the Text tool's edit session (§11.10); `null` without one. */
  textEdit: SceneTextEdit | null;
  /** Form 1.2: the current drawing's text boxes while the Text tool is active (§11.10); `null` otherwise. */
  textBoxes: SceneTextBox[] | null;
  /** The current colour (03 §2.4), for a canvas that mounts after it was chosen (D-85 item 2); `null` when absent. */
  currentColour?: string | null;
  /** Form 1.3, Top and Side views: the mapping, the elements edge-on and the cameras (§12.1); `null` elsewhere. */
  ortho?: SceneOrtho | null;
  segments?: SceneSegment[] | null;
  /** Form 1.4: the segments' stamp (Top, Side). */
  segmentsStamp?: string | null;
  cameras?: SceneOrthoCamera[] | null;
  /** Form 1.3, the scene views: the staging overlays and the tool's furniture (§12.2); `null` when absent. */
  staging?: StagingOverlay | null;
  /** Form 1.9, Camera view: the skeletons with a ready skin entry (§19.1); `null` when absent. */
  skeletons?: SceneSkeleton[] | null;
  /** Form 1.11, Camera view (§24): the picture with its effects, back to front; `null` when no effect changes it. */
  draws?: SceneDraw[] | null;
  /** Form 1.11 (§24.1): effects act and the answer cannot hold them; `null` otherwise. */
  drawsLimit?: DrawsLimit | null;
  /** Form 1.5, Top and Side: the geometry as the answer gave it, in plane units (§14), the overlay's anchored
   *  triangles built from it; `segments`, `cameras` and `staging` above are the same in view pixels. */
  plane?: PlaneParts | null;
}

/** The Text tool's edit session (§11.10), drawing units. */
export interface SceneTextEdit {
  /** The edited object's drawing (D-85 item 2; `''` from an answer without it). */
  drawingId: string;
  textId: string;
  viewId: string;
  anchor: number;
  caretIndex: number;
  /** The box: top-left, top-right, bottom-right, bottom-left. */
  quad: [Pt, Pt, Pt, Pt];
  /** The caret's top and bottom. */
  caret: [Pt, Pt];
  /** The highlight, one quad per line. */
  highlight: [Pt, Pt, Pt, Pt][];
  /** The width handles (left, right). */
  handles: [Pt, Pt];
  /** The run size at the caret (du). */
  size: number;
  /** The Text panel's values over the highlight or at the caret, `null` where they differ (D-85 item 2). */
  format: Record<string, unknown>;
}

/** A text box of the current drawing (§11.10). */
export interface SceneTextBox {
  textId: string;
  quad: [Pt, Pt, Pt, Pt];
}

/** The Perspective and Reposition All tools' box (§11.9), drawing units. */
export interface SceneToolBox {
  tool: 'perspective' | 'repositionAll';
  box: Box;
  locked: boolean;
  /** Perspective: the `mapping` option its gestures send. */
  mapping: 'auto' | 'projective' | 'bilinear';
}

/** Form 1.10 (§20): the Edit Texture tool's manipulated object, drawing units. */
export interface SceneFillMapping {
  drawingId: string;
  /** The object's local id (a zone, a brush stroke or a pencil line). */
  objectId: string;
  kind: 'linearGradient' | 'radialGradient' | 'texture';
  /** Unit space to drawing units (`colour.fillMapping.get`'s `matrix`). */
  matrix: Matrix;
  /** The drawing is locked: the manipulator is grey and a handle drag is refused. */
  locked: boolean;
}

export interface SceneAnswer {
  /** The engine generation (u64, exact). */
  generation: bigint;
  scene: Scene;
}

const ROLES = new Set(['current', 'onion', 'autoLight', 'staticUnder', 'staticOver']);
/** R7: the roles of a Camera view occurrence (§11.3). */
const CAMERA_ROLES = new Set(['current', 'staticUnder']);
const GRIDS = new Set(['normal', 'field12', 'field16']);

const obj = (v: unknown): Record<string, unknown> | null =>
  typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null;

function rgba(v: unknown, where: string): Rgba {
  if (Array.isArray(v) && v.length === 4 && v.every((c) => Number.isInteger(c) && c >= 0 && c <= 255)) {
    return v as Rgba;
  }
  throw new TypeError(`${where}: not an RGBA8 quadruple`);
}

function num(v: unknown, where: string): number {
  if (typeof v === 'number' && Number.isFinite(v)) return v;
  throw new TypeError(`${where}: not a finite number`);
}

/** R7: a number in 0-1 (an opacity, §11.3). */
function unit(v: unknown, where: string): number {
  const n = num(v, where);
  if (n < 0 || n > 1) throw new TypeError(`${where}: outside 0-1`);
  return n;
}

const U64_MAX = (1n << 64n) - 1n;

/** An unsigned 64-bit integer, exactly: a `bigint` in range, or a number that is a safe non-negative integer. */
export function u64(v: unknown, where: string): bigint {
  if (typeof v === 'bigint' && v >= 0n && v <= U64_MAX) return v;
  if (typeof v === 'number' && Number.isSafeInteger(v) && v >= 0) return BigInt(v);
  throw new TypeError(`${where}: not an unsigned 64-bit integer`);
}

function point(v: unknown, where: string): Pt {
  if (Array.isArray(v) && v.length === 2) return [num(v[0], where), num(v[1], where)];
  throw new TypeError(`${where}: not a point`);
}

function box(v: unknown, where: string): Box {
  if (Array.isArray(v) && v.length === 4)
    return [num(v[0], where), num(v[1], where), num(v[2], where), num(v[3], where)];
  throw new TypeError(`${where}: not a box`);
}

function list<T>(v: unknown, where: string, item: (x: unknown, w: string) => T): T[] {
  if (!Array.isArray(v)) throw new TypeError(`${where}: not an array`);
  return v.map((x: unknown, i) => item(x, `${where}/${String(i)}`));
}

/** D-7e: absent and `null` both mean nothing selected (a host before the selection overlay omits it). */
function selectionOf(v: unknown): SceneSelection | null {
  if (v === null || v === undefined) return null;
  const o = obj(v);
  if (!o) throw new TypeError('selection: not an object or null');
  return {
    objects: list(o['objects'], 'selection/objects', box),
    bounds: o['bounds'] === null ? null : box(o['bounds'], 'selection/bounds'),
    pivot: o['pivot'] === null ? null : point(o['pivot'], 'selection/pivot'),
    points: list(o['points'], 'selection/points', point),
  };
}

function bool(v: unknown, where: string): boolean {
  if (typeof v === 'boolean') return v;
  throw new TypeError(`${where}: not a boolean`);
}

function str(v: unknown, where: string): string {
  if (typeof v === 'string') return v;
  throw new TypeError(`${where}: not a string`);
}

function matrixOf(v: unknown, where: string): Matrix {
  if (Array.isArray(v) && v.length === 6) {
    const m = v.map((x: unknown, i) => num(x, `${where}/${String(i)}`)) as Matrix;
    if (m[0] * m[3] - m[1] * m[2] === 0) throw new TypeError(`${where}: a singular matrix`);
    return m;
  }
  throw new TypeError(`${where}: not a matrix`);
}

/** A box `[x0, y0, x1, y1]` with its minimum first (the overlays' boxes). */
export function orderedBox(v: unknown, where: string): Box {
  const b = box(v, where);
  if (!(b[0] <= b[2] && b[1] <= b[3])) throw new TypeError(`${where}: min above max`);
  return b;
}

function positiveInt(v: unknown, where: string): number {
  const n = num(v, where);
  if (!Number.isInteger(n) || n < 1) throw new TypeError(`${where}: not an integer of at least 1`);
  return n;
}

/** R3: the camera member of a Camera view answer. */
function cameraOf(v: unknown): SceneCamera | null {
  if (v === null) return null;
  const o = obj(v);
  if (!o) throw new TypeError('camera: not an object or null');
  const id = str(o['elementId'], 'camera.elementId');
  if (id === '') throw new TypeError('camera.elementId: empty');
  const size = o['size'];
  if (!Array.isArray(size) || size.length !== 2) throw new TypeError('camera.size: not two integers');
  return {
    elementId: id,
    size: [positiveInt(size[0], 'camera.size/0'), positiveInt(size[1], 'camera.size/1')],
    cameraToView: matrixOf(o['cameraToView'], 'camera.cameraToView'),
  };
}

/** R5: the overlays of a Camera view answer. */
function overlaysOf(v: unknown): SceneOverlays {
  const o = obj(v);
  if (!o) throw new TypeError('overlays: not an object');
  const d = obj(o['selectionDisplay']);
  if (!d) throw new TypeError('overlays.selectionDisplay: not an object');
  const corners = (x: unknown, w: string): [Pt, Pt, Pt, Pt] => {
    const pts = list(x, w, point);
    if (pts.length !== 4) throw new TypeError(`${w}: not four corners`);
    return pts as [Pt, Pt, Pt, Pt];
  };
  return {
    cameraFrame: orderedBox(o['cameraFrame'], 'overlays.cameraFrame'),
    pivots: list(o['pivots'], 'overlays.pivots', point),
    selectionBoxes: list(o['selectionBoxes'], 'overlays.selectionBoxes', orderedBox),
    selectionUnion:
      o['selectionUnion'] == null ? null : orderedBox(o['selectionUnion'], 'overlays.selectionUnion'),
    otherCameras: list(o['otherCameras'], 'overlays.otherCameras', corners),
    selectionDisplay: {
      outlineOnSelection: bool(d['outlineOnSelection'], 'overlays.selectionDisplay.outlineOnSelection'),
      boxHighlighting: bool(d['boxHighlighting'], 'overlays.selectionDisplay.boxHighlighting'),
      keepSelectionVisible: bool(d['keepSelectionVisible'], 'overlays.selectionDisplay.keepSelectionVisible'),
    },
    currentOnTop: bool(o['currentOnTop'], 'overlays.currentOnTop'),
  };
}

/** R8: the Contour Editor's overlay (§11.8). */
function contoursOf(v: unknown): SceneContours | null {
  if (v === undefined || v === null) return null;
  const o = obj(v);
  if (!o) throw new TypeError('contours: not an object');
  const drawingId = str(o['drawingId'], 'contours.drawingId');
  if (drawingId === '') throw new TypeError('contours.drawingId: empty');
  const strokes = list(o['strokes'], 'contours.strokes', (x, w) => {
    const s = obj(x);
    if (!s) throw new TypeError(`${w}: not an object`);
    const strokeId = str(s['strokeId'], `${w}/strokeId`);
    if (strokeId === '') throw new TypeError(`${w}/strokeId: empty`);
    const anchors = list(s['anchors'], `${w}/anchors`, (a, aw): Anchor6 => {
      if (!Array.isArray(a) || a.length !== 6) throw new TypeError(`${aw}: not six numbers`);
      return a.map((n: unknown, i) => num(n, `${aw}/${String(i)}`)) as Anchor6;
    });
    if (anchors.length === 0) throw new TypeError(`${w}/anchors: empty`);
    const partner = bool(s['partner'], `${w}/partner`);
    const selected = list(s['selected'], `${w}/selected`, (n, nw) => {
      if (typeof n !== 'number' || !Number.isInteger(n) || n < 0 || n >= anchors.length)
        throw new TypeError(`${nw}: not an anchor index`);
      return n;
    });
    if (selected.some((n, i) => i > 0 && n <= (selected[i - 1] ?? -1)))
      throw new TypeError(`${w}/selected: not ascending and distinct`);
    if (partner && selected.length > 0) throw new TypeError(`${w}/selected: a partner selects nothing`);
    return {
      strokeId,
      layer: str(s['layer'], `${w}/layer`),
      closed: bool(s['closed'], `${w}/closed`),
      partner,
      anchors,
      selected,
    };
  });
  return { drawingId, locked: bool(o['locked'], 'contours.locked'), strokes };
}

/** R29 (§20.3): `fillMapping`, in a Drawing or Camera view answer of form 1.10 or later: non-empty `drawingId` and
 *  `objectId`, a `kind` of the three, a `matrix` of six finite numbers, a boolean `locked`. */
export function fillMappingOf(v: unknown, orthographic: boolean, minor: number): SceneFillMapping | null {
  if (v === undefined || v === null) return null;
  if (orthographic || minor < 10)
    throw new TypeError('fillMapping: only in a Drawing or Camera view answer of form 1.10 or later');
  const o = obj(v);
  if (!o) throw new TypeError('fillMapping: not an object');
  const drawingId = str(o['drawingId'], 'fillMapping.drawingId');
  const objectId = str(o['objectId'], 'fillMapping.objectId');
  if (drawingId === '' || objectId === '') throw new TypeError('fillMapping: an empty id');
  const kind = str(o['kind'], 'fillMapping.kind');
  if (kind !== 'linearGradient' && kind !== 'radialGradient' && kind !== 'texture')
    throw new TypeError(`fillMapping.kind: unknown ${kind}`);
  return {
    drawingId,
    objectId,
    kind,
    matrix: matrixOf(o['matrix'], 'fillMapping.matrix'),
    locked: bool(o['locked'], 'fillMapping.locked'),
  };
}

/** R9: the Perspective and Reposition All tools' box (§11.9). */
function toolBoxOf(v: unknown): SceneToolBox | null {
  if (v === undefined || v === null) return null;
  const o = obj(v);
  if (!o) throw new TypeError('toolBox: not an object');
  const tool = str(o['tool'], 'toolBox.tool');
  if (tool !== 'perspective' && tool !== 'repositionAll')
    throw new TypeError(`toolBox.tool: unknown ${tool}`);
  const mapping = o['mapping'] === undefined ? 'auto' : str(o['mapping'], 'toolBox.mapping');
  if (mapping !== 'auto' && mapping !== 'projective' && mapping !== 'bilinear')
    throw new TypeError(`toolBox.mapping: unknown ${mapping}`);
  return {
    tool,
    box: orderedBox(o['box'], 'toolBox.box'),
    locked: bool(o['locked'], 'toolBox.locked'),
    mapping,
  };
}

function quadOf(v: unknown, where: string): [Pt, Pt, Pt, Pt] {
  const q = list(v, where, point);
  if (q.length !== 4) throw new TypeError(`${where}: not four points`);
  return q as [Pt, Pt, Pt, Pt];
}

function count(v: unknown, where: string): number {
  if (typeof v === 'number' && Number.isInteger(v) && v >= 0) return v;
  throw new TypeError(`${where}: not a code point position`);
}

/** R10: the Text tool's members (§11.10). */
function textEditOf(v: unknown): SceneTextEdit | null {
  if (v === undefined || v === null) return null;
  const o = obj(v);
  if (!o) throw new TypeError('textEdit: not an object');
  const textId = str(o['textId'], 'textEdit.textId');
  if (textId === '') throw new TypeError('textEdit.textId: empty');
  const caret = list(o['caret'], 'textEdit.caret', point);
  const handles = list(o['handles'], 'textEdit.handles', point);
  if (caret.length !== 2) throw new TypeError('textEdit.caret: not two points');
  if (handles.length !== 2) throw new TypeError('textEdit.handles: not two points');
  const size = num(o['size'], 'textEdit.size');
  if (size <= 0) throw new TypeError('textEdit.size: not positive');
  return {
    drawingId: typeof o['drawingId'] === 'string' ? o['drawingId'] : '',
    textId,
    viewId: str(o['viewId'], 'textEdit.viewId'),
    anchor: count(o['anchor'], 'textEdit.anchor'),
    caretIndex: count(o['caretIndex'], 'textEdit.caretIndex'),
    quad: quadOf(o['quad'], 'textEdit.quad'),
    caret: caret as [Pt, Pt],
    highlight: list(o['highlight'], 'textEdit.highlight', quadOf),
    handles: handles as [Pt, Pt],
    size,
    format: obj(o['format']) ?? {},
  };
}

function textBoxesOf(v: unknown): SceneTextBox[] | null {
  if (v === undefined || v === null) return null;
  return list(v, 'textBoxes', (x, w) => {
    const o = obj(x);
    if (!o) throw new TypeError(`${w}: not an object`);
    const textId = str(o['textId'], `${w}/textId`);
    if (textId === '') throw new TypeError(`${w}/textId: empty`);
    return { textId, quad: quadOf(o['quad'], `${w}/quad`) };
  });
}

/** The minor number of a `sceneForm` `1.<minor>` (validated by R1 first). */
function formMinor(form: string): number {
  return Number(form.split('.')[1] ?? '0');
}

/** The parts of the last answers the window holds (form 1.4, docs/canvas-format.md §13): each staging path by node, and
 *  the segments, as the answer sent them (with their stamps). */
export interface HeldParts {
  paths: Map<string, { stamp: string; item: unknown }>;
  segments: { stamp: string; list: unknown } | null;
}

/** The `known` member of a request: the stamps of the parts held (§13.1). */
export function knownOf(held: HeldParts): Record<string, unknown> {
  const paths: Record<string, string> = {};
  for (const [node, p] of held.paths) paths[node] = p.stamp;
  return held.segments ? { paths, segments: held.segments.stamp } : { paths };
}

/** A form 1.4 answer with its kept parts replaced by the held parts they stand for (§13.2), ready for
 *  `parseSceneAnswer` (R15 then checks the assembled lists). R16: a kept part the window does not hold refuses the answer
 *  (a TypeError naming it); the caller asks again without `known`. */
export function assembleSceneAnswer(raw: unknown, held: HeldParts): unknown {
  const a = obj(raw);
  const s = a ? obj(a['scene']) : null;
  if (!a || !s) return raw;
  const out: Record<string, unknown> = { ...s };
  const staging = obj(s['staging']);
  const paths = staging ? staging['paths'] : undefined;
  if (staging && Array.isArray(paths)) {
    const whole = (paths as unknown[]).map((p, i) => {
      const r = obj(p);
      const kept = r ? r['kept'] : undefined;
      if (kept === undefined) return p;
      const node = typeof r?.['nodeId'] === 'string' ? r['nodeId'] : '';
      const h = held.paths.get(node);
      if (h?.stamp !== kept)
        throw new TypeError(`staging/paths/${String(i)}/kept: a part the window does not hold`);
      return h.item;
    });
    out['staging'] = { ...staging, paths: whole };
  }
  const seg = obj(s['segments']);
  if (seg && 'kept' in seg) {
    if (!held.segments || held.segments.stamp !== seg['kept'])
      throw new TypeError('segments/kept: a part the window does not hold');
    out['segments'] = held.segments.list;
    out['segmentsStamp'] = held.segments.stamp;
  }
  return { ...a, scene: out };
}

/** The parts of an assembled answer the window holds from now on (§13.2): its stamped paths and segments. */
export function heldOf(assembled: unknown): HeldParts {
  const held: HeldParts = { paths: new Map(), segments: null };
  const s = obj(obj(assembled)?.['scene']);
  const staging = s ? obj(s['staging']) : null;
  const paths = staging?.['paths'];
  if (Array.isArray(paths))
    for (const p of paths as unknown[]) {
      const r = obj(p);
      if (r && typeof r['nodeId'] === 'string' && typeof r['stamp'] === 'string')
        held.paths.set(r['nodeId'], { stamp: r['stamp'], item: p });
    }
  if (s && typeof s['segmentsStamp'] === 'string' && Array.isArray(s['segments']))
    held.segments = { stamp: s['segmentsStamp'], list: s['segments'] };
  return held;
}

/** Validates a `canvas_scene` answer; throws a TypeError naming the first malformed field. */
export function parseSceneAnswer(v: unknown): SceneAnswer {
  const a = obj(v);
  if (!a) throw new TypeError('scene answer: not an object');
  const generation = u64(a['generation'], 'generation');
  const s = obj(a['scene']);
  if (!s) throw new TypeError('scene: not an object');
  const g = obj(s['grid']);
  if (!g) throw new TypeError('grid: not an object');
  const gridType = str(g['type'], 'grid.type');
  if (!GRIDS.has(gridType)) throw new TypeError(`grid.type: unknown ${gridType}`);
  // R1: the form's major version is 1.
  const formRaw = s['sceneForm'];
  const sceneForm = formRaw === undefined ? '1.0' : str(formRaw, 'sceneForm');
  if (!/^1\.\d+$/.test(sceneForm)) throw new TypeError(`sceneForm: unknown ${sceneForm}`);
  // R2 (form 1.3 adds the Top and Side views).
  const viewTypeRaw = s['viewType'] === undefined ? 'drawing' : str(s['viewType'], 'viewType');
  if (
    viewTypeRaw !== 'drawing' &&
    viewTypeRaw !== 'camera' &&
    viewTypeRaw !== 'top' &&
    viewTypeRaw !== 'side'
  )
    throw new TypeError(`viewType: unknown ${viewTypeRaw}`);
  const camera = viewTypeRaw === 'camera';
  const orthographic = viewTypeRaw === 'top' || viewTypeRaw === 'side';
  // R24, R26 (form 1.9): the skeletons with a ready skin entry, a Camera view answer's alone.
  const skeletons = skeletonsOf(s['skeletons'], camera, formMinor(sceneForm));
  const entriesRaw = s['entries'];
  if (!Array.isArray(entriesRaw)) throw new TypeError('entries: not an array');
  const entries = entriesRaw.map((e: unknown, i): SceneEntry => {
    const o = obj(e);
    if (!o) throw new TypeError(`entries/${String(i)}: not an object`);
    const role = str(o['role'], `entries/${String(i)}/role`);
    if (!ROLES.has(role)) throw new TypeError(`entries/${String(i)}/role: unknown ${role}`);
    if (camera && !CAMERA_ROLES.has(role))
      throw new TypeError(`entries/${String(i)}/role: ${role} is not a Camera view role`);
    const tint = o['tint'];
    const at = `entries/${String(i)}`;
    // R4 (Camera view: every occurrence names its element and matrix, a skin entry's in every state, R25) and R6
    // (Drawing view: no matrix).
    let occurrence: {
      elementId?: string;
      matrix?: Matrix;
      skin?: SceneSkin;
      skinOutline?: SceneSkinOutline;
      effectOnly?: true;
    } = {};
    const skin = skinOf(o['skin'], at, camera, formMinor(sceneForm), skeletons);
    const outline = bool(o['outline'], `${at}/outline`);
    const skinOutline = skinOutlineOf(o['skinOutline'], at, camera, formMinor(sceneForm), skeletons, outline);
    // R30 (form 1.11).
    if (o['effectOnly'] !== undefined && (o['effectOnly'] !== true || !camera || formMinor(sceneForm) < 11))
      throw new TypeError(`${at}/effectOnly: only true, in a Camera view answer of form 1.11 or later`);
    if (camera) {
      const id = str(o['elementId'], `${at}/elementId`);
      if (id === '') throw new TypeError(`${at}/elementId: empty`);
      occurrence = {
        elementId: id,
        matrix: matrixOf(o['matrix'], `${at}/matrix`),
        ...(skin ? { skin } : {}),
        ...(skinOutline ? { skinOutline } : {}),
        ...(o['effectOnly'] === true ? { effectOnly: true as const } : {}),
      };
    } else if (o['matrix'] !== undefined) {
      throw new TypeError(`${at}/matrix: a Drawing view entry has no matrix`);
    }
    return {
      ...occurrence,
      drawingId: str(o['drawingId'], `entries/${String(i)}/drawingId`),
      rev: u64(o['rev'], `entries/${String(i)}/rev`),
      role: role as SceneEntry['role'],
      opacity: unit(o['opacity'], `entries/${String(i)}/opacity`),
      tint: tint === null ? null : rgba(tint, `entries/${String(i)}/tint`),
      shade: bool(o['shade'], `entries/${String(i)}/shade`),
      outline,
    };
  });
  // R3, R4, R5, R6: the Camera view's members.
  let frame: number | null = null;
  let cam: SceneCamera | null = null;
  let overlays: SceneOverlays | null = null;
  if (camera) {
    frame = positiveInt(s['frame'], 'frame');
    cam = cameraOf(s['camera']);
    if (cam === null && entries.length > 0)
      throw new TypeError('entries: a Camera view without a camera has none');
    overlays = overlaysOf(s['overlays']);
    // R7: the camera frame is the camera's output rectangle; the Drawing view's pivot and selection are absent.
    const f = overlays.cameraFrame;
    if (cam !== null && !(f[0] === 0 && f[1] === 0 && f[2] === cam.size[0] && f[3] === cam.size[1]))
      throw new TypeError('overlays.cameraFrame: not [0, 0, width, height] of camera.size');
    if (s['drawingPivot'] != null) throw new TypeError('drawingPivot: a Camera view answer has none');
    if (s['selection'] != null) throw new TypeError('selection: a Camera view answer has none');
  } else if (orthographic) {
    // R17 (form 1.4, docs/canvas-format.md §13): a Top or Side answer of an older form is refused whole, not half-read.
    if (formMinor(sceneForm) < 5)
      throw new TypeError(`sceneForm: a Top or Side view answer is form 1.5, not ${sceneForm}`);
    // R11: a Top or Side answer has its mapping, segments and cameras, no drawings, no camera image, no overlays.
    frame = positiveInt(s['frame'], 'frame');
    if (entries.length > 0) throw new TypeError('entries: a Top or Side view answer has none');
    if (s['camera'] !== undefined || s['overlays'] !== undefined)
      throw new TypeError('camera: a Top or Side view answer has no camera or overlays');
  } else if (s['camera'] !== undefined || s['overlays'] !== undefined) {
    throw new TypeError('camera: a Drawing view answer has no camera or overlays');
  }
  // R14: the Top and Side views' members belong to those views.
  if (!orthographic && (s['ortho'] != null || s['segments'] != null || s['cameras'] != null))
    throw new TypeError('ortho: only a Top or Side view answer has a plane mapping, segments and cameras');
  // Form 1.5 (§14): the Top and Side views' geometry comes in plane units, mapped once to view pixels here (R19 first).
  const ortho = orthographic ? orthoOf(s['ortho']) : null;
  if (ortho?.thinnedAt === null) throw new TypeError('ortho/thinnedAt: missing');
  const segments = orthographic ? segmentsOf(s['segments']) : null;
  const cameras = orthographic ? orthoCamerasOf(s['cameras']) : null;
  const staging =
    s['staging'] == null || viewTypeRaw === 'drawing'
      ? null
      : stagingOf(
          s['staging'],
          formMinor(sceneForm) >= 4,
          formMinor(sceneForm) >= 6,
          formMinor(sceneForm) >= 8,
          formMinor(sceneForm) >= 9,
          camera && formMinor(sceneForm) >= 11,
          camera && formMinor(sceneForm) >= 12,
        );
  // R20 (§14.1): a Top or Side furniture gives its corners in plane units, a Camera view's its box in view pixels.
  const fu = staging?.furniture ?? null;
  if (fu && orthographic && !fu.corners) throw new TypeError('staging/furniture/corners: missing');
  if (fu && !orthographic && fu.corners)
    throw new TypeError('staging/furniture/corners: only a Top or Side view answer has them');
  const plane: PlaneParts | null = ortho && segments && cameras ? { segments, cameras, staging } : null;
  const view = ortho && plane ? toViewPixels(ortho.planeToView, plane) : null;
  // R30-R33 (form 1.11): the picture with its effects.
  const draws = drawsOf(s['draws'], camera, formMinor(sceneForm), entries);
  const drawsLimit = drawsLimitOf(s['drawsLimit'], camera, formMinor(sceneForm));
  if (draws && drawsLimit) throw new TypeError('drawsLimit: beside draws');
  const coloursRaw = obj(s['colours']);
  if (!coloursRaw) throw new TypeError('colours: not an object');
  const colours: Record<string, Rgba> = {};
  for (const [k, c] of Object.entries(coloursRaw)) colours[k] = rgba(c, `colours/${k}`);
  return {
    generation,
    scene: {
      viewId: str(s['viewId'], 'viewId'),
      // C43B-R3S-02: the revision the scene was built at (absent from an answer of an earlier form).
      // R22 (form 1.7): the build sequence, an unsigned 64-bit integer.
      buildSeq:
        formMinor(sceneForm) >= 7
          ? u64(s['buildSeq'], 'buildSeq')
          : s['buildSeq'] === undefined || s['buildSeq'] === null
            ? null
            : u64(s['buildSeq'], 'buildSeq'),
      documentRev:
        s['documentRev'] === undefined || s['documentRev'] === null
          ? null
          : u64(s['documentRev'], 'documentRev'),
      // R35 (§24.8): the project's opening, an unsigned 64-bit integer when present.
      opening: s['opening'] === undefined ? null : u64(s['opening'], 'opening'),
      background: rgba(s['background'], 'background'),
      grid: {
        visible: bool(g['visible'], 'grid.visible'),
        type: gridType as SceneGrid['type'],
        overlay: bool(g['overlay'], 'grid.overlay'),
      },
      entries,
      colours,
      paletteStamp: num(s['paletteStamp'], 'paletteStamp'),
      // D-7e: absent and `null` both mean no current drawing (no pivot to show).
      drawingPivot: s['drawingPivot'] == null ? null : point(s['drawingPivot'], 'drawingPivot'),
      selection: selectionOf(s['selection']),
      sceneForm,
      viewType: viewTypeRaw,
      frame,
      camera: cam,
      overlays,
      contours: contoursOf(s['contours']),
      toolBox: toolBoxOf(s['toolBox']),
      fillMapping: fillMappingOf(s['fillMapping'], orthographic, formMinor(sceneForm)),
      textEdit: textEditOf(s['textEdit']),
      textBoxes: textBoxesOf(s['textBoxes']),
      currentColour: typeof s['currentColour'] === 'string' ? s['currentColour'] : null,
      ortho,
      segments: view ? view.segments : segments,
      // R18: a form 1.4 Top or Side answer's segments carry their stamp.
      segmentsStamp: orthographic ? stampOf(s['segmentsStamp'], 'segmentsStamp') : null,
      cameras: view ? view.cameras : cameras,
      staging: view ? view.staging : staging,
      plane,
      skeletons,
      draws,
      drawsLimit,
    },
  };
}

/** R24 and R26: `skeletons`, present only in a Camera view answer of form 1.9 or later; each a non-empty, distinct
 *  `id`, an invertible `plane` and a non-empty `d` of matrices. */
export function skeletonsOf(v: unknown, camera: boolean, minor: number): SceneSkeleton[] | null {
  if (v === undefined || v === null) return null;
  if (!camera || minor < 9)
    throw new TypeError('skeletons: only in a Camera view answer of form 1.9 or later');
  if (!Array.isArray(v)) throw new TypeError('skeletons: not an array');
  const seen = new Set<string>();
  return v.map((k: unknown, i): SceneSkeleton => {
    const at = `skeletons/${String(i)}`;
    const o = obj(k);
    if (!o) throw new TypeError(`${at}: not an object`);
    const id = str(o['id'], `${at}/id`);
    if (id === '') throw new TypeError(`${at}/id: empty`);
    if (seen.has(id)) throw new TypeError(`${at}/id: given twice`);
    seen.add(id);
    const d = o['d'];
    if (!Array.isArray(d) || d.length === 0) throw new TypeError(`${at}/d: not a non-empty array`);
    return {
      id,
      plane: matrixOf(o['plane'], `${at}/plane`),
      d: d.map((m: unknown, j) => finiteMatrix(m, `${at}/d/${String(j)}`)),
    };
  });
}

/** Six finite numbers (a D_i may be singular: a bone scaled to nothing). */
function finiteMatrix(v: unknown, where: string): Matrix {
  if (Array.isArray(v) && v.length === 6 && v.every((x) => typeof x === 'number' && Number.isFinite(x)))
    return v as unknown as Matrix;
  throw new TypeError(`${where}: not six finite numbers`);
}

/** R25 and R26: an entry's `skin`. */
function skinOf(
  v: unknown,
  at: string,
  camera: boolean,
  minor: number,
  skeletons: SceneSkeleton[] | null,
): SceneSkin | undefined {
  if (v === undefined) return undefined;
  if (!camera || minor < 9)
    throw new TypeError(`${at}/skin: only in a Camera view answer of form 1.9 or later`);
  const o = obj(v);
  if (!o) throw new TypeError(`${at}/skin: not an object`);
  const skeletonId = str(o['skeletonId'], `${at}/skin/skeletonId`);
  if (skeletonId === '') throw new TypeError(`${at}/skin/skeletonId: empty`);
  const stamp = str(o['stamp'], `${at}/skin/stamp`);
  if (!/^[0-9a-f]{16}$/.test(stamp))
    throw new TypeError(`${at}/skin/stamp: not 16 lower-case hexadecimal digits`);
  const state = str(o['state'], `${at}/skin/state`);
  if (state !== 'ready' && state !== 'pending' && state !== 'cancelled' && state !== 'tooLarge')
    throw new TypeError(`${at}/skin/state: unknown ${state}`);
  const k = (skeletons ?? []).find((x) => x.id === skeletonId);
  if (state === 'ready' && !k)
    throw new TypeError(`${at}/skin/skeletonId: a ready skin's skeleton is not in skeletons`);
  return { skeletonId, stamp, state, ...(state === 'ready' && k ? { plane: k.plane } : {}) };
}

/** R28: an outline entry's `skinOutline`. */
function skinOutlineOf(
  v: unknown,
  at: string,
  camera: boolean,
  minor: number,
  skeletons: SceneSkeleton[] | null,
  outline: boolean,
): SceneSkinOutline | undefined {
  if (v === undefined) return undefined;
  if (!camera || minor < 9)
    throw new TypeError(`${at}/skinOutline: only in a Camera view answer of form 1.9 or later`);
  if (!outline) throw new TypeError(`${at}/skinOutline: only on an outline entry`);
  const o = obj(v);
  if (!o) throw new TypeError(`${at}/skinOutline: not an object`);
  const skeletonId = str(o['skeletonId'], `${at}/skinOutline/skeletonId`);
  if (skeletonId === '') throw new TypeError(`${at}/skinOutline/skeletonId: empty`);
  const pose = str(o['pose'], `${at}/skinOutline/pose`);
  if (!/^[0-9a-f]{16}$/.test(pose))
    throw new TypeError(`${at}/skinOutline/pose: not 16 lower-case hexadecimal digits`);
  const k = (skeletons ?? []).find((x) => x.id === skeletonId);
  if (!k) throw new TypeError(`${at}/skinOutline/skeletonId: not in skeletons`);
  return { skeletonId, pose, plane: k.plane };
}

/** An outline entry's deformed-outline resident key (§19.7): by drawing, element and pose (the bucket is the
 *  resident's own). */
export function skinOutlineKey(
  e: Pick<SceneEntry, 'drawingId' | 'elementId' | 'skinOutline'>,
): string | null {
  return e.skinOutline ? `${e.drawingId}#outline:${e.elementId ?? ''}@${e.skinOutline.pose}` : null;
}

/** A skin entry's TTSK resident key: its drawing's, per element (§19.1: each skin element deforms its drawing by its
 *  own weights). */
export function skinKey(e: Pick<SceneEntry, 'drawingId' | 'elementId'>): string {
  return `${e.drawingId}#skin:${e.elementId ?? ''}`;
}

/** The resident key an entry is drawn from: the canvas model's choice for a ready skin entry or its outline entry
 *  (`drawn`); else the
 *  drawing, its outline-only form apart (02 §10.2), a ready skin entry's TTSK payload apart again ([`skinKey`]). */
export function residentKey(
  e: Pick<SceneEntry, 'drawingId' | 'outline' | 'skin' | 'elementId' | 'drawn'>,
): string {
  if (e.drawn) return e.drawn.key;
  if (e.outline) return `${e.drawingId}#outline`;
  return e.skin?.state === 'ready' ? skinKey(e) : e.drawingId;
}

export const NOTICE_PENDING = 'Deforming the skin…';
export const NOTICE_TOO_LARGE = 'Skin too large to deform (over 8,388,608 bone weights): drawn undeformed';
export const NOTICE_FAILED = 'Skin could not be loaded: drawn undeformed';
export const NOTICE_CANCELLED = 'Skin deformation cancelled';

/** The view's notice line for its skin entries (form 1.9, §19.2; F-93, F-127 item 3): the first that applies of a
 *  pending entry, a too-large one, one whose payload failed to load (`failed`), a cancelled one; else none. */
export function skinNotice(
  scene: Pick<Scene, 'entries'> | null,
  failed: (e: SceneEntry) => boolean = () => false,
): string | null {
  if (!scene) return null;
  let rank = 4;
  for (const e of scene.entries) {
    const s = e.skin?.state;
    if (s === 'pending') return NOTICE_PENDING;
    if (s === 'tooLarge') rank = Math.min(rank, 1);
    else if (s === 'ready' && failed(e)) rank = Math.min(rank, 2);
    else if (s === 'cancelled') rank = Math.min(rank, 3);
  }
  return [null, NOTICE_TOO_LARGE, NOTICE_FAILED, NOTICE_CANCELLED, null][rank] ?? null;
}

/** The matrix a Camera-view entry is drawn through (camera output pixels): its own, or a ready skin's skeleton plane. */
export function entryMatrix(e: Pick<SceneEntry, 'matrix' | 'skin' | 'drawn'>): Matrix | undefined {
  if (e.drawn) return e.drawn.matrix;
  return e.skin?.state === 'ready' ? (e.skin.plane ?? e.matrix) : e.matrix;
}

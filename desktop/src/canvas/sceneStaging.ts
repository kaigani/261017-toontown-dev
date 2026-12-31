// The scene answer's form 1.3 (docs/canvas-format.md §12; M6 C6.1, design notes 1 §3 and 2 §4-§5): the Top and Side
// views' mapping, segments and cameras, and the staging overlays of all three scene views. Validation rules R11-R14:
// each parser throws a TypeError naming the first malformed field, as `parseSceneAnswer` does.

import { shadowHandlesOf, type ShadowHandles } from './shadowDrag';

export type Pt2 = [number, number];
export type Box4 = [number, number, number, number];
export type Affine6 = [number, number, number, number, number, number];

/** A Top or Side view's mapping (§12.1). */
export interface SceneOrtho {
  planeToView: Affine6;
  pixelsPerField: number;
  /** Form 1.5 (docs/canvas-format.md §14.2): the view pixels per field the overlay's thinning used; null before. */
  thinnedAt: number | null;
}

/** An element seen edge-on (§12.1), view pixels. */
export interface SceneSegment {
  elementId: string;
  outline: [Pt2, Pt2, Pt2, Pt2];
  selected: boolean;
  locked: boolean;
  current: boolean;
}

/** A camera of a Top or Side view (§12.1), view pixels. */
export interface SceneOrthoCamera {
  elementId: string;
  current: boolean;
  selected: boolean;
  position: Pt2;
  wedge: [Pt2, Pt2];
  handles: [Pt2, Pt2];
}

export interface StagingMotionPoint {
  id: string;
  kind: 'key' | 'control';
  frame: number;
  at: Pt2;
}

export interface StagingPath {
  nodeId: string;
  /** Form 1.4 (docs/canvas-format.md §13): the path's stamp (absent in an older form). */
  stamp?: string;
  points: Pt2[];
  motionPoints: StagingMotionPoint[];
  current: Pt2 | null;
}

/** The Record tool's rotation handle of a furniture as a summary member (`{rotate: at}`), or nothing (F-102 item 2). */
export function rotateHandleOf(f: { handles: readonly { kind: string; at: Pt2 }[] }): { rotate?: Pt2 } {
  const h = f.handles.find((x) => x.kind === 'rotate');
  return h ? { rotate: h.at } : {};
}

/** A furniture handle's kind (R12; `rotate` from form 1.8). */
export type HandleKind =
  | 'corner'
  | 'side'
  | 'skew'
  | 'rotate'
  | 'boneRoot'
  | 'boneTip'
  | 'zoneLength'
  | 'zoneWidth'
  | 'regionVertex';

export interface StagingFurniture {
  tool: string;
  /** The box the kernel hits, view pixels, axis-aligned (a Top or Side answer's plane parts: the extent of `corners`). */
  box: Box4;
  /** Form 1.5, a Top or Side answer's plane parts (§14.1, R20): the view box's four corners in plane units, in its order
   *  (x0 y0, x1 y0, x1 y1, x0 y1); `null` in a Camera view and in the view-pixel copy. */
  corners?: [Pt2, Pt2, Pt2, Pt2] | null;
  /** `rotate` (form 1.8, docs/canvas-format.md §17): the Record tool's rotation handle, index 0. */
  handles: { kind: HandleKind; index: number; at: Pt2 }[];
  pivot: Pt2 | null;
  circle: { centre: Pt2; radius: number } | null;
}

export interface StagingDelta {
  x: number;
  y: number;
  z: number;
}

/** The display options of 05 §4 as the answer carries them (`anim.display.get`'s members). */
export interface StagingDisplay {
  allPegs: boolean;
  pivotPath: boolean;
  pegGhosts: boolean;
  arms: boolean;
  frameMarkers: boolean;
  effects: boolean;
  envelopes: boolean;
  smoothPaths: boolean;
  antialiasToolOverlays: boolean;
}

const DISPLAY_KEYS = [
  'allPegs',
  'pivotPath',
  'pegGhosts',
  'arms',
  'frameMarkers',
  'effects',
  'envelopes',
  'smoothPaths',
  'antialiasToolOverlays',
] as const;

function displayOf(v: unknown): StagingDisplay | null {
  if (v === undefined || v === null) return null;
  const o = rec(v, 'staging/display');
  const out = {} as Record<(typeof DISPLAY_KEYS)[number], boolean>;
  for (const k of DISPLAY_KEYS) out[k] = flag(o[k], `staging/display/${k}`);
  return out;
}

/** §12.2: points in the view's overlay space (camera output pixels in the Camera view, view pixels in Top / Side);
 *  `furniture` in view pixels. */
export interface StagingOverlay {
  paths: StagingPath[];
  /** Form 1.6 (docs/canvas-format.md §15): the selected motion points among the drawn ones (empty in an older form). */
  pointSelection: string[];
  markers: { nodeId: string; frame: number; at: Pt2 }[];
  pivotPaths: { nodeId: string; points: Pt2[] }[];
  ghosts: { elementId: string; pegId: string; points: Pt2[] }[];
  arms: { pegId: string; from: Pt2; to: Pt2[]; elementIds: string[] }[];
  /** Form 1.12 (§25.8), Camera view: the elements that the selected nodes above them carry along; absent: none. */
  carried?: Carried[];
  nudge: { nodeId: string; right: StagingDelta; up: StagingDelta } | null;
  furniture: StagingFurniture | null;
  /** Form 1.11 (§24.7), Camera view: the current Drop Shadow's box and handles, in the furniture's place. */
  shadow?: ShadowHandles | null;
  /** The display options the overlay was built with (§12.2; ruling F-44), or null in an answer that does not carry
   *  them: the paths are smoothed by `smoothPaths`, the furniture by `antialiasToolOverlays` (F-45 item 4). */
  display: StagingDisplay | null;
  thinned: boolean;
  /** A safety ceiling cut frame ticks the 2-pixel rule would have kept (§12.2). */
  capped: boolean;
  /** Form 1.9 (§19.6), Camera view: each shown skeleton's bones, root marker and zones, overlay space; empty when
   *  absent. */
  bones?: StagingSkeleton[];
}

/** What a held move of a selected node carries: the elements under it, each by `nearer` times the way. */
export interface Carried {
  nodeId: string;
  /** The node's pivot, in view pixels. */
  pivot: Pt2;
  elements: { elementId: string; nearer: number }[];
}

/** R37 (form 1.12, §25.8): `staging.carried`. */
export function carriedOf(v: unknown): Carried[] {
  return bounded(v, 'staging/carried', CEILINGS.perElement).map((x, i) => {
    const at = `staging/carried/${String(i)}`;
    const r = rec(x, at);
    return {
      nodeId: nonEmpty(r['nodeId'], `${at}/nodeId`),
      pivot: pt2(r['pivot'], `${at}/pivot`),
      elements: bounded(r['elements'], `${at}/elements`, CEILINGS.perElement).map((y, k) => {
        const on = `${at}/elements/${String(k)}`;
        const e = rec(y, on);
        const nearer = fin(e['nearer'], `${on}/nearer`);
        if (!(nearer > 0)) throw new TypeError(`${on}/nearer: not positive`);
        return { elementId: nonEmpty(e['elementId'], `${on}/elementId`), nearer };
      }),
    };
  });
}

/** One skeleton of the bone overlay (§19.6). */
export interface StagingSkeleton {
  skeletonId: string;
  /** Its bone colour (05 §13.6), straight RGBA8. */
  colour: [number, number, number, number];
  rootMarker: Pt2 | null;
  bones: { boneId: string; parentBoneId: string | null; root: Pt2; tip: Pt2; selected: boolean }[];
  zones: { boneId: string; points: Pt2[] }[];
}

/** R27 (form 1.9, §19.6): `staging.bones`. */
export function bonesOf(v: unknown): StagingSkeleton[] {
  if (v === undefined || v === null) return [];
  return arr(v, 'staging/bones').map((k, i) => {
    const at = `staging/bones/${String(i)}`;
    const o = rec(k, at);
    const skeletonId = text(o['skeletonId'], `${at}/skeletonId`);
    if (skeletonId === '') throw new TypeError(`${at}/skeletonId: empty`);
    const c = arr(o['colour'], `${at}/colour`);
    if (c.length !== 4 || !c.every((x) => Number.isInteger(x) && (x as number) >= 0 && (x as number) <= 255))
      throw new TypeError(`${at}/colour: not an RGBA8`);
    const rm = o['rootMarker'];
    const bones = arr(o['bones'], `${at}/bones`).map((b, j) => {
      const bt = `${at}/bones/${String(j)}`;
      const r = rec(b, bt);
      const boneId = text(r['boneId'], `${bt}/boneId`);
      if (boneId === '') throw new TypeError(`${bt}/boneId: empty`);
      const p = r['parentBoneId'];
      if (p !== null && typeof p !== 'string')
        throw new TypeError(`${bt}/parentBoneId: not a string or null`);
      if (typeof r['selected'] !== 'boolean') throw new TypeError(`${bt}/selected: not a boolean`);
      return {
        boneId,
        parentBoneId: p,
        root: pt2(r['root'], `${bt}/root`),
        tip: pt2(r['tip'], `${bt}/tip`),
        selected: r['selected'],
      };
    });
    const zones = arr(o['zones'], `${at}/zones`).map((z, j) => {
      const zt = `${at}/zones/${String(j)}`;
      const r = rec(z, zt);
      const points = arr(r['points'], `${zt}/points`).map((q, n) => pt2(q, `${zt}/points/${String(n)}`));
      if (points.length < 3) throw new TypeError(`${zt}/points: fewer than three`);
      return { boneId: text(r['boneId'], `${zt}/boneId`), points };
    });
    return {
      skeletonId,
      colour: c as [number, number, number, number],
      rootMarker: rm === null ? null : pt2(rm, `${at}/rootMarker`),
      bones,
      zones,
    };
  });
}

function rec(v: unknown, at: string): Record<string, unknown> {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) throw new TypeError(`${at}: not an object`);
  return v as Record<string, unknown>;
}

function arr(v: unknown, at: string): unknown[] {
  if (!Array.isArray(v)) throw new TypeError(`${at}: not an array`);
  return v as unknown[];
}

/** R15 (ruling F-45 item 6): the ceilings of the scene answer's lists, checked before anything is built from them. A
 *  polyline has at most the kernel's `MAX_POINTS` points (`scene_overlay.rs`: every placed list is cut to it); the
 *  markers at most the frames the kernel examines per answer (`MAX_TICK_FRAMES`); the per-element lists (segments,
 *  cameras, paths, pivot paths, ghosts, arms), which the kernel bounds only by the scene's elements, the same safety
 *  ceiling. An answer over one is refused whole (the model records it as the canvas's `lastError`; nothing is drawn
 *  from it, and nothing throws in the render path). */
export const CEILINGS = { pointsPerPolyline: 10_000, markers: 100_000, perElement: 100_000 } as const;

function bounded(v: unknown, at: string, max: number): unknown[] {
  const a = arr(v, at);
  if (a.length > max)
    throw new TypeError(`${at}: ${String(a.length)} items, over the ceiling of ${String(max)}`);
  return a;
}

function fin(v: unknown, at: string): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) throw new TypeError(`${at}: not a finite number`);
  return v;
}

function flag(v: unknown, at: string): boolean {
  if (typeof v !== 'boolean') throw new TypeError(`${at}: not a boolean`);
  return v;
}

function text(v: unknown, at: string): string {
  if (typeof v !== 'string') throw new TypeError(`${at}: not a string`);
  return v;
}

function nonEmpty(v: unknown, at: string): string {
  const s = text(v, at);
  if (s === '') throw new TypeError(`${at}: empty`);
  return s;
}

/** R12: a point is two finite numbers. */
export function pt2(v: unknown, at: string): Pt2 {
  const a = arr(v, at);
  if (a.length !== 2) throw new TypeError(`${at}: not a point`);
  return [fin(a[0], `${at}/0`), fin(a[1], `${at}/1`)];
}

function points(v: unknown, at: string): Pt2[] {
  return bounded(v, at, CEILINGS.pointsPerPolyline).map((p, i) => pt2(p, `${at}/${String(i)}`));
}

function pair(v: unknown, at: string): [Pt2, Pt2] {
  const a = arr(v, at);
  if (a.length !== 2) throw new TypeError(`${at}: not two points`);
  return [pt2(a[0], `${at}/0`), pt2(a[1], `${at}/1`)];
}

function maybePt(v: unknown, at: string): Pt2 | null {
  return v === null ? null : pt2(v, at);
}

/** R11: the mapping of a Top or Side answer. */
export function orthoOf(v: unknown): SceneOrtho {
  const o = rec(v, 'ortho');
  const m = arr(o['planeToView'], 'ortho/planeToView');
  if (m.length !== 6) throw new TypeError('ortho/planeToView: not six numbers');
  const k = m.map((x, i) => fin(x, `ortho/planeToView/${String(i)}`)) as Affine6;
  if (k[0] * k[3] - k[1] * k[2] === 0) throw new TypeError('ortho/planeToView: singular');
  const ppf = fin(o['pixelsPerField'], 'ortho/pixelsPerField');
  if (!(ppf > 0)) throw new TypeError('ortho/pixelsPerField: not positive');
  const t = o['thinnedAt'];
  // R19 (form 1.5): positive and finite when present (the caller requires it from form 1.5).
  const thinnedAt = t === undefined || t === null ? null : fin(t, 'ortho/thinnedAt');
  if (thinnedAt !== null && !(thinnedAt > 0)) throw new TypeError('ortho/thinnedAt: not positive');
  return { planeToView: k, pixelsPerField: ppf, thinnedAt };
}

/** Form 1.5 (docs/canvas-format.md §14): a Top or Side answer's geometry from plane units to view pixels by its
 *  `planeToView` (the window applies the kernel's mapping; it computes no projection). The furniture's sizes (a
 *  handle's, `circle.radius`) are view pixels already. */
export function toViewPixels(m: Readonly<Affine6>, plane: PlaneParts): PlaneParts {
  const p = (q: Pt2): Pt2 => [m[0] * q[0] + m[2] * q[1] + m[4], m[1] * q[0] + m[3] * q[1] + m[5]];
  const segments = plane.segments.map((s) => ({
    ...s,
    outline: s.outline.map(p) as [Pt2, Pt2, Pt2, Pt2],
  }));
  const cameras = plane.cameras.map((c) => ({
    ...c,
    position: p(c.position),
    wedge: c.wedge.map(p) as [Pt2, Pt2],
    handles: c.handles.map(p) as [Pt2, Pt2],
  }));
  const st = plane.staging;
  if (!st) return { segments, cameras, staging: null };
  const f = st.furniture;
  let furniture: StagingFurniture | null = null;
  if (f) {
    // The four corners mapped back: their extent is the kernel's box through any mapping, a rotated one included
    // (C61C-R1S-01; two sorted diagonal corners lost the pairing).
    const quad: Pt2[] = f.corners ?? [
      [f.box[0], f.box[1]],
      [f.box[2], f.box[1]],
      [f.box[2], f.box[3]],
      [f.box[0], f.box[3]],
    ];
    furniture = {
      ...f,
      box: extent(quad.map(p)),
      corners: null,
      handles: f.handles.map((h) => ({ ...h, at: p(h.at) })),
      pivot: f.pivot ? p(f.pivot) : null,
      circle: f.circle ? { ...f.circle, centre: p(f.circle.centre) } : null,
    };
  }
  const staging: StagingOverlay = {
    ...st,
    paths: st.paths.map((path) => ({
      ...path,
      points: path.points.map(p),
      motionPoints: path.motionPoints.map((q) => ({ ...q, at: p(q.at) })),
      current: path.current ? p(path.current) : null,
    })),
    markers: st.markers.map((k) => ({ ...k, at: p(k.at) })),
    pivotPaths: st.pivotPaths.map((v) => ({ ...v, points: v.points.map(p) })),
    ghosts: st.ghosts.map((g) => ({ ...g, points: g.points.map(p) })),
    arms: st.arms.map((a) => ({ ...a, from: p(a.from), to: a.to.map(p) })),
    furniture,
  };
  return { segments, cameras, staging };
}

/** The axis-aligned extent of points (`[minX, minY, maxX, maxY]`). */
export function extent(points: readonly Pt2[]): Box4 {
  const xs = points.map((q) => q[0]);
  const ys = points.map((q) => q[1]);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

/** A Top or Side answer's geometry as read (form 1.5, canvas format §14): plane units, what the overlay's anchored
 *  triangles are built from (§14.3), so a pan or a zoom within the bucket keeps them. */
export interface PlaneParts {
  segments: SceneSegment[];
  cameras: SceneOrthoCamera[];
  staging: StagingOverlay | null;
}

export function segmentsOf(v: unknown): SceneSegment[] {
  return bounded(v, 'segments', CEILINGS.perElement).map((x, i) => {
    const at = `segments/${String(i)}`;
    const o = rec(x, at);
    const q = arr(o['outline'], `${at}/outline`);
    if (q.length !== 4) throw new TypeError(`${at}/outline: not four points`);
    return {
      elementId: nonEmpty(o['elementId'], `${at}/elementId`),
      outline: q.map((p, k) => pt2(p, `${at}/outline/${String(k)}`)) as [Pt2, Pt2, Pt2, Pt2],
      selected: flag(o['selected'], `${at}/selected`),
      locked: flag(o['locked'], `${at}/locked`),
      current: flag(o['current'], `${at}/current`),
    };
  });
}

export function orthoCamerasOf(v: unknown): SceneOrthoCamera[] {
  return bounded(v, 'cameras', CEILINGS.perElement).map((x, i) => {
    const at = `cameras/${String(i)}`;
    const o = rec(x, at);
    return {
      elementId: nonEmpty(o['elementId'], `${at}/elementId`),
      current: flag(o['current'], `${at}/current`),
      selected: flag(o['selected'], `${at}/selected`),
      position: pt2(o['position'], `${at}/position`),
      wedge: pair(o['wedge'], `${at}/wedge`),
      handles: pair(o['handles'], `${at}/handles`),
    };
  });
}

function delta(v: unknown, at: string): StagingDelta {
  const o = rec(v, at);
  return { x: fin(o['x'], `${at}/x`), y: fin(o['y'], `${at}/y`), z: fin(o['z'], `${at}/z`) };
}

const HANDLE_KINDS = new Set(['corner', 'side', 'skew']);
/** Form 1.9 (§19.6): the bone tools' handle kinds. */
const BONE_HANDLE_KINDS = new Set(['boneRoot', 'boneTip', 'zoneLength', 'zoneWidth', 'regionVertex']);

/** R12, R20, R23: the furniture; `rotation` (form 1.8) admits the Record tool's rotation handle. */
export function furnitureOf(v: unknown, rotation = false, bones = false): StagingFurniture | null {
  if (v === null) return null;
  const o = rec(v, 'staging/furniture');
  // R20 (§14.1): `corners` (a Top or Side answer, plane units) or `box` (view pixels), never both; the scene's parse
  // checks which its view gives.
  let box: Box4;
  let corners: [Pt2, Pt2, Pt2, Pt2] | null = null;
  if (o['corners'] !== undefined) {
    if (o['box'] !== undefined) throw new TypeError('staging/furniture: both box and corners');
    const q = arr(o['corners'], 'staging/furniture/corners');
    if (q.length !== 4) throw new TypeError('staging/furniture/corners: not four points');
    corners = q.map((p, i) => pt2(p, `staging/furniture/corners/${String(i)}`)) as [Pt2, Pt2, Pt2, Pt2];
    box = extent(corners);
  } else {
    const b = arr(o['box'], 'staging/furniture/box');
    if (b.length !== 4) throw new TypeError('staging/furniture/box: not four numbers');
    box = b.map((x, i) => fin(x, `staging/furniture/box/${String(i)}`)) as Box4;
    if (box[0] > box[2] || box[1] > box[3]) throw new TypeError('staging/furniture/box: min above max');
  }
  const handles = arr(o['handles'], 'staging/furniture/handles').map((h, i) => {
    const at = `staging/furniture/handles/${String(i)}`;
    const r = rec(h, at);
    const kind = text(r['kind'], `${at}/kind`);
    if (
      !HANDLE_KINDS.has(kind) &&
      !(rotation && kind === 'rotate') &&
      !(bones && BONE_HANDLE_KINDS.has(kind))
    )
      throw new TypeError(`${at}/kind: unknown ${kind}`);
    const index = fin(r['index'], `${at}/index`);
    // A region vertex's index is its place in the region (§19.6); every other kind's is 0-3.
    if (kind === 'regionVertex') {
      if (!Number.isInteger(index) || index < 0) throw new TypeError(`${at}/index: not a vertex index`);
    } else if (!Number.isInteger(index) || index < 0 || index > 3)
      throw new TypeError(`${at}/index: not 0-3`);
    // R23 (form 1.8): the rotation handle has index 0.
    if (kind === 'rotate' && index !== 0) throw new TypeError(`${at}/index: a rotation handle is index 0`);
    return { kind: kind as HandleKind, index, at: pt2(r['at'], `${at}/at`) };
  });
  // R23: at most one rotation handle.
  if (handles.filter((h) => h.kind === 'rotate').length > 1)
    throw new TypeError('staging/furniture/handles: more than one rotation handle');
  const c = o['circle'];
  let circle: StagingFurniture['circle'] = null;
  if (c !== null) {
    const r = rec(c, 'staging/furniture/circle');
    const radius = fin(r['radius'], 'staging/furniture/circle/radius');
    if (!(radius > 0)) throw new TypeError('staging/furniture/circle/radius: not positive');
    circle = { centre: pt2(r['centre'], 'staging/furniture/circle/centre'), radius };
  }
  return {
    tool: text(o['tool'], 'staging/furniture/tool'),
    box,
    corners,
    handles,
    pivot: maybePt(o['pivot'], 'staging/furniture/pivot'),
    circle,
  };
}

/** R12, R13: the staging overlays; every member present. */
/** R18 (form 1.4): a stamp is 16 lower-case hexadecimal digits. */
export function stampOf(v: unknown, at: string): string {
  if (typeof v !== 'string' || !/^[0-9a-f]{16}$/.test(v)) throw new TypeError(`${at}: not a stamp`);
  return v;
}

/** One staging path (R12; with `stamped`, R18's stamp), at `at`: a scene answer's, or the Motion tool's preview
 *  (`scene_path_preview`'s `path`, design note 10 §4). */
export function stagingPathOf(x: unknown, at: string, stamped = false): StagingPath {
  const r = rec(x, at);
  return {
    nodeId: nonEmpty(r['nodeId'], `${at}/nodeId`),
    ...(stamped ? { stamp: stampOf(r['stamp'], `${at}/stamp`) } : {}),
    points: points(r['points'], `${at}/points`),
    motionPoints: bounded(r['motionPoints'], `${at}/motionPoints`, CEILINGS.pointsPerPolyline).map((m, k) => {
      const w = `${at}/motionPoints/${String(k)}`;
      const p = rec(m, w);
      const kind = text(p['kind'], `${w}/kind`);
      if (kind !== 'key' && kind !== 'control') throw new TypeError(`${w}/kind: unknown ${kind}`);
      const point: StagingMotionPoint = {
        id: text(p['id'], `${w}/id`),
        kind,
        frame: fin(p['frame'], `${w}/frame`),
        at: pt2(p['at'], `${w}/at`),
      };
      return point;
    }),
    current: maybePt(r['current'], `${at}/current`),
  };
}

/** R12, R13 (and R18 with `stamped`, form 1.4): the staging overlays; every member present. */
export function stagingOf(
  v: unknown,
  stamped = false,
  selection = false,
  rotation = false,
  bones = false,
  shadows = false,
  carrying = false,
): StagingOverlay {
  const o = rec(v, 'staging');
  for (const k of [
    'paths',
    'markers',
    'pivotPaths',
    'ghosts',
    'arms',
    'nudge',
    'furniture',
    'thinned',
    'capped',
  ])
    if (!(k in o)) throw new TypeError(`staging/${k}: missing`);
  const paths = bounded(o['paths'], 'staging/paths', CEILINGS.perElement).map((x, i) =>
    stagingPathOf(x, `staging/paths/${String(i)}`, stamped),
  );
  const markers = bounded(o['markers'], 'staging/markers', CEILINGS.markers).map((x, i) => {
    const at = `staging/markers/${String(i)}`;
    const r = rec(x, at);
    const frame = fin(r['frame'], `${at}/frame`);
    if (!Number.isInteger(frame) || frame < 1) throw new TypeError(`${at}/frame: not an integer >= 1`);
    return { nodeId: nonEmpty(r['nodeId'], `${at}/nodeId`), frame, at: pt2(r['at'], `${at}/at`) };
  });
  const pivotPaths = bounded(o['pivotPaths'], 'staging/pivotPaths', CEILINGS.perElement).map((x, i) => {
    const at = `staging/pivotPaths/${String(i)}`;
    const r = rec(x, at);
    return { nodeId: nonEmpty(r['nodeId'], `${at}/nodeId`), points: points(r['points'], `${at}/points`) };
  });
  const ghosts = bounded(o['ghosts'], 'staging/ghosts', CEILINGS.perElement).map((x, i) => {
    const at = `staging/ghosts/${String(i)}`;
    const r = rec(x, at);
    return {
      elementId: nonEmpty(r['elementId'], `${at}/elementId`),
      pegId: nonEmpty(r['pegId'], `${at}/pegId`),
      points: points(r['points'], `${at}/points`),
    };
  });
  const arms = bounded(o['arms'], 'staging/arms', CEILINGS.perElement).map((x, i) => {
    const at = `staging/arms/${String(i)}`;
    const r = rec(x, at);
    return {
      pegId: nonEmpty(r['pegId'], `${at}/pegId`),
      from: pt2(r['from'], `${at}/from`),
      to: points(r['to'], `${at}/to`),
      elementIds: arr(r['elementIds'], `${at}/elementIds`).map((e, k) =>
        nonEmpty(e, `${at}/elementIds/${String(k)}`),
      ),
    };
  });
  const n = o['nudge'];
  let nudge: StagingOverlay['nudge'] = null;
  if (n !== null) {
    const r = rec(n, 'staging/nudge');
    nudge = {
      nodeId: nonEmpty(r['nodeId'], 'staging/nudge/nodeId'),
      right: delta(r['right'], 'staging/nudge/right'),
      up: delta(r['up'], 'staging/nudge/up'),
    };
  }
  // R21 (form 1.6): each selected id names a motion point of a path in this answer.
  const drawnPoints = new Set(paths.flatMap((p) => p.motionPoints.map((m) => m.id)));
  if (selection && !('pointSelection' in o)) throw new TypeError('staging/pointSelection: missing');
  const pointSelection =
    'pointSelection' in o
      ? bounded(o['pointSelection'], 'staging/pointSelection', CEILINGS.pointsPerPolyline).map((x, i) => {
          const id = text(x, `staging/pointSelection/${String(i)}`);
          if (!drawnPoints.has(id))
            throw new TypeError(`staging/pointSelection/${String(i)}: no drawn motion point ${id}`);
          return id;
        })
      : [];
  // R34 (form 1.11): a Drop Shadow's handles, in the furniture's place.
  if (!shadows && 'shadow' in o)
    throw new TypeError('staging/shadow: only in a Camera view answer of form 1.11 or later');
  // R37 (form 1.12): what the selected nodes carry.
  if (!carrying && 'carried' in o)
    throw new TypeError('staging/carried: only in a Camera view answer of form 1.12 or later');
  const shadow = shadowHandlesOf(o['shadow']);
  if (shadow && o['furniture'] !== null) throw new TypeError('staging/shadow: beside furniture');
  return {
    paths,
    pointSelection,
    markers,
    pivotPaths,
    ghosts,
    arms,
    nudge,
    furniture: furnitureOf(o['furniture'], rotation, bones),
    ...(shadow ? { shadow } : {}),
    ...('carried' in o ? { carried: carriedOf(o['carried']) } : {}),
    display: displayOf(o['display']),
    thinned: flag(o['thinned'], 'staging/thinned'),
    capped: flag(o['capped'], 'staging/capped'),
    bones: bonesOf(o['bones']),
  };
}

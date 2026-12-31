// One frame's layers in 02 §4.2's order (M4 C4.2b; design note 2 §1 step 2-3; invariant F3). The back ends implement
// `LayerOps`; this module alone decides the order, and a recording implementation tests it.

import { carriedCopy, heldWay, inCamera, type HeldPreview } from './carried';
import { packMap, type PreviewMap } from './envelope';
import { compose, invert, type Affine } from './geometry';
import { entryMatrix, residentKey, type Rgba, type Scene, type SceneEntry, type SceneGrid } from './scene';
import type { FrameInput } from './renderer';
import {
  copyMap,
  type DrawColour,
  type DrawCopy,
  type ParticlesDraw,
  type SceneDraw,
  type ScopeDraw,
} from './sceneDraws';

/** How a drawing under effects is drawn (docs/canvas-format.md §24.2). */
export interface Drawn {
  /** Applied to the straight colour, before the entry's own opacity. */
  colour: DrawColour | null;
  /** A shadow's copy: camera output pixels to camera output pixels, after the entry's own matrix. */
  copy: Affine | null;
  /** Part of a clip's mask: the entry's own opacity, which is the display's, does not count. */
  mask: boolean;
}

/** A scope's image: what shapes a clip, drawn first, and what the scope holds. */
export type ScopePart = 'mask' | 'content';

export interface LayerOps {
  /** Layer 1: the background. Starts the static layers. */
  background(colour: Rgba): void;
  /** Layer 2 (`under`) or 8 (`over`): the grid. */
  grid(grid: SceneGrid, placement: 'under' | 'over'): void;
  /** Layers 3 to 7: one resident drawing; `how` under effects. */
  drawing(entry: SceneEntry, how?: Drawn): void;
  /** A particle block, or a shadow's copy of it (§25). `matrices`: the shadows around it as they are drawn now; `mask`:
   *  part of a clip's mask, as `Drawn.mask`. */
  particles(d: ParticlesDraw, matrices: ReadonlyMap<string, Affine>, mask: boolean): void;
  /** Under effects: the drawings until the matching `end` go into an image of their own. */
  begin(scope: ScopeDraw, part: ScopePart): void;
  /** That image is complete. After `content` the scope's operation changes it, and it is drawn over what is below. */
  end(scope: ScopeDraw, part: ScopePart): void;
  /** The final renderer's picture of the view in place of the drawings and their effects (M7 design note 5 §7.4). */
  picture(): void;
  /** The static layers are complete (overlay buffering: they are reused while only the overlay changes). */
  endStatic(): void;
  /** Layer 9: tool feedback. */
  overlay(): void;
}

/** 02 §4.2 rank of each role: static underlays, auto light table, onion skin, the current drawing, static overlays. */
export const ROLE_RANK: Record<SceneEntry['role'], number> = {
  staticUnder: 3,
  autoLight: 4,
  onion: 5,
  current: 6,
  staticOver: 7,
};

/** The matrix an entry is drawn through: its occurrence matrix through the Camera view's `cameraToView`, else the
 *  Drawing view's `drawingToView` (camera-view note §6; the canvas composes what it received, CV3). */
export function entryToView(
  e: SceneEntry,
  cameraToView: Affine | null,
  drawingToView: Affine,
  preview: HeldPreview | null = null,
): Affine {
  const em = entryMatrix(e);
  const m = em && cameraToView ? compose(cameraToView, em) : drawingToView;
  // The live preview moves the selected occurrences (preview note §3) and those under a selected node (§25.8).
  const way = heldWay(preview, e.elementId);
  return way ? compose(way, m) : m;
}

/** The Camera view's order (camera-view note §6; CV1): the kernel's back-to-front order; with `currentOnTop` (02
 *  §10.5) the current drawing's occurrences after the others; the selection's outline entries last. */
export function cameraOrdered(entries: readonly SceneEntry[], currentOnTop: boolean): SceneEntry[] {
  const plain = entries.filter((e) => !e.outline);
  const outlines = entries.filter((e) => e.outline);
  const body = currentOnTop
    ? [...plain.filter((e) => e.role !== 'current'), ...plain.filter((e) => e.role === 'current')]
    : plain;
  return [...body, ...outlines];
}

/** The scene's drawings in layer order (stable within a layer: the kernel's order); the Camera view's order for a
 *  Camera-view answer. */
export function ordered(entries: readonly SceneEntry[], scene?: Scene | null): SceneEntry[] {
  if (scene?.viewType === 'camera') return cameraOrdered(entries, scene.overlays?.currentOnTop ?? false);
  return entries
    .map((e, i) => ({ e, i }))
    .sort((a, b) => ROLE_RANK[a.e.role] - ROLE_RANK[b.e.role] || a.i - b.i)
    .map((x) => x.e);
}

/** One resident drawing of an entry, and how it lies in the view. */
export interface EntryPart {
  key: string;
  toView: Affine;
  /** The vertex stage's envelope (`mappedEntry`). */
  kind: number;
  data: Float32Array | null;
}

/** What of a frame's input says where an entry is drawn. */
export type Placing = Pick<FrameInput, 'cameraToView' | 'drawingToView' | 'preview' | 'split' | 'moved'>;

/**
 * An entry's resident drawings, back to front. `whole`: the entry itself, at its own opacity and with a skin's records
 * drawn once; else a preview's parts, at full opacity. A shadow's copy follows whatever preview moves the entry: its map
 * is applied last, in the view.
 */
export function entryParts(
  e: SceneEntry,
  how: Drawn | undefined,
  input: Placing,
  has: (key: string) => boolean,
): { whole: boolean; parts: EntryPart[] } | null {
  const c = input.cameraToView;
  const copied = copyInView(how?.copy, c);
  const part = (key: string, toView: Affine, kind = 0, data: Float32Array | null = null): EntryPart => ({
    key,
    toView: copied ? compose(copied, toView) : toView,
    kind,
    data,
  });
  // The entry's own mapping: a Camera-view occurrence's (camera-view note §6), else the Drawing view's.
  const own = entryMatrix(e) !== undefined;
  const base = own ? entryToView(e, c, input.drawingToView, null) : input.drawingToView;
  // The Drawing view's Select preview: the drawing as its rest and its moving selection (preview note §3).
  const split = input.split;
  if (split?.drawingId === e.drawingId && !e.outline && has(split.rest) && has(split.selection)) {
    const mm = mappedEntry(base, split.map);
    return {
      whole: false,
      parts: [
        part(split.rest, base),
        part(split.selection, compose(split.transform, mm.toView), mm.kind, mm.data),
      ],
    };
  }
  const key = residentKey(e);
  if (!has(key)) return null;
  // Reposition All's preview: the current drawing through the map (design note 4 §6).
  if (input.moved?.drawingId === e.drawingId && !e.outline) {
    const mm = mappedEntry(base, input.moved.map);
    return { whole: false, parts: [part(key, mm.toView, mm.kind, mm.data)] };
  }
  const toView = own ? entryToView(e, c, input.drawingToView, input.preview) : base;
  return { whole: true, parts: [part(key, toView)] };
}

/** The ink a drawing tool holds, in the place of the drawing it is made on (M7 design note 5 §7.5). */
export type HeldInk = (how: Drawn) => void;

/**
 * Where the current drawing stands in a picture with effects (M7 design note 5 §7.5): `under` when anything of the tree
 * changes how it is drawn, so ink held over it must go through the same; `hidden` when part of what is drawn on it may
 * not be seen: in a clip, as a mask, or with its own picture hidden.
 */
export function currentUnder(scene: Scene | null): { under: boolean; hidden: boolean } {
  const out = { under: false, hidden: false };
  // An empty drawing's places (§24.1): only in a shadow when its elements are hidden, as `effectOnly` says of an entry.
  let [plain, copied] = [false, false];
  const walk = (draws: readonly SceneDraw[], scoped: boolean, clipped: boolean) => {
    for (const d of draws) {
      if (d.kind === 'particles') continue;
      if (d.kind === 'entry' || d.kind === 'stand') {
        const e = d.kind === 'entry' ? scene?.entries[d.entry] : null;
        if (e !== null && (e?.role !== 'current' || e.outline)) continue;
        if (scoped || d.colour || d.copy.length > 0) out.under = true;
        if (clipped || e?.effectOnly || d.colour?.mult[3] === 0) out.hidden = true;
        if (d.kind === 'stand' && d.copy.length > 0) copied = true;
        else if (d.kind === 'stand') plain = true;
        continue;
      }
      if (d.kind === 'clip') walk(d.mask, true, true);
      walk(d.draws, true, clipped || d.kind === 'clip');
    }
  };
  walk(scene?.draws ?? [], false, false);
  if (copied && !plain) out.hidden = true;
  return out;
}

/** The map of a copy in the view, after the entry's own mapping; null without a copy. */
export function copyInView(copy: Affine | null | undefined, cameraToView: Affine | null): Affine | null {
  const back = copy && cameraToView ? invert(cameraToView) : null;
  return copy && cameraToView && back ? compose(cameraToView, compose(copy, back)) : null;
}

/** What moves the picture while a drag is held: the preview, and the camera's output pixels in the view. */
export type Moving = Pick<FrameInput, 'cameraToView' | 'preview'>;

/** A copy's map as the drag held makes it: a shadow that goes along takes its map with it. */
function heldCopy(
  copy: readonly DrawCopy[],
  matrices: ReadonlyMap<string, Affine>,
  e: SceneEntry,
  moving: Moving,
) {
  const { preview, cameraToView } = moving;
  if (copy.length === 0 || !preview?.carried) return copyMap(copy, matrices);
  const way = inCamera(heldWay(preview, e.elementId), cameraToView);
  return copyMap(copy, matrices, (id, map) => carriedCopy(preview, id, way, map));
}

/** The picture with its effects: the tree as it stands, each scope an image of its own. */
function drawTree(
  draws: readonly SceneDraw[],
  entries: readonly SceneEntry[],
  ops: LayerOps,
  isResident: (key: string) => boolean,
  matrices: Map<string, Affine>,
  mask: boolean,
  held: HeldInk | null,
  moving: Moving,
): void {
  for (const d of draws) {
    if (d.kind === 'particles') {
      ops.particles(d, matrices, mask);
      continue;
    }
    if (d.kind === 'entry') {
      const e = entries[d.entry];
      if (!e) continue;
      const how = { colour: d.colour, copy: heldCopy(d.copy, matrices, e, moving), mask };
      if (isResident(residentKey(e))) ops.drawing(e, how);
      if (held && e.role === 'current' && !e.outline) held(how);
      continue;
    }
    if (d.kind === 'stand') {
      held?.({ colour: d.colour, copy: copyMap(d.copy, matrices), mask });
      continue;
    }
    if (d.kind === 'shadowPass') matrices.set(d.effectId, d.matrix);
    if (d.kind === 'clip') {
      ops.begin(d, 'mask');
      drawTree(d.mask, entries, ops, isResident, matrices, true, held, moving);
      ops.end(d, 'mask');
    }
    ops.begin(d, 'content');
    drawTree(d.draws, entries, ops, isResident, matrices, mask, held, moving);
    ops.end(d, 'content');
  }
}

/**
 * Draws one frame. `staticLayers` false reuses the cached static layers (only the overlay changed); `isResident`
 * (by resident key) skips drawings whose geometry has not arrived yet. `effects`: what the view shows of the scene's
 * effects, as `FrameInput.effects`; `held` draws a tool's ink after the current drawing, wherever the tree has it;
 * `moving` is the drag held.
 */
export function drawFrame(
  scene: Scene | null,
  ops: LayerOps,
  isResident: (key: string) => boolean,
  staticLayers: boolean,
  effects: 'tree' | 'plain' | 'picture' = 'tree',
  held: HeldInk | null = null,
  moving: Moving = { cameraToView: null, preview: null },
): void {
  if (staticLayers) {
    ops.background(scene?.background ?? [240, 240, 240, 255]);
    if (scene) {
      if (scene.grid.visible && !scene.grid.overlay) ops.grid(scene.grid, 'under');
      const tree = effects === 'tree' ? scene.draws : null;
      if (tree || effects === 'picture') {
        // Form 1.11: the kernel's tree, the current drawing already forward, or the picture; the selection's outlines
        // over it.
        if (tree) drawTree(tree, scene.entries, ops, isResident, new Map(), false, held, moving);
        else ops.picture();
        for (const e of scene.entries) if (e.outline && isResident(residentKey(e))) ops.drawing(e);
      } else {
        // Without effects an entry that is only an effect's (§24.2, `drawsLimit`) is left out.
        for (const e of ordered(scene.entries, scene))
          if (!e.effectOnly && isResident(residentKey(e))) ops.drawing(e);
      }
      if (scene.grid.visible && scene.grid.overlay) ops.grid(scene.grid, 'over');
    }
    ops.endStatic();
  }
  ops.overlay();
}

/**
 * The drawing-to-view matrix and the vertex stage's map for a preview `map` (design note 4 §6): an affine map is
 * composed into the matrix; a projective or bilinear one is applied to each vertex in drawing units (`packMap`).
 */
export function mappedEntry(
  base: Affine,
  map: PreviewMap | null | undefined,
): { toView: Affine; kind: number; data: Float32Array | null } {
  if (!map) return { toView: base, kind: 0, data: null };
  const packed = packMap(map);
  return packed.affine
    ? { toView: compose(base, packed.affine), kind: 0, data: null }
    : { toView: base, kind: packed.kind, data: packed.data };
}

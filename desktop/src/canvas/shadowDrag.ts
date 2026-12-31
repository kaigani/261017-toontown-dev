// A Drop Shadow's handles in the Camera view (06 §3.4; M7 C7.2b, design note reviews/M7-design-effects-window.md §6): the
// answer's `staging.shadow` (docs/canvas-format.md §24.7), and the map of a drag, the kernel's own
// (`shadow_gesture::dragged`; testdata/shadow-drag.json holds both to it). While a handle is held the window puts the new
// matrix in the `shadowPass` of the same effect, so each copy keeps its own plane, and draws the handles from it; the
// release's command is the kernel's.
import { apply, compose, invert, type Affine } from './geometry';
import type { Scene } from './scene';
import type { SceneDraw } from './sceneDraws';
import { HANDLE_PX, SKEW_OUT_PX, type Pt } from './preview';

/** The least a drag makes an axis of the shadow (the kernel's `MIN_SCALE`). */
const MIN_SCALE = 0.01;

export type ShadowPart = 'inside' | 'corner' | 'side' | 'skew';

export interface ShadowHandle {
  kind: 'corner' | 'side' | 'skew';
  index: number;
  at: Pt;
}

export interface ShadowHandles {
  effectId: string;
  /** The shadow's transform in the effect's own space, in fields. */
  matrix: Affine;
  /** That space at the depth of its origin to camera output pixels. */
  plane: Affine;
  /** The elements' box in it before the transform: left, bottom, right, top. */
  bounds: readonly [number, number, number, number];
  /** View pixels, top-left first and then clockwise. */
  corners: Pt[];
  handles: ShadowHandle[];
}

/** A shadow held by a drag. */
export interface HeldShadow {
  effectId: string;
  matrix: Affine;
  /** An axis is at its least length: the shadow stops there. */
  stopped: boolean;
}

function numbers(v: unknown, n: number, at: string): number[] {
  if (!Array.isArray(v) || v.length !== n) throw new TypeError(`${at}: not ${String(n)} numbers`);
  return v.map((x: unknown, i) => {
    if (typeof x !== 'number' || !Number.isFinite(x))
      throw new TypeError(`${at}/${String(i)}: not a finite number`);
    return x;
  });
}

/** R34: `staging.shadow`; null when absent. */
export function shadowHandlesOf(v: unknown): ShadowHandles | null {
  if (v === undefined || v === null) return null;
  const at = 'staging/shadow';
  if (typeof v !== 'object' || Array.isArray(v)) throw new TypeError(`${at}: not an object`);
  const o = v as Record<string, unknown>;
  if (typeof o['effectId'] !== 'string' || o['effectId'] === '')
    throw new TypeError(`${at}/effectId: not an id`);
  const matrix = numbers(o['matrix'], 6, `${at}/matrix`) as unknown as Affine;
  const plane = numbers(o['plane'], 6, `${at}/plane`) as unknown as Affine;
  for (const [name, m] of [
    ['matrix', matrix],
    ['plane', plane],
  ] as const)
    if (!invert(m)) throw new TypeError(`${at}/${name}: a singular matrix`);
  const bounds = numbers(o['bounds'], 4, `${at}/bounds`) as [number, number, number, number];
  if (bounds[0] > bounds[2] || bounds[1] > bounds[3])
    throw new TypeError(`${at}/bounds: least above greatest`);
  const corners = o['corners'];
  if (!Array.isArray(corners) || corners.length !== 4) throw new TypeError(`${at}/corners: not four points`);
  const list = o['handles'];
  // Four corners, four sides and two slants at the most.
  if (!Array.isArray(list) || list.length > 10)
    throw new TypeError(`${at}/handles: not a list of at most ten`);
  return {
    effectId: o['effectId'],
    matrix,
    plane,
    bounds,
    corners: corners.map((c, i) => numbers(c, 2, `${at}/corners/${String(i)}`) as unknown as Pt),
    handles: list.map((h: unknown, i): ShadowHandle => {
      const where = `${at}/handles/${String(i)}`;
      if (typeof h !== 'object' || h === null) throw new TypeError(`${where}: not an object`);
      const r = h as Record<string, unknown>;
      const { kind, index } = r;
      if (kind !== 'corner' && kind !== 'side' && kind !== 'skew')
        throw new TypeError(`${where}/kind: unknown`);
      if (
        typeof index !== 'number' ||
        !Number.isInteger(index) ||
        index < 0 ||
        index >= (kind === 'skew' ? 2 : 4)
      )
        throw new TypeError(`${where}/index: not a handle's`);
      return { kind, index, at: numbers(r['at'], 2, `${where}/at`) as unknown as Pt };
    }),
  };
}

/** The shadow's transform `m` after `part` (with `index`) is dragged from `from` to `to`, points of the effect's own
 *  space in fields: the kernel's `shadow_gesture::dragged`, line by line. */
export function draggedShadow(
  m: Affine,
  bounds: ShadowHandles['bounds'],
  part: ShadowPart,
  index: number,
  from: Pt,
  to: Pt,
  constrain: boolean,
): { matrix: Affine; stopped: boolean } | null {
  const [left, bottom, right, top] = bounds;
  if (part === 'inside') {
    let dx = to[0] - from[0];
    let dy = to[1] - from[1];
    if (constrain) {
      if (Math.abs(dx) >= Math.abs(dy)) dy = 0;
      else dx = 0;
    }
    return { matrix: [m[0], m[1], m[2], m[3], m[4] + dx, m[5] + dy], stopped: false };
  }
  const back = invert(m);
  if (!back) return null;
  const a = apply(back, from[0], from[1]);
  const b = apply(back, to[0], to[1]);
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const [w, h] = [right - left, top - bottom];
  let stopped = false;
  const held = (s: number, axis: number) => {
    const least = axis > 0 ? Math.min(MIN_SCALE / axis, 1) : 1;
    if (Math.abs(s) >= least) return s;
    stopped = true;
    return s < -1e-9 ? -least : least;
  };
  const [lx, ly] = [Math.hypot(m[0], m[1]), Math.hypot(m[2], m[3])];
  const scaled = (x: number, y: number, ox: number, oy: number): Affine => {
    const [sx, sy] = [held(x, lx), held(y, ly)];
    return compose(m, [sx, 0, 0, sy, ox * (1 - sx), oy * (1 - sy)]);
  };
  let out: Affine;
  if (part === 'corner') {
    // The way from the opposite corner to this one.
    const wide = index === 1 || index === 2 ? w : -w;
    const high = index < 2 ? h : -h;
    const ox = wide > 0 ? left : right;
    const oy = high > 0 ? bottom : top;
    if (constrain) {
      const k = held(
        ((wide + dx) * wide + (high + dy) * high) / (wide * wide + high * high),
        Math.min(lx, ly),
      );
      out = scaled(k, k, ox, oy);
    } else out = scaled((wide + dx) / wide, (high + dy) / high, ox, oy);
  } else if (part === 'side') {
    if (index === 0) out = scaled(1, (h + dy) / h, 0, bottom);
    else if (index === 1) out = scaled((w + dx) / w, 1, left, 0);
    else if (index === 2) out = scaled(1, (h - dy) / h, 0, top);
    else out = scaled((w - dx) / w, 1, right, 0);
  } else if (index === 0) {
    const k = dx / h;
    out = compose(m, [1, 0, k, 1, -k * bottom, 0]);
  } else {
    const k = dy / w;
    out = compose(m, [1, k, 0, 1, 0, -k * left]);
  }
  return out.every((v) => Number.isFinite(v)) ? { matrix: out, stopped } : null;
}

/** The box's corners and the handles in view pixels, the kernel's `Shadow::handles`: none of an axis without size. */
export function shadowHandlesAt(s: ShadowHandles, cameraToView: Affine, matrix: Affine): ShadowHandles {
  const to = compose(compose(cameraToView, s.plane), matrix);
  const [left, bottom, right, top] = s.bounds;
  const c = [
    apply(to, left, top),
    apply(to, right, top),
    apply(to, right, bottom),
    apply(to, left, bottom),
  ] as [Pt, Pt, Pt, Pt];
  const mid = (a: Pt, b: Pt): Pt => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const sides: Pt[] = [mid(c[0], c[1]), mid(c[1], c[2]), mid(c[2], c[3]), mid(c[3], c[0])];
  const centre = mid(c[0], c[2]);
  const wide = right - left > 1e-9;
  const high = top - bottom > 1e-9;
  // The top and the bottom scale the height, the right and the left the width.
  const has = (i: number) => (i % 2 === 0 ? high : wide);
  const handles: ShadowHandle[] = [];
  if (wide && high) c.forEach((at, index) => handles.push({ kind: 'corner', index, at }));
  sides.forEach((at, index) => {
    if (has(index)) handles.push({ kind: 'side', index, at });
  });
  sides.slice(0, 2).forEach((s, index) => {
    const [dx, dy] = [s[0] - centre[0], s[1] - centre[1]];
    const far = Math.hypot(dx, dy);
    if (!has(index) || far <= 1e-9) return;
    const k = SKEW_OUT_PX / far;
    handles.push({ kind: 'skew', index, at: [s[0] + dx * k, s[1] + dy * k] });
  });
  return { ...s, matrix, corners: c, handles };
}

/** Whether a press's answer grabbed a shadow. */
export function isShadowGrab(g: Record<string, unknown> | null): boolean {
  return g?.['kind'] === 'shadow';
}

/** The shadow as a drag from `from` to `to` (view pixels) holds it, for the press's grab `g`; null for another grab, or
 *  when the answer no longer shows that shadow. */
export function heldShadow(
  scene: Scene,
  g: Record<string, unknown> | null,
  from: Pt,
  to: Pt,
  constrain: boolean,
): HeldShadow | null {
  const s = scene.staging?.shadow ?? null;
  const toView = scene.camera?.cameraToView ?? null;
  if (!g || !isShadowGrab(g) || !s || !toView || g['effectId'] !== s.effectId) return null;
  const back = invert(compose(toView, s.plane));
  const part = g['handle'];
  const index = g['index'];
  if (!back || typeof index !== 'number') return null;
  if (part !== 'inside' && part !== 'corner' && part !== 'side' && part !== 'skew') return null;
  const at = (p: Pt) => apply(back, p[0], p[1]);
  const r = draggedShadow(s.matrix, s.bounds, part, index, at(from), at(to), constrain);
  return r && { effectId: s.effectId, ...r };
}

function redrawn(draws: readonly SceneDraw[], held: HeldShadow): SceneDraw[] {
  return draws.map((d) => {
    if (d.kind === 'entry' || d.kind === 'stand' || d.kind === 'particles') return d;
    const inside = { ...d, draws: redrawn(d.draws, held) };
    if (inside.kind === 'clip') return { ...inside, mask: redrawn(inside.mask, held) };
    if (inside.kind === 'shadowPass' && inside.effectId === held.effectId)
      return { ...inside, matrix: [...held.matrix] };
    return inside;
  });
}

/** `scene` with the held matrix in its picture and its handles. */
export function withHeldShadow(scene: Scene, held: HeldShadow | null): Scene {
  const st = scene.staging ?? null;
  const toView = scene.camera?.cameraToView ?? null;
  if (!held || !st?.shadow || !toView || st.shadow.effectId !== held.effectId) return scene;
  return {
    ...scene,
    ...(scene.draws ? { draws: redrawn(scene.draws, held) } : {}),
    staging: { ...st, shadow: shadowHandlesAt(st.shadow, toView, held.matrix) },
  };
}

/** The cursor over `p`, by the kernel's hit rule (`Shadow::part_at`): corners, sides, slants, then the box. */
export function shadowCursor(s: ShadowHandles, p: Pt): string | null {
  const h = s.handles.find((x) => Math.hypot(x.at[0] - p[0], x.at[1] - p[1]) <= HANDLE_PX);
  if (h) return alongScreen(s, h);
  const c = s.corners;
  // Inside a parallelogram: on one side of all four edges.
  const sides = c.map((a, i) => {
    const b = c[(i + 1) % 4] ?? a;
    return (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
  });
  return sides.every((v) => v >= 0) || sides.every((v) => v <= 0) ? 'move' : null;
}

/** A resize cursor along the way a handle goes on screen: a turned or slanted shadow's sides do not run with the
 *  window's. */
function alongScreen(s: ShadowHandles, h: ShadowHandle): string {
  const c = s.corners;
  const [a, b] = [c[0] ?? [0, 0], c[2] ?? [0, 0]];
  const centre: Pt = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  let dx = h.at[0] - centre[0];
  let dy = h.at[1] - centre[1];
  if (h.kind === 'skew') {
    // Along its side, not away from it.
    const p = c[h.index] ?? centre;
    const q = c[h.index + 1] ?? centre;
    [dx, dy] = [q[0] - p[0], q[1] - p[1]];
  }
  const turn = (((Math.atan2(dy, dx) * 180) / Math.PI + 180) % 180) / 45;
  return ['ew-resize', 'nwse-resize', 'ns-resize', 'nesw-resize'][Math.round(turn) % 4] ?? 'ew-resize';
}

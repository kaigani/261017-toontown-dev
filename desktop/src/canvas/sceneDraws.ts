// The Camera view's picture with effects: the scene answer's `draws` (form 1.11, docs/canvas-format.md §24; M7 C7.2b,
// design note reviews/M7-design-effects-window.md §7.2) with its particles (form 1.12, §25; C7.3b). Validated here, rules
// R30-R33 and R36: a malformed tree refuses the answer, never half-applied.

import { compose, invert, type Affine } from './geometry';
import type { Matrix, Rgba, SceneEntry } from './scene';

/** `c × mult + add` on the straight colour, 0-255; red, green, blue, alpha. */
export interface DrawColour {
  mult: [number, number, number, number];
  add: [number, number, number, number];
}

/** A shadow that a copy goes through: its effect's own space in fields, at the copied element's depth, to camera output
 *  pixels. */
export interface DrawCopy {
  effectId: string;
  plane: Matrix;
}

export interface EntryDraw {
  kind: 'entry';
  /** Which of the answer's entries. */
  entry: number;
  /** A shadow's copy: the shadows around it, the innermost first; empty for the entry itself. */
  copy: DrawCopy[];
  colour: DrawColour | null;
}

/** Where the current drawing stands under effects while it has nothing to draw (ruling G-46 item 2): only the ink a tool
 *  holds on it is drawn there. */
export interface StandDraw {
  kind: 'stand';
  copy: DrawCopy[];
  colour: DrawColour | null;
}

export type ScopeDraw =
  | { kind: 'clip'; effectId: string; inverted: boolean; mask: SceneDraw[]; draws: SceneDraw[] }
  | { kind: 'flatten'; effectId: string; colour: DrawColour; draws: SceneDraw[] }
  /** The radius in camera output pixels; the angle in degrees, or null in all directions. */
  | { kind: 'blur'; effectId: string; radius: number; angle: number | null; draws: SceneDraw[] }
  | {
      kind: 'shadowPass';
      effectId: string;
      matrix: Matrix;
      rgb: [number, number, number];
      opacity: number;
      draws: SceneDraw[];
    };

/** Places and pictures that are drawn together. */
export type ParticlesShown = Pick<ParticlesDraw, 'stamp' | 'sprites' | 'through'>;

/** A particle block at the frame, or a shadow's copy of it (form 1.12, §25.1). Its places and its sprites' pictures are
 *  asked for by their stamps, 16 lower-case hexadecimal digits each. */
export interface ParticlesDraw {
  kind: 'particles';
  effectId: string;
  blockId: string;
  /** The places, which have gone through the shadows of `copy` already. */
  stamp: string;
  /** The artwork. */
  sprites: string;
  /** As an entry's: the display's. */
  opacity: number;
  /** The sky behind the block: its colours at the top and at the bottom of the frame. */
  background: [Rgba, Rgba] | null;
  /** The shadows around it, each plane at the depth of the effect's origin. */
  copy: DrawCopy[];
  /** What the places have gone through: `copyMap` with the shadows as the kernel sent them. */
  through: Affine | null;
  colour: DrawColour | null;
  /** What is drawn while its own places or pictures are awaited, as an entry's `drawn`: the block's last that were
   *  there. */
  drawn?: ParticlesShown;
}

/** One part of the picture, back to front. */
export type SceneDraw = EntryDraw | StandDraw | ParticlesDraw | ScopeDraw;

/** Why an answer with effects acting has no tree. */
export type DrawsLimit = 'effectNesting' | 'draws';

/** A copy's map (§24.2): through each shadow in turn, the innermost first, `plane × matrix × plane^-1`. `matrices` gives a
 *  shadow's, and `held` what a drag makes of its map (§25.8). */
export function copyMap(
  copy: readonly DrawCopy[],
  matrices: ReadonlyMap<string, Affine>,
  held?: (effectId: string, map: Affine) => Affine,
): Affine | null {
  let out: Affine | null = null;
  for (const c of copy) {
    const m = matrices.get(c.effectId);
    const back = invert(c.plane);
    if (!m || !back) continue;
    const still = compose(c.plane, compose(m, back));
    const k = held ? held(c.effectId, still) : still;
    out = out ? compose(k, out) : k;
  }
  return out;
}

/** The bounds of R32, the kernel's (`effect_scene::MAX_NESTING`, `MAX_DRAWS`). */
export const MAX_NESTING = 32;
export const MAX_DRAWS = 65_536;

/** A stamp as the kernel writes it. */
export const STAMP = /^[0-9a-f]{16}$/;

const obj = (v: unknown): Record<string, unknown> | null =>
  typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null;

function within(v: unknown, low: number, high: number, where: string): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) throw new TypeError(`${where}: not a finite number`);
  if (v < low || v > high) throw new TypeError(`${where}: outside ${String(low)} to ${String(high)}`);
  return v;
}

function four(v: unknown, low: number, high: number, where: string): [number, number, number, number] {
  if (!Array.isArray(v) || v.length !== 4) throw new TypeError(`${where}: not four numbers`);
  return v.map((x: unknown, i) => within(x, low, high, `${where}/${String(i)}`)) as [
    number,
    number,
    number,
    number,
  ];
}

function colourOf(v: unknown, where: string): DrawColour {
  const o = obj(v);
  if (!o) throw new TypeError(`${where}: not an object`);
  return { mult: four(o['mult'], 0, 1, `${where}/mult`), add: four(o['add'], -255, 255, `${where}/add`) };
}

function stampOf(v: unknown, where: string): string {
  if (typeof v !== 'string' || !STAMP.test(v))
    throw new TypeError(`${where}: not 16 lower-case hexadecimal digits`);
  return v;
}

/** R36: the sky of a block. */
function skyOf(v: unknown, where: string): [Rgba, Rgba] | null {
  if (v === undefined) return null;
  if (!Array.isArray(v) || v.length !== 2) throw new TypeError(`${where}: not two colours`);
  return v.map((c: unknown, i) => {
    if (!Array.isArray(c) || c.length !== 4 || !c.every((n) => Number.isInteger(n) && n >= 0 && n <= 255))
      throw new TypeError(`${where}/${String(i)}: not an RGBA8`);
    return c as Rgba;
  }) as [Rgba, Rgba];
}

function matrixOf(v: unknown, where: string): Matrix {
  if (!Array.isArray(v) || v.length !== 6) throw new TypeError(`${where}: not a matrix`);
  const m = v.map((x: unknown, i) =>
    within(x, -Number.MAX_VALUE, Number.MAX_VALUE, `${where}/${String(i)}`),
  ) as Matrix;
  if (m[0] * m[3] - m[1] * m[2] === 0) throw new TypeError(`${where}: a singular matrix`);
  return m;
}

function idOf(v: unknown, where: string): string {
  if (typeof v !== 'string' || v === '') throw new TypeError(`${where}: not an id`);
  return v;
}

/** R30: `drawsLimit`. */
export function drawsLimitOf(v: unknown, camera: boolean, minor: number): DrawsLimit | null {
  if (v === undefined || v === null) return null;
  if (!camera || minor < 11)
    throw new TypeError('drawsLimit: only in a Camera view answer of form 1.11 or later');
  if (v !== 'effectNesting' && v !== 'draws') throw new TypeError('drawsLimit: unknown');
  return v;
}

/** R30-R33: `draws` over the answer's `entries`; null when absent. */
export function drawsOf(
  v: unknown,
  camera: boolean,
  minor: number,
  entries: readonly Pick<SceneEntry, 'outline' | 'effectOnly' | 'role'>[],
): SceneDraw[] | null {
  if (v === undefined || v === null) return null;
  if (!camera || minor < 11) throw new TypeError('draws: only in a Camera view answer of form 1.11 or later');
  let count = 0;
  const drawn = new Map<number, number>();
  // The shadows around, the outermost first.
  const around: string[] = [];
  const sent = new Map<string, Affine>();

  const list = (x: unknown, where: string, depth: number, mask: boolean): SceneDraw[] => {
    if (!Array.isArray(x)) throw new TypeError(`${where}: not an array`);
    return x.map((d: unknown, i) => one(d, `${where}/${String(i)}`, depth, mask));
  };

  const copies = (o: Record<string, unknown>, at: string): DrawCopy[] => {
    const raw = o['copy'] ?? [];
    if (!Array.isArray(raw)) throw new TypeError(`${at}/copy: not an array`);
    const copy = raw.map((c: unknown, i): DrawCopy => {
      const where = `${at}/copy/${String(i)}`;
      const k = obj(c);
      if (!k) throw new TypeError(`${where}: not an object`);
      return {
        effectId: idOf(k['effectId'], `${where}/effectId`),
        plane: matrixOf(k['plane'], `${where}/plane`),
      };
    });
    if (copy.length !== around.length || copy.some((c, i) => c.effectId !== around[around.length - 1 - i]))
      throw new TypeError(`${at}/copy: not the shadows around it`);
    return copy;
  };
  const drawColour = (o: Record<string, unknown>, at: string) =>
    o['colour'] === undefined ? null : colourOf(o['colour'], `${at}/colour`);

  const one = (x: unknown, at: string, depth: number, mask: boolean): SceneDraw => {
    const o = obj(x);
    if (!o) throw new TypeError(`${at}: not an object`);
    count += 1;
    if (count > MAX_DRAWS) throw new TypeError(`${at}: more than ${String(MAX_DRAWS)} draws`);
    if (o['particles'] !== undefined) return particles(o, at);
    if (o['scope'] !== undefined) return scope(o, at, depth + 1, mask);
    if (o['current'] !== undefined) {
      if (o['current'] !== true) throw new TypeError(`${at}/current: not true`);
      if (o['entry'] !== undefined) throw new TypeError(`${at}/current: beside an entry`);
      if (entries.some((e) => e.role === 'current' && !e.outline))
        throw new TypeError(`${at}/current: the current drawing is an entry`);
      return { kind: 'stand', copy: copies(o, at), colour: drawColour(o, at) };
    }
    const entry = o['entry'];
    const e = typeof entry === 'number' && Number.isInteger(entry) ? entries[entry] : undefined;
    if (typeof entry !== 'number' || !e) throw new TypeError(`${at}/entry: not an entry`);
    if (e.outline) throw new TypeError(`${at}/entry: an outline entry`);
    const copy = copies(o, at);
    if (copy.length === 0 && !mask) {
      if (e.effectOnly) throw new TypeError(`${at}/entry: effectOnly, drawn in place`);
      drawn.set(entry, (drawn.get(entry) ?? 0) + 1);
    }
    return { kind: 'entry', entry, copy, colour: drawColour(o, at) };
  };

  // R36.
  const particles = (o: Record<string, unknown>, at: string): ParticlesDraw => {
    const p = obj(o['particles']);
    if (minor < 12) throw new TypeError(`${at}/particles: only in an answer of form 1.12 or later`);
    if (!p) throw new TypeError(`${at}/particles: not an object`);
    if (o['entry'] !== undefined) throw new TypeError(`${at}/particles: beside an entry`);
    const copy = copies(o, at);
    return {
      kind: 'particles',
      effectId: idOf(p['effectId'], `${at}/particles/effectId`),
      blockId: idOf(p['blockId'], `${at}/particles/blockId`),
      stamp: stampOf(p['stamp'], `${at}/particles/stamp`),
      sprites: stampOf(p['sprites'], `${at}/particles/sprites`),
      opacity: within(p['opacity'], 0, 1, `${at}/particles/opacity`),
      background: skyOf(p['background'], `${at}/particles/background`),
      copy,
      through: copyMap(copy, sent),
      colour: drawColour(o, at),
    };
  };

  const scope = (o: Record<string, unknown>, at: string, depth: number, mask: boolean): ScopeDraw => {
    if (depth > MAX_NESTING) throw new TypeError(`${at}: nested deeper than ${String(MAX_NESTING)}`);
    const effectId = idOf(o['effectId'], `${at}/effectId`);
    const inside = () => list(o['draws'], `${at}/draws`, depth, mask);
    switch (o['scope']) {
      case 'clip': {
        if (typeof o['inverted'] !== 'boolean') throw new TypeError(`${at}/inverted: not a boolean`);
        const shape = list(o['mask'], `${at}/mask`, depth, true);
        return { kind: 'clip', effectId, inverted: o['inverted'], mask: shape, draws: inside() };
      }
      case 'flatten':
        return {
          kind: 'flatten',
          effectId,
          colour: colourOf(o['colour'], `${at}/colour`),
          draws: inside(),
        };
      case 'blur':
        return {
          kind: 'blur',
          effectId,
          radius: within(o['radius'], 0, 100, `${at}/radius`),
          angle:
            o['angle'] === undefined
              ? null
              : within(o['angle'], -Number.MAX_VALUE, Number.MAX_VALUE, `${at}/angle`),
          draws: inside(),
        };
      case 'shadowPass': {
        const rgb = o['rgb'];
        if (
          !Array.isArray(rgb) ||
          rgb.length !== 3 ||
          !rgb.every((c) => Number.isInteger(c) && c >= 0 && c <= 255)
        )
          throw new TypeError(`${at}/rgb: not an RGB8 triple`);
        const matrix = matrixOf(o['matrix'], `${at}/matrix`);
        const opacity = within(o['opacity'], 0, 1, `${at}/opacity`);
        around.push(effectId);
        sent.set(effectId, matrix);
        const draws = inside();
        around.pop();
        return {
          kind: 'shadowPass',
          effectId,
          matrix,
          rgb: rgb as [number, number, number],
          opacity,
          draws,
        };
      }
      default:
        throw new TypeError(`${at}/scope: unknown`);
    }
  };

  const draws = list(v, 'draws', 0, false);
  entries.forEach((e, i) => {
    if (!e.outline && !e.effectOnly && drawn.get(i) !== 1)
      throw new TypeError(
        `entries/${String(i)}: drawn ${String(drawn.get(i) ?? 0)} times in draws, not once`,
      );
  });
  return draws;
}

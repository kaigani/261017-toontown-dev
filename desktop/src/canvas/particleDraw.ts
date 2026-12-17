// What both back ends are told of a particle block's draw (docs/canvas-format.md §25; M7 C7.3b, design note
// reviews/M7-design-particles-window.md §4): one instanced call for a block, each place a quad that shows its sprite from
// the sheet, and the sky behind the block. The shaders' rules are stated once here, as the two languages spell them.

import { compose, invert, type Affine } from './geometry';
import type { SheetSize } from './particles';
import type { Region } from './scopes';
import { copyMap, type ParticlesDraw, type ParticlesShown } from './sceneDraws';
import { unitColour } from './webgl2Scopes';

/** Floats of `packParticles` and `packSky`. */
export const PARTICLE_FLOATS = 36;
/** The width of the texture that holds the sprites' cells, two texels a sprite. */
export const CELLS_WIDTH = 2048;
/** Clear texels around a sprite in its cell, at the sheet's own size (§25.6). */
export const MARGIN = 16;
/** How far outside its sprite a quad ends: in device pixels, what the four reads and half a pixel's diagonal reach; and
 *  in texels of the halving that is read, what the filter and the last covered texel reach. */
export const REACH_PX = 1.1;
export const REACH_TEXELS = 1.5;

/** What of a frame moves a block while something is held. */
export interface Held {
  cameraToView: Affine | null;
  preview: { transform: Affine; elements: ReadonlySet<string> } | null;
}

/** The places and the pictures a draw shows now. */
export const shownOf = (d: ParticlesDraw): ParticlesShown => d.drawn ?? d;

/**
 * What a held drag does to a block's places, at the depth of the effect's origin, in camera output pixels; null: nothing.
 * `matrices` are the shadows' as they are drawn now. A place the kernel sent has gone through the shadows around its draw
 * as they were (`through`), so it comes back out of them, takes the element's own move, and goes through them again.
 */
export function heldMove(d: ParticlesDraw, matrices: ReadonlyMap<string, Affine>, held: Held): Affine | null {
  const now = copyMap(d.copy, matrices);
  const was = shownOf(d).through;
  const same = now === was || (now !== null && was !== null && now.every((v, i) => v === was[i]));
  const c = held.cameraToView;
  const back = c && held.preview?.elements.has(d.effectId) ? invert(c) : null;
  const move = c && back && held.preview ? compose(back, compose(held.preview.transform, c)) : null;
  if (same && !move) return null;
  const out = was ? invert(was) : null;
  let m: Affine = out ?? [1, 0, 0, 1, 0, 0];
  if (move) m = compose(move, m);
  return now ? compose(now, m) : m;
}

/** Camera output pixels to the pixels of the image drawn into: the view's, with a scope's margin. */
const intoRegion = ([a, b, c, d, e, f]: Affine, region: Region | null): Affine => [
  a,
  b,
  c,
  d,
  e + (region?.margin[0] ?? 0),
  f + (region?.margin[1] ?? 0),
];

/** What a back end knows when it draws a block. */
export interface ParticleFrame {
  /** Camera output pixels to the view's device pixels. */
  toDevice: Affine;
  /** The camera's output size. */
  camera: [number, number];
  region: Region | null;
  /** The size of the image drawn into, or of the part of it that is. */
  size: [number, number];
}

/** The uniforms of a block's places. `move`: `heldMove`'s. */
export function packParticles(
  out: Float32Array,
  d: ParticlesDraw,
  move: Affine | null,
  of: ParticleFrame,
  sheet: SheetSize,
): void {
  const [cx, cy] = [of.camera[0] / 2, of.camera[1] / 2];
  const m = move ?? [1, 0, 0, 1, 0, 0];
  out.set([m[0], m[1], m[2], m[3]], 0);
  out.set([m[0] * cx + m[2] * cy + m[4] - cx, m[1] * cx + m[3] * cy + m[5] - cy, cx, cy], 4);
  const v = intoRegion(of.toDevice, of.region);
  out.set([v[0], v[1], v[2], v[3], v[4], v[5], of.size[0], of.size[1]], 8);
  packColour(out, d);
  out.set([sheet.scale, sheet.levels - 1, sheet.width, sheet.height], 24);
  out[28] = d.colour ? 1 : 0;
}

function packColour(out: Float32Array, d: ParticlesDraw): void {
  const c = d.colour ? unitColour(d.colour) : { mult: [1, 1, 1, 1], add: [0, 0, 0, 0] };
  out.set(c.mult, 16);
  out.set(c.add, 20);
}

/** The uniforms of a block's sky; false: it has none, or no place in this view. */
export function packSky(out: Float32Array, d: ParticlesDraw, of: ParticleFrame): boolean {
  const back = d.background && invert(intoRegion(of.toDevice, of.region));
  if (!d.background || !back) return false;
  const [w, h] = of.camera;
  out.set([back[0], back[1], back[2], back[3], back[4], back[5], w, h], 0);
  out.set([Math.max(w, h), of.size[1], 0, 0], 8);
  packColour(out, d);
  out[28] = d.colour ? 1 : 0;
  d.background.forEach((c, i) => {
    out.set(
      c.map((v) => v / 255),
      [12, 32][i] ?? 12,
    );
  });
  return true;
}

/** The cells of a sheet as texels: left, top, width, height; then the origin. */
export function packCells(cells: Float32Array): { data: Float32Array; height: number } {
  const texels = Math.max(1, cells.length / 8) * 2;
  const height = Math.ceil(texels / CELLS_WIDTH);
  const data = new Float32Array(CELLS_WIDTH * height * 4);
  data.set(cells);
  return { data, height };
}

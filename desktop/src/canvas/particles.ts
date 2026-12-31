// The places of the particles a Camera view shows (TTPP, docs/canvas-format.md §25.3; M7 C7.3b, design note
// reviews/M7-design-particles-window.md §3). The kernel makes them; the window only lays the sprites' pictures there.

const HEADER = 40;
const ENTRY = 24;
/** The bytes of one place: six floats (the sprite's plane to the camera's output pixels), `nearer`, then the variant and
 *  the opacity in two bytes each. */
export const PLACE_BYTES = 32;
/** The kernel's bounds (`particle_view::MAX_STAMPS`, `MAX_PLACES`). */
export const MAX_STAMPS = 64;
export const MAX_PLACES = 65_536;

/** The places of one block at one frame, back to front, as the back end uploads them. */
export interface BlockPlaces {
  count: number;
  /** `count` × `PLACE_BYTES`, little-endian, in the answer's own buffer. */
  bytes: Uint8Array;
}

export interface ParticlePlaces {
  generation: bigint;
  opening: bigint;
  /** By stamp. */
  blocks: ReadonlyMap<string, BlockPlaces>;
  /** By stamp, why the final renderer refuses a block too. */
  refused: ReadonlyMap<string, string>;
  /** By stamp, the job that simulates a block whose frame is far away. */
  pending: ReadonlyMap<string, string>;
  /** The blocks whose job the person cancelled. */
  cancelled: ReadonlySet<string>;
}

/** Decodes a `canvas_particles` answer. Throws `TypeError` naming what it refuses. */
export function decodePlaces(payload: ArrayBuffer): ParticlePlaces {
  const v = new DataView(payload);
  if (payload.byteLength < HEADER || v.getUint32(0, false) !== 0x54545050) throw new TypeError('TTPP: magic');
  if (v.getUint32(4, true) !== 1) throw new TypeError('TTPP: version');
  const count = v.getUint32(24, true);
  const total = v.getUint32(28, true);
  if (count > MAX_STAMPS || total > MAX_PLACES) throw new TypeError('TTPP: bounds');
  const first = HEADER + count * ENTRY;
  if (
    Number(v.getBigUint64(32, true)) !== payload.byteLength ||
    payload.byteLength < first + total * PLACE_BYTES
  )
    throw new TypeError('TTPP: size');
  const blocks = new Map<string, BlockPlaces>();
  const refused = new Map<string, string>();
  const pending = new Map<string, string>();
  const cancelled = new Set<string>();
  // The places follow one another in the blocks' order, then the texts.
  let place = first;
  let text = first + total * PLACE_BYTES;
  for (let i = 0; i < count; i += 1) {
    const at = HEADER + i * ENTRY;
    const stamp = v.getBigUint64(at, true).toString(16).padStart(16, '0');
    const state = v.getUint32(at + 8, true);
    const n = v.getUint32(at + 12, true);
    const from = Number(v.getBigUint64(at + 16, true));
    if (state === 0) {
      if (from !== place) throw new TypeError(`TTPP: block ${String(i)}: offset`);
      place += n * PLACE_BYTES;
      if (place > first + total * PLACE_BYTES) throw new TypeError(`TTPP: block ${String(i)}: count`);
      blocks.set(stamp, { count: n, bytes: new Uint8Array(payload, from, n * PLACE_BYTES) });
    } else if (state <= 3) {
      if (from !== text) throw new TypeError(`TTPP: block ${String(i)}: offset`);
      text += n;
      if (text > payload.byteLength || (state === 3 && n !== 0))
        throw new TypeError(`TTPP: block ${String(i)}: count`);
      if (state === 3) cancelled.add(stamp);
      else
        (state === 1 ? refused : pending).set(
          stamp,
          new TextDecoder().decode(new Uint8Array(payload, from, n)),
        );
    } else throw new TypeError(`TTPP: block ${String(i)}: state`);
  }
  if (place !== first + total * PLACE_BYTES || text !== payload.byteLength) throw new TypeError('TTPP: size');
  return {
    generation: v.getBigUint64(8, true),
    opening: v.getBigUint64(16, true),
    blocks,
    refused,
    pending,
    cancelled,
  };
}

const SHEET_HEADER = 64;
const CELL = 16;
/** The kernel's bounds of a sheet (`sprite_view`): its bytes, and the steps of its scale. */
export const MAX_SHEET_BYTES = 64 * 1024 * 1024;
export const MAX_STEP = 20;
/** The kernel's bound of the colours a sheet is drawn in that are being chosen (`sprite_view::MAX_HELD`). */
export const MAX_HELD = 16;
const MAX_SIDE = 4096;
const LEVELS = 4;

/** The pictures of an artwork's sprites, as the final renderer draws them: one image with its halvings (TTSP, §25.6). */
export interface SpriteSheet {
  generation: bigint;
  opening: bigint;
  /** The artwork: a draw's `sprites`. */
  stamp: string;
  /** The square root of two to this power is `scale`: texels a unit of the sprite's space. */
  step: number;
  scale: number;
  /** Nothing in it is finer than a gradient: half a texel a pixel shows it whole. */
  soft: boolean;
  /** The sprites are the scene's own drawings: a colour being chosen can be in them. */
  own: boolean;
  width: number;
  height: number;
  /** Premultiplied RGBA8, each half the size of the one before. */
  levels: Uint8Array[];
  /** Eight numbers a sprite: its cell's left, top, width and height in texels, where its origin lies, and two zeros. */
  cells: Float32Array;
  /** Of pixels. */
  bytes: number;
}

/** The width of the texture that holds the sprites' cells, two texels a sprite. */
export const CELLS_WIDTH = 2048;

/** The rows of that texture a sheet's cells take. */
export const cellRows = (cells: Float32Array): number =>
  Math.ceil((Math.max(1, cells.length / 8) * 2) / CELLS_WIDTH);

/** What a sheet takes on a device: its levels and its cells' texture of four 32-bit channels a texel. The one figure of
 *  both back ends and of the bound the scopes share with the particles (design note 7 §4.2; ruling G-63 item 2). */
export const sheetBytes = (s: Pick<SpriteSheet, 'bytes' | 'cells'>): number =>
  s.bytes + CELLS_WIDTH * cellRows(s.cells) * 16;

/** What a back end keeps of a sheet once its pixels are on the device. */
export interface SheetSize {
  scale: number;
  width: number;
  height: number;
  levels: number;
}

export const sheetSize = (s: SpriteSheet): SheetSize => ({
  scale: s.scale,
  width: s.width,
  height: s.height,
  levels: s.levels.length,
});

/** The texels a unit at a step. */
export const stepScale = (step: number): number => 2 ** (step / 2);

/** The clear texels around a sprite in its cell: two of the last halving's grid. */
const MARGIN = 2 * 2 ** (LEVELS - 1);

/** Whether a cell is one §25.6 allows (ruling G-63 item 3): on the grid of the last halving, inside the sheet, a
 *  drawing's at least its two margins and one grid wide and high, and one that draws nothing all 0, its origin too. */
function isCell(
  [x, y, w, h]: [number, number, number, number],
  [ox, oy]: [number, number],
  [width, height]: [number, number],
): boolean {
  const grid = 2 ** (LEVELS - 1);
  if (w === 0 || h === 0) return x === 0 && y === 0 && w === 0 && h === 0 && ox === 0 && oy === 0;
  return (
    [x, y, w, h].every((n) => n % grid === 0) &&
    Math.min(w, h) >= 2 * MARGIN + grid &&
    x + w <= width &&
    y + h <= height &&
    Number.isFinite(ox) &&
    Number.isFinite(oy)
  );
}

/** Decodes a `canvas_sprites` answer. Throws `TypeError` naming what it refuses. */
export function decodeSheet(payload: ArrayBuffer): SpriteSheet {
  const v = new DataView(payload);
  if (payload.byteLength < SHEET_HEADER || v.getUint32(0, false) !== 0x54545350)
    throw new TypeError('TTSP: magic');
  if (v.getUint32(4, true) !== 1) throw new TypeError('TTSP: version');
  const step = v.getInt32(32, true);
  const flags = v.getUint32(36, true);
  const [width, height] = [v.getUint32(40, true), v.getUint32(44, true)];
  const count = v.getUint32(52, true);
  const least = 2 ** (LEVELS - 1);
  if (
    Math.abs(step) > MAX_STEP ||
    flags > 3 ||
    v.getUint32(48, true) !== LEVELS ||
    count > MAX_PLACES ||
    [width, height].some((n) => n < least || n > MAX_SIDE || n % least !== 0)
  )
    throw new TypeError('TTSP: bounds');
  let from = SHEET_HEADER + count * CELL;
  const sizes = Array.from({ length: LEVELS }, (_, i) => (width >> i) * (height >> i) * 4);
  const bytes = sizes.reduce((a, b) => a + b, 0);
  if (Number(v.getBigUint64(56, true)) !== payload.byteLength || payload.byteLength !== from + bytes)
    throw new TypeError('TTSP: size');
  const cells = new Float32Array(count * 8);
  for (let i = 0; i < count; i += 1) {
    const at = SHEET_HEADER + i * CELL;
    const [x, y, w, h] = [0, 2, 4, 6].map((o) => v.getUint16(at + o, true)) as [
      number,
      number,
      number,
      number,
    ];
    const [ox, oy] = [v.getFloat32(at + 8, true), v.getFloat32(at + 12, true)];
    if (!isCell([x, y, w, h], [ox, oy], [width, height])) throw new TypeError(`TTSP: sprite ${String(i)}`);
    cells.set([x, y, w, h, ox, oy], i * 8);
  }
  const levels = sizes.map((n) => {
    from += n;
    return new Uint8Array(payload, from - n, n);
  });
  return {
    generation: v.getBigUint64(8, true),
    opening: v.getBigUint64(16, true),
    stamp: v.getBigUint64(24, true).toString(16).padStart(16, '0'),
    step,
    scale: stepScale(step),
    soft: (flags & 1) === 1,
    own: (flags & 2) === 2,
    width,
    height,
    levels,
    cells,
    bytes,
  };
}

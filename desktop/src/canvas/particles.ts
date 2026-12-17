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
  // The places follow one another in the blocks' order, then the refusals' texts.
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
    } else if (state === 1) {
      if (from !== text) throw new TypeError(`TTPP: block ${String(i)}: offset`);
      text += n;
      if (text > payload.byteLength) throw new TypeError(`TTPP: block ${String(i)}: count`);
      refused.set(stamp, new TextDecoder().decode(new Uint8Array(payload, from, n)));
    } else throw new TypeError(`TTPP: block ${String(i)}: state`);
  }
  if (place !== first + total * PLACE_BYTES || text !== payload.byteLength) throw new TypeError('TTPP: size');
  return { generation: v.getBigUint64(8, true), opening: v.getBigUint64(16, true), blocks, refused };
}

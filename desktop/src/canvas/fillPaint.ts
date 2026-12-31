// What a gradient or texture mesh paints with, in both back ends (M7 design note 3 §6.1; docs/canvas-format.md §4.5,
// §4.6, §23): its drawing-to-unit matrix, its object's tag, and the mapping the Edit Texture tool's drag holds.
import { compose, invert, type Affine } from './geometry';

/** A drag's held mapping: the gradient or texture records of the object `tag` in the drawing `drawingId` at `rev` are
 *  drawn through `to` in place of `from` (unit space to drawing units). A payload of another revision (the committed
 *  one) draws its own. */
export interface HeldFill {
  readonly drawingId: string;
  readonly rev: bigint;
  readonly tag: number;
  readonly from: Affine;
  readonly to: Affine;
}

/** The tag of a drawing's object in its records' flags (§4.6; `tt_render::canvas::object_tag`): 15 bits of its local
 *  id's FNV-1a hash, never 0. */
export function objectTag(id: string): number {
  let h = 0x811c9dc5;
  for (const b of new TextEncoder().encode(id)) h = Math.imul(h ^ b, 0x01000193) >>> 0;
  return Math.max(1, ((h >>> 16) ^ h) & 0x7fff);
}

const affine = (m: readonly number[]): Affine => [
  m[0] ?? 1,
  m[1] ?? 0,
  m[2] ?? 0,
  m[3] ?? 1,
  m[4] ?? 0,
  m[5] ?? 0,
];

/** A mesh with a mapping: its own, its object's tag, and what it draws now. */
export interface MappedMesh {
  readonly ownD2u: readonly number[] | null;
  readonly tag: number;
  d2u: readonly number[] | null;
}

/** Points `m` at the held mapping when it is its object's, else at its own: `inverse(to) · from · own`, so a mesh whose
 *  own matrix starts in another space (a skin's rest space) keeps that part. */
export function showHeld(m: MappedMesh, drawingId: string, rev: bigint, held: HeldFill | null): void {
  const own = m.ownD2u;
  m.d2u = own;
  if (!own || m.tag === 0 || held?.tag !== m.tag || held.drawingId !== drawingId || held.rev !== rev) return;
  const back = invert(held.to);
  if (back) m.d2u = compose(compose(back, held.from), affine(own));
}

/** An image's pixels as the back ends take them: premultiplied RGBA8 rows, top first. */
export interface TexturePixels {
  readonly width: number;
  readonly height: number;
  readonly rgba: Uint8Array;
}

/** Decodes a `canvas_image` answer (TTIM, §23). Throws `TypeError` naming what it refuses. */
export function decodeImage(payload: ArrayBuffer): TexturePixels {
  const v = new DataView(payload);
  if (payload.byteLength < 16 || v.getUint32(0, false) !== 0x5454494d) throw new TypeError('TTIM: magic');
  if (v.getUint16(4, true) !== 1) throw new TypeError('TTIM: version');
  const width = v.getUint32(8, true);
  const height = v.getUint32(12, true);
  if (width < 1 || height < 1 || 16 + width * height * 4 !== payload.byteLength)
    throw new TypeError('TTIM: size');
  return { width, height, rgba: new Uint8Array(payload, 16) };
}

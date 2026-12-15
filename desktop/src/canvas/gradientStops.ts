// The stops a gradient mesh draws, its own or the colour editor's preview (M7 design note 3 §4.2): both back ends
// write a mesh's stops at each draw from the arrays held here, so a preview changes no geometry. A gradient record
// paints the colour of its first vertex's slot (the kernel's rule for the rigid-fill bit); a gradient slot's value,
// drawn where a degenerate mapping paints the first stop as a solid, is the first stop.
import { VERTEX_LEN, type Rgba } from './format';

/** The most stops a mesh draws (the shaders' arrays). */
export const MAX_STOPS = 16;

export type StopList = readonly (readonly [number, Rgba])[];

/** Stops as the shaders read them: positions, colours in 0..1, the count; `first` is the first stop's RGBA. */
export interface PackedStops {
  readonly pos: Float32Array;
  readonly col: Float32Array;
  readonly count: number;
  readonly first: Rgba;
}

export const NO_STOPS: PackedStops = {
  pos: new Float32Array(MAX_STOPS),
  col: new Float32Array(MAX_STOPS * 4),
  count: 0,
  first: [0, 0, 0, 0],
};

export function packStops(stops: StopList): PackedStops {
  const pos = new Float32Array(MAX_STOPS);
  const col = new Float32Array(MAX_STOPS * 4);
  const count = Math.min(MAX_STOPS, stops.length);
  for (let i = 0; i < count; i++) {
    const s = stops[i];
    if (!s) continue;
    pos[i] = s[0];
    col.set(
      s[1].map((c) => c / 255),
      i * 4,
    );
  }
  const f = stops[0]?.[1];
  return { pos, col, count, first: f ? [f[0], f[1], f[2], f[3]] : [0, 0, 0, 0] };
}

/** Every preview packed once: colour id → stops. */
export function packPreviews(previews: ReadonlyMap<string, StopList>): ReadonlyMap<string, PackedStops> {
  const out = new Map<string, PackedStops>();
  for (const [id, stops] of previews) out.set(id, packStops(stops));
  return out;
}

/** The colour id a gradient record paints: its first vertex's slot, or null. */
export function recordColour(vertices: Uint8Array, slotIds: readonly string[]): string | null {
  if (vertices.byteLength < VERTEX_LEN) return null;
  const slot = new DataView(vertices.buffer, vertices.byteOffset, VERTEX_LEN).getUint16(8, true);
  return slotIds[slot] ?? null;
}

/** A mesh's stops: what it draws now, its own, and the colour that names it. */
export interface StopsHolder {
  colourId: string | null;
  own: PackedStops;
  stopPos: Float32Array;
  stopCol: Float32Array;
  stopCount: number;
}

/** Points `m` at the preview of its colour, else at its own stops. */
export function showStops(m: StopsHolder, previews: ReadonlyMap<string, PackedStops>): void {
  const p = (m.colourId !== null ? previews.get(m.colourId) : undefined) ?? m.own;
  m.stopPos = p.pos;
  m.stopCol = p.col;
  m.stopCount = p.count;
}

/** A slot's value to draw: a solid slot's from the scene's colours (the drawing's own `<drawingId>/<colourId>` entry
 *  first: a missing colour's recovery copy, docs/canvas-format.md §21), a gradient slot's first previewed stop, or
 *  its own value; `undefined` keeps the value it has. */
export function slotValueOf(
  kind: string | undefined,
  id: string,
  own: ArrayLike<number>,
  colours: Readonly<Record<string, Rgba>>,
  previews: ReadonlyMap<string, PackedStops>,
  drawingId = '',
): ArrayLike<number> | undefined {
  if (kind === 'solid') return colours[`${drawingId}/${id}`] ?? colours[id];
  if (kind === 'gradient') return previews.get(id)?.first ?? own;
  return undefined;
}

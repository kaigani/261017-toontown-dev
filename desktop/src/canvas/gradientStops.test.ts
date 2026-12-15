import { describe, expect, it } from 'vitest';
import { decodePreview, gradientPreviews } from './colourPreview';
import { VERTEX_LEN, type Rgba } from './format';
import {
  MAX_STOPS,
  NO_STOPS,
  packPreviews,
  packStops,
  recordColour,
  showStops,
  slotValueOf,
  type StopsHolder,
} from './gradientStops';

const RED: Rgba = [255, 0, 0, 255];
const BLUE: Rgba = [0, 0, 255, 128];

function vertices(slots: number[]): Uint8Array {
  const v = new DataView(new ArrayBuffer(slots.length * VERTEX_LEN));
  slots.forEach((s, i) => {
    v.setUint16(i * VERTEX_LEN + 8, s, true);
  });
  return new Uint8Array(v.buffer);
}

function mesh(colourId: string | null, stops: readonly (readonly [number, Rgba])[]): StopsHolder {
  const own = packStops(stops);
  return { colourId, own, stopPos: own.pos, stopCol: own.col, stopCount: own.count };
}

describe('gradient stops (M7 design note 3 §4.2)', () => {
  it('packs positions and 0..1 colours, at most the shaders hold, with the first stop kept', () => {
    const p = packStops([
      [0, RED],
      [0.25, BLUE],
    ]);
    expect(p.count).toBe(2);
    expect(Array.from(p.pos.slice(0, 2))).toEqual([0, 0.25]);
    expect(Array.from(p.col.slice(0, 8))).toEqual([1, 0, 0, 1, 0, 0, 1, Math.fround(128 / 255)]);
    expect(p.first).toEqual(RED);
    const many = Array.from({ length: MAX_STOPS + 1 }, (_, i) => [i / (MAX_STOPS + 1), RED] as const);
    expect(packStops(many).count).toBe(MAX_STOPS);
    expect(packStops(many.slice(0, MAX_STOPS)).count).toBe(MAX_STOPS);
  });

  it("names a gradient record's colour by its first vertex's slot", () => {
    expect(recordColour(vertices([1, 0, 0]), ['co_a', 'co_b'])).toBe('co_b');
    expect(recordColour(vertices([0]), ['co_a'])).toBe('co_a');
    expect(recordColour(vertices([2]), ['co_a'])).toBeNull();
    expect(recordColour(new Uint8Array(0), ['co_a'])).toBeNull();
  });

  it("draws the preview's stops in its colour's records only, and its own again when the preview clears", () => {
    const a = mesh('co_a', [
      [0, RED],
      [1, RED],
    ]);
    const b = mesh('co_b', [
      [0, RED],
      [1, RED],
    ]);
    const solid = { ...mesh(null, []), own: NO_STOPS };
    const previews = packPreviews(
      new Map([
        [
          'co_a',
          [
            [0, BLUE],
            [0.5, RED],
            [1, BLUE],
          ] as const,
        ],
      ]),
    );
    for (const m of [a, b, solid]) showStops(m, previews);
    expect(a.stopCount).toBe(3);
    expect(Array.from(a.stopCol.slice(0, 4))).toEqual([0, 0, 1, Math.fround(128 / 255)]);
    expect(b.stopCount).toBe(2);
    expect(Array.from(b.stopCol.slice(0, 4))).toEqual([1, 0, 0, 1]);
    expect(solid.stopCount).toBe(0);
    for (const m of [a, b, solid]) showStops(m, new Map());
    expect(a.stopPos).toBe(a.own.pos);
    expect(a.stopCol).toBe(a.own.col);
    expect(a.stopCount).toBe(2);
  });

  it('gives a gradient slot its first previewed stop, else its own value; a solid slot its scene colour', () => {
    const previews = packPreviews(
      new Map([
        [
          'co_a',
          [
            [0, BLUE],
            [1, RED],
          ] as const,
        ],
      ]),
    );
    const own = [9, 9, 9, 9];
    expect(slotValueOf('gradient', 'co_a', own, {}, previews)).toEqual(BLUE);
    expect(slotValueOf('gradient', 'co_b', own, {}, previews)).toBe(own);
    expect(slotValueOf('solid', 'co_a', own, { co_a: RED }, previews)).toEqual(RED);
    expect(slotValueOf('solid', 'co_c', own, { co_a: RED }, previews)).toBeUndefined();
    expect(slotValueOf('texture', 'co_a', own, {}, previews)).toBeUndefined();
    // A drawing's own entry for a missing colour comes first (finding SB-07, §21); another drawing reads the shared one.
    const both = { co_c: RED, 'dr_A/co_c': BLUE };
    expect(slotValueOf('solid', 'co_c', own, both, previews, 'dr_A')).toEqual(BLUE);
    expect(slotValueOf('solid', 'co_c', own, both, previews, 'dr_B')).toEqual(RED);
  });

  it('a held preview of the committed value draws what the committed records draw', () => {
    // The editor relays the wire value; after its commit the kernel's records carry the same stops, sorted.
    const wire = {
      stops: [
        { position: 1, rgba: '#0000FF80' },
        { position: 0, rgba: '#FF0000FF' },
        { position: 0.4, rgba: '#00FF00FF' },
      ],
    };
    const value = decodePreview(wire);
    expect(value).not.toBeNull();
    const previews = packPreviews(gradientPreviews(new Map(value ? [['co_a', value]] : [])));
    const held = mesh('co_a', [
      [0, RED],
      [1, RED],
    ]);
    showStops(held, previews);
    const released = mesh('co_a', [
      [0, RED],
      [0.4, [0, 255, 0, 255]],
      [1, BLUE],
    ]);
    expect(held.stopCount).toBe(released.stopCount);
    expect(Array.from(held.stopPos)).toEqual(Array.from(released.stopPos));
    expect(Array.from(held.stopCol)).toEqual(Array.from(released.stopCol));
  });
});

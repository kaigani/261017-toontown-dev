// @vitest-environment node
// The canvas's textures (M7 design note 3 §6.1): asked for once, kept while a drawing uses them, within the bound.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { decodeImage, objectTag, showHeld, type HeldFill, type MappedMesh } from './fillPaint';
import { decodeDrawing, type DecodedDrawing } from './format';
import { apply, compose, invert, type Affine } from './geometry';
import { TextureCache } from './textureCache';

const bytes = (name: string) => {
  const b = readFileSync(new URL(`./testdata/${name}`, import.meta.url));
  return new Uint8Array(b.buffer, b.byteOffset, b.byteLength);
};

function ttim(width: number, height: number): ArrayBuffer {
  const b = new ArrayBuffer(16 + width * height * 4);
  const v = new DataView(b);
  v.setUint32(0, 0x5454494d, false);
  v.setUint16(4, 1, true);
  v.setUint32(8, width, true);
  v.setUint32(12, height, true);
  return b;
}

/** A drawing that uses these images (id to its size). */
function drawing(images: Record<string, [number, number]>): DecodedDrawing {
  const base = decodeDrawing(bytes('paints.ttrd'));
  const r = base.records.find((x) => x.kind === 'texture');
  if (!r) throw new Error('the corpus drawing has a texture');
  return {
    ...base,
    records: Object.entries(images).map(([imageId, [width, height]]) => ({ ...r, imageId, width, height })),
  };
}

function setup(bound?: number, maxImageSide = 4096) {
  const log: string[] = [];
  const asked: { image: string; side: number; answer: (b: ArrayBuffer) => void; refuse: () => void }[] = [];
  let changes = 0;
  const cache = new TextureCache(
    {
      maxImageSide,
      upload: (key) => void log.push(`upload ${key}`),
      drop: (key) => void log.push(`drop ${key}`),
      setImage: (id, image) =>
        void log.push(image ? `image ${id} ${String(image.width)}x${String(image.height)}` : `free ${id}`),
    },
    (image, side) =>
      new Promise((answer, reject) => {
        asked.push({
          image,
          side,
          answer,
          refuse: () => {
            reject(new Error('ref.notFound'));
          },
        });
      }),
    () => {
      changes += 1;
    },
    bound,
  );
  return { cache, log, asked, changes: () => changes };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

describe('the texture cache', () => {
  it('asks for an image once, hands it over, and frees it with its last drawing', async () => {
    const s = setup();
    s.cache.upload('a', drawing({ wood: [100, 50] }));
    s.cache.upload('b', drawing({ wood: [100, 50], sky: [8, 8] }));
    expect(s.asked.map((q) => [q.image, q.side])).toEqual([
      ['wood', 100],
      ['sky', 8],
    ]);
    s.asked[0]?.answer(ttim(100, 50));
    await settle();
    expect(s.log).toEqual(['upload a', 'upload b', 'image wood 100x50']);
    expect(s.changes()).toBe(1);
    s.cache.drop('a');
    expect(s.log.at(-1)).toBe('drop a');
    s.cache.drop('b');
    expect(s.log.slice(-2)).toEqual(['free wood', 'free sky']);
    expect(s.cache.bytes).toBe(0);
    // The answer that comes after the drop is not kept.
    s.asked[1]?.answer(ttim(8, 8));
    await settle();
    expect(s.log.at(-1)).toBe('free sky');
  });

  it('keeps an image a new revision of the drawing also uses', async () => {
    const s = setup();
    s.cache.upload('a', drawing({ wood: [100, 50], sky: [8, 8] }));
    s.asked[0]?.answer(ttim(100, 50));
    await settle();
    s.cache.upload('a', drawing({ wood: [100, 50] }));
    expect(s.asked).toHaveLength(2);
    expect(s.log).not.toContain('free wood');
    expect(s.log.at(-1)).toBe('free sky');
    s.cache.upload('a', drawing({}));
    expect(s.log.at(-1)).toBe('free wood');
  });

  it('asks for less detail past its bound, never for none, and at most the device side', () => {
    // 64 x 64 pixels are 16 KiB: the first fits, the second fits at half the side only, the third at a sixteenth.
    const s = setup(16 * 1024 + 4 * 1024 + 64);
    s.cache.upload('a', drawing({ one: [64, 64], two: [64, 64], three: [64, 64] }));
    expect(s.asked.map((q) => q.side)).toEqual([64, 32, 4]);
    expect(s.cache.bytes).toBe(16 * 1024 + 4 * 1024 + 64);
    s.cache.upload('b', drawing({ four: [64, 64] }));
    expect(s.asked.at(-1)?.side).toBe(1);
    const d = setup(undefined, 256);
    d.cache.upload('a', drawing({ big: [1024, 512] }));
    expect(d.asked[0]?.side).toBe(256);
  });

  it('follows the preferred side, and leaves a refused image to the mean colour', async () => {
    const s = setup();
    s.cache.setPreferred(256);
    s.cache.upload('a', drawing({ big: [1024, 512], small: [10, 10] }));
    expect(s.asked.map((q) => q.side)).toEqual([256, 10]);
    s.asked[1]?.refuse();
    s.cache.setPreferred(0);
    expect(s.asked.slice(2).map((q) => [q.image, q.side])).toEqual([['big', 1024]]);
    // The answer for the side no longer wanted is not shown.
    s.asked[0]?.answer(ttim(256, 128));
    await settle();
    expect(s.log).toEqual(['upload a']);
    s.asked[2]?.answer(ttim(1024, 512));
    await settle();
    expect(s.log.at(-1)).toBe('image big 1024x512');
  });
});

describe('a canvas_image answer', () => {
  it('is read with its size, and refused when it is not one', () => {
    expect(decodeImage(ttim(3, 2))).toMatchObject({ width: 3, height: 2 });
    expect(decodeImage(ttim(3, 2)).rgba).toHaveLength(24);
    expect(() => decodeImage(new ArrayBuffer(16))).toThrow('magic');
    expect(() => decodeImage(ttim(3, 2).slice(0, 30))).toThrow('size');
    expect(() => decodeImage(ttim(0, 2))).toThrow('size');
    const v = ttim(1, 1);
    new DataView(v).setUint16(4, 2, true);
    expect(() => decodeImage(v)).toThrow('version');
  });
});

describe('the held mapping (G-28 item 3)', () => {
  const from: Affine = [100, 0, 0, 50, 10, 20];
  const to: Affine = [60, 30, -20, 80, -5, 40];
  const held: HeldFill = { drawingId: 'dr_A', rev: 5n, tag: objectTag('zn_1'), from, to };
  const inverse = (m: Affine) => {
    const i = invert(m);
    if (!i) throw new Error('singular');
    return i;
  };
  const mesh = (own: Affine, tag = held.tag): MappedMesh => ({ ownD2u: own, tag, d2u: null });
  const close = (got: readonly number[] | null, want: Affine) => {
    for (const [i, n] of want.entries()) expect(got?.[i]).toBeCloseTo(n, 9);
  };

  it('draws the object through the held matrix: what its release leaves', () => {
    const m = mesh(inverse(from));
    showHeld(m, 'dr_A', 5n, held);
    close(m.d2u, inverse(to));
    showHeld(m, 'dr_A', 5n, null);
    expect(m.d2u).toBe(m.ownD2u);
  });

  it('keeps the part of a skin that comes before its drawing', () => {
    const rest: Affine = [0.5, 0.2, -0.1, 2, 7, -3];
    const m = mesh(compose(inverse(from), rest));
    showHeld(m, 'dr_A', 5n, held);
    const p = apply(rest, 12, 34);
    const [u, v] = apply(inverse(to), p[0], p[1]);
    const got = apply(m.d2u as Affine, 12, 34);
    expect(got[0]).toBeCloseTo(u, 9);
    expect(got[1]).toBeCloseTo(v, 9);
  });

  it('leaves every other object, drawing and revision in its own', () => {
    for (const [m, drawingId, rev] of [
      [mesh(inverse(from), objectTag('zn_2')), 'dr_A', 5n],
      [mesh(inverse(from), 0), 'dr_A', 5n],
      [mesh(inverse(from)), 'dr_B', 5n],
      [mesh(inverse(from)), 'dr_A', 6n],
    ] as const) {
      showHeld(m, drawingId, rev, held);
      expect(m.d2u).toBe(m.ownD2u);
    }
  });

  it('computes an object tag as the kernel does', () => {
    const cells = JSON.parse(new TextDecoder().decode(bytes('object-tags.json'))) as [string, number][];
    expect(cells.length).toBeGreaterThan(4);
    for (const [id, tag] of cells) expect(objectTag(id), id).toBe(tag);
  });
});

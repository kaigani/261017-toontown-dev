// @vitest-environment node
// The canvas's textures (M7 design note 3 §6.1): asked for once, kept while a drawing uses them, within the bound.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { decodeImage, objectTag, showHeld, type HeldFill, type MappedMesh } from './fillPaint';
import { decodeDrawing, type DecodedDrawing } from './format';
import { apply, compose, invert, type Affine } from './geometry';
import { TEXTURE_BOUND, TextureCache } from './textureCache';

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

/** A cache over a device and a server that answers what it is asked for: `peak` is the most bytes the device held and
 *  waited for at once, counted here and not taken from the cache. */
function world(bound: number) {
  const log: string[] = [];
  const device = new Map<string, { bytes: number; side: number }>();
  const sizes = new Map<string, [number, number]>();
  // The newest request of each image is the one the cache waits for; the others' answers are dropped.
  const waiting = new Map<string, { bytes: number; done: (refuse: boolean) => void }>();
  let most = 0;
  const count = () => {
    let sum = 0;
    for (const t of device.values()) sum += t.bytes;
    for (const w of waiting.values()) sum += w.bytes;
    return sum;
  };
  const cache: TextureCache = new TextureCache(
    {
      maxImageSide: 4096,
      upload: () => undefined,
      drop: () => undefined,
      setImage: (id, image) => {
        if (!image) {
          log.push(`free ${id}`);
          device.delete(id);
          waiting.delete(id);
          return;
        }
        log.push(`image ${id} ${String(image.width)}x${String(image.height)}`);
        device.set(id, { bytes: image.rgba.byteLength, side: Math.max(image.width, image.height) });
      },
    },
    (image, side) =>
      new Promise((answer, reject) => {
        const [width, height] = sizes.get(image) ?? [1, 1];
        const k = Math.min(1, side / Math.max(width, height));
        const [w, h] = [Math.max(1, Math.round(width * k)), Math.max(1, Math.round(height * k))];
        const request = {
          bytes: w * h * 4,
          done: (refuse: boolean) => {
            if (waiting.get(image) === request) waiting.delete(image);
            if (refuse) reject(new Error('ref.notFound'));
            else answer(ttim(w, h));
          },
        };
        waiting.set(image, request);
        // What the cache counts is at least what is there: an image it no longer waits for may still be on its way.
        most = Math.max(most, cache.bytes);
      }),
    () => undefined,
    bound,
  );
  const upload = cache.upload.bind(cache);
  cache.upload = (key, d) => {
    for (const r of d.records) if (r.kind === 'texture') sizes.set(r.imageId, [r.width, r.height]);
    upload(key, d);
  };
  const answerOne = async (refuse: boolean, n: number) => {
    const all = [...waiting.values()];
    all[n % Math.max(1, all.length)]?.done(refuse);
    await settle();
    most = Math.max(most, count());
  };
  return {
    cache,
    log,
    peak: () => most,
    sides: () => Object.fromEntries([...device].map(([id, t]) => [id, t.side])),
    answerOne,
    /** Answers every request until none is left. */
    finish: async () => {
      for (let i = 0; i < 200 && waiting.size > 0; i++) await answerOne(false, 0);
      expect(waiting.size).toBe(0);
    },
  };
}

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

  it('shares its bound among the images used, and asks again when room returns (G-34 item 4)', async () => {
    // 64 x 64 pixels are 16 KiB. The bound is four of them, and what is shared out is three quarters of it.
    const K = 16 * 1024;
    const s = world(4 * K);
    for (const id of ['one', 'two', 'three']) s.cache.upload(id, drawing({ [id]: [64, 64] }));
    await s.finish();
    expect(s.sides()).toEqual({ one: 64, two: 64, three: 64 });
    expect(s.cache.bytes).toBe(3 * K);
    // The fourth takes detail from the last ones, and is not left as one flat colour.
    s.cache.upload('four', drawing({ four: [64, 64] }));
    await s.finish();
    expect(s.sides()).toEqual({ one: 64, two: 64, three: 32, four: 32 });
    s.cache.upload('five', drawing({ five: [64, 64] }));
    await s.finish();
    expect(s.sides()).toEqual({ one: 64, two: 64, three: 32, four: 32, five: 32 });
    // No texture in use was ever taken away before its replacement was in.
    expect(s.log.filter((l) => l.startsWith('free'))).toEqual([]);
    // The others go: the last ones get their detail back.
    s.cache.drop('one');
    s.cache.drop('two');
    await s.finish();
    expect(s.sides()).toEqual({ three: 64, four: 64, five: 64 });
    expect(s.log.filter((l) => l.startsWith('free'))).toEqual(['free one', 'free two']);
    expect(s.peak()).toBeLessThanOrEqual(4 * K);
  });

  it('40 images of 4,096 in 256 MiB are all shown at 1,024 or more, and none stays (G-37 item 2)', async () => {
    const names = Array.from({ length: 40 }, (_, i) => `t${String(i)}`);
    const four: [number, number] = [4096, 4096];
    const well = (s: ReturnType<typeof world>) => {
      const sides = Object.values(s.sides());
      expect(sides).toHaveLength(40);
      expect(Math.min(...sides)).toBeGreaterThanOrEqual(1024);
      expect(s.cache.bytes).toBeLessThanOrEqual(TEXTURE_BOUND);
      expect(s.peak()).toBeLessThanOrEqual(TEXTURE_BOUND);
    };
    // A drawing for each, as the review's scene has them, and the answers as they come.
    const s = world(TEXTURE_BOUND);
    for (const [i, id] of names.entries()) {
      s.cache.upload(id, drawing({ [id]: four }));
      if (i % 3 === 0) await s.answerOne(false, i);
    }
    await s.finish();
    well(s);
    // The views' tiers keep it so.
    s.cache.setPreferred(2048);
    await s.finish();
    well(s);
    // Half of them leave: the others get their detail. All of them leave, two while an answer is on its way.
    for (const id of names.slice(0, 20)) s.cache.drop(id);
    s.cache.setPreferred(0);
    await s.answerOne(false, 0);
    expect(Object.keys(s.sides())).toHaveLength(20);
    for (const id of names.slice(20)) s.cache.drop(id);
    await settle();
    expect([s.cache.bytes, s.sides()]).toEqual([0, {}]);
    // One drawing that uses all of them.
    const one = world(TEXTURE_BOUND);
    one.cache.upload('all', drawing(Object.fromEntries(names.map((n) => [n, four]))));
    await one.finish();
    well(one);
    one.cache.drop('all');
    expect([one.cache.bytes, one.sides()]).toEqual([0, {}]);
  });

  it('counts an old texture until its replacement is in', async () => {
    const K = 16 * 1024;
    const s = world(4 * K);
    s.cache.upload('a', drawing({ one: [64, 64], two: [64, 64], three: [64, 64] }));
    await s.finish();
    s.cache.setPreferred(32);
    // Three old ones, and the new ones asked for as far as the last quarter has room: all three, a quarter each.
    expect(s.cache.bytes).toBe(3 * K + 3 * (K / 4));
    await s.finish();
    expect(s.cache.bytes).toBe(3 * (K / 4));
    s.cache.setPreferred(0);
    expect(s.cache.bytes).toBeLessThanOrEqual(4 * K);
    await s.finish();
    expect(s.sides()).toEqual({ one: 64, two: 64, three: 64 });
    expect(s.peak()).toBeLessThanOrEqual(4 * K);
  });

  it('keeps the texture it has, and its count, when a load fails; the next upload tries again', async () => {
    const s = setup();
    s.cache.upload('a', drawing({ wood: [64, 64] }));
    s.asked[0]?.answer(ttim(64, 64));
    await settle();
    s.cache.setPreferred(32);
    s.asked[1]?.refuse();
    await settle();
    expect(s.log).toEqual(['upload a', 'image wood 64x64']);
    expect(s.cache.bytes).toBe(64 * 64 * 4);
    expect(s.asked).toHaveLength(2);
    // Another drawing that uses it, or a new revision of the same one.
    s.cache.upload('b', drawing({ wood: [64, 64] }));
    expect(s.asked.at(-1)).toMatchObject({ image: 'wood', side: 32 });
    s.asked[2]?.refuse();
    await settle();
    s.cache.upload('b', drawing({ wood: [64, 64] }));
    s.asked[3]?.answer(ttim(32, 32));
    await settle();
    expect(s.log.at(-1)).toBe('image wood 32x32');
    expect(s.cache.bytes).toBe(32 * 32 * 4);
    // An answer that cannot be read counts as a failed load.
    s.cache.upload('c', drawing({ sky: [8, 8] }));
    s.asked[4]?.answer(new ArrayBuffer(4));
    await settle();
    expect(s.cache.bytes).toBe(32 * 32 * 4);
    s.cache.upload('c', drawing({ sky: [8, 8] }));
    expect(s.asked.at(-1)).toMatchObject({ image: 'sky', side: 8 });
  });

  it('stays within its bound whatever comes and goes, and ends with every image at its share', async () => {
    const bound = 64 * 1024;
    for (let seed = 1; seed <= 40; seed++) {
      let x = seed;
      const next = (n: number) => {
        x = (x * 48271) % 2147483647;
        return x % n;
      };
      const s = world(bound);
      for (let step = 0; step < 60; step++) {
        const key = `k${String(next(8))}`;
        const kind = next(10);
        // The size goes with the id: an image's own size never changes.
        const size = (i: number): [number, number] => [8 + ((i * 37) % 120), 8 + ((i * 53) % 120)];
        const [p, q] = [next(12), next(12)];
        if (kind < 5)
          s.cache.upload(key, drawing({ [`i${String(p)}`]: size(p), [`i${String(q)}`]: size(q) }));
        else if (kind < 7) s.cache.drop(key);
        else if (kind === 7) s.cache.setPreferred([0, 16, 40, 100][next(4)] ?? 0);
        else await s.answerOne(next(5) === 0, next(100));
        expect(s.cache.bytes, `seed ${String(seed)} step ${String(step)}`).toBeLessThanOrEqual(bound);
      }
      for (let i = 0; i < 12; i++) s.cache.drop(`k${String(i)}`);
      s.cache.setPreferred(0);
      const full = drawing({ big: [64, 64], wide: [64, 32], tall: [32, 64] });
      s.cache.upload('end', full);
      await s.finish();
      expect(s.sides(), `seed ${String(seed)}`).toEqual({ big: 64, wide: 64, tall: 64 });
      expect(s.peak(), `seed ${String(seed)}`).toBeLessThanOrEqual(bound);
    }
  });

  it('asks for at most the side the device takes', () => {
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

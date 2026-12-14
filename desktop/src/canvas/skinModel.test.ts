// @vitest-environment node
// Form 1.9's skin entries in the canvas model (M6 C6.3b; `docs/canvas-format.md` §19.2, design note 13 §4): a ready
// entry's TTSK payload is loaded once per stamp (a pose keeps it), uploaded with its skin member, and deformed by every
// answer's D_i for the back end; a refused stamp is not asked again until a new answer names it; a stale refusal asks
// for the scene again. The C6.3 fix pass: until the payload is held, and after it failed, the entry is drawn from its
// drawing's TTRD through its matrix (F-127 item 6); a payload of an earlier stamp is never deformed by a later answer's
// matrices, and a missing matrix never becomes the identity (F-130 item 1); the notice line's order (F-127 item 3).
// The expected vertices are computed here from the corpus's JSON (the encoder's input), not by the code under test
// (F-130 item 9).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import type { DecodedDrawing } from './format';
import { CanvasModel, type CanvasHost, type ResidentSink } from './model';
import {
  NOTICE_CANCELLED,
  NOTICE_FAILED,
  NOTICE_PENDING,
  NOTICE_TOO_LARGE,
  entryMatrix,
  residentKey,
  skinNotice,
  type SceneEntry,
} from './scene';

const ELEMENT = 'el_01K7SK1NE1EMENT00000000000';
const vector = (() => {
  const b = readFileSync(new URL('./testdata/skin/vector.ttsk', import.meta.url));
  return new Uint8Array(b.buffer, b.byteOffset, b.byteLength).slice();
})();
const fixture = JSON.parse(
  readFileSync(new URL('./testdata/scene/valid/camera-1.9-skin.json', import.meta.url), 'utf8'),
) as { generation: number; scene: Record<string, unknown> & { entries: Record<string, unknown>[] } };

/** The fixture's answer with its skin entry alone (the corpus payload's element), at `stamp`, with D_i `d`. */
function answer(seq: number, stamp: string, d: number[][]): unknown {
  const s = structuredClone(fixture);
  const first: Record<string, unknown> = s.scene.entries[0] ?? {};
  const skin = { ...(first['skin'] as Record<string, unknown>), stamp };
  s.scene.entries = [{ ...first, elementId: ELEMENT, skin }];
  s.scene['buildSeq'] = seq;
  const skeletons = s.scene['skeletons'] as { d: number[][] }[];
  s.scene['skeletons'] = skeletons.map((k, i) => (i === 0 ? { ...k, d } : k));
  return s;
}

interface Pending<T> {
  resolve: (v: T) => void;
  reject: (e: unknown) => void;
}

class Host implements CanvasHost {
  scenes: Pending<unknown>[] = [];
  skins: (Pending<ArrayBuffer> & { elementId: string; stamp: string })[] = [];
  loads: string[] = [];
  canvasScene(): Promise<unknown> {
    return new Promise((resolve, reject) => this.scenes.push({ resolve, reject }));
  }
  canvasLoad(drawingId: string): Promise<ArrayBuffer> {
    this.loads.push(drawingId);
    return new Promise(() => undefined);
  }
  canvasSkin(elementId: string, stamp: string): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) => this.skins.push({ resolve, reject, elementId, stamp }));
  }
}

class Sink implements ResidentSink {
  uploads: { key: string; d: DecodedDrawing }[] = [];
  deforms: { key: string; positions: number[] }[] = [];
  upload(key: string, d: DecodedDrawing) {
    this.uploads.push({ key, d });
  }
  drops: string[] = [];
  drop(key: string) {
    this.drops.push(key);
  }
  deform(key: string, positions: Float32Array) {
    this.deforms.push({ key, positions: Array.from(positions) });
  }
}

const flush = () => new Promise<void>((r) => setTimeout(r, 0));
const D0 = [
  [1, 0, 0, 1, 0, 0],
  [1, 0, 0, 1, 0, 0],
];
const D1 = [
  [1, 0, 0, 1, 10, 0],
  [2, 0, 0, 1, 0, 0],
];

/** The corpus payload's rest vertices and weights as its JSON lists them (`vector.json`, the encoder's input). */
const listed = JSON.parse(readFileSync(new URL('./testdata/skin/vector.json', import.meta.url), 'utf8')) as {
  records: { vertices?: number[][] }[];
  weights: [number, number][][];
};

/** Each vertex at `Σ_i w_i · D_i · p` (p itself with no weight), from the JSON, as the back end receives it: 12-byte
 *  vertices (x, y as f32, then 0). */
function expected(d: number[][]): number[] {
  const rest = listed.records.flatMap((r) => r.vertices ?? []);
  const out: number[] = [];
  rest.forEach(([px = 0, py = 0], v) => {
    const ws = listed.weights[v] ?? [];
    let [x, y] = ws.length === 0 ? [px, py] : [0, 0];
    for (const [b, w] of ws) {
      const m = d[b] ?? [];
      x += w * ((m[0] ?? 0) * px + (m[2] ?? 0) * py + (m[4] ?? 0));
      y += w * ((m[1] ?? 0) * px + (m[3] ?? 0) * py + (m[5] ?? 0));
    }
    out.push(Math.fround(x), Math.fround(y), 0);
  });
  return out;
}

/** A model with its first answer applied (stamp `stamp`, D_i `d`): (host, sink, model, the skin key). */
async function started(stamp: string, d: number[][]) {
  const host = new Host();
  const sink = new Sink();
  const model = new CanvasModel('cameraView', host, sink, { now: () => 0 });
  model.setGeneration(fixture.generation);
  model.frame();
  host.scenes[0]?.resolve(answer(1, stamp, d));
  await flush();
  model.frame();
  const key = `${String(fixture.scene.entries[0]?.['drawingId'])}#skin:${ELEMENT}`;
  return { host, sink, model, key };
}

const theEntry = (m: CanvasModel) => {
  const e = m.scene?.entries[0];
  if (!e) throw new Error('no entry');
  return e;
};

describe('skin entries in the canvas model (§19.2)', () => {
  it('loads a payload once per stamp and deforms it by each answer', async () => {
    const host = new Host();
    const sink = new Sink();
    const model = new CanvasModel('cameraView', host, sink, { now: () => 0 });
    model.setGeneration(fixture.generation);
    model.frame();
    host.scenes[0]?.resolve(answer(1, '0f1e2d3c4b5a6978', D0));
    await flush();
    model.frame();
    expect(host.skins.map((s) => [s.elementId, s.stamp])).toEqual([[ELEMENT, '0f1e2d3c4b5a6978']]);
    host.skins[0]?.resolve(vector.slice().buffer);
    await flush();
    model.frame();
    const key = `${String(fixture.scene.entries[0]?.['drawingId'])}#skin:${ELEMENT}`;
    expect(sink.uploads.map((u) => u.key)).toEqual([key]);
    expect(sink.uploads[0]?.d.skin?.rigid).toEqual([false, false, true]);
    expect(sink.deforms.at(-1)).toEqual({ key, positions: expected(D0) });
    // A pose: the same stamp, no new load, the vertices deformed again.
    model.pushAnswer(answer(2, '0f1e2d3c4b5a6978', D1));
    model.frame();
    expect(host.skins).toHaveLength(1);
    expect(sink.deforms.at(-1)).toEqual({ key, positions: expected(D1) });
    expect(model.settledVersion).toBe(model.version);
  });

  it('asks a refused stamp again only when a new answer names it; a stale refusal asks for the scene', async () => {
    const host = new Host();
    const sink = new Sink();
    const model = new CanvasModel('cameraView', host, sink, { now: () => 0 });
    model.setGeneration(fixture.generation);
    model.frame();
    host.scenes[0]?.resolve(answer(1, '1111111111111111', D0));
    await flush();
    model.frame();
    expect(host.skins).toHaveLength(1);
    host.skins[0]?.reject('{"code":"canvas.pending","message":"the skin is being deformed"}');
    await flush();
    model.frame();
    model.frame();
    expect(host.skins).toHaveLength(1);
    expect(sink.uploads).toHaveLength(0);
    // The next answer names the stamp again: asked once more; refused stale, the scene is asked for.
    model.pushAnswer(answer(2, '1111111111111111', D0));
    model.frame();
    expect(host.skins).toHaveLength(2);
    const scenes = host.scenes.length;
    host.skins[1]?.reject('{"code":"canvas.stale","message":"the stamp moved on"}');
    await flush();
    model.frame();
    expect(host.scenes.length).toBe(scenes + 1);
  });

  it("discards a payload whose stamp is not the entry's", async () => {
    const host = new Host();
    const sink = new Sink();
    const model = new CanvasModel('cameraView', host, sink, { now: () => 0 });
    model.setGeneration(fixture.generation);
    model.frame();
    host.scenes[0]?.resolve(answer(1, '2222222222222222', D0));
    await flush();
    model.frame();
    host.skins[0]?.resolve(vector.slice().buffer);
    await flush();
    model.frame();
    expect(sink.uploads).toHaveLength(0);
    expect(model.discarded).toBe(1);
  });
});

describe('a skin not (yet) held is drawn undeformed (§19.2; F-127 item 6, F-130 item 1)', () => {
  it('draws the drawing through its matrix while the payload loads, then the payload through the plane', async () => {
    const { host, sink, model, key } = await started('0f1e2d3c4b5a6978', D0);
    const e = theEntry(model);
    expect(residentKey(e)).toBe(e.drawingId);
    expect(entryMatrix(e)).toEqual(e.matrix);
    expect(host.loads).toEqual([e.drawingId]);
    expect(host.skins).toHaveLength(1);
    host.skins[0]?.resolve(vector.slice().buffer);
    await flush();
    model.frame();
    expect(residentKey(theEntry(model))).toBe(key);
    expect(entryMatrix(theEntry(model))).toEqual(model.scene?.skeletons?.[0]?.plane);
    expect(sink.deforms.at(-1)).toEqual({ key, positions: expected(D0) });
  });

  it.each([
    ['a refusal', '{"code":"canvas.tooLarge","message":"over the bound"}'],
    ['a transport failure', new Error('the connection dropped')],
  ])('after %s the stamp is drawn undeformed, says so, and is not asked again', async (_, error) => {
    const { host, model } = await started('3333333333333333', D0);
    host.skins[0]?.reject(error);
    await flush();
    model.frame();
    const e = theEntry(model);
    expect(model.skinLoadFailed(e)).toBe(true);
    expect(residentKey(e)).toBe(e.drawingId);
    expect(entryMatrix(e)).toEqual(e.matrix);
    expect(skinNotice(model.scene, (x) => model.skinLoadFailed(x))).toBe(NOTICE_FAILED);
    model.pushAnswer(answer(2, '3333333333333333', D1));
    model.frame();
    model.frame();
    expect(host.skins).toHaveLength(1);
    expect(model.failures.length).toBeGreaterThan(0);
    // A new stamp is asked for as usual.
    model.pushAnswer(answer(3, '4444444444444444', D1));
    model.frame();
    expect(host.skins.map((s) => s.stamp)).toEqual(['3333333333333333', '4444444444444444']);
  });

  it('a payload the decoder refuses fails its stamp the same way', async () => {
    const { host, model } = await started('5555555555555555', D0);
    const broken = vector.slice();
    broken[0] = 0x58;
    host.skins[0]?.resolve(broken.buffer);
    await flush();
    model.frame();
    expect(model.skinLoadFailed(theEntry(model))).toBe(true);
    expect(residentKey(theEntry(model))).toBe(theEntry(model).drawingId);
  });

  it("keeps a held payload as it was drawn when the stamp changes, never deformed by the new answer's matrices", async () => {
    const { host, sink, model, key } = await started('0f1e2d3c4b5a6978', D0);
    host.skins[0]?.resolve(vector.slice().buffer);
    await flush();
    model.frame();
    const plane = model.scene?.skeletons?.[0]?.plane;
    const deforms = sink.deforms.length;
    // A rest edit: a new stamp and new matrices. The held payload is not deformed by them; it stays drawn with its own.
    const moved = structuredClone(answer(2, '6666666666666666', D1)) as {
      scene: { skeletons: { plane: number[] }[] };
    };
    const k0 = moved.scene.skeletons[0];
    if (k0) k0.plane = [2, 0, 0, -2, 10, 10];
    model.pushAnswer(moved);
    model.frame();
    expect(sink.deforms).toHaveLength(deforms);
    expect(residentKey(theEntry(model))).toBe(key);
    expect(entryMatrix(theEntry(model))).toEqual(plane);
    expect(host.skins.map((s) => s.stamp)).toEqual(['0f1e2d3c4b5a6978', '6666666666666666']);
  });

  // Ruling F-137 item 1 (C63B-R2S-01): the failure cases above, started with an older stamp's payload held and drawn.
  // A failed replacement selects the undeformed fallback; the old deformation is not drawn under the notice.
  it.each([
    ['a refusal', (h: Host) => h.skins[1]?.reject('{"code":"canvas.tooLarge","message":"over the bound"}')],
    ['a transport failure', (h: Host) => h.skins[1]?.reject(new Error('the connection dropped'))],
    [
      'a payload the decoder refuses',
      (h: Host) => {
        const broken = vector.slice();
        broken[0] = 0x58;
        h.skins[1]?.resolve(broken.buffer);
      },
    ],
  ])('after %s of a new stamp, an older held payload is not drawn: undeformed, said so', async (_, fail) => {
    const { host, sink, model, key } = await started('0f1e2d3c4b5a6978', D0);
    host.skins[0]?.resolve(vector.slice().buffer);
    await flush();
    model.frame();
    expect(residentKey(theEntry(model))).toBe(key);
    // A rest edit: stamp T. While T loads, the held payload stays drawn as it was (F-130 item 1).
    model.pushAnswer(answer(2, '7777777777777777', D1));
    model.frame();
    expect(residentKey(theEntry(model))).toBe(key);
    expect(host.skins.map((s) => s.stamp)).toEqual(['0f1e2d3c4b5a6978', '7777777777777777']);
    const deforms = sink.deforms.length;
    fail(host);
    await flush();
    model.frame();
    const e = theEntry(model);
    expect(model.skinLoadFailed(e)).toBe(true);
    expect(residentKey(e)).toBe(e.drawingId);
    expect(entryMatrix(e)).toEqual(e.matrix);
    expect(skinNotice(model.scene, (x) => model.skinLoadFailed(x))).toBe(NOTICE_FAILED);
    expect(sink.deforms).toHaveLength(deforms);
    // The next answer at T keeps the fallback and does not ask for T again.
    model.pushAnswer(answer(3, '7777777777777777', D1));
    model.frame();
    model.frame();
    expect(residentKey(theEntry(model))).toBe(theEntry(model).drawingId);
    expect(host.skins).toHaveLength(2);
  });

  it('an answer with fewer matrices than the payload has bones does not deform it (no identity)', async () => {
    const { host, sink, model, key } = await started('0f1e2d3c4b5a6978', D0);
    host.skins[0]?.resolve(vector.slice().buffer);
    await flush();
    model.frame();
    const deforms = sink.deforms.length;
    model.pushAnswer(answer(2, '0f1e2d3c4b5a6978', [[1, 0, 0, 1, 10, 0]]));
    model.frame();
    expect(sink.deforms).toHaveLength(deforms);
    expect(residentKey(theEntry(model))).not.toBe(key);
    expect(entryMatrix(theEntry(model))).toEqual(theEntry(model).matrix);
  });
});

describe("the view's notice line (§19.2; F-93, F-127 item 3)", () => {
  type St = 'ready' | 'pending' | 'cancelled' | 'tooLarge';
  const entry = (state: St | null, failed = false) =>
    ({
      ...(state ? { skin: { skeletonId: 'k', stamp: failed ? 'f'.repeat(16) : '0'.repeat(16), state } } : {}),
    }) as SceneEntry;
  const failed = (e: SceneEntry) => e.skin?.stamp === 'f'.repeat(16);
  it('says pending, then too large, then a failed load, then cancelled; else nothing', () => {
    expect(skinNotice(null)).toBeNull();
    expect(skinNotice({ entries: [entry(null), entry('ready')] }, failed)).toBeNull();
    expect(skinNotice({ entries: [entry('cancelled')] }, failed)).toBe(NOTICE_CANCELLED);
    expect(skinNotice({ entries: [entry('cancelled'), entry('ready', true)] }, failed)).toBe(NOTICE_FAILED);
    expect(skinNotice({ entries: [entry('ready', true), entry('tooLarge')] }, failed)).toBe(NOTICE_TOO_LARGE);
    expect(skinNotice({ entries: [entry('tooLarge'), entry('pending')] }, failed)).toBe(NOTICE_PENDING);
    expect(NOTICE_TOO_LARGE).toBe('Skin too large to deform (over 8,388,608 bone weights): drawn undeformed');
  });
});

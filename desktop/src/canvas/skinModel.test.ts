// @vitest-environment node
// Form 1.9's skin entries in the canvas model (M6 C6.3b; `docs/canvas-format.md` §19.2, design note 13 §4): a ready
// entry's TTSK payload is loaded once per stamp (a pose keeps it), uploaded with its skin member, and deformed by every
// answer's D_i for the back end; a refused stamp is not asked again until a new answer names it; a stale refusal asks
// for the scene again.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import type { DecodedDrawing } from './format';
import { CanvasModel, type CanvasHost, type ResidentSink } from './model';
import { skinNotice, type SceneEntry } from './scene';
import { decodeSkin, deformSkin, prepareSkin } from './skin';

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
  canvasScene(): Promise<unknown> {
    return new Promise((resolve, reject) => this.scenes.push({ resolve, reject }));
  }
  canvasLoad(): Promise<ArrayBuffer> {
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

function expected(d: number[][]): number[] {
  const s = prepareSkin(decodeSkin(vector));
  const out = new Float32Array(s.vertexCount * 3);
  deformSkin(s, d as [number, number, number, number, number, number][], out);
  return Array.from(out);
}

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

describe("the view's notice line (§19.2; F-93)", () => {
  const entry = (state: 'ready' | 'pending' | 'cancelled' | null) =>
    ({ ...(state ? { skin: { skeletonId: 'k', stamp: '0000000000000000', state } } : {}) }) as SceneEntry;
  it('says a pending deformation first, then a cancelled one, else nothing', () => {
    expect(skinNotice(null)).toBeNull();
    expect(skinNotice({ entries: [entry(null), entry('ready')] })).toBeNull();
    expect(skinNotice({ entries: [entry('cancelled')] })).toBe('Skin deformation cancelled');
    expect(skinNotice({ entries: [entry('cancelled'), entry('pending')] })).toBe('Deforming the skin…');
  });
});

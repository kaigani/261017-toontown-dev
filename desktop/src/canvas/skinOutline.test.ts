// @vitest-environment node
// A skin's outline entry in the canvas model (C6.3 fix pass; ruling F-126; `docs/canvas-format.md` §19.7): an outline
// entry with `skinOutline` loads its deformed outline at its pose (`canvas_load` with the element and the pose) and is
// drawn from it through the skeleton's plane; until then, undeformed through its matrix; a new pose keeps the last
// pose loaded until it arrives; a stale pose asks for the scene again; a failed pose is drawn undeformed and never
// asked again.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { CanvasModel, type CanvasHost, type ResidentSink } from './model';
import { entryMatrix, residentKey, type SceneEntry } from './scene';

const fixture = JSON.parse(
  readFileSync(new URL('./testdata/scene/valid/camera-1.9-skin-outline.json', import.meta.url), 'utf8'),
) as { generation: number; scene: Record<string, unknown> & { entries: Record<string, unknown>[] } };
const ttrd = (() => {
  const b = readFileSync(new URL('./testdata/synthetic.ttrd', import.meta.url));
  return new Uint8Array(b.buffer, b.byteOffset, b.byteLength).slice();
})();

const SKIN = fixture.scene.entries[0] ?? {};
const OUTLINE = fixture.scene.entries[fixture.scene.entries.length - 1] ?? {};
const DRAWING = String(SKIN['drawingId']);
const ELEMENT = String(SKIN['elementId']);
const MATRIX = OUTLINE['matrix'];
const PLANE = (fixture.scene['skeletons'] as { plane: number[] }[])[0]?.plane;

/** An outline-form payload (header flag 1) of the fixture's drawing at its generation and revision. */
function outlinePayload(): ArrayBuffer {
  const b = ttrd.slice();
  const v = new DataView(b.buffer);
  v.setBigUint64(16, BigInt(fixture.generation), true);
  v.setBigUint64(24, BigInt(Number(SKIN['rev'])), true);
  const ulid = DRAWING.slice('dr_'.length);
  for (let i = 0; i < 26; i++) b[32 + i] = ulid.charCodeAt(i);
  v.setUint16(58, 1, true);
  return b.buffer;
}

/** The fixture's skin entry and its outline entry, the outline at `pose` (absent: no `skinOutline`). */
function answer(seq: number, pose: string | null): unknown {
  const s = structuredClone(fixture);
  const outline: Record<string, unknown> = { ...OUTLINE };
  if (pose === null) delete outline['skinOutline'];
  else outline['skinOutline'] = { ...(OUTLINE['skinOutline'] as Record<string, unknown>), pose };
  s.scene.entries = [SKIN, outline];
  s.scene['buildSeq'] = seq;
  return s;
}

interface Load {
  drawingId: string;
  outline: boolean;
  skin?: { elementId: string; pose: string };
  resolve: (v: ArrayBuffer) => void;
  reject: (e: unknown) => void;
}

class Host implements CanvasHost {
  scenes: { resolve: (v: unknown) => void }[] = [];
  loads: Load[] = [];
  canvasScene(): Promise<unknown> {
    return new Promise((resolve) => this.scenes.push({ resolve }));
  }
  canvasLoad(
    drawingId: string,
    _bucket: number,
    outline: boolean,
    _fast: boolean,
    _part?: 'all',
    skin?: { elementId: string; pose: string },
  ): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) =>
      this.loads.push({ drawingId, outline, ...(skin ? { skin } : {}), resolve, reject }),
    );
  }
  /** The outline loads asked for: `undeformed`, or the pose. */
  outlines(): string[] {
    return this.loads.filter((l) => l.outline).map((l) => l.skin?.pose ?? 'undeformed');
  }
  pose(p: string): Load {
    const l = this.loads.find((x) => x.skin?.pose === p);
    if (!l) throw new Error(`no load of pose ${p}`);
    return l;
  }
}

class Sink implements ResidentSink {
  uploads: string[] = [];
  drops: string[] = [];
  upload(key: string) {
    this.uploads.push(key);
  }
  drop(key: string) {
    this.drops.push(key);
  }
}

const flush = () => new Promise<void>((r) => setTimeout(r, 0));
const P1 = '7a6b5c4d3e2f1a0b';
const P2 = '0123456789abcdef';
const key = (pose: string) => `${DRAWING}#outline:${ELEMENT}@${pose}`;

async function started(pose: string | null) {
  const host = new Host();
  const sink = new Sink();
  const model = new CanvasModel('cameraView', host, sink, { now: () => 0 });
  model.setGeneration(fixture.generation);
  model.frame();
  host.scenes[0]?.resolve(answer(1, pose));
  await flush();
  model.frame();
  return { host, sink, model };
}

async function next(m: { host: Host; model: CanvasModel }, seq: number, pose: string | null) {
  m.model.markDirty();
  m.model.frame();
  m.host.scenes[m.host.scenes.length - 1]?.resolve(answer(seq, pose));
  await flush();
  m.model.frame();
}

const outlineEntry = (m: CanvasModel): SceneEntry => {
  const e = m.scene?.entries[1];
  if (!e?.outline) throw new Error('no outline entry');
  return e;
};

describe("a skin's outline entry (§19.7; F-126)", () => {
  it('loads the deformed outline at its pose and draws it through the plane; undeformed until then', async () => {
    const m = await started(P1);
    // Both asked: the undeformed outline (drawn meanwhile) and the pose, with the element and the pose.
    expect(m.host.outlines().sort()).toEqual([P1, 'undeformed']);
    expect(m.host.pose(P1).skin).toEqual({ elementId: ELEMENT, pose: P1 });
    let e = outlineEntry(m.model);
    expect(residentKey(e)).toBe(`${DRAWING}#outline`);
    expect(entryMatrix(e)).toEqual(MATRIX);
    m.host.pose(P1).resolve(outlinePayload());
    await flush();
    m.model.frame();
    e = outlineEntry(m.model);
    expect(m.sink.uploads).toContain(key(P1));
    expect(residentKey(e)).toBe(key(P1));
    expect(entryMatrix(e)).toEqual(PLANE);
    // Settled, and the same answer asks for nothing more.
    const asked = m.host.loads.length;
    m.model.frame();
    expect(m.host.loads.length).toBe(asked);
  });

  it('a new pose keeps the last pose loaded until it arrives, then drops it', async () => {
    const m = await started(P1);
    m.host.pose(P1).resolve(outlinePayload());
    await flush();
    m.model.frame();
    await next(m, 2, P2);
    expect(m.host.outlines()).toContain(P2);
    // Never undeformed between two poses (no flicker): the held pose, through the current plane.
    let e = outlineEntry(m.model);
    expect(residentKey(e)).toBe(key(P1));
    expect(entryMatrix(e)).toEqual(PLANE);
    m.host.pose(P2).resolve(outlinePayload());
    await flush();
    m.model.frame();
    e = outlineEntry(m.model);
    expect(residentKey(e)).toBe(key(P2));
    expect(m.sink.drops).toContain(key(P1));
    expect(m.host.outlines().filter((p) => p === P1)).toHaveLength(1);
  });

  it('a stale pose asks for the scene again and is not asked again under the same answer', async () => {
    const m = await started(P1);
    const scenes = m.host.scenes.length;
    m.host.pose(P1).reject('canvas.stale: the pose moved on');
    await flush();
    m.model.frame();
    expect(m.host.scenes.length).toBe(scenes + 1);
    expect(m.host.outlines().filter((p) => p === P1)).toHaveLength(1);
    // The new answer names the next pose: it is asked.
    m.host.scenes[m.host.scenes.length - 1]?.resolve(answer(2, P2));
    await flush();
    m.model.frame();
    expect(m.host.outlines()).toContain(P2);
  });

  it('a failed pose is drawn undeformed and never asked again; the next pose is', async () => {
    const m = await started(P1);
    m.host.loads.find((l) => l.outline && !l.skin)?.resolve(outlinePayload());
    m.host.pose(P1).reject('internal: the payload did not encode');
    await flush();
    m.model.frame();
    let e = outlineEntry(m.model);
    expect(residentKey(e)).toBe(`${DRAWING}#outline`);
    expect(entryMatrix(e)).toEqual(MATRIX);
    await next(m, 2, P1);
    m.model.frame();
    expect(m.host.outlines().filter((p) => p === P1)).toHaveLength(1);
    e = outlineEntry(m.model);
    expect(residentKey(e)).toBe(`${DRAWING}#outline`);
    await next(m, 3, P2);
    expect(m.host.outlines()).toContain(P2);
  });

  it('without skinOutline (a pending skin, or deformation off) the outline entry is the undeformed form alone', async () => {
    const m = await started(null);
    expect(m.host.outlines()).toEqual(['undeformed']);
    const e = outlineEntry(m.model);
    expect(residentKey(e)).toBe(`${DRAWING}#outline`);
    expect(entryMatrix(e)).toEqual(MATRIX);
  });
});

describe("a bone drag's preview of the outline (design note 13 §12; ruling F-145 item 1)", () => {
  const STAMP = String((SKIN['skin'] as Record<string, unknown>)['stamp']);
  const P3 = '1111222233334444';
  const preview = (pose: string, stamp = STAMP) => ({
    stamps: new Map([[ELEMENT, stamp]]),
    skeletons: [],
    outlines: new Map([[ELEMENT, pose]]),
  });
  const loaded = async (m: { host: Host; model: CanvasModel }, pose: string) => {
    m.host.pose(pose).resolve(outlinePayload());
    await flush();
    m.model.frame();
  };

  it('loads the previewed pose, one load at a time, draws the newest arrived, and restores the answer at the end', async () => {
    const m = await started(P1);
    await loaded(m, P1);
    const scenes = m.host.scenes.length;
    // The preview's pose: asked with the element; the answer's pose drawn until it arrives.
    m.model.previewSkins(preview(P2));
    m.model.frame();
    expect(m.host.pose(P2).skin).toEqual({ elementId: ELEMENT, pose: P2 });
    expect(residentKey(outlineEntry(m.model))).toBe(key(P1));
    // The drag moves on while P2 loads: P3 waits for it.
    m.model.previewSkins(preview(P3));
    m.model.frame();
    expect(m.host.outlines()).not.toContain(P3);
    // P2 arrives, past already: drawn (the newest arrived), and P3 asked now.
    await loaded(m, P2);
    let e = outlineEntry(m.model);
    expect(residentKey(e)).toBe(key(P2));
    expect(entryMatrix(e)).toEqual(PLANE);
    expect(m.host.outlines()).toContain(P3);
    // P3 refused as stale (a pose the kernel no longer keeps): no new scene is asked during the preview.
    m.host.pose(P3).reject('canvas.stale: the pose moved on');
    await flush();
    m.model.frame();
    expect(m.host.scenes.length).toBe(scenes);
    // The preview ends (Escape): the answer's pose, still resident, is drawn again at once.
    m.model.previewSkins(null);
    m.model.frame();
    e = outlineEntry(m.model);
    expect(e.skinOutline?.pose).toBe(P1);
    expect(residentKey(e)).toBe(key(P1));
    expect(m.sink.drops).not.toContain(key(P1));
  });

  it("the release's answer at the previewed pose draws the outline already loaded, asking nothing", async () => {
    const m = await started(P1);
    await loaded(m, P1);
    m.model.previewSkins(preview(P2));
    m.model.frame();
    await loaded(m, P2);
    expect(residentKey(outlineEntry(m.model))).toBe(key(P2));
    const asked = m.host.outlines().length;
    m.model.previewSkins(null);
    await next(m, 2, P2);
    expect(residentKey(outlineEntry(m.model))).toBe(key(P2));
    expect(m.host.outlines().length).toBe(asked);
  });

  it('a scene answer during the preview is drawn with the preview applied again', async () => {
    const m = await started(P1);
    await loaded(m, P1);
    m.model.previewSkins(preview(P2));
    m.model.frame();
    await next(m, 2, P1);
    expect(outlineEntry(m.model).skinOutline?.pose).toBe(P2);
    m.model.previewSkins(null);
    expect(outlineEntry(m.model).skinOutline?.pose).toBe(P1);
  });

  it("a rest drag's new stamp leaves the outline as the answer drew it", async () => {
    const m = await started(P1);
    await loaded(m, P1);
    m.model.previewSkins(preview(P2, 'ffffffffffffffff'));
    m.model.frame();
    expect(m.host.outlines()).not.toContain(P2);
    expect(outlineEntry(m.model).skinOutline?.pose).toBe(P1);
  });
});

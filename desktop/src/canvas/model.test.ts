// @vitest-environment node
// The canvas pull loop (design note 1 §9, note 2 §1): F1 (bounded frame work, nothing dropped), F2 (no frame awaits
// IPC), T1 (never shown at another revision), T2 (full states, latest wins), T3 (requests in flight bounded: one scene,
// one per drawing), T6 (generations). Real TTRD payloads from the golden corpus, patched to the wanted id, generation
// and revision; a fake host whose answers the test releases; a fake clock.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import type { DecodedDrawing } from './format';
import { CanvasModel, type CanvasHost, type Clock, type ResidentSink } from './model';

const base = (() => {
  const b = readFileSync(new URL('./testdata/synthetic.ttrd', import.meta.url));
  return new Uint8Array(b.buffer, b.byteOffset, b.byteLength).slice();
})();
const gradientFree = (() => {
  // drawing.ttrd has gradient slots; synthetic.ttrd too. A solid-only payload: synthetic with every slot kind set to
  // solid (kind byte of each colour table entry) is enough for the palette test.
  const b = base.slice();
  const v = new DataView(b.buffer);
  let at = 80;
  const slots = v.getUint32(12, true);
  for (let i = 0; i < slots; i++) {
    const len = v.getUint16(at, true);
    b[at + 2] = 0;
    at += 8 + Math.ceil(len / 4) * 4;
  }
  return b;
})();

const ULIDS = [
  '01K7AAAAAAAAAAAAAAAAAAAAAA',
  '01K7BBBBBBBBBBBBBBBBBBBBBB',
  '01K7CCCCCCCCCCCCCCCCCCCCCC',
  '01K7DDDDDDDDDDDDDDDDDDDDDD',
  '01K7EEEEEEEEEEEEEEEEEEEEEE',
];
const id = (i: number) => `dr_${ULIDS[i] ?? ''}`;

function payload(ulid: string, generation: number | bigint, rev: number | bigint, from = base): ArrayBuffer {
  const b = from.slice();
  const v = new DataView(b.buffer);
  v.setBigUint64(16, BigInt(generation), true);
  v.setBigUint64(24, BigInt(rev), true);
  for (let i = 0; i < 26; i++) b[32 + i] = ulid.charCodeAt(i);
  return b.buffer;
}

function scene(
  generation: number | bigint,
  entries: [number, number | bigint][],
  stamp = 1,
  documentRev?: number,
  opening?: number,
) {
  return {
    generation,
    scene: {
      viewId: 'drawingView',
      ...(opening === undefined ? {} : { opening }),
      ...(documentRev === undefined ? {} : { documentRev }),
      background: [240, 240, 240, 255],
      grid: { visible: false, type: 'normal', overlay: false },
      entries: entries.map(([i, rev]) => ({
        drawingId: id(i),
        rev,
        role: 'current',
        opacity: 1,
        tint: null,
        shade: false,
        outline: false,
      })),
      colours: {},
      paletteStamp: stamp,
    },
  };
}

interface Pending<T> {
  resolve: (v: T) => void;
  reject: (e: unknown) => void;
}

class FakeHost implements CanvasHost {
  scenes: Pending<unknown>[] = [];
  /** The `known` member of each scene request (form 1.4). */
  knowns: (Record<string, unknown> | undefined)[] = [];
  loads: (Pending<ArrayBuffer> & { drawingId: string; bucket: number; outline: boolean })[] = [];
  canvasScene(_viewId: string, known?: Record<string, unknown>): Promise<unknown> {
    this.knowns.push(known);
    return new Promise((resolve, reject) => this.scenes.push({ resolve, reject }));
  }
  canvasLoad(drawingId: string, bucket: number, outline: boolean): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) => this.loads.push({ resolve, reject, drawingId, bucket, outline }));
  }
}

class Sink implements ResidentSink {
  uploads: { id: string; d: DecodedDrawing }[] = [];
  drops: string[] = [];
  constructor(private readonly onUpload: () => void = () => undefined) {}
  upload(drawingId: string, d: DecodedDrawing) {
    this.uploads.push({ id: drawingId, d });
    this.onUpload();
  }
  drop(drawingId: string) {
    this.drops.push(drawingId);
  }
}

const flush = () => new Promise<void>((r) => setTimeout(r, 0));

function setup(onUpload?: (clock: { t: number }) => void) {
  const clock = { t: 0 };
  const c: Clock = { now: () => clock.t };
  const host = new FakeHost();
  const sink = new Sink(() => onUpload?.(clock));
  const model = new CanvasModel('drawingView', host, sink, c);
  return { clock, host, sink, model };
}

describe('the canvas pull loop', () => {
  it('F2: frames never wait on IPC; a stalled host leaves one scene request in flight', () => {
    const { host, model } = setup();
    for (let i = 0; i < 100; i++) {
      const s = model.frame();
      expect(s.applied).toBe(0);
    }
    expect(host.scenes.length).toBe(1);
    expect(model.inFlight).toBe(1);
  });

  it('T1, T3: a drawing loads at the scene revision; an older payload is discarded and asked for again', async () => {
    const { host, sink, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(scene(5, [[0, 10]]));
    await flush();
    model.frame(); // applies the scene, requests the load
    expect(host.loads.map((l) => l.drawingId)).toEqual([id(0)]);
    model.frame();
    expect(host.loads.length).toBe(1); // one load per drawing in flight
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 5, 10));
    await flush();
    model.frame();
    expect(sink.uploads.map((u) => Number(u.d.rev))).toEqual([10]);
    // A new revision: the old payload answering the new request is never shown.
    model.markDirty();
    model.frame();
    host.scenes[1]?.resolve(scene(5, [[0, 11]]));
    await flush();
    model.frame();
    expect(host.loads.length).toBe(2);
    host.loads[1]?.resolve(payload(ULIDS[0] ?? '', 5, 10));
    await flush();
    model.frame();
    expect(sink.uploads.length).toBe(1);
    expect(model.discarded).toBe(1);
    expect(host.loads.length).toBe(3); // asked for again
    host.loads[2]?.resolve(payload(ULIDS[0] ?? '', 5, 11));
    await flush();
    model.frame();
    expect(sink.uploads.map((u) => Number(u.d.rev))).toEqual([10, 11]);
    expect(model.peakInFlight).toBeLessThanOrEqual(2);
  });

  it('settledVersion follows only when every drawing is resident at its scene revision (C42B-R1-04)', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(scene(5, [[0, 10]], 1, 40));
    await flush();
    model.frame();
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 5, 10));
    await flush();
    model.frame();
    const settled = model.settledVersion;
    expect(settled).toBe(model.version);
    // C43B-R3S-02: the settled scene's document revision goes with it.
    expect(model.settledDocumentRev).toBe(40n);
    // A commit: the new revision's scene arrives first; the old geometry is still the one drawn.
    model.markDirty();
    host.scenes[1]?.resolve(scene(5, [[0, 11]], 1, 41));
    await flush();
    model.frame();
    expect(model.version).toBeGreaterThan(settled);
    expect(model.settledVersion).toBe(settled); // not the committed state yet
    expect(model.settledDocumentRev).toBe(40n); // nor its revision
    host.loads[1]?.resolve(payload(ULIDS[0] ?? '', 5, 11));
    await flush();
    model.frame();
    expect(model.settledVersion).toBe(model.version); // the committed drawing is resident
    expect(model.settledVersion).toBeGreaterThan(settled);
    expect(model.settledDocumentRev).toBe(41n);
  });

  it('a scene differing only in its selection rebuilds the overlay, not the static layers (frame-loop note §7.1)', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(scene(5, [[0, 10]]));
    await flush();
    model.frame();
    const version = model.version;
    const selected = model.selectionVersion;
    const colours = model.scene?.colours;
    const withSelection = scene(5, [[0, 10]]);
    Object.assign(withSelection.scene, {
      drawingPivot: [1, 2],
      selection: { objects: [[0, 0, 10, 10]], bounds: [0, 0, 10, 10], pivot: [5, 5], points: [] },
    });
    model.markDirty();
    host.scenes[1]?.resolve(withSelection);
    await flush();
    model.frame();
    expect(model.version).toBe(version); // no static redraw
    expect(model.selectionVersion).toBe(selected + 1);
    expect(model.scene?.selection?.bounds).toEqual([0, 0, 10, 10]);
    expect(model.scene?.drawingPivot).toEqual([1, 2]);
    expect(model.scene?.colours).toBe(colours); // the same colours object: no colour re-upload
    // Deselecting: the overlay changes again, the static layers still not.
    model.markDirty();
    host.scenes[2]?.resolve(scene(5, [[0, 10]]));
    await flush();
    model.frame();
    expect(model.version).toBe(version);
    expect(model.selectionVersion).toBe(selected + 2);
    expect(model.scene?.selection).toBeNull();
  });

  it('T1 above 2^53: revisions and generations compare exactly, never rounded (C42B-R1-20)', async () => {
    const { host, sink, model } = setup();
    const big = 9_007_199_254_740_993n; // 2^53 + 1: as a double it would equal 2^53
    const gen = 9_007_199_254_740_995n;
    model.setGeneration(gen);
    model.frame();
    host.scenes[0]?.resolve(scene(gen, [[0, big]]));
    await flush();
    model.frame();
    // A payload one revision older, equal to the scene's revision once rounded to a double: discarded.
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', gen, big - 1n));
    await flush();
    model.frame();
    expect(sink.uploads.length).toBe(0);
    expect(model.discarded).toBe(1);
    // Of a generation that rounds to the same double: discarded too.
    host.loads[1]?.resolve(payload(ULIDS[0] ?? '', gen - 1n, big));
    await flush();
    model.frame();
    expect(sink.uploads.length).toBe(0);
    expect(model.discarded).toBe(2);
    host.loads[2]?.resolve(payload(ULIDS[0] ?? '', gen, big));
    await flush();
    model.frame();
    expect(sink.uploads.map((u) => u.d.rev)).toEqual([big]);
    expect(model.resident.get(id(0))?.rev).toBe(big);
  });

  it('T6: a new generation drops every resident drawing and reloads; an old-generation payload is discarded', async () => {
    const { host, sink, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(
      scene(5, [
        [0, 3],
        [1, 4],
      ]),
    );
    await flush();
    model.frame();
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 5, 3));
    host.loads[1]?.resolve(payload(ULIDS[1] ?? '', 5, 4));
    await flush();
    model.frame();
    expect(model.resident.size).toBe(2);
    model.setGeneration(6);
    expect(sink.drops.sort()).toEqual([id(0), id(1)].sort());
    expect(model.resident.size).toBe(0);
    model.frame();
    host.scenes[1]?.resolve(scene(6, [[0, 3]]));
    await flush();
    model.frame();
    expect(host.loads.length).toBe(3);
    host.loads[2]?.resolve(payload(ULIDS[0] ?? '', 5, 3)); // the old generation's bytes
    await flush();
    model.frame();
    expect(model.resident.size).toBe(0);
    expect(model.discarded).toBe(1);
  });

  it('T2: a drawing that leaves the scene is dropped; the latest scene wins', async () => {
    const { host, sink, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(
      scene(1, [
        [0, 1],
        [1, 1],
      ]),
    );
    await flush();
    model.frame();
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 1, 1));
    host.loads[1]?.resolve(payload(ULIDS[1] ?? '', 1, 1));
    await flush();
    model.frame();
    model.markDirty();
    model.frame();
    host.scenes[1]?.resolve(scene(1, [[1, 1]]));
    await flush();
    model.frame();
    expect(sink.drops).toEqual([id(0)]);
    expect([...model.resident.keys()]).toEqual([id(1)]);
  });

  it('an event asks for the scene at once, and its answer asks for the drawings at once (frames only apply)', async () => {
    const { host, sink, model } = setup();
    model.setGeneration(1); // the window's generation (the early loads are for the generation the canvas follows)
    model.frame();
    host.scenes[0]?.resolve(scene(1, [[0, 1]]));
    await flush();
    expect(host.loads.length).toBe(1); // asked on the answer's arrival, before any frame
    model.frame();
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 1, 1));
    await flush();
    model.frame();
    model.markDirty();
    expect(host.scenes.length).toBe(2); // asked by the event itself
    model.markDirty();
    expect(host.scenes.length).toBe(2); // one scene request in flight at most (T3)
    host.scenes[1]?.resolve(scene(1, [[0, 2]]));
    await flush();
    expect(host.loads.map((l) => l.drawingId)).toEqual([id(0), id(0)]);
    expect(sink.uploads.length).toBe(1); // nothing is applied outside a frame (F2)
  });

  it('an identical scene answer changes nothing (no version bump, so no redraw)', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(scene(1, [[0, 1]]));
    await flush();
    model.frame();
    const v = model.version;
    model.markDirty();
    model.frame();
    host.scenes[1]?.resolve(scene(1, [[0, 1]]));
    await flush();
    model.frame();
    expect(model.version).toBe(v);
    // It was an answer all the same: what is read beside it (the current drawing's mapping) is asked for again (G-52).
    expect(model.answers).toBe(2);
    model.markDirty();
    model.frame();
    host.scenes[2]?.resolve(scene(1, [[0, 2]]));
    await flush();
    model.frame();
    expect(model.version).toBe(v + 1);
  });

  it('F1: a frame applies work within its budget and carries the rest; nothing is dropped', async () => {
    // Each upload costs 3 ms of the fake clock; the budget is 4 ms.
    const { host, sink, model } = setup((clock) => {
      clock.t += 3;
    });
    model.frame();
    host.scenes[0]?.resolve(
      scene(
        1,
        [0, 1, 2, 3, 4].map((i) => [i, 1]),
      ),
    );
    await flush();
    model.frame();
    expect(host.loads.length).toBe(5);
    host.loads.forEach((l, i) => {
      l.resolve(payload(ULIDS[i] ?? '', 1, 1));
    });
    await flush();
    const applied: number[] = [];
    for (let f = 0; f < 10 && sink.uploads.length < 5; f++) {
      const s = model.frame();
      applied.push(s.applied);
      expect(s.spentMs).toBeLessThanOrEqual(model.budgetMs + 3); // at most one item past the budget
    }
    expect(applied).toEqual([2, 2, 1]);
    expect(sink.uploads.map((u) => u.id)).toEqual([0, 1, 2, 3, 4].map(id));
  });

  // Ruling G-27 item 1: the scene takes another style while a gradient drawing's payload is on its way. The payload was
  // built in the old style, whatever the answer it arrives after says, so it is asked for again.
  it('a payload asked for before a style change is loaded again after it', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(scene(1, [[0, 1]], 7));
    await flush();
    model.frame();
    expect(host.loads).toHaveLength(1);
    model.markDirty();
    model.frame();
    host.scenes[1]?.resolve(scene(1, [[0, 1]], 8));
    await flush();
    model.frame();
    expect(host.loads, 'one load in flight for the drawing').toHaveLength(1);
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 1, 1));
    await flush();
    model.frame();
    model.frame();
    expect(host.loads, 'asked again in the new style').toHaveLength(2);
    host.loads[1]?.resolve(payload(ULIDS[0] ?? '', 1, 1));
    await flush();
    model.frame();
    model.frame();
    expect(host.loads, 'and settled').toHaveLength(2);
    expect(model.resident.get(id(0))?.stamp).toBe(8);
  });

  it('a palette change reloads drawings with gradient or texture slots, not solid-only ones', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(
      scene(
        1,
        [
          [0, 1],
          [1, 1],
        ],
        7,
      ),
    );
    await flush();
    model.frame();
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 1, 1)); // gradient slots
    host.loads[1]?.resolve(payload(ULIDS[1] ?? '', 1, 1, gradientFree));
    await flush();
    model.frame();
    model.markDirty();
    model.frame();
    host.scenes[1]?.resolve(
      scene(
        1,
        [
          [0, 1],
          [1, 1],
        ],
        8,
      ),
    );
    await flush();
    model.frame();
    expect(host.loads.slice(2).map((l) => l.drawingId)).toEqual([id(0)]);
  });

  it('a zoom bucket change reloads at the new bucket at the same revision', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(scene(1, [[0, 1]]));
    await flush();
    model.frame();
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 1, 1));
    await flush();
    model.frame();
    model.setBucket(2);
    model.frame();
    expect(host.loads[1]?.bucket).toBe(2);
  });

  it('an outline entry is its own resident form (02 §10.2): loaded with outline, a fill payload is not shown for it', async () => {
    const { host, sink, model } = setup();
    model.frame();
    const both = scene(1, [[0, 1]]);
    const first = both.scene.entries[0];
    if (first) both.scene.entries.push({ ...first, outline: true, role: 'onion' });
    host.scenes[0]?.resolve(both);
    await flush();
    model.frame();
    expect(host.loads.map((l) => [l.drawingId, l.outline])).toEqual([
      [id(0), false],
      [id(0), true],
    ]);
    host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 1, 1));
    host.loads[1]?.resolve(payload(ULIDS[0] ?? '', 1, 1)); // no outline flag: not the outline form
    await flush();
    model.frame();
    expect(sink.uploads.map((u) => u.id)).toEqual([id(0)]);
    expect(model.discarded).toBe(1);
    const outline = new Uint8Array(payload(ULIDS[0] ?? '', 1, 1));
    new DataView(outline.buffer).setUint16(58, 1, true);
    host.loads[2]?.resolve(outline.buffer);
    await flush();
    model.frame();
    expect(sink.uploads.map((u) => u.id)).toEqual([id(0), `${id(0)}#outline`]);
  });

  it('a corrupt payload is refused and recorded, never uploaded', async () => {
    const { host, sink, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(scene(1, [[0, 1]]));
    await flush();
    model.frame();
    host.loads[0]?.resolve(new Uint8Array([1, 2, 3]).buffer);
    await flush();
    model.frame();
    expect(sink.uploads.length).toBe(0);
    expect(model.failures[0]).toMatch(/V1/);
  });
});

describe('form 1.4: the canvas asks by the stamps of the parts it holds (docs/canvas-format.md §13)', () => {
  const here = new URL('./testdata/scene/valid/', import.meta.url);
  const top = async (name: string): Promise<unknown> => {
    const { readFileSync } = await import('node:fs');
    const { fileURLToPath } = await import('node:url');
    const { parseWireJson } = await import('../ipc/wireJson');
    return parseWireJson(readFileSync(fileURLToPath(new URL(name, here)), 'utf8'));
  };

  it('the first ask is whole; the next names the stamps; a kept answer is assembled from them', async () => {
    const { host, model } = setup();
    model.frame();
    expect(host.knowns[0]).toBeUndefined();
    host.scenes[0]?.resolve(await top('top-1.5.json'));
    await flush();
    model.frame();
    const shown = model.scene;
    model.markDirty();
    const known = host.knowns[1] as { paths: Record<string, string>; segments: string } | undefined;
    expect(Object.values(known?.paths ?? {}).length).toBeGreaterThan(0);
    expect(known?.segments).toMatch(/^[0-9a-f]{16}$/);
    host.scenes[1]?.resolve(await top('top-1.5-kept.json'));
    await flush();
    model.frame();
    expect(model.scene).toEqual(shown);
  });

  it('a new mapping is a new composition; the same answer again is not (its text compared only then)', async () => {
    const { host, model } = setup();
    const panned = async (dx: number): Promise<unknown> => {
      const a = (await top('top-1.5.json')) as { scene: { ortho: { planeToView: number[] } } };
      const m = a.scene.ortho.planeToView;
      a.scene.ortho.planeToView = [m[0] ?? 0, m[1] ?? 0, m[2] ?? 0, m[3] ?? 0, (m[4] ?? 0) + dx, m[5] ?? 0];
      return a;
    };
    model.frame();
    host.scenes[0]?.resolve(await panned(0));
    await flush();
    model.frame();
    let want = model.version;
    // Each answer's pan, and whether it is a new composition (a new mapping) or the same one again.
    for (const [k, dx, changed] of [
      [1, 24, true],
      [2, 24, false],
      [3, 24, false],
      [4, 48, true],
      [5, 48, false],
    ] as const) {
      model.markDirty();
      model.frame();
      host.scenes[k]?.resolve(await panned(dx));
      await flush();
      model.frame();
      if (changed) want++;
      expect(model.version, `answer ${String(k)}`).toBe(want);
    }
  });

  it('a new generation asks whole: the old engine’s held parts are dropped (C61C-R1S-02)', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(await top('top-1.5.json')); // generation 1
    await flush();
    model.frame();
    model.markDirty();
    expect(host.knowns[1]).toBeDefined();
    host.scenes[1]?.resolve(await top('top-1.5.json'));
    await flush();
    model.frame();
    model.setGeneration(2);
    model.frame();
    expect(host.knowns[2]).toBeUndefined();
  });

  it('an older generation’s late answer restores no held parts (C61C-R1S-02)', async () => {
    const { host, model } = setup();
    model.setGeneration(1);
    model.frame(); // the ask of generation 1, in flight
    model.setGeneration(2);
    host.scenes[0]?.resolve(await top('top-1.5.json')); // generation 1's answer, late
    await flush();
    model.frame();
    expect(model.scene).toBeNull();
    expect(host.knowns.length).toBe(2);
    expect(host.knowns[1]).toBeUndefined();
  });

  /** The corpus Top answer at `rev` (its `documentRev`). */
  const atRev = async (rev: number): Promise<unknown> => {
    const a = (await top('top-1.5.json')) as { scene: { documentRev: unknown } };
    a.scene.documentRev = rev;
    return a;
  };

  it('F-75: a pushed answer is drawn in a frame and covers its revision; a notice above it does not', async () => {
    const { host, model } = setup();
    model.setGeneration(1);
    model.frame(); // the first ask (a new model is dirty)
    host.scenes[0]?.resolve(await atRev(4));
    await flush();
    model.frame();
    model.pushAnswer(await atRev(5));
    model.frame();
    expect(model.scene?.documentRev).toBe(5n);
    expect(model.covers(5n)).toBe(true);
    expect(model.covers(4n)).toBe(true);
    expect(model.covers(6n)).toBe(false);
    // Nothing more was asked: the push needed no trip of its own.
    expect(host.scenes.length).toBe(1);
  });

  it('F-75: an answer older than the one held is dropped, pushed or from a trip', async () => {
    const { host, model } = setup();
    model.setGeneration(1);
    model.frame(); // a trip in flight
    model.pushAnswer(await atRev(7));
    model.frame();
    host.scenes[0]?.resolve(await atRev(6)); // the slower trip's older answer
    await flush();
    model.frame();
    expect(model.scene?.documentRev).toBe(7n);
    model.pushAnswer(await atRev(6));
    model.frame();
    expect(model.scene?.documentRev).toBe(7n);
  });

  it('F-75: a pushed answer leaves the model’s own trip in flight (one request at a time)', async () => {
    const { host, model } = setup();
    model.setGeneration(1);
    model.frame(); // a trip in flight
    model.pushAnswer(await atRev(3));
    model.frame();
    model.markDirty();
    model.frame();
    expect(host.scenes.length).toBe(1);
  });

  /** The corpus Top answer of form 1.7 at `rev`, built `seq`, at scene `frame` (the state it describes). */
  const built = async (rev: number, seq: number, frame: number): Promise<unknown> => {
    const a = (await top('top-1.7.json')) as {
      scene: { documentRev: unknown; buildSeq: unknown; frame: unknown };
    };
    a.scene.documentRev = rev;
    a.scene.buildSeq = seq;
    a.scene.frame = frame;
    return a;
  };

  it('F-83 item 6: of two answers of the same revision, the one built later wins, whichever channel and order', async () => {
    // The trip built its scene at state S0 (frame 2, sequence 10); a change that makes no revision then gave S1
    // (frame 3), whose notice asked again; that answer (sequence 20) arrives first, the trip's after it.
    const a = setup();
    a.model.setGeneration(1);
    a.model.frame();
    a.host.scenes[0]?.resolve(await built(5, 20, 3));
    await flush();
    a.model.frame();
    a.model.pushAnswer(await built(5, 10, 2));
    a.model.frame();
    expect(a.model.scene?.frame).toBe(3);
    // The other order: the trip's first, then the later build; the view ends at S1 as well.
    const b = setup();
    b.model.setGeneration(1);
    b.model.pushAnswer(await built(5, 10, 2));
    b.model.frame();
    expect(b.model.scene?.frame).toBe(2);
    b.model.markDirty();
    b.model.frame();
    const ask = b.host.scenes.length - 1;
    b.host.scenes[ask]?.resolve(await built(5, 20, 3));
    await flush();
    b.model.frame();
    expect(b.model.scene?.frame).toBe(3);
  });

  it('F-75 with R16: a pushed answer with a kept part the canvas does not hold asks again, whole', async () => {
    const { host, model } = setup();
    model.setGeneration(1);
    model.pushAnswer(await top('top-1.5-kept.json'));
    model.frame();
    expect(model.scene).toBeNull();
    expect(host.knowns.length).toBe(1);
    expect(host.knowns[0]).toBeUndefined();
  });

  it('R16: a kept part the canvas does not hold is asked for again, whole', async () => {
    const { host, model } = setup();
    model.frame();
    host.scenes[0]?.resolve(await top('top-1.5-kept.json'));
    await flush();
    model.frame();
    expect(model.scene).toBeNull();
    expect(host.knowns.length).toBe(2);
    expect(host.knowns[1]).toBeUndefined();
  });
});

/** Ruling G-47 item 1 (C72B-R1L-01): a file opened again starts at the revision it was saved at, and its ids at that
 *  revision may name other content than the project before it had. */
describe('a project opened in place of another (§24.8)', () => {
  /** The canvas showing opening 1 at document revision 9, drawing 0 at revision 5 resident. */
  async function shown() {
    const s = setup();
    s.model.setGeneration(1);
    s.model.frame();
    s.host.scenes[0]?.resolve(scene(1, [[0, 5]], 1, 9, 1));
    await flush();
    s.model.frame();
    s.host.loads[0]?.resolve(payload(ULIDS[0] ?? '', 1, 5));
    await flush();
    s.model.frame();
    expect(s.sink.uploads.length).toBe(1);
    expect(s.model.covers(9n)).toBe(true);
    return s;
  }

  it('shows the other project though its revision is lower, pushed or asked for', async () => {
    for (const push of [true, false]) {
      const { host, model } = await shown();
      const next = scene(1, [[1, 2]], 1, 3, 2);
      if (push) model.pushAnswer(next);
      else {
        model.markDirty();
        model.frame();
        host.scenes[1]?.resolve(next);
        await flush();
      }
      model.frame();
      expect(model.scene?.documentRev).toBe(3n);
      expect(model.scene?.entries.map((e) => e.drawingId)).toEqual([id(1)]);
    }
  });

  it('loads a drawing again whose id and revision are the old project’s', async () => {
    const { host, sink, model } = await shown();
    model.pushAnswer(scene(1, [[0, 5]], 1, 9, 2));
    model.frame();
    expect(sink.drops).toContain(id(0));
    expect(host.loads.length).toBe(2);
    host.loads[1]?.resolve(payload(ULIDS[0] ?? '', 1, 5));
    await flush();
    model.frame();
    expect(sink.uploads.length).toBe(2);
  });

  it('drops a drawing asked for before, when it arrives', async () => {
    const { host, sink, model } = await shown();
    model.pushAnswer(scene(1, [[1, 5]], 1, 10, 1));
    model.frame();
    expect(host.loads.length).toBe(2); // drawing 1 of opening 1, in flight
    model.pushAnswer(scene(1, [[1, 5]], 1, 10, 2));
    model.frame();
    expect(host.loads.length).toBe(3); // and the same id and revision of opening 2
    host.loads[1]?.resolve(payload(ULIDS[1] ?? '', 1, 5));
    await flush();
    model.frame();
    expect(sink.uploads.length).toBe(1); // opening 1's is not taken
    host.loads[2]?.resolve(payload(ULIDS[1] ?? '', 1, 5));
    await flush();
    model.frame();
    expect(sink.uploads.length).toBe(2);
  });

  it('drops an answer of the earlier opening that arrives late, whatever its revision', async () => {
    const { model } = await shown();
    model.pushAnswer(scene(1, [[1, 2]], 1, 3, 2));
    model.pushAnswer(scene(1, [[0, 5]], 1, 30, 1));
    model.frame();
    expect(model.scene?.documentRev).toBe(3n);
  });

  it('takes no change of the other project as applied on the old one’s revision', async () => {
    const { host, model } = await shown();
    model.markDirty();
    model.frame(); // asked before the notice
    model.projectChanged();
    expect(model.covers(3n)).toBe(false);
    host.scenes[1]?.resolve(scene(1, [[0, 5]], 1, 9, 1)); // the old project's, built before the opening
    await flush();
    model.frame();
    expect(model.covers(3n)).toBe(false);
    expect(host.scenes.length).toBe(3); // and the view asks again
    host.scenes[2]?.resolve(scene(1, [[1, 2]], 1, 3, 2));
    await flush();
    model.frame();
    expect(model.scene?.documentRev).toBe(3n);
    expect(model.covers(3n)).toBe(true);
  });

  it('tells the canvas once, so a gesture of the old project ends', async () => {
    const { model } = await shown();
    let told = 0;
    model.onProject = () => told++;
    model.pushAnswer(scene(1, [[0, 5]], 1, 10, 1));
    model.frame();
    expect(told).toBe(0);
    model.pushAnswer(scene(1, [[0, 5]], 1, 3, 2));
    model.pushAnswer(scene(1, [[0, 5]], 1, 4, 2));
    model.frame();
    expect(told).toBe(1);
  });
});

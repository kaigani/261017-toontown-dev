// @vitest-environment node
// What a Camera view holds of its particles (M7 C7.3b, design note 7 §3.3 and §4.2; ruling G-58 conditions 2, 3 and 10):
// what is asked for and when, what stands in for a block meanwhile, and that everything is let go of again.
import { describe, expect, it } from 'vitest';

import type { PreviewValue } from './colourPreview';
import { CanvasModel, PLACES_WAIT_MS, type CanvasHost, type ResidentSink } from './model';
import { CELLS_WIDTH } from './particleDraw';
import {
  decodeSheet,
  MAX_SHEET_BYTES,
  MAX_STAMPS,
  PLACE_BYTES,
  sheetBytes,
  type BlockPlaces,
  type SpriteSheet,
} from './particles';
import {
  FIRST_BYTES,
  KEEP_MS,
  LET_GO_MS,
  longestOf,
  ParticleStore,
  particlesOf,
  POLL_MS,
  stepFor,
} from './particleStore';
import { parseSceneAnswer, type Scene } from './scene';
import { MAX_SCOPE_BYTES } from './scopes';

const hex = (n: number) => n.toString(16).padStart(16, '0');

/** A place: its sprite's size in output pixels, where it lies, its sprite and its opacity. */
type At = [size: number, x: number, y: number, sprite?: number, alpha?: number];

/** A refused block's reason, the job of one far away, or nothing for a cancelled one. */
type Text = string | { job: string } | null;

function placesOf(blocks: Record<string, At[] | Text>): ArrayBuffer {
  const list = Object.entries(blocks).map(([stamp, b]) => {
    if (Array.isArray(b)) return [stamp, b, 0] as const;
    if (typeof b === 'string') return [stamp, b, 1] as const;
    return b ? ([stamp, b.job, 2] as const) : ([stamp, '', 3] as const);
  });
  const total = list.reduce((n, [, b]) => n + (typeof b === 'string' ? 0 : b.length), 0);
  const texts = list.reduce((n, [, b]) => n + (typeof b === 'string' ? b.length : 0), 0);
  const first = 40 + list.length * 24;
  const out = new ArrayBuffer(first + total * PLACE_BYTES + texts);
  const v = new DataView(out);
  v.setUint32(0, 0x54545050, false);
  v.setUint32(4, 1, true);
  v.setUint32(24, list.length, true);
  v.setUint32(28, total, true);
  v.setBigUint64(32, BigInt(out.byteLength), true);
  let [at, text] = [first, first + total * PLACE_BYTES];
  list.forEach(([stamp, b, state], i) => {
    const e = 40 + i * 24;
    v.setBigUint64(e, BigInt(`0x${stamp}`), true);
    v.setUint32(e + 8, state, true);
    v.setUint32(e + 12, b.length, true);
    v.setBigUint64(e + 16, BigInt(typeof b === 'string' ? text : at), true);
    if (typeof b === 'string') {
      new Uint8Array(out).set(new TextEncoder().encode(b), text);
      text += b.length;
      return;
    }
    for (const [size, x, y, sprite = 0, alpha = 1] of b) {
      [size, 0, 0, size, x, y, 1].forEach((n, k) => {
        v.setFloat32(at + k * 4, n, true);
      });
      v.setUint16(at + 28, sprite, true);
      v.setUint16(at + 30, Math.round(alpha * 65535), true);
      at += PLACE_BYTES;
    }
  });
  return out;
}

/** A sheet of one sprite of 16 by 16 texels without its margin, its origin in the middle. */
function sheetOf(sprites: string, step: number, soft = false, side = 48, own = false): ArrayBuffer {
  const pixels = [0, 1, 2, 3].reduce((n, k) => n + (side >> k) ** 2 * 4, 0);
  const out = new ArrayBuffer(64 + 16 + pixels);
  const v = new DataView(out);
  v.setUint32(0, 0x54545350, false);
  v.setUint32(4, 1, true);
  v.setBigUint64(24, BigInt(`0x${sprites}`), true);
  v.setInt32(32, step, true);
  [(soft ? 1 : 0) + (own ? 2 : 0), side, side, 4, 1].forEach((n, i) => {
    v.setUint32(36 + i * 4, n, true);
  });
  v.setBigUint64(56, BigInt(out.byteLength), true);
  [0, 0, 48, 48].forEach((n, i) => {
    v.setUint16(64 + i * 2, n, true);
  });
  v.setFloat32(72, 24, true);
  v.setFloat32(76, 24, true);
  return out;
}

interface Block {
  stamp: number;
  sprites?: number;
  block?: string;
}

/** A Camera view's answer of 320 by 180 output pixels with these blocks. */
function answer(blocks: Block[], more: { rev?: number; opening?: number; size?: [number, number] } = {}) {
  const [w, h] = more.size ?? [320, 180];
  return {
    generation: 5,
    scene: {
      sceneForm: '1.12',
      viewId: 'cameraView',
      viewType: 'camera',
      opening: more.opening ?? 3,
      documentRev: more.rev ?? 1,
      buildSeq: more.rev ?? 1,
      frame: 1,
      background: [240, 240, 240, 255],
      grid: { visible: false, type: 'normal', overlay: false },
      camera: { elementId: 'el_c', size: [w, h], cameraToView: [1, 0, 0, 1, 0, 0] },
      overlays: {
        cameraFrame: [0, 0, w, h],
        pivots: [],
        selectionBoxes: [],
        selectionUnion: null,
        otherCameras: [],
        selectionDisplay: { outlineOnSelection: false, boxHighlighting: false, keepSelectionVisible: false },
        currentOnTop: false,
      },
      selection: null,
      drawingPivot: null,
      entries: [],
      draws: blocks.map((b) => ({
        particles: {
          effectId: 'el_e',
          blockId: b.block ?? 'blk_1',
          stamp: hex(b.stamp),
          sprites: hex(b.sprites ?? 100),
          opacity: 1,
        },
      })),
      colours: {},
      paletteStamp: 1,
    },
  };
}
const sceneOf = (...a: Parameters<typeof answer>): Scene => parseSceneAnswer(answer(...a)).scene;

interface Asked {
  of: 'places' | 'sheet';
  stamps: readonly string[];
  step: number;
  mostBytes: number;
  held?: unknown;
  resolve: (b: ArrayBuffer) => void;
  reject: (e: unknown) => void;
}

class Kernel implements CanvasHost {
  asked: Asked[] = [];
  scenes: ((v: unknown) => void)[] = [];
  canvasScene(): Promise<unknown> {
    return new Promise((resolve) => this.scenes.push(resolve));
  }
  canvasLoad(): Promise<ArrayBuffer> {
    return Promise.reject(new Error('no drawing'));
  }
  canvasParticles(r: { stamps: readonly string[] }): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) => {
      this.asked.push({ of: 'places', stamps: r.stamps, step: 0, mostBytes: 0, resolve, reject });
    });
  }
  canvasSprites(r: {
    sprites: string;
    step: number;
    mostBytes: number;
    held?: unknown;
  }): Promise<ArrayBuffer> {
    return new Promise((resolve, reject) => {
      this.asked.push({
        of: 'sheet',
        stamps: [r.sprites],
        step: r.step,
        mostBytes: r.mostBytes,
        held: r.held,
        resolve,
        reject,
      });
    });
  }
  take(of: Asked['of']): Asked {
    const i = this.asked.findIndex((a) => a.of === of);
    const [a] = i < 0 ? [] : this.asked.splice(i, 1);
    if (!a) throw new Error(`no request for ${of}`);
    return a;
  }
}

class Device implements ResidentSink {
  places = new Map<string, BlockPlaces>();
  sheets = new Map<string, SpriteSheet>();
  room = true;
  upload = () => undefined;
  drop = () => undefined;
  setPlaces(stamp: string, p: BlockPlaces | null) {
    if (p) this.places.set(stamp, p);
    else this.places.delete(stamp);
  }
  setSheet(key: string, s: SpriteSheet | null): boolean {
    if (s) this.sheets.set(key, s);
    else this.sheets.delete(key);
    return this.room;
  }
}

function rig() {
  const [kernel, device, clock] = [new Kernel(), new Device(), { t: 0, now: () => clock.t }];
  const failures: string[] = [];
  let stale = 0;
  const store = new ParticleStore(
    'cameraView',
    kernel,
    device,
    clock.now,
    (what) => failures.push(what),
    () => stale++,
  );
  const settle = async (at = 1) => {
    await new Promise((r) => setTimeout(r, 0));
    return store.frame(at, 1000);
  };
  /** Shows a scene with all it asks for, its places of 4 output pixels a unit in the middle. */
  const whole = async (s: Scene) => {
    store.want(s, 5n);
    store.show(s, 5n);
    for (let a = kernel.asked.shift(); a; a = kernel.asked.shift()) {
      if (a.of === 'places')
        a.resolve(placesOf(Object.fromEntries(a.stamps.map((x) => [x, [[4, 160, 90]]]))));
      else a.resolve(sheetOf(a.stamps[0] ?? '', a.step));
      await settle();
    }
  };
  return { kernel, device, clock, store, failures, settle, whole, stale: () => stale };
}
const drawn = (s: Scene) => particlesOf(s.draws).map((d) => d.drawn?.stamp ?? null);

describe("the particles' store", () => {
  it('asks for the places of a scene at once, and for the pictures at the size the largest place needs', async () => {
    const { kernel, device, store, settle } = rig();
    const s = sceneOf([{ stamp: 1 }, { stamp: 2, block: 'blk_2' }, { stamp: 1 }]);
    store.want(s, 5n);
    expect(kernel.asked.map((a) => a.stamps)).toEqual([[hex(1), hex(2)]]);
    expect(store.ready(s)).toBe(false);
    store.show(s, 5n);
    kernel.take('places').resolve(
      placesOf({
        [hex(1)]: [[2, 10, 10]],
        [hex(2)]: [
          [8, 20, 20],
          [64, 900, 20],
        ],
      }),
    );
    expect(await settle(2)).toBe(true);
    // 8 output pixels, 16 device pixels a unit: 32 texels, the square root of two to the power 10. The place of 64 lies
    // outside the frame.
    const first = kernel.take('sheet');
    expect([first.stamps[0], first.step, first.mostBytes]).toEqual([hex(100), 10, FIRST_BYTES]);
    expect([store.ready(s), store.settled(s)]).toEqual([false, false]);
    first.resolve(sheetOf(hex(100), 10));
    await settle(2);
    expect([store.ready(s), store.settled(s), device.sheets.size, device.places.size]).toEqual([
      true,
      true,
      1,
      2,
    ]);
    expect(kernel.asked).toEqual([]);
  });

  it('has the small pictures first, then the full ones; a soft artwork needs none', async () => {
    const { kernel, store, settle } = rig();
    const s = sceneOf([{ stamp: 1 }, { stamp: 2, sprites: 101, block: 'blk_2' }]);
    store.want(s, 5n);
    store.show(s, 5n);
    kernel.take('places').resolve(placesOf({ [hex(1)]: [[8, 10, 10]], [hex(2)]: [[8, 10, 10]] }));
    await settle();
    // Both lowered to fit the first bytes: 4 texels a unit of 8 pixels, half a texel a pixel.
    kernel.take('sheet').resolve(sheetOf(hex(100), 4));
    kernel.take('sheet').resolve(sheetOf(hex(101), 4, true));
    await settle();
    expect(store.ready(s)).toBe(true);
    expect(store.settled(s)).toBe(false);
    const full = kernel.take('sheet');
    expect([full.stamps[0], full.step, full.mostBytes]).toEqual([hex(100), 8, MAX_SHEET_BYTES]);
    expect(kernel.asked).toEqual([]);
    full.resolve(sheetOf(hex(100), 8));
    await settle();
    expect(store.settled(s)).toBe(true);
  });

  it('says that the pictures are too large only when the kernel can give no finer ones', async () => {
    const { kernel, store, settle } = rig();
    const s = sceneOf([{ stamp: 1 }]);
    store.want(s, 5n);
    store.show(s, 5n);
    kernel.take('places').resolve(placesOf({ [hex(1)]: [[64, 10, 10]] }));
    await settle();
    kernel.take('sheet').resolve(sheetOf(hex(100), 4));
    await settle();
    expect(store.over(s)).toBeNull();
    // 22.6 texels for 64 pixels, a third of one: the bound of the kernel.
    kernel.take('sheet').resolve(sheetOf(hex(100), 9));
    await settle();
    expect(store.over(s)).toBe('sprites');
    expect(kernel.asked).toEqual([]);
    // At half the zoom they serve again, without a request.
    await settle(0.5);
    expect([store.over(s), kernel.asked.length]).toEqual([null, 0]);
  });

  it('goes to a finer step when it must, and to a coarser one only after two and for a large image', async () => {
    const { kernel, settle, whole } = rig();
    const s = sceneOf([{ stamp: 1 }]);
    await whole(s);
    await settle(1.01);
    expect(kernel.take('sheet').step).toBe(stepFor(4.04, 2));
    expect(stepFor(4.04, 2)).toBe(stepFor(4, 2) + 1);
    const large = rig();
    large.store.want(s, 5n);
    large.store.show(s, 5n);
    large.kernel.take('places').resolve(placesOf({ [hex(1)]: [[4, 10, 10]] }));
    await large.settle();
    large.kernel.take('sheet').resolve(sheetOf(hex(100), 6, false, 1024));
    await large.settle(0.8);
    expect(large.kernel.asked).toEqual([]);
    await large.settle(0.5);
    expect(large.kernel.take('sheet').step).toBe(4);
  });

  it('asks once for a scene that has more blocks than a request takes, never: the final renderer draws them', async () => {
    const { kernel, store, settle, whole } = rig();
    const many = sceneOf(
      Array.from({ length: MAX_STAMPS + 1 }, (_, i) => ({ stamp: i + 1, block: `blk_${String(i)}` })),
    );
    store.want(many, 5n);
    expect([kernel.asked.length, store.over(many), store.ready(many)]).toEqual([0, 'places', true]);
    const few = sceneOf([{ stamp: 500 }]);
    await whole(few);
    expect(store.over(few)).toBeNull();
    // The kernel counts the places.
    const full = sceneOf([{ stamp: 501 }]);
    store.want(full, 5n);
    store.show(full, 5n);
    kernel.take('places').reject({ code: 'limit.exceeded', message: 'more places' });
    await settle();
    expect([store.over(full), store.settled(full)]).toEqual(['places', true]);
  });

  it('shows the last frame of the same block, artwork and camera size meanwhile, and of no other', async () => {
    const { device, store, whole } = rig();
    await whole(sceneOf([{ stamp: 1 }]));
    const next = sceneOf([{ stamp: 2 }]);
    const cases: [string, Scene, string | null][] = [
      ['the next frame', next, hex(1)],
      ['another artwork: a type, a variant, a set', sceneOf([{ stamp: 3, sprites: 101 }]), null],
      ['another block', sceneOf([{ stamp: 4, block: 'blk_2' }]), null],
      ['another camera size', sceneOf([{ stamp: 5 }], { size: [640, 360] }), null],
    ];
    for (const [name, s, stands] of cases) {
      store.want(s, 5n);
      store.show(s, 5n);
      expect(drawn(s), name).toEqual([stands]);
      // What was let go of is not shown when the block comes back.
      if (stands === null) expect(device.places.has(hex(1)), name).toBe(false);
      await whole(sceneOf([{ stamp: 1 }]));
    }
  });

  it('shows what arrived for a scene that a newer one has replaced, while the newer one waits', async () => {
    const { kernel, store, settle, whole } = rig();
    await whole(sceneOf([{ stamp: 1 }]));
    store.want(sceneOf([{ stamp: 2 }]), 5n);
    const third = sceneOf([{ stamp: 3 }]);
    store.want(third, 5n);
    // One request at a time; the newest is next.
    expect(kernel.asked.map((a) => a.stamps)).toEqual([[hex(2)]]);
    store.show(third, 5n);
    expect(drawn(third)).toEqual([hex(1)]);
    kernel.take('places').resolve(placesOf({ [hex(2)]: [[4, 10, 10]] }));
    await settle();
    expect(drawn(third)).toEqual([hex(2)]);
    kernel.take('places').resolve(placesOf({ [hex(3)]: [[4, 10, 10]] }));
    await settle();
    expect(drawn(third)).toEqual([null]);
  });

  it('shows nothing for a block that the final renderer refuses, and says why', async () => {
    const { kernel, store, settle, whole } = rig();
    await whole(sceneOf([{ stamp: 1 }]));
    const s = sceneOf([{ stamp: 2 }]);
    store.want(s, 5n);
    store.show(s, 5n);
    kernel.take('places').resolve(placesOf({ [hex(2)]: 'too many lines' }));
    await settle();
    expect([store.notice(), drawn(s), store.ready(s), store.settled(s)]).toEqual([
      'Particles: too many lines',
      [null],
      true,
      true,
    ]);
    await whole(sceneOf([{ stamp: 1 }]));
    expect(store.notice()).toBeNull();
  });

  it('asks for the scene again when the kernel has moved on, but not for a scene that is gone', async () => {
    const { kernel, store, settle, stale, failures } = rig();
    const first = sceneOf([{ stamp: 1 }]);
    store.want(first, 5n);
    store.want(sceneOf([{ stamp: 2 }]), 5n);
    kernel.take('places').reject({ code: 'canvas.stale' });
    await settle();
    expect(stale()).toBe(0);
    kernel.take('places').reject({ code: 'canvas.stale' });
    await settle();
    expect([stale(), kernel.asked.length]).toEqual([1, 0]);
    // The same answer once more: asked again, once.
    store.want(sceneOf([{ stamp: 2 }]), 5n);
    expect(kernel.asked.length).toBe(1);
    expect(failures).toEqual([]);
  });

  it('gives up an image the device has no room for, until a much smaller one serves', async () => {
    const { kernel, device, store, settle } = rig();
    const s = sceneOf([{ stamp: 1 }]);
    store.want(s, 5n);
    store.show(s, 5n);
    kernel.take('places').resolve(placesOf({ [hex(1)]: [[8, 10, 10]] }));
    await settle();
    device.room = false;
    kernel.take('sheet').resolve(sheetOf(hex(100), 8));
    await settle();
    await settle();
    expect([store.over(s), device.sheets.size, kernel.asked.length]).toEqual(['sprites', 0, 0]);
    device.room = true;
    await settle(0.5);
    expect([store.over(s), kernel.take('sheet').step]).toEqual([null, 6]);
  });

  it('is back at its starting figure after fifty rounds of types, projects and closing (ruling G-58 condition 10)', async () => {
    const { device, clock, store, settle, whole } = rig();
    const start = sceneOf([{ stamp: 1 }]);
    await whole(start);
    const figure = () => [device.places.size, device.sheets.size, store.shownBytes(), store.inFlight];
    const before = figure();
    for (let i = 0; i < 50; i++) {
      await whole(sceneOf([{ stamp: 1000 + i, sprites: 2000 + i }]));
      await whole(start);
      expect(device.places.size).toBe(1);
      store.trim(store.shownBytes());
      expect(figure()).toEqual(before);
    }
    // The room is the whole bound again (ruling G-67 item 2: what `trim` is given stays the room).
    store.trim(MAX_SCOPE_BYTES);
    // Without a need for their room, pictures that are not shown go by themselves.
    await whole(sceneOf([{ stamp: 9, sprites: 9 }]));
    await whole(start);
    expect(device.sheets.size).toBe(2);
    clock.t += KEEP_MS + 1;
    await settle();
    expect(figure()).toEqual(before);
    for (let i = 0; i < 50; i++) {
      store.want(sceneOf([{ stamp: 1 + i, sprites: 3000 + i }]), 5n);
      store.leave();
      expect(figure()).toEqual([0, 0, 0, 0]);
    }
    // What was asked for before is dropped when it comes.
    await whole(start);
    expect(figure()).toEqual(before);
  });

  it("counts a sheet's cells as the device holds them, in what is shown and in what is let go of (ruling G-63 item 2)", async () => {
    const { device, store, whole } = rig();
    const artworks = Array.from({ length: 20 }, (_, i) => ({
      stamp: 1 + i,
      sprites: 500 + i,
      block: `blk_${String(i)}`,
    }));
    await whole(sceneOf(artworks));
    expect(device.sheets.size).toBe(20);
    // The figure a back end keeps for each sheet: its levels and its cells' texture of four 32-bit channels a texel.
    const one = decodeSheet(sheetOf(hex(500), 0));
    const figure = one.bytes + CELLS_WIDTH * 16;
    expect(figure - one.bytes).toBeGreaterThanOrEqual(32_768);
    expect(store.shownBytes()).toBe(20 * figure);
    expect(sheetBytes(one), "the back ends' figure").toBe(figure);
    // What fits the levels alone does not fit the sheets: the oldest idle ones go.
    await whole(sceneOf([{ stamp: 99, sprites: 600 }]));
    store.trim(21 * one.bytes);
    expect(device.sheets.size).toBeLessThan(21);
    expect(device.sheets.size * figure).toBeLessThanOrEqual(21 * one.bytes);
    expect(device.sheets.has(hex(600))).toBe(true);
  });

  it('lets go of the pictures shown longest ago first', async () => {
    const { device, clock, store, whole } = rig();
    for (const k of [1, 2, 3]) {
      clock.t += 10;
      await whole(sceneOf([{ stamp: k, sprites: k }]));
    }
    const one = store.shownBytes();
    store.trim(2 * one);
    expect([...device.sheets.keys()]).toEqual([hex(2), hex(3)]);
    // No room at all: the shown one goes too, and none is asked for (ruling G-67 item 2).
    store.trim(0);
    expect([...device.sheets.keys()]).toEqual([]);
  });
});

describe('the bound the pictures share with the scopes (design note 7 §4.2; ruling G-67 item 2)', () => {
  /** The reviewer's case: twenty artworks, each a filled drawing of about 2000 units, whose sheet at the step asked
   *  for takes 44.1 MB with its halvings and its cells (882,677,580 bytes for twenty), beside 12,967,920 bytes of
   *  scope targets. */
  const SCOPES = 12_967_920;
  const room = MAX_SCOPE_BYTES - SCOPES;
  /** The step the places ask for at one device pixel a unit of 4 output pixels, and the side there. */
  const [WANTED, SIDE] = [6, 2880];
  const sideAt = (step: number) => 8 * Math.round((SIDE * 2 ** ((step - WANTED) / 2)) / 8);
  const levels = (side: number) => [0, 1, 2, 3].reduce((n, k) => n + (side >> k) ** 2 * 4, 0);
  const artworks = (from: number, to: number) =>
    Array.from({ length: to - from }, (_, i) => ({
      stamp: 1 + from + i,
      sprites: 500 + from + i,
      block: `blk_${String(from + i)}`,
    }));

  /** Shows `s` as a Camera view does, a frame at a time: `trim` with the room the scopes leave, then the answers; the
   *  kernel lowers a sheet a step at a time to the bytes it is asked with, as `sprite_view` does. The figure kept after
   *  every frame. */
  const play = async (r: ReturnType<typeof rig>, s: Scene, device = 1) => {
    r.store.want(s, 5n);
    r.store.show(s, 5n);
    const totals: number[] = [];
    let asked = 0;
    for (let n = 0; n < 200; n++) {
      r.store.trim(room);
      const a = r.kernel.asked.shift();
      if (a?.of === 'places')
        a.resolve(placesOf(Object.fromEntries(a.stamps.map((x) => [x, [[4, 160, 90]] as At[]]))));
      else if (a) {
        asked++;
        let step = a.step;
        while (levels(sideAt(step)) > a.mostBytes && step > -20) step--;
        a.resolve(sheetOf(a.stamps[0] ?? '', step, false, sideAt(step)));
      }
      await r.settle(device);
      let kept = SCOPES;
      for (const sheet of r.device.sheets.values()) kept += sheetBytes(sheet);
      totals.push(kept);
      if (!a && r.kernel.asked.length === 0) break;
    }
    return { most: Math.max(...totals), asked, settled: r.kernel.asked.length === 0 };
  };

  it("keeps twenty artworks' sheets and the scopes within 256 MiB at every frame, and asks no more once settled", async () => {
    expect(levels(SIDE) + CELLS_WIDTH * 16, 'the per-sheet figure of the reviewer').toBeGreaterThan(
      44_000_000,
    );
    const r = rig();
    const all = sceneOf(artworks(0, 20));
    const first = await play(r, all);
    expect(first.settled).toBe(true);
    expect(first.most, 'sheets and scopes at the worst frame').toBeLessThanOrEqual(MAX_SCOPE_BYTES);
    // Each has its part: two steps below the one asked for, one texel a device pixel or more, so the view draws them.
    expect(r.device.sheets.size).toBe(20);
    for (const sheet of r.device.sheets.values()) expect(sheet.step).toBe(WANTED - 2);
    expect(r.store.over(all)).toBeNull();
    // Nothing goes back and forth: more frames ask for nothing and keep the same.
    const again = await play(r, all);
    expect([again.asked, again.most]).toEqual([0, first.most]);
    // Half of them hidden, then all again: their parts change once, and the bound holds throughout.
    const half = await play(r, sceneOf(artworks(0, 10)));
    expect(half.most).toBeLessThanOrEqual(MAX_SCOPE_BYTES);
    for (const k of [0, 1, 2, 3, 4, 5, 6, 7, 8, 9])
      expect(r.device.sheets.get(hex(500 + k))?.step).toBe(WANTED - 1);
    const back = await play(r, all);
    expect([back.settled, back.most <= MAX_SCOPE_BYTES]).toEqual([true, true]);
    expect([...r.device.sheets.values()].map((x) => x.step)).toEqual(Array(20).fill(WANTED - 2));
    expect((await play(r, all)).asked).toBe(0);
  });

  it('a sheet not taken for the room is asked again once its part grows, and the artwork leaves the fallback (ruling G-68 item 1)', async () => {
    const r = rig();
    const small = 40 * 1024 * 1024;
    const all = sceneOf(artworks(0, 20));
    r.store.want(all, 5n);
    r.store.show(all, 5n);
    r.store.trim(small);
    r.kernel
      .take('places')
      .resolve(
        placesOf(Object.fromEntries(artworks(0, 20).map((a) => [hex(a.stamp), [[4, 160, 90]] as At[]]))),
      );
    await r.settle();
    // Twenty parts of 2 MB: the first artwork's answer comes larger than the room (44 MB), the others within their part.
    for (let n = 0; n < 200 && r.kernel.asked.length > 0; n++) {
      const a = r.kernel.take('sheet');
      const sprites = a.stamps[0] ?? '';
      let step = a.step;
      while (sprites !== hex(500) && levels(sideAt(step)) > a.mostBytes && step > -20) step--;
      a.resolve(
        sheetOf(
          sprites,
          sprites === hex(500) ? WANTED : step,
          false,
          sideAt(sprites === hex(500) ? WANTED : step),
        ),
      );
      r.store.trim(small);
      await r.settle();
    }
    expect([r.device.sheets.has(hex(500)), r.store.over(all)]).toEqual([false, 'sprites']);
    // Nineteen go: the one left has the whole room, and its pictures are asked again within it.
    const one = sceneOf(artworks(0, 1));
    r.store.want(one, 5n);
    r.store.show(one, 5n);
    r.store.trim(small);
    await r.settle();
    const again = r.kernel.take('sheet');
    expect(again.stamps).toEqual([hex(500)]);
    let step = again.step;
    while (levels(sideAt(step)) > again.mostBytes) step--;
    again.resolve(sheetOf(hex(500), step, false, sideAt(step)));
    r.store.trim(small);
    await r.settle();
    expect([r.device.sheets.has(hex(500)), r.store.over(one)]).toEqual([true, null]);
  });

  it('where their parts are too coarse to draw, the view falls back for memory and keeps within the bound, steadily', async () => {
    const r = rig();
    const all = sceneOf(artworks(0, 20));
    await play(r, all);
    // At four device pixels an output pixel, a part holds a quarter texel a pixel: below the least of a sharp artwork.
    const zoomed = await play(r, all, 4);
    expect(zoomed.most).toBeLessThanOrEqual(MAX_SCOPE_BYTES);
    expect(r.store.over(all)).toBe('sprites');
    const still = await play(r, all, 4);
    expect([still.asked, still.most, r.store.over(all)]).toEqual([0, zoomed.most, 'sprites']);
  });
});

describe('a block whose frame is far away (design note 7 §3.3; ruling G-58 conditions 1 and 2)', () => {
  const simulated = 'Particles: frame 1 is being simulated';
  const cancelled = 'Particles: frame 1 is not simulated (cancelled)';
  /** The second frame of a block is shown while a job simulates it. */
  const far = async () => {
    const r = rig();
    await r.whole(sceneOf([{ stamp: 1 }]));
    expect(r.store.notice()).toBeNull();
    const s = sceneOf([{ stamp: 2 }]);
    r.store.want(s, 5n);
    expect(r.store.ready(s)).toBe(false);
    const says = async (b: At[] | Text) => {
      const asked = r.kernel.take('places');
      asked.resolve(placesOf(Object.fromEntries(asked.stamps.map((x) => [x, b]))));
      return r.settle();
    };
    expect(await says({ job: 'job-1' })).toBe(false);
    // The scene does not wait for it.
    expect(r.store.ready(s)).toBe(true);
    r.store.show(s, 5n);
    return { ...r, s, says };
  };

  it('shows the last frame and says so, and asks again now and then until it is here', async () => {
    const { clock, kernel, store, s, says, settle } = await far();
    expect([store.notice(), drawn(s)]).toEqual([simulated, [hex(1)]]);
    for (let i = 0; i < 3; i++) {
      clock.t += POLL_MS - 1;
      await settle();
      expect(kernel.asked).toEqual([]);
      clock.t += 1;
      await settle();
      expect(await says({ job: 'job-1' }), 'nothing new to draw').toBe(false);
      expect(store.notice()).toBe(simulated);
    }
    clock.t += POLL_MS;
    await settle();
    expect(await says([[4, 160, 90]])).toBe(true);
    expect([store.notice(), s.draws?.map((d) => d.kind === 'particles' && d.drawn)]).toEqual([
      null,
      [undefined],
    ]);
  });

  it('says that it was cancelled, and asks again only when the view needs something else', async () => {
    const { clock, kernel, store, says, settle } = await far();
    clock.t += POLL_MS;
    await settle();
    await says(null);
    expect(store.notice()).toBe(cancelled);
    clock.t += 100 * POLL_MS;
    await settle();
    expect(kernel.asked).toEqual([]);
    // Another answer with the same block: the kernel is asked, and what it said stands until it says something else.
    store.want(sceneOf([{ stamp: 2 }], { rev: 2 }), 5n);
    store.show(sceneOf([{ stamp: 2 }], { rev: 2 }), 5n);
    expect(store.notice()).toBe(cancelled);
    await says(null);
    expect([store.notice(), kernel.asked.length]).toEqual([cancelled, 0]);
  });

  it('is asked for beside every other block that is missing, so that its job goes on', async () => {
    const { clock, kernel, store, settle } = await far();
    const s = sceneOf([{ stamp: 2 }, { stamp: 3, block: 'blk_2' }]);
    store.want(s, 5n);
    store.show(s, 5n);
    const first = kernel.take('places');
    expect(first.stamps).toEqual([hex(2), hex(3)]);
    first.resolve(placesOf({ [hex(2)]: { job: 'job-1' }, [hex(3)]: null }));
    await settle();
    // A cancelled block goes before one that is on its way.
    expect(store.notice()).toBe(cancelled);
    clock.t += POLL_MS;
    await settle();
    expect(kernel.take('places').stamps).toEqual([hex(2), hex(3)]);
  });

  it.each([
    ['the effect is deleted, hidden, or the effects are off', sceneOf([])],
    ['a frame that is here', sceneOf([{ stamp: 1 }])],
    ['another project', null],
  ])('says nothing any more after %s', async (_, next) => {
    for (const b of [{ job: 'job-1' }, null]) {
      const { clock, kernel, store, settle, says } = await far();
      if (!b) {
        clock.t += POLL_MS;
        await settle();
        await says(b);
      }
      expect(store.notice()).toBe(b ? simulated : cancelled);
      if (next) {
        store.want(next, 5n);
        store.show(next, 5n);
      } else store.leave();
      expect(store.notice()).toBeNull();
      clock.t += 10 * POLL_MS;
      await settle();
      expect(kernel.asked).toEqual([]);
    }
  });

  it('names what else can be missing', async () => {
    const { kernel, store, settle } = rig();
    const s = sceneOf([{ stamp: 1 }]);
    store.want(s, 5n);
    store.show(s, 5n);
    expect(store.notice()).toBe(simulated);
    kernel.take('places').resolve(placesOf({ [hex(1)]: [[4, 160, 90]] }));
    await settle();
    expect(store.notice()).toBe('Particles: their pictures are being drawn');
    kernel.take('sheet').reject('lost');
    await settle();
    expect(store.notice()).toBe('Particles: their pictures could not be loaded');
    const other = sceneOf([{ stamp: 2 }]);
    store.want(other, 5n);
    store.show(other, 5n);
    kernel.take('places').reject('lost');
    await settle();
    expect(store.notice()).toBe('Particles: their pictures could not be loaded');
    const third = sceneOf([{ stamp: 3, sprites: 101 }]);
    store.want(third, 5n);
    store.show(third, 5n);
    kernel.take('places').reject('lost');
    await settle();
    expect(store.notice()).toBe('Particles: frame 1 could not be loaded');
  });
});

describe('the longest way of a sprite', () => {
  const block = (places: At[]): BlockPlaces => {
    const bytes = placesOf({ [hex(1)]: places });
    return { count: places.length, bytes: new Uint8Array(bytes, 64) };
  };
  const cells = new Float32Array([0, 0, 48, 48, 24, 24, 0, 0]);
  it("draws the scene's own drawings in a colour while it is chosen, the newest only, and no built-in set", async () => {
    const { kernel, clock, store, settle } = rig();
    const s = sceneOf([{ stamp: 1 }, { stamp: 2, block: 'blk_2', sprites: 200 }]);
    store.want(s, 5n);
    store.show(s, 5n);
    const at: At = [4, 160, 90];
    kernel.take('places').resolve(placesOf({ [hex(1)]: [at], [hex(2)]: [at] }));
    await settle();
    kernel.take('sheet').resolve(sheetOf(hex(100), 6));
    kernel.take('sheet').resolve(sheetOf(hex(200), 6, false, 48, true));
    await settle();
    expect([kernel.asked.length, store.settled(s)]).toEqual([0, true]);
    const red = (n: number) => new Map<string, PreviewValue>([['col_a', { solid: [n, 0, 0, 255] }]]);
    const held = (rgba: string) => [{ colour: 'col_a', value: { rgba } }];
    store.hold(red(16));
    // Two more while the first is drawn: only the last is asked for.
    store.hold(red(32));
    store.hold(red(48));
    expect(kernel.asked.map((a) => [a.stamps[0], a.step, a.held])).toEqual([
      [hex(200), 6, held('#100000ff')],
    ]);
    expect(store.settled(s)).toBe(false);
    kernel.take('sheet').resolve(sheetOf(hex(200), 6, false, 48, true));
    await settle();
    expect(kernel.asked.map((a) => a.held)).toEqual([held('#300000ff')]);
    kernel.take('sheet').resolve(sheetOf(hex(200), 6, false, 48, true));
    await settle();
    expect([kernel.asked.length, store.settled(s)]).toEqual([0, true]);
    // Let go: what stands stays a moment, for the release has an artwork of its own.
    store.hold(new Map());
    clock.t += LET_GO_MS - 1;
    await settle();
    expect([kernel.asked.length, store.settled(s)]).toEqual([0, false]);
    clock.t += 1;
    await settle();
    expect(kernel.asked.map((a) => [a.stamps[0], a.held])).toEqual([[hex(200), undefined]]);
    kernel.take('sheet').resolve(sheetOf(hex(200), 6, false, 48, true));
    await settle();
    expect([kernel.asked.length, store.settled(s)]).toEqual([0, true]);
  });

  it('counts the places that reach into the frame, and no clear one', () => {
    const b = block([
      [2, 10, 10],
      [4, -50, 10],
      [8, -500, 10],
      [16, 10, 10, 0, 0],
    ]);
    // Without the pictures: the origins in the frame. With them, 34 texels of 2 a unit: 68 pixels for the second.
    expect(longestOf(b, [320, 180], null)).toBe(2);
    expect(longestOf(b, [320, 180], { cells, scale: 2 })).toBe(4);
    expect(longestOf(block([[8, -500, 10]]), [320, 180], null)).toBe(8);
    expect(longestOf(block([[8, -500, 10]]), [320, 180], { cells, scale: 2 })).toBe(0);
  });
});

describe('a scene with particles in the model', () => {
  const run = () => {
    const [kernel, device, clock] = [new Kernel(), new Device(), { t: 0, now: () => clock.t }];
    const model = new CanvasModel('cameraView', kernel, device, clock);
    model.setGeneration(5);
    const tick = async (ms = 1) => {
      clock.t += ms;
      await new Promise((r) => setTimeout(r, 0));
      model.frame();
    };
    const scene = async (...a: Parameters<typeof answer>) => {
      const next = kernel.scenes.shift();
      if (!next) throw new Error('no scene asked for');
      next(answer(...a));
      await tick();
    };
    const stamps = () => particlesOf(model.scene?.draws).map((d) => d.stamp);
    const give = async (at: At = [4, 160, 90]) => {
      const p = kernel.take('places');
      p.resolve(placesOf(Object.fromEntries(p.stamps.map((s) => [s, [at]]))));
      await tick();
    };
    const first = async () => {
      model.frame();
      await scene([{ stamp: 1 }]);
      await give();
      const s = kernel.take('sheet');
      s.resolve(sheetOf(hex(100), s.step));
      await tick();
    };
    return { kernel, device, clock, model, tick, scene, stamps, give, first };
  };

  it('keeps the frame it has until the scene and its particles are both here', async () => {
    const { model, scene, stamps, give, first } = run();
    await first();
    expect(stamps()).toEqual([hex(1)]);
    const { version } = model;
    expect(model.settledVersion).toBe(version);
    model.markDirty();
    await scene([{ stamp: 2 }], { rev: 2 });
    expect([stamps(), model.version, model.settledDocumentRev]).toEqual([[hex(1)], version, 1n]);
    await give();
    expect([stamps(), model.settledDocumentRev]).toEqual([[hex(2)], 2n]);
    expect(particlesOf(model.scene?.draws)[0]?.drawn).toBeUndefined();
  });

  it('shows the new scene after the wait, with the last places; they follow', async () => {
    const { model, tick, scene, stamps, give, first } = run();
    await first();
    model.markDirty();
    await scene([{ stamp: 2 }], { rev: 2 });
    await tick(PLACES_WAIT_MS - 2);
    expect(stamps()).toEqual([hex(1)]);
    await tick(2);
    expect(stamps()).toEqual([hex(2)]);
    expect(particlesOf(model.scene?.draws)[0]?.drawn?.stamp).toBe(hex(1));
    expect(model.settledDocumentRev).toBe(1n);
    const { version } = model;
    await give();
    expect(model.version).toBeGreaterThan(version);
    expect(particlesOf(model.scene?.draws)[0]?.drawn).toBeUndefined();
    expect(model.settledDocumentRev).toBe(2n);
  });

  it('asks for the next scene while one waits, takes the newest, and counts the wait from the first', async () => {
    const { kernel, model, tick, scene, stamps, first } = run();
    await first();
    model.markDirty();
    await scene([{ stamp: 2 }], { rev: 2 });
    for (let i = 3; i < 8; i++) {
      model.markDirty();
      expect(kernel.scenes.length).toBe(1);
      await scene([{ stamp: i }], { rev: i });
      expect(stamps()).toEqual([hex(1)]);
    }
    await tick(PLACES_WAIT_MS);
    // A view that plays shows its newest scene, never none.
    expect(stamps()).toEqual([hex(7)]);
  });

  it('shows an edit that moves no particle at once (ruling G-58 condition 3)', async () => {
    const { kernel, model, scene, first } = run();
    await first();
    model.markDirty();
    await scene([{ stamp: 1 }], { rev: 2 });
    expect([model.scene?.documentRev, model.settledDocumentRev, kernel.asked.length]).toEqual([2n, 2n, 0]);
  });

  it('holds nothing of a project it has left, also while its scene waits', async () => {
    const { kernel, device, model, tick, scene, stamps, first } = run();
    await first();
    model.markDirty();
    await scene([{ stamp: 2 }], { rev: 2 });
    const late = kernel.take('places');
    model.markDirty();
    await scene([], { rev: 1, opening: 4 });
    expect([model.scene?.opening, stamps(), device.places.size, device.sheets.size]).toEqual([4n, [], 0, 0]);
    late.resolve(placesOf({ [hex(2)]: [[4, 10, 10]] }));
    await tick();
    expect([device.places.size, model.particles?.inFlight]).toEqual([0, 0]);
    model.markDirty();
    expect(kernel.scenes.length).toBe(1);
  });
});

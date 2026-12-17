// @vitest-environment node
// What both back ends are told of a particle block's draw (docs/canvas-format.md §25.7; M7 C7.3b, design note 7 §3.2, §4):
// how a held drag and a shadow's handle move its places, the uniforms, and where the block is drawn in the tree.
import { describe, expect, it } from 'vitest';

import { apply, compose, type Affine } from './geometry';
import { drawFrame, type LayerOps } from './layers';
import { CELLS_WIDTH, heldMove, packCells, packParticles, packSky, PARTICLE_FLOATS } from './particleDraw';
import type { Scene } from './scene';
import { copyMap, type DrawCopy, type ParticlesDraw, type SceneDraw } from './sceneDraws';

const none = new Map<string, Affine>();
const draw = (more: Partial<ParticlesDraw> = {}): ParticlesDraw => ({
  kind: 'particles',
  effectId: 'el_e',
  blockId: 'blk_1',
  stamp: '0000000000000001',
  sprites: '0000000000000002',
  opacity: 1,
  background: null,
  copy: [],
  through: null,
  colour: null,
  ...more,
});
const near = (a: readonly number[], b: readonly number[]) => {
  expect(a.length).toBe(b.length);
  a.forEach((v, i) => {
    expect(v).toBeCloseTo(b[i] ?? NaN, 4);
  });
};
const view: Affine = [2, 0, 0, 2, 30, 40];
const turn = (by: number, at: [number, number]): Affine => {
  const [c, s] = [Math.cos(by), Math.sin(by)];
  return [c, s, -s, c, at[0] - c * at[0] + s * at[1], at[1] - s * at[0] - c * at[1]];
};
const drag = (transform: Affine, ...elements: string[]) => ({
  cameraToView: view,
  preview: { transform, elements: new Set(elements) },
});

describe('a held move', () => {
  it('moves the places of its element by the drag in output pixels, and those of no other', () => {
    near(heldMove(draw(), none, drag([1, 0, 0, 1, 10, -6], 'el_e')) ?? [], [1, 0, 0, 1, 5, -3]);
    expect(heldMove(draw(), none, drag([1, 0, 0, 1, 10, -6], 'el_other'))).toBeNull();
    expect(heldMove(draw(), none, { cameraToView: view, preview: null })).toBeNull();
    // A turn about a point of the view is the same turn about that point of the frame.
    const m = heldMove(draw(), none, drag(turn(0.5, [130, 140]), 'el_e')) ?? [1, 0, 0, 1, 0, 0];
    near(m, turn(0.5, [50, 50]));
  });

  it('goes through the shadows around a copy as they are now, and follows a held shadow alone', () => {
    const copy: DrawCopy[] = [
      { effectId: 'el_in', plane: [50, 0, 0, -50, 160, 90] },
      { effectId: 'el_out', plane: [40, 5, -5, -40, 150, 80] },
    ];
    const was = new Map<string, Affine>([
      ['el_in', [1, 0, 0, 1, 2, 1]],
      ['el_out', [1, 0, 0.5, 0.5, 0, 0]],
    ]);
    const now = new Map(was).set('el_in', [1.5, 0.2, 0, 1, -3, 0]);
    const d = draw({ copy, through: copyMap(copy, was) });
    expect(heldMove(d, was, { cameraToView: view, preview: null })).toBeNull();
    const moved = drag(turn(0.3, [60, 10]), 'el_e');
    const own = heldMove(draw(), none, moved);
    const [before, after] = [copyMap(copy, was), copyMap(copy, now)];
    const [held, both] = [heldMove(d, now, { cameraToView: view, preview: null }), heldMove(d, now, moved)];
    if (!own || !before || !after || !held || !both) throw new Error('no map');
    for (const [x, y] of [
      [0, 0],
      [320, 10],
      [77, 180],
    ] as const) {
      // The kernel sent the place as the shadows were; a release will send it as they are.
      const [p, q] = [apply(before, x, y), apply(own, x, y)];
      near(apply(held, p[0], p[1]), apply(after, x, y));
      near(apply(both, p[0], p[1]), apply(after, q[0], q[1]));
    }
  });

  it('takes the shadows that the places shown meanwhile have gone through', () => {
    const copy: DrawCopy[] = [{ effectId: 'el_in', plane: [50, 0, 0, -50, 160, 90] }];
    const now = new Map<string, Affine>([['el_in', [1, 0, 0, 1, 4, 0]]]);
    const before = copyMap(copy, new Map<string, Affine>([['el_in', [1, 0, 0, 1, 1, 0]]]));
    const d = draw({ copy, through: copyMap(copy, now) });
    expect(heldMove(d, now, { cameraToView: view, preview: null })).toBeNull();
    d.drawn = { stamp: 'a', sprites: d.sprites, through: before };
    near(heldMove(d, now, { cameraToView: view, preview: null }) ?? [], [1, 0, 0, 1, 150, 0]);
  });
});

describe('the uniforms', () => {
  const of = {
    toDevice: [2, 0, 0, 2, 10, 20] as Affine,
    camera: [320, 180] as [number, number],
    region: null,
    size: [660, 400] as [number, number],
  };
  it('carry a place by its own depth: the shift times `nearer`, the rest about the middle of the frame', () => {
    const u = new Float32Array(PARTICLE_FLOATS);
    const move = compose([1, 0, 0, 1, 12, -7], turn(0.4, [10, 20]));
    packParticles(u, draw(), move, of, { scale: 4, width: 64, height: 32, levels: 4 });
    const at = (p: [number, number], nearer: number) => {
      const [cx, cy] = [u[6] ?? 0, u[7] ?? 0];
      const [x, y] = [p[0] - cx, p[1] - cy];
      return [
        (u[0] ?? 0) * x + (u[2] ?? 0) * y + cx + nearer * (u[4] ?? 0),
        (u[1] ?? 0) * x + (u[3] ?? 0) * y + cy + nearer * (u[5] ?? 0),
      ];
    };
    // At the depth of the effect's origin it is the drag itself.
    const p = apply(move, 33, 44);
    expect(at([33, 44], 1)[0]).toBeCloseTo(p[0], 3);
    expect(at([33, 44], 1)[1]).toBeCloseTo(p[1], 3);
    const c = apply(move, 160, 90);
    expect(at([160, 90], 3)[0]).toBeCloseTo(160 + 3 * (c[0] - 160), 3);
    near([...u.slice(8, 16)], [2, 0, 0, 2, 10, 20, 660, 400]);
    expect([...u.slice(24, 29)]).toEqual([4, 3, 64, 32, 0]);
  });

  it("move by a scope's margin, and say when a colour applies", () => {
    const u = new Float32Array(PARTICLE_FLOATS);
    const d = draw({ colour: { mult: [1, 0.5, 1, 0.25], add: [0, 51, 0, 0] } });
    const region = { margin: [8, 6], capacity: [676, 412], size: [676, 412] } as never;
    packParticles(u, d, null, { ...of, region }, { scale: 1, width: 8, height: 8, levels: 4 });
    expect([u[12], u[13], u[28]]).toEqual([18, 26, 1]);
    near([...u.slice(16, 24)], [1, 0.5, 1, 0.25, 0, 0.2, 0, 0]);
  });

  it('give the sky its frame and its two colours, only to a block that has one', () => {
    const u = new Float32Array(PARTICLE_FLOATS);
    expect(packSky(u, draw(), of)).toBe(false);
    const d = draw({
      background: [
        [255, 0, 0, 255],
        [0, 0, 255, 51],
      ],
    });
    expect(packSky(u, d, { ...of, toDevice: [0, 0, 0, 0, 0, 0] })).toBe(false);
    expect(packSky(u, d, of)).toBe(true);
    near([...u.slice(0, 10)], [0.5, 0, 0, 0.5, -5, -10, 320, 180, 320, 400]);
    near([...u.slice(12, 16)], [1, 0, 0, 1]);
    near([...u.slice(32, 36)], [0, 0, 1, 0.2]);
  });

  it('lay the cells of many sprites on more than one row', () => {
    const cells = new Float32Array((CELLS_WIDTH / 2 + 1) * 8).map((_, i) => i);
    const of = packCells(cells);
    expect([of.height, of.data.length]).toEqual([2, CELLS_WIDTH * 2 * 4]);
    expect(of.data[CELLS_WIDTH * 4]).toBe(CELLS_WIDTH * 4);
    expect(packCells(new Float32Array(0)).height).toBe(1);
  });
});

describe('a block in the tree', () => {
  it('is drawn where it stands, in a mask as a shape of it, with the shadows as they are held', () => {
    const [a, b, c] = [draw({ blockId: 'a' }), draw({ blockId: 'b' }), draw({ blockId: 'c' })];
    const draws: SceneDraw[] = [
      a,
      {
        kind: 'shadowPass',
        effectId: 'el_s',
        matrix: [1, 0, 0, 1, 5, 0],
        rgb: [0, 0, 0],
        opacity: 1,
        draws: [c],
      },
      { kind: 'clip', effectId: 'el_k', inverted: false, mask: [b], draws: [a] },
    ];
    const calls: string[] = [];
    const ops = new Proxy({} as LayerOps, {
      get: (_, name) =>
        name === 'particles'
          ? (d: ParticlesDraw, m: ReadonlyMap<string, Affine>, mask: boolean) =>
              calls.push(`${d.blockId}${mask ? ' in a mask' : ''} ${String(m.get('el_s')?.[4])}`)
          : () => undefined,
    });
    const scene = {
      background: [0, 0, 0, 255],
      grid: { visible: false, type: 'normal', overlay: false },
      entries: [],
      draws,
      staging: null,
      viewType: 'camera',
    } as unknown as Scene;
    drawFrame(scene, ops, () => true, true);
    expect(calls).toEqual(['a undefined', 'c 5', 'b in a mask 5', 'a 5']);
  });
});

// @vitest-environment node
// The scopes' plan (M7 C7.2b, design note M7-design-effects-window.md §7.3): the kernels are the final renderer's, a
// halved or split blur stays within a level of the whole one, and the images are opened, used and given back in order.
import { describe, expect, it } from 'vitest';

import { IDENTITY, type Affine } from './geometry';
import type { SceneDraw, ScopeDraw } from './sceneDraws';
import {
  blurPlan,
  boxOf,
  keepImages,
  MAX_READS,
  MAX_SCOPE_BYTES,
  planScopes,
  ScopeStack,
  type BlurPlan,
  type Region,
  type ScopeDevice,
  type ScopesPlan,
} from './scopes';

const entry = (n: number): SceneDraw => ({ kind: 'entry', entry: n, copy: [], colour: null });
const none = { mult: [1, 1, 1, 1], add: [0, 0, 0, 0] } as const;
const flatten = (...draws: SceneDraw[]): ScopeDraw => ({
  kind: 'flatten',
  effectId: 'f',
  colour: { mult: [...none.mult], add: [...none.add] },
  draws,
});
const blur = (radius: number, angle: number | null, ...draws: SceneDraw[]): ScopeDraw => ({
  kind: 'blur',
  effectId: 'b',
  radius,
  angle,
  draws,
});
const clip = (mask: SceneDraw[], draws: SceneDraw[]): ScopeDraw => ({
  kind: 'clip',
  effectId: 'c',
  inverted: false,
  mask,
  draws,
});

/** A row of an image read between its pixels, as the GPU reads it; outside it is clear. */
const at = (row: readonly number[], x: number): number => {
  const i = Math.floor(x - 0.5);
  const f = x - 0.5 - i;
  return (row[i] ?? 0) * (1 - f) + (row[i + 1] ?? 0) * f;
};
const taps = (row: readonly number[], x: number, reach: number, end: number, step: number): number => {
  let sum = at(row, x);
  let weight = 1;
  for (let i = 1; i <= reach; i += 1) {
    const w = i === reach ? end : 1;
    sum += w * (at(row, x + i * step) + at(row, x - i * step));
    weight += 2 * w;
  }
  return sum / weight;
};

/** A plan's passes along x over one row. */
function run(plan: BlurPlan, row: readonly number[]): number[] {
  let now = [...row];
  for (const p of plan.passes) {
    if (p.kind === 'reduce') now = Array.from({ length: now.length / 2 }, (_, i) => at(now, 2 * i + 1));
    else if (p.kind === 'line') now = now.map((_, i) => taps(now, i + 0.5, p.reach, p.end, p.dx));
    else if (p.axis === 0) now = now.map((_, i) => taps(now, i + 0.5, p.core + 1, p.end, 1));
  }
  const n = 2 ** plan.halvings;
  return row.map((_, i) => at(now, (i + 0.5) / n));
}
const worst = (a: readonly number[], b: readonly number[], from: number, to: number): number =>
  Math.max(...a.slice(from, to).map((v, i) => Math.abs(v - (b[from + i] ?? 0))));

describe('the blur of the views', () => {
  it("has the final renderer's boxes", () => {
    // `Kernel::boxes` at these radii (crates/render/src/scope.rs): whole pixels on each side, the next one's weight.
    // The kernel's own side of this table: `c72b_tree::the_views_boxes_are_the_renderers`.
    const of = (r: number) => {
      const { core, end } = boxOf(r);
      return [core, Math.round(end * 256)];
    };
    expect([0.1, 1, 2, 8, 30, 100].map(of)).toEqual([
      [0, 0],
      [0, 5],
      [0, 22],
      [2, 36],
      [9, 122],
      [32, 213],
    ]);
  });

  it('reads no more than a pass may, at every radius', () => {
    for (let r = 0; r <= 1600; r += 3.7) {
      for (const p of blurPlan(r, null, IDENTITY).passes)
        if (p.kind === 'box') expect(p.core + 3).toBeLessThanOrEqual(MAX_READS);
      for (const p of blurPlan(r, 0, IDENTITY).passes)
        if (p.kind === 'line') expect(p.reach).toBeLessThanOrEqual(MAX_READS);
    }
  });

  it('an edge through a halved kernel is within a level of the whole one', () => {
    const row = Array.from({ length: 4096 }, (_, i) => (i >= 2048 && i < 2300 ? 255 : 0));
    for (const r of [190, 240, 400, 700]) {
      const plan = blurPlan(r, null, IDENTITY);
      expect(plan.halvings).toBeGreaterThan(0);
      const { core, end } = boxOf(r);
      let whole: number[] = [...row];
      for (let i = 0; i < 3; i += 1) whole = whole.map((_, x) => taps(whole, x + 0.5, core + 1, end, 1));
      expect(worst(run(plan, row), whole, 1024, 3072)).toBeLessThan(1);
    }
  });

  it('a long line in two passes is within two levels of the whole one', () => {
    const row = Array.from({ length: 2048 }, (_, i) => (i >= 1024 && i < 1100 ? 255 : 0));
    for (const length of [63, 100, 180, 400]) {
      const half = (length - 1) / 2;
      const whole = row.map((_, x) => taps(row, x + 0.5, Math.floor(half) + 1, half - Math.floor(half), 1));
      const plan = blurPlan(length, 0, IDENTITY);
      expect(plan.passes).toHaveLength(2);
      expect(worst(run(plan, row), whole, 512, 1536)).toBeLessThan(2);
    }
  });

  it("takes its size and direction through the view's mapping", () => {
    // Twice as large, turned a quarter: output right is view down.
    const turned: Affine = [0, 2, -2, 0, 5, 5];
    expect(blurPlan(8, null, turned)).toEqual(blurPlan(16, null, IDENTITY));
    const line = blurPlan(8, 0, turned).passes[0];
    if (line?.kind !== 'line') throw new Error('not a line');
    expect([line.dx, line.dy]).toEqual([0, 1]);
    // Up in the output is up in an unturned view.
    const up = blurPlan(8, 90, IDENTITY).passes[0];
    expect(up?.kind === 'line' ? Math.round(up.dy) : 0).toBe(-1);
    expect(blurPlan(1, 30, IDENTITY).passes).toEqual([]);
    expect(blurPlan(0, null, IDENTITY).passes).toEqual([]);
  });
});

describe('the images of the scopes', () => {
  const W = 640;
  const H = 360;
  it('counts the images held at once, and grows a blur by its reach', () => {
    const inner = blur(30, null, entry(0));
    const outer = blur(9, 0, inner);
    const draws = [clip([flatten(entry(1))], [outer]), flatten(entry(2))];
    const plan = planScopes(draws, IDENTITY, W, H, 8);
    // The clip's mask and content, the two blurs, and the inner one's second image.
    expect(plan.images).toBe(5);
    const reach = plan.of.get(inner)?.blur?.reach[0] ?? 0;
    const line = plan.of.get(outer)?.blur?.reach ?? [0, 0];
    expect(reach).toBe(30);
    expect(plan.of.get(outer)?.region).toEqual({ margin: line, w: W + 2 * line[0], h: H + 2 * line[1] });
    expect(plan.of.get(inner)?.region.margin).toEqual([line[0] + reach, line[1] + reach]);
    const [w, h] = plan.capacity;
    expect([w % 64, h % 64]).toEqual([0, 0]);
    expect(plan.bytes).toBe(5 * w * h * 4 + (w * h - W * H) * 8);
    expect(planScopes([entry(0)], IDENTITY, W, H, 8)).toMatchObject({
      images: 0,
      capacity: [W, H],
      bytes: 0,
    });
  });

  it('keeps the images that are there while they serve, so a slider does not make new ones at every move', () => {
    const at = (radius: number) => planScopes([blur(radius, null, entry(0))], IDENTITY, 1920, 1080, 20);
    const [small, large] = [at(5), at(100)];
    const keep = (plan: ScopesPlan, held: [number, number], most = MAX_SCOPE_BYTES) =>
      keepImages(plan, held, 1920, 1080, 20, most);
    expect(small.capacity).not.toEqual(large.capacity);
    // The regions and the passes stay the radius's own; the images are the ones that are there.
    expect(keep(small, large.capacity)).toEqual({ ...small, capacity: large.capacity, bytes: large.bytes });
    // Too small on one side, over twice the pixels, over the bound, or none there: the plan's own.
    const [w, h] = small.capacity;
    expect(keep(large, [large.capacity[0], h])).toBe(large);
    expect(keep(small, [w * 2, h]).capacity).toEqual([w * 2, h]);
    expect(keep(small, [w * 2 + 64, h])).toBe(small);
    expect(keep(small, large.capacity, large.bytes)).toBe(small);
    expect(keep(small, [0, 0])).toBe(small);
    // A picture without a scope has no images to keep.
    const empty = planScopes([entry(0)], IDENTITY, 1920, 1080, 20);
    expect(keep(empty, large.capacity)).toBe(empty);
  });

  it('opens, blurs, draws over and gives back, the mask with its content', () => {
    const log: string[] = [];
    let n = 0;
    const held = new Set<number>();
    const device: ScopeDevice<number> = {
      take: () => {
        n += 1;
        held.add(n);
        log.push(`take ${String(n)}`);
        return n;
      },
      give: (i) => {
        held.delete(i);
        log.push(`give ${String(i)}`);
      },
      target: (i, r: Region | null) => log.push(`to ${String(i)} ${String(r?.margin[0] ?? 0)}`),
      blur: (i) => {
        log.push(`blur ${String(i)}`);
        return i;
      },
      over: (i, op, shift) => log.push(`${op.kind} ${String(i)} +${String(shift[0])}`),
    };
    const inner = blur(30, null, entry(0));
    const outer = clip([entry(1)], [inner]);
    const stack = new ScopeStack(device, planScopes([outer], IDENTITY, W, H, 8));
    stack.begin(outer);
    stack.end(outer, 'mask');
    stack.begin(outer);
    stack.begin(inner);
    expect(stack.region()?.margin).toEqual([30, 30]);
    stack.end(inner, 'content');
    stack.end(outer, 'content');
    expect(log).toEqual([
      'take 1',
      'to 1 0',
      'take 2',
      'to 2 0',
      'take 3',
      'to 3 30',
      'blur 3',
      'to 2 0',
      'plain 3 +30',
      'give 3',
      'to null 0',
      'clip 2 +0',
      'give 2',
      'give 1',
    ]);
    expect(held.size).toBe(0);
  });
});

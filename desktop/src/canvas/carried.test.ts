// @vitest-environment node
// What a held move of a peg carries (docs/canvas-format.md §25.8; ruling G-58 condition 4), on the kernel's own answer: a
// mirrored peg with three drawings and a swarm below it. The kernel's `c73b_carried` proves the rule against a release.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { carriedCopy, carriedIn, heldWay, inCamera, type HeldPreview } from './carried';
import { apply, compose, type Affine } from './geometry';
import { drawFrame, entryToView, type Drawn, type LayerOps } from './layers';
import { heldMove } from './particleDraw';
import { parseSceneAnswer, type Scene } from './scene';
import { copyMap, type DrawCopy, type ParticlesDraw, type SceneDraw } from './sceneDraws';
import { sceneDragPreview, type ScenePressState } from './sceneDragPreview';

const answer = (): Scene =>
  parseSceneAnswer(
    JSON.parse(
      readFileSync(new URL('./testdata/scene/valid/camera-1.12-carried.json', import.meta.url), 'utf8'),
    ),
  ).scene;

const near = (a: readonly number[], b: readonly number[]) => {
  expect(a.length).toBe(b.length);
  a.forEach((v, i) => {
    expect(v).toBeCloseTo(b[i] ?? NaN, 6);
  });
};
const some = <T>(v: T | null | undefined): T => {
  if (v === null || v === undefined) throw new Error('absent');
  return v;
};

const scene = answer();
const peg = some(scene.staging?.carried?.[0]);
const toView = some(scene.camera).cameraToView;
const middle = apply(toView, some(scene.camera).size[0] / 2, some(scene.camera).size[1] / 2);
const level = some(peg.elements.find((e) => Math.abs(e.nearer - 1) < 1e-9)).elementId;
const far = some(peg.elements.find((e) => e.nearer < 0.9)).elementId;
const held = (transform: Affine, node: string | null = null): HeldPreview => ({
  transform,
  elements: new Set([peg.nodeId]),
  carried: carriedIn(scene, node),
});

describe('what a held move carries', () => {
  it('goes each by its own way: the shift times `nearer`, the rest about the middle of the frame', () => {
    const shift = held([1, 0, 0, 1, 30, -18]);
    near(some(heldWay(shift, level)), [1, 0, 0, 1, 30, -18]);
    const { nearer } = some(peg.elements.find((e) => e.elementId === far));
    near(some(heldWay(shift, far)), [1, 0, 0, 1, 30 * nearer, -18 * nearer]);
    // A scale about the peg's pivot: the middle of the frame goes `nearer` times as far as it does at the peg's depth.
    const scale: Affine = [1.5, 0, 0, 0.5, peg.pivot[0] * -0.5, peg.pivot[1] * 0.5];
    const [m, w] = [apply(scale, ...middle), some(heldWay(held(scale), far))];
    near(
      apply(w, ...middle),
      [0, 1].map((i) => some(middle[i]) + nearer * (some(m[i]) - some(middle[i]))),
    );
    near(w.slice(0, 4), scale.slice(0, 4));
    // Nothing else moves, and no element without one.
    expect(heldWay(shift, 'el_other')).toBeNull();
    expect(heldWay(shift, undefined)).toBeNull();
    expect(heldWay(null, far)).toBeNull();
  });

  it('moves the drawings under the peg, as the selection', () => {
    const e = some(scene.entries.find((x) => x.elementId === far && !x.outline));
    const shift = held([1, 0, 0, 1, 30, -18]);
    const [was, now] = [entryToView(e, toView, toView), entryToView(e, toView, toView, shift)];
    near(now, compose(some(heldWay(shift, far)), was));
    expect(now).not.toEqual(was);
  });

  it('is of one peg when an arm of it is dragged, and of none that is not there', () => {
    expect(carriedIn(scene, peg.nodeId)?.nearer.size).toBe(4);
    expect(carriedIn(scene, 'el_other')).toBeNull();
    expect(carriedIn(scene, null)?.nearer.size).toBe(4);
    expect(carriedIn(null, null)).toBeNull();
    // One map an answer: a drag asks with every frame.
    expect(carriedIn(scene, null)?.nearer).toBe(carriedIn(scene, null)?.nearer);
  });
});

describe('a shadow that is carried', () => {
  const inner = some(peg.elements.find((e) => e.nearer > 1.1)).elementId;
  const copy: DrawCopy[] = [
    { effectId: inner, plane: [50, 3, 4, -50, 160, 90] },
    { effectId: 'el_outside', plane: [40, 5, -5, -40, 150, 80] },
  ];
  const matrices = new Map<string, Affine>([
    [inner, [1, 0, 0.5, 0.5, 2, 1]],
    ['el_outside', [1.2, 0, 0, 1, -1, 0.5]],
  ]);
  const points: [number, number][] = [
    [0, 0],
    [320, 10],
    [77, 180],
  ];
  const turn: Affine = [0.8, 0.6, -0.6, 0.8, 40, -25];
  const alone = (i: number) => some(copyMap([some(copy[i])], matrices));
  /** The release: the element by its way, the carried shadow's map made in the space that moved, then the outer one's. */
  const released = (p: readonly [number, number]) => {
    const w = some(inCamera(heldWay(held(turn), far), toView));
    return apply(alone(1), ...apply(w, ...apply(alone(0), ...p)));
  };

  it('takes its map with it, and one outside does not', () => {
    const way = some(inCamera(heldWay(held(turn), far), toView));
    near(carriedCopy(held(turn), 'el_outside', way, alone(1)), alone(1));
    const e = some(scene.entries.find((x) => x.elementId === far && !x.outline));
    const draws: SceneDraw[] = [{ kind: 'entry', entry: scene.entries.indexOf(e), colour: null, copy }];
    const pass = (effectId: string, inside: SceneDraw[]): SceneDraw => ({
      kind: 'shadowPass',
      effectId,
      matrix: [...some(matrices.get(effectId))],
      rgb: [0, 0, 0],
      opacity: 1,
      draws: inside,
    });
    const shown = { ...scene, draws: [pass('el_outside', [pass(inner, draws)])] };
    const seen: Drawn[] = [];
    const nothing = () => undefined;
    const ops: LayerOps = {
      background: nothing,
      grid: nothing,
      drawing: (_, how) => how && seen.push(how),
      particles: nothing,
      begin: nothing,
      end: nothing,
      picture: nothing,
      endStatic: nothing,
      overlay: nothing,
    };
    drawFrame(shown, ops, () => true, true, 'tree', null, { cameraToView: toView, preview: held(turn) });
    const how = some(seen[0]);
    for (const p of points)
      // The entry is drawn by its own way, then through the copy.
      near(apply(some(how.copy), ...apply(way, ...p)), released(p));
  });

  it('and so the places of a swarm, which came through both', () => {
    const d: ParticlesDraw = {
      kind: 'particles',
      effectId: far,
      blockId: 'b',
      stamp: '0'.repeat(16),
      sprites: '0'.repeat(16),
      opacity: 1,
      background: null,
      copy,
      through: copyMap(copy, matrices),
      colour: null,
    };
    const m = some(heldMove(d, matrices, { cameraToView: toView, preview: held(turn) }));
    for (const p of points) near(apply(m, ...apply(some(d.through), ...p)), released(p));
  });
});

describe('the drag of a peg', () => {
  const f = some(scene.staging?.furniture);
  const press = (p: [number, number]): ScenePressState => ({
    p,
    constrain: false,
    alternate: false,
    tempSelect: false,
  });
  const inside: [number, number] = [(f.box[0] + f.box[2]) / 2 + 5, (f.box[1] + f.box[3]) / 2 + 5];

  it('has a preview though no drawing is selected: a move from inside the box, a scale about the peg’s pivot', () => {
    expect(scene.overlays?.selectionUnion).toBeNull();
    const to: [number, number] = [inside[0] + 30, inside[1] - 18];
    const moved = sceneDragPreview(scene, null, 'scene:select', 'select', press(inside), to);
    expect(moved).toEqual({ affine: [1, 0, 0, 1, 30, -18], elements: null });
    const corner: [number, number] = [f.box[2], f.box[3]];
    const out: [number, number] = [corner[0] + 60, corner[1] + 40];
    const s = some(sceneDragPreview(scene, null, 'scene:select', 'select', press(corner), out).affine);
    expect(s[0]).toBeGreaterThan(1);
    near(apply(s, ...peg.pivot), peg.pivot);
    // Without what it carries there is nothing to show.
    const none = { ...scene, staging: { ...some(scene.staging), carried: [] } };
    expect(sceneDragPreview(none, null, 'scene:select', 'select', press(inside), to).affine).toBeNull();
  });

  it('names the peg of an arm, whose children go along', () => {
    const arm = { pegId: peg.nodeId, from: [0, 0] as [number, number], to: [], elementIds: [level] };
    const arms = { ...scene, staging: { ...some(scene.staging), arms: [arm] } };
    const grab = { kind: 'arm', pegId: peg.nodeId };
    const r = sceneDragPreview(arms, grab, 'scene:rotate', 'rotate', press([100, 0]), [100, 50]);
    expect(r.node).toBe(peg.nodeId);
    expect(r.affine).not.toBeNull();
  });
});

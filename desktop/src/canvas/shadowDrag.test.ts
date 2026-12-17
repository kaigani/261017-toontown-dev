// @vitest-environment node
/// <reference types="node" />
// A Drop Shadow's held drag (M7 C7.2b, design note reviews/M7-design-effects-window.md §6): the window's map is the
// kernel's. `testdata/shadow-drag.json` holds drags of every handle as the kernel ran them, each with the transform and
// the handles its release left (`c72b_window`, `the_windows_cases_of_a_drag_are_the_kernels`).
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import { parseWireJson } from '../ipc/wireJson';
import type { Affine } from './geometry';
import { copyMap } from './layers';
import type { Pt } from './preview';
import { parseSceneAnswer, type Scene } from './scene';
import type { SceneDraw } from './sceneDraws';
import { sceneDragPreview } from './sceneDragPreview';
import { stagingTris } from './sceneOverlay';
import { cameraOverlay } from './cameraOverlay';
import {
  heldShadow,
  shadowCursor,
  shadowHandlesAt,
  shadowHandlesOf,
  withHeldShadow,
  type ShadowHandles,
} from './shadowDrag';

const here = fileURLToPath(new URL('./testdata/', import.meta.url));
const load = (name: string): unknown => parseWireJson(readFileSync(`${here}${name}`, 'utf8'));
const answer = (): Scene => parseSceneAnswer(load('scene/valid/camera-1.11-shadow-handles.json')).scene;

interface Case {
  handle: string;
  index: number;
  from: Pt;
  to: Pt;
  constrain: boolean;
  matrix: number[];
  corners: Pt[];
  handles: { kind: string; index: number; at: Pt }[];
}
const starts = load('shadow-drag.json') as {
  start: string;
  cameraToView: Affine;
  shadow: unknown;
  cases: Case[];
}[];

/** The scene of a start, as far as a drag reads it. */
function sceneOf(s: (typeof starts)[number]): Scene {
  const base = answer();
  const shadow = shadowHandlesOf(s.shadow);
  if (!base.camera || !base.staging || !shadow) throw new Error('absent: the camera or the shadow');
  return {
    ...base,
    camera: { ...base.camera, cameraToView: [...s.cameraToView] },
    staging: { ...base.staging, shadow },
  };
}

function near(a: readonly number[], b: readonly number[], what: string) {
  expect(a.length, what).toBe(b.length);
  a.forEach((x, i) => {
    expect(Math.abs(x - (b[i] ?? NaN)), `${what} [${String(i)}]: ${String(x)} ${String(b[i])}`).toBeLessThan(
      1e-6,
    );
  });
}

describe("a Drop Shadow's held drag", () => {
  for (const s of starts) {
    it(`is the kernel's, of every handle (${s.start})`, () => {
      const scene = sceneOf(s);
      expect(s.cases).toHaveLength(33);
      for (const c of s.cases) {
        const what = `${c.handle} ${String(c.index)} to ${c.to.join(',')}${c.constrain ? ' constrained' : ''}`;
        const grab = { kind: 'shadow', effectId: 'fx', handle: c.handle, index: c.index };
        const held = heldShadow(scene, grab, c.from, c.to, c.constrain);
        if (!held) throw new Error(`nothing held: ${what}`);
        near(held.matrix, c.matrix, what);
        const shown = withHeldShadow(scene, held).staging?.shadow;
        if (!shown) throw new Error(`no handles: ${what}`);
        near(shown.corners.flat(), c.corners.flat(), `${what}, corners`);
        expect(shown.handles.map((h) => [h.kind, h.index])).toEqual(c.handles.map((h) => [h.kind, h.index]));
        near(
          shown.handles.flatMap((h) => [...h.at]),
          c.handles.flatMap((h) => [...h.at]),
          `${what}, handles`,
        );
      }
      // Dragged onto the opposite side or corner it stops, and says so; nowhere else.
      const stops = s.cases.map((c) => {
        const g = { kind: 'shadow', effectId: 'fx', handle: c.handle, index: c.index };
        return heldShadow(scene, g, c.from, c.to, c.constrain)?.stopped;
      });
      const wanted = s.cases.map((c, i) => i % 3 === 2 && (c.handle === 'corner' || c.handle === 'side'));
      expect(stops).toEqual(wanted);
    });
  }

  it('is drawn by every pass of that shadow and no other, each copy through its own plane', () => {
    const scene = answer();
    const id = scene.staging?.shadow?.effectId ?? '';
    const pass = (effectId: string, x: number, draws: SceneDraw[]): SceneDraw => ({
      kind: 'shadowPass',
      effectId,
      matrix: [1, 0, 0, 1, x, 0],
      rgb: [0, 0, 0],
      opacity: 1,
      draws,
    });
    const swarm: SceneDraw = {
      kind: 'particles',
      effectId: 'p',
      blockId: 'b',
      stamp: '0f1e2d3c4b5a6978',
      sprites: '0f1e2d3c4b5a6978',
      opacity: 1,
      background: null,
      copy: [],
      colour: null,
    };
    const draws: SceneDraw[] = [
      pass('other', 1, [pass(id, 2, [])]),
      {
        kind: 'clip',
        effectId: 'c',
        inverted: false,
        mask: [pass(id, 3, [])],
        draws: [pass(id, 4, []), swarm],
      },
    ];
    const held = { effectId: id, matrix: [1, 0, 0, 1, 9, 8] as const, stopped: false };
    const now = withHeldShadow({ ...scene, draws }, held);
    const seen: string[] = [];
    const walk = (list: readonly SceneDraw[]) => {
      for (const d of list) {
        if (d.kind === 'entry' || d.kind === 'stand' || d.kind === 'particles') continue;
        if (d.kind === 'shadowPass')
          seen.push(`${d.effectId === id ? 'it' : 'other'} ${String(d.matrix[4])}`);
        if (d.kind === 'clip') walk(d.mask);
        walk(d.draws);
      }
    };
    walk(now.draws ?? []);
    expect(seen).toEqual(['other 1', 'it 9', 'it 9', 'it 9']);
    expect(draws[0]).toMatchObject({ matrix: [1, 0, 0, 1, 1, 0] });

    // Two copies at different depths: one map in fields, each through its own plane, moves them by different ways.
    const at = (k: number) =>
      copyMap([{ effectId: id, plane: [k, 0, 0, -k, 50, 50] }], new Map([[id, held.matrix]]));
    expect(at(10)?.slice(4)).toEqual([90, -80]);
    expect(at(20)?.slice(4)).toEqual([180, -160]);
  });

  it('holds nothing for another grab, another shadow, or an answer without handles', () => {
    const scene = answer();
    const id = scene.staging?.shadow?.effectId;
    const go = (sc: Scene, g: Record<string, unknown> | null) => heldShadow(sc, g, [0, 0], [5, 5], false);
    expect(go(scene, { kind: 'shadow', effectId: id, handle: 'inside', index: 0 })).not.toBeNull();
    expect(go(scene, null)).toBeNull();
    expect(go(scene, { kind: 'inside' })).toBeNull();
    expect(go(scene, { kind: 'shadow', effectId: 'another', handle: 'inside', index: 0 })).toBeNull();
    expect(go(scene, { kind: 'shadow', effectId: id, handle: 'unknown', index: 0 })).toBeNull();
    const bare = { ...scene, staging: scene.staging ? { ...scene.staging, shadow: null } : null };
    expect(go(bare, { kind: 'shadow', effectId: id, handle: 'inside', index: 0 })).toBeNull();
    const held = { effectId: 'another', matrix: [1, 0, 0, 1, 0, 0] as const, stopped: false };
    expect(withHeldShadow(scene, held)).toBe(scene);
    expect(withHeldShadow(scene, null)).toBe(scene);
  });
});

describe("a Drop Shadow's handles in the view", () => {
  it('stand where the kernel puts them, in the place of the selection', () => {
    const scene = answer();
    const s = scene.staging?.shadow;
    if (!s || !scene.camera) throw new Error('no handles');
    const made = shadowHandlesAt(s, scene.camera.cameraToView, s.matrix);
    near(made.corners.flat(), s.corners.flat(), 'corners');
    expect(made.handles).toHaveLength(10);
    near(
      made.handles.flatMap((h) => [...h.at]),
      s.handles.flatMap((h) => [...h.at]),
      'handles',
    );
    // Drawn by the overlay's moving part; the selection's own box, pivot and handles are not.
    const c = cameraOverlay(scene, 800, 600, 'transform');
    expect([c.shown.handles, c.shown.boxes, c.shown.pivots, c.handles.length]).toEqual([0, 0, 0, 0]);
    const drawn = stagingTris(scene, false, true);
    expect(drawn.shown.handles).toBe(10);
    expect(drawn.moving.vertexCount).toBeGreaterThan(0);
    // A press beside the handles moves nothing of the selection.
    const press = { p: [1, 1] as Pt, constrain: false, alternate: false, tempSelect: false };
    expect(sceneDragPreview(scene, null, 'scene:transform', 'transform', press, [40, 40]).affine).toBeNull();
  });

  it('leave out those of an axis without length', () => {
    const s = answer().staging?.shadow;
    if (!s) throw new Error('no shadow');
    const kinds = (bounds: ShadowHandles['bounds']) =>
      shadowHandlesAt({ ...s, bounds }, [1, 0, 0, 1, 0, 0], s.matrix).handles.map(
        (h) => `${h.kind} ${String(h.index)}`,
      );
    expect(kinds([0, 0, 2, 0])).toEqual(['side 1', 'side 3', 'skew 1']);
    expect(kinds([0, 0, 0, 2])).toEqual(['side 0', 'side 2', 'skew 0']);
  });

  it('have a cursor along the way they go', () => {
    const plain: ShadowHandles = {
      effectId: 'fx',
      matrix: [1, 0, 0, 1, 0, 0],
      plane: [100, 0, 0, -100, 200, 200],
      bounds: [-1, -1, 1, 1],
      corners: [],
      handles: [],
    };
    const s = shadowHandlesAt(plain, [1, 0, 0, 1, 0, 0], plain.matrix);
    const at = (kind: string, index: number) =>
      shadowCursor(s, s.handles.find((h) => h.kind === kind && h.index === index)?.at ?? [0, 0]);
    expect([0, 1, 2, 3].map((i) => at('corner', i))).toEqual([
      'nwse-resize',
      'nesw-resize',
      'nwse-resize',
      'nesw-resize',
    ]);
    expect([0, 1, 2, 3].map((i) => at('side', i))).toEqual([
      'ns-resize',
      'ew-resize',
      'ns-resize',
      'ew-resize',
    ]);
    expect([at('skew', 0), at('skew', 1)]).toEqual(['ew-resize', 'ns-resize']);
    expect(shadowCursor(s, [160, 170])).toBe('move');
    expect(shadowCursor(s, [20, 20])).toBeNull();
    // Turned a quarter, the top side's handle is at the left and goes left and right.
    const turned = shadowHandlesAt(plain, [1, 0, 0, 1, 0, 0], [0, 1, -1, 0, 0, 0]);
    const top = turned.handles.find((h) => h.kind === 'side' && h.index === 0);
    expect(top?.at[0]).toBeCloseTo(100, 9);
    expect(shadowCursor(turned, top?.at ?? [0, 0])).toBe('ew-resize');
  });
});

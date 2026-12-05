// @vitest-environment node
// The Top and Side views' drawing split for a move's preview (design note 4 §3.2; M6 C6.1b): the selected elements
// edge-on and the furniture go to `moving`, the rest stays in `tris`; unsplit, everything is in `tris` as before.
import { describe, expect, it } from 'vitest';

import type { Scene } from './scene';
import { ViewPen, ViewTris } from './geometry';
import { drawPath, stagingTris } from './sceneOverlay';
import type { SceneSegment, StagingOverlay, StagingPath } from './sceneStaging';

const segment = (elementId: string, x: number, selected: boolean): SceneSegment => ({
  elementId,
  outline: [
    [x, 100],
    [x + 40, 100],
    [x + 40, 102],
    [x, 102],
  ],
  selected,
  locked: false,
  current: false,
});

const staging: StagingOverlay = {
  paths: [],
  markers: [],
  pivotPaths: [],
  ghosts: [],
  arms: [],
  nudge: null,
  furniture: { tool: 'scene:select', box: [10, 98, 50, 104], handles: [], pivot: null, circle: null },
  display: null,
  pointSelection: [],
  thinned: false,
  capped: false,
};

const top = (segments: SceneSegment[]): Scene =>
  ({ viewType: 'top', segments, cameras: [], staging }) as unknown as Scene;

describe("the Top view's moving parts", () => {
  it('a split puts the selected element and the box in moving, the rest in tris', () => {
    const scene = top([segment('el_a', 10, true), segment('el_b', 100, false)]);
    const whole = stagingTris(scene);
    const split = stagingTris(scene, true, true);
    expect(whole.moving.data.length).toBe(0);
    expect(split.moving.data.length).toBeGreaterThan(0);
    expect(split.tris.data.length).toBeGreaterThan(0);
    expect(split.tris.data.length + split.moving.data.length).toBe(whole.tris.data.length);
  });

  it('nothing selected: only the furniture moves', () => {
    const none = stagingTris(top([segment('el_b', 100, false)]), true, true);
    const noBox = stagingTris(
      { ...top([segment('el_b', 100, false)]), staging: { ...staging, furniture: null } },
      true,
      true,
    );
    expect(none.moving.data.length).toBeGreaterThan(0);
    expect(noBox.moving.data.length).toBe(0);
  });
});

describe('the selected motion points (form 1.6, docs/canvas-format.md §15)', () => {
  const path: StagingPath = {
    nodeId: 'el_1',
    points: [
      [10, 10],
      [50, 20],
      [90, 10],
    ],
    motionPoints: [
      { id: 'c/k1', kind: 'key', frame: 1, at: [10, 10] },
      { id: 'c/c1', kind: 'control', frame: 6, at: [50, 20] },
      { id: 'c/k2', kind: 'key', frame: 12, at: [90, 10] },
    ],
    current: null,
  };
  const drawn = (selected?: ReadonlySet<string>) => {
    const t = new ViewTris();
    drawPath(new ViewPen(t), path, selected);
    return Array.from(t.data);
  };

  it('a selected point is drawn in another ink, at the same place; an id not on the path changes nothing', () => {
    const plain = drawn();
    const chosen = drawn(new Set(['c/k1']));
    expect(chosen.length).toBe(plain.length);
    expect(chosen).not.toEqual(plain);
    // The positions are the same: only the colours differ (6 floats a vertex, the position first).
    for (let i = 0; i < plain.length; i += 6)
      expect([chosen[i], chosen[i + 1]]).toEqual([plain[i], plain[i + 1]]);
    expect(drawn(new Set(['other/k9']))).toEqual(plain);
  });
});

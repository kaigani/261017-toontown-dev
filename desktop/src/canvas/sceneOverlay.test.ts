// @vitest-environment node
// The Top and Side views' drawing split for a move's preview (design note 4 §3.2; M6 C6.1b): the selected elements
// edge-on and the furniture go to `moving`, the rest stays in `tris`; unsplit, everything is in `tris` as before.
import { describe, expect, it } from 'vitest';

import type { Scene } from './scene';
import { stagingTris } from './sceneOverlay';
import type { SceneSegment, StagingOverlay } from './sceneStaging';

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

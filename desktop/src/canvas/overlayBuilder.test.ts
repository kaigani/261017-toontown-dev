// @vitest-environment node
// Ruling F-40 step 2 (design note 4 §8.2): the Top and Side overlay built incrementally equals `stagingTris`, and an
// answer that changes one node re-draws that node only.
import { describe, expect, it } from 'vitest';

import { OrthoOverlayBuilder } from './overlayBuilder';
import type { Scene } from './scene';
import { stagingTris } from './sceneOverlay';
import type { SceneSegment, StagingOverlay, StagingPath } from './sceneStaging';

const segment = (i: number, selected = false): SceneSegment => ({
  elementId: `el_${String(i)}`,
  outline: [
    [i * 30, 100],
    [i * 30 + 20, 100],
    [i * 30 + 20, 102],
    [i * 30, 102],
  ],
  selected,
  locked: false,
  current: false,
});

const path = (k: number, dy = 0): StagingPath => ({
  nodeId: `p_${String(k)}`,
  points: Array.from(
    { length: 30 },
    (_, i) => [k * 40 + i * 3, 50 + dy + Math.sin(i / 4) * 10] as [number, number],
  ),
  motionPoints: [{ id: 'm', kind: 'key', frame: 1, at: [k * 40, 50 + dy] }],
  current: [k * 40 + 6, 50 + dy],
});

const staging = (paths: StagingPath[]): StagingOverlay => ({
  paths,
  markers: paths.flatMap((p) =>
    [1, 2, 3].map((f) => ({ nodeId: p.nodeId, frame: f, at: p.points[f] ?? [0, 0] })),
  ),
  pivotPaths: [],
  ghosts: [],
  arms: [],
  nudge: null,
  furniture: { tool: 'scene:select', box: [10, 98, 50, 104], handles: [], pivot: null, circle: null },
  display: null,
  thinned: false,
  capped: false,
});

const scene = (paths: StagingPath[], segments = [segment(0, true), segment(1), segment(2)], dx = 0): Scene =>
  ({
    viewType: 'top',
    ortho: { planeToView: [1, 0, 0, 1, dx, 0], pixelsPerField: 1 },
    segments,
    cameras: [],
    staging: staging(paths),
  }) as unknown as Scene;

describe('the incremental Top / Side overlay (ruling F-40 step 2)', () => {
  it('equals stagingTris, split and unsplit, built directly (a new view) and incrementally (the same view)', () => {
    const s = scene([path(0), path(1), path(2)]);
    for (const split of [true, false]) {
      const want = stagingTris(s, true, split);
      const b = new OrthoOverlayBuilder();
      for (const pass of ['direct', 'incremental']) {
        const got = b.buildNow(s, split);
        expect(Array.from(got.still.data), pass).toEqual(Array.from(want.tris.data));
        expect(Array.from(got.moving.data), pass).toEqual(Array.from(want.moving.data));
        expect(got.shown, pass).toEqual(want.shown);
      }
    }
  });

  it('within one view, an unchanged answer re-draws nothing; one moved path re-draws that path only', () => {
    const b = new OrthoOverlayBuilder();
    b.buildNow(scene([path(0), path(1), path(2)]), true);
    b.buildNow(scene([path(0), path(1), path(2)]), true);
    b.buildNow(scene([path(0), path(1), path(2)]), true);
    expect(b.rebuilt).toBe(0);
    const moved = scene([path(0), path(1, 7), path(2)]);
    const got = b.buildNow(moved, true);
    // Its line with its motion points, its node at the current frame, and its ticks.
    expect(b.rebuilt).toBe(3);
    const want = stagingTris(moved, true, true);
    expect(Array.from(got.still.data)).toEqual(Array.from(want.tris.data));
  });

  it('playback moves the nodes at the current frame alone: the paths keep their triangles', () => {
    const b = new OrthoOverlayBuilder();
    const at = (d: number) =>
      scene([0, 1, 2].map((k) => ({ ...path(k), current: [k * 40 + 6 + d, 50] as [number, number] })));
    b.buildNow(at(0), true);
    b.buildNow(at(0), true);
    b.buildNow(at(1), true);
    expect(b.rebuilt).toBe(3);
  });

  it('a navigation step (a new mapping) is drawn directly into one buffer, as stagingTris draws it', () => {
    const b = new OrthoOverlayBuilder();
    b.buildNow(scene([path(0), path(1)]), true);
    b.buildNow(scene([path(0), path(1)]), true);
    const panned = scene([path(0), path(1)], undefined, 12);
    const got = b.buildNow(panned, true);
    expect(b.rebuilt).toBe(-1);
    expect(Array.from(got.still.data)).toEqual(Array.from(stagingTris(panned, true, true).tris.data));
  });
});

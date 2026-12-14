// @vitest-environment node
// Rulings F-40 step 3 and F-45 item 4 (C61B-R1S-05; 05 lines 378-379): a scene view's frame is two parts. A drag moves
// the moving part by its transform alone (the still part is the same triangles, so nothing is joined or uploaded), and
// Smooth Paths and Smooth Tool Furniture each change only their own part's smoothing.
import { describe, expect, it } from 'vitest';

import { IDENTITY, ViewTris, type Affine } from './geometry';
import type { Scene } from './scene';
import { stagingTris } from './sceneOverlay';
import { sceneFrameParts } from './sceneParts';
import type { StagingDisplay, StagingOverlay } from './sceneStaging';

const display = (over: Partial<StagingDisplay> = {}): StagingDisplay => ({
  allPegs: false,
  pivotPath: false,
  pegGhosts: false,
  arms: false,
  frameMarkers: true,
  effects: true,
  envelopes: false,
  smoothPaths: true,
  antialiasToolOverlays: true,
  ...over,
});

const still = new ViewTris();
still.tri(0, 0, 10, 0, 0, 10, [0, 0, 0, 255]);
const moving = new ViewTris();
moving.tri(5, 5, 15, 5, 5, 15, [255, 0, 0, 255]);

describe("a scene view's two overlay parts", () => {
  it('a drag moves the moving part by its transform; the still part stays the same triangles', () => {
    const drag: Affine = [1, 0, 0, 1, 12, -4];
    const before = sceneFrameParts(still, moving, display(), null);
    const during = sceneFrameParts(still, moving, display(), drag);
    expect(during.overlay).toBe(before.overlay);
    expect(during.moving?.tris).toBe(moving);
    expect(before.moving?.transform).toEqual(IDENTITY);
    expect(during.moving?.transform).toEqual(drag);
  });

  it('Smooth Paths changes the still part only, Smooth Tool Furniture the moving part only', () => {
    const on = sceneFrameParts(still, moving, display(), null);
    const paths = sceneFrameParts(still, moving, display({ smoothPaths: false }), null);
    const furniture = sceneFrameParts(still, moving, display({ antialiasToolOverlays: false }), null);
    expect([on.overlaySmooth, on.moving?.smooth]).toEqual([true, true]);
    expect([paths.overlaySmooth, paths.moving?.smooth]).toEqual([false, true]);
    expect([furniture.overlaySmooth, furniture.moving?.smooth]).toEqual([true, false]);
  });

  it('an answer without display options leaves the still part to the preference', () => {
    const p = sceneFrameParts(still, moving, null, null);
    expect('overlaySmooth' in p).toBe(false);
    expect(p.moving?.smooth).toBe(true);
    expect(sceneFrameParts(still, null, null, null).moving).toBeNull();
  });

  it('with real overlay items: a path in the still part, an arm (line and handle) and the box in the furniture part', () => {
    // Ruling F-53 item 3 (C61B-R2S-03; 05 lines 374, 379): an arm ends in a handle, and handles are smoothed by Smooth
    // Tool Furniture; the paths by Smooth Paths.
    const staging: StagingOverlay = {
      paths: [
        {
          nodeId: 'el_p',
          points: [
            [200, 300],
            [230, 300],
            [260, 300],
          ],
          motionPoints: [],
          current: null,
        },
      ],
      markers: [],
      pivotPaths: [],
      ghosts: [],
      arms: [
        {
          pegId: 'el_peg',
          from: [400, 400],
          to: [
            [450, 420],
            [450, 380],
          ],
          elementIds: ['el_a', 'el_b'],
        },
      ],
      nudge: null,
      furniture: { tool: 'scene:rotate', box: [10, 98, 50, 104], handles: [], pivot: null, circle: null },
      display: null,
      pointSelection: [],
      thinned: false,
      capped: false,
    };
    const scene = { viewType: 'top', segments: [], cameras: [], staging } as unknown as Scene;
    const st = stagingTris(scene, true, true);
    const near = (t: ViewTris | null | undefined, x: number, y: number, r = 6) => {
      const d = t?.data ?? new Float64Array();
      for (let i = 0; i + 1 < d.length; i += 6)
        if (Math.hypot((d[i] ?? 0) - x, (d[i + 1] ?? 0) - y) <= r) return true;
      return false;
    };
    const on = sceneFrameParts(st.tris, st.moving, display(), null);
    // Where each item is drawn.
    expect(near(on.overlay, 230, 300), 'the path in the still part').toBe(true);
    expect(near(on.moving?.tris, 230, 300), 'the path not in the furniture part').toBe(false);
    for (const [x, y] of [
      [450, 420],
      [450, 380],
    ] as const) {
      expect(
        near(on.moving?.tris, x, y),
        `the arm's handle at ${String(x)}, ${String(y)} in the furniture part`,
      ).toBe(true);
      expect(near(on.overlay, x, y), 'the arm not in the still part').toBe(false);
    }
    expect(near(on.moving?.tris, 10, 98), 'the box in the furniture part').toBe(true);
    // Each option smooths only its own part: Smooth Paths off leaves the arms smoothed; Smooth Tool Furniture off
    // leaves the paths smoothed.
    const paths = sceneFrameParts(st.tris, st.moving, display({ smoothPaths: false }), null);
    expect([paths.overlaySmooth, paths.moving?.smooth]).toEqual([false, true]);
    const furniture = sceneFrameParts(st.tris, st.moving, display({ antialiasToolOverlays: false }), null);
    expect([furniture.overlaySmooth, furniture.moving?.smooth]).toEqual([true, false]);
  });
});

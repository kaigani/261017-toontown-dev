// @vitest-environment node
// Rulings F-40 step 3 and F-45 item 4 (C61B-R1S-05; 05 lines 378-379): a scene view's frame is two parts. A drag moves
// the moving part by its transform alone (the still part is the same triangles, so nothing is joined or uploaded), and
// Smooth Paths and Smooth Tool Furniture each change only their own part's smoothing.
import { describe, expect, it } from 'vitest';

import { IDENTITY, ViewTris, type Affine } from './geometry';
import { sceneFrameParts } from './sceneParts';
import type { StagingDisplay } from './sceneStaging';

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
});

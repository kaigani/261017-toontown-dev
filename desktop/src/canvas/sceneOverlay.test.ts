// @vitest-environment node
// The Top and Side views' drawing split for a move's preview (design note 4 §3.2; M6 C6.1b): the selected elements
// edge-on and the furniture go to `moving`, the rest stays in `tris`; unsplit, everything is in `tris` as before.
import { describe, expect, it } from 'vitest';

import type { Scene } from './scene';
import { AnchorPen, AnchorTris, IDENTITY, ViewPen, ViewTris } from './geometry';
import { drawFurniture, drawPath, drawSkeleton, stagingTris } from './sceneOverlay';
import type { SceneSegment, StagingFurniture, StagingOverlay, StagingPath } from './sceneStaging';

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

describe('the bone overlay (form 1.9, §19.6; design note 13 §3)', () => {
  it('draws each bone, the root marker and the zones; the counts reach the summary', () => {
    const t = new ViewTris();
    const n = drawSkeleton(new ViewPen(t), {
      skeletonId: 'sk',
      colour: [127, 163, 200, 255],
      rootMarker: [10, 10],
      bones: [
        { boneId: 'a', parentBoneId: null, root: [10, 10], tip: [60, 10], selected: true },
        { boneId: 'b', parentBoneId: 'a', root: [60, 10], tip: [90, 40], selected: false },
      ],
      zones: [
        {
          boneId: 'a',
          points: [
            [10, 0],
            [60, 0],
            [60, 20],
            [10, 20],
          ],
        },
      ],
    });
    expect(n).toBe(2);
    expect(t.vertexCount).toBeGreaterThan(0);
  });
});

/** The colour (0-255, rounded) the last triangle covering `p` gives it, or null: the drawn picture at one point. */
function colourAt(t: ViewTris, p: [number, number]): number[] | null {
  const d = t.data;
  let hit: number[] | null = null;
  const side = (ax: number, ay: number, bx: number, by: number) =>
    (bx - ax) * (p[1] - ay) - (by - ay) * (p[0] - ax);
  for (let i = 0; i + 17 < d.length; i += 18) {
    const [ax, ay, bx, by, cx, cy] = [d[i], d[i + 1], d[i + 6], d[i + 7], d[i + 12], d[i + 13]].map(
      (v) => v ?? 0,
    ) as [number, number, number, number, number, number];
    const s1 = side(ax, ay, bx, by);
    const s2 = side(bx, by, cx, cy);
    const s3 = side(cx, cy, ax, ay);
    if ((s1 >= 0 && s2 >= 0 && s3 >= 0) || (s1 <= 0 && s2 <= 0 && s3 <= 0))
      hit = [d[i + 2], d[i + 3], d[i + 4], d[i + 5]].map((v) => Math.round((v ?? 0) * 255));
  }
  return hit;
}

// Ruling F-130 item 5 (C63B-R1S-05; 05 line 972, "the round tip handle", "the square root handle"): the drawn shapes.
// A square handle covers its corners; the round tip does not, and is white within its accent edge.
describe('the bone handles drawn (05 line 972)', () => {
  // Every tool that shows a bone's tip handle draws it through drawFurniture: Bone setup, the manipulator, Scale.
  const furniture = (tool: string): StagingFurniture => ({
    tool,
    box: [200, 200, 260, 260],
    handles: [
      { kind: 'boneRoot', index: 0, at: [10, 10] },
      { kind: 'boneTip', index: 0, at: [40, 10] },
    ],
    pivot: null,
    circle: null,
  });
  const pens: [string, (f: StagingFurniture) => ViewTris][] = [
    [
      'a view pen',
      (f) => {
        const t = new ViewTris();
        drawFurniture(new ViewPen(t), f);
        return t;
      },
    ],
    [
      'an anchored pen',
      (f) => {
        const a = new AnchorTris();
        drawFurniture(new AnchorPen(a, [1, 0, 0, 1]), f);
        return a.toView(IDENTITY);
      },
    ],
  ];
  const cases = pens.flatMap(([name, draw]) =>
    ['boneSetup', 'boneManipulator', 'scale'].map((tool) => [name, tool, draw] as const),
  );
  it.each(cases)('with %s, tool %s: boneRoot is square, boneTip round', (_name, tool, draw) => {
    const t = draw(furniture(tool));
    const white = [255, 255, 255, 255];
    // The root: a square of 8 (its corners at 4, 4 from the centre are inside at 3.8).
    expect(colourAt(t, [10 + 3.8, 10 + 3.8])).not.toBeNull();
    expect(colourAt(t, [10 - 3.8, 10 - 3.8])).not.toBeNull();
    // The tip: a disc of radius 5 (the edge) round a white one of 4: the square's corner is outside it.
    expect(colourAt(t, [40 + 3.8, 10 + 3.8])).toBeNull();
    expect(colourAt(t, [40 - 3.8, 10 - 3.8])).toBeNull();
    expect(colourAt(t, [40, 10])).toEqual(white);
    expect(colourAt(t, [40 + 2.5, 10 + 2.5])).toEqual(white);
    const edge = colourAt(t, [40 + 4.6, 10]);
    expect(edge).not.toBeNull();
    expect(edge).not.toEqual(white);
  });
});

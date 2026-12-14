// @vitest-environment node
// Ruling F-40 step 2 (design note 4 §8.2) and form 1.5 (canvas format §14.3; M6 C6.1c step (a)): the Top and Side
// overlay built incrementally, its still part anchored in plane units, draws through the answer's mapping what
// `stagingTris` draws from the view-pixel answer; an answer that changes one node re-draws that node only; a pan or a
// zoom keeps every still triangle (the same object, nothing re-drawn or uploaded).
import { describe, expect, it } from 'vitest';

import type { Affine, ViewTris } from './geometry';
import { OrthoOverlayBuilder } from './overlayBuilder';
import type { Scene } from './scene';
import { stagingTris } from './sceneOverlay';
import {
  extent,
  toViewPixels,
  type PlaneParts,
  type Pt2,
  type SceneOrthoCamera,
  type SceneSegment,
  type StagingOverlay,
  type StagingPath,
} from './sceneStaging';

// Plane units (fields, y up), as a form 1.5 answer gives them.
const segment = (i: number, selected = false): SceneSegment => ({
  elementId: `el_${String(i)}`,
  outline: [
    [i * 0.3, 1],
    [i * 0.3 + 0.2, 1],
    [i * 0.3 + 0.2, 1.02],
    [i * 0.3, 1.02],
  ],
  selected,
  locked: false,
  current: false,
});

const camera: SceneOrthoCamera = {
  elementId: 'cam',
  current: true,
  selected: false,
  position: [0.5, -1],
  wedge: [
    [0.2, 0],
    [0.8, 0],
  ],
  handles: [
    [0.3, -0.4],
    [0.7, -0.4],
  ],
};

const path = (k: number, dy = 0): StagingPath => ({
  nodeId: `p_${String(k)}`,
  points: Array.from(
    { length: 30 },
    (_, i) => [k * 0.4 + i * 0.03, 0.5 + dy + Math.sin(i / 4) * 0.1] as [number, number],
  ),
  motionPoints: [
    { id: 'm', kind: 'key', frame: 1, at: [k * 0.4, 0.5 + dy] },
    { id: 'c', kind: 'control', frame: 2, at: [k * 0.4 + 0.1, 0.55 + dy] },
  ],
  current: [k * 0.4 + 0.06, 0.5 + dy],
});

const staging = (paths: StagingPath[]): StagingOverlay => ({
  paths,
  markers: paths.flatMap((p) =>
    [1, 2, 3].map((f) => ({ nodeId: p.nodeId, frame: f, at: p.points[f] ?? [0, 0] })),
  ),
  pivotPaths: [
    {
      nodeId: 'piv',
      points: [
        [0, 0],
        [0.1, 0.2],
        [0.3, 0.1],
      ],
    },
  ],
  ghosts: [],
  arms: [{ pegId: 'peg', from: [0.1, 0.1], to: [[0.4, 0.3]], elementIds: ['el_0'] }],
  nudge: null,
  furniture: {
    tool: 'scene:rotate',
    box: [0.1, 0.98, 0.5, 1.04],
    handles: [{ kind: 'corner', index: 0, at: [0.1, 0.98] }],
    pivot: [0.3, 1.01],
    circle: { centre: [0.3, 1.01], radius: 40 },
  },
  display: null,
  pointSelection: [],
  thinned: false,
  capped: false,
});

/** A Top view 200 view pixels per field, y flipped, panned by `dx` and zoomed by `zoom`. */
const mapping = (dx = 0, zoom = 1): Affine => [200 * zoom, 0, 0, -200 * zoom, 300 + dx, 400];

/** A form 1.5 answer as `parseScene` gives it: the plane parts as the kernel sends them (`planeAnswer` of its
 *  view-pixel scene: the furniture as four corners), and the same in view pixels. */
const scene = (
  paths: StagingPath[],
  segments = [segment(0, true), segment(1), segment(2)],
  m: Affine = mapping(),
  viewType: 'top' | 'side' = 'top',
): Scene => {
  const plane = planeAnswer(toViewPixels(m, { segments, cameras: [camera], staging: staging(paths) }), m);
  const view = toViewPixels(m, plane);
  return {
    viewType,
    ortho: { planeToView: m, pixelsPerField: 200, thinnedAt: 200 },
    ...view,
    plane,
  } as unknown as Scene;
};

/** `a` and `b` vertex by vertex, positions within a millionth of a pixel (the GPU's arithmetic aside). */
function near(a: ViewTris, b: ViewTris, what: string, within = 1e-6): void {
  expect(a.data.length, what).toBe(b.data.length);
  let worst = 0;
  for (let i = 0; i < a.data.length; i++)
    worst = Math.max(worst, Math.abs((a.data[i] ?? 0) - (b.data[i] ?? 0)));
  expect(worst, what).toBeLessThan(within);
}

/** A Top view 200 view pixels per field rotated by `degrees` (the view's own rotation, 05 §3.1), y flipped. */
const rotated = (degrees: number): Affine => {
  const c = Math.cos((degrees * Math.PI) / 180) * 200;
  const s = Math.sin((degrees * Math.PI) / 180) * 200;
  return [c, s, s, -c, 300, 400];
};

/** What the kernel's `canvas::plane_answer` does to its view-pixel parts (§14.1): every point by the inverse mapping,
 *  rounded to 1e-6 field; the furniture's box as its four corners in the view box's order. */
function planeAnswer(view: PlaneParts, m: Affine): PlaneParts {
  const det = m[0] * m[3] - m[1] * m[2];
  const [a, b, c, d] = [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det];
  const [e, f] = [-(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])];
  const r = (v: number) => Math.round(v * 1e6) / 1e6;
  const q = (p: Pt2): Pt2 => [r(a * p[0] + c * p[1] + e), r(b * p[0] + d * p[1] + f)];
  const st = view.staging;
  const fu = st?.furniture ?? null;
  const corners = fu
    ? ([
        [fu.box[0], fu.box[1]],
        [fu.box[2], fu.box[1]],
        [fu.box[2], fu.box[3]],
        [fu.box[0], fu.box[3]],
      ].map((p) => q(p as Pt2)) as [Pt2, Pt2, Pt2, Pt2])
    : null;
  return {
    segments: view.segments.map((x) => ({ ...x, outline: x.outline.map(q) as [Pt2, Pt2, Pt2, Pt2] })),
    cameras: view.cameras.map((x) => ({
      ...x,
      position: q(x.position),
      wedge: x.wedge.map(q) as [Pt2, Pt2],
      handles: x.handles.map(q) as [Pt2, Pt2],
    })),
    staging: st && {
      ...st,
      paths: st.paths.map((x) => ({
        ...x,
        points: x.points.map(q),
        motionPoints: x.motionPoints.map((k) => ({ ...k, at: q(k.at) })),
        current: x.current ? q(x.current) : null,
      })),
      markers: st.markers.map((k) => ({ ...k, at: q(k.at) })),
      pivotPaths: st.pivotPaths.map((x) => ({ ...x, points: x.points.map(q) })),
      ghosts: st.ghosts.map((x) => ({ ...x, points: x.points.map(q) })),
      arms: st.arms.map((x) => ({ ...x, from: q(x.from), to: x.to.map(q) })),
      furniture: fu &&
        corners && {
          ...fu,
          box: extent(corners),
          corners,
          handles: fu.handles.map((h) => ({ ...h, at: q(h.at) })),
          pivot: fu.pivot ? q(fu.pivot) : null,
          circle: fu.circle ? { ...fu.circle, centre: q(fu.circle.centre) } : null,
        },
    },
  };
}

describe('the incremental Top / Side overlay (ruling F-40 step 2, form 1.5)', () => {
  it("draws stagingTris's triangles through the mapping, split and unsplit, built afresh and incrementally", () => {
    const s = scene([path(0), path(1), path(2)]);
    for (const split of [true, false]) {
      const want = stagingTris(s, true, split);
      const b = new OrthoOverlayBuilder();
      for (const pass of ['afresh', 'incremental']) {
        const got = b.buildNow(s, split);
        near(got.still.toView(got.planeToView), want.tris, `${pass} still`);
        expect(Array.from(got.moving.data), pass).toEqual(Array.from(want.moving.data));
        expect(got.shown, pass).toEqual(want.shown);
      }
    }
  });

  it('within one view, an unchanged answer re-draws nothing; one moved path re-draws that path only', () => {
    const b = new OrthoOverlayBuilder();
    const first = b.buildNow(scene([path(0), path(1), path(2)]), true);
    const again = b.buildNow(scene([path(0), path(1), path(2)]), true);
    expect(b.rebuilt).toBe(0);
    expect(again.still).toBe(first.still);
    expect(again.moving).toBe(first.moving);
    const moved = scene([path(0), path(1, 0.07), path(2)]);
    const got = b.buildNow(moved, true);
    // Its line with its motion points, its node at the current frame, and its ticks.
    expect(b.rebuilt).toBe(3);
    near(got.still.toView(got.planeToView), stagingTris(moved, true, true).tris, 'moved');
  });

  it('playback moves the nodes at the current frame alone: the paths keep their triangles', () => {
    const b = new OrthoOverlayBuilder();
    const at = (d: number) =>
      scene([0, 1, 2].map((k) => ({ ...path(k), current: [k * 0.4 + 0.06 + d, 0.5] as [number, number] })));
    b.buildNow(at(0), true);
    b.buildNow(at(0.01), true);
    expect(b.rebuilt).toBe(3);
  });

  it('a pan and a zoom keep the still part whole (the same triangles); sizes stay in view pixels', () => {
    const b = new OrthoOverlayBuilder();
    const first = b.buildNow(scene([path(0), path(1)]), true);
    for (const m of [mapping(37), mapping(37, 1.5), mapping(-12, 3)]) {
      const s = scene([path(0), path(1)], undefined, m);
      const got = b.buildNow(s, true);
      expect(got.still, m.join(',')).toBe(first.still);
      expect(got.planeToView).toEqual(m);
      // Only the moving part, in view pixels, is drawn again: the selected element, the arm and the furniture.
      expect(b.rebuilt, m.join(',')).toBe(3);
      near(got.still.toView(m), stagingTris(s, true, true).tris, `still at ${m.join(',')}`);
      expect(Array.from(got.moving.data)).toEqual(Array.from(stagingTris(s, true, true).moving.data));
    }
  });

  it("a path's hash is taken again by its stamp (§13): an unchanged stamp is not hashed, a new one is", () => {
    const b = new OrthoOverlayBuilder();
    const stamped = (k: number, stamp: string, dy = 0): StagingPath => ({ ...path(k, dy), stamp });
    b.buildNow(scene([stamped(0, 'a'), stamped(1, 'b')]), true);
    // The same stamps (the kernel's word that the parts are unchanged): no path is drawn again, even were the points
    // different (the stamp is what is compared).
    b.buildNow(scene([stamped(0, 'a', 0.05), stamped(1, 'b')]), true);
    expect(b.rebuilt).toBe(2);
    // A new stamp: the path is hashed and drawn again (its line; its node and ticks by their own hashes).
    const got = b.buildNow(scene([stamped(0, 'a2', 0.05), stamped(1, 'b')]), true);
    expect(b.rebuilt).toBe(1);
    near(
      got.still.toView(got.planeToView),
      stagingTris(scene([path(0, 0.05), path(1)]), true, true).tris,
      'a2',
    );
  });

  it('another direction (the Side view, a flip) draws every item again', () => {
    const b = new OrthoOverlayBuilder();
    b.buildNow(scene([path(0), path(1)]), true);
    const side = scene([path(0), path(1)], undefined, mapping(), 'side');
    b.buildNow(side, true);
    expect(b.rebuilt).toBeGreaterThan(10);
    const flipped: Affine = [200, 0, 0, 200, 300, 400];
    const s = scene([path(0), path(1)], undefined, flipped, 'side');
    const got = b.buildNow(s, true);
    expect(b.rebuilt).toBeGreaterThan(10);
    near(got.still.toView(flipped), stagingTris(s, true, true).tris, 'flipped');
  });

  it("draws what the kernel's own view-pixel scene draws, through a rotated mapping too (F-78 item 3)", () => {
    // The kernel's view-pixel scene (its picks', renders' and the form 1.4 answer's), its plane answer as the kernel
    // makes it, then the window's parse (`toViewPixels`) and build: the drawing equals the kernel scene's own drawing,
    // the furniture's box included (C61C-R1S-01: two sorted diagonal corners lost the pairing under a rotation).
    for (const m of [mapping(), rotated(45), rotated(37.3)]) {
      const kernel = toViewPixels(m, {
        segments: [segment(0, true), segment(1), segment(2)],
        cameras: [camera],
        staging: staging([path(0), path(1)]),
      });
      const plane = planeAnswer(kernel, m);
      const window = {
        viewType: 'top',
        ortho: { planeToView: m, pixelsPerField: 200, thinnedAt: 200 },
        ...toViewPixels(m, plane),
        plane,
      } as unknown as Scene;
      const kernelScene = { viewType: 'top', ...kernel } as unknown as Scene;
      for (const split of [true, false]) {
        const got = new OrthoOverlayBuilder().buildNow(window, split);
        const want = stagingTris(kernelScene, true, split);
        // 1e-6 field of rounding through 200 view pixels per field.
        near(got.still.toView(m), want.tris, `still ${m.join(',')} ${String(split)}`, 1e-3);
        near(got.moving, want.moving, `moving ${m.join(',')} ${String(split)}`, 1e-3);
      }
      const box = (window as { staging: { furniture: { box: number[] } } }).staging.furniture.box;
      const kbox = kernel.staging?.furniture?.box ?? [];
      box.forEach((v, i) => {
        expect(Math.abs(v - (kbox[i] ?? NaN)), `box ${m.join(',')}`).toBeLessThan(1e-3);
      });
    }
  });
});

// The scene views' staging overlays and the scene tool's furniture (M6 C6.1; design notes 1 §3, 2 §4-§5; canvas format
// §12.2), and the Top and Side views' composition (segments and cameras, §12.1): view-pixel triangles from the scene
// answer alone. The window computes no projection (CV3): a Camera view's overlay points come in camera output pixels
// and go through `cameraToView`; a Top or Side view's are view pixels already; the furniture is view pixels in every
// view. Only the window draws these: a render never has them (CV4).

import { apply, ViewTris, type Affine } from './geometry';
import type { Rgba } from './format';
import type { Scene } from './scene';
import type {
  SceneOrthoCamera,
  SceneSegment,
  StagingFurniture,
  StagingOverlay,
  StagingPath,
} from './sceneStaging';
import { HANDLE_SIZE, SELECTION_ACCENT, type Pt } from './selection';

/** A path and its motion points (05 line 446). */
export const PATH_INK: Rgba = [64, 96, 192, 230];
/** Frame markers (05 line 375). */
export const MARKER_INK: Rgba = [64, 96, 192, 255];
/** A pivot path (05 line 372). */
export const PIVOT_PATH_INK: Rgba = [192, 96, 32, 200];
/** A peg ghost (05 line 373). */
export const GHOST_INK: Rgba = [128, 128, 128, 160];
/** Element arms (05 line 374). */
export const ARM_INK: Rgba = [192, 64, 64, 220];
/** The Top and Side views' elements edge-on, and their cameras. */
export const SEGMENT_INK: Rgba = [64, 64, 64, 255];
export const LOCKED_INK: Rgba = [64, 64, 64, 110];
export const CAMERA_INK: Rgba = [96, 96, 96, 255];
const HANDLE_FILL: Rgba = [255, 255, 255, 255];
/** A marker's half length across the path, view pixels. */
const MARKER_HALF = 3;
/** A keyframe's square and a control point's hollow smaller square (05 line 446), view pixels. */
const KEY_SIZE = 7;
const CONTROL_SIZE = 5;
const PIVOT_CROSS = 12;

export interface StagingDrawn {
  tris: ViewTris;
  /** With `split`: what a move drags, apart from `tris` (a Top or Side view's selected elements and the furniture),
   *  so the preview moves these alone (design note 4 §3.2; M6 C6.1b). Empty otherwise. */
  moving: ViewTris;
  /** What it shows, for the canvas summary (`inspect_ui`). */
  shown: {
    segments: number;
    cameras: number;
    paths: number;
    markers: number;
    ghosts: number;
    arms: number;
    handles: number;
    circle: boolean;
  };
}

/** The overlay-space → view-pixel map of `scene`: `cameraToView` in the Camera view, the identity elsewhere. */
export function overlayToView(scene: Scene): Affine {
  return scene.viewType === 'camera' && scene.camera ? scene.camera.cameraToView : [1, 0, 0, 1, 0, 0];
}

/** One element edge-on (§12.1): its outline, wider when selected or current. */
export function drawSegment(t: ViewTris, s: SceneSegment): void {
  const ink = s.selected ? SELECTION_ACCENT : s.locked ? LOCKED_INK : SEGMENT_INK;
  t.polyline(s.outline, s.selected || s.current ? 2.5 : 1.5, ink, true);
}

/** One camera of a Top or Side view (§12.1): its wedge, its symbol, and its handles drawn without a grab (F-3). */
export function drawCamera(t: ViewTris, c: SceneOrthoCamera): void {
  const ink = c.selected ? SELECTION_ACCENT : CAMERA_INK;
  for (const e of c.wedge) t.line(c.position[0], c.position[1], e[0], e[1], 1, ink);
  t.square(c.position[0], c.position[1], c.current ? 11 : 9, ink, ink);
  for (const h of c.handles) t.disc(h[0], h[1], HANDLE_SIZE / 2, ink);
}

/** The Top and Side views' composition: each element edge-on, each camera with its wedge (§12.1). */
export function orthoTris(
  scene: Scene,
  t: ViewTris,
  shown: StagingDrawn['shown'],
  moving: ViewTris = t,
): void {
  for (const s of scene.segments ?? []) {
    drawSegment(s.selected ? moving : t, s);
    shown.segments++;
  }
  for (const c of scene.cameras ?? []) {
    drawCamera(t, c);
    shown.cameras++;
  }
}

/** A tick across the path at `at`, perpendicular to the neighbouring points' direction. */
function tick(t: ViewTris, at: Pt, prev: Pt | null, next: Pt | null): void {
  const a = prev ?? at;
  const b = next ?? at;
  let dx = b[0] - a[0];
  let dy = b[1] - a[1];
  const n = Math.hypot(dx, dy);
  if (n < 1e-9) {
    dx = 1;
    dy = 0;
  } else {
    dx /= n;
    dy /= n;
  }
  t.line(
    at[0] - dy * MARKER_HALF,
    at[1] + dx * MARKER_HALF,
    at[0] + dy * MARKER_HALF,
    at[1] - dx * MARKER_HALF,
    1,
    MARKER_INK,
  );
}

type ToView = (p: readonly [number, number]) => Pt;

/** A peg ghost (05 line 373). */
export function drawGhost(t: ViewTris, g: StagingOverlay['ghosts'][number], map: ToView): void {
  t.polyline(g.points.map(map), 1, GHOST_INK, false);
}

/** A pivot path (05 line 372). */
export function drawPivotPath(t: ViewTris, p: StagingOverlay['pivotPaths'][number], map: ToView): void {
  t.polyline(p.points.map(map), 1, PIVOT_PATH_INK, false);
}

/** A motion path with its keyframes and control points (05 lines 371, 446). */
export function drawPath(t: ViewTris, p: StagingPath, map: ToView): void {
  t.polyline(p.points.map(map), 1.5, PATH_INK, false);
  for (const m of p.motionPoints) {
    const [x, y] = map(m.at);
    if (m.kind === 'key') t.square(x, y, KEY_SIZE, PATH_INK, PATH_INK);
    else t.square(x, y, CONTROL_SIZE, HANDLE_FILL, PATH_INK);
  }
}

/** A path's node at the current frame (drawn after its path; a frame change moves this alone, F-40 step 2). */
export function drawPathCurrent(t: ViewTris, p: StagingPath, map: ToView): void {
  if (!p.current) return;
  const [x, y] = map(p.current);
  t.disc(x, y, 3.5, SELECTION_ACCENT);
}

/** One node's frame ticks (05 line 375), `list` in view pixels in frame order: the neighbours give each its direction. */
export function drawTicks(t: ViewTris, list: readonly { frame: number; at: Pt }[]): void {
  list.forEach((m, i) => {
    tick(t, m.at, list[i - 1]?.at ?? null, list[i + 1]?.at ?? null);
  });
}

/** The markers grouped by node in view pixels, each group in frame order. */
export function tickGroups(st: StagingOverlay, map: ToView): Map<string, { frame: number; at: Pt }[]> {
  const byNode = new Map<string, { frame: number; at: Pt }[]>();
  for (const m of st.markers) {
    const list = byNode.get(m.nodeId) ?? [];
    list.push({ frame: m.frame, at: map(m.at) });
    byNode.set(m.nodeId, list);
  }
  for (const list of byNode.values()) list.sort((a, b) => a.frame - b.frame);
  return byNode;
}

/** A peg's element arms (05 line 374): a line to each attached element ending in a handle; the furniture's part. */
export function drawArm(t: ViewTris, a: StagingOverlay['arms'][number], map: ToView): void {
  const from = map(a.from);
  for (const q of a.to) {
    const to = map(q);
    t.line(from[0], from[1], to[0], to[1], 1, ARM_INK);
    t.disc(to[0], to[1], HANDLE_SIZE / 2, ARM_INK);
  }
}

/** The scene tool's furniture over the selection (§12.2), view pixels: its box, handles, pivot cross and circle. */
export function drawFurniture(moving: ViewTris, f: StagingFurniture): { handles: number; circle: boolean } {
  const b = f.box;
  moving.polyline(
    [
      [b[0], b[1]],
      [b[2], b[1]],
      [b[2], b[3]],
      [b[0], b[3]],
    ],
    1,
    SELECTION_ACCENT,
    true,
  );
  let handles = 0;
  for (const h of f.handles) {
    if (h.kind === 'skew') moving.disc(h.at[0], h.at[1], HANDLE_SIZE / 2, SELECTION_ACCENT);
    else moving.square(h.at[0], h.at[1], HANDLE_SIZE, HANDLE_FILL, SELECTION_ACCENT);
    handles++;
  }
  if (f.pivot) {
    const [px, py] = f.pivot;
    const r = PIVOT_CROSS / 2;
    moving.line(px - r, py, px + r, py, 1, SELECTION_ACCENT);
    moving.line(px, py - r, px, py + r, 1, SELECTION_ACCENT);
  }
  let circle = false;
  if (f.circle) {
    const { centre, radius } = f.circle;
    const ring: Pt[] = [];
    for (let k = 0; k < 64; k++) {
      const a = (k / 64) * 2 * Math.PI;
      ring.push([centre[0] + radius * Math.cos(a), centre[1] + radius * Math.sin(a)]);
    }
    moving.polyline(ring, 1, SELECTION_ACCENT, true);
    circle = true;
  }
  return { handles, circle };
}

/** The staging overlays and the furniture of `scene` (§12.2), in view pixels. `furniture` false leaves the furniture
 *  to the Camera view's M4 overlay (Select and Transform, SI-150), which draws the same handles. `split` puts what a
 *  move drags in `moving` (a Top or Side view's selected elements and the furniture). */
export function stagingTris(scene: Scene, furniture = true, split = false): StagingDrawn {
  const t = new ViewTris();
  const moving = split ? new ViewTris() : t;
  const shown = {
    segments: 0,
    cameras: 0,
    paths: 0,
    markers: 0,
    ghosts: 0,
    arms: 0,
    handles: 0,
    circle: false,
  };
  if (scene.viewType === 'top' || scene.viewType === 'side') orthoTris(scene, t, shown, moving);
  const out = (): StagingDrawn => ({ tris: t, moving: split ? moving : new ViewTris(), shown });
  const st = scene.staging;
  if (!st) return out();
  const v = overlayToView(scene);
  const map = (p: readonly [number, number]): Pt => apply(v, p[0], p[1]);
  for (const g of st.ghosts) {
    drawGhost(t, g, map);
    shown.ghosts++;
  }
  for (const p of st.pivotPaths) drawPivotPath(t, p, map);
  for (const p of st.paths) {
    drawPath(t, p, map);
    drawPathCurrent(t, p, map);
    shown.paths++;
  }
  for (const list of tickGroups(st, map).values()) {
    drawTicks(t, list);
    shown.markers += list.length;
  }
  // The arms are the Rotate tool's handles over the selected pegs (05 lines 374, 426): furniture, in its part, smoothed
  // by Smooth Tool Furniture (line 379) and moved with a drag's preview (ruling F-53 item 3, C61B-R2S-03).
  for (const a of st.arms) {
    drawArm(moving, a, map);
    shown.arms++;
  }
  const f = furniture ? st.furniture : null;
  if (f) {
    const drawn = drawFurniture(moving, f);
    shown.handles += drawn.handles;
    shown.circle = drawn.circle;
  }
  return out();
}

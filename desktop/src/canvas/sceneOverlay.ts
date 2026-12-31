// The scene views' staging overlays and the scene tool's furniture (M6 C6.1; design notes 1 §3, 2 §4-§5; canvas format
// §12.2), and the Top and Side views' composition (segments and cameras, §12.1): view-pixel triangles from the scene
// answer alone. The window computes no projection (CV3): a Camera view's overlay points come in camera output pixels
// and go through `cameraToView`; a Top or Side view's are view pixels already; the furniture is view pixels in every
// view. Only the window draws these: a render never has them (CV4).

import { ViewPen, ViewTris, type Affine, type Pen } from './geometry';
import type { Rgba } from './format';
import type { Scene } from './scene';
import type {
  SceneOrthoCamera,
  SceneSegment,
  StagingFurniture,
  StagingOverlay,
  StagingPath,
  StagingSkeleton,
} from './sceneStaging';
import { HANDLE_SIZE, SELECTION_ACCENT, type Pt } from './selection';
import type { ShadowHandles } from './shadowDrag';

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
    /** Form 1.9: the bones drawn. */
    bones?: number;
  };
}

/** The overlay-space → view-pixel map of `scene`: `cameraToView` in the Camera view, the identity elsewhere. */
export function overlayToView(scene: Scene): Affine {
  return scene.viewType === 'camera' && scene.camera ? scene.camera.cameraToView : [1, 0, 0, 1, 0, 0];
}

/** One element edge-on (§12.1): its outline, wider when selected or current. */
export function drawSegment(t: Pen, s: SceneSegment): void {
  const ink = s.selected ? SELECTION_ACCENT : s.locked ? LOCKED_INK : SEGMENT_INK;
  t.polyline(s.outline, s.selected || s.current ? 2.5 : 1.5, ink, true);
}

/** One camera of a Top or Side view (§12.1): its wedge, its symbol, and its handles drawn without a grab (F-3). */
export function drawCamera(t: Pen, c: SceneOrthoCamera): void {
  const ink = c.selected ? SELECTION_ACCENT : CAMERA_INK;
  for (const e of c.wedge) t.line(c.position, e, 1, ink);
  t.square(c.position, c.current ? 11 : 9, ink, ink);
  for (const h of c.handles) t.disc(h, HANDLE_SIZE / 2, ink);
}

/** The Top and Side views' composition: each element edge-on, each camera with its wedge (§12.1). */
export function orthoTris(scene: Scene, t: Pen, shown: StagingDrawn['shown'], moving: Pen = t): void {
  for (const s of scene.segments ?? []) {
    drawSegment(s.selected ? moving : t, s);
    shown.segments++;
  }
  for (const c of scene.cameras ?? []) {
    drawCamera(t, c);
    shown.cameras++;
  }
}

/** A tick across the path at `at`, perpendicular to the neighbouring points' direction (taken in view pixels). */
function tick(t: Pen, at: Pt, prev: Pt | null, next: Pt | null): void {
  let [dx, dy] = t.direction(prev ?? at, next ?? at);
  const n = Math.hypot(dx, dy);
  if (n < 1e-9) {
    dx = 1;
    dy = 0;
  } else {
    dx /= n;
    dy /= n;
  }
  t.stroke(at, [-dy * MARKER_HALF, dx * MARKER_HALF], [dy * MARKER_HALF, -dx * MARKER_HALF], 1, MARKER_INK);
}

/** A peg ghost (05 line 373). */
export function drawGhost(t: Pen, g: StagingOverlay['ghosts'][number]): void {
  t.polyline(g.points, 1, GHOST_INK, false);
}

/** A pivot path (05 line 372). */
export function drawPivotPath(t: Pen, p: StagingOverlay['pivotPaths'][number]): void {
  t.polyline(p.points, 1, PIVOT_PATH_INK, false);
}

/** A motion path with its keyframes and control points (05 lines 371, 446); the points in `selected` (form 1.6,
 *  docs/canvas-format.md §15) in the selection accent. */
export function drawPath(t: Pen, p: StagingPath, selected: ReadonlySet<string> = NONE_SELECTED): void {
  t.polyline(p.points, 1.5, PATH_INK, false);
  for (const m of p.motionPoints) {
    const ink = selected.has(m.id) ? SELECTION_ACCENT : PATH_INK;
    if (m.kind === 'key') t.square(m.at, KEY_SIZE, ink, ink);
    else t.square(m.at, CONTROL_SIZE, HANDLE_FILL, ink);
  }
}

const NONE_SELECTED: ReadonlySet<string> = new Set();

/** A path's node at the current frame (drawn after its path; a frame change moves this alone, F-40 step 2). */
export function drawPathCurrent(t: Pen, p: StagingPath): void {
  if (!p.current) return;
  t.disc(p.current, 3.5, SELECTION_ACCENT);
}

/** One node's frame ticks (05 line 375), `list` in the pen's space in frame order: the neighbours give each its
 *  direction. */
export function drawTicks(t: Pen, list: readonly { frame: number; at: Pt }[]): void {
  list.forEach((m, i) => {
    tick(t, m.at, list[i - 1]?.at ?? null, list[i + 1]?.at ?? null);
  });
}

/** The markers grouped by node, each group in frame order. */
export function tickGroups(st: StagingOverlay): Map<string, { frame: number; at: Pt }[]> {
  const byNode = new Map<string, { frame: number; at: Pt }[]>();
  for (const m of st.markers) {
    const list = byNode.get(m.nodeId) ?? [];
    list.push({ frame: m.frame, at: m.at });
    byNode.set(m.nodeId, list);
  }
  for (const list of byNode.values()) list.sort((a, b) => a.frame - b.frame);
  return byNode;
}

/** One skeleton of the bone overlay (§19.6; design note 13 §3): each bone a line from root to tip, tapered by a wider
 *  disc at the root than at the tip, in the skeleton's bone colour (the selected one in the selection accent); the
 *  root marker a cross; the zones outlined. Returns the bones drawn. */
export function drawSkeleton(t: Pen, sk: StagingSkeleton): number {
  const ink = sk.colour;
  const faint: Rgba = [ink[0], ink[1], ink[2], Math.round(ink[3] * 0.55)];
  for (const z of sk.zones) t.polyline(z.points, 1, faint, true);
  for (const b of sk.bones) {
    const c = b.selected ? SELECTION_ACCENT : ink;
    t.line(b.root, b.tip, b.selected ? 3 : 2.5, c);
    t.disc(b.root, 4.5, c);
    t.disc(b.tip, 2.5, c);
  }
  if (sk.rootMarker) {
    t.stroke(sk.rootMarker, [-7, 0], [7, 0], 1.5, ink);
    t.stroke(sk.rootMarker, [0, -7], [0, 7], 1.5, ink);
  }
  return sk.bones.length;
}

/** A peg's element arms (05 line 374): a line to each attached element ending in a handle; the furniture's part. */
export function drawArm(t: Pen, a: StagingOverlay['arms'][number]): void {
  for (const q of a.to) {
    t.line(a.from, q, 1, ARM_INK);
    t.disc(q, HANDLE_SIZE / 2, ARM_INK);
  }
}

/** The scene tool's furniture over the selection (§12.2): its box, handles, pivot cross and circle (sizes in view
 *  pixels). */
export function drawFurniture(moving: Pen, f: StagingFurniture): { handles: number; circle: boolean } {
  // A Top or Side answer's plane parts draw the four corners (§14.1); the view pixels draw the box.
  const b = f.box;
  moving.polyline(
    f.corners ?? [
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
    if (h.kind === 'skew') moving.disc(h.at, HANDLE_SIZE / 2, SELECTION_ACCENT);
    else if (h.kind === 'rotate') {
      // The Record tool's rotation handle (05 §14.3 item 1; F-102 item 2): a disc on a stem from the box's top side.
      const top = Math.min(b[1], b[3]);
      moving.stroke(h.at, [0, 0], [0, top - h.at[1]], 1, SELECTION_ACCENT);
      moving.disc(h.at, HANDLE_SIZE / 2 + 1, SELECTION_ACCENT);
    } else if (h.kind === 'boneTip') {
      // The round tip handle (05 line 972; design note 13 §3; ruling F-130 item 5, C63B-R1S-05): a white disc edged in
      // the accent, the size of a square handle, in every tool that shows it (setup, manipulator, the Scale tool).
      moving.disc(h.at, HANDLE_SIZE / 2 + 1, SELECTION_ACCENT);
      moving.disc(h.at, HANDLE_SIZE / 2, HANDLE_FILL);
    } else moving.square(h.at, HANDLE_SIZE, HANDLE_FILL, SELECTION_ACCENT);
    handles++;
  }
  if (f.pivot) {
    const r = PIVOT_CROSS / 2;
    moving.stroke(f.pivot, [-r, 0], [r, 0], 1, SELECTION_ACCENT);
    moving.stroke(f.pivot, [0, -r], [0, r], 1, SELECTION_ACCENT);
  }
  let circle = false;
  if (f.circle) {
    const { centre, radius } = f.circle;
    // 64 sides, each a stroke about the centre (the radius in view pixels; 1 pixel wide, no joins, as a polyline).
    const ring: Pt[] = [];
    for (let k = 0; k < 64; k++) {
      const a = (k / 64) * 2 * Math.PI;
      ring.push([radius * Math.cos(a), radius * Math.sin(a)]);
    }
    ring.forEach((o, k) => {
      moving.stroke(centre, o, ring[(k + 1) % 64] ?? o, 1, SELECTION_ACCENT);
    });
    circle = true;
  }
  return { handles, circle };
}

/** A Drop Shadow's box and handles (§24.7), in the furniture's form. */
export function drawShadowHandles(moving: Pen, s: ShadowHandles): number {
  moving.polyline(s.corners, 1, SELECTION_ACCENT, true);
  for (const h of s.handles) {
    if (h.kind === 'skew') moving.disc(h.at, HANDLE_SIZE / 2, SELECTION_ACCENT);
    else moving.square(h.at, HANDLE_SIZE, HANDLE_FILL, SELECTION_ACCENT);
  }
  return s.handles.length;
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
    bones: 0,
  };
  // Segments, cameras and the furniture are view pixels already; the staging overlays go through `overlayToView`.
  const still = new ViewPen(t);
  const movingPen = new ViewPen(moving);
  if (scene.viewType === 'top' || scene.viewType === 'side') orthoTris(scene, still, shown, movingPen);
  const out = (): StagingDrawn => ({ tris: t, moving: split ? moving : new ViewTris(), shown });
  const st = scene.staging;
  if (!st) return out();
  const v = overlayToView(scene);
  const mapped = new ViewPen(t, v);
  for (const g of st.ghosts) {
    drawGhost(mapped, g);
    shown.ghosts++;
  }
  for (const p of st.pivotPaths) drawPivotPath(mapped, p);
  const selectedPoints = new Set(st.pointSelection);
  for (const p of st.paths) {
    drawPath(mapped, p, selectedPoints);
    drawPathCurrent(mapped, p);
    shown.paths++;
  }
  for (const list of tickGroups(st).values()) {
    drawTicks(mapped, list);
    shown.markers += list.length;
  }
  // Form 1.9 (§19.6): the bones, overlay space like the paths.
  for (const sk of st.bones ?? []) shown.bones += drawSkeleton(mapped, sk);
  // The arms are the Rotate tool's handles over the selected pegs (05 lines 374, 426): furniture, in its part, smoothed
  // by Smooth Tool Furniture (line 379) and moved with a drag's preview (ruling F-53 item 3, C61B-R2S-03).
  const movingMapped = new ViewPen(moving, v);
  for (const a of st.arms) {
    drawArm(movingMapped, a);
    shown.arms++;
  }
  // A Drop Shadow's handles (§24.7) stand in the selection's place with the Transform tool, whose furniture is M4's.
  if (st.shadow) shown.handles += drawShadowHandles(movingPen, st.shadow);
  const f = furniture ? st.furniture : null;
  if (f) {
    const drawn = drawFurniture(movingPen, f);
    shown.handles += drawn.handles;
    shown.circle = drawn.circle;
  }
  return out();
}

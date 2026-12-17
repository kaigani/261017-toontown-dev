// A scene tool's drag preview in a scene view (design note 4 §3.2; M6 C6.1b): the affine the moving part (the furniture
// and the selection) is drawn through, and the elements it moves when they are not the selection (an arm's or a ghost's).
// Taken out of CanvasView's `previewAt` (ruling F-137 item 2) so the drawn place is tested on the code the view runs.
import { apply, type Affine } from './geometry';
import { isBoneGrab } from './bonePreview';
import { isMotionGrab } from './motionPreview';
import { scenePreview, sceneToolPreview, type Box, type Pt } from './preview';
import { isRecordPress } from './recordDots';
import type { Scene } from './scene';
import { isShadowGrab } from './shadowDrag';
import { overlayToView } from './sceneOverlay';

/** The press as the view keeps it: its view point and the modifiers held then. */
export interface ScenePressState {
  p: Pt;
  constrain: boolean;
  alternate: boolean;
  tempSelect: boolean;
}

export interface SceneDragPreview {
  /** The affine the moving part is drawn through, or null (the moving part stays). */
  affine: Affine | null;
  /** The elements the affine moves when they are not the selection (an arm's children, a ghost's child), else null. */
  elements: Set<string> | null;
  /** The one node that the drag turns, when it is not the whole selection: an arm's peg. */
  node?: string;
}

const NONE: SceneDragPreview = { affine: null, elements: null };

/** The pivot that every selected node turns about, in view pixels, where nodes carry others; null when they differ. */
function sharedPivot(scene: Scene, cameraToView: Affine): Pt | null {
  const own = (scene.overlays?.pivots ?? []).map((p) => apply(cameraToView, p[0], p[1]));
  const all: Pt[] = [...own, ...(scene.staging?.carried ?? []).map((c): Pt => c.pivot)];
  const [first] = all;
  return first && all.every((p) => Math.hypot(p[0] - first[0], p[1] - first[1]) < 0.5) ? first : null;
}

/**
 * The preview of a scene-family drag from the press `press` to `now` (view pixels), for the press's grab `grab` and
 * tool `pressTool` (the kernel's press answer), with `sceneTool` the scene tool chosen.
 */
export function sceneDragPreview(
  scene: Scene,
  grab: Record<string, unknown> | null,
  pressTool: unknown,
  sceneTool: string,
  press: ScenePressState,
  now: Pt,
): SceneDragPreview {
  const g = grab;
  const move = (): Affine => [1, 0, 0, 1, now[0] - press.p[0], now[1] - press.p[1]];
  // A Motion tool drag moves a motion point, the indicator or the path, never the elements: its preview is the path's
  // (`motionAsk`), not the scene tools' element preview.
  if (isMotionGrab(g)) return NONE;
  // A bone drag's preview is the dry run's alone (`boneAsk`; design note 13 §11): its bones and furniture are already
  // where the release puts them, so no tool's own transform (Scale's box scale, a move of the selection) is applied on
  // top (ruling F-137 item 2, C63B-R2S-02), whatever tool grabbed the bone.
  if (isBoneGrab(g)) return NONE;
  // A Drop Shadow's drag changes its own transform (`shadowDrag`), no element's place; while its handles are shown a press
  // beside them grabs nothing of the selection.
  if (isShadowGrab(g) || (scene.staging?.shadow && !press.tempSelect)) return NONE;
  // A recording (05 §14.3): a move of the box from inside follows the pointer; a scale or rotation handle's drag shows
  // its dots only.
  if (isRecordPress(pressTool, g))
    return g?.['kind'] === 'inside' ? { affine: move(), elements: null } : NONE;
  // An element arm turns its peg's children about the peg's pivot; a peg ghost moves its child (05 lines 373-374).
  const st = scene.staging ?? null;
  if (g && st && (g['kind'] === 'arm' || g['kind'] === 'ghost')) {
    if (g['kind'] === 'ghost' && typeof g['childId'] === 'string') {
      return { affine: move(), elements: new Set([g['childId']]) };
    }
    const arm = st.arms.find((a) => a.pegId === g['pegId']);
    if (!arm) return NONE;
    const o = overlayToView(scene);
    const centre = apply(o, arm.from[0], arm.from[1]);
    return {
      affine: sceneToolPreview('rotate', [0, 0, 0, 0], centre, null, press.p, now, press.constrain),
      elements: new Set(arm.elementIds),
      node: arm.pegId,
    };
  }
  // The Top and Side views: every tool's furniture is the box, a move from inside it (design note 2 §4).
  if (scene.viewType === 'top' || scene.viewType === 'side') {
    const f = scene.staging?.furniture ?? null;
    if (!f) return NONE;
    const [x0, y0, x1, y1] = f.box;
    const inside = press.p[0] >= x0 && press.p[0] <= x1 && press.p[1] >= y0 && press.p[1] <= y1;
    return inside ? { affine: move(), elements: null } : NONE;
  }
  if (!scene.camera) return NONE;
  // The Rotate, Skew and Scale tools: from the answer's furniture (M6 C6.1b).
  const acting = press.tempSelect ? 'select' : sceneTool;
  if (acting === 'rotate' || acting === 'skew' || acting === 'scale') {
    const f = scene.staging?.furniture ?? null;
    if (!f) return NONE;
    const p1 = scene.overlays?.pivots.length === 1 ? scene.overlays.pivots[0] : undefined;
    const v = scene.camera.cameraToView;
    const one = st?.carried?.length ? sharedPivot(scene, v) : p1 ? apply(v, p1[0], p1[1]) : null;
    return {
      affine: sceneToolPreview(
        acting,
        f.box,
        f.pivot,
        f.circle?.centre ?? null,
        press.p,
        now,
        press.constrain,
        one,
      ),
      elements: null,
    };
  }
  // 05 §5.0 lines 393-394: the temporary-select modifier gives Select; the alternate modifier with Transform the Skew
  // tool (SI-151).
  const tool = press.tempSelect ? 'select' : sceneTool;
  const skew = tool === 'transform' && press.alternate;
  const v = scene.camera.cameraToView;
  if (st?.carried?.length) {
    // Pegs: the box is that of what they carry too, which the kernel alone knows (docs/canvas-format.md §25.8).
    const f = st.furniture;
    if (!f) return NONE;
    const marker = tool === 'transform' ? f.pivot : null;
    const affine = scenePreview(f.box, marker, press.p, now, press.constrain, skew, sharedPivot(scene, v));
    return { affine, elements: null };
  }
  if (!scene.overlays?.selectionUnion) return NONE;
  const u = scene.overlays.selectionUnion;
  const c = [apply(v, u[0], u[1]), apply(v, u[2], u[1]), apply(v, u[2], u[3]), apply(v, u[0], u[3])];
  const xs = c.map((q) => q[0]);
  const ys = c.map((q) => q[1]);
  const box: Box = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
  const p0 = scene.overlays.pivots[0];
  const pivot = tool === 'transform' && p0 ? apply(v, p0[0], p0[1]) : null;
  // One selected node: the preview turns, scales and skews about its pivot, as the commit does (SI-150).
  const anchor = scene.overlays.pivots.length === 1 && p0 ? apply(v, p0[0], p0[1]) : null;
  return { affine: scenePreview(box, pivot, press.p, now, press.constrain, skew, anchor), elements: null };
}

// The scene tools' hover cursor (05 line 359; design note 4 §3.2; M6 C6.1b): from the answer's furniture, in view
// pixels, with the kernel's hit rule (`scene_gesture::handle_at`: the pivot marker, corners, sides, skew handles, the
// rotation zone outside a corner; with the Rotate tool, anywhere around its circle; inside the box a move) and its
// radii (`gesture.rs` `HANDLE_PX`, `ROTATE_PX`); a pointing hand on a frame marker. The press is still classified by
// the kernel (`scene_gesture`): the cursor only shows what a press there would grab.
import { HANDLE_PX, ROTATE_PX } from './preview';
import type { StagingFurniture } from './sceneStaging';

type Pt = readonly [number, number];

/** The pick tolerance of a frame marker (05 §3.5; the kernel's `PICK_PX`). */
const MARKER_PX = 4;

const dist = (a: Pt, b: Pt) => Math.hypot(a[0] - b[0], a[1] - b[1]);

/** The cursor of a scaling handle (corner `i`: 0 top-left … 3 bottom-left; side `i`: 0 top, 1 right, 2 bottom, 3 left)
 *  and of a skew handle (outside side `i`: the shear runs along the side). */
function handleCursor(kind: 'corner' | 'side' | 'skew', i: number): string {
  if (kind === 'corner') return i % 2 === 0 ? 'nwse-resize' : 'nesw-resize';
  if (kind === 'side') return i % 2 === 0 ? 'ns-resize' : 'ew-resize';
  return i % 2 === 0 ? 'ew-resize' : 'ns-resize';
}

/** The bone tools act in the Camera view only (05 line 967; design note 13 §2): in the Top and Side views the cursor
 *  shows the tool unavailable (a press there does nothing: the kernel refuses it). */
export function boneToolUnavailable(viewType: string, tool: string): boolean {
  return (viewType === 'top' || viewType === 'side') && tool.startsWith('bone');
}

/** Whether a press is ignored whole (design note 13 §2; ruling F-130 item 6, C63B-R1S-06): a bone tool's press in the
 *  Top or Side view starts no collector, no scene press and no preview. The temporary pan (Space held) is the view's
 *  navigation, not the tool's press: it still pans. */
export function pressIgnored(viewType: string, tool: string, spaceHeld: boolean): boolean {
  return !spaceHeld && boneToolUnavailable(viewType, tool);
}

/**
 * The cursor over `p` (view pixels): `furniture` is the answer's (null without a selection), `markers` the frame
 * markers in view pixels. '' leaves the canvas's default.
 */
export function sceneCursor(furniture: StagingFurniture | null, markers: readonly Pt[], p: Pt): string {
  if (furniture) {
    const f = furniture;
    const tool = f.tool;
    if (f.pivot && tool !== 'scene:select' && tool !== 'scene:skew' && dist(f.pivot, p) <= HANDLE_PX)
      return 'crosshair';
    // The Rotate tool: a drag anywhere around its circle rotates (05 line 424; the kernel's `Handle::Circle`).
    if (tool === 'scene:rotate' && f.circle) return 'grab';
    for (const kind of ['corner', 'side', 'skew'] as const) {
      const h = f.handles.find((x) => x.kind === kind && dist(x.at, p) <= HANDLE_PX);
      if (h) return handleCursor(kind, h.index);
    }
    // The Record tool's rotation handle (form 1.8; F-102 item 2): a press there records rotation.
    if (f.handles.some((x) => x.kind === 'rotate' && dist(x.at, p) <= HANDLE_PX)) return 'grab';
    const [x0, y0, x1, y1] = f.box;
    const inside = p[0] >= x0 && p[0] <= x1 && p[1] >= y0 && p[1] <= y1;
    // The rotation zone outside a corner: Select and Transform rotate there, the Record tool records rotation.
    const rotating = tool === 'scene:select' || tool === 'scene:transform' || tool === 'scene:record';
    if (!inside && rotating && f.handles.some((h) => h.kind === 'corner')) {
      const corners: Pt[] = [
        [x0, y0],
        [x1, y0],
        [x1, y1],
        [x0, y1],
      ];
      if (corners.some((c) => dist(c, p) <= ROTATE_PX)) return 'grab';
    }
    if (inside) return 'move';
  }
  if (markers.some((m) => dist(m, p) <= MARKER_PX)) return 'pointer';
  return '';
}

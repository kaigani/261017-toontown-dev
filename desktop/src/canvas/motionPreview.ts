// The Motion tool's drag preview (05 §9.5; design note 10 §4; ruling F-62): while a motion point is dragged, the window
// asks `scene_path_preview` for the node's path through the dragged point (the release's own command as a dry run, so
// the committed path equals the last preview) and draws it over the view; the release's answer, then the scene,
// replace it. One read in flight, the newest position wins.
import { ViewPen, ViewTris, type Affine } from './geometry';
import { drawPath, drawPathCurrent } from './sceneOverlay';
import { stagingPathOf } from './sceneStaging';

/** Whether a scene press's grab is a Motion tool point drag (the only drag the preview reads). */
export function isMotionPointGrab(grab: Record<string, unknown> | null): boolean {
  return grab?.['kind'] === 'motionPoint';
}

/** Whether a scene press's grab belongs to the Motion tool (a point, the current-frame indicator, the path): its drag
 *  moves no element, so the scene tools' element preview is not drawn for it. */
export function isMotionGrab(grab: Record<string, unknown> | null): boolean {
  const k = grab?.['kind'];
  return k === 'motionPoint' || k === 'indicator' || k === 'path';
}

/**
 * The preview's triangles from a `scene_path_preview` answer (`{path}`, the path as the scene answer draws it, in the
 * overlay's space; `null` when the node has no path to draw), mapped to view pixels by `toView` (the Camera view's
 * camera-to-view; identity in the Top and Side views). A malformed answer throws (the caller draws nothing).
 */
export function motionPreviewTris(answer: unknown, toView: Affine): ViewTris | null {
  if (typeof answer !== 'object' || answer === null || !('path' in answer)) {
    throw new TypeError('scene_path_preview: no `path` member');
  }
  const raw = answer.path;
  if (raw === null) return null;
  const path = stagingPathOf(raw, 'path');
  const t = new ViewTris();
  const pen = new ViewPen(t, toView);
  drawPath(pen, path);
  drawPathCurrent(pen, path);
  return t;
}

/**
 * One read in flight, the newest position wins: `ask(p)` sends at once when nothing is in flight, else keeps `p` as the
 * next; when the read answers, the kept position (if any) is sent. `stop()` drops the kept position and makes every
 * later answer ignored (the release or an abort ends the drag).
 */
export class LatestAsk<P, A> {
  private inFlight = false;
  private next: P | null = null;
  private stopped = false;

  constructor(
    private readonly read: (p: P) => Promise<A>,
    private readonly answer: (a: A) => void,
    private readonly failed: (e: unknown) => void = () => undefined,
  ) {}

  ask(p: P): void {
    if (this.stopped) return;
    if (this.inFlight) {
      this.next = p;
      return;
    }
    this.inFlight = true;
    this.read(p).then(
      (a) => {
        this.settle();
        if (!this.stopped) this.answer(a);
      },
      (e: unknown) => {
        this.settle();
        if (!this.stopped) this.failed(e);
      },
    );
  }

  stop(): void {
    this.stopped = true;
    this.next = null;
  }

  private settle(): void {
    this.inFlight = false;
    const p = this.next;
    this.next = null;
    if (p !== null && !this.stopped) this.ask(p);
  }
}

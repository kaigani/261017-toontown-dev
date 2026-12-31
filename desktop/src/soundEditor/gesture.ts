// The sound element editor's gestures (07 §9.2, §9.3, §9.5; M8 design note 6 §3, §4): pure functions from the panel's
// geometry and a press and release to what the window shows meanwhile (a ghost) and the commands it sends at the
// release. The kernel checks every value again; the clamps here are 07's rules, so a ghost shows where the drag stops.
import { startRange, stopRange, type EditorPlacement, type EnvelopePoint } from './model';

type Json = Record<string, unknown>;
/** The commands the editor's gestures send (the window gesture rows `soundEditor:*`, ruling D-35). */
export type GestureCommandId =
  | 'sound.editor.state.set'
  | 'sound.placement.move'
  | 'sound.placement.trim'
  | 'sound.placement.set'
  | 'sound.envelope.point.add'
  | 'sound.envelope.point.move'
  | 'sound.envelope.point.remove';
export type Command = readonly [GestureCommandId, Json];

/** Sends one planned command through `run`: each id is a literal call here, so the parity gate finds the call site of
 *  every command a window gesture row names (D-35). */
export function sendPlanned<T>(
  run: (command: string, params: Json) => Promise<T>,
  [id, params]: Command,
): Promise<T> {
  switch (id) {
    case 'sound.editor.state.set':
      return run('sound.editor.state.set', params);
    case 'sound.placement.move':
      return run('sound.placement.move', params);
    case 'sound.placement.trim':
      return run('sound.placement.trim', params);
    case 'sound.placement.set':
      return run('sound.placement.set', params);
    case 'sound.envelope.point.add':
      return run('sound.envelope.point.add', params);
    case 'sound.envelope.point.move':
      return run('sound.envelope.point.move', params);
    case 'sound.envelope.point.remove':
      return run('sound.envelope.point.remove', params);
  }
}

/** The element panel's rows (pixels): the frame ruler, the placements' bars, the lip-sync strip. */
export const ELEMENT = { ruler: 18, barTop: 22, barHeight: 28, strip: 14, handle: 6 } as const;
/** The current-sound panel's rows (pixels): the seconds ruler, then the band and the envelope's area. */
export const SOURCE = { ruler: 18, handle: 5, pointRadius: 5, lineSlop: 4 } as const;
/** The current-sound panel's height (pixels), its ruler included. */
export const SOURCE_HEIGHT = 120;
/** A press that moves less than this is a click. */
export const DRAG_THRESHOLD = 4;

/** Pixels per frame on the element panel at a zoom (0-100, 07 §9.4): 4 at 0, 16 at 50, 64 at 100. */
export function framePx(zoom: number): number {
  return 16 * 2 ** ((Math.min(100, Math.max(0, zoom)) - 50) / 25);
}

/** Pixels per second on the current-sound panel at a zoom: 40 at 0, 160 at 50, 640 at 100. */
export function secondPx(zoom: number): number {
  return 160 * 2 ** ((Math.min(100, Math.max(0, zoom)) - 50) / 25);
}

/** The element panel's horizontal geometry: frame 1's left edge at x = −scroll. */
export interface FrameAxis {
  readonly zoom: number;
  readonly scroll: number;
}

export const frameLeft = (a: FrameAxis, f: number): number => (f - 1) * framePx(a.zoom) - a.scroll;
export const frameAt = (a: FrameAxis, x: number): number =>
  Math.max(1, Math.floor((x + a.scroll) / framePx(a.zoom)) + 1);

/** What a press on the element panel takes. */
export type ElementTarget =
  | { readonly kind: 'ruler' }
  | { readonly kind: 'body' | 'start' | 'stop'; readonly index: number }
  | { readonly kind: 'none' };

export function elementTarget(
  a: FrameAxis,
  list: readonly EditorPlacement[],
  x: number,
  y: number,
): ElementTarget {
  if (y < ELEMENT.ruler) return { kind: 'ruler' };
  if (y < ELEMENT.barTop || y >= ELEMENT.barTop + ELEMENT.barHeight) return { kind: 'none' };
  for (let i = 0; i < list.length; i++) {
    const p = list[i];
    if (!p) continue;
    const left = frameLeft(a, p.startFrame);
    const right = frameLeft(a, p.stopFrame + 1);
    if (x < left || x >= right) continue;
    // A bar narrower than its two handles is taken by its body (the frame fields still edit it).
    if (right - left >= 3 * ELEMENT.handle) {
      if (x < left + ELEMENT.handle) return { kind: 'start', index: i };
      if (x >= right - ELEMENT.handle) return { kind: 'stop', index: i };
    }
    return { kind: 'body', index: i };
  }
  return { kind: 'none' };
}

/** The element panel's ghost while a bar is dragged: the frames it would cover. */
export interface ElementGhost {
  readonly index: number;
  readonly from: number;
  readonly to: number;
}

/** A drag (press x0, now x1) on the element panel: the ghost to draw and the commands its release sends. */
export function elementDrag(
  a: FrameAxis,
  list: readonly EditorPlacement[],
  target: ElementTarget,
  x0: number,
  x1: number,
): { readonly ghost: ElementGhost | null; readonly commands: Command[] } {
  const dragged = Math.abs(x1 - x0) >= DRAG_THRESHOLD;
  if (target.kind === 'ruler') {
    return { ghost: null, commands: [['sound.editor.state.set', { currentFrame: frameAt(a, x1) }]] };
  }
  if (target.kind === 'none') return { ghost: null, commands: [] };
  const p = list[target.index];
  if (!p) return { ghost: null, commands: [] };
  const select: Command = ['sound.editor.state.set', { selectedPlacementId: p.id }];
  if (!dragged) return { ghost: null, commands: [select] };
  const df = Math.round((x1 - x0) / framePx(a.zoom));
  if (target.kind === 'stop') {
    const r = stopRange(list, target.index);
    const stop = r ? Math.min(r.max, Math.max(r.min, p.stopFrame + df)) : p.stopFrame;
    return {
      ghost: { index: target.index, from: p.startFrame, to: stop },
      commands: [select, ['sound.placement.trim', { placementId: p.id, stopFrame: stop }]],
    };
  }
  // The body and the start handle both move the placement, its length kept (07 §9.2); drags stop at the neighbours.
  const r = startRange(list, target.index);
  const start = r ? Math.min(r.max, Math.max(r.min, p.startFrame + df)) : p.startFrame;
  return {
    ghost: { index: target.index, from: start, to: start + p.stopFrame - p.startFrame },
    commands: [
      select,
      ['sound.placement.move', { placementId: p.id, startFrame: start, onOverlap: 'clamp' }],
    ],
  };
}

/** The current-sound panel's geometry: time 0's x at −scroll; levels from full at the top of the area to 0 at its
 *  bottom. */
export interface SourceAxis {
  readonly zoom: number;
  readonly scroll: number;
  /** The panel's height in pixels (the ruler included). */
  readonly height: number;
}

export const timeX = (a: SourceAxis, t: number): number => t * secondPx(a.zoom) - a.scroll;
export const timeAt = (a: SourceAxis, x: number): number => Math.max(0, (x + a.scroll) / secondPx(a.zoom));
const areaHeight = (a: SourceAxis): number => Math.max(1, a.height - SOURCE.ruler);
export const levelY = (a: SourceAxis, level: number): number => SOURCE.ruler + (1 - level) * areaHeight(a);
export const levelAt = (a: SourceAxis, y: number): number =>
  Math.min(1, Math.max(0, 1 - (y - SOURCE.ruler) / areaHeight(a)));

/** The envelope's gain at a time (07 §9.5): linear between points, held before the first and after the last, 1.0
 *  without points. The left level (mono sources use it; the line shows it). */
export function envelopeAt(points: readonly EnvelopePoint[], t: number): number {
  const first = points[0];
  if (!first) return 1;
  if (t <= first.time) return first.left;
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1];
    const b = points[i];
    if (!a || !b) continue;
    if (t <= b.time) {
      const span = b.time - a.time;
      return span <= 0 ? b.left : a.left + ((t - a.time) / span) * (b.left - a.left);
    }
  }
  return points[points.length - 1]?.left ?? 1;
}

export type SourceTarget =
  | { readonly kind: 'in' | 'out' | 'band' | 'line' | 'pointer' }
  | { readonly kind: 'point'; readonly index: number }
  | { readonly kind: 'none' };

/** What a press on the current-sound panel takes: a point first, then a handle, the envelope's line, the band. */
export function sourceTarget(a: SourceAxis, p: EditorPlacement, x: number, y: number): SourceTarget {
  // The seconds ruler carries the playback pointer (07 §9.3): a click or a drag there sets it.
  if (y < SOURCE.ruler) return { kind: 'pointer' };
  for (let i = 0; i < p.envelope.length; i++) {
    const e = p.envelope[i];
    if (!e) continue;
    if (Math.hypot(x - timeX(a, e.time), y - levelY(a, e.left)) <= SOURCE.pointRadius)
      return { kind: 'point', index: i };
  }
  if (Math.abs(x - timeX(a, p.inPoint)) <= SOURCE.handle) return { kind: 'in' };
  if (Math.abs(x - timeX(a, p.outPoint)) <= SOURCE.handle) return { kind: 'out' };
  const t = timeAt(a, x);
  if (t < p.inPoint || t > p.outPoint) return { kind: 'none' };
  if (Math.abs(y - levelY(a, envelopeAt(p.envelope, t))) <= SOURCE.lineSlop) return { kind: 'line' };
  return { kind: 'band' };
}

/** The current-sound panel's ghost: the kept range, or a point where it would go (null: removed). */
export interface SourceGhost {
  readonly inPoint: number;
  readonly outPoint: number;
  readonly point?: { readonly index: number; readonly at: EnvelopePoint | null };
  /** The playback pointer where it would go. */
  readonly pointer?: number;
}

const ms = (t: number): number => Math.round(t * 1000) / 1000;
/** The shortest kept segment (07: in-point < out-point). */
const MIN_KEPT = 0.001;

/** A drag on the current-sound panel (press (x0, y0), now (x1, y1)). `constrain`: the level only (07 §9.5). */
export function sourceDrag(
  a: SourceAxis,
  p: EditorPlacement,
  target: SourceTarget,
  from: { x: number; y: number },
  to: { x: number; y: number },
  constrain: boolean,
): { readonly ghost: SourceGhost | null; readonly commands: Command[] } {
  const dragged = Math.hypot(to.x - from.x, to.y - from.y) >= DRAG_THRESHOLD;
  const dt = (to.x - from.x) / secondPx(a.zoom);
  const id = p.id;
  switch (target.kind) {
    case 'in': {
      if (!dragged) return { ghost: null, commands: [] };
      const inPoint = ms(Math.min(p.outPoint - MIN_KEPT, Math.max(0, p.inPoint + dt)));
      return {
        ghost: { inPoint, outPoint: p.outPoint },
        commands: [['sound.placement.set', { placementId: id, inPoint }]],
      };
    }
    case 'out': {
      if (!dragged) return { ghost: null, commands: [] };
      // The source's duration bounds it too: the kernel's (it reads the asset; design note 1 gives the window its
      // duration).
      const outPoint = ms(Math.max(p.inPoint + MIN_KEPT, p.outPoint + dt));
      return {
        ghost: { inPoint: p.inPoint, outPoint },
        commands: [['sound.placement.set', { placementId: id, outPoint }]],
      };
    }
    case 'band': {
      if (!dragged) return { ghost: null, commands: [] };
      const shift = Math.max(-p.inPoint, dt);
      const inPoint = ms(p.inPoint + shift);
      const outPoint = ms(p.outPoint + shift);
      return {
        ghost: { inPoint, outPoint },
        commands: [['sound.placement.set', { placementId: id, inPoint, outPoint }]],
      };
    }
    case 'pointer': {
      // Within the kept range (the kernel's bound): a click puts it there, a drag follows the pointer.
      const pointer = ms(Math.min(p.outPoint, Math.max(p.inPoint, timeAt(a, to.x))));
      return {
        ghost: { inPoint: p.inPoint, outPoint: p.outPoint, pointer },
        commands: [['sound.editor.state.set', { pointer }]],
      };
    }
    case 'line': {
      // A click on the line adds a point there (07 §9.5); a drag from the line does nothing more.
      if (dragged) return { ghost: null, commands: [] };
      const level = Math.round(levelAt(a, from.y) * 1000) / 1000;
      return {
        ghost: null,
        commands: [
          [
            'sound.envelope.point.add',
            { placementId: id, time: ms(timeAt(a, from.x)), left: level, right: level },
          ],
        ],
      };
    }
    case 'point': {
      const e = p.envelope[target.index];
      if (!e || !dragged) return { ghost: null, commands: [] };
      // Dragged out of the panel vertically: removed (07 §9.5).
      if (to.y < 0 || to.y > a.height) {
        return {
          ghost: { inPoint: p.inPoint, outPoint: p.outPoint, point: { index: target.index, at: null } },
          commands: [['sound.envelope.point.remove', { placementId: id, index: target.index }]],
        };
      }
      const prev = p.envelope[target.index - 1];
      const next = p.envelope[target.index + 1];
      const time = constrain
        ? e.time
        : ms(Math.min(next ? next.time : Number.MAX_VALUE, Math.max(prev ? prev.time : 0, e.time + dt)));
      const level = Math.round(levelAt(a, levelY(a, e.left) + (to.y - from.y)) * 1000) / 1000;
      return {
        ghost: {
          inPoint: p.inPoint,
          outPoint: p.outPoint,
          point: { index: target.index, at: { time, left: level, right: level } },
        },
        commands: [
          [
            'sound.envelope.point.move',
            constrain
              ? { placementId: id, index: target.index, left: level, right: level }
              : { placementId: id, index: target.index, time, left: level, right: level },
          ],
        ],
      };
    }
    default:
      return { ghost: null, commands: [] };
  }
}

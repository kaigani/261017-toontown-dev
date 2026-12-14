// The Record tool's dots while dragging (05 §14.3 item 2, §14.4 step 1; design note 10 §6; ruling F-34): the window
// keeps the drag's samples (seconds from the press, view pixels) and asks `record_dots` for the frames the release would
// key, one dot per frame at the pointer's position then (the kernel's resampling, so the dots are what will be keyed).
// One read in flight, the newest samples win (`LatestAsk`). The release's `anim.record.run` and the scene replace them.
import { ViewTris } from './geometry';
import type { WireEvent } from './input';
import type { Rgba } from './scene';

/** Whether a scene press is a Record tool recording: the acting tool is the Record tool and it grabbed the box (its
 *  inside, a corner or side scale handle, or the rotation handle; the kernel's `record_kind`). */
export function isRecordPress(tool: unknown, grab: Record<string, unknown> | null): boolean {
  if (tool !== 'scene:record') return false;
  const h = grab?.['handle'];
  return (
    grab?.['kind'] === 'inside' ||
    (grab?.['kind'] === 'handle' && (h === 'corner' || h === 'side' || h === 'rotate'))
  );
}

export interface RecordSample {
  readonly t: number;
  readonly x: number;
  readonly y: number;
}

/** The drag's samples from the gesture's events: the press and each move, at the summed `dt` (milliseconds since the
 *  previous event) in seconds from the press, as the release's commit gives the kernel. */
export function recordSamples(events: readonly WireEvent[]): RecordSample[] {
  const out: RecordSample[] = [];
  let ms = 0;
  for (const e of events) {
    ms += e.dt;
    if (e.type === 'down' || e.type === 'move' || e.type === 'up') out.push({ t: ms / 1000, x: e.x, y: e.y });
  }
  return out;
}

export interface RecordDot {
  readonly frame: number;
  readonly at: readonly [number, number];
}

/** The dots of a `record_dots` answer (`{dots: [{frame, at: [x, y]}]}`, view pixels). A malformed answer throws. */
export function recordDotsOf(answer: unknown): RecordDot[] {
  const dots = (answer as { dots?: unknown } | null)?.dots;
  if (!Array.isArray(dots)) throw new TypeError('record_dots: no `dots` member');
  return dots.map((d: unknown) => {
    const frame = (d as { frame?: unknown }).frame;
    const at = (d as { at?: unknown }).at;
    if (
      typeof frame !== 'number' ||
      !Array.isArray(at) ||
      typeof at[0] !== 'number' ||
      typeof at[1] !== 'number'
    ) {
      throw new TypeError('record_dots: a dot is {frame, at: [x, y]}');
    }
    return { frame, at: [at[0], at[1]] as const };
  });
}

/** A held recording's current frame (ruling F-102 item 3; 05 line 1049): `start` the press's frame (the first dot's),
 *  `at` the frame the window last made current. */
export interface RecordFrame {
  readonly start: number;
  readonly at: number;
}

/** The frame a dots answer makes current: its newest dot's, when that is not the frame already made current; null when
 *  the frame stays (no dots, or the same frame). */
export function recordFrameFollow(prev: RecordFrame | null, dots: readonly RecordDot[]): RecordFrame | null {
  const first = dots[0];
  const last = dots[dots.length - 1];
  if (!first || !last || prev?.at === last.frame) return null;
  return { start: prev?.start ?? first.frame, at: last.frame };
}

/** The frame a cancelled or refused recording puts back: the press's, when the recording moved the frame; else null. */
export function recordFrameBackTo(rf: RecordFrame | null): number | null {
  return rf && rf.at !== rf.start ? rf.start : null;
}

/** The dot's radius in view pixels; the newest dot is drawn twice as large (the frame the recording has reached). */
export const DOT_RADIUS = 2.5;
const DOT_COLOUR: Rgba = [240, 115, 25, 255];

/** The dots as view-pixel triangles: a disc per recorded frame, the newest twice the size. */
export function recordDotsTris(dots: readonly RecordDot[]): ViewTris | null {
  if (dots.length === 0) return null;
  const t = new ViewTris();
  dots.forEach((d, i) => {
    t.disc(d.at[0], d.at[1], i === dots.length - 1 ? DOT_RADIUS * 2 : DOT_RADIUS, DOT_COLOUR);
  });
  return t;
}

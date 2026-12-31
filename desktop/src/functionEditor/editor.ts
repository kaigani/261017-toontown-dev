// The function editor's state and gestures as data (05 §11; M6 C6.2b, design note 10 §3): the panel's pure parts,
// tested apart from the panel.
import { frameAt, timingRange, valueAt, type HandleOffset, type Plot, type PlotHit } from './plot';

/** `anim.functionEditor.get`'s answer (ruling F-61). */
export interface EditorState {
  nodeId: string;
  channel: string;
  projection: string;
  selectedFrames: number[];
  syncFrame: boolean;
  view: {
    grid: boolean;
    zoomX: number;
    zoomY: number;
    showPanel: boolean;
    showToolbars: boolean;
    panelSide: string;
  };
}

/** One channel of `anim.function.list`. */
export interface ListedChannel {
  channel: string;
  curveType: string | null;
  keyCount: number;
  allowedCurveTypes: string[];
}

/** The path channel: its plot is one projection (05 §11.4); its key commands name `position.<axis>`. */
export const PATH = 'position';
export const EASINGS = [
  'constant',
  'linear',
  'easeInOut',
  'fastInOut',
  'extremeEaseInOut',
  'extremeFastInOut',
  'slowAcceleration',
  'slowDeceleration',
] as const;

/** The channel the key commands take: a path projection's coordinate, else the channel. */
/** What a person reads for each channel (05 line 829's words; ruling F-106): the ids stay the commands' own. */
const CHANNEL_LABELS: Record<string, string> = {
  position: 'motion path',
  'pivot.x': 'pivot path',
  'pivot.y': 'pivot path',
  'scale.x': 'scale X',
  'scale.y': 'scale Y',
  fov: 'FOV',
  'bone.x': 'position X',
  'bone.y': 'position Y',
  'bone.length': 'length',
};

/** A channel's label (its id where 05 uses the id's word: velocity, rotation, skew). */
export function channelLabel(channel: string): string {
  return CHANNEL_LABELS[channel] ?? channel;
}

export function functionOf(s: Pick<EditorState, 'channel' | 'projection'>): string {
  return s.channel === PATH ? `${PATH}.${s.projection || 'x'}` : s.channel;
}

export function editorStateOf(v: unknown): EditorState | null {
  if (typeof v !== 'object' || v === null) return null;
  const o = v as Record<string, unknown>;
  const view = (typeof o['view'] === 'object' && o['view'] !== null ? o['view'] : {}) as Record<
    string,
    unknown
  >;
  if (typeof o['nodeId'] !== 'string' || typeof o['channel'] !== 'string') return null;
  return {
    nodeId: o['nodeId'],
    channel: o['channel'],
    projection: typeof o['projection'] === 'string' ? o['projection'] : '',
    selectedFrames: Array.isArray(o['selectedFrames'])
      ? (o['selectedFrames'] as unknown[]).filter((f): f is number => typeof f === 'number')
      : [],
    syncFrame: o['syncFrame'] === true,
    view: {
      grid: view['grid'] !== false,
      zoomX: typeof view['zoomX'] === 'number' ? view['zoomX'] : 1,
      zoomY: typeof view['zoomY'] === 'number' ? view['zoomY'] : 1,
      showPanel: view['showPanel'] !== false,
      showToolbars: view['showToolbars'] !== false,
      panelSide: typeof view['panelSide'] === 'string' ? view['panelSide'] : 'right',
    },
  };
}

/** The interim modifiers of the plot (SI-237, SI-241). */
export function plotAction(
  hit: PlotHit,
  mods: { alt: boolean; primary: boolean; shift: boolean },
  moved: boolean,
): 'add' | 'remove' | 'duplicate' | 'timing' | 'value' | 'handle' | 'point' | 'select' | 'none' {
  if (!moved) {
    // A click on a handle is a click on its key (F-106 item 2: zero-length handles lie on their key, and a press and
    // release with no move selects it, 05 line 846; the first-move rule is for drags).
    const onKey = hit.kind === 'key' || (hit.kind === 'handle' && hit.pick === 'keyAndHandles');
    if (mods.alt && hit.kind === 'curve') return 'add';
    if (mods.alt && onKey) return 'remove';
    return hit.kind === 'key' || hit.kind === 'handle' || hit.kind === 'controlPoint' ? 'select' : 'none';
  }
  if (hit.kind === 'handle') return 'handle';
  // A path projection's control point: only its value moves (05 lines 858-859; F-99 item 3).
  if (hit.kind === 'controlPoint') return 'point';
  if (hit.kind !== 'key') return 'none';
  if (mods.primary) return 'duplicate';
  if (mods.shift) return 'timing';
  return 'value';
}

/** The dragged key's edit (`anim.function.key.set`'s `preview` and parameters but the node and channel). */
export function dragEdit(
  plot: Plot,
  hit: PlotHit,
  action: ReturnType<typeof plotAction>,
  x: number,
  y: number,
): Record<string, unknown> | null {
  if (hit.kind === 'handle') {
    const k = plot.keys[hit.index];
    if (!k) return null;
    return { frame: k.frame, [hit.side]: { dt: frameAt(plot, x) - k.frame, dv: valueAt(plot, y) - k.value } };
  }
  if (hit.kind === 'controlPoint') {
    const c = plot.controlPoints[hit.index];
    return c && action === 'point' ? { frame: c.frame, value: valueAt(plot, y), pointId: c.id } : null;
  }
  if (hit.kind !== 'key') return null;
  const k = plot.keys[hit.index];
  if (!k) return null;
  if (action === 'value') {
    const v = valueAt(plot, y);
    return { frame: k.frame, value: plot.whole ? Math.round(v) : v };
  }
  if (action === 'timing' || action === 'duplicate') {
    const [lo, hi] = action === 'timing' ? timingRange(plot, hit.index) : [-Infinity, Infinity];
    return { frame: k.frame, newFrame: Math.min(hi, Math.max(lo, Math.round(frameAt(plot, x)))) };
  }
  return null;
}

/** What a press grabbed, by identity (ruling F-99 item 2): the key's object id (F-80) or the control point's, with its
 *  frame and value at the press. A drag follows this, never the index. */
export interface Grabbed {
  readonly kind: 'key' | 'handle' | 'controlPoint';
  readonly id: string | null;
  readonly frame: number;
  readonly value: number;
  readonly side?: 'left' | 'right';
}

/** The identity of a press's hit, or null for the curve and nothing. */
export function grabbedOf(plot: Plot, hit: PlotHit): Grabbed | null {
  if (hit.kind === 'key' || hit.kind === 'handle') {
    const k = plot.keys[hit.index];
    if (!k) return null;
    return {
      kind: hit.kind,
      id: k.id,
      frame: k.frame,
      value: k.value,
      ...(hit.kind === 'handle' ? { side: hit.side } : {}),
    };
  }
  if (hit.kind === 'controlPoint') {
    const c = plot.controlPoints[hit.index];
    return c ? { kind: 'controlPoint', id: c.id, frame: c.frame, value: c.value } : null;
  }
  return null;
}

/** The grabbed key, handle or control point in a newer plot, as a hit with its index there; null when it is gone or
 *  changed under the drag (its frame or value differs from the press's): the drag then ends and commits nothing. */
export function regrab(plot: Plot, g: Grabbed): PlotHit | null {
  const same = (frame: number, value: number) => frame === g.frame && Math.abs(value - g.value) < 1e-9;
  if (g.kind === 'controlPoint') {
    const i = plot.controlPoints.findIndex((c) => c.id === g.id);
    const c = plot.controlPoints[i];
    return c && same(c.frame, c.value) ? { kind: 'controlPoint', index: i } : null;
  }
  const i =
    g.id === null
      ? plot.keys.findIndex((k) => k.frame === g.frame)
      : plot.keys.findIndex((k) => k.id === g.id);
  const k = plot.keys[i];
  if (!k || !same(k.frame, k.value)) return null;
  return g.kind === 'handle' && g.side
    ? { kind: 'handle', index: i, side: g.side }
    : { kind: 'key', index: i };
}

/** A handle as the values panel shows it (05 lines 769-770): the angle, -90 to +90 degrees, from the value change per
 *  frame in display units, and the length, the distance to the key point in the same units. `factor` converts the
 *  channel's value units to display units (a distance's coordinate unit; 1 otherwise). */
export function handleFields(
  o: HandleOffset,
  side: 'left' | 'right',
  factor: number,
): { angle: number; length: number } {
  const s = side === 'right' ? 1 : -1;
  const dv = o.dv * factor;
  const angle = o.dt === 0 && dv === 0 ? 0 : (Math.atan2(s * dv, s * o.dt) * 180) / Math.PI;
  return { angle, length: Math.hypot(o.dt, dv) };
}

/** The length (frames) an angle typed on a zero-length handle gives it: a third of the frame gap to the neighbouring
 *  key on that side, 1 frame at the curve's end (a zero length has no direction to turn; F-99 item 7, found with real
 *  input in the fix round's rows). */
export function defaultHandleLength(
  frames: readonly number[],
  frame: number,
  side: 'left' | 'right',
): number {
  const i = frames.indexOf(frame);
  const n = i < 0 ? undefined : frames[side === 'left' ? i - 1 : i + 1];
  return n === undefined ? 1 : Math.abs(frame - n) / 3;
}

/** The offset `{dt, dv}` a handle's angle and length give (the inverse of `handleFields`): dt points away from the key
 *  on the handle's side, the angle is kept within -90 to +90 degrees. */
export function handleOffset(
  angle: number,
  length: number,
  side: 'left' | 'right',
  factor: number,
): HandleOffset {
  const s = side === 'right' ? 1 : -1;
  const a = (Math.max(-90, Math.min(90, angle)) * Math.PI) / 180;
  const len = Math.max(0, length);
  const tidy = (v: number) => Number(v.toFixed(9));
  return { dt: tidy(s * len * Math.cos(a)), dv: tidy((s * len * Math.sin(a)) / factor) };
}

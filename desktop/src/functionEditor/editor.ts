// The function editor's state and gestures as data (05 §11; M6 C6.2b, design note 10 §3): the panel's pure parts,
// tested apart from the panel.
import { frameAt, timingRange, valueAt, type Plot, type PlotHit } from './plot';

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
): 'add' | 'remove' | 'duplicate' | 'timing' | 'value' | 'handle' | 'select' | 'none' {
  if (!moved) {
    if (mods.alt && hit.kind === 'curve') return 'add';
    if (mods.alt && hit.kind === 'key') return 'remove';
    return hit.kind === 'key' || hit.kind === 'controlPoint' ? 'select' : 'none';
  }
  if (hit.kind === 'handle') return 'handle';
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
  if (hit.kind !== 'key') return null;
  const k = plot.keys[hit.index];
  if (!k) return null;
  if (action === 'value') return { frame: k.frame, value: valueAt(plot, y) };
  if (action === 'timing' || action === 'duplicate') {
    const [lo, hi] = action === 'timing' ? timingRange(plot, hit.index) : [-Infinity, Infinity];
    return { frame: k.frame, newFrame: Math.min(hi, Math.max(lo, Math.round(frameAt(plot, x)))) };
  }
  return null;
}

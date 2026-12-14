// The motion point page's model (05 §9.4; design note 10 §4): the `motion_points` read's answer, and the values the
// page shows for one or several selected points. Pure: no engine, no DOM.

/** A selected motion point as the page shows it. */
export interface MotionPoint {
  readonly id: string;
  readonly nodeId: string;
  readonly nodeName: string;
  readonly kind: 'key' | 'control';
  readonly frame: number;
  readonly x: number;
  readonly y: number;
  readonly z: number;
  readonly tension: number;
  readonly continuity: number;
  readonly bias: number;
  /** Keyframes only. */
  readonly constantSegment: boolean;
  /** Keyframes only: the node's animated values at the keyframe's frame. */
  readonly atFrame: {
    readonly rotation: number;
    readonly scale: { readonly x: number; readonly y: number };
    readonly pivot: { readonly x: number; readonly y: number };
  } | null;
}

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});
const num = (v: unknown, at: string): number => {
  if (typeof v !== 'number' || !Number.isFinite(v)) throw new TypeError(`${at}: not a number`);
  return v;
};
const str = (v: unknown, at: string): string => {
  if (typeof v !== 'string') throw new TypeError(`${at}: not a string`);
  return v;
};
const xy = (v: unknown, at: string) => {
  const o = obj(v);
  return { x: num(o['x'], `${at}/x`), y: num(o['y'], `${at}/y`) };
};

/** The `motion_points` answer (`{points}`); a malformed answer throws (the page then shows nothing selected). */
export function parseMotionPoints(answer: unknown): MotionPoint[] {
  const list = obj(answer)['points'];
  if (!Array.isArray(list)) throw new TypeError('points: not a list');
  return list.map((v, i) => {
    const at = `points/${String(i)}`;
    const p = obj(v);
    const kind = p['kind'];
    if (kind !== 'key' && kind !== 'control') throw new TypeError(`${at}/kind: not key or control`);
    const f = p['atFrame'];
    return {
      id: str(p['id'], `${at}/id`),
      nodeId: str(p['nodeId'], `${at}/nodeId`),
      nodeName: str(p['nodeName'], `${at}/nodeName`),
      kind,
      frame: num(p['frame'], `${at}/frame`),
      x: num(p['x'], `${at}/x`),
      y: num(p['y'], `${at}/y`),
      z: num(p['z'], `${at}/z`),
      tension: num(p['tension'], `${at}/tension`),
      continuity: num(p['continuity'], `${at}/continuity`),
      bias: num(p['bias'], `${at}/bias`),
      constantSegment: p['constantSegment'] === true,
      atFrame:
        kind === 'key' && f !== undefined && f !== null
          ? {
              rotation: num(obj(f)['rotation'], `${at}/atFrame/rotation`),
              scale: xy(obj(f)['scale'], `${at}/atFrame/scale`),
              pivot: xy(obj(f)['pivot'], `${at}/atFrame/pivot`),
            }
          : null,
    };
  });
}

/** What the page shows for the selection: the owner's name (or "Several nodes"), whether every point is a keyframe,
 *  and the ids every change sends (05 §9.4: with several points selected the change applies to all of them). */
export function selectionFacts(points: readonly MotionPoint[]): {
  owner: string;
  allKeys: boolean;
  ids: string[];
} {
  const names = new Set(points.map((p) => p.nodeName));
  return {
    owner: names.size === 1 ? (points[0]?.nodeName ?? '') : 'Several nodes',
    allKeys: points.length > 0 && points.every((p) => p.kind === 'key'),
    ids: points.map((p) => p.id),
  };
}

/** The TCB parameters, their labels and their commands' member (05 §9.4: −1…1). */
export const TCB = [
  { key: 'tension', label: 'Tension' },
  { key: 'continuity', label: 'Continuity' },
  { key: 'bias', label: 'Bias' },
] as const;

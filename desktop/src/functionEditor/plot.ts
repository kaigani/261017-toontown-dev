// The function editor's plot (05 §11.2; M6 C6.2b, design note 10 §3): the kernel's `function_plot` answer read strictly,
// hit-tested and drawn. The window computes no curve (CV3, the Timeline's rule): every pixel position comes in the
// answer (ruling F-33; design note 6 §5); a drag previews by asking the kernel for the plot as if the edit were made.

export type Px = readonly [number, number];

export interface PlotKey {
  /** The key's object id (ruling F-80): what the plot's click selects (`null` when the kernel gave none). */
  readonly id: string | null;
  readonly frame: number;
  readonly value: number;
  readonly at: Px;
  readonly constant: boolean;
  /** The handles' tips in plot pixels (`spline` only). */
  readonly left: Px | null;
  readonly right: Px | null;
  /** The handles' own offsets `{dt, dv}` (frames, the channel's value units; `spline` only; F-99 item 7). */
  readonly leftOffset: HandleOffset | null;
  readonly rightOffset: HandleOffset | null;
}

export interface HandleOffset {
  readonly dt: number;
  readonly dv: number;
}

export interface PlotControlPoint {
  readonly id: string;
  readonly frame: number;
  readonly value: number;
  readonly at: Px;
  /** In the function editor's selection (F-99 items 3 and 7). */
  readonly selected: boolean;
}

export interface Plot {
  readonly nodeId: string;
  readonly channel: string;
  readonly projection: string;
  /** The static offset the values carry (05 line 836; F-99 item 4): `null` when the answer does not say (nothing that
   *  depends on it is committed then). */
  readonly staticOffset: number | null;
  /** Whether the keys are whole numbers (a colour offset of an effect, 06 §3.2): a drag rounds (G-35 item 8). */
  readonly whole: boolean;
  readonly frames: readonly [number, number];
  readonly values: readonly [number, number];
  readonly width: number;
  readonly height: number;
  /** One y per column (`null`: no value there). */
  readonly curve: readonly (number | null)[];
  readonly keys: readonly PlotKey[];
  readonly controlPoints: readonly PlotControlPoint[];
  readonly currentFrame: { readonly frame: number; readonly x: number };
  readonly rulers: {
    readonly frames: readonly { readonly frame: number; readonly x: number; readonly label: string }[];
    readonly values: readonly { readonly value: number; readonly y: number; readonly label: string }[];
  };
}

const rec = (v: unknown, at: string): Record<string, unknown> => {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) throw new TypeError(`${at}: not an object`);
  return v as Record<string, unknown>;
};
const num = (v: unknown, at: string): number => {
  const n = typeof v === 'bigint' ? Number(v) : v;
  if (typeof n !== 'number' || !Number.isFinite(n)) throw new TypeError(`${at}: not a finite number`);
  return n;
};
const str = (v: unknown, at: string): string => {
  if (typeof v !== 'string') throw new TypeError(`${at}: not a string`);
  return v;
};
const arr = (v: unknown, at: string): unknown[] => {
  if (!Array.isArray(v)) throw new TypeError(`${at}: not an array`);
  return v;
};
const px = (v: unknown, at: string): Px => {
  const a = arr(v, at);
  if (a.length !== 2) throw new TypeError(`${at}: not two numbers`);
  return [num(a[0], `${at}/0`), num(a[1], `${at}/1`)];
};
const pair = (v: unknown, at: string): readonly [number, number] => px(v, at);
const offset = (v: unknown, at: string): HandleOffset => {
  const o = rec(v, at);
  return { dt: num(o['dt'], `${at}/dt`), dv: num(o['dv'], `${at}/dv`) };
};

/** The plot answer, read strictly (a malformed answer is refused whole, never half-drawn). */
export function parsePlot(v: unknown): Plot {
  const o = rec(v, 'plot');
  const r = rec(o['rulers'], 'plot/rulers');
  const cf = rec(o['currentFrame'], 'plot/currentFrame');
  return {
    nodeId: str(o['nodeId'], 'plot/nodeId'),
    channel: str(o['channel'], 'plot/channel'),
    projection: typeof o['projection'] === 'string' ? o['projection'] : '',
    staticOffset: o['staticOffset'] == null ? null : num(o['staticOffset'], 'plot/staticOffset'),
    whole: o['whole'] === true,
    frames: pair(o['frames'], 'plot/frames'),
    values: pair(o['values'], 'plot/values'),
    width: num(o['width'], 'plot/width'),
    height: num(o['height'], 'plot/height'),
    curve: arr(o['curve'], 'plot/curve').map((y, i) =>
      y === null ? null : num(y, `plot/curve/${String(i)}`),
    ),
    keys: arr(o['keys'], 'plot/keys').map((k, i) => {
      const at = `plot/keys/${String(i)}`;
      const q = rec(k, at);
      return {
        id: typeof q['id'] === 'string' ? q['id'] : null,
        frame: num(q['frame'], `${at}/frame`),
        value: num(q['value'], `${at}/value`),
        at: px(q['at'], `${at}/at`),
        constant: q['constant'] === true,
        left: q['left'] == null ? null : px(q['left'], `${at}/left`),
        right: q['right'] == null ? null : px(q['right'], `${at}/right`),
        leftOffset: q['leftOffset'] == null ? null : offset(q['leftOffset'], `${at}/leftOffset`),
        rightOffset: q['rightOffset'] == null ? null : offset(q['rightOffset'], `${at}/rightOffset`),
      };
    }),
    controlPoints: arr(o['controlPoints'], 'plot/controlPoints').map((c, i) => {
      const at = `plot/controlPoints/${String(i)}`;
      const q = rec(c, at);
      return {
        id: str(q['id'], `${at}/id`),
        frame: num(q['frame'], `${at}/frame`),
        value: num(q['value'], `${at}/value`),
        at: px(q['at'], `${at}/at`),
        selected: q['selected'] === true,
      };
    }),
    currentFrame: {
      frame: num(cf['frame'], 'plot/currentFrame/frame'),
      x: num(cf['x'], 'plot/currentFrame/x'),
    },
    rulers: {
      frames: arr(r['frames'], 'plot/rulers/frames').map((t, i) => {
        const q = rec(t, `plot/rulers/frames/${String(i)}`);
        return { frame: num(q['frame'], 'frame'), x: num(q['x'], 'x'), label: str(q['label'], 'label') };
      }),
      values: arr(r['values'], 'plot/rulers/values').map((t, i) => {
        const q = rec(t, `plot/rulers/values/${String(i)}`);
        return { value: num(q['value'], 'value'), y: num(q['y'], 'y'), label: str(q['label'], 'label') };
      }),
    },
  };
}

/** What a press at a plot pixel grabs: a key (its body or a handle), a control point, the curve, or nothing. */
export type PlotHit =
  | { readonly kind: 'key'; readonly index: number }
  | {
      readonly kind: 'handle';
      readonly index: number;
      readonly side: 'left' | 'right';
      /** Both handles of the key are under the press (zero-length handles; F-101 step 6): the first move picks one
       *  (`pickOnMove`); with `keyAndHandles` the key is under them too and a mostly vertical move picks it. */
      readonly pick?: 'handles' | 'keyAndHandles';
    }
  | { readonly kind: 'controlPoint'; readonly index: number }
  | { readonly kind: 'curve'; readonly frame: number }
  | { readonly kind: 'none' };

/** A grab radius, plot pixels. */
export const GRAB_PX = 6;

const near = (a: Px, x: number, y: number) => Math.hypot(a[0] - x, a[1] - y) <= GRAB_PX;

/** The frame at a plot column (the answer's frame range across its width). */
export function frameAt(plot: Plot, x: number): number {
  const [from, to] = plot.frames;
  return plot.width > 0 ? from + ((to - from) * x) / plot.width : from;
}

/** The plot with its current-frame line at `frame` (the newest frame the window was told of; F-102 item 7: the line
 *  follows playback without a plot read per frame). The same plot when the frame is unknown or already the answer's. */
export function atFrame(plot: Plot, frame: number | null): Plot {
  if (frame === null || frame === plot.currentFrame.frame) return plot;
  const [from, to] = plot.frames;
  const x = to > from ? ((frame - from) * plot.width) / (to - from) : 0;
  return { ...plot, currentFrame: { frame, x } };
}

/** The value at a plot row (the answer's value range, y down). */
export function valueAt(plot: Plot, y: number): number {
  const [lo, hi] = plot.values;
  return plot.height > 0 ? hi - ((hi - lo) * y) / plot.height : lo;
}

/** What a press at `(x, y)` grabs: handles first (they sit over keys), then keys, control points, the curve. */
export function hitTest(plot: Plot, x: number, y: number): PlotHit {
  for (let i = plot.keys.length - 1; i >= 0; i--) {
    const k = plot.keys[i];
    if (k?.left && k.right && near(k.left, x, y) && near(k.right, x, y))
      return { kind: 'handle', index: i, side: 'left', pick: near(k.at, x, y) ? 'keyAndHandles' : 'handles' };
    if (k?.left && near(k.left, x, y)) return { kind: 'handle', index: i, side: 'left' };
    if (k?.right && near(k.right, x, y)) return { kind: 'handle', index: i, side: 'right' };
  }
  for (let i = plot.keys.length - 1; i >= 0; i--) {
    const k = plot.keys[i];
    if (k && near(k.at, x, y)) return { kind: 'key', index: i };
  }
  for (let i = plot.controlPoints.length - 1; i >= 0; i--) {
    const c = plot.controlPoints[i];
    if (c && near(c.at, x, y)) return { kind: 'controlPoint', index: i };
  }
  const col = Math.round(x);
  const cy = plot.curve[col];
  if (cy !== undefined && cy !== null && Math.abs(cy - y) <= GRAB_PX)
    return { kind: 'curve', frame: frameAt(plot, x) };
  return { kind: 'none' };
}

/** Overlapping handles resolved by the drag's first move (F-101 step 6: zero-length handles sit on each other and on
 *  their key): leftwards the left handle, rightwards the right one; with the key under them, a mostly vertical move
 *  drags the key's value. Any other hit is returned as it is. */
export function pickOnMove(hit: PlotHit, dx: number, dy: number): PlotHit {
  if (hit.kind !== 'handle' || !hit.pick) return hit;
  if (hit.pick === 'keyAndHandles' && Math.abs(dy) > Math.abs(dx)) return { kind: 'key', index: hit.index };
  return { kind: 'handle', index: hit.index, side: dx < 0 ? 'left' : 'right' };
}

/** The frames a key may move to by timing: strictly between its neighbours, stopping one frame short (05 §11.3). */
export function timingRange(plot: Plot, index: number): readonly [number, number] {
  const prev = plot.keys[index - 1];
  const next = plot.keys[index + 1];
  return [prev ? prev.frame + 1 : -Infinity, next ? next.frame - 1 : Infinity];
}

/** The 2D context calls the plot uses (a canvas's; tests count them). */
export interface PlotContext {
  fillStyle: string | CanvasGradient | CanvasPattern;
  strokeStyle: string | CanvasGradient | CanvasPattern;
  lineWidth: number;
  font: string;
  clearRect(x: number, y: number, w: number, h: number): void;
  fillRect(x: number, y: number, w: number, h: number): void;
  strokeRect(x: number, y: number, w: number, h: number): void;
  beginPath(): void;
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  stroke(): void;
  fillText(text: string, x: number, y: number): void;
  setLineDash(segments: number[]): void;
}

export const PLOT_INK = {
  background: '#1f1f22',
  grid: 'rgba(255,255,255,0.08)',
  ruler: 'rgba(255,255,255,0.55)',
  curve: '#5aa0ff',
  constant: '#b0b0b0',
  key: '#f2f2f2',
  selected: '#ffb84d',
  control: '#9fd0ff',
  handle: '#c8c8c8',
  current: '#ff5a5a',
} as const;

/** Draws `plot` (the answer as given, the preview's when dragging). `selected`: the selected key frames. */
export function drawPlot(
  ctx: PlotContext,
  plot: Plot,
  opts: { grid: boolean; selected: readonly number[] },
): void {
  const { width: w, height: h } = plot;
  ctx.fillStyle = PLOT_INK.background;
  ctx.fillRect(0, 0, w, h);
  ctx.lineWidth = 1;
  // The rulers' lines (the grid when on) and labels.
  ctx.font = '10px sans-serif';
  for (const t of plot.rulers.frames) {
    if (opts.grid) {
      ctx.strokeStyle = PLOT_INK.grid;
      ctx.beginPath();
      ctx.moveTo(t.x, 0);
      ctx.lineTo(t.x, h);
      ctx.stroke();
    }
    ctx.fillStyle = PLOT_INK.ruler;
    ctx.fillText(t.label, t.x + 2, h - 2);
  }
  for (const t of plot.rulers.values) {
    if (opts.grid) {
      ctx.strokeStyle = PLOT_INK.grid;
      ctx.beginPath();
      ctx.moveTo(0, t.y);
      ctx.lineTo(w, t.y);
      ctx.stroke();
    }
    ctx.fillStyle = PLOT_INK.ruler;
    ctx.fillText(t.label, 2, t.y - 2);
  }
  // The curve, one sample a column; a gap where the node holds no value. A constant segment's columns in grey.
  const constantFrom = new Set(plot.keys.filter((k) => k.constant).map((k) => k.frame));
  const segmentConstant = (x: number): boolean => {
    let last: PlotKey | undefined;
    for (const k of plot.keys) if (k.at[0] <= x) last = k;
    return last !== undefined && constantFrom.has(last.frame);
  };
  let open = false;
  let ink: string | null = null;
  for (let x = 0; x < plot.curve.length; x++) {
    const y = plot.curve[x];
    if (y === null || y === undefined) {
      if (open) ctx.stroke();
      open = false;
      continue;
    }
    const want = segmentConstant(x) ? PLOT_INK.constant : PLOT_INK.curve;
    if (!open || want !== ink) {
      if (open) {
        ctx.lineTo(x, y);
        ctx.stroke();
      }
      ctx.strokeStyle = want;
      ink = want;
      ctx.beginPath();
      ctx.moveTo(x, y);
      open = true;
      continue;
    }
    ctx.lineTo(x, y);
  }
  if (open) ctx.stroke();
  // The handles, the keys, the control points.
  for (const k of plot.keys) {
    for (const tip of [k.left, k.right]) {
      if (!tip) continue;
      ctx.strokeStyle = PLOT_INK.handle;
      ctx.beginPath();
      ctx.moveTo(k.at[0], k.at[1]);
      ctx.lineTo(tip[0], tip[1]);
      ctx.stroke();
      ctx.fillStyle = PLOT_INK.handle;
      ctx.fillRect(tip[0] - 2, tip[1] - 2, 4, 4);
    }
    ctx.fillStyle = opts.selected.includes(k.frame) ? PLOT_INK.selected : PLOT_INK.key;
    ctx.fillRect(k.at[0] - 3, k.at[1] - 3, 7, 7);
  }
  for (const c of plot.controlPoints) {
    ctx.strokeStyle = PLOT_INK.control;
    ctx.strokeRect(c.at[0] - 2.5, c.at[1] - 2.5, 5, 5);
  }
  // The current frame.
  ctx.strokeStyle = PLOT_INK.current;
  ctx.beginPath();
  ctx.moveTo(plot.currentFrame.x, 0);
  ctx.lineTo(plot.currentFrame.x, h);
  ctx.stroke();
}

/** The plot as the window draws it, for the e2e and the rows (M6 C6.2b, design note 10 §3): each key's point and, between
 *  each pair of keys, a point on the curve, in plot pixels (the canvas's CSS pixels). Where a real click or drag lands. */
export function plotSummary(p: Plot): string {
  const mids: { x: number; y: number | null }[] = [];
  for (let i = 1; i < p.keys.length; i++) {
    const a = p.keys[i - 1];
    const b = p.keys[i];
    if (!a || !b) continue;
    const x = Math.round((a.at[0] + b.at[0]) / 2);
    mids.push({ x, y: p.curve[x] ?? null });
  }
  return JSON.stringify({
    channel: p.channel,
    current: p.currentFrame.frame,
    frames: p.frames,
    values: p.values,
    keys: p.keys.map((k) => ({ frame: k.frame, at: k.at, left: k.left, right: k.right })),
    controls: p.controlPoints.map((c) => ({ id: c.id, frame: c.frame, at: c.at, selected: c.selected })),
    mids,
  });
}

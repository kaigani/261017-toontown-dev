// The colour editor's arithmetic (M7 design note 3 §4.3): the colour models, the ranges with typed values clamped, the
// pending value's forms, and the comparison that decides whether a change elsewhere touched the edited value (G-5
// condition 3). Pure: no window, no engine.

/** A colour as the controls hold it: whole numbers 0-255. */
export interface Rgba {
  readonly r: number;
  readonly g: number;
  readonly b: number;
  readonly a: number;
}

/** Hue 0-359 (degrees), saturation and value 0-100: the HSV model's display units (03 §6.2). */
export interface Hsv {
  readonly h: number;
  readonly s: number;
  readonly v: number;
}

/** A gradient stop as the editor holds it: `index` is the stop's stable identity across re-sorting (03 §1.4). */
export interface Stop {
  readonly index: number;
  readonly position: number;
  readonly rgba: Rgba;
}

/** The value the editor edits in one style: a solid colour or a gradient's stops (a texture has its own dialog). */
export type EditValue =
  | { readonly kind: 'solid'; readonly rgba: Rgba }
  | { readonly kind: 'gradient'; readonly stops: readonly Stop[] };

/** The controls' axes: the slider shows one, the area the model's other two (03 §6.2 "axis selector"). */
export type Axis = 'h' | 's' | 'v' | 'r' | 'g' | 'b';

export const RANGES: Readonly<Record<Axis | 'a', readonly [number, number]>> = {
  r: [0, 255],
  g: [0, 255],
  b: [0, 255],
  a: [0, 255],
  h: [0, 359],
  s: [0, 100],
  v: [0, 100],
};

/** A typed or dragged component: rounded, then clamped to its range (03 §6.2: values outside a range are clamped). */
export function clampTo(axis: Axis | 'a', n: number): number {
  const [lo, hi] = RANGES[axis];
  if (!Number.isFinite(n)) return lo;
  return Math.min(hi, Math.max(lo, Math.round(n)));
}

/** `#RRGGBBAA` (or `#RRGGBB`, opaque) as whole numbers, or `null`. */
export function parseHex(hex: unknown): Rgba | null {
  if (typeof hex !== 'string') return null;
  const m = /^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/.exec(hex);
  if (!m?.[1]) return null;
  const n = parseInt(m[1], 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255, a: m[2] ? parseInt(m[2], 16) : 255 };
}

/** The kernel's form: `#RRGGBBAA`, upper case. */
export function toHex(c: Rgba): string {
  const h = (n: number) => clampTo('r', n).toString(16).toUpperCase().padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}${h(c.a)}`;
}

/** RGB to HSV in display units, unrounded (the area and slider keep their place while dragging). */
export function toHsv(c: Rgba): Hsv {
  const r = c.r / 255;
  const g = c.g / 255;
  const b = c.b / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  let h = 0;
  if (d > 0) {
    if (max === r) h = ((g - b) / d) % 6;
    else if (max === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return { h, s: max === 0 ? 0 : (d / max) * 100, v: max * 100 };
}

/** HSV in display units to whole-number RGB, keeping `a`. */
export function fromHsv(hsv: Hsv, a: number): Rgba {
  const h = (((hsv.h % 360) + 360) % 360) / 60;
  const s = Math.min(1, Math.max(0, hsv.s / 100));
  const v = Math.min(1, Math.max(0, hsv.v / 100));
  const c = v * s;
  const x = c * (1 - Math.abs((h % 2) - 1));
  const m = v - c;
  const [r, g, b] =
    h < 1
      ? [c, x, 0]
      : h < 2
        ? [x, c, 0]
        : h < 3
          ? [0, c, x]
          : h < 4
            ? [0, x, c]
            : h < 5
              ? [x, 0, c]
              : [c, 0, x];
  const to = (n: number) => Math.round((n + m) * 255);
  return { r: to(r), g: to(g), b: to(b), a: clampTo('a', a) };
}

/** One component of a colour, in display units (HSV unrounded). */
export function component(c: Rgba, axis: Axis | 'a', hsv: Hsv = toHsv(c)): number {
  switch (axis) {
    case 'r':
    case 'g':
    case 'b':
    case 'a':
      return c[axis];
    case 'h':
    case 's':
    case 'v':
      return hsv[axis];
  }
}

/** The colour with one component set (clamped; an HSV component keeps the other two of `hsv`, so a grey keeps its
 *  hue while its saturation is 0). */
export function withComponent(c: Rgba, axis: Axis | 'a', n: number, hsv: Hsv = toHsv(c)): Rgba {
  switch (axis) {
    case 'r':
    case 'g':
    case 'b':
    case 'a':
      return { ...c, [axis]: clampTo(axis, n) };
    case 'h':
    case 's':
    case 'v':
      return fromHsv({ ...hsv, [axis]: Math.min(RANGES[axis][1], Math.max(0, n)) }, c.a);
  }
}

const isHsvAxis = (a: Axis): a is 'h' | 's' | 'v' => a === 'h' || a === 's' || a === 'v';

/** A point of the colour area: the slider's axis held at `fixedValue`, the area's two axes at `x` and `y` (display
 *  units). The three are one model's three components, so the point is exact; `a` is kept. In HSV the HSV is answered
 *  too, so a grey keeps its hue. */
export function areaPoint(
  fixed: Axis,
  fixedValue: number,
  x: number,
  y: number,
  a: number,
): { rgba: Rgba; hsv: Hsv | null } {
  const [ax, ay] = areaAxes(fixed);
  const clampAxis = (k: Axis, n: number) => Math.min(RANGES[k][1], Math.max(0, n));
  if (isHsvAxis(fixed)) {
    const hsv = {
      h: 0,
      s: 0,
      v: 0,
      [fixed]: clampAxis(fixed, fixedValue),
      [ax]: clampAxis(ax, x),
      [ay]: clampAxis(ay, y),
    };
    return { rgba: fromHsv(hsv, a), hsv };
  }
  const c = { r: 0, g: 0, b: 0, a: clampTo('a', a), [fixed]: clampTo(fixed, fixedValue) };
  return { rgba: { ...c, [ax]: clampTo(ax, x), [ay]: clampTo(ay, y) }, hsv: null };
}

/** The area's two axes for the slider's axis: the same model's other two. */
export function areaAxes(axis: Axis): readonly [Axis, Axis] {
  switch (axis) {
    case 'h':
      return ['s', 'v'];
    case 's':
      return ['h', 'v'];
    case 'v':
      return ['h', 's'];
    case 'r':
      return ['b', 'g'];
    case 'g':
      return ['b', 'r'];
    case 'b':
      return ['r', 'g'];
  }
}

/** The editable value of a swatch's style value as the kernel answers it, or `null` (a texture, or malformed). */
export function editValueOf(v: unknown): EditValue | null {
  if (typeof v !== 'object' || v === null) return null;
  const o = v as Record<string, unknown>;
  if ('rgba' in o) {
    const c = parseHex(o['rgba']);
    return c ? { kind: 'solid', rgba: c } : null;
  }
  if (Array.isArray(o['stops'])) {
    const stops: Stop[] = [];
    for (const [i, s] of (o['stops'] as unknown[]).entries()) {
      if (typeof s !== 'object' || s === null) return null;
      const r = s as Record<string, unknown>;
      const c = parseHex(r['rgba']);
      const p = r['position'];
      if (!c || typeof p !== 'number' || !Number.isFinite(p)) return null;
      stops.push({ index: i, position: p, rgba: c });
    }
    return stops.length >= 2 ? { kind: 'gradient', stops: sortStops(stops) } : null;
  }
  return null;
}

/** Stops in position order; equal positions keep their stable order (03 §1.4). */
export function sortStops(stops: readonly Stop[]): Stop[] {
  return [...stops].sort((a, b) => a.position - b.position || a.index - b.index);
}

/** The kernel's form of an edit value (`colour.swatch.set`'s `rgba` or `stops`, the relay's `value`). */
export function wireValue(v: EditValue): { rgba: string } | { stops: { position: number; rgba: string }[] } {
  return v.kind === 'solid'
    ? { rgba: toHex(v.rgba) }
    : { stops: sortStops(v.stops).map((s) => ({ position: s.position, rgba: toHex(s.rgba) })) };
}

/** Whether two values of a style are the same value (G-5 condition 3: a change elsewhere that leaves the edited value as
 *  it was, a rename or the editor's own commit, keeps the pending edit): compared in the kernel's form, positions to
 *  1e-9. `null` is a texture or an unreadable value, equal only to itself. */
export function sameValue(a: EditValue | null, b: EditValue | null): boolean {
  if (a === null || b === null) return a === b;
  const x = wireValue(a);
  const y = wireValue(b);
  if ('rgba' in x || 'rgba' in y) return 'rgba' in x && 'rgba' in y && x.rgba === y.rgba;
  return (
    x.stops.length === y.stops.length &&
    x.stops.every((s, i) => {
      const t = y.stops[i];
      return s.rgba === t?.rgba && Math.abs(s.position - t.position) <= 1e-9;
    })
  );
}

/** The colour the controls edit: the solid's, or the selected stop's (the first when none is selected). */
export function editedColour(v: EditValue, stop: number | null): Rgba {
  if (v.kind === 'solid') return v.rgba;
  const s = v.stops.find((x) => x.index === stop) ?? v.stops[0];
  return s?.rgba ?? { r: 0, g: 0, b: 0, a: 255 };
}

/** The value with the edited colour replaced (the solid's, or the selected stop's). */
export function withColour(v: EditValue, stop: number | null, c: Rgba): EditValue {
  if (v.kind === 'solid') return { kind: 'solid', rgba: c };
  const target = v.stops.some((x) => x.index === stop) ? stop : (v.stops[0]?.index ?? null);
  return { kind: 'gradient', stops: v.stops.map((s) => (s.index === target ? { ...s, rgba: c } : s)) };
}

/** A CSS colour for a chip or a control. */
export function css(c: Rgba): string {
  return `rgba(${String(c.r)}, ${String(c.g)}, ${String(c.b)}, ${String(Math.round((c.a / 255) * 1000) / 1000)})`;
}

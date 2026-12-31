// View-space geometry the canvas builds itself (M4 C4.2b): the grid (02 §10.1) and the overlay (02 §4.2 layer 9;
// SI-138), as coloured triangles in view pixels. Drawing-space points go through the view's announced matrix
// (`drawingToView`, design note 6): the canvas never derives a mapping.

import type { Rgba, SceneGrid } from './scene';

/** An affine `[a, b, c, d, e, f]`: x' = a x + c y + e, y' = b x + d y + f. */
export type Affine = readonly [number, number, number, number, number, number];

export const IDENTITY: Affine = [1, 0, 0, 1, 0, 0];

export function apply(m: Affine, x: number, y: number): [number, number] {
  return [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
}

export function invert(m: Affine): Affine | null {
  const det = m[0] * m[3] - m[1] * m[2];
  if (!Number.isFinite(det) || Math.abs(det) < 1e-300) return null;
  const a = m[3] / det;
  const b = -m[1] / det;
  const c = -m[2] / det;
  const d = m[0] / det;
  return [a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])];
}

/** `a` after `b`: the affine mapping a point through `b`, then through `a`. */
export function compose(a: Affine, b: Affine): Affine {
  return [
    a[0] * b[0] + a[2] * b[1],
    a[1] * b[0] + a[3] * b[1],
    a[0] * b[2] + a[2] * b[3],
    a[1] * b[2] + a[3] * b[3],
    a[0] * b[4] + a[2] * b[5] + a[4],
    a[1] * b[4] + a[3] * b[5] + a[5],
  ];
}

/** `t`'s triangles mapped by `m` (view pixels to view pixels): the live preview's selection overlay. */
export function mapTris(t: ViewTris, m: Affine): ViewTris {
  const out = new ViewTris();
  const d = t.data;
  out.reserve(d.length);
  for (let i = 0; i + 5 < d.length; i += 6) {
    const x = d[i] ?? 0;
    const y = d[i + 1] ?? 0;
    out.vertex(
      m[0] * x + m[2] * y + m[4],
      m[1] * x + m[3] * y + m[5],
      d[i + 2] ?? 0,
      d[i + 3] ?? 0,
      d[i + 4] ?? 0,
      d[i + 5] ?? 0,
    );
  }
  return out;
}

/** The view's linear scale (view pixels per drawing unit). */
export function scaleOf(m: Affine): number {
  return Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2]));
}

/** Coloured triangles in view pixels: per vertex x, y, r, g, b, a (colour 0-1, straight alpha). The vertices live in
 *  a growable `Float64Array` (M6 C6.1b: a Top view's overlay of 1,000 elements and 200 paths was built with a
 *  `number[]` push per float and converted again at each upload; the navigation budget's profile named it). */
export class ViewTris {
  private buf: Float64Array;
  private n = 0;
  /** The data as the GPU takes it, made once (ruling F-40 step 2: not converted again at every redraw); dropped by an
   *  addition. A worker's build arrives with it made (`wrap`). */
  private f32: Float32Array | null = null;

  /** `capacity`: the floats first reserved (a small item of the incremental overlay starts small, F-40 step 2). */
  constructor(capacity = 1536) {
    this.buf = new Float64Array(Math.max(6, capacity));
  }

  /** Triangles already built (the incremental overlay's joined parts, ruling F-40 step 2): the data as it is, no copy. */
  static wrap(data: Float64Array, float32: Float32Array | null = null): ViewTris {
    const t = new ViewTris(6);
    t.buf = data;
    t.n = data.length - (data.length % 6);
    t.f32 = float32 !== null && float32.length === t.n ? float32 : null;
    return t;
  }

  /** The vertex data (a view of the buffer; valid until the next addition). */
  get data(): Float64Array {
    return this.buf.subarray(0, this.n);
  }

  /** The vertex data in single precision, as the back ends upload it: converted once per set of triangles. */
  get float32(): Float32Array {
    if (this.f32?.length !== this.n) this.f32 = new Float32Array(this.data);
    return this.f32;
  }

  get vertexCount(): number {
    return this.n / 6;
  }

  /** Room for `floats` more values. */
  reserve(floats: number): void {
    const need = this.n + floats;
    if (need <= this.buf.length) return;
    let size = this.buf.length * 2;
    while (size < need) size *= 2;
    const next = new Float64Array(size);
    next.set(this.buf.subarray(0, this.n));
    this.buf = next;
  }

  /** One vertex, its colour already 0-1. */
  vertex(x: number, y: number, r: number, g: number, b: number, a: number): void {
    this.f32 = null;
    if (this.n + 6 > this.buf.length) this.reserve(6);
    const d = this.buf;
    const i = this.n;
    d[i] = x;
    d[i + 1] = y;
    d[i + 2] = r;
    d[i + 3] = g;
    d[i + 4] = b;
    d[i + 5] = a;
    this.n = i + 6;
  }

  /** Every vertex of `other`, after this one's. */
  append(other: ViewTris): void {
    this.f32 = null;
    const d = other.data;
    this.reserve(d.length);
    this.buf.set(d, this.n);
    this.n += d.length;
  }

  tri(ax: number, ay: number, bx: number, by: number, cx: number, cy: number, c: Rgba) {
    const r = c[0] / 255;
    const g = c[1] / 255;
    const b = c[2] / 255;
    const a = c[3] / 255;
    this.reserve(18);
    this.vertex(ax, ay, r, g, b, a);
    this.vertex(bx, by, r, g, b, a);
    this.vertex(cx, cy, r, g, b, a);
  }

  /** A segment `width` view pixels wide. */
  line(x0: number, y0: number, x1: number, y1: number, width: number, c: Rgba) {
    const dx = x1 - x0;
    const dy = y1 - y0;
    const len = Math.hypot(dx, dy);
    if (!(len > 0)) return;
    const nx = (-dy / len) * (width / 2);
    const ny = (dx / len) * (width / 2);
    this.tri(x0 + nx, y0 + ny, x1 + nx, y1 + ny, x1 - nx, y1 - ny, c);
    this.tri(x0 + nx, y0 + ny, x1 - nx, y1 - ny, x0 - nx, y0 - ny, c);
  }

  /** A filled disc. */
  disc(cx: number, cy: number, r: number, c: Rgba, n = Math.max(8, Math.min(64, Math.ceil(r * 1.5)))) {
    if (!(r > 0)) return;
    for (let i = 0; i < n; i++) {
      const a0 = (i / n) * Math.PI * 2;
      const a1 = ((i + 1) / n) * Math.PI * 2;
      this.tri(
        cx,
        cy,
        cx + Math.cos(a0) * r,
        cy + Math.sin(a0) * r,
        cx + Math.cos(a1) * r,
        cy + Math.sin(a1) * r,
        c,
      );
    }
  }

  /** A polyline with round joins and caps; `fine` draws them within a fiftieth of a pixel (a shape's few corners). */
  polyline(points: readonly [number, number][], width: number, c: Rgba, closed = false, fine = false) {
    const n = points.length;
    if (n === 0) return;
    for (let i = 0; i + 1 < n; i++) {
      const p = points[i];
      const q = points[i + 1];
      if (p && q) this.line(p[0], p[1], q[0], q[1], width, c);
    }
    if (closed && n > 2) {
      const p = points[n - 1];
      const q = points[0];
      if (p && q) this.line(p[0], p[1], q[0], q[1], width, c);
    }
    const r = width / 2;
    const sides = fine ? Math.min(256, Math.max(8, Math.ceil(16 * Math.sqrt(r)))) : undefined;
    if (width > 2) for (const p of points) this.disc(p[0], p[1], r, c, sides);
  }

  /** A dashed polyline (the lasso, SI-138). */
  dashed(points: readonly [number, number][], width: number, c: Rgba, dash = 6, closed = false) {
    const pts = closed && points.length > 2 && points[0] ? [...points, points[0]] : [...points];
    let on = true;
    let left = dash;
    for (let i = 0; i + 1 < pts.length; i++) {
      const p = pts[i];
      const q = pts[i + 1];
      if (!p || !q) continue;
      let [x0, y0] = p;
      const len = Math.hypot(q[0] - x0, q[1] - y0);
      let rest = len;
      while (rest > 0) {
        const step = Math.min(rest, left);
        const t = step / rest;
        const x1 = x0 + (q[0] - x0) * t;
        const y1 = y0 + (q[1] - y0) * t;
        if (on) this.line(x0, y0, x1, y1, width, c);
        x0 = x1;
        y0 = y1;
        rest -= step;
        left -= step;
        if (left <= 1e-9) {
          on = !on;
          left = dash;
        }
      }
    }
  }

  /** An axis-aligned square of side `size`, centred (a handle, SI-138). */
  square(cx: number, cy: number, size: number, fill: Rgba, edge: Rgba) {
    const h = size / 2;
    this.tri(cx - h, cy - h, cx + h, cy - h, cx + h, cy + h, edge);
    this.tri(cx - h, cy - h, cx + h, cy + h, cx - h, cy + h, edge);
    const g = h - 1;
    this.tri(cx - g, cy - g, cx + g, cy - g, cx + g, cy + g, fill);
    this.tri(cx - g, cy - g, cx + g, cy + g, cx - g, cy + g, fill);
  }
}

type Pt2 = readonly [number, number];
const ZERO: Pt2 = [0, 0];

/** What the scene views' overlay is drawn with (M6 C6.1c step (a); canvas format §14.3): points in the pen's own space,
 *  sizes (widths, radii, squares, strokes' offsets) in view pixels. A `ViewPen` writes view-pixel triangles through a
 *  map; an `AnchorPen` writes anchored ones, each vertex a point and its view-pixel offset, the view's mapping applied
 *  by the vertex stage. */
export interface Pen {
  /** The view direction from `a` to `b` (its direction is what counts). */
  direction(a: Pt2, b: Pt2): [number, number];
  /** A segment `width` view pixels wide. */
  line(a: Pt2, b: Pt2, width: number, c: Rgba): void;
  disc(at: Pt2, r: number, c: Rgba): void;
  square(at: Pt2, size: number, fill: Rgba, edge: Rgba): void;
  /** A polyline with round joins and caps when wider than 2 (as `ViewTris.polyline`). */
  polyline(points: readonly Pt2[], width: number, c: Rgba, closed?: boolean): void;
  /** A segment from `at + o0` to `at + o1`, the offsets in view pixels (a tick, a cross, a ring's side). */
  stroke(at: Pt2, o0: Pt2, o1: Pt2, width: number, c: Rgba): void;
}

/** A pen writing view-pixel triangles, its points mapped by `map` (none: already view pixels, written as they are). */
export class ViewPen implements Pen {
  constructor(
    readonly t: ViewTris,
    private readonly map: Affine | null = null,
  ) {}

  private at(p: Pt2): Pt2 {
    return this.map ? apply(this.map, p[0], p[1]) : p;
  }

  direction(a: Pt2, b: Pt2): [number, number] {
    const p = this.at(a);
    const q = this.at(b);
    return [q[0] - p[0], q[1] - p[1]];
  }

  line(a: Pt2, b: Pt2, width: number, c: Rgba): void {
    const p = this.at(a);
    const q = this.at(b);
    this.t.line(p[0], p[1], q[0], q[1], width, c);
  }

  disc(at: Pt2, r: number, c: Rgba): void {
    const p = this.at(at);
    this.t.disc(p[0], p[1], r, c);
  }

  square(at: Pt2, size: number, fill: Rgba, edge: Rgba): void {
    const p = this.at(at);
    this.t.square(p[0], p[1], size, fill, edge);
  }

  polyline(points: readonly Pt2[], width: number, c: Rgba, closed = false): void {
    const map = this.map;
    this.t.polyline(
      map ? points.map((p) => apply(map, p[0], p[1])) : (points as [number, number][]),
      width,
      c,
      closed,
    );
  }

  stroke(at: Pt2, o0: Pt2, o1: Pt2, width: number, c: Rgba): void {
    const p = this.at(at);
    this.t.line(p[0] + o0[0], p[1] + o0[1], p[0] + o1[0], p[1] + o1[1], width, c);
  }
}

/** Anchored triangles (M6 C6.1c step (a); canvas format §14.3): per vertex an anchor in the view plane's units, an
 *  offset in view pixels and a colour (x, y, ox, oy, r, g, b, a), drawn as `planeToView × anchor + offset`: a pan or a
 *  zoom redraws them through a new uniform, nothing rebuilt or uploaded. */
export class AnchorTris {
  static readonly FLOATS = 8;
  private buf: Float64Array;
  private n = 0;
  private f32: Float32Array | null = null;

  constructor(capacity = 2048) {
    this.buf = new Float64Array(Math.max(AnchorTris.FLOATS, capacity));
  }

  /** Triangles already built (the joined items): the data as it is, no copy. */
  static wrap(data: Float64Array): AnchorTris {
    const t = new AnchorTris(AnchorTris.FLOATS);
    t.buf = data;
    t.n = data.length - (data.length % AnchorTris.FLOATS);
    return t;
  }

  get data(): Float64Array {
    return this.buf.subarray(0, this.n);
  }

  /** The vertex data in single precision, as the back ends upload it: converted once per set of triangles. */
  get float32(): Float32Array {
    if (this.f32?.length !== this.n) this.f32 = new Float32Array(this.data);
    return this.f32;
  }

  get vertexCount(): number {
    return this.n / AnchorTris.FLOATS;
  }

  reserve(floats: number): void {
    const need = this.n + floats;
    if (need <= this.buf.length) return;
    let size = this.buf.length * 2;
    while (size < need) size *= 2;
    const next = new Float64Array(size);
    next.set(this.buf.subarray(0, this.n));
    this.buf = next;
  }

  /** One vertex: its anchor, its offset in view pixels, its colour 0-1. */
  vertex(x: number, y: number, ox: number, oy: number, r: number, g: number, b: number, a: number): void {
    this.f32 = null;
    if (this.n + AnchorTris.FLOATS > this.buf.length) this.reserve(AnchorTris.FLOATS);
    const d = this.buf;
    const i = this.n;
    d[i] = x;
    d[i + 1] = y;
    d[i + 2] = ox;
    d[i + 3] = oy;
    d[i + 4] = r;
    d[i + 5] = g;
    d[i + 6] = b;
    d[i + 7] = a;
    this.n = i + AnchorTris.FLOATS;
  }

  /** The view-pixel triangles these draw through `m` (what the vertex stage computes; the tests' and a reader's form). */
  toView(m: Affine): ViewTris {
    const out = new ViewTris();
    const d = this.data;
    out.reserve((d.length / AnchorTris.FLOATS) * 6);
    for (let i = 0; i + 7 < d.length; i += AnchorTris.FLOATS) {
      const x = d[i] ?? 0;
      const y = d[i + 1] ?? 0;
      out.vertex(
        m[0] * x + m[2] * y + m[4] + (d[i + 2] ?? 0),
        m[1] * x + m[3] * y + m[5] + (d[i + 3] ?? 0),
        d[i + 4] ?? 0,
        d[i + 5] ?? 0,
        d[i + 6] ?? 0,
        d[i + 7] ?? 0,
      );
    }
    return out;
  }
}

/** The directions of `m` without its scale (a Top or Side mapping: a uniform scale, the view's flip, a translation). */
export function unitLinear(m: Affine): readonly [number, number, number, number] {
  const s = scaleOf(m);
  return s > 0 ? [m[0] / s, m[1] / s, m[2] / s, m[3] / s] : [1, 0, 0, 1];
}

/** A pen writing anchored triangles: points in the plane's units, directions taken through `dir` (`unitLinear` of the
 *  view's mapping; its scale changes no direction, so a zoom keeps what was written). */
export class AnchorPen implements Pen {
  constructor(
    readonly t: AnchorTris,
    private readonly dir: readonly [number, number, number, number],
  ) {}

  direction(a: Pt2, b: Pt2): [number, number] {
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const u = this.dir;
    return [u[0] * dx + u[2] * dy, u[1] * dx + u[3] * dy];
  }

  private tri(a: Pt2, ao: Pt2, b: Pt2, bo: Pt2, c: Pt2, co: Pt2, ink: Rgba): void {
    const r = ink[0] / 255;
    const g = ink[1] / 255;
    const bl = ink[2] / 255;
    const al = ink[3] / 255;
    this.t.reserve(3 * AnchorTris.FLOATS);
    this.t.vertex(a[0], a[1], ao[0], ao[1], r, g, bl, al);
    this.t.vertex(b[0], b[1], bo[0], bo[1], r, g, bl, al);
    this.t.vertex(c[0], c[1], co[0], co[1], r, g, bl, al);
  }

  /** A segment between two anchors, each end offset by `o0` / `o1` (view pixels), `d` its view direction. */
  private band(a: Pt2, o0: Pt2, b: Pt2, o1: Pt2, d: Pt2, width: number, c: Rgba): void {
    const len = Math.hypot(d[0], d[1]);
    if (!(len > 0)) return;
    const nx = (-d[1] / len) * (width / 2);
    const ny = (d[0] / len) * (width / 2);
    const ap: Pt2 = [o0[0] + nx, o0[1] + ny];
    const am: Pt2 = [o0[0] - nx, o0[1] - ny];
    const bp: Pt2 = [o1[0] + nx, o1[1] + ny];
    const bm: Pt2 = [o1[0] - nx, o1[1] - ny];
    this.tri(a, ap, b, bp, b, bm, c);
    this.tri(a, ap, b, bm, a, am, c);
  }

  line(a: Pt2, b: Pt2, width: number, c: Rgba): void {
    this.band(a, ZERO, b, ZERO, this.direction(a, b), width, c);
  }

  disc(at: Pt2, r: number, c: Rgba): void {
    if (!(r > 0)) return;
    const n = Math.max(8, Math.min(64, Math.ceil(r * 1.5)));
    for (let i = 0; i < n; i++) {
      const a0 = (i / n) * Math.PI * 2;
      const a1 = ((i + 1) / n) * Math.PI * 2;
      this.tri(
        at,
        ZERO,
        at,
        [Math.cos(a0) * r, Math.sin(a0) * r],
        at,
        [Math.cos(a1) * r, Math.sin(a1) * r],
        c,
      );
    }
  }

  square(at: Pt2, size: number, fill: Rgba, edge: Rgba): void {
    const h = size / 2;
    this.tri(at, [-h, -h], at, [h, -h], at, [h, h], edge);
    this.tri(at, [-h, -h], at, [h, h], at, [-h, h], edge);
    const g = h - 1;
    this.tri(at, [-g, -g], at, [g, -g], at, [g, g], fill);
    this.tri(at, [-g, -g], at, [g, g], at, [-g, g], fill);
  }

  polyline(points: readonly Pt2[], width: number, c: Rgba, closed = false): void {
    const n = points.length;
    if (n === 0) return;
    for (let i = 0; i + 1 < n; i++) {
      const p = points[i];
      const q = points[i + 1];
      if (p && q) this.line(p, q, width, c);
    }
    if (closed && n > 2) {
      const p = points[n - 1];
      const q = points[0];
      if (p && q) this.line(p, q, width, c);
    }
    if (width > 2) for (const p of points) this.disc(p, width / 2, c);
  }

  stroke(at: Pt2, o0: Pt2, o1: Pt2, width: number, c: Rgba): void {
    this.band(at, o0, at, o1, [o1[0] - o0[0], o1[1] - o0[1]], width, c);
  }
}

/** Grid colours (SI-138): major and minor lines, field guides. */
export const GRID_MAJOR: Rgba = [0, 0, 0, 64];
export const GRID_MINOR: Rgba = [0, 0, 0, 26];
export const GRID_FIELD: Rgba = [40, 80, 160, 110];

/** The grid of 02 §10.1 in view pixels, for a view of `width` × `height` view pixels. */
export function gridGeometry(
  grid: SceneGrid,
  d2v: Affine,
  width: number,
  height: number,
  out: ViewTris,
): void {
  const v2d = invert(d2v);
  if (!v2d) return;
  const corners = [apply(v2d, 0, 0), apply(v2d, width, 0), apply(v2d, width, height), apply(v2d, 0, height)];
  const xs = corners.map((p) => p[0]);
  const ys = corners.map((p) => p[1]);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const seg = (ax: number, ay: number, bx: number, by: number, w: number, c: Rgba) => {
    const [px, py] = apply(d2v, ax, ay);
    const [qx, qy] = apply(d2v, bx, by);
    out.line(px, py, qx, qy, w, c);
  };
  const scale = scaleOf(d2v);
  if (grid.type === 'normal') {
    // Major lines every 100 du (one field), minor every 10 du, minor hidden closer than 4 view pixels.
    const minor = 10 * scale >= 4;
    const step = minor ? 10 : 100;
    if (!((x1 - x0) / step < 4000 && (y1 - y0) / step < 4000)) return;
    for (let x = Math.ceil(x0 / step) * step; x <= x1; x += step) {
      const major = Math.round(x) % 100 === 0;
      seg(x, y0, x, y1, 1, major ? GRID_MAJOR : GRID_MINOR);
    }
    for (let y = Math.ceil(y0 / step) * step; y <= y1; y += step) {
      const major = Math.round(y) % 100 === 0;
      seg(x0, y, x1, y, 1, major ? GRID_MAJOR : GRID_MINOR);
    }
    return;
  }
  // Field guides (4:3): nested rectangles for each field size centred on the origin, a centre cross-hair, and
  // graduations along the axes (numbering is drawn by the chrome, not here).
  const fields = grid.type === 'field12' ? 12 : 16;
  // One field is 100 du (02 §10.1; the kernel's `field12` region is ±600 × ±450).
  const fw = 100;
  for (let n = 1; n <= fields; n++) {
    const hw = (n * fw) / 2;
    const hh = (hw * 3) / 4;
    seg(-hw, -hh, hw, -hh, 1, GRID_FIELD);
    seg(hw, -hh, hw, hh, 1, GRID_FIELD);
    seg(hw, hh, -hw, hh, 1, GRID_FIELD);
    seg(-hw, hh, -hw, -hh, 1, GRID_FIELD);
  }
  const hw = (fields * fw) / 2;
  const hh = (hw * 3) / 4;
  seg(-hw, 0, hw, 0, 1, GRID_FIELD);
  seg(0, -hh, 0, hh, 1, GRID_FIELD);
  const tick = 4 / Math.max(scale, 1e-9);
  for (let n = 1; n <= fields; n++) {
    const x = (n * fw) / 2;
    const y = (x * 3) / 4;
    for (const s of [-1, 1]) {
      seg(s * x, -tick, s * x, tick, 1, GRID_FIELD);
      seg(-tick, s * y, tick, s * y, 1, GRID_FIELD);
    }
  }
}

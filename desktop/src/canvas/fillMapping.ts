// The Edit Texture tool in the views (M7 design note 3 §6; docs/canvas-format.md §20): the manipulator of the scene
// answer's `fillMapping`, drawn from the kernel's matrix alone. The window computes no matrix of its own: during a drag
// it draws the matrix `fill_preview` answers (the release's own command as a dry run), so the held manipulator is the
// released one.
import { apply, ViewTris, type Affine } from './geometry';
import type { Rgba } from './format';
import type { Matrix, SceneFillMapping } from './scene';
import { HANDLE_SIZE, SELECTION_ACCENT } from './selection';

type Pt = [number, number];

const WHITE: Rgba = [255, 255, 255, 255];
const GREY: Rgba = [140, 140, 140, 255];
/** Points of the radial manipulator's ellipse. */
const RING_POINTS = 48;

/** Unit point `(u, v)` through `m` (drawing units). */
function at(m: Matrix, u: number, v: number): Pt {
  return [m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]];
}

/** The handle points in unit space (canvas-format §20.2): linear the start and end; radial the centre, the radius
 *  handle and the second axis; texture the four corners, then the four side midpoints. */
export function unitHandles(kind: SceneFillMapping['kind']): readonly Pt[] {
  switch (kind) {
    case 'linearGradient':
      return [
        [0, 0.5],
        [1, 0.5],
      ];
    case 'radialGradient':
      return [
        [0.5, 0.5],
        [1, 0.5],
        [0.5, 1],
      ];
    case 'texture':
      return [
        [0, 0],
        [1, 0],
        [1, 1],
        [0, 1],
        [0.5, 0],
        [1, 0.5],
        [0.5, 1],
        [0, 0.5],
      ];
  }
}

/** The handles in drawing units under matrix `m`. */
export function fillHandles(kind: SceneFillMapping['kind'], m: Matrix): Pt[] {
  return unitHandles(kind).map(([u, v]) => at(m, u, v));
}

/** The manipulator of `fm` through `d2v` (view pixels): the frame (linear: the axis; radial: the ellipse; texture: the
 *  unit square's image) and a square at each handle, grey when the drawing is locked. `matrix` replaces the answer's
 *  during a drag (the last `fill_preview` answer). */
export function fillOverlay(fm: SceneFillMapping, d2v: Affine, matrix: Matrix | null = null): ViewTris {
  const t = new ViewTris();
  const m = matrix ?? fm.matrix;
  const colour = fm.locked ? GREY : SELECTION_ACCENT;
  const view = (p: Pt): Pt => apply(d2v, p[0], p[1]);
  if (fm.kind === 'linearGradient') {
    t.polyline([view(at(m, 0, 0.5)), view(at(m, 1, 0.5))], 1, colour);
  } else if (fm.kind === 'radialGradient') {
    const ring: Pt[] = [];
    for (let i = 0; i < RING_POINTS; i++) {
      const a = (2 * Math.PI * i) / RING_POINTS;
      ring.push(view(at(m, 0.5 + 0.5 * Math.cos(a), 0.5 + 0.5 * Math.sin(a))));
    }
    t.polyline(ring, 1, colour, true);
  } else {
    t.polyline([view(at(m, 0, 0)), view(at(m, 1, 0)), view(at(m, 1, 1)), view(at(m, 0, 1))], 1, colour, true);
  }
  for (const p of fillHandles(fm.kind, m)) {
    const [x, y] = view(p);
    t.square(x, y, HANDLE_SIZE, WHITE, colour);
  }
  return t;
}

/** A `fill_preview` answer (canvas-format §20.2): `{commandId, matrix}`, the command a release at the point would send
 *  (`null` for none) and the object's matrix after it (`null` without a manipulated object). Throws `TypeError` naming
 *  the member it refuses. */
export function fillPreviewOf(v: unknown): { commandId: string | null; matrix: Matrix | null } {
  if (typeof v !== 'object' || v === null || Array.isArray(v))
    throw new TypeError('fill preview: not an object');
  const o = v as Record<string, unknown>;
  const c = o['commandId'];
  if (c !== null && typeof c !== 'string') throw new TypeError('fill preview: commandId');
  const m = o['matrix'];
  if (m === null) return { commandId: c, matrix: null };
  if (!Array.isArray(m) || m.length !== 6 || !m.every((x) => typeof x === 'number' && Number.isFinite(x)))
    throw new TypeError('fill preview: matrix');
  const matrix = m as Matrix;
  if (matrix[0] * matrix[3] - matrix[1] * matrix[2] === 0)
    throw new TypeError('fill preview: a singular matrix');
  return { commandId: c, matrix };
}

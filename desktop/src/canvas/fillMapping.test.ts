// @vitest-environment node
/// <reference types="node" />
// The Edit Texture tool's manipulator in the views (M7 design note 3 §6; docs/canvas-format.md §20.2): the handles are
// the kernel's, under the kernel's matrix; a locked drawing's manipulator is grey; the drag draws the dry run's matrix,
// so the held manipulator is the released one (D-53); a `fill_preview` answer is refused member by member.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import type { Affine } from './geometry';
import { fillHandles, fillOverlay, fillPreviewOf, unitHandles } from './fillMapping';
import type { Matrix, SceneFillMapping } from './scene';
import { HANDLE_SIZE, SELECTION_ACCENT } from './selection';

/** The headless Drawing view's mapping (SI-063): drawing unit to view pixel. */
const D2V: Affine = [1, 0, 0, -1, 960, 540];
/** The corpus's texture (testdata/scene/valid/drawing-1.10-texture.json): a 64-unit tile at (700, 360), y down. */
const TEXTURE: SceneFillMapping = {
  drawingId: 'dr_1',
  objectId: 'zn_1',
  kind: 'texture',
  matrix: [64, 0, 0, -64, 700, 360],
  locked: false,
};

/** The vertices of `data` (x, y, then the colour 0-1) as points with their RGBA8 colour. */
function vertices(data: Float64Array): { x: number; y: number; c: number[] }[] {
  const out: { x: number; y: number; c: number[] }[] = [];
  for (let i = 0; i + 6 <= data.length; i += 6)
    out.push({
      x: data[i] ?? NaN,
      y: data[i + 1] ?? NaN,
      c: [...data.subarray(i + 2, i + 6)].map((v) => Math.round(v * 255)),
    });
  return out;
}

/** A handle square's outer corner at view point `(x, y)` in colour `c` is among `vs`. */
function hasSquare(vs: ReturnType<typeof vertices>, x: number, y: number, c: readonly number[]): boolean {
  const h = HANDLE_SIZE / 2;
  return vs.some(
    (v) => Math.abs(v.x - (x - h)) < 1e-9 && Math.abs(v.y - (y - h)) < 1e-9 && v.c.join() === c.join(),
  );
}

/** The unit points of a `const NAME: [(f64, f64); 4]` table of the kernel's gesture module. */
function kernelTable(name: string): [number, number][] {
  const src = readFileSync(new URL('../../../crates/executor/src/fill_gesture.rs', import.meta.url), 'utf8');
  const line = src.split('\n').find((l) => l.startsWith(`const ${name}:`)) ?? '';
  return [...line.matchAll(/\(([\d.]+), ([\d.]+)\)/g)].map((m) => [Number(m[1]), Number(m[2])]);
}

describe("the Edit Texture tool's manipulator (design note 3 §6)", () => {
  it("places the texture's handles where the kernel hits them: the corners, then the side midpoints", () => {
    const corners = kernelTable('CORNERS');
    const sides = kernelTable('SIDES');
    expect(corners).toHaveLength(4);
    expect(sides).toHaveLength(4);
    expect(unitHandles('texture')).toEqual([...corners, ...sides]);
    expect(unitHandles('linearGradient')).toEqual([
      [0, 0.5],
      [1, 0.5],
    ]);
    expect(unitHandles('radialGradient')).toEqual([
      [0.5, 0.5],
      [1, 0.5],
      [0.5, 1],
    ]);
  });

  it("maps the handles through the kernel's matrix, in drawing units", () => {
    expect(fillHandles('texture', TEXTURE.matrix).slice(0, 4)).toEqual([
      [700, 360],
      [764, 360],
      [764, 296],
      [700, 296],
    ]);
    // The corpus's linear gradient over the 100 x 60 rectangle at (300, 300): the axis through the middle.
    expect(fillHandles('linearGradient', [100, 0, 0, 60, 300, 300])).toEqual([
      [300, 330],
      [400, 330],
    ]);
  });

  it('draws a square at every handle in the accent colour; a locked drawing draws them grey', () => {
    for (const fm of [
      TEXTURE,
      { ...TEXTURE, kind: 'linearGradient' as const },
      { ...TEXTURE, kind: 'radialGradient' as const },
    ]) {
      const open = vertices(fillOverlay(fm, D2V).data);
      const locked = vertices(fillOverlay({ ...fm, locked: true }, D2V).data);
      for (const [x, y] of fillHandles(fm.kind, fm.matrix)) {
        const vx = x + 960;
        const vy = 540 - y;
        expect(hasSquare(open, vx, vy, SELECTION_ACCENT), `${fm.kind} (${String(x)}, ${String(y)})`).toBe(
          true,
        );
        expect(hasSquare(locked, vx, vy, [140, 140, 140, 255])).toBe(true);
      }
      expect(locked.some((v) => v.c.join() === SELECTION_ACCENT.join())).toBe(false);
    }
  });

  it('draws the held matrix during a drag: the held manipulator is the released one (D-53)', () => {
    const released: Matrix = [80, 10, -5, -64, 690, 370];
    const held = fillOverlay(TEXTURE, D2V, released).data;
    const after = fillOverlay({ ...TEXTURE, matrix: released }, D2V).data;
    expect([...held]).toEqual([...after]);
    // The control: the answer's own matrix is another picture.
    expect([...fillOverlay(TEXTURE, D2V).data]).not.toEqual([...after]);
  });

  it('reads a fill_preview answer and refuses each member it cannot draw', () => {
    expect(fillPreviewOf({ commandId: 'colour.fillMapping.set', matrix: [1, 0, 0, 1, 2, 3] })).toEqual({
      commandId: 'colour.fillMapping.set',
      matrix: [1, 0, 0, 1, 2, 3],
    });
    expect(fillPreviewOf({ commandId: null, matrix: null })).toEqual({ commandId: null, matrix: null });
    const refused: [unknown, string][] = [
      [null, 'not an object'],
      [[], 'not an object'],
      [{ commandId: 3, matrix: null }, 'commandId'],
      [{ commandId: null, matrix: [1, 0, 0, 1, 0] }, 'matrix'],
      [{ commandId: null, matrix: [1, 0, 0, 1, 0, Infinity] }, 'matrix'],
      [{ commandId: null, matrix: [1, 0, 0, 1, 0, '0'] }, 'matrix'],
      [{ commandId: null, matrix: [1, 2, 2, 4, 0, 0] }, 'a singular matrix'],
    ];
    for (const [v, member] of refused) expect(() => fillPreviewOf(v), JSON.stringify(v)).toThrow(member);
  });
});

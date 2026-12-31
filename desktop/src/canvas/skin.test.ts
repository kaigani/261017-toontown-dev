// @vitest-environment node
// TTSK 2.0 (`docs/canvas-format.md` §18.5; M6 C6.3b, design note 13 §4): the window's decoder against the golden corpus
// the Rust encoder writes byte for byte (`cargo test -p tt-render --test c63_skin`): every valid file decodes to its
// JSON, every corrupt one is refused with exactly its rule. Then "one state, one answer": the window's deformation of a
// kernel payload with the scene answer's D_i equals the kernel's `anim.skeleton.deform.get` at the same rest points
// (within 1e-4 du), at a sharp bend and a stretched bone (`testdata/skin/deform-check/`, written by
// `cargo test -p tt-executor --test c63b_window_fixtures`).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { FormatError, vertexAt } from './format';
import type { Matrix } from './scene';
import {
  decodeSkin,
  deformSkin,
  prepareSkin,
  recordVertexOffsets,
  skinDrawing,
  SkinFormatError,
  type DecodedSkin,
  type SkinRule,
} from './skin';

const file = (name: string) => {
  const b = readFileSync(new URL(`./testdata/skin/${name}`, import.meta.url));
  return new Uint8Array(b.buffer, b.byteOffset, b.byteLength);
};
const json = (name: string): unknown =>
  JSON.parse(readFileSync(new URL(`./testdata/skin/${name}`, import.meta.url), 'utf8'));

/** The decoded skin in the corpus's JSON shape. */
function asJson(d: DecodedSkin): unknown {
  return {
    generation: d.generation.toString(),
    rev: d.rev.toString(),
    drawingId: d.drawingUlid,
    elementId: d.elementUlid,
    skeletonId: d.skeletonUlid,
    quality: d.quality,
    stamp: d.stamp,
    boneCount: d.boneCount,
    bounds: d.bounds,
    slots: d.slots,
    records: d.records.map((r) => {
      if (r.kind === 'bitmap' || r.kind === 'texture') return { kind: r.kind };
      const vertices = Array.from({ length: r.vertexCount }, (_, i) => vertexAt(r, i));
      const indices = Array.from(r.indices);
      return r.kind === 'solid'
        ? { kind: 'solid', vertices, indices }
        : {
            kind: 'gradient',
            radial: r.radial,
            drawingToUnit: r.drawingToUnit,
            stops: r.stops,
            vertices,
            indices,
          };
    }),
    recordFlags: d.recordFlags,
    weights: Array.from({ length: d.vertexCount }, (_, v) => {
      const out: [number, number][] = [];
      for (let k = d.weightStart[v] ?? 0; k < (d.weightStart[v + 1] ?? 0); k++)
        out.push([d.weightBone[k] ?? 0, d.weightValue[k] ?? 0]);
      return out;
    }),
  };
}

describe('TTSK decoder against the golden corpus (§18.5)', () => {
  it.each(['vector', 'bitmap'])('%s.ttsk decodes to its expected JSON', (name) => {
    expect(asJson(decodeSkin(file(`${name}.ttsk`)))).toEqual(json(`${name}.json`));
  });

  it('refuses every corrupt file with its rule, and decodes the valid ones', () => {
    const cells = json('corrupt.json') as { file: string; rule: SkinRule | null }[];
    expect(new Set(cells.flatMap((c) => (c.rule ? [c.rule] : []))).size).toBe(12);
    for (const c of cells) {
      if (c.rule === null) {
        expect(() => decodeSkin(file(c.file)), c.file).not.toThrow();
        continue;
      }
      let err: unknown;
      try {
        decodeSkin(file(c.file));
      } catch (e) {
        err = e;
      }
      expect(err, c.file).toBeInstanceOf(SkinFormatError);
      expect((err as SkinFormatError).rule, c.file).toBe(c.rule);
    }
  });

  it("refuses a record broken under TTRD's rules as TTRD's rule (§18.4 step 5)", () => {
    const b = file('vector.ttsk').slice();
    // The first record's kind (just after the colour table) set to an unknown kind: TTRD's V8.
    const d = decodeSkin(b);
    let at = 152;
    for (const s of d.slots) at += 8 + Math.ceil(new TextEncoder().encode(s.id).length / 4) * 4;
    new DataView(b.buffer, b.byteOffset).setUint16(at, 9, true);
    expect(() => decodeSkin(b)).toThrow(FormatError);
  });

  it("the back end's rest drawing carries each gradient record's rigid-fill bit (TTSK 1.1)", () => {
    const d = skinDrawing(decodeSkin(file('vector.ttsk')));
    expect(d.skin?.rigid).toEqual([false, false, true]);
    expect(d.skin?.vertexCount).toBe(decodeSkin(file('vector.ttsk')).vertexCount);
    expect(recordVertexOffsets(d.records)).toEqual([0, 4, 7]);
  });
});

describe('the deformation (05 §13.3 step 4; §19.1)', () => {
  it('moves a vertex by its weighted bone matrices, and an unweighted one not at all', () => {
    const s = prepareSkin(decodeSkin(file('vector.ttsk')));
    const d: Matrix[] = [
      [1, 0, 0, 1, 10, 0],
      [2, 0, 0, 1, 0, 0],
    ];
    const out = new Float32Array(s.vertexCount * 3);
    deformSkin(s, d, out);
    // Each vertex's weights by bone, read from the corpus's JSON (the encoder's input), not from the decoder.
    const listed = (json('vector.json') as { weights: [number, number][][] }).weights;
    expect(listed.length).toBe(s.vertexCount);
    for (let v = 0; v < s.vertexCount; v++) {
      const [x, y] = [s.rest[v * 2] ?? 0, s.rest[v * 2 + 1] ?? 0];
      const by = new Map(listed[v] ?? []);
      const [w0, w1] = [by.get(0) ?? 0, by.get(1) ?? 0];
      const want = w0 + w1 === 0 ? [x, y] : [w0 * (x + 10) + w1 * 2 * x, w0 * y + w1 * y];
      expect(out[v * 3], `vertex ${v} x`).toBeCloseTo(want[0] ?? 0, 3);
      expect(out[v * 3 + 1], `vertex ${v} y`).toBeCloseTo(want[1] ?? 0, 3);
    }
  });

  it.each(['bend', 'stretch'])(
    "one state, one answer (%s): the window's deformation equals anim.skeleton.deform.get within 1e-4 du",
    (pose) => {
      const fx = json(`deform-check/${pose}.json`) as {
        duPerField: number;
        d: Matrix[];
        points: { vertex: number; x: number; y: number }[];
      };
      const skin = decodeSkin(file('deform-check/payload.ttsk'));
      const s = prepareSkin(skin);
      const out = new Float32Array(s.vertexCount * 3);
      // The f32 output is the back ends'; the check reads the same arithmetic in f64.
      const f64 = new Float64Array(s.vertexCount * 3);
      deformSkin(s, fx.d, out);
      deformSkin(s, fx.d, f64);
      expect(fx.points.length).toBeGreaterThan(10);
      for (const p of fx.points) {
        const gx = f64[p.vertex * 3] ?? NaN;
        const gy = f64[p.vertex * 3 + 1] ?? NaN;
        expect(Math.abs(gx - p.x * fx.duPerField), `vertex ${p.vertex} x`).toBeLessThan(1e-4);
        expect(Math.abs(gy - p.y * fx.duPerField), `vertex ${p.vertex} y`).toBeLessThan(1e-4);
        expect(Math.abs((out[p.vertex * 3] ?? NaN) - gx)).toBeLessThan(1e-2);
      }
    },
  );
});

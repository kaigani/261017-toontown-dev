// A skin element's deformable geometry, TTSK 2.0 (M6 C6.3b; `docs/canvas-format.md` §18, the single source this
// decoder and Rust's `tt_render::skin` follow; 2.0's sparse, bounded weights: ruling F-127): the decoder, refusing a
// payload with the first rule S1-S12 (or TTRD's
// V4-V9 for its colour table and records) it breaks, and the deformation the Camera view draws each skin entry with
// (§19.1: each vertex p at `plane · Σ_i w_i · D_i · p`, or `plane · p` when every weight is zero; design note 13 §4).
// The window deforms; it does not tessellate, sample curves or compute weights.

import {
  decodeRecords,
  VERTEX_LEN,
  type DecodedDrawing,
  type DecodedRecord,
  type Mesh,
  type Slot,
} from './format';
import type { Matrix } from './scene';

export const SKIN_MAGIC = 'TTSK';
export const SKIN_MAJOR = 2;
export const SKIN_HEADER_LEN = 152;
/** A gradient record's flags bit 0 (TTSK 1.1; 03 §7.5): the fill keeps its undeformed mapping (rigid). */
export const RECORD_RIGID_FILL = 1;
/** The most weights a payload lists (§18.6; rule S12): 2^23. */
export const MAX_WEIGHTS = 8_388_608;

export type SkinRule = 'S1' | 'S2' | 'S3' | 'S4' | 'S5' | 'S6' | 'S7' | 'S8' | 'S9' | 'S10' | 'S11' | 'S12';

/** A refusal naming the validation rule of §18.4. */
export class SkinFormatError extends Error {
  readonly rule: SkinRule;
  constructor(rule: SkinRule, message: string) {
    super(`${rule}: ${message}`);
    this.rule = rule;
    this.name = 'SkinFormatError';
  }
}

export interface DecodedSkin {
  generation: bigint;
  rev: bigint;
  /** The skin drawing's 26-character ULID. */
  drawingUlid: string;
  /** The skin element's ULID (its id is `el_` + this). */
  elementUlid: string;
  /** The skeleton's ULID. */
  skeletonUlid: string;
  /** 0 low, 1 medium, 2 high, 3 highest (05 §13.6). */
  quality: number;
  /** The payload's key as 16 lower-case hexadecimal digits, byte 144 first (the scene answer's `skin.stamp`). */
  stamp: string;
  boneCount: number;
  vertexCount: number;
  /** Min x, min y, max x, max y, rest-space skeleton drawing units. */
  bounds: [number, number, number, number];
  slots: Slot[];
  /** Kinds 1 and 2 only (S7), every coordinate in the skeleton's rest-space drawing units. */
  records: DecodedRecord[];
  /** Each record's flags word (bit 0 of a gradient: the rigid fill). */
  recordFlags: number[];
  /** The weights, sparse (§18.3): vertex v lists bone `weightBone[k]` with `weightValue[k]` for k in
   *  `weightStart[v]` … `weightStart[v + 1]`, bones increasing, every value in (0, 1]. */
  weightStart: Uint32Array;
  weightBone: Uint32Array;
  weightValue: Float32Array;
  byteLength: number;
}

const ULID = /^[0-9A-HJKMNP-TV-Z]{26}$/;
const utf8 = new TextDecoder('utf-8');
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');

/** Decodes and validates one TTSK payload (§18.4's order); throws [`SkinFormatError`], or TTRD's `FormatError` (V4-V9)
 *  for its colour table and records. */
export function decodeSkin(payload: ArrayBuffer | Uint8Array): DecodedSkin {
  const bytes = payload instanceof Uint8Array ? payload : new Uint8Array(payload);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const len = bytes.byteLength;
  // 1-3: the magic, the major version, the header's length.
  if (len < 4 || utf8.decode(bytes.subarray(0, 4)) !== SKIN_MAGIC)
    throw new SkinFormatError('S1', 'not a TTSK payload (magic)');
  if (len < 8) throw new SkinFormatError('S3', `a payload of ${len} bytes is shorter than the header`);
  const major = view.getUint16(4, true);
  if (major !== SKIN_MAJOR)
    throw new SkinFormatError('S2', `major version ${major}; this decoder reads ${SKIN_MAJOR}`);
  if (len < SKIN_HEADER_LEN)
    throw new SkinFormatError(
      'S3',
      `a payload of ${len} bytes is shorter than the ${SKIN_HEADER_LEN}-byte header`,
    );
  const headerLen = view.getUint16(8, true);
  if (headerLen !== SKIN_HEADER_LEN)
    throw new SkinFormatError('S3', `header length ${headerLen}; 2.x headers are ${SKIN_HEADER_LEN} bytes`);
  // 4: the header in offset order.
  const quality = view.getUint8(10);
  if (quality > 3) throw new SkinFormatError('S8', `vector quality ${quality}`);
  const slotCount = view.getUint32(12, true);
  const generation = view.getBigUint64(16, true);
  const rev = view.getBigUint64(24, true);
  const id = (at: number, what: string) => {
    const s = utf8.decode(bytes.subarray(at, at + 26));
    if (!ULID.test(s))
      throw new SkinFormatError('S10', `the ${what} id is not 26 Crockford base-32 characters`);
    return s;
  };
  const drawingUlid = id(32, 'drawing');
  const recordCount = view.getUint32(60, true);
  const boneCount = view.getUint32(64, true);
  if (boneCount === 0) throw new SkinFormatError('S4', 'a bone count of 0');
  const vertexCount = view.getUint32(68, true);
  const bounds: [number, number, number, number] = [0, 0, 0, 0];
  for (let i = 0; i < 4; i++) {
    const v = view.getFloat32(72 + i * 4, true);
    if (!Number.isFinite(v)) throw new SkinFormatError('S9', 'a bounds value is not finite');
    bounds[i] = v;
  }
  const elementUlid = id(88, 'element');
  const skeletonUlid = id(116, 'skeleton');
  const stamp = hex(bytes.subarray(144, 152));
  // 5: the colour table and the records, under TTRD's rules; then no bitmap reference.
  const body = decodeRecords(bytes, SKIN_HEADER_LEN, slotCount, recordCount);
  if (body.records.some((r) => r.kind === 'bitmap'))
    throw new SkinFormatError('S7', 'a bitmap reference (kind 3), which TTSK does not hold');
  // 6: the vertex count.
  const held = body.records.reduce((n, r) => n + (r.kind === 'bitmap' ? 0 : r.vertexCount), 0);
  if (held !== vertexCount)
    throw new SkinFormatError('S4', `a vertex count of ${vertexCount}; the records hold ${held}`);
  // 7: the weights, vertex by vertex: a count (S5 when the bytes end, S11 over the bone count, S12 when the running
  // total passes the bound, checked before the pairs are read), then its (bone, weight) pairs (S11: a bone out of range
  // or not above the one before; S9: a weight not in (0, 1]), summing to 1 (S6); no byte after the last vertex (S5).
  const weightStart = new Uint32Array(vertexCount + 1);
  const bonesOut: number[] = [];
  const valuesOut: number[] = [];
  let at = body.end;
  for (let v = 0; v < vertexCount; v++) {
    weightStart[v] = bonesOut.length;
    if (len - at < 4) throw new SkinFormatError('S5', `the weights end inside vertex ${v}'s count`);
    const count = view.getUint32(at, true);
    at += 4;
    if (count > boneCount)
      throw new SkinFormatError('S11', `vertex ${v} lists ${count} weights for ${boneCount} bones`);
    const total = bonesOut.length + count;
    if (total > MAX_WEIGHTS)
      throw new SkinFormatError('S12', `${total} weights by vertex ${v}, over the bound of ${MAX_WEIGHTS}`);
    if (len - at < count * 8) throw new SkinFormatError('S5', `the weights end inside vertex ${v}'s pairs`);
    // The sum in f32, as the encoder's and Rust's decoder's.
    let sum = 0;
    let last = -1;
    for (let k = 0; k < count; k++) {
      const bone = view.getUint32(at + k * 8, true);
      const w = view.getFloat32(at + k * 8 + 4, true);
      if (bone >= boneCount || bone <= last)
        throw new SkinFormatError('S11', `vertex ${v} lists bone ${bone} out of range or out of order`);
      if (!Number.isFinite(w) || !(w > 0) || w > 1)
        throw new SkinFormatError('S9', `vertex ${v} lists a weight of ${w}`);
      last = bone;
      sum = Math.fround(sum + w);
      bonesOut.push(bone);
      valuesOut.push(w);
    }
    at += count * 8;
    if (count > 0 && Math.abs(sum - 1) > 1e-5)
      throw new SkinFormatError('S6', `vertex ${v}'s weights sum to ${sum}`);
  }
  weightStart[vertexCount] = bonesOut.length;
  if (at !== len) throw new SkinFormatError('S5', `${len - at} bytes after the last vertex's weights`);
  return {
    generation,
    rev,
    drawingUlid,
    elementUlid,
    skeletonUlid,
    quality,
    stamp,
    boneCount,
    vertexCount,
    bounds,
    slots: body.slots,
    records: body.records,
    recordFlags: body.recordFlags,
    weightStart,
    weightBone: Uint32Array.from(bonesOut),
    weightValue: Float32Array.from(valuesOut),
    byteLength: len,
  };
}

/** A decoded skin ready to deform every frame: its rest positions and each vertex's non-zero weights (sparse). */
export interface PreparedSkin {
  readonly vertexCount: number;
  readonly boneCount: number;
  /** `2 × vertexCount`: x, y at rest. */
  readonly rest: Float64Array;
  /** Vertex v's weights are `bone[k]`, `weight[k]` for k in `start[v]` … `start[v + 1]`. */
  readonly start: Uint32Array;
  readonly bone: Uint32Array;
  readonly weight: Float64Array;
}

/** Prepares `skin` for `deformSkin`. */
export function prepareSkin(skin: DecodedSkin): PreparedSkin {
  const n = skin.vertexCount;
  const nb = skin.boneCount;
  const rest = new Float64Array(n * 2);
  let at = 0;
  for (const r of skin.records) {
    if (r.kind === 'bitmap') continue;
    const dv = new DataView(r.vertices.buffer, r.vertices.byteOffset, r.vertices.byteLength);
    for (let i = 0; i < r.vertexCount; i++, at++) {
      rest[at * 2] = dv.getFloat32(i * VERTEX_LEN, true);
      rest[at * 2 + 1] = dv.getFloat32(i * VERTEX_LEN + 4, true);
    }
  }
  return {
    vertexCount: n,
    boneCount: nb,
    rest,
    start: skin.weightStart,
    bone: skin.weightBone,
    weight: Float64Array.from(skin.weightValue),
  };
}

/**
 * 05 §13.3 step 4: each vertex p at `Σ_i w_i · D_i · p` (p itself when every weight is zero), the skeleton's drawing
 * units, before its plane. Written to `out` as 12-byte vertices (x, y as f32 and 4 bytes unused: the back ends read it
 * with the TTRD vertex stride), `3 × vertexCount` floats. Bones beyond `d`'s length (a payload older than the answer's
 * bone list) are taken as the identity.
 */
export function deformSkin(s: PreparedSkin, d: readonly Matrix[], out: Float32Array | Float64Array): void {
  const { rest, start, bone, weight } = s;
  for (let v = 0; v < s.vertexCount; v++) {
    const x = rest[v * 2] ?? 0;
    const y = rest[v * 2 + 1] ?? 0;
    const k0 = start[v] ?? 0;
    const k1 = start[v + 1] ?? 0;
    let ox = x;
    let oy = y;
    if (k1 > k0) {
      ox = 0;
      oy = 0;
      for (let k = k0; k < k1; k++) {
        const w = weight[k] ?? 0;
        const m = d[bone[k] ?? 0];
        if (m) {
          ox += w * (m[0] * x + m[2] * y + m[4]);
          oy += w * (m[1] * x + m[3] * y + m[5]);
        } else {
          ox += w * x;
          oy += w * y;
        }
      }
    }
    out[v * 3] = ox;
    out[v * 3 + 1] = oy;
    out[v * 3 + 2] = 0;
  }
}

/** The rest-space drawing a back end holds for a skin (its records as TTRD's), with each record's rigid-fill bit. */
export function skinDrawing(skin: DecodedSkin): DecodedDrawing {
  return {
    generation: skin.generation,
    rev: skin.rev,
    drawingUlid: skin.drawingUlid,
    bucket: 0,
    flags: 0,
    bounds: skin.bounds,
    slots: skin.slots,
    records: skin.records,
    byteLength: skin.byteLength,
    skin: {
      vertexCount: skin.vertexCount,
      rigid: skin.recordFlags.map(
        (f, i) => skin.records[i]?.kind === 'gradient' && (f & RECORD_RIGID_FILL) !== 0,
      ),
    },
  };
}

/** The mesh records' vertex offsets in a skin's vertex order (`deformSkin`'s output), record by record. */
export function recordVertexOffsets(records: readonly DecodedRecord[]): number[] {
  const out: number[] = [];
  let at = 0;
  for (const r of records) {
    out.push(at);
    if (r.kind !== 'bitmap') at += (r as Mesh).vertexCount;
  }
  return out;
}

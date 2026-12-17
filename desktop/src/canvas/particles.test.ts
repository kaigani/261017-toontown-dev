// @vitest-environment node
/// <reference types="node" />
// The places of the particles (TTPP, docs/canvas-format.md §25.3): the kernel's payload decodes to the blocks its scene
// answer names, and each part of a damaged one is refused.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import { parseWireJson } from '../ipc/wireJson';
import { decodePlaces, MAX_PLACES, MAX_STAMPS, PLACE_BYTES } from './particles';
import { parseSceneAnswer } from './scene';
import type { SceneDraw } from './sceneDraws';

const here = fileURLToPath(new URL('./testdata/', import.meta.url));
const kept = new Uint8Array(readFileSync(`${here}places.ttpp`));
/** A copy of the kernel's payload, changed. */
const payload = (change?: (v: DataView) => void): ArrayBuffer => {
  const buffer = kept.slice().buffer;
  change?.(new DataView(buffer));
  return buffer;
};

describe('the places of the particles', () => {
  it("are the blocks of the kernel's scene answer, by their stamps", () => {
    const of = decodePlaces(payload());
    expect([of.generation, of.opening]).toEqual([1n, 3n]);
    const answer = readFileSync(`${here}scene/valid/camera-1.12-particles.json`, 'utf8');
    const stamps: string[] = [];
    const walk = (draws: readonly SceneDraw[]) => {
      for (const d of draws) {
        if (d.kind === 'particles') stamps.push(d.stamp);
        else if (d.kind !== 'entry' && d.kind !== 'stand') walk(d.draws);
      }
    };
    walk(parseSceneAnswer(parseWireJson(answer)).scene.draws ?? []);
    expect([...of.blocks.keys()]).toEqual(stamps);
    expect(of.refused.size).toBe(0);
    const [copy, own] = [...of.blocks.values()];
    if (!copy || !own) throw new Error('not two blocks');
    expect([copy.count, own.count]).toEqual([6, 6]);
    expect(own.bytes.byteLength).toBe(6 * PLACE_BYTES);
    // The copy lies half a field to the right and three quarters down, at each place's own depth.
    const at = (b: typeof own, i: number, k: number) =>
      new DataView(b.bytes.buffer, b.bytes.byteOffset).getFloat32(i * PLACE_BYTES + k * 4, true);
    for (let i = 0; i < own.count; i += 1) {
      const nearer = at(own, i, 6);
      expect(at(copy, i, 4) - at(own, i, 4)).toBeCloseTo(80 * nearer, 2);
      expect(at(copy, i, 5) - at(own, i, 5)).toBeCloseTo(120 * nearer, 2);
    }
  });

  it('say why a block has none', () => {
    const why = new TextEncoder().encode('too many lines — fewer');
    const whole = new Uint8Array(40 + 24 + why.length);
    const v = new DataView(whole.buffer);
    whole.set(new TextEncoder().encode('TTPP'));
    v.setUint32(4, 1, true);
    v.setUint32(24, 1, true);
    v.setBigUint64(32, BigInt(whole.length), true);
    v.setBigUint64(40, 10n, true);
    v.setUint32(48, 1, true);
    v.setUint32(52, why.length, true);
    v.setBigUint64(56, 64n, true);
    whole.set(why, 64);
    const of = decodePlaces(whole.buffer);
    expect(of.blocks.size).toBe(0);
    expect([...of.refused]).toEqual([['000000000000000a', 'too many lines — fewer']]);
  });

  it('are refused when a part is damaged', () => {
    const cases: [string, (v: DataView) => void][] = [
      [
        'TTPP: magic',
        (v) => {
          v.setUint8(0, 0);
        },
      ],
      [
        'TTPP: version',
        (v) => {
          v.setUint32(4, 2, true);
        },
      ],
      [
        'TTPP: bounds',
        (v) => {
          v.setUint32(24, MAX_STAMPS + 1, true);
        },
      ],
      [
        'TTPP: bounds',
        (v) => {
          v.setUint32(28, MAX_PLACES + 1, true);
        },
      ],
      [
        'TTPP: size',
        (v) => {
          v.setUint32(28, 13, true);
        },
      ],
      [
        'TTPP: size',
        (v) => {
          v.setBigUint64(32, 471n, true);
        },
      ],
      [
        'TTPP: block 0: state',
        (v) => {
          v.setUint32(48, 7, true);
        },
      ],
      [
        'TTPP: block 0: count',
        (v) => {
          v.setUint32(52, 13, true);
        },
      ],
      [
        'TTPP: block 0: offset',
        (v) => {
          v.setBigUint64(56, 120n, true);
        },
      ],
      [
        'TTPP: block 1: offset',
        (v) => {
          v.setUint32(52, 5, true);
        },
      ],
      [
        'TTPP: size',
        (v) => {
          v.setUint32(76, 5, true);
        },
      ],
    ];
    for (const [why, change] of cases) expect(() => decodePlaces(payload(change)), why).toThrow(why);
    expect(() => decodePlaces(kept.slice(0, 39).buffer)).toThrow('TTPP: magic');
    expect(() => decodePlaces(kept.slice(0, -1).buffer)).toThrow('TTPP: size');
  });
});

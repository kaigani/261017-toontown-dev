// @vitest-environment node
/// <reference types="node" />
// The places of the particles (TTPP, docs/canvas-format.md §25.3): the kernel's payload decodes to the blocks its scene
// answer names, and each part of a damaged one is refused.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import { parseWireJson } from '../ipc/wireJson';
import { decodePlaces, decodeSheet, MAX_PLACES, MAX_STAMPS, PLACE_BYTES, stepScale } from './particles';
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

  /** An answer of one block without places, in a state with its text. */
  const without = (state: number, text: string): ArrayBuffer => {
    const why = new TextEncoder().encode(text);
    const whole = new Uint8Array(40 + 24 + why.length);
    const v = new DataView(whole.buffer);
    whole.set(new TextEncoder().encode('TTPP'));
    v.setUint32(4, 1, true);
    v.setUint32(24, 1, true);
    v.setBigUint64(32, BigInt(whole.length), true);
    v.setBigUint64(40, 10n, true);
    v.setUint32(48, state, true);
    v.setUint32(52, why.length, true);
    v.setBigUint64(56, 64n, true);
    whole.set(why, 64);
    return whole.buffer;
  };

  it('say why a block has none', () => {
    const at = '000000000000000a';
    const parts = (state: number, text: string) => {
      const of = decodePlaces(without(state, text));
      return [of.blocks.size, [...of.refused], [...of.pending], [...of.cancelled]];
    };
    expect(parts(1, 'too many lines — fewer')).toEqual([0, [[at, 'too many lines — fewer']], [], []]);
    expect(parts(2, 'job-7')).toEqual([0, [], [[at, 'job-7']], []]);
    expect(parts(3, '')).toEqual([0, [], [], [at]]);
    // A cancelled one has no text, and no state is past it.
    expect(() => parts(3, 'x')).toThrow('TTPP: block 0: count');
    expect(() => parts(4, '')).toThrow('TTPP: block 0: state');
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

describe("the sprites' pictures", () => {
  const kept = new Uint8Array(readFileSync(`${here}sheet.ttsp`));
  const damaged = (change: (v: DataView) => void) => () => {
    const buffer = kept.slice().buffer;
    change(new DataView(buffer));
    decodeSheet(buffer);
  };

  it("are the artwork of the kernel's scene answer, with their halvings", () => {
    const s = decodeSheet(kept.slice().buffer);
    const answer = readFileSync(`${here}scene/valid/camera-1.12-particles.json`, 'utf8');
    const [draw] = parseSceneAnswer(parseWireJson(answer)).scene.draws ?? [];
    expect(answer).toContain(`"sprites": "${s.stamp}"`);
    expect(draw).toBeDefined();
    expect([s.generation, s.opening, s.step, s.soft, s.own]).toEqual([1n, 3n, -4, false, false]);
    expect(s.scale).toBe(stepScale(-4));
    expect(stepScale(4)).toBe(4);
    s.levels.forEach((l, i) => {
      expect(l.length).toBe((s.width >> i) * (s.height >> i) * 4);
    });
    expect(s.bytes).toBe(s.levels.reduce((n, l) => n + l.length, 0));
    // Each sprite's origin lies in its cell, its margin is clear, and something is drawn in it.
    for (let i = 0; i < s.cells.length; i += 8) {
      const [x, y, w, h, ox, oy] = s.cells.slice(i, i + 6) as unknown as [
        number,
        number,
        number,
        number,
        number,
        number,
      ];
      expect(ox > x && ox < x + w && oy > y && oy < y + h).toBe(true);
      const alpha = (px: number, py: number) => s.levels[0]?.[(py * s.width + px) * 4 + 3] ?? -1;
      let seen = 0;
      for (let py = y; py < y + h; py++)
        for (let px = x; px < x + w; px++) {
          const edge = Math.min(px - x, py - y, x + w - 1 - px, y + h - 1 - py) < 14;
          if (edge) expect(alpha(px, py)).toBe(0);
          else seen = Math.max(seen, alpha(px, py));
        }
      expect(seen).toBeGreaterThan(100);
    }
  });

  it('are refused when a part is damaged', () => {
    const cases: [string, (v: DataView) => void][] = [
      [
        'TTSP: magic',
        (v) => {
          v.setUint8(3, 0);
        },
      ],
      [
        'TTSP: version',
        (v) => {
          v.setUint32(4, 2, true);
        },
      ],
      [
        'TTSP: bounds',
        (v) => {
          v.setInt32(32, -21, true);
        },
      ],
      [
        'TTSP: bounds',
        (v) => {
          v.setUint32(36, 4, true);
        },
      ],
      [
        'TTSP: bounds',
        (v) => {
          v.setUint32(40, 4104, true);
        },
      ],
      [
        'TTSP: bounds',
        (v) => {
          v.setUint32(44, 81, true);
        },
      ],
      [
        'TTSP: bounds',
        (v) => {
          v.setUint32(48, 5, true);
        },
      ],
      [
        'TTSP: size',
        (v) => {
          v.setUint32(52, v.getUint32(52, true) + 1, true);
        },
      ],
      [
        'TTSP: size',
        (v) => {
          v.setBigUint64(56, 9n, true);
        },
      ],
      [
        'TTSP: sprite 0',
        (v) => {
          v.setUint16(64, 4096, true);
        },
      ],
      [
        'TTSP: sprite 0',
        (v) => {
          v.setFloat32(72, NaN, true);
        },
      ],
    ];
    for (const [why, change] of cases) expect(damaged(change), why).toThrow(why);
    expect(() => decodeSheet(kept.slice(0, 60).buffer)).toThrow('TTSP: magic');
    expect(() => decodeSheet(kept.slice(0, -4).buffer)).toThrow('TTSP: size');
  });
});

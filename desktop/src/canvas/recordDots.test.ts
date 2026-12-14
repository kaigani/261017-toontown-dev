// The Record tool's dots (05 §14.3; design note 10 §6): which presses record, the samples the dots read takes (seconds
// from the press, as the release's commit gives the kernel), the answer's parse and the dots drawn.
import { describe, expect, it } from 'vitest';

import type { WireEvent } from './input';
import {
  isRecordPress,
  recordDotsOf,
  recordDotsTris,
  recordFrameBackTo,
  recordFrameFollow,
  recordSamples,
} from './recordDots';

const ev = (type: WireEvent['type'], x: number, y: number, dt: number): WireEvent => ({
  type,
  x,
  y,
  modifiers: [],
  dt,
});

describe('the Record tool dots', () => {
  it('records a drag of the box (inside, a corner or side, the rotation handle) with the Record tool only', () => {
    expect(isRecordPress('scene:record', { kind: 'inside' })).toBe(true);
    expect(isRecordPress('scene:record', { kind: 'handle', handle: 'corner', index: 2 })).toBe(true);
    expect(isRecordPress('scene:record', { kind: 'handle', handle: 'side', index: 1 })).toBe(true);
    expect(isRecordPress('scene:record', { kind: 'handle', handle: 'rotate' })).toBe(true);
    // The kernel's `record_kind` takes no pivot, skew or circle handle, nor an empty press.
    expect(isRecordPress('scene:record', { kind: 'handle', handle: 'pivot' })).toBe(false);
    expect(isRecordPress('scene:record', { kind: 'empty' })).toBe(false);
    expect(isRecordPress('scene:record', null)).toBe(false);
    // The temporary Select (05 line 393) acts with Select: no recording.
    expect(isRecordPress('scene:select', { kind: 'inside' })).toBe(false);
  });

  it('takes the press and the moves at the summed dt, in seconds from the press', () => {
    const events = [
      ev('down', 10, 20, 0),
      ev('move', 12, 21, 16),
      ev('wheel', 0, 0, 5),
      ev('move', 15, 22, 17),
    ];
    expect(recordSamples(events)).toEqual([
      { t: 0, x: 10, y: 20 },
      { t: 0.016, x: 12, y: 21 },
      { t: 0.038, x: 15, y: 22 },
    ]);
    expect(recordSamples([])).toEqual([]);
  });

  it("parses the answer's dots and refuses a malformed one", () => {
    expect(
      recordDotsOf({
        dots: [
          { frame: 5, at: [1, 2] },
          { frame: 6, at: [3, 4] },
        ],
      }),
    ).toEqual([
      { frame: 5, at: [1, 2] },
      { frame: 6, at: [3, 4] },
    ]);
    expect(() => recordDotsOf({})).toThrow(TypeError);
    expect(() => recordDotsOf({ dots: [{ frame: 1, at: [1] }] })).toThrow(TypeError);
    expect(() => recordDotsOf(null)).toThrow(TypeError);
  });

  it('draws a disc per recorded frame, the newest larger; none for no dots', () => {
    expect(recordDotsTris([])).toBeNull();
    const one = recordDotsTris([{ frame: 1, at: [0, 0] }]);
    const two = recordDotsTris([
      { frame: 1, at: [0, 0] },
      { frame: 2, at: [10, 0] },
    ]);
    expect(one?.vertexCount).toBeGreaterThan(0);
    expect(two?.vertexCount).toBeGreaterThan(one?.vertexCount ?? 0);
    // The newest dot reaches further from its centre than an older one (twice the radius).
    if (!two) throw new Error('no dots drawn');
    const xs: number[] = [];
    for (let k = 0; k < two.vertexCount; k++) xs.push(two.data[k * 6] ?? 0);
    const first = xs.filter((x) => x < 5);
    const newest = xs.filter((x) => x >= 5);
    expect(Math.max(...newest) - 10).toBeCloseTo(2 * Math.max(...first), 5);
  });
});

describe('the current frame during a held recording (F-102 item 3; 05 line 1049)', () => {
  const dots = (frames: number[]) => frames.map((frame) => ({ frame, at: [0, 0] as const }));
  it('follows the newest dot, once per new frame, from the press frame', () => {
    const a = recordFrameFollow(null, dots([30]));
    expect(a).toEqual({ start: 30, at: 30 });
    const b = recordFrameFollow(a, dots([30, 31, 32]));
    expect(b).toEqual({ start: 30, at: 32 });
    // The same newest frame: nothing to send.
    expect(recordFrameFollow(b, dots([30, 31, 32]))).toBeNull();
    // No dots (a refused read): the frame stays.
    expect(recordFrameFollow(b, [])).toBeNull();
  });
  it('a cancelled or refused recording puts back the press frame, only when it moved', () => {
    expect(recordFrameBackTo({ start: 30, at: 34 })).toBe(30);
    expect(recordFrameBackTo({ start: 30, at: 30 })).toBeNull();
    expect(recordFrameBackTo(null)).toBeNull();
  });
});

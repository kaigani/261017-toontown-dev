// Columnate's live total (04 §13.10): the three formulas, the single-drawing case and a typed total's loops.
import { describe, expect, it } from 'vitest';

import { columnateTotal, drawingsBetween, loopsForTotal } from './columnate';

describe("Columnate's total frames", () => {
  it('none: (n - 1)·e + l', () => {
    expect(columnateTotal({ n: 3, each: 2, last: 5, mode: 'none', loops: 7 })).toBe(9);
  });

  it('continuous, k loops: (k·n - 1)·e + l', () => {
    // 1-2-3-1-2-3 on twos, the last on ones: 5 drawings on twos and one frame.
    expect(columnateTotal({ n: 3, each: 2, last: 1, mode: 'continuous', loops: 2 })).toBe(11);
  });

  it('forward-backward, k loops: (k·(2n - 2) - 1)·e + l (2 loops of 1-2-3 → 1-2-3-2-1-2-3-2)', () => {
    expect(columnateTotal({ n: 3, each: 1, last: 1, mode: 'forwardBackward', loops: 2 })).toBe(8);
  });

  it('one drawing: forward-backward behaves as continuous', () => {
    const fb = columnateTotal({ n: 1, each: 2, last: 2, mode: 'forwardBackward', loops: 3 });
    expect(fb).toBe(columnateTotal({ n: 1, each: 2, last: 2, mode: 'continuous', loops: 3 }));
    expect(fb).toBe(6);
  });

  it('a typed total gives ceil(frames ÷ frames per loop) loops', () => {
    expect(loopsForTotal({ n: 3, each: 2, last: 2, mode: 'continuous' }, 13)).toBe(3);
    expect(loopsForTotal({ n: 3, each: 1, last: 1, mode: 'forwardBackward' }, 8)).toBe(2);
    expect(loopsForTotal({ n: 3, each: 1, last: 1, mode: 'none' }, 50)).toBe(1);
  });

  it('the drawings run in bank order, reversed when the last precedes the first', () => {
    const bank = ['1', '2', '3', '4'];
    expect(drawingsBetween(bank, '2', '4')).toEqual(['2', '3', '4']);
    expect(drawingsBetween(bank, '4', '2')).toEqual(['4', '3', '2']);
    expect(drawingsBetween(bank, '9', '2')).toEqual([]);
  });
});

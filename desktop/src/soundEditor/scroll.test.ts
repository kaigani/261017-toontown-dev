// The editor's axes scroll (07 lines 388 and 421; C81B-R1S-02): following, clamping and the wheel.
import { describe, expect, it } from 'vitest';

import {
  clampScroll,
  follow,
  frameContent,
  frameSpan,
  MARGIN,
  scrollMax,
  sourceContent,
  TAIL,
  timeSpan,
  wheelPx,
} from './scroll';
import type { EditorPlacement } from './model';

const P: EditorPlacement = {
  id: 'pl_1',
  file: 'line1.wav',
  assetId: 'as_1',
  startFrame: 1000,
  stopFrame: 1008,
  naturalEndFrame: 1060,
  inPoint: 60,
  outPoint: 62.5,
  loops: 1,
  volume: 0,
  envelope: [],
  hasLipSync: false,
  missing: false,
};

describe('the sound editor axes scroll', () => {
  it('keeps a span in view unchanged, and brings one from either side in a margin from the edge', () => {
    expect(follow(0, 100, 116, 400)).toBe(0);
    // Right of the view: its end a margin in from the right edge.
    expect(follow(0, 15984, 16000, 400)).toBe(16000 - 400 + MARGIN);
    // Left of the view: its start a margin in from the left edge.
    expect(follow(5000, 100, 116, 400)).toBe(100 - MARGIN);
    // Wider than the view: its start.
    expect(follow(0, 9600, 10000, 400)).toBe(9600 - MARGIN);
    // A long segment half in view stays (a drag of its end does not jump the axis).
    expect(follow(9600, 9400, 10400, 400)).toBe(9600);
  });

  it('clamps to the content and its tail', () => {
    expect(scrollMax(1000, 400)).toBe(1000 + TAIL - 400);
    expect(clampScroll(5000, 1000, 400)).toBe(664);
    expect(clampScroll(-5, 1000, 400)).toBe(0);
    expect(scrollMax(100, 400)).toBe(0);
  });

  it('measures the content to the last placement, the current frame, the source end, the out-point or the pointer', () => {
    // 16 px a frame and 160 px a second at zoom 50.
    expect(frameContent([P], 1, 50)).toBe(1008 * 16);
    expect(frameContent([P], 2000, 50)).toBe(2000 * 16);
    expect(sourceContent(null, P, null, 50)).toBe(62.5 * 160);
    expect(sourceContent(90, P, 70, 50)).toBe(90 * 160);
    expect(frameSpan(1000, 50)).toEqual([999 * 16, 1000 * 16]);
    expect(timeSpan(60, 60, 50)).toEqual([9600, 9601]);
  });

  it('takes a horizontal wheel turn, or Shift with the wheel, and leaves a plain vertical turn to the panel', () => {
    expect(wheelPx({ deltaX: 30, deltaY: 0, deltaMode: 0, shiftKey: false }, 400)).toBe(30);
    expect(wheelPx({ deltaX: 0, deltaY: 30, deltaMode: 0, shiftKey: false }, 400)).toBe(0);
    expect(wheelPx({ deltaX: 0, deltaY: -3, deltaMode: 1, shiftKey: true }, 400)).toBe(-48);
    expect(wheelPx({ deltaX: 1, deltaY: 0, deltaMode: 2, shiftKey: false }, 400)).toBe(400);
  });
});

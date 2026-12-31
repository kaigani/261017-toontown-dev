// The clips' waveforms (07 §6.1, §7.1; M8 C8.1b): the kernel's per-frame summary parsed, and drawn as each frame's span
// from its lowest to its highest sample about the bar's middle.
import { describe, expect, it } from 'vitest';

import {
  bucketsPerFrame,
  clipKey,
  clips,
  drawWave,
  drawWaveAcross,
  frameAt,
  parseWaveform,
} from './waveforms';

describe('the waveform answer', () => {
  it('keeps each frame with its lowest and highest sample, a peak past full scale too (the clip indicator)', () => {
    expect(
      parseWaveform({
        fps: 24,
        startFrame: 1,
        endFrame: 2,
        frames: [
          { frame: 1, min: -0.5, max: 0.25, rms: 0.1, peakDb: -6, rmsDb: -20, silent: false },
          { frame: 2, min: -1.5, max: 1.2, rms: 0.9, peakDb: 1, rmsDb: -1, silent: false },
        ],
      }),
    ).toEqual([
      { frame: 1, min: -0.5, max: 0.25 },
      { frame: 2, min: -1.5, max: 1.2 },
    ]);
  });

  it('clips when a frame passes full scale either way, not at it', () => {
    expect(clips([{ frame: 1, min: -1, max: 1 }])).toBe(false);
    expect(clips([{ frame: 1, min: -0.5, max: 1.01 }])).toBe(true);
    expect(clips([{ frame: 1, min: -1.2, max: 0.5 }])).toBe(true);
    expect(clips([])).toBe(false);
  });

  it('is nothing for a pending or malformed answer', () => {
    expect(parseWaveform({ status: 'pending' })).toBeNull();
    expect(parseWaveform({ frames: [{ frame: 1, min: 'x', max: 0 }] })).toBeNull();
    expect(parseWaveform(null)).toBeNull();
  });

  it('is read again when the span or the file changes', () => {
    const c = { clipId: 'pl_1', from: 1, to: 8, file: 'a.wav' };
    expect(clipKey(c)).not.toBe(clipKey({ ...c, to: 9 }));
    expect(clipKey(c)).not.toBe(clipKey({ ...c, file: 'b.wav' }));
    expect(clipKey(c).startsWith('pl_1|')).toBe(true);
    // And when the zoom's buckets a frame change (C81B-R1S-03).
    expect(clipKey(c, 16)).not.toBe(clipKey(c, 8));
  });

  it('keeps the bucket within the frame of an answer read in several a frame', () => {
    expect(
      parseWaveform({
        frames: [
          { frame: 1, bucket: 0, min: 0, max: 0 },
          { frame: 1, bucket: 1, min: -0.9, max: 0.9 },
        ],
      }),
    ).toEqual([
      { frame: 1, bucket: 0, min: 0, max: 0 },
      { frame: 1, bucket: 1, min: -0.9, max: 0.9 },
    ]);
  });

  it('asks a bucket a pixel column: at least one, at most 32, and few enough for one answer (C81B-R1S-03)', () => {
    expect(bucketsPerFrame(16, 8)).toBe(16);
    expect(bucketsPerFrame(48, 8)).toBe(32);
    expect(bucketsPerFrame(0.2, 8)).toBe(1);
    expect(bucketsPerFrame(6, 8)).toBe(6);
    // 10,000 frames at 16 pixels: 160,000 records; 10 a frame fit the kernel's 100,000.
    expect(bucketsPerFrame(16, 10_000)).toBe(10);
    expect(bucketsPerFrame(16, 1_000_000)).toBe(1);
  });
});

describe('the drawn waveform', () => {
  function recorder() {
    const rects: [number, number, number, number, unknown][] = [];
    const ctx = {
      fillStyle: '' as string | CanvasGradient | CanvasPattern,
      fillRect(x: number, y: number, w: number, h: number) {
        rects.push([x, y, w, h, ctx.fillStyle]);
      },
    };
    return { ctx, rects };
  }

  it("spans each frame in view from its highest to its lowest sample about the bar's middle", () => {
    const { ctx, rects } = recorder();
    const frames = [
      { frame: 1, min: -0.5, max: 0.5 },
      { frame: 2, min: 0, max: 0 },
      { frame: 3, min: -1, max: 0.25 },
      { frame: 4, min: -1, max: 1 },
    ];
    // Frames 2-3 in view, 10 pixels a frame from x 100; a bar 20 high from y 0 (middle 10).
    drawWave(ctx, frames, 2, 3, (f) => 100 + (f - 1) * 10, 10, 0, 20, '#000');
    expect(rects).toEqual([
      // Silence: a line at the middle.
      [110, 10, 9, 1, '#000'],
      // From +0.25 (y 7.5) down to -1 (y 20).
      [120, 7.5, 9, 12.5, '#000'],
    ]);
  });

  it('draws each bucket of a frame read in several in its own column: an impulse paints one column (C81B-R1S-03)', () => {
    const { ctx, rects } = recorder();
    // Frame 2 at 16 pixels, read in 16 buckets: silence except bucket 5.
    const frames = Array.from({ length: 16 }, (_, k) =>
      k === 5 ? { frame: 2, bucket: k, min: -1, max: 1 } : { frame: 2, bucket: k, min: 0, max: 0 },
    );
    drawWave(ctx, frames, 1, 4, (f) => (f - 1) * 16, 16, 0, 20, '#000');
    expect(rects).toHaveLength(16);
    const tall = rects.filter((r) => r[3] > 1);
    expect(tall).toEqual([[16 + 5, 0, 1, 20, '#000']]);
    // Every column one pixel wide, side by side across the frame.
    expect(rects.map((r) => r[0])).toEqual(Array.from({ length: 16 }, (_, k) => 16 + k));
  });

  it('turned for the Exposure Sheet: a cell spans the frame across the band, from its lowest to its highest sample', () => {
    const { ctx, rects } = recorder();
    // A band 80 wide from x 10 (middle 50), a row 20 high at y 40.
    drawWaveAcross(ctx, { frame: 3, min: -1, max: 0.25 }, 10, 80, 40, 20, '#000');
    drawWaveAcross(ctx, { frame: 4, min: 0, max: 0 }, 10, 80, 60, 20, '#000');
    expect(rects).toEqual([
      // From -1 (x 10) to +0.25 (x 60), the row less a pixel.
      [10, 40, 50, 19, '#000'],
      // Silence: a line down the middle.
      [50, 60, 1, 19, '#000'],
    ]);
  });

  it('draws a peak past full scale at the edge of the bar, not outside it', () => {
    const { ctx, rects } = recorder();
    drawWave(ctx, [{ frame: 1, min: -1.5, max: 1.2 }], 1, 1, () => 0, 10, 0, 20, '#000');
    drawWaveAcross(ctx, { frame: 1, min: -1.5, max: 1.2 }, 10, 80, 40, 20, '#000');
    expect(rects).toEqual([
      [0, 0, 9, 20, '#000'],
      [10, 40, 80, 19, '#000'],
    ]);
  });
});

describe("a frame's summary", () => {
  it('is found by its frame, in a run with a gap too, and missing frames are null', () => {
    const run = [
      { frame: 5, min: 0, max: 0.1 },
      { frame: 6, min: 0, max: 0.2 },
      { frame: 8, min: 0, max: 0.4 },
    ];
    expect(frameAt(run, 6)?.max).toBe(0.2);
    expect(frameAt(run, 8)?.max).toBe(0.4);
    expect(frameAt(run, 7)).toBeNull();
    expect(frameAt(run, 4)).toBeNull();
    expect(frameAt([], 1)).toBeNull();
  });
});

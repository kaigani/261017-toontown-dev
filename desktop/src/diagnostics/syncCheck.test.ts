// M8 C8.1b: the sync receipt's arithmetic (SI-281): a frame's scene time as the kernel's frame span, the distance
// zero inside it, and the bound at half a frame (at most 22 ms) for p95 and one frame for p99.
import { describe, expect, it } from 'vitest';
import { distanceMs, frameStart, summarise } from './syncCheck';

const heard = (mixSample: number | null, underruns = 0) => ({
  atNs: 0,
  heard: { open: true, position: 0, lead: 2_400, mixSample, run: true, underruns },
});

describe('the sync receipt', () => {
  it('measures against the frame span the kernel uses', () => {
    // 23.976 fps: frame 2 begins at floor(48000 / 23.976) = 2002.
    expect(frameStart(1, 23.976)).toBe(0);
    expect(frameStart(2, 23.976)).toBe(2002);
    expect(distanceMs(2002, 2, 23.976)).toBe(0);
    expect(distanceMs(4003, 2, 23.976)).toBe(0);
    expect(distanceMs(4004, 2, 23.976)).toBeCloseTo(1000 / 48_000, 9);
    expect(distanceMs(2002 - 480, 2, 23.976)).toBeCloseTo(10, 9);
  });

  it('passes a run heard within its frames and fails one heard a frame late', () => {
    const fps = 24;
    const inside = Array.from({ length: 100 }, (_, i) => ({
      frame: i + 1,
      at: i * 41.7,
      heard: heard(frameStart(i + 1, fps) + 1_000),
    }));
    const good = summarise(inside, fps);
    expect(good['ok']).toBe(true);
    expect((good['distanceMs'] as Record<string, number>)['p95']).toBe(0);
    // 1000 samples into every frame: 20.83 ms from its start, 0.02 ms before its middle (24 fps: 41.67 ms a frame).
    expect((good['distanceFromStartMs'] as Record<string, number>)['p95']).toBeCloseTo(1000 / 48, 6);
    expect((good['distanceFromMiddleMs'] as Record<string, number>)['p95']).toBeLessThan(0.1);
    expect((good['offsetFromFrameStartMs'] as Record<string, number>)['p5']).toBeCloseTo(1000 / 48, 6);
    const late = inside.map((s) => ({ ...s, heard: heard(frameStart(s.frame + 1, fps) + 1_200) }));
    const bad = summarise(late, fps);
    expect(bad['ok']).toBe(false);
    expect((bad['distanceMs'] as Record<string, number>)['p95']).toBeCloseTo((1_201 * 1000) / 48_000, 6);
  });

  it('fails a run where most presented frames had no sound to measure', () => {
    const silent = Array.from({ length: 100 }, (_, i) => ({
      frame: i + 1,
      at: i,
      heard: heard(i < 10 ? 0 : null),
    }));
    expect(summarise(silent, 24)['ok']).toBe(false);
  });
});

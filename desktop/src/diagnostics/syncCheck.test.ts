// M8 C8.1b: the sync receipt's arithmetic (SI-281): a frame's scene time as the kernel's frame span, the distance
// zero inside it, and the bound at half a frame (at most 22 ms) for p95 and one frame for p99.
import { describe, expect, it } from 'vitest';
import { distanceMs, frameStart, heardAfterMs, latencies, summarise } from './syncCheck';

const heard = (mixSample: number | null, underruns = 0) => ({
  atNs: 0,
  heard: {
    open: true,
    position: 0,
    lead: 2_400,
    mixSample,
    run: true,
    underruns,
    programStart: null,
    sliceStart: null,
  },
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

describe('the start latencies', () => {
  const report = (atNs: number, position: number) => ({
    atNs,
    heard: {
      open: true,
      position,
      lead: 2_400,
      mixSample: null,
      run: false,
      underruns: 0,
      programStart: 0,
      sliceStart: null,
    },
  });

  it('times when a stream frame was heard from one report, before or after it', () => {
    // Sent at 1 s; at 1.05 s the device is 480 frames (10 ms) past the start: heard at 1.04 s, 40 ms after.
    expect(heardAfterMs(1e9, report(1.05e9, 10_480), 10_000)).toBeCloseTo(40, 9);
    // Not yet heard: 2,400 frames (50 ms) to go at 1.01 s: heard at 1.06 s.
    expect(heardAfterMs(1e9, report(1.01e9, 7_600), 10_000)).toBeCloseTo(60, 9);
    expect(heardAfterMs(1e9, { atNs: 1e9, heard: null }, 10_000)).toBeNull();
  });

  it('passes a series whose p95 is within its bound and every try heard', () => {
    const fine = Array.from({ length: 20 }, (_, i) => ({ ms: 40 + i, leadMs: 50 }));
    const whole = { p95Ms: 100 };
    expect(latencies(fine, 20, whole)['ok']).toBe(true);
    expect(latencies(fine, 21, whole)['ok']).toBe(false);
    const late = [...fine.slice(0, 18), { ms: 150, leadMs: 50 }, { ms: 160, leadMs: 50 }];
    expect(latencies(late, 20, whole)['ok']).toBe(false);
    expect(latencies([], 0, whole)['ok']).toBe(false);
  });

  it('bounds a series beyond the device lead at each request when asked', () => {
    // 60-79 ms in all, behind a 51 ms lead: 9-28 ms beyond it (p95 at the 19th of 20: 27 ms).
    const behind = Array.from({ length: 20 }, (_, i) => ({ ms: 60 + i, leadMs: 51 }));
    const r = latencies(behind, 20, { p95BeyondLeadMs: 25 });
    expect(r['ok']).toBe(false);
    expect((r['beyondLeadMs'] as { p95: number }).p95).toBeCloseTo(27, 9);
    expect(latencies(behind, 20, { p95BeyondLeadMs: 30 })['ok']).toBe(true);
    // The whole latency would fail a 50 ms bound; beyond the lead it is measured from what the app controls.
    expect(latencies(behind, 20, { p95Ms: 50 })['ok']).toBe(false);
    expect((r['leadMs'] as { p50: number }).p50).toBe(51);
  });
});

// @vitest-environment node
// The Motion tool's drag preview (design note 10 §4): the path read's answer drawn as the scene answer draws a path, and
// one read in flight with the newest position winning.
import { describe, expect, it } from 'vitest';

import type { ViewTris } from './geometry';
import { isMotionGrab, isMotionPointGrab, LatestAsk, motionPreviewTris } from './motionPreview';

const path = {
  nodeId: 'el_1',
  points: [
    [10, 10],
    [50, 20],
    [90, 10],
  ],
  motionPoints: [
    { id: 'position/k1', kind: 'key', frame: 1, at: [10, 10] },
    { id: 'position/c1', kind: 'control', frame: 6, at: [50, 20] },
    { id: 'position/k2', kind: 'key', frame: 12, at: [90, 10] },
  ],
  current: [50, 20],
};

/** The preview's triangles, which the test expects drawn. */
function drawn(answer: unknown, map: [number, number, number, number, number, number]): ViewTris {
  const t = motionPreviewTris(answer, map);
  if (!t) throw new Error('nothing drawn');
  return t;
}

/** The x range of the triangles' vertices (6 floats each, position first). */
function xRange(t: ViewTris): [number, number] {
  const d = t.data;
  let lo = Infinity;
  let hi = -Infinity;
  for (let i = 0; i < d.length; i += 6) {
    lo = Math.min(lo, d[i] ?? Infinity);
    hi = Math.max(hi, d[i] ?? -Infinity);
  }
  return [lo, hi];
}

describe('the path preview drawing', () => {
  it('draws the path, its points and the current position, mapped to view pixels', () => {
    const t = drawn({ path }, [1, 0, 0, 1, 0, 0]);
    expect(t.vertexCount).toBeGreaterThan(0);
    const [a0, a1] = xRange(t);
    const [b0, b1] = xRange(drawn({ path }, [1, 0, 0, 1, 100, 0]));
    expect(b0 - a0).toBeCloseTo(100, 6);
    expect(b1 - a1).toBeCloseTo(100, 6);
    // Two keyframes, one control point and the current position each add their own triangles to the polyline's.
    const bare = drawn({ path: { ...path, motionPoints: [], current: null } }, [1, 0, 0, 1, 0, 0]);
    expect(t.vertexCount).toBeGreaterThan(bare.vertexCount);
  });

  it('a node without a path draws nothing; a malformed answer throws (the caller draws nothing)', () => {
    expect(motionPreviewTris({ path: null }, [1, 0, 0, 1, 0, 0])).toBeNull();
    expect(() => motionPreviewTris({}, [1, 0, 0, 1, 0, 0])).toThrow(/path/);
    expect(() =>
      motionPreviewTris(
        { path: { ...path, motionPoints: [{ id: 'x', kind: 'bezier', frame: 1, at: [0, 0] }] } },
        [1, 0, 0, 1, 0, 0],
      ),
    ).toThrow(/kind/);
  });

  it('only a motion point drag is previewed; every Motion tool grab skips the element preview', () => {
    expect(isMotionPointGrab({ kind: 'motionPoint', nodeId: 'el_1', pointId: 'position/k1' })).toBe(true);
    expect(isMotionPointGrab({ kind: 'path' })).toBe(false);
    expect(isMotionGrab({ kind: 'path' })).toBe(true);
    expect(isMotionGrab({ kind: 'indicator' })).toBe(true);
    expect(isMotionGrab({ kind: 'inside' })).toBe(false);
    expect(isMotionGrab(null)).toBe(false);
  });
});

describe('one read in flight, the newest position wins', () => {
  /** A read whose answers the test releases one at a time. */
  function manual() {
    const asked: number[] = [];
    const pending: ((v: number) => void)[] = [];
    const read = (p: number) =>
      new Promise<number>((resolve) => {
        asked.push(p);
        pending.push(resolve);
      });
    const release = async () => {
      pending.shift()?.(asked[asked.length - pending.length - 1] ?? -1);
      await Promise.resolve();
      await Promise.resolve();
    };
    return { asked, read, release };
  }

  it('positions asked while a read is in flight collapse to the newest, sent when it answers', async () => {
    const m = manual();
    const got: number[] = [];
    const ask = new LatestAsk(m.read, (a: number) => got.push(a));
    ask.ask(1);
    ask.ask(2);
    ask.ask(3);
    expect(m.asked).toEqual([1]);
    await m.release();
    expect(got).toEqual([1]);
    expect(m.asked).toEqual([1, 3]);
    await m.release();
    expect(got).toEqual([1, 3]);
    expect(m.asked).toEqual([1, 3]);
  });

  it('after stop, nothing more is sent and a late answer is ignored', async () => {
    const m = manual();
    const got: number[] = [];
    const ask = new LatestAsk(m.read, (a: number) => got.push(a));
    ask.ask(1);
    ask.ask(2);
    ask.stop();
    await m.release();
    expect(got).toEqual([]);
    expect(m.asked).toEqual([1]);
    ask.ask(4);
    expect(m.asked).toEqual([1]);
  });

  it('a refused read reports and the next position is still sent', async () => {
    const failures: unknown[] = [];
    let calls = 0;
    const got: string[] = [];
    const ask = new LatestAsk(
      (p: string) => {
        calls++;
        return calls === 1 ? Promise.reject(new Error('refused')) : Promise.resolve(p);
      },
      (a: string) => got.push(a),
      (e) => failures.push(e),
    );
    ask.ask('a');
    ask.ask('b');
    await new Promise((r) => setTimeout(r, 0));
    expect(failures).toHaveLength(1);
    expect(got).toEqual(['b']);
  });
});

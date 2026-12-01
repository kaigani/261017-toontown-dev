// The sheet's edge auto-scroll (04 line 818; ruling E-82 item 3): the step at each edge, and the scroller that sends a
// sample with the new scroll each frame while a drag is held there.
import { describe, expect, it } from 'vitest';

import type { TimingSample } from '../ipc';
import { EdgeScroller } from './edgeScroll';
import { EDGE_BAND, EDGE_STEP, edgeScrollStep } from './gesture';

const VIEW = { width: 400, height: 300 };

describe('the edge step', () => {
  it('scrolls toward an edge the pointer is within the band of, faster past it, and not in the middle', () => {
    const grid = { vertical: true, panelRight: false };
    expect(edgeScrollStep({ x: 200, y: 150 }, VIEW, grid)).toEqual({ dx: 0, dy: 0 });
    expect(edgeScrollStep({ x: 200, y: VIEW.height - 1 }, VIEW, grid).dy).toBeGreaterThan(0);
    expect(edgeScrollStep({ x: 200, y: 2 }, VIEW, grid).dy).toBeLessThan(0);
    expect(edgeScrollStep({ x: VIEW.width - 2, y: 150 }, VIEW, grid).dx).toBeGreaterThan(0);
    expect(edgeScrollStep({ x: 1, y: 150 }, VIEW, grid).dx).toBeLessThan(0);
    const at = edgeScrollStep({ x: 200, y: VIEW.height }, VIEW, grid).dy;
    const past = edgeScrollStep({ x: 200, y: VIEW.height + 3 * EDGE_BAND }, VIEW, grid).dy;
    expect(at).toBe(EDGE_STEP);
    expect(past).toBe(2 * EDGE_STEP);
  });

  it('the headers scroll only across; the light-table panel right of the grid is no edge', () => {
    expect(edgeScrollStep({ x: 200, y: 1 }, VIEW, { vertical: false, panelRight: false })).toEqual({
      dx: 0,
      dy: 0,
    });
    expect(
      edgeScrollStep({ x: VIEW.width + 50, y: 150 }, VIEW, { vertical: true, panelRight: true }).dx,
    ).toBe(0);
    expect(
      edgeScrollStep({ x: VIEW.width - 2, y: 150 }, VIEW, { vertical: true, panelRight: true }).dx,
    ).toBeGreaterThan(0);
  });
});

describe('the edge scroller', () => {
  const setup = () => {
    const queued: (() => void)[] = [];
    const moves: TimingSample[] = [];
    const scrolls: { top: number; left: number }[] = [];
    const s = new EdgeScroller(
      {
        active: () => true,
        move: (m) => moves.push(m),
        setScroll: (x) => scrolls.push({ ...x }),
      },
      {
        request: (f) => queued.push(f),
        cancel: () => undefined,
      },
    );
    s.update(
      { size: VIEW, widths: [80, 80, 80, 80, 80, 80, 80], thumbnails: false, lightTableShown: false },
      {
        top: 0,
        left: 0,
      },
    );
    const frame = () => {
      const f = queued.shift();
      f?.();
    };
    return { s, moves, scrolls, frame, queued };
  };

  it('a drag held at the bottom scrolls each frame and sends a sample at the new scroll', () => {
    const { s, moves, scrolls, frame } = setup();
    s.press('xsheetGrid', { x: 100, y: 100, modifiers: [] });
    const first = s.move({ x: 100, y: VIEW.height - 1, modifiers: [] });
    expect(first).toMatchObject({ x: 100, y: VIEW.height - 1, scrollTop: 0, scrollLeft: 0 });
    frame();
    frame();
    expect(scrolls.length).toBe(2);
    expect(scrolls[1]?.top).toBeGreaterThan(scrolls[0]?.top ?? 0);
    expect(moves.map((m) => m.scrollTop)).toEqual(scrolls.map((x) => x.top));
    // The release's sample carries the scroll reached.
    expect(s.sample('xsheetGrid', 100, VIEW.height - 1, []).scrollTop).toBe(scrolls[1]?.top);
  });

  it('a press held still at an edge does not scroll, nor the headers vertically; stop ends it', () => {
    const { s, scrolls, frame, queued } = setup();
    s.press('xsheetGrid', { x: 100, y: VIEW.height - 1, modifiers: [] });
    s.move({ x: 100, y: VIEW.height - 1, modifiers: [] });
    frame();
    expect(scrolls).toHaveLength(0);
    s.press('xsheetHeaders', { x: 100, y: 5, modifiers: [] });
    s.move({ x: 100, y: 1, modifiers: [] });
    frame();
    expect(scrolls).toHaveLength(0);
    expect(s.sample('xsheetHeaders', 1, 1, []).scrollTop).toBe(0);
    s.press('xsheetGrid', { x: 100, y: 100, modifiers: [] });
    s.move({ x: 100, y: VIEW.height - 1, modifiers: [] });
    s.stop();
    queued.length = 0;
    expect(scrolls).toHaveLength(0);
  });
});

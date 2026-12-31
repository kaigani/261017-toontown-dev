// The Exposure Sheet's drawing against a recording context: what a window shows, and the CI shape of the C5.2 plan's
// section 11 (the draw follows the window, not the scene: 1,000 columns of 9,999 frames cost what 40 columns cost).
import { describe, expect, it } from 'vitest';

import type { Ctx2D } from '../timeline/draw';
import { drawFrameNumbers, drawGrid, type GridModel } from './draw';
import type { SheetColumn } from './model';

/** A recording context: every call counted, the texts kept. */
function recorder(): Ctx2D & { calls: number; texts: string[]; rects: number } {
  const r = {
    calls: 0,
    texts: [] as string[],
    rects: 0,
    fillStyle: '' as string,
    strokeStyle: '' as string,
    lineWidth: 1,
    globalAlpha: 1,
    font: '',
    textBaseline: 'alphabetic' as CanvasTextBaseline,
  };
  const count = () => {
    r.calls += 1;
  };
  return Object.assign(r, {
    fillRect: () => {
      count();
      r.rects += 1;
    },
    strokeRect: count,
    clearRect: count,
    beginPath: count,
    moveTo: count,
    lineTo: count,
    closePath: count,
    arc: count,
    fill: count,
    stroke: count,
    fillText: (t: string) => {
      count();
      r.texts.push(t);
    },
    save: count,
    restore: count,
  });
}

function column(i: number, frames: number): SheetColumn {
  // Runs of 12 frames cycling four drawings.
  const runs = [];
  for (let from = 1; from <= frames; from += 12) {
    runs.push({
      drawing: String((((from - 1) / 12) % 4) + 1),
      drawingId: `dr_${i}_${from}`,
      from,
      to: Math.min(frames, from + 11),
      continues: null,
    });
  }
  return {
    elementId: `el_${i}`,
    name: `C${i}`,
    elementType: 'drawing',
    visible: true,
    runs,
    notes: new Map([[3, 'n']]),
    clips: [],
    mouths: [],
  };
}

function model(columns: number, frames: number): GridModel {
  return {
    columns: Array.from({ length: columns }, (_, i) => column(i, frames)),
    widths: Array.from({ length: columns }, () => 80),
    display: { thumbnails: false, exposureText: false, elementNames: false, notes: true },
    cells: { elementIds: ['el_1'], from: 2, to: 4 },
    currentElementId: 'el_0',
    currentFrame: 2,
    background: '#2b2b2b',
  };
}

const view = { width: 800, height: 600, scrollTop: 0, scrollLeft: 0 };

describe('the Exposure Sheet drawing', () => {
  it('draws the labels at runs’ first frames and the hold lines below, with the frame numbers', () => {
    const ctx = recorder();
    const win = drawGrid(ctx, model(3, 48), view);
    expect(win.from).toBe(1);
    expect(win.lastColumn).toBe(2);
    // Each column: a label at frame 1 (drawing 1) and 13 (drawing 2), holds between.
    expect(ctx.texts.filter((t) => t === '1').length).toBe(3);
    expect(ctx.texts.filter((t) => t === '2').length).toBe(3);
    const numbers = recorder();
    drawFrameNumbers(numbers, model(3, 48), { width: 40, height: 600, scrollTop: 0 });
    expect(numbers.texts[0]).toBe('1');
    expect(numbers.texts.length).toBe(32);
  });

  it('marks a locked drawing’s cells with the lock indicator (04 §12.3), one mark per cell it exposes', () => {
    const plain = recorder();
    drawGrid(plain, model(3, 48), view);
    // Column 0's drawing on frames 1-12 is locked: twelve cells, one mark (one rectangle) each.
    const marked = recorder();
    drawGrid(marked, { ...model(3, 48), locked: new Set(['dr_0_1']) }, view);
    expect(marked.calls - plain.calls).toBe(12);
  });

  it('draws a sound clip as a band in its element’s colour, its file name first and a stop mark last (07 §7.1)', () => {
    const sound: SheetColumn = {
      ...column(9, 0),
      elementId: 'el_s',
      elementType: 'sound',
      runs: [],
      notes: new Map(),
      clips: [
        { clipId: 'pl_1', file: 'line1.wav', from: 2, to: 5, continues: null },
        { clipId: 'pl_2', file: 'line2.wav', from: 9, to: 12, continues: 'after' },
      ],
    };
    const base: GridModel = { ...model(0, 0), columns: [sound], widths: [80], cells: null };
    const bands: string[] = [];
    const ctx = recorder();
    const fill = ctx.fillRect.bind(ctx);
    ctx.fillRect = (...a: Parameters<typeof fill>) => {
      if (ctx.globalAlpha < 1 && typeof ctx.fillStyle === 'string') bands.push(ctx.fillStyle);
      fill(...a);
    };
    drawGrid(ctx, { ...base, markers: new Map([['el_s', '#ff8800']]) }, view);
    // Eight cells on a clip, each a band in the marker colour; one name per clip; the open clip has no stop mark.
    expect(bands).toEqual(Array.from({ length: 8 }, () => '#ff8800'));
    expect(ctx.texts.filter((t) => t.endsWith('.wav'))).toEqual(['line1.wav', 'line2.wav']);
    const plain = recorder();
    drawGrid(plain, { ...base, columns: [{ ...sound, clips: [] }] }, view);
    // Eight bands, one stop mark (rectangles) and two names (texts) more than the empty column.
    expect(ctx.rects - plain.rects).toBe(9);
    expect(ctx.calls - plain.calls).toBe(11);
  });

  it("draws a clip's waveform rotated in its cells, time running down (07 §7.1; M8 C8.1b)", () => {
    const sound: SheetColumn = {
      ...column(9, 0),
      elementId: 'el_s',
      elementType: 'sound',
      runs: [],
      notes: new Map(),
      clips: [
        { clipId: 'pl_1', file: 'line1.wav', from: 2, to: 5, continues: null },
        { clipId: 'pl_2', file: 'line2.wav', from: 9, to: 12, continues: 'after' },
      ],
    };
    const base: GridModel = { ...model(0, 0), columns: [sound], widths: [80], cells: null };
    const waves: [number, number, number, number][] = [];
    const ctx = recorder();
    const fill = ctx.fillRect.bind(ctx);
    ctx.fillRect = (...a: Parameters<typeof fill>) => {
      if (ctx.fillStyle === 'rgba(0, 0, 0, 0.55)') waves.push(a);
      fill(...a);
    };
    // pl_1's frames 2-4 (5 lacks one); pl_2 has no waveform and stays a solid band.
    const frames = [
      { frame: 2, min: -0.5, max: 0.5 },
      { frame: 3, min: 0, max: 0 },
      { frame: 4, min: -1, max: 1 },
    ];
    drawGrid(ctx, { ...base, waveforms: new Map([['pl_1', frames]]) }, view);
    // The band runs from x 2, 75 wide (middle 39.5); each span is one row high less a pixel, at its frame's row.
    expect(waves.map(([x, , w]) => [x, w])).toEqual([
      [20.75, 37.5],
      [39.5, 1],
      [2, 75],
    ]);
    const rh = (waves[1]?.[1] ?? 0) - (waves[0]?.[1] ?? 0);
    expect(rh).toBeGreaterThan(0);
    expect(waves.map(([, y, , h]) => [y, h])).toEqual([2, 3, 4].map((f) => [(f - 1) * rh, rh - 1]));
  });

  it('draws what the window shows, not the scene: 1,000 columns of 9,999 frames cost what 40 columns cost', () => {
    const small = recorder();
    drawGrid(small, model(40, 9_999), view);
    const large = recorder();
    drawGrid(large, model(1_000, 9_999), view);
    expect(large.calls).toBe(small.calls);
    // Scrolled into the middle of each scene (a margin on every side): equal work again.
    const scrolled = { ...view, scrollTop: 5_000 * 20, scrollLeft: 20 * 80 - 400 };
    const smallMiddle = recorder();
    drawGrid(smallMiddle, model(40, 9_999), scrolled);
    const middle = recorder();
    drawGrid(middle, model(1_000, 9_999), { ...scrolled, scrollLeft: 500 * 80 - 400 });
    expect(middle.calls).toBe(smallMiddle.calls);
    expect(middle.texts.length).toBeGreaterThan(0);
  });
});

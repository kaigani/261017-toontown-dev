// The Timeline drawing (reviews/M5-design-timeline-view.md section 2): rows and frames in view only, counted on a
// recording 2-D context; the CI shape of the plan's section 6.2 (the 1,000-row scene costs at most three times the
// 10-row scene).
import { describe, expect, it } from 'vitest';

import {
  drawRuler,
  drawTracks,
  frameWindow,
  labelledFrames,
  rowsInView,
  type Ctx2D,
  type TracksModel,
} from './draw';
import type { RowBlock, RowKeyframe, TimelineRow } from './model';

/** A recording context: counts calls by name and keeps every rectangle drawn. */
function recorder() {
  const calls = new Map<string, number>();
  const rects: [number, number, number, number][] = [];
  const count = (name: string) => calls.set(name, (calls.get(name) ?? 0) + 1);
  const ctx: Ctx2D = {
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    globalAlpha: 1,
    font: '',
    textBaseline: 'top',
    fillRect: (x, y, w, h) => {
      count('fillRect');
      rects.push([x, y, w, h]);
    },
    strokeRect: () => count('strokeRect'),
    clearRect: () => count('clearRect'),
    beginPath: () => count('beginPath'),
    moveTo: () => count('moveTo'),
    lineTo: () => count('lineTo'),
    closePath: () => count('closePath'),
    arc: () => count('arc'),
    fill: () => count('fill'),
    stroke: () => count('stroke'),
    fillText: () => count('fillText'),
    save: () => count('save'),
    restore: () => count('restore'),
  };
  const total = () => Array.from(calls.values()).reduce((a, b) => a + b, 0);
  return { ctx, calls, rects, total };
}

/** A scene of `n` rows: every other row a peg keyed every 4 frames over 9,999 frames, the rest drawings. */
function scene(n: number): TracksModel {
  const rows: TimelineRow[] = [];
  const runs = new Map();
  for (let i = 0; i < n; i++) {
    const peg = i % 2 === 0;
    const keyframes: RowKeyframe[] = peg
      ? Array.from({ length: 2500 }, (_, k) => ({
          frame: 1 + 4 * k,
          channels: ['position'],
          segmentAfter: 'interpolated',
        }))
      : [];
    rows.push({
      elementId: `e${String(i)}`,
      name: `Row ${String(i)}`,
      type: peg ? 'peg' : 'drawing',
      depth: 0,
      parentId: null,
      collapsed: false,
      visibleInScene: true,
      hiddenByParent: false,
      locked: false,
      bar: peg ? { start: 1, end: 9999, loops: 1 } : { start: 1, end: 9999, loops: 1 },
      keyframes,
      childKeyframeFrames: [],
    });
    if (!peg) runs.set(`e${String(i)}`, [{ drawing: '1', drawingId: 'd1', from: 1, to: 9999 }]);
  }
  return {
    rows,
    runs,
    display: new Map(),
    selectedRows: new Set(['e0']),
    cells: { elementIds: ['e1'], from: 3, to: 6 },
    currentElementId: 'e0',
    currentFrame: 5,
    background: '#303030FF',
  };
}

const geometry = { view: { zoomLevel: 6, firstFrame: 1 }, width: 960, height: 220, scrollTop: 0 };

describe('the Timeline drawing', () => {
  it('draws only the rows and frames in view', () => {
    expect(frameWindow(geometry)).toEqual({ first: 1, last: 61 });
    expect(rowsInView(geometry, 1000)).toEqual({ first: 0, last: 9 });
    const r = recorder();
    drawTracks(r.ctx, scene(1000), geometry);
    for (const [x, y, w, h] of r.rects) {
      expect(x + w, 'nothing right of the view').toBeLessThanOrEqual(geometry.width + 16);
      expect(y, 'nothing below the view').toBeLessThanOrEqual(geometry.height);
      expect(y + h, 'nothing above the view').toBeGreaterThanOrEqual(0);
    }
  });

  it('costs at most three times as much for 1,000 rows as for 10 (the CI shape of section 6.2)', () => {
    const small = recorder();
    drawTracks(small.ctx, scene(10), geometry);
    const large = recorder();
    drawTracks(large.ctx, scene(1000), geometry);
    expect(large.total()).toBeLessThanOrEqual(3 * small.total());
    // Scrolled to the middle of 1,000 rows and 9,999 frames: the same order of work.
    const middle = recorder();
    drawTracks(middle.ctx, scene(1000), {
      ...geometry,
      view: { zoomLevel: 6, firstFrame: 5000 },
      scrollTop: 22 * 500,
    });
    expect(middle.total()).toBeLessThanOrEqual(3 * small.total());
  });

  it("an effect's keyframe is a cross, not a peg's circle (M7 design note 5 §4)", () => {
    const draw = (type: string, keyframes: RowKeyframe[]) => {
      const r = recorder();
      const m = scene(2);
      const rows = m.rows.map((x, i) => (i === 0 ? { ...x, type, keyframes } : x));
      drawTracks(r.ctx, { ...m, rows }, geometry);
      return { arcs: r.calls.get('arc') ?? 0, rects: r.calls.get('fillRect') ?? 0 };
    };
    const key: RowKeyframe = { frame: 5, channels: [], segmentAfter: 'constant' };
    expect(draw('blur', [key])).toEqual({ arcs: 0, rects: draw('blur', []).rects + 2 });
    expect(draw('peg', [{ ...key, channels: ['position'] }]).arcs).toBe(1);
  });

  it('draws a line where each particle block but the first begins, and an icon where a block has the room', () => {
    const draw = (blocks: RowBlock[], keys: number[] = [], zoomLevel = 6) => {
      const r = recorder();
      const m = scene(2);
      const icons: [string, number][] = [];
      const keyframes = keys.map((frame): RowKeyframe => ({ frame, channels: [], segmentAfter: 'constant' }));
      const rows = m.rows.map((x, i) =>
        i === 0
          ? { ...x, type: 'particleNature', bar: { start: 1, end: 40, loops: 1 }, keyframes, blocks }
          : x,
      );
      const icon = (type: string, x: number, y: number, size: number) => {
        icons.push([type, x]);
        expect([y, size]).toEqual([(22 - 12) / 2, 12]);
      };
      drawTracks(r.ctx, { ...m, rows, icon }, { ...geometry, view: { zoomLevel, firstFrame: 1 } });
      const lines = r.rects.filter(([, y, w, h]) => w === 1 && y === 3 && h === 16).map(([x]) => x);
      return { lines, icons };
    };
    const block = (start: number, end: number, type = 'snow'): RowBlock => ({
      blockId: `b${String(start)}`,
      start,
      end,
      type,
    });
    // 16 px a frame: the second and third begin at frames 11 and 12; one frame has no room for an icon.
    const three = [block(1, 10), block(11, 11, 'rain'), block(12, 40, 'a type of later')];
    expect(draw(three)).toEqual({
      lines: [160, 176],
      icons: [
        ['snow', 3],
        ['a type of later', 179],
      ],
    });
    // A keyframe on a block's first frame (its symbol 3 to 13) moves the icon past it, never over it.
    expect(draw(three, [1, 12]).icons).toEqual([
      ['snow', 15],
      ['a type of later', 191],
    ]);
    // 24 px is the least a block needs: at 2 px a frame, ten frames have 20 px.
    expect(draw([block(1, 10), block(11, 40)], [], 2).icons.map(([, x]) => x)).toHaveLength(1);
    // Another row has none.
    expect(draw([])).toEqual({ lines: [], icons: [] });
  });

  it('draws a keyframe glyph per channel, the selection and the playhead', () => {
    const r = recorder();
    const m = scene(2);
    drawTracks(r.ctx, m, geometry);
    // Peg e0: keys at 1, 5, ..., 61 in view (16), one circle each.
    expect(r.calls.get('arc')).toBe(16);
    // The current row's outline.
    expect(r.calls.get('strokeRect')).toBe(1);
  });

  it('labels the ruler at a step that fits the zoom and marks a free range', () => {
    expect(labelledFrames({ zoomLevel: 9, firstFrame: 1 }, 480).slice(0, 3)).toEqual([1, 2, 3]);
    expect(labelledFrames({ zoomLevel: 6, firstFrame: 1 }, 960).slice(0, 3)).toEqual([1, 5, 10]);
    expect(labelledFrames({ zoomLevel: 0, firstFrame: 1 }, 960).slice(0, 3)).toEqual([1, 50, 100]);
    const auto = recorder();
    drawRuler(
      auto.ctx,
      { currentFrame: 5, sceneLength: 48, range: { mode: 'auto', start: 1, end: 48 }, labels: new Map() },
      { zoomLevel: 6, firstFrame: 1 },
      960,
    );
    const free = recorder();
    drawRuler(
      free.ctx,
      { currentFrame: 5, sceneLength: 48, range: { mode: 'free', start: 4, end: 20 }, labels: new Map() },
      { zoomLevel: 6, firstFrame: 1 },
      960,
    );
    expect(auto.calls.get('fill') ?? 0).toBe(0);
    expect(free.calls.get('fill')).toBe(2);
  });
});

// M8 C8.1b (07 §6.1): a sound clip's waveform over its bar, each frame from its lowest to its highest sample.
describe("a sound clip's waveform", () => {
  const sound = (): TracksModel => {
    const m = scene(1);
    const first = m.rows[0];
    if (!first) throw new Error('no row');
    const row: TimelineRow = {
      ...first,
      type: 'sound',
      bar: null,
      keyframes: [],
      clips: [{ clipId: 'pl_1', file: 'a.wav', from: 3, to: 6 }],
    };
    return { ...m, rows: [row], selectedRows: new Set(), cells: null };
  };
  const frames = [
    { frame: 3, min: -1, max: 1 },
    { frame: 4, min: 0, max: 0 },
    { frame: 5, min: -0.5, max: 0.25 },
    { frame: 6, min: -0.1, max: 0.1 },
  ];

  it('draws one span a frame inside the bar, full scale its whole height; none without a waveform', () => {
    const plain = recorder();
    drawTracks(plain.ctx, sound(), geometry);
    const waved = recorder();
    drawTracks(waved.ctx, { ...sound(), waveforms: new Map([['pl_1', frames]]) }, geometry);
    const extra = waved.rects.filter((r) => !plain.rects.some((p) => p.join() === r.join()));
    expect(extra).toHaveLength(4);
    // The bar's own rectangle: the clip's first fill (from frame 3's left edge, 3 pixels below the row's top).
    const [x0, , w0] = extra[0] ?? [NaN, 0, 0];
    const bar = plain.rects.find((r) => r[0] === x0 && r[2] > w0);
    if (!bar) throw new Error('no bar under the waveform');
    const [, top, , height] = bar;
    for (const [, y, , h] of extra) {
      expect(y).toBeGreaterThanOrEqual(top);
      expect(y + h).toBeLessThanOrEqual(top + height);
    }
    expect([extra[0]?.[1], extra[0]?.[3]]).toEqual([top, height]);
    // Silence: a one-pixel line at the middle.
    expect([extra[1]?.[1], extra[1]?.[3]]).toEqual([top + height / 2, 1]);
  });
});

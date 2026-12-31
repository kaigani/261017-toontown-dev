// The sound element editor's waveforms (07 §9.2, §9.3; M8 C8.1b): each placement's mix over its bar in the element
// panel, and the source's waveform in seconds in the current-sound panel, its trimmed head and tail lighter than the
// kept part.
import { describe, expect, it } from 'vitest';

import type { Ctx2D } from '../timeline/draw';
import { drawElement, drawSource } from './draw';
import { ELEMENT, SOURCE_HEIGHT } from './gesture';
import type { EditorPlacement } from './model';

type Rect = [number, number, number, number, string];

function recorder(): { ctx: Ctx2D; rects: Rect[] } {
  const rects: Rect[] = [];
  const noop = () => undefined;
  const ctx = {
    fillStyle: '' as string,
    strokeStyle: '' as string,
    lineWidth: 1,
    globalAlpha: 1,
    font: '',
    textBaseline: 'alphabetic' as CanvasTextBaseline,
    fillRect(x: number, y: number, w: number, h: number) {
      rects.push([x, y, w, h, ctx.fillStyle]);
    },
    strokeRect: noop,
    clearRect: noop,
    beginPath: noop,
    moveTo: noop,
    lineTo: noop,
    closePath: noop,
    arc: noop,
    fill: noop,
    stroke: noop,
    fillText: noop,
    save: noop,
    restore: noop,
  };
  return { ctx, rects };
}

const WAVE = 'rgba(0, 0, 0, 0.55)';
const TRIMMED = 'rgba(0, 0, 0, 0.3)';

const placement: EditorPlacement = {
  id: 'pl_1',
  file: 'line1.wav',
  assetId: 'as_1',
  startFrame: 1,
  stopFrame: 4,
  naturalEndFrame: 48,
  inPoint: 0.5,
  outPoint: 1,
  loops: 1,
  volume: 0,
  envelope: [],
  hasLipSync: false,
  missing: false,
};

describe("the sound element editor's waveforms", () => {
  it("draws each placement's frames over its bar, inside it, at 16 pixels a frame (zoom 50)", () => {
    const { ctx, rects } = recorder();
    const frames = [
      { frame: 1, min: -1, max: 1 },
      { frame: 2, min: 0, max: 0 },
      { frame: 3, min: -0.5, max: 0.5 },
      { frame: 4, min: -0.25, max: 0.25 },
    ];
    drawElement(
      ctx,
      {
        placements: [placement],
        selectedId: null,
        currentFrame: 1,
        ghost: null,
        waveforms: new Map([['pl_1', frames]]),
      },
      { zoom: 50, scroll: 0 },
      400,
      100,
    );
    const waves = rects.filter((r) => r[4] === WAVE);
    const mid = ELEMENT.barTop + ELEMENT.barHeight / 2;
    expect(waves).toEqual([
      [0, ELEMENT.barTop, 15, ELEMENT.barHeight, WAVE],
      [16, mid, 15, 1, WAVE],
      [32, mid - ELEMENT.barHeight / 4, 15, ELEMENT.barHeight / 2, WAVE],
      [48, mid - ELEMENT.barHeight / 8, 15, ELEMENT.barHeight / 4, WAVE],
    ]);
    const none = recorder();
    drawElement(
      none.ctx,
      { placements: [placement], selectedId: null, currentFrame: 1, ghost: null },
      { zoom: 50, scroll: 0 },
      400,
      100,
    );
    expect(none.rects.filter((r) => r[4] === WAVE)).toEqual([]);
  });

  it('draws the source in seconds, the kept part darker than the trimmed head and tail', () => {
    const { ctx, rects } = recorder();
    // Eight quarter-second buckets (2 s) at 160 pixels a second: 40 pixels each; kept 0.5-1.0 s = buckets 3 and 4.
    const frames = Array.from({ length: 8 }, (_, i) => ({ frame: i + 1, min: -0.5, max: 0.5 }));
    drawSource(
      ctx,
      {
        placement,
        ghost: null,
        duration: 2,
        wave: { duration: 2, format: { channels: 1, bitDepth: 16, sampleRate: 48000 }, bucket: 0.25, frames },
      },
      { zoom: 50, scroll: 0, height: SOURCE_HEIGHT },
      400,
    );
    const spans = rects.filter((r) => r[4] === WAVE || r[4] === TRIMMED).map((r) => [r[0], r[2], r[4]]);
    expect(spans).toEqual([
      [0, 39, TRIMMED],
      [40, 39, TRIMMED],
      [80, 39, WAVE],
      [120, 39, WAVE],
      [160, 39, TRIMMED],
      [200, 39, TRIMMED],
      [240, 39, TRIMMED],
      [280, 39, TRIMMED],
    ]);
    const none = recorder();
    drawSource(
      none.ctx,
      { placement, ghost: null, duration: 2 },
      { zoom: 50, scroll: 0, height: SOURCE_HEIGHT },
      400,
    );
    expect(none.rects.filter((r) => r[4] === WAVE || r[4] === TRIMMED)).toEqual([]);
  });
});

// The Exposure Sheet's gesture previews (M5 C5.2b): what the grid draws between a press and the drawn release, from the
// kernel's target and the travel measured frames down and columns across.
import { describe, expect, it } from 'vitest';

import type { TimingLayout } from '../ipc';
import type { Preview, Target } from '../timeline/gesture';
import { previewOf, sheetTravel } from './gesture';

const LAYOUT_AT: TimingLayout = {
  surface: 'xsheetGrid',
  zoomLevel: 0,
  firstFrame: 1,
  scrollTop: 0,
  scrollLeft: 0,
  platform: 'windows',
};
const VIEW = { thumbnails: false, widths: [80, 80, 80] };

function preview(target: Target, press: [number, number], last: [number, number], dragged = true): Preview {
  return {
    target,
    layout: LAYOUT_AT,
    press: { x: press[0], y: press[1], modifiers: [] },
    last: { x: last[0], y: last[1], modifiers: [] },
    frames: 0,
    rows: 0,
    dragged,
  };
}

describe('the sheet gesture previews', () => {
  it('a click previews nothing', () => {
    const t = { kind: 'sheetCell', column: 0, element: 'el_a', frame: 1, selected: false };
    expect(previewOf(preview(t, [10, 5], [11, 6], false), VIEW)).toBeNull();
  });

  it('a drag from a cell outside the selection previews the rectangle it selects, either way round', () => {
    const t = { kind: 'sheetCell', column: 1, element: 'el_b', frame: 3, selected: false };
    // From column 1, frame 3 to column 2, frame 6 (y 100..119 is frame 6 at 20 px a row).
    expect(previewOf(preview(t, [90, 45], [170, 110]), VIEW)).toEqual({
      kind: 'select',
      first: 1,
      last: 2,
      from: 3,
      to: 6,
    });
    // Up and to the left, past the first column: clamped to column 0.
    expect(previewOf(preview(t, [90, 45], [-30, 5]), VIEW)).toEqual({
      kind: 'select',
      first: 0,
      last: 1,
      from: 1,
      to: 3,
    });
    // Past the last column: clamped to column 2.
    expect(previewOf(preview(t, [90, 45], [900, 45]), VIEW)).toMatchObject({ first: 1, last: 2 });
  });

  it('dragging the selected cells previews where they land', () => {
    const t = { kind: 'sheetCell', column: 0, element: 'el_a', frame: 2, selected: true };
    expect(previewOf(preview(t, [10, 25], [170, 85]), VIEW)).toEqual({ kind: 'move', frames: 3, columns: 2 });
  });

  it("an exposure's bottom edge previews the run's new last frame, never above frame 1", () => {
    const t = { kind: 'exposureEdge', column: 2, element: 'el_c', frame: 4 };
    expect(previewOf(preview(t, [170, 78], [170, 138]), VIEW)).toEqual({ kind: 'edge', column: 2, frame: 7 });
    expect(previewOf(preview(t, [170, 78], [170, -500]), VIEW)).toEqual({
      kind: 'edge',
      column: 2,
      frame: 1,
    });
  });

  it('a header drag previews the column it lands before', () => {
    const t = { kind: 'header', column: 0, element: 'el_a' };
    expect(previewOf(preview(t, [10, 5], [130, 5]), VIEW)).toEqual({ kind: 'drop', index: 2 });
    expect(previewOf(preview(t, [10, 5], [500, 5]), VIEW)).toEqual({ kind: 'drop', index: 3 });
  });

  it('the travel follows the scroll and the row height with thumbnails', () => {
    const layout = { ...LAYOUT_AT, scrollTop: 52, scrollLeft: 80 };
    const a = { x: 0, y: 0, modifiers: [] };
    const b = { x: 80, y: 104, modifiers: [] };
    // With thumbnails (52 px rows): frame 2 to frame 4; columns 1 to 2.
    expect(sheetTravel({ thumbnails: true, widths: VIEW.widths }, layout, a, b)).toEqual({
      frames: 2,
      rows: 1,
    });
  });
});

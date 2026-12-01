// The Exposure Sheet's preview arithmetic (M5 C5.2b; reviews/M5-design-xsheet-view.md section 3): the frame under y,
// the column under x, a header drag's drop index, the window of rows and columns in view. The kernel's timing-gesture
// interpreter decides what a gesture does (crates/executor/src/xsheet_gesture.rs); this file only lets the window draw
// and preview. Both read the same layout (`xsheet-layout.json`, a byte copy of the kernel's, kept equal by a test) and
// check the same case table (`xsheet-geometry-cases.json`), so they cannot drift.
import layoutJson from './xsheet-layout.json';

export interface XsheetLayout {
  readonly rowHeight: number;
  readonly rowHeightThumbnails: number;
  readonly columnWidth: number;
  readonly exposureEdge: number;
}

export const LAYOUT: XsheetLayout = layoutJson;

/** The height of one frame's row in force (04 §12.3: taller with thumbnails). */
export function rowHeight(thumbnails: boolean): number {
  return Math.max(1, thumbnails ? LAYOUT.rowHeightThumbnails : LAYOUT.rowHeight);
}

/** The frame under `y` (from the top of frame 1, scrolled by `scrollTop`); frame 1 above the first row. */
export function frameAt(thumbnails: boolean, scrollTop: number, y: number): number {
  const r = Math.floor((y + scrollTop) / rowHeight(thumbnails));
  return Number.isFinite(r) ? Math.max(1, r + 1) : 1;
}

/** One shown column's left edge and width (unscrolled). */
export interface ColumnBox {
  readonly x: number;
  readonly width: number;
}

/** The shown columns' boxes, left to right, from their widths (each at least one pixel). */
export function columnBoxes(widths: readonly number[]): ColumnBox[] {
  let x = 0;
  return widths.map((w) => {
    const width = Math.max(1, w);
    const box = { x, width };
    x += width;
    return box;
  });
}

/** The column under `x` (scrolled by `scrollLeft`), `null` right of the last or left of the first. */
export function columnAt(widths: readonly number[], scrollLeft: number, x: number): number | null {
  const at = x + scrollLeft;
  const i = columnBoxes(widths).findIndex((c) => at >= c.x && at < c.x + c.width);
  return i < 0 ? null : i;
}

/** The column a header dropped at `x` lands before (`widths.length`: after the last). */
export function dropIndex(widths: readonly number[], scrollLeft: number, x: number): number {
  const at = x + scrollLeft;
  const i = columnBoxes(widths).findIndex((c) => at < c.x + c.width / 2);
  return i < 0 ? widths.length : i;
}

/** The rows and columns in view, with `margin` of each beyond the edges (the sheet is virtualised both ways). */
export interface SheetWindow {
  /** First and last frame drawn. */
  readonly from: number;
  readonly to: number;
  /** First and last column index drawn (`to < from`: none). */
  readonly firstColumn: number;
  readonly lastColumn: number;
}

export function sheetWindow(
  view: {
    readonly width: number;
    readonly height: number;
    readonly scrollTop: number;
    readonly scrollLeft: number;
  },
  widths: readonly number[],
  thumbnails: boolean,
  margin: number,
): SheetWindow {
  const from = Math.max(1, frameAt(thumbnails, view.scrollTop, 0) - margin);
  const to = Math.min(100_000, frameAt(thumbnails, view.scrollTop, Math.max(0, view.height - 1)) + margin);
  const boxes = columnBoxes(widths);
  const left = view.scrollLeft;
  const right = view.scrollLeft + Math.max(0, view.width);
  let first = boxes.findIndex((c) => c.x + c.width > left);
  if (first < 0) first = boxes.length;
  let last = first - 1;
  while (last + 1 < boxes.length && (boxes[last + 1]?.x ?? Infinity) < right) last += 1;
  return {
    from,
    to,
    firstColumn: Math.max(0, first - margin),
    lastColumn: Math.min(boxes.length - 1, last + margin),
  };
}

// The Exposure Sheet's drawing (M5 C5.2b; reviews/M5-design-xsheet-view.md section 2): pure functions of a model and a
// geometry that draw only the cells in view (virtualised in both directions), so a Vitest recording context can count
// their operations: the CI shape of the C5.2 plan's section 11 (a 1,000-column, 9,999-frame scene costs what its window
// costs, not more).
import type { Ctx2D } from '../timeline/draw';
import { columnBoxes, rowHeight, sheetWindow, type ColumnBox, type SheetWindow } from './geometry';
import type { SheetPreview } from './gesture';
import { cellText, type SheetColumn } from './model';

/** What the grid shows. */
export interface GridModel {
  /** The columns the sheet shows, in Exposure Sheet order (the read's columns with `visible`). */
  readonly columns: readonly SheetColumn[];
  /** Their widths in pixels (`xsheet.columnWidth.set`, else the layout's). */
  readonly widths: readonly number[];
  readonly display: {
    readonly thumbnails: boolean;
    readonly exposureText: boolean;
    readonly elementNames: boolean;
    readonly notes: boolean;
  };
  readonly cells: {
    readonly elementIds: readonly string[];
    readonly from: number;
    readonly to: number;
  } | null;
  readonly currentElementId: string | null;
  readonly currentFrame: number;
  readonly background: string;
  /** A gesture in progress (until its release is drawn, D-53). */
  readonly preview?: SheetPreview | null;
}

/** Where the grid is drawn. */
export interface GridGeometry {
  readonly width: number;
  readonly height: number;
  readonly scrollTop: number;
  readonly scrollLeft: number;
}

/** Theme-neutral greys (the only colours not read from the kernel). */
const GREY = {
  grid: 'rgba(128, 128, 128, 0.25)',
  text: '#e6e6e6',
  hold: 'rgba(230, 230, 230, 0.6)',
  selection: 'rgba(80, 140, 255, 0.35)',
  current: 'rgba(80, 140, 255, 0.95)',
  currentRow: 'rgba(220, 60, 60, 0.18)',
  note: 'rgba(255, 200, 60, 0.95)',
  preview: 'rgba(255, 255, 255, 0.9)',
};

/** The left edge (scrolled) of the column before which a header drop lands. */
function dropX(boxes: readonly ColumnBox[], index: number, scrollLeft: number): number {
  const b = boxes[index];
  if (b) return b.x - scrollLeft;
  const end = boxes[boxes.length - 1];
  return (end ? end.x + end.width : 0) - scrollLeft;
}

/** The gesture preview over the grid: one rectangle or line, whatever the scene's size. */
function drawPreview(
  ctx: Ctx2D,
  m: GridModel,
  g: GridGeometry,
  boxes: readonly ColumnBox[],
  rh: number,
): void {
  const p = m.preview;
  if (!p) return;
  const top = (f: number) => (f - 1) * rh - g.scrollTop;
  const span = (first: number, last: number) => {
    const a = boxes[Math.max(0, first)];
    const b = boxes[Math.min(boxes.length - 1, last)];
    return a && b ? { left: a.x - g.scrollLeft, width: b.x + b.width - a.x } : null;
  };
  ctx.strokeStyle = GREY.preview;
  ctx.lineWidth = 1;
  if (p.kind === 'select') {
    const s = span(p.first, p.last);
    if (!s) return;
    ctx.fillStyle = GREY.selection;
    ctx.fillRect(s.left, top(p.from), s.width - 1, (p.to - p.from + 1) * rh);
  } else if (p.kind === 'move') {
    const sel = m.cells;
    if (!sel) return;
    const at = m.columns.flatMap((c, i) => (sel.elementIds.includes(c.elementId) ? [i] : []));
    const first = at[0];
    const last = at[at.length - 1];
    if (first === undefined || last === undefined) return;
    const s = span(first + p.columns, last + p.columns);
    if (!s) return;
    ctx.strokeRect(
      s.left + 0.5,
      top(sel.from + p.frames) + 0.5,
      s.width - 2,
      (sel.to - sel.from + 1) * rh - 1,
    );
  } else if (p.kind === 'edge') {
    const s = span(p.column, p.column);
    if (!s) return;
    ctx.fillStyle = GREY.preview;
    ctx.fillRect(s.left, top(p.frame) + rh - 2, s.width - 1, 2);
  } else {
    ctx.fillStyle = GREY.preview;
    ctx.fillRect(dropX(boxes, p.index, g.scrollLeft) - 1, 0, 2, g.height);
  }
}

/** The cells drawn for a model and a geometry: the window in view with a margin of two rows and one column. */
export function gridWindow(m: GridModel, g: GridGeometry): SheetWindow {
  return sheetWindow(g, m.widths, m.display.thumbnails, 2);
}

/**
 * Draws the grid: background, the cells in view (label at a run's first frame, a hold line or the repeated name below
 * it, blank cells empty), note markers, the current frame's row, the cell selection and the current cell's focus
 * rectangle. Nothing outside the window is drawn.
 */
export function drawGrid(ctx: Ctx2D, m: GridModel, g: GridGeometry): SheetWindow {
  const rh = rowHeight(m.display.thumbnails);
  const boxes = columnBoxes(m.widths);
  const win = gridWindow(m, g);
  ctx.clearRect(0, 0, g.width, g.height);
  ctx.fillStyle = m.background;
  ctx.fillRect(0, 0, g.width, g.height);
  const top = (f: number) => (f - 1) * rh - g.scrollTop;
  // The current frame's row.
  if (m.currentFrame >= win.from && m.currentFrame <= win.to) {
    ctx.fillStyle = GREY.currentRow;
    ctx.fillRect(0, top(m.currentFrame), g.width, rh);
  }
  ctx.font = '12px sans-serif';
  ctx.textBaseline = 'middle';
  for (let c = win.firstColumn; c <= win.lastColumn; c++) {
    const col = m.columns[c];
    const box = boxes[c];
    if (!col || !box) continue;
    const left = box.x - g.scrollLeft;
    // The column's right edge.
    ctx.fillStyle = GREY.grid;
    ctx.fillRect(left + box.width - 1, 0, 1, g.height);
    const sel = m.cells?.elementIds.includes(col.elementId) ? m.cells : null;
    for (let f = win.from; f <= win.to; f++) {
      const y = top(f);
      if (sel && f >= sel.from && f <= sel.to) {
        ctx.fillStyle = GREY.selection;
        ctx.fillRect(left, y, box.width - 1, rh);
      }
      const t = cellText(col, f, m.display);
      if (t.kind === 'label') {
        ctx.fillStyle = GREY.text;
        ctx.fillText(t.text, left + 4, y + rh / 2);
      } else if (t.kind === 'hold') {
        // A held cell: a vertical line down its middle (04 §12.3).
        ctx.fillStyle = GREY.hold;
        ctx.fillRect(left + box.width / 2 - 0.5, y, 1, rh);
      }
      if (m.display.notes && col.notes.has(f)) {
        ctx.fillStyle = GREY.note;
        ctx.fillRect(left + box.width - 6, y + 1, 4, 4);
      }
      // The row's lower edge.
      ctx.fillStyle = GREY.grid;
      ctx.fillRect(left, y + rh - 1, box.width - 1, 1);
    }
    if (m.currentElementId === col.elementId && m.currentFrame >= win.from && m.currentFrame <= win.to) {
      ctx.strokeStyle = GREY.current;
      ctx.lineWidth = 1;
      ctx.strokeRect(left + 0.5, top(m.currentFrame) + 0.5, box.width - 2, rh - 1);
    }
  }
  drawPreview(ctx, m, g, boxes, rh);
  return win;
}

/** Draws the column headers in view: each column's name and its right edge (the border a drag resizes). */
export function drawHeaders(
  ctx: Ctx2D,
  m: GridModel,
  g: { readonly width: number; readonly height: number; readonly scrollLeft: number },
): void {
  const boxes = columnBoxes(m.widths);
  const win = sheetWindow(
    { width: g.width, height: 1, scrollTop: 0, scrollLeft: g.scrollLeft },
    m.widths,
    false,
    1,
  );
  ctx.clearRect(0, 0, g.width, g.height);
  ctx.fillStyle = m.background;
  ctx.fillRect(0, 0, g.width, g.height);
  ctx.font = '12px sans-serif';
  ctx.textBaseline = 'middle';
  for (let c = win.firstColumn; c <= win.lastColumn; c++) {
    const col = m.columns[c];
    const box = boxes[c];
    if (!col || !box) continue;
    const left = box.x - g.scrollLeft;
    if (m.currentElementId === col.elementId) {
      ctx.fillStyle = GREY.selection;
      ctx.fillRect(left, 0, box.width - 1, g.height);
    }
    ctx.fillStyle = GREY.text;
    ctx.fillText(col.name, left + 4, g.height / 2);
    ctx.fillStyle = GREY.grid;
    ctx.fillRect(left + box.width - 1, 0, 1, g.height);
  }
  // A header drag: where the column lands.
  if (m.preview?.kind === 'drop') {
    ctx.fillStyle = GREY.preview;
    ctx.fillRect(dropX(boxes, m.preview.index, g.scrollLeft) - 1, 0, 2, g.height);
  }
}

/** Draws the frame-number column for the rows in view (the current frame highlighted). */
export function drawFrameNumbers(
  ctx: Ctx2D,
  m: Pick<GridModel, 'display' | 'currentFrame' | 'background'>,
  g: { readonly width: number; readonly height: number; readonly scrollTop: number },
): void {
  const rh = rowHeight(m.display.thumbnails);
  const win = sheetWindow(
    { width: 0, height: g.height, scrollTop: g.scrollTop, scrollLeft: 0 },
    [],
    m.display.thumbnails,
    2,
  );
  ctx.clearRect(0, 0, g.width, g.height);
  ctx.fillStyle = m.background;
  ctx.fillRect(0, 0, g.width, g.height);
  ctx.font = '11px sans-serif';
  ctx.textBaseline = 'middle';
  for (let f = win.from; f <= win.to; f++) {
    const y = (f - 1) * rh - g.scrollTop;
    ctx.fillStyle = f === m.currentFrame ? GREY.current : GREY.hold;
    ctx.fillText(String(f), 4, y + rh / 2);
  }
}

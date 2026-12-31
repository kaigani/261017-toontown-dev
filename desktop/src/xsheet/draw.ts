// The Exposure Sheet's drawing (M5 C5.2b; reviews/M5-design-xsheet-view.md section 2): pure functions of a model and a
// geometry that draw only the cells in view (virtualised in both directions), so a Vitest recording context can count
// their operations: the CI shape of the C5.2 plan's section 11 (a 1,000-column, 9,999-frame scene costs what its window
// costs, not more).
import { drawWaveAcross, frameAt, type Waveforms } from '../sound/waveforms';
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
  /** With thumbnails on: the decoded thumbnail of each drawing the window exposes (E-56), by drawing id. */
  readonly thumbs?: ReadonlyMap<string, CanvasImageSource>;
  /** The locked drawings (04 §12.3: a lock indicator in their cells), by drawing id. */
  readonly locked?: ReadonlySet<string>;
  /** A gesture in progress (until its release is drawn, D-53). */
  readonly preview?: SheetPreview | null;
  /** The elements' marker colours (the headers' facts), by element id: a sound clip's band is drawn in its element's. */
  readonly markers?: ReadonlyMap<string, string>;
  /** The sound clips' waveforms (M8 C8.1b, `sound.waveform.get`), by clip id: a clip without one is a solid band. */
  readonly waveforms?: Waveforms;
}

/** A context that can draw images (a canvas's; the recording context of the tests may leave it out). */
type SheetCtx = Ctx2D & {
  drawImage?: (img: CanvasImageSource, x: number, y: number, w: number, h: number) => void;
};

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
  lock: 'rgba(230, 120, 120, 0.95)',
  preview: 'rgba(255, 255, 255, 0.9)',
  sound: 'rgba(120, 190, 150, 1)',
  wave: 'rgba(0, 0, 0, 0.55)',
};

/** A sound clip's band opacity over its element's marker colour. */
const BAND_ALPHA = 0.45;

/**
 * A sound column's cell on a clip (07 §7.1; M8 design note 5 section 4): a band in the element's colour, the file name
 * in the clip's first cell and a stop mark under its last; with its waveform read (M8 C8.1b), the frame's span of the
 * waveform rotated so time runs down (07 §7.1), under the name.
 */
function drawClipCell(
  ctx: Ctx2D,
  col: SheetColumn,
  f: number,
  at: { readonly left: number; readonly y: number; readonly width: number; readonly rh: number },
  colour: string,
  waveforms: Waveforms | undefined,
): void {
  const c = col.clips.find((x) => f >= x.from && f <= x.to);
  if (!c) return;
  ctx.globalAlpha = BAND_ALPHA;
  ctx.fillStyle = colour;
  ctx.fillRect(at.left + 2, at.y, at.width - 5, at.rh);
  ctx.globalAlpha = 1;
  const frames = waveforms?.get(c.clipId);
  const w = frames ? frameAt(frames, f) : null;
  if (w) drawWaveAcross(ctx, w, at.left + 2, at.width - 5, at.y, at.rh, GREY.wave);
  if (f === c.from && c.continues !== 'before' && c.continues !== 'both') {
    ctx.fillStyle = GREY.text;
    ctx.fillText(c.file, at.left + 4, at.y + at.rh / 2);
  }
  if (f === c.to && c.continues !== 'after' && c.continues !== 'both') {
    ctx.fillStyle = GREY.text;
    ctx.fillRect(at.left + 2, at.y + at.rh - 3, at.width - 5, 2);
  }
}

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
 * it, a sound clip's band, file name and stop mark, blank cells empty), note markers, the current frame's row, the cell selection and the current cell's focus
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
    const band = col.clips.length > 0 ? (m.markers?.get(col.elementId) ?? GREY.sound) : null;
    for (let f = win.from; f <= win.to; f++) {
      const y = top(f);
      if (band) drawClipCell(ctx, col, f, { left, y, width: box.width, rh }, band, m.waveforms);
      if (sel && f >= sel.from && f <= sel.to) {
        ctx.fillStyle = GREY.selection;
        ctx.fillRect(left, y, box.width - 1, rh);
      }
      const t = cellText(col, f, m.display);
      if (t.kind === 'label') {
        // With thumbnails on (04 §12.3), a run's first cell shows its drawing's thumbnail with the label beside it.
        const run = m.display.thumbnails ? col.runs.find((r) => f >= r.from && f <= r.to) : undefined;
        const img = run ? m.thumbs?.get(run.drawingId) : undefined;
        const draw = (ctx as SheetCtx).drawImage;
        let textX = left + 4;
        if (img && draw) {
          const side = rh - 4;
          draw.call(ctx, img, left + 2, y + 2, side, side);
          textX = left + side + 6;
        }
        ctx.fillStyle = GREY.text;
        ctx.fillText(t.text, textX, y + rh / 2);
      } else if (t.kind === 'hold') {
        // A held cell: a vertical line down its middle (04 §12.3).
        ctx.fillStyle = GREY.hold;
        ctx.fillRect(left + box.width / 2 - 0.5, y, 1, rh);
      }
      // A locked drawing's cells: a lock mark at the cell's top right, left of the note mark (04 §12.3).
      if (m.locked && m.locked.size > 0) {
        const at = col.runs.find((r) => f >= r.from && f <= r.to);
        if (at && m.locked.has(at.drawingId)) {
          ctx.fillStyle = GREY.lock;
          ctx.fillRect(left + box.width - 12, y + 1, 4, 5);
        }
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

/** Draws the frame-number column for the rows in view (the current frame highlighted). */
export function drawFrameNumbers(
  ctx: Ctx2D,
  m: Pick<GridModel, 'display' | 'currentFrame' | 'background'> & {
    /** The frames' labels per `interface.timeMeasurement` (frames, or feet and frames; 04 §11.4), when read. */
    readonly labels?: ReadonlyMap<number, string>;
  },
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
    ctx.fillText(m.labels?.get(f) ?? String(f), 4, y + rh / 2);
  }
}

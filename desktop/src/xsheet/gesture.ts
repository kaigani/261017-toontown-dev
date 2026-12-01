// The Exposure Sheet's gestures in the window (M5 C5.2b; reviews/M5-design-xsheet-view.md section 3; rulings E-7,
// E-10): the Timeline's controller (`../timeline/gesture`) sends each press and release to the kernel's timing-gesture
// interpreter on the sheet's surfaces (`xsheetGrid`, `xsheetHeaders`), which decides what is under the press and what
// the release commits (crates/executor/src/xsheet_gesture.rs). This file only measures the travel (frames down, columns
// across) and turns the kernel's target and that travel into what the grid draws until the release is drawn (D-53).
import type { TimingLayout, TimingSample } from '../ipc';
import type { Measure, Preview } from '../timeline/gesture';
import { columnAt, dropIndex, frameAt } from './geometry';

/** What the grid draws between a press and the drawn result of its release. */
export type SheetPreview =
  /** Cells dragged from outside the selection: the rectangle they will select (columns `first..last`). */
  | {
      readonly kind: 'select';
      readonly first: number;
      readonly last: number;
      readonly from: number;
      readonly to: number;
    }
  /** The selected cells dragged: where they land, `frames` down and `columns` across. */
  | { readonly kind: 'move'; readonly frames: number; readonly columns: number }
  /** An exposure's bottom edge dragged: the run's last frame after the drag. */
  | { readonly kind: 'edge'; readonly column: number; readonly frame: number }
  /** A column header dragged: the column it lands before (`widths.length`: after the last). */
  | { readonly kind: 'drop'; readonly index: number };

/** The column under `x`, clamped to the first and last (a drag past either edge stays in the sheet). */
function columnClamped(widths: readonly number[], scrollLeft: number, x: number): number {
  const c = columnAt(widths, scrollLeft, x);
  if (c !== null) return c;
  return x + scrollLeft < 0 ? 0 : Math.max(0, widths.length - 1);
}

/** The scroll a sample was taken at: its own when the window scrolled the sheet during the drag (ruling E-82 item 3),
 *  else the press layout's (the kernel's rule, `xsheet_gesture::scrolled`). */
export function scrollAt(
  layout: TimingLayout,
  s: TimingSample,
): { readonly top: number; readonly left: number } {
  return { top: s.scrollTop ?? layout.scrollTop, left: s.scrollLeft ?? layout.scrollLeft ?? 0 };
}

/** The sheet's travel between two samples: frames down, and columns across as `rows`. */
export function sheetTravel(
  view: { readonly thumbnails: boolean; readonly widths: readonly number[] },
  layout: TimingLayout,
  press: TimingSample,
  last: TimingSample,
): { readonly frames: number; readonly rows: number } {
  const p = scrollAt(layout, press);
  const l = scrollAt(layout, last);
  return {
    frames: frameAt(view.thumbnails, l.top, last.y) - frameAt(view.thumbnails, p.top, press.y),
    rows: columnClamped(view.widths, l.left, last.x) - columnClamped(view.widths, p.left, press.x),
  };
}

/** The controller's measure on the sheet: none. The preview measures its own travel from its samples with the widths
 *  and row height in force when it is drawn ([`previewOf`]), so the controller holds no view of the sheet. */
export const NO_TRAVEL: Measure = () => ({ frames: 0, rows: 0 });

const int = (v: unknown): number | null => (typeof v === 'number' && Number.isInteger(v) ? v : null);

/** What a gesture in progress previews; `null` for a click (nothing to preview) or a target with nothing to draw. */
export function previewOf(
  p: Preview,
  view: { readonly thumbnails: boolean; readonly widths: readonly number[] },
): SheetPreview | null {
  if (!p.dragged) return null;
  const column = int(p.target['column']);
  const frame = int(p.target['frame']);
  const at = scrollAt(p.layout, p.last);
  switch (p.target.kind) {
    case 'sheetCell': {
      if (column === null || frame === null) return null;
      if (p.target['selected'] === true) {
        const t = sheetTravel(view, p.layout, p.press, p.last);
        return { kind: 'move', frames: t.frames, columns: t.rows };
      }
      const c1 = columnClamped(view.widths, at.left, p.last.x);
      const f1 = frameAt(view.thumbnails, at.top, p.last.y);
      return {
        kind: 'select',
        first: Math.min(column, c1),
        last: Math.max(column, c1),
        from: Math.min(frame, f1),
        to: Math.max(frame, f1),
      };
    }
    case 'exposureEdge':
      if (column === null || frame === null) return null;
      return {
        kind: 'edge',
        column,
        frame: Math.max(1, frame + sheetTravel(view, p.layout, p.press, p.last).frames),
      };
    case 'header':
      return { kind: 'drop', index: dropIndex(view.widths, at.left, p.last.x) };
    default:
      return null;
  }
}

/** The edge auto-scroll during a drag (04 line 818; ruling E-82 item 3): the band inside each edge where a held pointer
 *  scrolls the sheet, and the scroll per animation frame with the pointer at the edge (up to twice that past it). */
export const EDGE_BAND = 24;
export const EDGE_STEP = 12;

/** The scroll per frame for a pointer `d` pixels inside an edge (0 outside the band; more the further past the edge). */
function ramp(d: number): number {
  return d >= EDGE_BAND ? 0 : Math.ceil(EDGE_STEP * Math.min(2, (EDGE_BAND - d) / EDGE_BAND));
}

/** How far a drag held at `p` (the surface's pixels) scrolls the sheet this frame. The headers scroll only across
 *  (`vertical` false). A pointer right of the grid over the static light-table panel (`panelRight`) is over a drop
 *  target, not an edge: it does not scroll. */
export function edgeScrollStep(
  p: { readonly x: number; readonly y: number },
  view: { readonly width: number; readonly height: number },
  opts: { readonly vertical: boolean; readonly panelRight: boolean },
): { readonly dx: number; readonly dy: number } {
  const dy = !opts.vertical
    ? 0
    : p.y < EDGE_BAND
      ? -ramp(p.y)
      : p.y > view.height - EDGE_BAND
        ? ramp(view.height - p.y)
        : 0;
  const overPanel = opts.panelRight && p.x > view.width;
  const dx =
    p.x < EDGE_BAND ? -ramp(p.x) : p.x > view.width - EDGE_BAND && !overPanel ? ramp(view.width - p.x) : 0;
  return { dx, dy };
}

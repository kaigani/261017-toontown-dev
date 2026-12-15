// The swatch list's layout (M7 design note 3 §3.3; ruling G-6): row and cell sizes, which items a scroll position
// shows, and a chip's picture over its checker.
import type { CSSProperties } from 'react';

import { css, type Rgba } from './editorModel';

/** A row's height with names shown, and a grid cell's side with names hidden (pixels). */
export const ROW_HEIGHT = 24;
export const CELL_SIZE = 28;
/** Rows drawn beyond the visible ones on each side. */
const OVERSCAN = 4;
/** The size assumed before the list is measured (a test's document has no layout). */
export const UNMEASURED = { width: 240, height: 480 };

/** The slots a list of `count` items at `size` shows: columns per row, rows, and the first and last item drawn. */
export function visibleRange(
  count: number,
  namesShown: boolean,
  size: { width: number; height: number },
  scrollTop: number,
): { columns: number; rowHeight: number; rows: number; first: number; last: number } {
  const columns = namesShown ? 1 : Math.max(1, Math.floor(size.width / CELL_SIZE));
  const rowHeight = namesShown ? ROW_HEIGHT : CELL_SIZE;
  const rows = Math.ceil(count / columns);
  const top = Math.max(0, Math.floor(scrollTop / rowHeight) - OVERSCAN);
  const bottom = Math.min(rows, Math.ceil((scrollTop + size.height) / rowHeight) + OVERSCAN);
  return { columns, rowHeight, rows, first: top * columns, last: Math.min(count, bottom * columns) };
}

/** A chip: the value over a checker (design note 3 §3.3). */
export function chipStyle(background: string | null): CSSProperties {
  const checker =
    'repeating-conic-gradient(var(--chip-checker-dark, #bbb) 0% 25%, var(--chip-checker-light, #fff) 0% 50%) 0 0 / 8px 8px';
  return { background: background ? `${background}, ${checker}` : checker };
}

/** A chip of one colour, or of none (the checker alone). */
export function colourChipStyle(c: Rgba | null): CSSProperties {
  return chipStyle(c ? `linear-gradient(${css(c)}, ${css(c)})` : null);
}

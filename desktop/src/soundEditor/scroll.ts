// The sound element editor's two axes scroll (07 lines 388 and 421; C81B-R1S-02, H-23): the frame axis of the element
// panel and the source-time axis of the current-sound panel. Each keeps a scroll in pixels (the axis's `scroll`,
// `gesture.ts`), moved by its scrollbar, by a horizontal wheel turn (or Shift with the wheel) over its canvas, and by
// following: the frame axis follows the current frame and the selected placement, the time axis the selected
// placement's kept segment and the playback pointer. Pure: the panel holds the state.
import { framePx, secondPx } from './gesture';
import type { EditorPlacement } from './model';

/** Pixels the content runs on past its last item, so the item can be brought clear of the right edge. */
export const TAIL = 64;
/** Pixels kept between a followed item and the edge it is brought in from. */
export const MARGIN = 24;

/** The largest scroll: the content (its tail included) ends at the right edge. */
export function scrollMax(content: number, width: number): number {
  return Math.max(0, content + TAIL - width);
}

export function clampScroll(scroll: number, content: number, width: number): number {
  return Math.min(scrollMax(content, width), Math.max(0, scroll));
}

/** The scroll that shows the span `x0`..`x1` (content pixels, unscrolled). Unchanged while enough of it is in view (all
 *  of it, or half the view for a span wider than half the view), so a drag of a long segment's end does not jump the
 *  axis; otherwise the span's start comes in a margin from the left edge when it lies left or is wider than the view,
 *  its end a margin from the right edge when it lies right. */
export function follow(scroll: number, x0: number, x1: number, width: number): number {
  const visible = Math.min(x1, scroll + width) - Math.max(x0, scroll);
  if (visible >= Math.min(x1 - x0, width / 2)) return scroll;
  const m = Math.min(MARGIN, width / 4);
  if (x0 < scroll || x1 - x0 > width - 2 * m) return Math.max(0, x0 - m);
  return Math.max(0, x1 - width + m);
}

/** A wheel turn's horizontal pixels on an axis, or 0 when the turn is the panel's: its horizontal delta, or with Shift
 *  its vertical one (a plain vertical turn scrolls the panel, which may itself be taller than its dock). Lines count
 *  16 pixels, pages the view's width. */
export function wheelPx(
  e: {
    readonly deltaX: number;
    readonly deltaY: number;
    readonly deltaMode: number;
    readonly shiftKey: boolean;
  },
  width: number,
): number {
  const raw = e.deltaX !== 0 ? e.deltaX : e.shiftKey ? e.deltaY : 0;
  const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? width : 1;
  return raw * unit;
}

/** The element panel's content width: to the end of the last placement or the current frame, whichever is later. */
export function frameContent(
  placements: readonly EditorPlacement[],
  currentFrame: number,
  zoom: number,
): number {
  const last = placements.reduce((m, p) => Math.max(m, p.stopFrame), 0);
  return Math.max(last, currentFrame) * framePx(zoom);
}

/** The current-sound panel's content width: to the end of the source, the out-point or the pointer. */
export function sourceContent(
  duration: number | null,
  placement: EditorPlacement | null,
  pointer: number | null,
  zoom: number,
): number {
  return Math.max(duration ?? 0, placement?.outPoint ?? 0, pointer ?? 0) * secondPx(zoom);
}

/** The frame axis's span of frame `f` (content pixels). */
export function frameSpan(f: number, zoom: number): [number, number] {
  const px = framePx(zoom);
  return [(f - 1) * px, f * px];
}

/** The time axis's span from `t0` to `t1` seconds (content pixels), at least a pixel wide. */
export function timeSpan(t0: number, t1: number, zoom: number): [number, number] {
  const px = secondPx(zoom);
  return [t0 * px, Math.max(t0 * px + 1, t1 * px)];
}

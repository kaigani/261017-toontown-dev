// The Exposure Sheet's edge auto-scroll during a drag (04 line 818; M5 C5.2b round 1, ruling E-82 item 3). A drag held
// near an edge of the grid (cells, a range, an exposure's edge) or of the headers (a column) scrolls the sheet each
// animation frame; each sample the window then sends carries the scroll it was taken at, so the kernel reads the
// destination at the scrolled position while what the press grabbed stays fixed by id (E-23, E-28). The light-table
// panel right of the grid is a drop target, not an edge.
import type { TimingSample } from '../ipc';
import { LAYOUT as TIMELINE_LAYOUT } from '../timeline/geometry';
import { rowHeight } from './geometry';
import { edgeScrollStep } from './gesture';

export type SheetSurface = 'xsheetGrid' | 'xsheetHeaders';

/** What the scroller drives: the gesture in progress and the sheet's scroll. */
export interface EdgeHost {
  active(): boolean;
  move(sample: TimingSample): void;
  setScroll(scroll: { readonly top: number; readonly left: number }): void;
}

/** The sheet as the scroller reads it each frame. */
export interface EdgeView {
  readonly size: { readonly width: number; readonly height: number };
  readonly widths: readonly number[];
  readonly thumbnails: boolean;
  readonly lightTableShown: boolean;
}

export class EdgeScroller {
  private drag: {
    surface: SheetSurface;
    press: { readonly x: number; readonly y: number };
    x: number;
    y: number;
    modifiers: readonly string[];
    frame: number | null;
  } | null = null;
  private view: EdgeView = {
    size: { width: 0, height: 0 },
    widths: [],
    thumbnails: false,
    lightTableShown: false,
  };
  private scroll = { top: 0, left: 0 };

  constructor(
    private readonly host: EdgeHost,
    private readonly frames: {
      request(f: () => void): number;
      cancel(id: number): void;
    } = {
      request: (f) => requestAnimationFrame(f),
      cancel: (id) => {
        cancelAnimationFrame(id);
      },
    },
  ) {}

  /** The sheet's geometry and scroll as rendered (each render). */
  update(view: EdgeView, scroll: { readonly top: number; readonly left: number }): void {
    this.view = view;
    this.scroll = { top: scroll.top, left: scroll.left };
  }

  /** A sample of `surface` with the sheet's scroll now (the headers do not scroll vertically). */
  sample(surface: SheetSurface, x: number, y: number, modifiers: readonly string[]): TimingSample {
    return {
      x,
      y,
      modifiers,
      scrollTop: surface === 'xsheetHeaders' ? 0 : this.scroll.top,
      scrollLeft: this.scroll.left,
    };
  }

  press(surface: SheetSurface, s: TimingSample): void {
    this.stop();
    this.drag = { surface, press: { x: s.x, y: s.y }, x: s.x, y: s.y, modifiers: s.modifiers, frame: null };
  }

  /** The pointer moved to `raw` (unscrolled surface pixels): the sample to send, and the edge watched from here. */
  move(raw: TimingSample): TimingSample | null {
    const d = this.drag;
    if (!d) return null;
    d.x = raw.x;
    d.y = raw.y;
    d.modifiers = raw.modifiers;
    d.frame ??= this.frames.request(this.tick);
    return this.sample(d.surface, raw.x, raw.y, raw.modifiers);
  }

  stop(): void {
    const d = this.drag;
    if (d && d.frame !== null) this.frames.cancel(d.frame);
    this.drag = null;
  }

  private readonly tick = (): void => {
    const d = this.drag;
    if (!d) return;
    d.frame = null;
    if (!this.host.active()) return;
    // Only a drag scrolls (a press held still at an edge is a click in progress).
    if (Math.max(Math.abs(d.x - d.press.x), Math.abs(d.y - d.press.y)) < TIMELINE_LAYOUT.dragThreshold)
      return;
    const v = this.view;
    const { dx, dy } = edgeScrollStep(d, v.size, {
      vertical: d.surface === 'xsheetGrid',
      panelRight: v.lightTableShown,
    });
    if (dx === 0 && dy === 0) return;
    const total = v.widths.reduce((a, w) => a + w, 0);
    const next = {
      top: Math.max(0, Math.min(99_999 * rowHeight(v.thumbnails), this.scroll.top + dy)),
      left: Math.max(0, Math.min(Math.max(0, total - v.size.width), this.scroll.left + dx)),
    };
    if (next.top === this.scroll.top && next.left === this.scroll.left) return;
    this.scroll = next;
    this.host.setScroll(next);
    this.host.move(this.sample(d.surface, d.x, d.y, d.modifiers));
    d.frame = this.frames.request(this.tick);
  };
}

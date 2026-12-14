// The generic view commands acting on the function editor's plot (05 line 851: "Pan, zoom, mouse wheel, fit | View
// navigation of the plot (also the generic view commands of section 01)"; ruling F-104 item 2). With the function
// editor focused and no view named, the person's View › Zoom In / Zoom Out step the plot's zoom on both axes along
// 01's zoom table (`anim.functionEditor.view.set`); Reset Zoom fits it; Recentre drops the plot's pan (the window's own
// view state); Reset View does both; Centre on Pointer centres the plot on the point last under the pointer. The plot
// does not rotate: the rotation items say so on the status line and send nothing.

export const PLOT_VIEW_EVENT = 'tt-plot-view';

/** What the panel does to its own view state (the pan is the window's, not the kernel's). */
export interface PlotViewRequest {
  readonly clearPan?: boolean;
  readonly centreOnPointer?: boolean;
}

/** Asks a visible function editor to change its plot's own view state. */
export function requestPlotView(detail: PlotViewRequest): void {
  if (typeof window === 'undefined') return;
  window.dispatchEvent(new CustomEvent(PLOT_VIEW_EVENT, { detail }));
}

/** 01 §6.5's zoom table, as factors. */
export const ZOOM_TABLE = [
  0.0625, 0.125, 0.25, 0.333, 0.5, 0.667, 1, 1.5, 2, 3, 4, 6, 8, 12, 16, 32, 64,
] as const;

/** The zoom `steps` table values from `z` (stepping moves to the next table value, 01 line 601). */
export function steppedZoom(z: number, steps: number): number {
  let at = z;
  const up = steps > 0;
  for (let i = 0; i < Math.abs(steps); i++) {
    const next = up
      ? ZOOM_TABLE.find((t) => t > at + 1e-9)
      : [...ZOOM_TABLE].reverse().find((t) => t < at - 1e-9);
    if (next === undefined) break;
    at = next;
  }
  return at;
}

/** A plot window zoomed by `factor` about the frame and value under the pointer (the wheel, 01 line 371: "wheel zooms
 *  about the pointer"). */
export function zoomedWindow(
  frames: readonly [number, number],
  values: readonly [number, number],
  at: { frame: number; value: number },
  factor: number,
): { frames: [number, number]; values: [number, number] } {
  const scale = (lo: number, hi: number, p: number): [number, number] => [
    p - (p - lo) * factor,
    p + (hi - p) * factor,
  ];
  return { frames: scale(frames[0], frames[1], at.frame), values: scale(values[0], values[1], at.value) };
}

/** A plot window scrolled along the frames by `fraction` of its span (with the horizontal-scroll modifier, 01 line
 *  371). */
export function scrolledWindow(
  frames: readonly [number, number],
  values: readonly [number, number],
  fraction: number,
): { frames: [number, number]; values: [number, number] } {
  const d = (frames[1] - frames[0]) * fraction;
  return { frames: [frames[0] + d, frames[1] + d], values: [values[0], values[1]] };
}

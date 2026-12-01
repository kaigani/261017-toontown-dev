// Columnate's arithmetic (04 §13.10): the total frames the dialog shows live while its parameters change, and the
// loops a typed total gives. The kernel computes the same from the same parameters at OK (`cell.columnate.apply`,
// `dryRun` gives its sequence); this only lets the dialog show the total without a round trip per keystroke.

export type LoopMode = 'none' | 'continuous' | 'forwardBackward';

export interface Columnate {
  /** The drawings from first to last (n = |D|, in bank order, reversed when last precedes first). */
  readonly n: number;
  /** Expose each drawing for (e). */
  readonly each: number;
  /** Expose the last drawing for (l). */
  readonly last: number;
  readonly mode: LoopMode;
  /** Loops (k); one pass for `none`. */
  readonly loops: number;
}

/** Drawings per loop: n for continuous, 2n - 2 for forward-backward (continuous when n = 1). */
function perLoop(n: number, mode: LoopMode): number {
  if (mode === 'forwardBackward' && n > 1) return 2 * n - 2;
  return n;
}

/** The cycle's total frames (04 §13.10's three formulas). */
export function columnateTotal(c: Columnate): number {
  if (c.n < 1) return 0;
  const k = c.mode === 'none' ? 1 : Math.max(1, c.loops);
  const drawings = c.mode === 'none' ? c.n : k * perLoop(c.n, c.mode);
  return (drawings - 1) * c.each + c.last;
}

/** The loops a typed total gives: ceil(frames ÷ frames per loop), at least 1 (the last loop truncated to the total). */
export function loopsForTotal(c: Omit<Columnate, 'loops'>, total: number): number {
  const frames = perLoop(c.n, c.mode) * Math.max(1, c.each);
  if (c.mode === 'none' || frames < 1) return 1;
  return Math.max(1, Math.ceil(total / frames));
}

/** The drawings from first to last in bank order, reversed when last precedes first; empty when either is unknown. */
export function drawingsBetween(bank: readonly string[], first: string, last: string): string[] {
  const a = bank.indexOf(first);
  const b = bank.indexOf(last);
  if (a < 0 || b < 0) return [];
  return a <= b ? bank.slice(a, b + 1) : bank.slice(b, a + 1).reverse();
}

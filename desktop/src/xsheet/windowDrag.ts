// The rule for the sheet's window-only drags (M5 C5.2b round 1, ruling E-82 item 4; E-23, E-28, E-32): the element
// list's reorder, the static light-table panel's reorder and the Cells panel's drawing slider are drags the window makes
// itself, with one command at the release. Each fixes what it drags by id at the press and keeps the order it showed
// then; at the release it reads that order again from the kernel, and when it differs from the one shown at press (an
// agent reordered, an item was removed) the drag is refused as the interpreter refuses a gesture whose target changed:
// nothing is sent, and the status line says so (the `timeline.targetChanged` line). An order changed and changed back
// before the release equals the one the person saw, so the drag acts (ruling E-85 item 1: E-32 compares outcomes).
import type { MessagesApi } from '../shell/messagesApi';

/** Whether two orders are the same (the same ids in the same places). */
export function sameOrder(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((x, i) => x === b[i]);
}

/** The order after moving `from` to `to` (indices in `ids`). */
export function moved(ids: readonly string[], from: number, to: number): string[] {
  const out = [...ids];
  const [x] = out.splice(from, 1);
  if (x !== undefined) out.splice(Math.max(0, Math.min(out.length, to)), 0, x);
  return out;
}

/** Tells the person a window drag was refused because what it dragged changed meanwhile (nothing was sent). */
export function changedMeanwhile(messages: MessagesApi, commandId: string): void {
  messages.refused(
    {
      code: 'timeline.targetChanged',
      message: 'what you dragged changed meanwhile',
      details: { commandId },
    },
    commandId,
  );
}

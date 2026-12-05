// The status bar's description of the toolbar button or tool under the pointer (01 line 876: "the long description of
// the menu item, toolbar button or tool under the pointer; cleared when the pointer leaves"; C61C-R1-02). The text is the
// control's tool tip, the one text the window shows for it: a toolbar button's label, and for a disabled one its reason
// after it (as ruling F-57 words a native menu item's). It goes to the kernel (`ui.statusBar.get`'s `description`) and
// to the status bar's description segment, and is cleared when the pointer leaves the control.
import { useEffect } from 'react';

import type { EngineApi } from '../ipc';

/** The surfaces whose controls describe themselves: the main toolbar and the tool palettes. */
const DESCRIBED = /^(mainToolbar|drawingTools|animationTools)\./;
const ROLES = new Set(['button', 'toggle', 'field']);

/** The described control at or above `target`, or null. */
export function describedControl(target: EventTarget | null): HTMLElement | null {
  let el = target instanceof Element ? target : null;
  while (el) {
    if (el instanceof HTMLElement) {
      const id = el.dataset['ttId'] ?? '';
      if (DESCRIBED.test(id) && ROLES.has(el.dataset['ttRole'] ?? '')) return el;
    }
    el = el.parentElement;
  }
  return null;
}

/** A control's description: its tool tip, else its accessible name. */
export function descriptionOf(el: HTMLElement): string {
  return (el.getAttribute('title') ?? el.getAttribute('aria-label') ?? el.dataset['ttLabel'] ?? '').trim();
}

/** A tool id in words (`closeGap` → `Close gap`): a drawing tool's tool tip, which had only its id. */
export function toolWords(toolId: string): string {
  const words = toolId.replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** The newest description sent: an older report's answer arriving later tells the status bar nothing. */
let sent = 0;

/** Sends `text` (or the clearing `''`) to the kernel, then tells the status bar, which draws the kernel's state
 *  (C61C-R2-03: the drawn segment and `ui.statusBar.get` are one state; the status bar reads the kernel's text again
 *  once a description is cleared, so the event follows the report). */
function show(engine: EngineApi, text: string): void {
  sent += 1;
  const mine = sent;
  void engine
    .report({ description: text })
    .catch(() => undefined)
    .then(() => {
      if (mine !== sent) return;
      window.dispatchEvent(
        new CustomEvent<string | null>('tt-menu-description', { detail: text === '' ? null : text }),
      );
    });
}

/** Watches the pointer over the toolbars and palettes for the whole window. */
export function useHoverDescription(engine: EngineApi): void {
  useEffect(() => {
    let shown: HTMLElement | null = null;
    const over = (e: PointerEvent) => {
      const el = describedControl(e.target);
      if (el === shown) return;
      shown = el;
      show(engine, el ? descriptionOf(el) : '');
    };
    const leave = (e: PointerEvent) => {
      // The pointer left the window, or moved to something that is not a described control.
      if (shown && !describedControl(e.relatedTarget)) {
        shown = null;
        show(engine, '');
      }
    };
    document.addEventListener('pointerover', over);
    document.addEventListener('pointerout', leave);
    return () => {
      document.removeEventListener('pointerover', over);
      document.removeEventListener('pointerout', leave);
    };
  }, [engine]);
}

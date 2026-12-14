// The surface the person last acted in, for the generic View commands with no view named (01 lines 584-585: "Generic
// navigation applies to the active view window …; the Timeline, exposure sheet and function editor use the same zoom
// commands where they support zoom"; ruling F-108 item 2, C62B-R3-02).
//
// The page's focused element is not that surface: a press in a canvas view does not move the focus, so after the
// function editor's plot and then the Camera view were pressed, the focus was still in the editor and View › Zoom In
// zoomed the plot. The surface is set by:
// - a pointer press, to the surface pressed;
// - the focus moving into a surface (keyboard navigation);
// - the kernel's focused panel changing to one (the Focus button, an agent's `window.panel.set {focus}`).
// A key does not set it: it goes where the person last pressed. A press or focus elsewhere (Properties, a menu, a
// dialog) leaves it as it was. Both the menu and a key reach the commands through `makeActions`' `perform`, so both
// follow the same rule.
import { useEffect } from 'react';

/** The function editor's plot, the Timeline, the Exposure Sheet, or a canvas view (Drawing, Camera, Top, Side). */
export type ActedSurface = 'functionEditor' | 'timeline' | 'xsheet' | 'view';

let acted: ActedSurface | null = null;

/** The surface the person last acted in, or null before any. */
export function actedSurface(): ActedSurface | null {
  return acted;
}

/** Sets it (the tracker's own events; tests). */
export function setActedSurface(s: ActedSurface | null): void {
  acted = s;
}

/** The surface an element belongs to, or null for one outside every surface. */
export function surfaceOf(el: Element | null): ActedSurface | null {
  if (!el) return null;
  if (el.closest('.function-editor')) return 'functionEditor';
  if (el.closest('.timeline-panel')) return 'timeline';
  if (el.closest('.xsheet-panel')) return 'xsheet';
  if (el.closest('[data-tt-role="canvas"]')) return 'view';
  return null;
}

/** The surface of a kernel panel id (`state.focusedPanel`), or null for a panel that is none of them. */
export function surfaceOfPanel(panel: string | null | undefined): ActedSurface | null {
  switch (panel) {
    case 'functionEditor':
      return 'functionEditor';
    case 'timeline':
      return 'timeline';
    case 'xsheet':
      return 'xsheet';
    case 'drawingView':
    case 'cameraView':
    case 'topView':
    case 'sideView':
      return 'view';
    default:
      return null;
  }
}

/** Tracks the surface: presses and focus moves in this window, and the kernel's focused panel when it changes. */
export function useActedSurface(focusedPanel: string | null | undefined): void {
  useEffect(() => {
    const s = surfaceOfPanel(focusedPanel);
    if (s) acted = s;
  }, [focusedPanel]);
  useEffect(() => {
    const from = (e: Event) => {
      const s = surfaceOf(e.target instanceof Element ? e.target : null);
      if (s) acted = s;
    };
    window.addEventListener('pointerdown', from, true);
    window.addEventListener('focusin', from, true);
    return () => {
      window.removeEventListener('pointerdown', from, true);
      window.removeEventListener('focusin', from, true);
    };
  }, []);
}

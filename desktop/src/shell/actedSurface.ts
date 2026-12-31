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

import type { ShellServices } from '../state/context';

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

/** The kernel panel a press landed in: the function editor, the Timeline, the Exposure Sheet or a view (its panel id);
 *  null for anywhere else (Properties, a menu, a dialog), which leaves the kernel's focused panel as it was. */
export function pressedPanelOf(el: Element | null): string | null {
  if (!el) return null;
  if (el.closest('.function-editor')) return 'functionEditor';
  if (el.closest('.timeline-panel')) return 'timeline';
  if (el.closest('.xsheet-panel')) return 'xsheet';
  return el.closest('.view-panel')?.getAttribute('data-tt-id') ?? null;
}

/** Reports a press in a panel to the kernel (the sensor fact `pressedPanel`), which makes it the focused panel, so the
 *  next key's edit command acts in that panel's context (01 §6.4). A press in the Timeline left the Camera view
 *  focused, and Delete on a selected sound clip deleted its element (C81B-R1L-01). Every press is reported, as an
 *  agent may have focused another panel since the last one. */
export function usePressedPanelReport(services: ShellServices): void {
  useEffect(() => {
    const pressed = (e: Event) => {
      const panel = pressedPanelOf(e.target instanceof Element ? e.target : null);
      if (panel) void services.engine.report({ pressedPanel: panel }).catch(() => undefined);
    };
    window.addEventListener('pointerdown', pressed, true);
    return () => {
      window.removeEventListener('pointerdown', pressed, true);
    };
  }, [services]);
}

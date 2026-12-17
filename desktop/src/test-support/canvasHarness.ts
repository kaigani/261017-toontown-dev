// A canvas mounted in a test document (M7 C7.2b; rulings G-49, G-51 and G-52): jsdom has no graphics device and lays
// nothing out, so a test gives the window a back end that keeps what the last frame was asked to draw, and a view of
// 400 by 300. Used as `vi.mock('./backend', …)`'s answer and from the test's hooks.
import { act } from '@testing-library/react';
import { vi } from 'vitest';

import type { FrameInput } from '../canvas/renderer';
import { NO_PROJECT_STATE } from './scriptedHost';

/** What the last frame was asked to draw, the picture the back end was last given, and its answer on the scopes. */
export interface Seen {
  last: unknown;
  picture: unknown;
  scopes: 'none' | 'fits' | 'refused';
}

/** `startRenderer` with no device behind it. */
export const fakeStart = (seen: Seen) => () =>
  Promise.resolve({
    fallback: null,
    renderer: {
      kind: 'webgl2',
      software: false,
      maxImageSide: 4096,
      scopesFit: () => seen.scopes,
      finish: () => Promise.resolve(),
      stats: () => ({
        kind: 'webgl2',
        residentBytes: 0,
        residentDrawings: 0,
        drawn: 0,
        staticRedraws: 0,
        staticReuses: 0,
        lastError: null,
      }),
      frame: (input: unknown) => {
        seen.last = input;
      },
      setEffectPicture: (picture: unknown) => {
        seen.picture = picture;
      },
      ...Object.fromEntries(
        [
          'setColours',
          'setGradientStops',
          'setImage',
          'setSmoothImages',
          'setHeldFill',
          'setAntialias',
          'setSmoothOverlays',
          'upload',
          'drop',
          'destroy',
        ].map((n) => [n, () => undefined]),
      ),
    },
  });

/** The pointer capture and the size jsdom does not have. `vi.unstubAllGlobals()` takes the observer back. */
export function layOut(): void {
  Object.assign(HTMLCanvasElement.prototype, {
    setPointerCapture: () => undefined,
    releasePointerCapture: () => undefined,
    hasPointerCapture: () => false,
  });
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly told: (e: unknown[]) => void) {}
      observe() {
        this.told([{ contentRect: { width: 400, height: 300 } }]);
      }
      unobserve() {
        return undefined;
      }
      disconnect() {
        return undefined;
      }
    },
  );
}

/** The application with a project open and the view `viewId` active. */
export const openIn = (viewId: string, type: 'drawing' | 'camera') => ({
  ...NO_PROJECT_STATE,
  project: {
    id: 'pr_1',
    name: 'Walk',
    path: '/p/Walk.animpkg',
    dirty: false,
    globalLibraryDirty: false,
    readOnly: false,
  },
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
  frame: 1,
  mode: type === 'drawing' ? 'drawing' : 'staging',
  startScreenVisible: false,
  activeView: { viewId, panelId: viewId, type },
});

/** A few frames and the answers they asked for. */
export const settle = () =>
  act(async () => {
    await new Promise((r) => setTimeout(r, 120));
  });

/** A primary mouse event at `x`, 40. */
export const at = (x: number, button: number, buttons: number) => ({
  pointerId: 1,
  pointerType: 'mouse',
  isPrimary: true,
  clientX: x,
  clientY: 40,
  button,
  buttons,
});

/** What the last frame had to draw over the drawings: the pivot's mark, and what a gesture adds. */
export const overlayOf = (seen: Seen) => (seen.last as FrameInput | null)?.overlay ?? null;

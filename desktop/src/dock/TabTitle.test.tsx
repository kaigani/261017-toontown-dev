// A dock tab's title reads the scene's name alone (M5 C5.2b round 1, the orchestrator's note on E-82 item 6): playback
// frames, which change the app state at every frame, render no tab title (the C5.1b rule: playback costs nothing outside
// the panels that show the frame); a change of the scene's name renders it once.
import { act, cleanup, render } from '@testing-library/react';
import { Profiler } from 'react';
import { afterEach, describe, expect, it } from 'vitest';

import { ShellContext, type ShellServices } from '../state/context';
import type { StoreState } from '../state/store';
import { TabTitle } from './DockArea';

afterEach(cleanup);

function storeOf(initial: StoreState) {
  let state = initial;
  const listeners = new Set<() => void>();
  return {
    getState: () => state,
    subscribe: (l: () => void) => {
      listeners.add(l);
      return () => {
        listeners.delete(l);
      };
    },
    set(next: StoreState) {
      state = next;
      for (const l of listeners) l();
    },
  };
}

const app = (frame: number, scene: string) => ({
  project: { id: 'pr_1', name: 'Walk' },
  scene: { id: 'sc_1', name: scene, frameCount: 24 },
  frame,
});

describe("a dock tab's title", () => {
  it('renders not once across playback frames, and once when the scene is renamed', () => {
    const store = storeOf({ slices: { appState: app(1, 'Scene-1') } } as unknown as StoreState);
    const services = { store } as unknown as ShellServices;
    let renders = 0;
    const { container } = render(
      <ShellContext.Provider value={services}>
        <Profiler
          id="title"
          onRender={() => {
            renders += 1;
          }}
        >
          <TabTitle id="xsheet" />
        </Profiler>
      </ShellContext.Provider>,
    );
    expect(container.textContent).toBe('Exposure sheet: Scene-1');
    const first = renders;
    // Thirty playback frames: a new app state object at each, the scene unchanged.
    for (let f = 2; f <= 31; f++) {
      act(() => {
        store.set({ slices: { appState: app(f, 'Scene-1') } } as unknown as StoreState);
      });
    }
    expect(renders - first).toBe(0);
    act(() => {
      store.set({ slices: { appState: app(31, 'Opening') } } as unknown as StoreState);
    });
    expect(renders - first).toBe(1);
    expect(container.textContent).toBe('Exposure sheet: Opening');
  });
});

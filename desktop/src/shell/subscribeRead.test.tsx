// Ruling F-45 item 5 (C61B-R1S-04; D-85, D-86 item 2): C6.1b's surfaces read on mount and again once their event
// subscription is made, so a change made between the first read and the subscription (no notice reaches them) is not
// lost. The window starts normally; then new event subscriptions are held, the Animation tools palette is shown (it
// mounts and reads), the scene tool changes, and the subscriptions are released.
import { act, cleanup, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider, type HostTransport } from '../ipc';
import { ENGINE_EVENT } from '../ipc/engine';
import { createScriptedHost, DEFAULT_LAYOUT, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';

afterEach(() => {
  cleanup();
});

const STATE = {
  ...NO_PROJECT_STATE,
  project: {
    id: 'pr_1',
    name: 'Walk',
    path: '/p/Walk.animpkg',
    dirty: false,
    globalLibraryDirty: false,
    readOnly: false,
  },
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 48 },
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

/** The default layout with the Animation tools palette shown. */
const WITH_ANIMATION_TOOLS = {
  ...DEFAULT_LAYOUT,
  toolPalettes: [
    { id: 'drawingTools', visible: true, floating: false },
    { id: 'animationTools', visible: true, floating: false },
  ],
};

/** Engine event subscriptions made while `hold` is on wait until `release()`; every other call goes through. */
function holding(h: HostTransport) {
  let open: (() => void) | null = null;
  const gate = new Promise<void>((r) => {
    open = r;
  });
  const s = {
    hold: false,
    waiting: 0,
    release: () => {
      open?.();
    },
  };
  const transport: HostTransport = {
    kind: h.kind,
    invoke: (command, args) => h.invoke(command, args),
    listen: (event, handler) => {
      if (event !== ENGINE_EVENT || !s.hold) return h.listen(event, handler);
      s.waiting++;
      return gate.then(() => h.listen(event, handler));
    },
  };
  return { transport, s };
}

const pressed = (tool: string) =>
  document.querySelector(`[data-tt-id="animationTools.${tool}"]`)?.getAttribute('aria-pressed');

describe('read on mount and once subscribed (F-45 item 5)', () => {
  it('the Animation tools show a tool chosen before their subscription was made', async () => {
    const now: { tool: string; layout: typeof DEFAULT_LAYOUT } = { tool: 'select', layout: DEFAULT_LAYOUT };
    const h = createScriptedHost({
      'app.state.get': () => ok(STATE),
      'anim.tool.get': () => ok({ tool: now.tool }),
      'prefs.get': () => ok({ values: {} }),
      'workspace.get': () => ok({ ...now.layout, fullScreen: now.layout }),
    });
    const { transport, s } = holding(h);
    render(
      <HostProvider api={createHostApi(transport)}>
        <App />
      </HostProvider>,
    );
    await waitFor(() => {
      if (!document.querySelector('[data-tt-id="drawingTools"]')) throw new Error('the window is not up');
    });
    // New subscriptions are held; the palette is shown: it mounts and reads (Select) and its subscription waits.
    s.hold = true;
    now.layout = WITH_ANIMATION_TOOLS;
    await act(async () => {
      h.event('workspace.changed', {});
      await new Promise((r) => setTimeout(r, 50));
    });
    await waitFor(() => {
      expect(pressed('select')).toBe('true');
    });
    expect(s.waiting).toBeGreaterThan(0);
    // The tool changes before the subscription is made: no notice reaches the palette.
    now.tool = 'rotate';
    await act(async () => {
      s.release();
      await new Promise((r) => setTimeout(r, 50));
    });
    await waitFor(() => {
      expect(pressed('rotate')).toBe('true');
    });
    expect(pressed('select')).toBe('false');
  });
});

// Ruling F-101 item 2 (05 line 449: "Click a motion point → select it (its properties are shown, §9.4)"): a person's
// motion point selection brings the Properties panel's Motion point page forward. Previous / Next Motion Point (an
// action) does here; the Motion tool's click does through the canvas's commit answer (the OS-form row shows it). An
// agent's selection (only the kernel's `edit.selection.changed`) changes no page.
import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import {
  madeNodeCurrent,
  PROPERTIES_PAGE_EVENT,
  selectedMotionPoint,
  showPropertiesPage,
} from './propertiesPage';

afterEach(cleanup);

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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
  frame: 5,
  mode: 'staging',
  startScreenVisible: false,
};

async function mount(): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    motion_points: () => ({ points: [] }),
    'anim.path.point.select': () => ok({ pointIds: ['ch_1/mp_k'] }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="properties" />
    </HostProvider>,
  );
  await waitFor(() => {
    if (!document.querySelector('[data-tt-id="properties.page.motionPoint"]')) throw new Error('no tabs');
  });
  return h;
}

const selected = (id: string) =>
  document.querySelector(`[data-tt-id="properties.page.${id}"]`)?.getAttribute('aria-selected');

describe('a motion point selected by the person shows its page (F-101)', () => {
  it('Previous / Next Motion Point (the main window) asks for the Motion point page', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok(STATE),
      'anim.path.point.select': () => ok({ pointIds: ['ch_1/mp_k'], frame: 6 }),
    });
    const asked: unknown[] = [];
    const on = (e: Event) => {
      asked.push(e instanceof CustomEvent ? (e.detail as unknown) : null);
    };
    window.addEventListener(PROPERTIES_PAGE_EVENT, on);
    try {
      render(
        <HostProvider api={createHostApi(h)}>
          <App />
        </HostProvider>,
      );
      await screen.findByRole('toolbar', { name: 'Main toolbar' });
      act(() => {
        h.menu('anim.path.point.select', { nodeId: 'el_bob', relation: 'next' });
      });
      await waitFor(() => {
        expect(asked).toEqual(['motionPoint']);
      });
    } finally {
      window.removeEventListener(PROPERTIES_PAGE_EVENT, on);
    }
  });

  it('F-102 item 6: Animation › Select Current Camera asks for the Element page (the camera made current)', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok(STATE),
      'anim.camera.select': () => ok({ cameraId: 'el_cam' }),
    });
    const asked: unknown[] = [];
    const on = (e: Event) => {
      asked.push(e instanceof CustomEvent ? (e.detail as unknown) : null);
    };
    window.addEventListener(PROPERTIES_PAGE_EVENT, on);
    try {
      render(
        <HostProvider api={createHostApi(h)}>
          <App />
        </HostProvider>,
      );
      await screen.findByRole('toolbar', { name: 'Main toolbar' });
      act(() => {
        h.menu('anim.camera.select', {});
      });
      await waitFor(() => {
        expect(asked).toEqual(['element']);
      });
    } finally {
      window.removeEventListener(PROPERTIES_PAGE_EVENT, on);
    }
  });

  it("the Properties panel shows the page asked for; an agent's selection asks for none", async () => {
    const h = await mount();
    expect(selected('toolOptions')).toBe('true');
    act(() => {
      h.event('edit.selection.changed', { context: 'functionEditor', ids: ['ch_1/mp_k'] });
    });
    await new Promise((r) => setTimeout(r, 30));
    expect(selected('toolOptions')).toBe('true');
    act(() => {
      showPropertiesPage('motionPoint');
    });
    await waitFor(() => {
      expect(selected('motionPoint')).toBe('true');
    });
  });

  it("G-47 item 10: a page asked for in another window arrives; an agent's new effect asks for none", async () => {
    const h = await mount();
    act(() => {
      // What an agent's `fx.create` is to the window: the kernel's events, and no more.
      h.event('element.created', { elementIds: ['el_blur'], sceneId: 'sc_1' });
      h.event('doc.changed', { documentRev: 7, changes: [] });
    });
    await new Promise((r) => setTimeout(r, 30));
    expect(selected('toolOptions')).toBe('true');
    await act(async () => {
      await createHostApi(h).engine.propertiesPage?.('element');
    });
    await waitFor(() => {
      expect(selected('element')).toBe('true');
    });
  });

  it("the commit answer's commands tell a motion point selection", () => {
    expect(selectedMotionPoint({ commands: [{ commandId: 'anim.path.point.select', params: {} }] })).toBe(
      true,
    );
    expect(selectedMotionPoint({ commands: [{ commandId: 'anim.path.point.set', params: {} }] })).toBe(false);
    expect(selectedMotionPoint(null)).toBe(false);
  });

  it("F-138 item 2: the commit answer's commands tell a view click that made its node current", () => {
    const click = ['element.select', 'element.current.set', 'edit.selection.set'];
    const band = ['element.select', 'edit.selection.set'];
    const answer = (ids: string[]) => ({ commands: ids.map((commandId) => ({ commandId, params: {} })) });
    expect(madeNodeCurrent(answer(click))).toBe(true);
    expect(madeNodeCurrent(answer(band))).toBe(false);
    expect(madeNodeCurrent(answer(['anim.transform.set']))).toBe(false);
    expect(madeNodeCurrent(null)).toBe(false);
  });
});

// Ruling F-101 item 2 (05 line 449: "Click a motion point → select it (its properties are shown, §9.4)"): a person's
// motion point selection brings the Properties panel's Motion point page forward. Previous / Next Motion Point (an
// action) does here; the Motion tool's click does through the canvas's commit answer (the OS-form row shows it). An
// agent's selection (only the kernel's `edit.selection.changed`) changes no page.
import { act, cleanup, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { selectedMotionPoint } from './propertiesPage';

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
  it('Previous / Next Motion Point brings the Motion point page forward; an agent selection does not', async () => {
    const h = await mount();
    expect(selected('toolOptions')).toBe('true');
    act(() => {
      h.event('edit.selection.changed', { context: 'functionEditor', ids: ['ch_1/mp_k'] });
    });
    await new Promise((r) => setTimeout(r, 30));
    expect(selected('toolOptions')).toBe('true');
    act(() => {
      h.menu('anim.path.point.select', { nodeId: 'el_bob', relation: 'next' });
    });
    await waitFor(() => {
      expect(selected('motionPoint')).toBe('true');
    });
  });

  it("the commit answer's commands tell a motion point selection", () => {
    expect(selectedMotionPoint({ commands: [{ commandId: 'anim.path.point.select', params: {} }] })).toBe(true);
    expect(selectedMotionPoint({ commands: [{ commandId: 'anim.path.point.set', params: {} }] })).toBe(false);
    expect(selectedMotionPoint(null)).toBe(false);
  });
});

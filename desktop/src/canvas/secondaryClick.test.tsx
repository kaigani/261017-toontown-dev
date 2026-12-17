// A secondary click while a scene view's gesture is held ends it as Escape does (06 §3.4 of a shadow's handles; M7 C7.2b,
// design note 5 §6.3; ruling G-46 item 5): no menu opens, and the primary button's release sends nothing. The events are
// in the browser's own order: with one button down another one is told as a move whose `buttons` hold both, and the menu
// event follows the second button's release (Windows) or its press (macOS).
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';
import { noteToolFamily } from './toolFamily';

beforeAll(() => {
  // jsdom has no pointer capture.
  Object.assign(HTMLCanvasElement.prototype, {
    setPointerCapture: () => undefined,
    releasePointerCapture: () => undefined,
    hasPointerCapture: () => false,
  });
});
afterEach(() => {
  noteToolFamily('anim.tool.changed');
  cleanup();
});
// The view takes its input without a picture: no graphics device in jsdom.
vi.mock('./backend', async (original) => ({
  ...(await original<typeof import('./backend')>()),
  startRenderer: () => Promise.reject(new Error('webgl2 unavailable: a test')),
}));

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
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

async function view(type: 'camera' | 'top' | 'side') {
  const viewId = `${type}View`;
  const h = createScriptedHost({
    'app.state.get': () => ok({ ...STATE, activeView: { viewId, panelId: viewId, type } }),
    'view.list': () => ok([{ viewId, panelId: viewId, type, active: true }]),
  });
  const log: { command: string; json: Record<string, unknown> }[] = [];
  const invoke = h.invoke.bind(h);
  h.invoke = (command, args) => {
    const json =
      typeof args?.['json'] === 'string' ? (JSON.parse(args['json']) as Record<string, unknown>) : {};
    log.push({ command, json });
    return command === 'gesture_commit' ? Promise.resolve(ok({ commands: [] })) : invoke(command, args);
  };
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel={viewId} />
    </HostProvider>,
  );
  const canvas = await waitFor(() => {
    const c = document.querySelector('canvas');
    if (!c) throw new Error('no canvas');
    return c;
  });
  await act(async () => {
    await new Promise((r) => setTimeout(r, 60));
  });
  return {
    canvas,
    choose: (name: string) => {
      h.emit('engine-event', { seq: 1, name, payload: {} });
    },
    commits: () => log.filter((c) => c.command === 'gesture_commit').length,
    scene: () => log.filter((c) => c.command === 'scene_gesture').map((c) => c.json['phase']),
  };
}

const settle = () =>
  act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
const at = (x: number, button: number, buttons: number) => ({
  pointerId: 1,
  pointerType: 'mouse',
  isPrimary: true,
  clientX: x,
  clientY: 40,
  button,
  buttons,
});
const menu = () => screen.queryByRole('menu');

describe('a secondary click while a gesture is held (G-46 item 5)', () => {
  for (const type of ['camera', 'top', 'side'] as const) {
    it(`the ${type} view: told as a move with both buttons; no menu, nothing sent`, async () => {
      const v = await view(type);
      fireEvent.pointerDown(v.canvas, at(40, 0, 1));
      fireEvent.pointerMove(v.canvas, at(80, -1, 1));
      await settle();
      fireEvent.pointerMove(v.canvas, at(80, 2, 3));
      fireEvent.pointerMove(v.canvas, at(90, -1, 3));
      fireEvent.pointerMove(v.canvas, at(90, 2, 1));
      fireEvent.contextMenu(v.canvas, at(90, 2, 1));
      fireEvent.pointerMove(v.canvas, at(120, -1, 1));
      fireEvent.pointerUp(v.canvas, at(120, 0, 0));
      await settle();
      expect(menu()).toBeNull();
      expect(v.commits()).toBe(0);
      if (type !== 'camera') expect(v.scene()).toEqual(['press', 'abort']);
      // The next gesture is a whole one, and the next secondary click opens the menu.
      fireEvent.pointerDown(v.canvas, at(40, 0, 1));
      fireEvent.pointerMove(v.canvas, at(80, -1, 1));
      fireEvent.pointerUp(v.canvas, at(80, 0, 0));
      await waitFor(() => {
        expect(v.commits()).toBe(1);
      });
      fireEvent.pointerDown(v.canvas, at(80, 2, 2));
      fireEvent.pointerUp(v.canvas, at(80, 2, 0));
      fireEvent.contextMenu(v.canvas, at(80, 2, 0));
      await waitFor(() => {
        expect(menu()).not.toBeNull();
      });
    });
  }

  it('told as a press, and the menu event at once, as on macOS', async () => {
    const v = await view('top');
    fireEvent.pointerDown(v.canvas, at(40, 0, 1));
    fireEvent.pointerMove(v.canvas, at(80, -1, 1));
    fireEvent.pointerDown(v.canvas, at(80, 2, 3));
    fireEvent.contextMenu(v.canvas, at(80, 2, 3));
    fireEvent.pointerUp(v.canvas, at(80, 0, 2));
    fireEvent.pointerMove(v.canvas, at(80, -1, 2));
    await settle();
    expect(menu()).toBeNull();
    expect(v.commits()).toBe(0);
    expect(v.scene()).toEqual(['press', 'abort']);
  });

  it('the primary button first: its release, the secondary one’s, then the menu event', async () => {
    const v = await view('top');
    fireEvent.pointerDown(v.canvas, at(40, 0, 1));
    fireEvent.pointerMove(v.canvas, at(80, 2, 3));
    fireEvent.pointerMove(v.canvas, at(80, 0, 2));
    fireEvent.pointerUp(v.canvas, at(80, 2, 0));
    fireEvent.contextMenu(v.canvas, at(80, 2, 0));
    await settle();
    expect(menu()).toBeNull();
    expect(v.commits()).toBe(0);
    // A key's menu is its own.
    fireEvent.keyDown(v.canvas, { key: 'ContextMenu' });
    fireEvent.contextMenu(v.canvas, at(0, 0, 0));
    await waitFor(() => {
      expect(menu()).not.toBeNull();
    });
  });

  it('a drawing tool’s stroke in the Camera view goes on, as a pan does', async () => {
    const v = await view('camera');
    act(() => {
      v.choose('tool.active.changed');
    });
    await settle();
    fireEvent.pointerDown(v.canvas, at(40, 0, 1));
    fireEvent.pointerMove(v.canvas, at(80, 2, 3));
    fireEvent.pointerMove(v.canvas, at(90, 2, 1));
    fireEvent.contextMenu(v.canvas, at(90, 2, 1));
    fireEvent.pointerUp(v.canvas, at(120, 0, 0));
    await waitFor(() => {
      expect(v.commits()).toBe(1);
    });
    expect(menu()).toBeNull();
  });
});

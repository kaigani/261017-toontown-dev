// Cut Special on pegs or elements (05 §15; design note 10 §7): in the staging context the dialog lists the channels keyed
// on the selected nodes, all chosen; OK sends anim.channel.cut with the nodes and the channels kept, never
// edit.cutSpecial; Cancel sends nothing; another context keeps the earlier path (edit.cutSpecial itself).
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { channelLabel, keyedChannels, stagingCut } from './channelCut';

afterEach(cleanup);

const state = (focusedPanel: string) => ({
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
  focusedPanel,
  startScreenVisible: false,
});

const KEYS = {
  el_p: {
    keys: [
      { frame: 1, channels: ['rotation', 'position'] },
      { frame: 12, channels: ['scale.x'] },
    ],
  },
  el_q: { keys: [{ frame: 3, channels: ['skew'] }] },
};

async function app(context: string, focusedPanel: string, ids: string[]): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(state(focusedPanel)),
    'edit.selection.get': () => ok({ context, ids, kinds: ['element'] }),
    'anim.key.list': (p) => ok(KEYS[(p as { nodeId: keyof typeof KEYS }).nodeId]),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  await screen.findByRole('toolbar', { name: 'Main toolbar' });
  return h;
}

const boxes = () =>
  Array.from(document.querySelectorAll<HTMLInputElement>('[data-tt-id^="channelCut."][type="checkbox"]'));
const nth = (i: number) => {
  const b = boxes()[i];
  if (!b) throw new Error(`no box ${String(i)}`);
  return b;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

describe('Cut Special on pegs or elements (05 §15)', () => {
  it('the keyed channels of the selected nodes, all chosen; OK cuts the channels kept', async () => {
    const h = await app('staging', 'topView', ['el_p', 'el_q']);
    act(() => {
      h.menu('edit.cutSpecial', {});
    });
    await screen.findByRole('dialog', { name: 'Cut Channel Keys' });
    expect(boxes().map((b) => b.dataset['ttId'])).toEqual([
      'channelCut.position',
      'channelCut.rotation',
      'channelCut.scale.x',
      'channelCut.skew',
    ]);
    expect(boxes().every((b) => b.checked)).toBe(true);
    act(() => {
      fireEvent.click(nth(1));
    });
    act(() => {
      fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    });
    await waitFor(() => {
      expect(sent(h, 'anim.channel.cut')).toEqual([
        { nodeIds: ['el_p', 'el_q'], channels: ['position', 'scale.x', 'skew'] },
      ]);
    });
    expect(sent(h, 'edit.cutSpecial')).toEqual([]);
  });

  it('OK is unavailable with no channel chosen; Cancel sends nothing', async () => {
    const h = await app('staging', 'topView', ['el_q']);
    act(() => {
      h.menu('edit.cutSpecial', {});
    });
    const d = await screen.findByRole('dialog', { name: 'Cut Channel Keys' });
    act(() => {
      fireEvent.click(nth(0));
    });
    expect(screen.getByRole('button', { name: 'OK' })).toHaveProperty('disabled', true);
    act(() => {
      fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    });
    await waitFor(() => {
      expect(d.isConnected).toBe(false);
    });
    expect(sent(h, 'anim.channel.cut')).toEqual([]);
    expect(sent(h, 'edit.cutSpecial')).toEqual([]);
  });

  it('another context: edit.cutSpecial itself, no channel dialog', async () => {
    const h = await app('drawing', 'drawingView', ['st_1']);
    act(() => {
      h.menu('edit.cutSpecial', {});
    });
    await waitFor(() => {
      expect(sent(h, 'edit.cutSpecial')).toEqual([{}]);
    });
    expect(screen.queryByRole('dialog', { name: 'Cut Channel Keys' })).toBeNull();
  });

  it('the model: the order, the labels, and the context rule (the Camera view with the drawing tools is not staging)', () => {
    expect(keyedChannels([KEYS.el_q, null, KEYS.el_p, { keys: [{ channels: ['zeta', 'alpha'] }] }])).toEqual([
      'position',
      'rotation',
      'scale.x',
      'skew',
      'alpha',
      'zeta',
    ]);
    expect(channelLabel('scale.x')).toBe('Scale X');
    expect(channelLabel('blur.radius')).toBe('blur.radius');
    expect(stagingCut('staging', 'topView', false)).toBe(true);
    expect(stagingCut('staging', 'cameraView', true)).toBe(true);
    expect(stagingCut('staging', 'cameraView', false)).toBe(false);
    expect(stagingCut('timeline', 'timeline', true)).toBe(false);
  });
});

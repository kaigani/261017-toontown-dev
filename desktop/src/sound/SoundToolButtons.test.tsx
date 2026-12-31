// The Sound tools palette (01 §5.2; 07 lines 156, 369, 623, §8; M8 C8.1b, design note 7): each button's command and
// parameters, the kernel's reasons on the disabled ones, and the two switches following the kernel.
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import {
  createScriptedHost,
  DEFAULT_LAYOUT,
  NO_PROJECT_STATE,
  ok,
  type ScriptedHost,
} from '../test-support/scriptedHost';

afterEach(cleanup);

const state = (element: { id: string; name: string; type: string } | null) => ({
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
  element,
  frame: 5,
  mode: 'staging',
  startScreenVisible: false,
});
const el = (id: string): HTMLButtonElement => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLButtonElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const declared = (id: string) => JSON.parse(el(id).getAttribute('data-tt-params') ?? 'null') as unknown;

const LATER = 'This command is not implemented yet (M8 C8.2b).';
const NOT_SOUND = 'The current element is not a sound element.';

/** The kernel's answers: the Lip-sync panel waits for its part; Edit Sound needs a sound element; playback is on and
 *  scrubbing off, each completed to its next state. */
const kernel: ScriptedHost['available'] = (ref) => {
  switch (ref.commandId) {
    case 'lipsync.panel.open':
      return { enabled: false, reason: LATER };
    case 'sound.editor.open':
      return ref.params['elementId'] === 'el_snd' ? { enabled: true } : { enabled: false, reason: NOT_SOUND };
    case 'sound.playback.set':
      return { enabled: true, checked: true, params: { enabled: false } };
    case 'sound.scrubbing.set':
      return { enabled: true, checked: false, params: { enabled: true } };
    default:
      return { enabled: true };
  }
};

async function shell(element: { id: string; name: string; type: string } | null): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(state(element)),
    'workspace.get': () => {
      const layout = {
        ...DEFAULT_LAYOUT,
        toolPalettes: [{ id: 'soundTools', visible: true, floating: false }],
      };
      return ok({ ...layout, fullScreen: layout });
    },
    'sound.editor.open': () => ok({ editorId: 'sound-editor-1' }),
    'sound.playback.set': () => ok({ enabled: false }),
    'sound.scrubbing.set': () => ok({ enabled: true, effective: true }),
  });
  h.available = kernel;
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  await waitFor(() => el('soundTools.edit'));
  return h;
}

describe('the Sound tools palette (design note 7)', () => {
  it('Edit Sound opens the editor on the current sound element', async () => {
    const h = await shell({ id: 'el_snd', name: 'Dialogue', type: 'sound' });
    await waitFor(() => {
      expect(el('soundTools.edit').disabled).toBe(false);
    });
    expect(declared('soundTools.edit')).toEqual({ elementId: 'el_snd' });
    fireEvent.click(el('soundTools.edit'));
    await waitFor(() => {
      expect(sent(h, 'sound.editor.open')).toEqual([{ elementId: 'el_snd' }]);
    });
    // The Lip-sync panel is asked for with that sound element.
    expect(declared('soundTools.lipSync')).toEqual({ soundElementId: 'el_snd' });
  });

  it("shows the kernel's reasons on what cannot run", async () => {
    await shell({ id: 'el_bob', name: 'Bob', type: 'drawing' });
    await waitFor(() => {
      expect(el('soundTools.edit').title).toBe(NOT_SOUND);
    });
    expect(el('soundTools.edit').disabled).toBe(true);
    expect([el('soundTools.lipSync').disabled, el('soundTools.lipSync').title]).toEqual([true, LATER]);
    expect(declared('soundTools.lipSync')).toEqual({});
  });

  it('Import Sound makes a new sound element even with one current (07 §3, §4.1)', async () => {
    const h = await shell({ id: 'el_snd', name: 'Dialogue', type: 'sound' });
    h.picked = 'C:/s/take.wav';
    await waitFor(() => {
      expect(el('soundTools.import').disabled).toBe(false);
    });
    // The scene named: the kernel makes a new element instead of filling the current sound element.
    expect(declared('soundTools.import')).toEqual({ sceneId: 'sc_1' });
    fireEvent.click(el('soundTools.import'));
    await waitFor(() => {
      expect(sent(h, 'sound.import')).toEqual([{ sceneId: 'sc_1', path: 'C:/s/take.wav' }]);
    });
  });

  it("the switches show the kernel's state and send its next one", async () => {
    const h = await shell(null);
    await waitFor(() => {
      expect(el('soundTools.playback').getAttribute('aria-pressed')).toBe('true');
    });
    expect(el('soundTools.scrubbing').getAttribute('aria-pressed')).toBe('false');
    expect(declared('soundTools.playback')).toEqual({ enabled: false });
    fireEvent.click(el('soundTools.playback'));
    fireEvent.click(el('soundTools.scrubbing'));
    await waitFor(() => {
      expect(sent(h, 'sound.playback.set')).toEqual([{ enabled: false }]);
      expect(sent(h, 'sound.scrubbing.set')).toEqual([{ enabled: true }]);
    });
  });
});

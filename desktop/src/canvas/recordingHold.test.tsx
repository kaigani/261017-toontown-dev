// Ruling F-90 (05 line 1056: "During a recording other scene interaction is blocked"): while a recording's press is held,
// a bound key does not run (no frame step, no tool change, nothing sent to the keymap); once the press ends, the same
// key runs again. The canvas's own Escape is not the keymap's (it cancels the recording: the OS-form row shows it).
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';
import { recordingHeld, setRecordingHeld } from './recordingHold';

afterEach(() => {
  setRecordingHeld(false);
  cleanup();
});

const OPEN = {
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

describe('a held recording holds back the key bindings (F-90)', () => {
  it('a bound frame-step key runs before and after the hold, never during it', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok(OPEN),
      'keymap.list': () =>
        ok([{ commandId: 'app.frame.move', keys: 'Enter', context: 'global', isDefault: true }]),
    });
    h.keys['Enter'] = { outcome: 'command', commandId: 'app.frame.move', params: { direction: 'next' } };
    render(
      <HostProvider api={createHostApi(h)}>
        <App />
      </HostProvider>,
    );
    await screen.findByRole('toolbar', { name: 'Main toolbar' });
    await waitFor(() => {
      expect(h.sent.some((s) => s.command === 'keymap.list')).toBe(true);
    });
    const steps = () => h.sent.filter((s) => s.command === 'app.frame.move' && !s.dryRun).length;

    fireEvent.keyDown(document.body, { key: 'Enter', code: 'Enter' });
    await waitFor(() => {
      expect(steps()).toBe(1);
    });

    setRecordingHeld(true);
    expect(recordingHeld()).toBe(true);
    // Held: the key's default is prevented (it reaches no browser behaviour either) and nothing runs.
    expect(fireEvent.keyDown(document.body, { key: 'Enter', code: 'Enter' })).toBe(false);
    await new Promise((r) => setTimeout(r, 30));
    expect(steps()).toBe(1);

    setRecordingHeld(false);
    fireEvent.keyDown(document.body, { key: 'Enter', code: 'Enter' });
    await waitFor(() => {
      expect(steps()).toBe(2);
    });
  });
});

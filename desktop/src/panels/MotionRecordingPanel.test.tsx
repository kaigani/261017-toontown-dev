// The Motion recording panel (05 §14.2; design note 10 §6): the options read from the kernel; each commit one
// anim.record.options.set; the kernel's announcement (anim.display.changed, option "recording") reads them again, so an
// agent's change shows; another display option's announcement reads nothing.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { parseRecordOptions } from './recordingModel';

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
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

let current = { captureSpeed: 1, smoothness: 50, autoExtendExposure: true };

function mount(): ScriptedHost {
  current = { captureSpeed: 1, smoothness: 50, autoExtendExposure: true };
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'anim.record.options.get': () => ok(current),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="motionRecording" />
    </HostProvider>,
  );
  return h;
}

const input = (id: string) => {
  const e = document.querySelector(`[data-tt-id="motionRecording.${id}"]`);
  if (!(e instanceof HTMLInputElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const reads = (h: ScriptedHost) => h.sent.filter((s) => s.command === 'anim.record.options.get').length;

describe('the Motion recording panel (05 §14.2)', () => {
  it("shows the kernel's options and commits a typed capture speed as one set", async () => {
    const h = mount();
    await waitFor(() => {
      expect(input('captureSpeed').value).toBe('1');
    });
    expect(input('smoothness').value).toBe('50');
    expect(input('autoExtend').checked).toBe(true);
    act(() => {
      fireEvent.focus(input('captureSpeed'));
      fireEvent.change(input('captureSpeed'), { target: { value: '2.5' } });
      fireEvent.keyDown(input('captureSpeed'), { key: 'Enter' });
    });
    await waitFor(() => {
      expect(sent(h, 'anim.record.options.set')).toEqual([{ captureSpeed: 2.5 }]);
    });
  });

  it('the checkbox sends the other state; the shown state follows the kernel', async () => {
    const h = mount();
    await waitFor(() => {
      expect(input('autoExtend').checked).toBe(true);
    });
    act(() => {
      fireEvent.click(input('autoExtend'));
    });
    await waitFor(() => {
      expect(sent(h, 'anim.record.options.set')).toEqual([{ autoExtendExposure: false }]);
    });
  });

  it("reads again on the kernel's recording announcement (an agent's change shows), not on another option's", async () => {
    const h = mount();
    await waitFor(() => {
      expect(input('smoothness').value).toBe('50');
    });
    const before = reads(h);
    act(() => {
      h.event('anim.display.changed', { option: 'frameMarkers', value: false });
    });
    await new Promise((r) => setTimeout(r, 20));
    expect(reads(h)).toBe(before);
    current = { ...current, smoothness: 20 };
    act(() => {
      h.event('anim.display.changed', { option: 'recording', value: current });
    });
    await waitFor(() => {
      expect(input('smoothness').value).toBe('20');
    });
    expect(screen.getByText(/Extend the animated drawings/)).toBeTruthy();
  });

  it('parses the answer, and refuses one missing a member', () => {
    expect(parseRecordOptions({ captureSpeed: 2, smoothness: 0, autoExtendExposure: false })).toEqual({
      captureSpeed: 2,
      smoothness: 0,
      autoExtendExposure: false,
    });
    expect(parseRecordOptions({ captureSpeed: 2, smoothness: 0 })).toBeNull();
    expect(parseRecordOptions(null)).toBeNull();
  });
});

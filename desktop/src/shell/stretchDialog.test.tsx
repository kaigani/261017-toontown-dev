// Animation › Stretch… (05 §8.4; design note 4 §3.8; D-44; M6 C6.1b): the dialog opens on the current element's span
// (a looped node's cycle length, else its duration), the window behind it inert; OK sends `anim.stretch.apply` while
// the dialog stays open (E-85): taken, it closes; refused, it stays with the value and the reason under the field
// (E-53). Cancel and Escape send nothing.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import {
  createScriptedHost,
  fail,
  NO_PROJECT_STATE,
  ok,
  type ScriptedHost,
} from '../test-support/scriptedHost';

afterEach(cleanup);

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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 48 },
  frame: 1,
  element: { id: 'el_peg', name: 'Bob-P', type: 'peg' },
  mode: 'staging',
  startScreenVisible: false,
};

async function opened(cycle: number | null): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(OPEN),
    'element.get': () => ok({ id: 'el_peg', name: 'Bob-P', elementType: 'peg', duration: 30, loops: 1 }),
    'anim.node.get': () =>
      ok({ id: 'el_peg', kind: 'peg', loop: { loops: cycle ? 3 : 1, cycleLength: cycle } }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  await screen.findByRole('toolbar', { name: 'Main toolbar' });
  // The window has read the current element before the menu item runs.
  await waitFor(() => {
    expect(h.sent.some((s) => s.command === 'app.state.get')).toBe(true);
  });
  act(() => {
    h.menu('anim.stretch.apply', {});
  });
  await waitFor(() => {
    expect(document.querySelector('[data-tt-id="animStretch.value"]')).not.toBeNull();
  });
  // The dialog is modal once its passive effect has run: the window behind it inert (M5's lesson).
  await waitFor(() => {
    expect(document.querySelector('[inert]')).not.toBeNull();
  });
  return h;
}

const field = () => document.querySelector<HTMLInputElement>('[data-tt-id="animStretch.value"]');
const sent = (h: ScriptedHost) =>
  h.sent.filter((s) => s.command === 'anim.stretch.apply' && !s.dryRun).map((s) => s.params);

function typeValue(text: string) {
  const f = field();
  if (!f) throw new Error('no field');
  act(() => {
    fireEvent.change(f, { target: { value: text } });
    fireEvent.blur(f);
  });
}

function ok_() {
  const b = document.querySelector<HTMLButtonElement>('[data-tt-id="animStretch.submit"]');
  if (!b) throw new Error('no OK');
  act(() => {
    b.click();
  });
}

describe('the Stretch dialog', () => {
  it('starts at the duration, sends the new one on OK and closes when it is taken', async () => {
    const h = await opened(null);
    expect(field()?.value).toBe('30');
    typeValue('23');
    ok_();
    await waitFor(() => {
      expect(sent(h)).toEqual([{ nodeId: 'el_peg', duration: 23 }]);
    });
    await waitFor(() => {
      expect(field()).toBeNull();
    });
  });

  it("a looped node's dialog starts at its cycle length", async () => {
    await opened(12);
    expect(field()?.value).toBe('12');
  });

  it('a refused value keeps the dialog open with the value and the reason; a corrected one is taken', async () => {
    const h = await opened(null);
    let refuse = true;
    h.handlers['anim.stretch.apply'] = (p) =>
      refuse
        ? fail('anim.valueOutOfRange', 'the duration must be 1 to 100000 frames', { pointer: '/duration' })
        : ok({ nodeId: p['nodeId'], movedKeys: 1, mergedKeys: 0 });
    typeValue('40');
    ok_();
    await waitFor(() => {
      expect(document.body.textContent).toContain('the duration must be 1 to 100000 frames');
    });
    expect(field()?.value).toBe('40');
    refuse = false;
    typeValue('41');
    ok_();
    await waitFor(() => {
      expect(field()).toBeNull();
    });
    expect(sent(h)).toEqual([
      { nodeId: 'el_peg', duration: 40 },
      { nodeId: 'el_peg', duration: 41 },
    ]);
  });

  it('Escape closes it and sends nothing', async () => {
    const h = await opened(null);
    const f = field();
    if (!f) throw new Error('no field');
    act(() => {
      fireEvent.keyDown(f, { key: 'Escape', code: 'Escape' });
    });
    await waitFor(() => {
      expect(field()).toBeNull();
    });
    expect(sent(h)).toEqual([]);
  });
});

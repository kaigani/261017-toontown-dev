// The agent indicator's popover (ruling G-39 item 3): a greatest width with each activity line whole in its title, and
// Escape, which closes it and gives the focus back to its toggle.
import { readFileSync } from 'node:fs';

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';

afterEach(cleanup);

const LONG = `render.range.run`;

async function opened() {
  const h = createScriptedHost({
    'app.state.get': () => ok({ ...NO_PROJECT_STATE, startScreenVisible: false }),
    'agent.server.status': () =>
      ok({ enabled: true, sessions: [{ sessionId: 's1', client: 'mcp-client', policy: 'assist' }] }),
    'agent.activity.list': () =>
      ok([{ seq: 1, commandId: LONG, params: {}, status: `refused: ${'a long reason '.repeat(20)}` }]),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  const toggle = await waitFor(() => {
    const b = document.querySelector<HTMLButtonElement>('[data-tt-id="agent.toggle"]');
    if (!b) throw new Error('no toggle');
    return b;
  });
  fireEvent.click(toggle);
  const popover = await screen.findByRole('dialog', { name: 'Agent sessions' });
  return { toggle, popover };
}

const isOpen = () => document.querySelector('[data-tt-id="agent.popover"]') !== null;

describe('the agent popover (G-39 item 3)', () => {
  it('has a greatest width, and an activity line cut by it is whole in its title', async () => {
    const { popover } = await opened();
    const line = await waitFor(() => {
      const e = popover.querySelector<HTMLElement>('.activity-entry');
      if (!e) throw new Error('no activity line');
      return e;
    });
    expect(line.title).toBe(line.textContent);
    expect(line.title).toContain('a long reason');

    const css = readFileSync('src/styles.css', 'utf8').replace(/\r/g, '');
    const rule = (name: string) => css.split(`\n.${name} {`)[1]?.split('}')[0] ?? '';
    expect(rule('agent-popover')).toMatch(/\n {2}width: 360px;\n {2}max-width: calc\(100vw - 8px\);/);
    expect(rule('activity-entry')).toMatch(/text-overflow: ellipsis;/);
    expect(rule('activity-entry')).toMatch(/white-space: nowrap;/);
  });

  it('closes at Escape from its toggle and from inside, and the focus is on the toggle', async () => {
    const { toggle, popover } = await opened();
    expect(document.activeElement).toBe(toggle);
    fireEvent.keyDown(toggle, { key: 'Escape' });
    expect(isOpen()).toBe(false);
    expect(document.activeElement).toBe(toggle);
    expect(popover.isConnected).toBe(false);

    fireEvent.click(toggle);
    const pause = document.querySelector<HTMLButtonElement>('[data-tt-id="agent.s1.pause"]');
    if (!pause) throw new Error('no Pause');
    pause.focus();
    let heard = 0;
    const on = () => (heard += 1);
    window.addEventListener('keydown', on);
    fireEvent.keyDown(pause, { key: 'Escape' });
    window.removeEventListener('keydown', on);
    expect(isOpen()).toBe(false);
    expect(document.activeElement).toBe(toggle);
    expect(heard).toBe(0);
  });

  it('leaves Escape alone elsewhere', async () => {
    await opened();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(isOpen()).toBe(true);
  });
});

// The static light table panel (04 §15; ruling E-57): its items with their controls, the drag that reorders, the
// item context.
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';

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
const ITEMS = [
  {
    itemId: 'lt_1',
    elementId: 'el_bob',
    drawingId: 'dr_1',
    label: '1 in Bob',
    visible: true,
    placement: 'under',
  },
  {
    itemId: 'lt_2',
    elementId: 'el_bob',
    drawingId: 'dr_2',
    label: '2 in Bob',
    visible: false,
    placement: 'over',
  },
];

async function mounted(): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'xsheet.exposures.get': () =>
      ok({ sceneId: 'sc_1', rev: 1, sceneLength: 24, from: 1, to: 60, columns: [] }),
    'xsheet.lightTable.list': () => ok({ items: ITEMS }),
    xsheet_view_read: () => ({
      thumbnails: false,
      exposureText: false,
      elementNames: false,
      notes: true,
      elementList: false,
      lightTable: true,
      toolbar: true,
      columnWidths: {},
    }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="xsheet" />
    </HostProvider>,
  );
  await waitFor(() => {
    expect(document.querySelector('[data-tt-id="xsheet.lightTable.lt_2"]')).not.toBeNull();
  });
  return h;
}

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command).map((s) => s.params);

describe('the static light table panel', () => {
  it('shows each item with its label; visibility and over/under send their next state', async () => {
    const h = await mounted();
    expect(el('xsheet.lightTable.lt_1.label').textContent).toBe('1 in Bob');
    fireEvent.click(el('xsheet.lightTable.lt_1.visible'));
    fireEvent.click(el('xsheet.lightTable.lt_2.placement'));
    await waitFor(() => {
      expect(sent(h, 'xsheet.lightTable.set')).toEqual([
        { itemIds: ['lt_1'], visible: false },
        { itemIds: ['lt_2'], placement: 'under' },
      ]);
    });
  });

  it('a drag sends one xsheet.lightTable.move at release with the place it lands', async () => {
    const h = await mounted();
    const item = el('xsheet.lightTable.lt_1');
    fireEvent.pointerDown(item, { button: 0, buttons: 1, clientX: 5, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(item, { buttons: 1, clientX: 5, clientY: 36, pointerId: 1 });
    expect(sent(h, 'xsheet.lightTable.move')).toEqual([]);
    fireEvent.pointerUp(item, { button: 0, clientX: 5, clientY: 36, pointerId: 1 });
    await waitFor(() => {
      expect(sent(h, 'xsheet.lightTable.move')).toEqual([{ itemId: 'lt_1', index: 1 }]);
    });
  });

  it('a drag whose order changed meanwhile is refused and sends nothing (ruling E-82 item 4)', async () => {
    const h = await mounted();
    const item = el('xsheet.lightTable.lt_1');
    fireEvent.pointerDown(item, { button: 0, buttons: 1, clientX: 5, clientY: 10, pointerId: 1 });
    // An agent reorders the items while the person holds one.
    h.handlers['xsheet.lightTable.list'] = () => ok({ items: [ITEMS[1], ITEMS[0]] });
    fireEvent.pointerMove(item, { buttons: 1, clientX: 5, clientY: 36, pointerId: 1 });
    fireEvent.pointerUp(item, { button: 0, clientX: 5, clientY: 36, pointerId: 1 });
    await waitFor(() => {
      expect(h.sent.filter((x) => x.command === 'xsheet.lightTable.list').length).toBeGreaterThan(1);
    });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(sent(h, 'xsheet.lightTable.move')).toEqual([]);
  });

  it('a changed order that loses the capture during a drag says the refusal (ruling E-86 item 1)', async () => {
    const lines: string[] = [];
    const on = (e: Event) => {
      lines.push((e as CustomEvent<{ text?: string } | null>).detail?.text ?? '');
    };
    window.addEventListener('tt-status-line', on);
    try {
      const h = await mounted();
      fireEvent.pointerDown(el('xsheet.lightTable.lt_1'), {
        button: 0,
        buttons: 1,
        clientX: 5,
        clientY: 10,
        pointerId: 1,
      });
      h.handlers['xsheet.lightTable.list'] = () => ok({ items: [ITEMS[1], ITEMS[0]] });
      h.event('xsheet.lightTable.changed', {});
      await waitFor(() => {
        const ids = [...document.querySelectorAll('[data-item-id]')].map(
          (e) => (e as HTMLElement).dataset['itemId'],
        );
        expect(ids).toEqual(['lt_2', 'lt_1']);
      });
      fireEvent.lostPointerCapture(el('xsheet.lightTable.lt_1'), { pointerId: 1 });
      await waitFor(() => {
        expect(lines.some((l) => l.includes('changed meanwhile'))).toBe(true);
      });
      expect(sent(h, 'xsheet.lightTable.move')).toEqual([]);
    } finally {
      window.removeEventListener('tt-status-line', on);
    }
  });

  it("an item's context deletes it; the panel commands are on it too", async () => {
    const h = await mounted();
    fireEvent.contextMenu(el('xsheet.lightTable.lt_2'), { clientX: 10, clientY: 10 });
    await waitFor(() => {
      expect(
        document.querySelector('[data-tt-id="xsheet.lightTableItemMenu.xsheet.lightTable.overlayAll"]'),
      ).not.toBeNull();
    });
    const del = await waitFor(() => {
      const b = el('xsheet.lightTableItemMenu.xsheet.lightTable.item.delete');
      if (b.getAttribute('aria-disabled') === 'true') throw new Error('not enabled');
      return b;
    });
    fireEvent.click(del);
    await waitFor(() => {
      expect(sent(h, 'xsheet.lightTable.remove')).toEqual([{ itemIds: ['lt_2'] }]);
    });
  });
});

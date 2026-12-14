// The Colour panel (03 §2; M7 design note 3 §3): the palette, style and swatches read from the kernel; a click makes a
// swatch current, then recolours the drawing selection when it holds objects (two commands); a double-click opens the
// editor; a drag sends one move at the drop, a drop on its own place is a click; the names toggle sends the kernel's
// completed state; an event re-reads only what it changed; a 10,000-swatch palette mounts only its visible rows.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { ROW_HEIGHT } from './swatchLayout';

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
  mode: 'drawing',
  startScreenVisible: false,
  selection: { context: 'global', ids: [] as string[], kinds: [] as string[] },
};

const solid = (id: string, name: string, rgba: string) => ({
  colourId: id,
  type: 'swatch',
  rev: 1,
  name,
  kind: 'solid',
  deformable: false,
  values: { sty_day: { rgba }, sty_night: { rgba: '#000000FF' } },
});

function palette(count = 3) {
  const names = ['Skin', 'Ink', 'Sky'];
  return {
    id: 'pal_1',
    type: 'palette',
    rev: 1,
    name: 'Main',
    styles: [
      { id: 'sty_day', name: 'Day' },
      { id: 'sty_night', name: 'Night' },
    ],
    swatches: Array.from({ length: count }, (_, i) =>
      solid(`col_${String(i)}`, names[i] ?? `New ${String(i)}`, '#FF0000FF'),
    ),
    hidden: false,
  };
}

let swatchCount = 3;
let state: typeof STATE = STATE;

function mount(): ScriptedHost {
  const h = createScriptedHost({
    'app.state.get': () => ok(state),
    'colour.palette.list': () =>
      ok({
        palettes: [
          {
            id: 'pal_1',
            name: 'Main',
            hidden: false,
            styles: [
              { id: 'sty_day', name: 'Day' },
              { id: 'sty_night', name: 'Night' },
            ],
            swatchCount,
          },
          {
            id: 'pal_2',
            name: 'Effects',
            hidden: false,
            styles: [{ id: 'sty_fx', name: 'Default' }],
            swatchCount: 0,
          },
        ],
        currentPaletteId: 'pal_1',
      }),
    'colour.palette.get': () => ok(palette(swatchCount)),
    'colour.current.get': () =>
      ok({ paletteId: 'pal_1', colourId: 'col_0', styleId: 'sty_day', swatch: null }),
    'colour.sceneStyles.get': () => ok({ sceneId: 'sc_1', styles: { pal_1: 'sty_day', pal_2: 'sty_fx' } }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="colour" />
    </HostProvider>,
  );
  return h;
}

const swatchEl = (id: string) => {
  const e = document.querySelector(`[data-tt-id="colour.swatch.${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no swatch ${id}`);
  return e;
};
const selectEl = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLSelectElement)) throw new Error(`no list ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const reads = (h: ScriptedHost, command: string) => h.sent.filter((s) => s.command === command).length;

describe('the Colour panel (03 §2)', () => {
  it("shows the kernel's palettes, styles and swatches, the current one selected", async () => {
    swatchCount = 3;
    state = STATE;
    mount();
    await waitFor(() => {
      expect(swatchEl('col_2').getAttribute('data-tt-label')).toBe('Sky');
    });
    expect(swatchEl('col_0').getAttribute('aria-selected')).toBe('true');
    const pal = selectEl('colour.palette');
    expect([...pal.options].map((o) => o.text)).toEqual(['Main', 'Effects']);
    expect(pal.value).toBe('pal_1');
    const sty = selectEl('colour.style');
    expect([...sty.options].map((o) => o.getAttribute('data-tt-command'))).toEqual([
      'colour.style.select',
      'colour.style.select',
    ]);
    expect(sty.value).toBe('sty_day');
  });

  it('a click makes the swatch current; with objects selected it recolours them too', async () => {
    swatchCount = 3;
    state = STATE;
    const h = mount();
    await waitFor(() => swatchEl('col_1'));
    act(() => {
      fireEvent.pointerDown(swatchEl('col_1'), { button: 0, clientX: 5, clientY: ROW_HEIGHT + 5 });
      fireEvent.pointerUp(swatchEl('col_1'), { button: 0, clientX: 5, clientY: ROW_HEIGHT + 5 });
    });
    await waitFor(() => {
      expect(sent(h, 'colour.current.set')).toEqual([{ colourId: 'col_1' }]);
    });
    expect(sent(h, 'colour.selection.apply')).toEqual([]);

    cleanup();
    state = { ...STATE, selection: { context: 'drawing', ids: ['obj_1'], kinds: ['zone'] } };
    const h2 = mount();
    await waitFor(() => swatchEl('col_2'));
    act(() => {
      fireEvent.pointerDown(swatchEl('col_2'), { button: 0, clientX: 5, clientY: 2 * ROW_HEIGHT + 5 });
      fireEvent.pointerUp(swatchEl('col_2'), { button: 0, clientX: 5, clientY: 2 * ROW_HEIGHT + 5 });
    });
    await waitFor(() => {
      expect(sent(h2, 'colour.selection.apply')).toEqual([{ colourId: 'col_2' }]);
    });
    expect(sent(h2, 'colour.current.set')).toEqual([{ colourId: 'col_2' }]);
  });

  it('a double-click opens the editor; a drag sends one move at the drop', async () => {
    swatchCount = 3;
    state = STATE;
    const h = mount();
    await waitFor(() => swatchEl('col_0'));
    act(() => {
      fireEvent.doubleClick(swatchEl('col_1'));
    });
    await waitFor(() => {
      expect(sent(h, 'colour.editor.open')).toEqual([{ colourId: 'col_1' }]);
    });
    act(() => {
      fireEvent.pointerDown(swatchEl('col_0'), { button: 0, clientX: 5, clientY: 5 });
      fireEvent.pointerMove(swatchEl('col_0'), { clientX: 5, clientY: 2 * ROW_HEIGHT + 5 });
      fireEvent.pointerUp(swatchEl('col_0'), { button: 0, clientX: 5, clientY: 2 * ROW_HEIGHT + 5 });
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.move')).toEqual([{ colourId: 'col_0', index: 2 }]);
    });
    expect(sent(h, 'colour.current.set')).toEqual([]);
  });

  it('an edit re-reads the shown palette only; a new swatch in another palette re-reads the list only', async () => {
    swatchCount = 3;
    state = STATE;
    const h = mount();
    await waitFor(() => swatchEl('col_2'));
    await new Promise((r) => setTimeout(r, 20));
    const [list, pal, cur] = [
      reads(h, 'colour.palette.list'),
      reads(h, 'colour.palette.get'),
      reads(h, 'colour.current.get'),
    ];
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_1', colourId: 'col_1', change: 'edited' });
    });
    await waitFor(() => {
      expect(reads(h, 'colour.palette.get')).toBe(pal + 1);
    });
    expect(reads(h, 'colour.palette.list')).toBe(list);
    expect(reads(h, 'colour.current.get')).toBe(cur);
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_2', colourId: 'col_x', change: 'created' });
    });
    await waitFor(() => {
      expect(reads(h, 'colour.palette.list')).toBe(list + 1);
    });
    expect(reads(h, 'colour.palette.get')).toBe(pal + 1);
  });

  it('mounts only the visible rows of a 10,000-swatch palette (G-6)', async () => {
    swatchCount = 10_000;
    state = STATE;
    mount();
    await waitFor(() => swatchEl('col_0'));
    const mounted = document.querySelectorAll('[data-tt-id^="colour.swatch.col_"]').length;
    expect(mounted).toBeGreaterThan(10);
    expect(mounted).toBeLessThan(40);
  });
});

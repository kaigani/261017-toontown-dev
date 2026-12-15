// The Colour panel (03 §2; M7 design note 3 §3): the palette, style and swatches read from the kernel; a click makes a
// swatch current, then recolours the drawing selection when it holds objects (two commands); a double-click opens the
// editor; a drag sends one move at the drop, a drop on its own place is a click; the names toggle sends the kernel's
// completed state; an event re-reads only what it changed; a 10,000-swatch palette mounts only its visible rows. The
// list queries (design note 3 §3.6): the chips draw the style the swatch list answers, the style options name their
// scenes, a rested pointer counts a swatch's uses.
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
/** The style `colour.swatch.list` answers for the current scene. */
let listStyle = 'sty_day';
/** `colour.usage.list`'s answer for a colour. */
let usage: (colourId: string) => unknown = () => ok({ uses: [], pens: [], total: 0 });

/** `colour.swatch.list`'s answer: the palette's swatches with their values in `listStyle`. */
function swatchList(count: number) {
  const p = palette(count);
  return {
    paletteId: p.id,
    styleId: listStyle,
    swatches: p.swatches.map((s, index) => ({
      colourId: s.colourId,
      name: s.name,
      kind: s.kind,
      index,
      deformable: s.deformable,
      value: s.values[listStyle as 'sty_day'],
    })),
  };
}

/** `colour.swatch.get`'s answer: the swatch asked for under this name, at this place and document revision. */
let oneSwatch: { index: number; name: string; rev?: number } = { index: 0, name: '' };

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
    'colour.swatch.list': () => ok(swatchList(swatchCount)),
    'colour.swatch.get': (p) => {
      const s = palette(swatchCount).swatches.find((x) => x.colourId === p['colourId']);
      return {
        ...(ok({
          paletteId: 'pal_1',
          index: oneSwatch.index,
          swatch: { ...s, name: oneSwatch.name },
        }) as Record<string, unknown>),
        documentRev: oneSwatch.rev ?? 1,
      };
    },
    'colour.style.list': () =>
      ok({
        styles: [
          { id: 'sty_day', name: 'Day', index: 0, sceneIds: ['sc_1'] },
          { id: 'sty_night', name: 'Night', index: 1, sceneIds: [] },
        ],
      }),
    'colour.usage.list': (p) => usage(String(p['colourId'])),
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

  it('an edit reads that swatch alone, not its palette; a new swatch elsewhere re-reads the list only', async () => {
    swatchCount = 3;
    state = STATE;
    const h = mount();
    await waitFor(() => swatchEl('col_2'));
    await new Promise((r) => setTimeout(r, 20));
    const [list, pal, cur] = [
      reads(h, 'colour.palette.list'),
      reads(h, 'colour.swatch.list'),
      reads(h, 'colour.current.get'),
    ];
    oneSwatch = { index: 1, name: 'Edited' };
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_1', colourId: 'col_1', change: 'edited' });
    });
    await waitFor(() => {
      expect(swatchEl('col_1').textContent).toContain('Edited');
    });
    expect(sent(h, 'colour.swatch.get')).toEqual([{ colourId: 'col_1' }]);
    expect(reads(h, 'colour.swatch.list')).toBe(pal);
    expect(reads(h, 'colour.palette.list')).toBe(list);
    expect(reads(h, 'colour.current.get')).toBe(cur);
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_2', colourId: 'col_x', change: 'created' });
    });
    await waitFor(() => {
      expect(reads(h, 'colour.palette.list')).toBe(list + 1);
    });
    expect(reads(h, 'colour.swatch.list')).toBe(pal);
    // No texture in the palette: no thumbnails are asked for.
    expect(reads(h, 'colour.palette.get')).toBe(0);
  });

  it('a move reads that swatch and puts it in its place; an answer of a later revision reads the palette', async () => {
    swatchCount = 3;
    state = STATE;
    const h = mount();
    await waitFor(() => swatchEl('col_2'));
    await new Promise((r) => setTimeout(r, 20));
    const pal = reads(h, 'colour.swatch.list');
    const order = () =>
      [...document.querySelectorAll('[data-tt-id^="colour.swatch.col_"]')].map((e) =>
        e.getAttribute('data-tt-id'),
      );
    const moved = (rev: number) => {
      act(() => {
        h.event('doc.changed', { documentRev: rev });
        h.event('colour.swatch.changed', { paletteId: 'pal_1', colourId: 'col_2', change: 'moved' });
      });
    };
    oneSwatch = { index: 0, name: 'Moved', rev: 7 };
    moved(7);
    await waitFor(() => {
      expect(order()).toEqual(['colour.swatch.col_2', 'colour.swatch.col_0', 'colour.swatch.col_1']);
    });
    expect(reads(h, 'colour.swatch.list')).toBe(pal);
    // The answer is of revision 9: another change moved the places since, so the palette is read whole.
    oneSwatch = { index: 1, name: 'Moved', rev: 9 };
    moved(8);
    await waitFor(() => {
      expect(reads(h, 'colour.swatch.list')).toBe(pal + 1);
    });
  });

  it('draws the style the swatch list answers, not one the window joins itself (design note 3 §3.6)', async () => {
    swatchCount = 3;
    state = STATE;
    // The scene-style read says Day; the kernel's list resolves Night (an agent's style change it has not yet seen).
    listStyle = 'sty_night';
    try {
      mount();
      await waitFor(() => {
        expect(swatchEl('col_0').querySelector<HTMLElement>('.chip')?.style.background).toContain(
          'rgba(0, 0, 0',
        );
      });
      expect(swatchEl('col_0').querySelector<HTMLElement>('.chip')?.style.background).not.toContain(
        'rgba(255, 0, 0',
      );
    } finally {
      listStyle = 'sty_day';
    }
  });

  it('each style option names how many scenes use it (colour.style.list)', async () => {
    swatchCount = 3;
    state = STATE;
    const h = mount();
    await waitFor(() => {
      expect([...selectEl('colour.style').options].map((o) => o.title)).toEqual([
        'Used by 1 scene',
        'Not used by a scene',
      ]);
    });
    expect(h.sent.find((x) => x.command === 'colour.style.list')?.params).toEqual({ paletteId: 'pal_1' });
  });

  it('a pointer resting on a swatch counts its uses; leaving drops the line and a late answer', async () => {
    swatchCount = 3;
    state = STATE;
    const held: ((v: unknown) => void)[] = [];
    usage = (colourId) =>
      new Promise((resolve) => {
        held.push(() => {
          resolve(
            colourId === 'col_1'
              ? ok({
                  uses: [
                    { colourId, drawingId: 'dr_1', zones: 2, lines: 0, brushStrokes: 0, texts: 0 },
                    { colourId, drawingId: 'dr_2', zones: 1, lines: 0, brushStrokes: 0, texts: 0 },
                  ],
                  pens: [],
                  total: 3,
                })
              : ok({ uses: [], pens: [], total: 0 }),
          );
        });
      });
    try {
      const h = mount();
      await waitFor(() => swatchEl('col_2'));
      const line = () => document.querySelector('[data-tt-id="colour.usage"]')?.textContent ?? '';
      act(() => {
        fireEvent.pointerEnter(swatchEl('col_1'));
      });
      // Nothing is asked before the pointer has rested.
      await new Promise((r) => setTimeout(r, 300));
      expect(reads(h, 'colour.usage.list')).toBe(0);
      await waitFor(() => {
        expect(line()).toBe('Counting uses of Ink…');
      });
      expect(sent(h, 'colour.usage.list')).toEqual([{ colourId: 'col_1' }]);
      act(() => {
        held.shift()?.(null);
      });
      await waitFor(() => {
        expect(line()).toBe('Ink: 3 uses in 2 drawings');
      });

      // Another swatch: its count runs, the pointer leaves, and its late answer is dropped.
      act(() => {
        fireEvent.pointerLeave(swatchEl('col_1'));
        fireEvent.pointerEnter(swatchEl('col_2'));
      });
      expect(line()).toBe('');
      await waitFor(() => {
        expect(line()).toBe('Counting uses of Sky…');
      });
      act(() => {
        fireEvent.pointerLeave(swatchEl('col_2'));
      });
      expect(line()).toBe('');
      await act(async () => {
        held.shift()?.(null);
        await new Promise((r) => setTimeout(r, 20));
      });
      expect(line()).toBe('');
    } finally {
      usage = () => ok({ uses: [], pens: [], total: 0 });
    }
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

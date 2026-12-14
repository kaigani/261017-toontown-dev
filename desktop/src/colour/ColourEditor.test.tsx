// M7 design note 3 §4.2 (ruling G-5, the reduced form), through the editor's own window: a value control changes the
// pending value and relays it, writing nothing to the kernel; OK closes through the kernel, whose notice commits what is
// shown and relays null (condition 2); Cancel relays null and sends nothing; a re-target commits first; a change
// elsewhere that changes the edited value drops the edit with a line, and one that leaves it (a rename) keeps it
// (condition 3); a typed component outside its range is clamped.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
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
  mode: 'drawing',
  startScreenVisible: false,
};

const TARGET = { paletteId: 'pal_1', colourId: 'col_skin', styleId: 'sty_day' };

/** The kernel as the editor sees it: the swatches' values, the editor's open and close notices. */
function mount() {
  const values: Record<string, string> = { col_skin: '#F2D3B4FF', col_sky: '#87CEEBFF' };
  const names: Record<string, string> = { col_skin: 'Skin', col_sky: 'Sky' };
  const swatch = (c: string) => ({
    colourId: c,
    name: names[c] ?? c,
    kind: 'solid',
    deformable: false,
    values: { sty_day: { rgba: values[c] ?? '#000000FF' } },
  });
  const h: ScriptedHost = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'colour.swatch.get': (p) => {
      const c = String(p['colourId']);
      return ok({ paletteId: 'pal_1', index: 0, swatch: swatch(c), resolved: { rgba: values[c] } });
    },
    'colour.swatch.set': (p) => {
      const c = String(p['colourId']);
      if (typeof p['rgba'] === 'string') values[c] = p['rgba'];
      if (typeof p['name'] === 'string') names[c] = p['name'];
      queueMicrotask(() => {
        h.event('colour.swatch.changed', {
          paletteId: 'pal_1',
          colourId: c,
          styleId: 'sty_day',
          change: 'edited',
        });
      });
      return ok({ swatch: swatch(c) });
    },
    'colour.editor.close': (p) => {
      queueMicrotask(() => {
        h.event('shell.colourEditor', { open: false, commit: p['commit'] !== false });
      });
      return ok({});
    },
    'colour.editor.open': () => ok({}),
  });
  h.editorTarget = TARGET;
  render(
    <HostProvider api={createHostApi(h)}>
      <App surface="colourEditor" />
    </HostProvider>,
  );
  /** Another writer changes a value, as an agent or the panel would. */
  const elsewhere = (c: string, rgba: string) => {
    values[c] = rgba;
    act(() => {
      h.event('colour.swatch.changed', {
        paletteId: 'pal_1',
        colourId: c,
        styleId: 'sty_day',
        change: 'edited',
      });
    });
  };
  const renamed = (c: string, name: string) => {
    names[c] = name;
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_1', colourId: c, change: 'edited' });
    });
  };
  return { h, values, elsewhere, renamed };
}

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const input = (id: string) => el(id).querySelector('input') ?? (el(id) as HTMLInputElement);
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const relays = (h: ScriptedHost) => sent(h, 'colour_preview') as { colourId: string; value: unknown }[];

/** Types into a component field and commits it with Enter. */
function typeIn(id: string, text: string) {
  const f = input(id);
  act(() => {
    fireEvent.change(f, { target: { value: text } });
  });
  act(() => {
    fireEvent.keyDown(f, { key: 'Enter' });
  });
}

async function loaded() {
  await waitFor(() => {
    expect((el('colourEditor.name') as HTMLInputElement).value).toBe('Skin');
  });
}

describe('the colour editor (G-5, the reduced form)', () => {
  it('relays a pending value without writing it; OK commits what is shown once, then relays null', async () => {
    const { h, values } = mount();
    await loaded();
    expect(input('colourEditor.field.r').value).toBe('242');
    // A typed component outside its range is clamped (03 §6.2).
    typeIn('colourEditor.field.r', '300');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#FFD3B4FF' });
    });
    expect(input('colourEditor.field.r').value).toBe('255');
    // Condition 1: nothing reached the kernel.
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
    expect(values['col_skin']).toBe('#F2D3B4FF');
    act(() => {
      el('colourEditor.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.editor.close')).toEqual([{ commit: true }]);
    expect(sent(h, 'colour.swatch.set')).toEqual([
      { colourId: 'col_skin', styleId: 'sty_day', rgba: '#FFD3B4FF' },
    ]);
    expect(relays(h).at(-1)?.value).toBeNull();
  });

  it('Cancel relays null and sends no value', async () => {
    const { h, values } = mount();
    await loaded();
    typeIn('colourEditor.field.a', '128');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#F2D3B480' });
    });
    act(() => {
      el('colourEditor.cancel').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.editor.close')).toEqual([{ commit: false }]);
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
    expect(values['col_skin']).toBe('#F2D3B4FF');
    expect(relays(h).at(-1)?.value).toBeNull();
  });

  it('a re-target commits the pending value to the colour it was made on, then edits the new one', async () => {
    const { h } = mount();
    await loaded();
    typeIn('colourEditor.field.g', '0');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#F200B4FF' });
    });
    act(() => {
      h.event('shell.colourEditor', { open: true, ...TARGET, colourId: 'col_sky' });
    });
    await waitFor(() => {
      expect((el('colourEditor.name') as HTMLInputElement).value).toBe('Sky');
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([
      { colourId: 'col_skin', styleId: 'sty_day', rgba: '#F200B4FF' },
    ]);
    expect(input('colourEditor.field.r').value).toBe('135');
    // The new target starts with nothing pending: Cancel now sends no value.
    act(() => {
      el('colourEditor.cancel').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
  });

  it('a change elsewhere to the edited value drops the edit with a line; a rename keeps it', async () => {
    const { h, elsewhere, renamed } = mount();
    await loaded();
    typeIn('colourEditor.field.b', '0');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#F2D300FF' });
    });
    // A rename leaves the value as it was: the edit stays.
    renamed('col_skin', 'Skin tone');
    await waitFor(() => {
      expect((el('colourEditor.name') as HTMLInputElement).value).toBe('Skin tone');
    });
    expect(input('colourEditor.field.b').value).toBe('0');
    expect(document.querySelector('[data-tt-id="colourEditor.line"]')).toBeNull();
    // Another writer changes the value: the edit is dropped, the preview cleared, and the editor says so.
    elsewhere('col_skin', '#112233FF');
    await waitFor(() => {
      expect(el('colourEditor.line').textContent).toContain('changed elsewhere');
    });
    expect(input('colourEditor.field.r').value).toBe('17');
    expect(relays(h).at(-1)?.value).toBeNull();
    // Closing now commits nothing: there is no pending value.
    act(() => {
      el('colourEditor.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
  });

  it("the editor's own commit does not drop an edit made while it was in flight", async () => {
    const { h } = mount();
    // The commit's answer is held until released; its change event arrives meanwhile.
    let release: () => void = () => undefined;
    const set = h.handlers['colour.swatch.set'];
    h.handlers['colour.swatch.set'] = (p, sentSoFar) =>
      typeof p['rgba'] === 'string'
        ? new Promise((resolve) => {
            release = () => {
              resolve(set?.(p, sentSoFar));
            };
          })
        : set?.(p, sentSoFar);
    await loaded();
    typeIn('colourEditor.field.r', '0');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#00D3B4FF' });
    });
    // A kind switch commits the pending value first (design note 3 §4.3).
    act(() => {
      fireEvent.change(el('colourEditor.kind'), { target: { value: 'linearGradient' } });
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set')).toEqual([
        { colourId: 'col_skin', styleId: 'sty_day', rgba: '#00D3B4FF' },
      ]);
    });
    // A newer edit while the commit is in flight.
    typeIn('colourEditor.field.g', '1');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#0001B4FF' });
    });
    act(() => {
      release();
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set')).toContainEqual({ colourId: 'col_skin', kind: 'linearGradient' });
    });
    // The commit's own change event and the re-reads find the committed value: the newer edit stays, no line.
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(input('colourEditor.field.g').value).toBe('1');
    expect(document.querySelector('[data-tt-id="colourEditor.line"]')).toBeNull();
    expect(relays(h).at(-1)?.value).toEqual({ rgba: '#0001B4FF' });
  });
});

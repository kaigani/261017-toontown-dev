// M7 design note 3 §4.2 (ruling G-5, the reduced form), through the editor's own window: a value control changes the
// pending value and relays it, writing nothing to the kernel; OK closes through the kernel, whose notice commits what is
// shown and relays null (condition 2); Cancel relays null and sends nothing; a re-target commits first; a change
// elsewhere that changes the edited value drops the edit with a line, and one that leaves it (a rename) keeps it
// (condition 3); a typed component outside its range is clamped. The name and the Deformable flag are pending with the
// value, so a session is one command (live review C71B-R1B-03).
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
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

const TARGET = { paletteId: 'pal_1', colourId: 'col_skin', styleId: 'sty_day', session: 1 };

/** The kernel as the editor sees it: the swatches' values, the editor's open and close notices. */
function mount() {
  const values: Record<string, string> = { col_skin: '#F2D3B4FF', col_sky: '#87CEEBFF' };
  const names: Record<string, string> = { col_skin: 'Skin', col_sky: 'Sky' };
  const flags: Record<string, boolean> = {};
  const kinds: Record<string, string> = {};
  const valueOf = (c: string) => {
    const rgba = values[c] ?? '#000000FF';
    return (kinds[c] ?? 'solid') === 'solid'
      ? { rgba }
      : {
          stops: [
            { position: 0, rgba },
            { position: 1, rgba },
          ],
        };
  };
  const swatch = (c: string) => ({
    colourId: c,
    name: names[c] ?? c,
    kind: kinds[c] ?? 'solid',
    deformable: flags[c] ?? false,
    values: { sty_day: valueOf(c) },
  });
  const h: ScriptedHost = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'colour.swatch.get': (p) => {
      const c = String(p['colourId']);
      return ok({ paletteId: 'pal_1', index: 0, swatch: swatch(c), resolved: { rgba: values[c] } });
    },
    'colour.swatch.set': (p, call) => {
      const c = String(p['colourId']);
      if (p['name'] === '') return fail('arg.invalid', 'a name cannot be empty');
      if (call.dryRun) return ok({ swatch: swatch(c) });
      if (typeof p['deformable'] === 'boolean') flags[c] = p['deformable'];
      if (typeof p['kind'] === 'string') kinds[c] = p['kind'];
      if (typeof p['rgba'] === 'string') values[c] = p['rgba'];
      const given = p['values'] as Record<string, { rgba?: string }> | undefined;
      if (typeof given?.['sty_day']?.rgba === 'string') values[c] = given['sty_day'].rgba;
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
  /** Undo of a kind switch: the swatch is solid again. */
  const undoKind = (c: string) => {
    kinds[c] = 'solid';
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_1', colourId: c, change: 'edited' });
    });
  };
  return { h, values, elsewhere, renamed, undoKind };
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

  it('each commit names the session it was made in, however late it goes (G-34 item 1)', async () => {
    const { h } = mount();
    // The first session's commit waits while the editor moves on twice.
    let release: () => void = () => undefined;
    const set = h.handlers['colour.swatch.set'];
    h.handlers['colour.swatch.set'] = (p, s) =>
      'kind' in p
        ? new Promise((resolve) => {
            release = () => {
              resolve(set?.(p, s));
            };
          })
        : set?.(p, s);
    await loaded();
    act(() => {
      fireEvent.change(el('colourEditor.kind'), { target: { value: 'gradient' } });
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
    });
    act(() => {
      fireEvent.click(el('colourEditor.deformable'));
      h.event('shell.colourEditor', { open: true, ...TARGET, colourId: 'col_sky', session: 2 });
      h.event('shell.colourEditor', { open: true, ...TARGET, session: 3 });
    });
    act(() => {
      release();
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set')).toHaveLength(2);
    });
    act(() => {
      fireEvent.click(el('colourEditor.deformable'));
    });
    await close(h, 'ok');
    const commits = h.sent.filter((s) => s.command === 'colour.swatch.set' && !s.dryRun);
    expect(commits.map((s) => [s.params, s.editorSession])).toEqual([
      [{ colourId: 'col_skin', kind: 'linearGradient' }, 1],
      [{ colourId: 'col_skin', deformable: true }, 1],
      [{ colourId: 'col_skin', deformable: false }, 3],
    ]);
  });

  it('the previous chip goes back to the colour the editor opened with and leaves no edit (G-25 item 6)', async () => {
    const { h, elsewhere } = mount();
    await loaded();
    const chip = () => el('colourEditor.previousChip');
    expect(chip().tagName).toBe('BUTTON');
    expect(chip().style.background).toContain('rgba(242, 211, 180');
    typeIn('colourEditor.field.r', '0');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#00D3B4FF' });
    });
    act(() => {
      chip().click();
    });
    expect(input('colourEditor.field.r').value).toBe('242');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toBeNull();
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
    // Changed and committed elsewhere since: the chip still shows the colour at the open, and going back to it is a
    // change of its own, committed at once (no edit is left for OK).
    elsewhere('col_skin', '#112233FF');
    await waitFor(() => {
      expect(input('colourEditor.field.r').value).toBe('17');
    });
    expect(chip().style.background).toContain('rgba(242, 211, 180');
    act(() => {
      chip().click();
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set')).toEqual([
        { colourId: 'col_skin', styleId: 'sty_day', rgba: '#F2D3B4FF' },
      ]);
    });
    act(() => {
      el('colourEditor.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
  });

  it('Alpha has a slider beside its field (G-25 item 9): both show and set one value', async () => {
    const { h } = mount();
    await loaded();
    const slider = () => el('colourEditor.alphaSlider') as HTMLInputElement;
    expect([slider().min, slider().max, slider().value]).toEqual(['0', '255', '255']);
    act(() => {
      fireEvent.change(slider(), { target: { value: '64' } });
    });
    expect(input('colourEditor.field.a').value).toBe('64');
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#F2D3B440' });
    });
    typeIn('colourEditor.field.a', '300');
    expect(slider().value).toBe('255');
    // The components are named where a person sees them, not only to a reader; the slider's own letter comes first.
    expect(
      [...document.querySelectorAll('.colour-editor-letter')].slice(1).map((e) => e.textContent),
    ).toEqual(['H', 'S', 'V', 'R', 'G', 'B', 'Alpha']);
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

  const typeName = (text: string) => {
    act(() => {
      fireEvent.change(el('colourEditor.name'), { target: { value: text } });
    });
    act(() => {
      fireEvent.blur(el('colourEditor.name'));
    });
  };
  const close = async (h: ScriptedHost, button: 'ok' | 'cancel') => {
    act(() => {
      el(`colourEditor.${button}`).click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
  };

  it('name, Deformable and colour of one session are one command at OK, and none at Cancel (C71B-R1B-03)', async () => {
    for (const button of ['ok', 'cancel'] as const) {
      const { h } = mount();
      await loaded();
      typeName('Crimson');
      act(() => {
        el('colourEditor.deformable').click();
      });
      expect((el('colourEditor.deformable') as HTMLInputElement).checked).toBe(true);
      typeIn('colourEditor.field.r', '220');
      await waitFor(() => {
        expect(relays(h).at(-1)?.value).toEqual({ rgba: '#DCD3B4FF' });
      });
      expect(sent(h, 'colour.swatch.set')).toEqual([]);
      await close(h, button);
      expect(sent(h, 'colour.swatch.set')).toEqual(
        button === 'ok'
          ? [
              {
                colourId: 'col_skin',
                styleId: 'sty_day',
                rgba: '#DCD3B4FF',
                name: 'Crimson',
                deformable: true,
              },
            ]
          : [],
      );
      expect(relays(h).at(-1)?.value).toBeNull();
      cleanup();
    }
  });

  it('the flag alone is sent alone, and put back is no change', async () => {
    const { h } = mount();
    await loaded();
    const flag = () => el('colourEditor.deformable') as HTMLInputElement;
    for (const on of [true, false, true]) {
      act(() => {
        flag().click();
      });
      expect(flag().checked).toBe(on);
    }
    await close(h, 'ok');
    // No style and no value: the kernel names this step for the flag (03 §15.2).
    expect(sent(h, 'colour.swatch.set')).toEqual([{ colourId: 'col_skin', deformable: true }]);
  });

  it('a name the kernel refuses is told while the editor is open and never takes the colour with it', async () => {
    const { h } = mount();
    await loaded();
    typeIn('colourEditor.field.r', '0');
    typeName('');
    await waitFor(() => {
      expect(document.body.textContent).toContain('a name cannot be empty');
    });
    // The refusal is in what scrolls in a low window; the buttons are not, so it cannot push them out (G-37 item 3).
    const scrolled = document.querySelector('.colour-editor-body');
    expect(scrolled?.contains(el('colourEditor.name.refusal'))).toBe(true);
    for (const id of ['ok', 'cancel']) expect(scrolled?.contains(el(`colourEditor.${id}`)), id).toBe(false);
    // OK keeps the editor open with the reason (ruling G-28 item 2).
    act(() => {
      el('colourEditor.ok').click();
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(sent(h, 'colour.editor.close')).toEqual([]);
    expect(document.body.textContent).toContain('a name cannot be empty');
    // The window's own close has no one to ask: the colour is committed, the name is not.
    act(() => {
      h.event('shell.colourEditor', { open: false, commit: true });
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([
      { colourId: 'col_skin', styleId: 'sty_day', rgba: '#00D3B4FF' },
    ]);
    // The main window says what became of the name (ruling G-34 item 3).
    expect(h.editorRefused).toEqual([{ name: 'Skin', part: 'name', message: 'a name cannot be empty' }]);
  });

  it('a colour refused as the editor closes or moves on is told in the main window (G-34 item 3)', async () => {
    for (const notice of [
      { open: false, commit: true },
      { open: true, ...TARGET, colourId: 'col_sky', session: 2 },
    ]) {
      const { h } = mount();
      await loaded();
      typeIn('colourEditor.field.r', '0');
      h.handlers['colour.swatch.set'] = () => fail('colour.paletteHidden', 'the palette is hidden');
      act(() => {
        h.event('shell.colourEditor', notice);
      });
      await waitFor(() => {
        expect(h.editorRefused).toEqual([{ name: 'Skin', part: 'edit', message: 'the palette is hidden' }]);
      });
      // Nothing of it is shown in the window that is going, and the edit does not move to the next swatch.
      expect(document.body.textContent).not.toContain('the palette is hidden');
      if (notice.open) {
        await waitFor(() => {
          expect((el('colourEditor.name') as HTMLInputElement).value).toBe('Sky');
        });
        expect(input('colourEditor.field.r').value).toBe('135');
      }
      expect(relays(h).at(-1)?.value).toBeNull();
      expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
      cleanup();
    }
  });

  it('a kind switch refused while the editor stays open is shown in its own window', async () => {
    const { h } = mount();
    await loaded();
    h.handlers['colour.swatch.set'] = () => fail('colour.paletteHidden', 'the palette is hidden');
    act(() => {
      fireEvent.change(el('colourEditor.kind'), { target: { value: 'gradient' } });
    });
    await waitFor(() => {
      expect(document.body.textContent).toContain('the palette is hidden');
    });
    expect(h.editorRefused).toEqual([]);
  });

  it('a name still being typed is committed by a close that never leaves the field', async () => {
    const { h } = mount();
    await loaded();
    act(() => {
      fireEvent.change(el('colourEditor.name'), { target: { value: 'Crimson' } });
    });
    act(() => {
      h.event('shell.colourEditor', { open: false, commit: true });
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([{ colourId: 'col_skin', name: 'Crimson' }]);
  });

  it('a rename elsewhere drops a pending name, and the rest of the edit with it', async () => {
    const { h, renamed } = mount();
    await loaded();
    typeIn('colourEditor.field.r', '0');
    typeName('Crimson');
    renamed('col_skin', 'Skin tone');
    await waitFor(() => {
      expect(el('colourEditor.line').textContent).toContain('changed elsewhere');
    });
    expect((el('colourEditor.name') as HTMLInputElement).value).toBe('Skin tone');
    expect(input('colourEditor.field.r').value).toBe('242');
    await close(h, 'ok');
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
  });

  const switchKind = async (h: ScriptedHost, value: string) => {
    act(() => {
      fireEvent.change(el('colourEditor.kind'), { target: { value } });
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set').some((p) => 'kind' in p)).toBe(true);
      expect((el('colourEditor.kind') as HTMLSelectElement).value).toBe(value);
    });
  };

  it('Shape and the gradient bar are shown for a solid, disabled with the reason; a gradient enables them (G-28)', async () => {
    const { h } = mount();
    await loaded();
    const shape = () => el('colourEditor.shape') as HTMLSelectElement;
    expect(shape().disabled).toBe(true);
    expect(shape().title).toContain('Choose Gradient in Kind');
    expect(el('colourEditor.gradientBar').getAttribute('aria-disabled')).toBe('true');
    await switchKind(h, 'gradient');
    expect(shape().disabled).toBe(false);
    expect(el('colourEditor.gradientBar').getAttribute('aria-disabled')).toBe('false');
    act(() => {
      fireEvent.change(shape(), { target: { value: 'radialGradient' } });
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set').map((p) => p['kind'])).toEqual([
        'linearGradient',
        'radialGradient',
      ]);
    });
  });

  it('Cancel after a kind switch puts the swatch back as the session found it (G-28 item 2)', async () => {
    const { h, values } = mount();
    await loaded();
    typeIn('colourEditor.field.r', '0');
    await switchKind(h, 'gradient');
    expect(values['col_skin']).toBe('#00D3B4FF');
    await close(h, 'cancel');
    expect(sent(h, 'colour.swatch.set')).toEqual([
      { colourId: 'col_skin', styleId: 'sty_day', rgba: '#00D3B4FF' },
      { colourId: 'col_skin', kind: 'linearGradient' },
      {
        colourId: 'col_skin',
        name: 'Skin',
        kind: 'solid',
        deformable: false,
        values: { sty_day: { rgba: '#F2D3B4FF' } },
      },
    ]);
    expect(values['col_skin']).toBe('#F2D3B4FF');
  });

  it('a swatch changed by someone else after the kind switch is left as they made it at Cancel', async () => {
    const { h, elsewhere } = mount();
    await loaded();
    await switchKind(h, 'gradient');
    elsewhere('col_skin', '#112233FF');
    await close(h, 'cancel');
    expect(sent(h, 'colour.swatch.set')).toEqual([{ colourId: 'col_skin', kind: 'linearGradient' }]);
  });

  it('undo during an open session takes the committed kind back, and Cancel then sends nothing', async () => {
    const { h, undoKind } = mount();
    await loaded();
    await switchKind(h, 'gradient');
    undoKind('col_skin');
    await waitFor(() => {
      expect((el('colourEditor.kind') as HTMLSelectElement).value).toBe('solid');
    });
    await close(h, 'cancel');
    expect(sent(h, 'colour.swatch.set')).toEqual([{ colourId: 'col_skin', kind: 'linearGradient' }]);
  });

  it("the editor's own commit does not drop an edit made while it was in flight", async () => {
    const { h } = mount();
    // The commit's answer is held until released; its change event arrives meanwhile.
    let release: () => void = () => undefined;
    const set = h.handlers['colour.swatch.set'];
    h.handlers['colour.swatch.set'] = (p, sentSoFar) =>
      p['rgba'] === '#00D3B4FF'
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
      fireEvent.change(el('colourEditor.kind'), { target: { value: 'gradient' } });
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
    // The newer edit is committed before the switch: none is dropped, no line.
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set')).toEqual([
        { colourId: 'col_skin', styleId: 'sty_day', rgba: '#00D3B4FF' },
        { colourId: 'col_skin', styleId: 'sty_day', rgba: '#0001B4FF' },
        { colourId: 'col_skin', kind: 'linearGradient' },
      ]);
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(input('colourEditor.field.g').value).toBe('1');
    expect(document.querySelector('[data-tt-id="colourEditor.line"]')).toBeNull();
  });
});

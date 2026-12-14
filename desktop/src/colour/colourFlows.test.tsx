// M7 design note 3 §3.4 (D-44 flows): the colour commands that collect a value first. New Palette's prompt stays open
// on a refused name with the reason under the field; Delete Palette asks with the kernel's summary and Cancel sends
// nothing; Export's chooser sends the checked palettes, and the overwrite question's No returns to the chooser; Add
// Texture sends the chosen file; Import shows a busy line and imports as copies (03 §3.6 item 4).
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

const LIST = {
  palettes: [
    { id: 'pal_1', name: 'Main', hidden: false, styles: [{ id: 'sty_day', name: 'Day' }], swatchCount: 1 },
    {
      id: 'pal_2',
      name: 'Effects',
      hidden: false,
      styles: [{ id: 'sty_fx', name: 'Default' }],
      swatchCount: 0,
    },
  ],
  currentPaletteId: 'pal_1',
};

function mount(overrides: Record<string, (p: Record<string, unknown>) => unknown> = {}): ScriptedHost {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'colour.palette.list': () => ok(LIST),
    'colour.palette.get': () =>
      ok({
        id: 'pal_1',
        name: 'Main',
        styles: [{ id: 'sty_day', name: 'Day' }],
        swatches: [
          {
            colourId: 'col_0',
            name: 'Skin',
            kind: 'solid',
            deformable: false,
            values: { sty_day: { rgba: '#FF0000FF' } },
          },
        ],
        hidden: false,
      }),
    // The panel's list queries (design note 3 §3.6).
    'colour.swatch.list': () =>
      ok({
        paletteId: 'pal_1',
        styleId: 'sty_day',
        swatches: [
          {
            colourId: 'col_0',
            name: 'Skin',
            kind: 'solid',
            index: 0,
            deformable: false,
            value: { rgba: '#FF0000FF' },
          },
        ],
      }),
    'colour.style.list': () => ok({ styles: [{ id: 'sty_day', name: 'Day', index: 0, sceneIds: ['sc_1'] }] }),
    'colour.current.get': () =>
      ok({ paletteId: 'pal_1', colourId: 'col_0', styleId: 'sty_day', swatch: null }),
    'colour.sceneStyles.get': () => ok({ sceneId: 'sc_1', styles: { pal_1: 'sty_day' } }),
    ...overrides,
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="colour" />
    </HostProvider>,
  );
  return h;
}

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

async function menuItem(id: string) {
  await waitFor(() => el('colour.swatch.col_0'));
  act(() => {
    fireEvent.click(el('colour.menuButton'));
  });
  await waitFor(() => {
    expect((el(`colour.contextMenu.${id}`) as HTMLButtonElement).disabled).toBe(false);
  });
  act(() => {
    fireEvent.click(el(`colour.contextMenu.${id}`));
  });
}

describe('the colour flows (D-44)', () => {
  it("New Palette's prompt stays open on a refused name, with the reason, then closes when taken", async () => {
    const h = mount({
      'colour.palette.create': (p) =>
        p['name'] === 'Main'
          ? fail('colour.nameExists', 'A palette named Main exists.')
          : ok({ id: 'pal_3' }),
    });
    await menuItem('newPalette');
    await waitFor(() => el('colour.newPalette'));
    const field = el('colour.newPalette.value') as HTMLInputElement;
    act(() => {
      fireEvent.change(field, { target: { value: 'Main' } });
      fireEvent.click(el('colour.newPalette.submit'));
    });
    await waitFor(() => {
      expect(document.body.textContent).toContain('A palette named Main exists.');
    });
    expect((el('colour.newPalette.value') as HTMLInputElement).value).toBe('Main');
    act(() => {
      fireEvent.change(el('colour.newPalette.value'), { target: { value: 'Props' } });
      fireEvent.click(el('colour.newPalette.submit'));
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="colour.newPalette"]')).toBeNull();
    });
    expect(sent(h, 'colour.palette.create')).toEqual([{ name: 'Main' }, { name: 'Props' }]);
  });

  it("Delete Palette asks with the kernel's summary; Cancel sends no confirmed delete, Delete sends one", async () => {
    const answer = (p: Record<string, unknown>) =>
      p['confirm'] === true
        ? ok({ paletteId: 'pal_1' })
        : // The kernel's parameter-based confirmation: no effect, the summary, and the parameters that perform it.
          {
            ...(ok({
              status: 'needs_confirmation',
              code: 'colour.needsConfirmation',
              summary: 'Delete Main and its 1 style?',
              consequences: { usageCount: 0, paletteId: 'pal_1', styles: 1, swatches: 1 },
              retryWith: { confirm: true },
            }) as Record<string, unknown>),
            status: 'needs_confirmation',
          };
    const h = mount({ 'colour.palette.delete': answer });
    await menuItem('deletePalette');
    await waitFor(() => {
      expect(el('message.colour.deletePalette').textContent).toContain('Delete Main and its 1 style?');
    });
    act(() => {
      fireEvent.click(el('message.cancel'));
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="message.colour.deletePalette"]')).toBeNull();
    });
    expect(sent(h, 'colour.palette.delete')).toEqual([{ paletteId: 'pal_1' }]);
    await menuItem('deletePalette');
    await waitFor(() => el('message.delete'));
    act(() => {
      fireEvent.click(el('message.delete'));
    });
    await waitFor(() => {
      expect(sent(h, 'colour.palette.delete')).toContainEqual({ paletteId: 'pal_1', confirm: true });
    });
  });

  it("Export sends the checked palettes; the overwrite question's No returns to the chooser", async () => {
    let writes = 0;
    const h = mount({
      'colour.palette.export': (p) => {
        writes += 1;
        return p['overwrite'] === true
          ? ok({ path: p['path'] })
          : fail('colour.fileExists', 'The file exists.');
      },
    });
    h.picked = '/out/main.animpal';
    await menuItem('exportPalette');
    await waitFor(() => el('colour.export'));
    expect((el('colour.export.pal_1') as HTMLInputElement).checked).toBe(true);
    expect((el('colour.export.pal_2') as HTMLInputElement).checked).toBe(false);
    act(() => {
      fireEvent.click(el('colour.export.none'));
    });
    expect((el('colour.export.submit') as HTMLButtonElement).disabled).toBe(true);
    act(() => {
      fireEvent.click(el('colour.export.all'));
    });
    act(() => {
      fireEvent.click(el('colour.export.submit'));
    });
    await waitFor(() => el('message.colour.fileExists'));
    act(() => {
      fireEvent.click(el('message.no'));
    });
    // No: back to the chooser, with the palettes as chosen.
    await waitFor(() => el('colour.export'));
    expect((el('colour.export.pal_2') as HTMLInputElement).checked).toBe(true);
    act(() => {
      fireEvent.click(el('colour.export.submit'));
    });
    await waitFor(() => el('message.colour.fileExists'));
    act(() => {
      fireEvent.click(el('message.yes'));
    });
    await waitFor(() => {
      expect(sent(h, 'colour.palette.export')).toContainEqual({
        paletteIds: ['pal_1', 'pal_2'],
        path: '/out/main.animpal',
        overwrite: true,
      });
    });
    expect(writes).toBe(3);
  });

  it('Add Texture sends the chosen file; Import imports it as copies behind a busy line', async () => {
    const h = mount({
      'colour.swatch.create': () => ok({ colourId: 'col_t' }),
      'colour.palette.import': () =>
        ok({ paletteIds: ['pal_9'], renamed: [], reIdentified: [], missingTextures: [] }),
    });
    h.picked = '/img/wood.png';
    await waitFor(() => el('colour.swatch.col_0'));
    act(() => {
      fireEvent.click(el('colour.addTexture'));
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.create')).toEqual([
        { paletteId: 'pal_1', kind: 'texture', value: { image: '/img/wood.png' } },
      ]);
    });
    h.picked = '/in/main.animpal';
    await menuItem('importPalette');
    await waitFor(() => {
      expect(sent(h, 'colour.palette.import')).toEqual([{ path: '/in/main.animpal', onIdConflict: 'copy' }]);
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="colour.import"]')).toBeNull();
    });
  });
});

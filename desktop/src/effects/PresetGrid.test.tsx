// The presets under an effect's page (06 §3.7; M7 C7.2b, design note 5 §5.3): a button applies one, the pictures are the
// kernel's and are read once, and the menus' flows: Save as Preset with its question about a taken name, Rename,
// Delete's question, Import and Export.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import {
  createScriptedHost,
  fail,
  NO_PROJECT_STATE,
  ok,
  type ScriptedHost,
} from '../test-support/scriptedHost';
import { parsePresets, presetsOf } from './presetModel';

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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 48 },
  frame: 5,
  mode: 'staging',
  startScreenVisible: false,
};
const preset = (id: string, name: string, effectType: string, source: string) => ({
  id,
  name,
  effectType,
  source,
  particleType: null,
  variant: null,
  tags: [],
});
let presets: ReturnType<typeof preset>[] = [];
beforeEach(() => {
  presets = [
    preset('user.0', 'Mine', 'shake', 'user'),
    preset('builtin.shake.small', 'Small', 'shake', 'builtin'),
    preset('builtin.blur.soft', 'Soft', 'blur', 'builtin'),
  ];
});
const asks = (name: string) => ({
  ...(ok({ summary: 'ask', consequences: { name } }) as object),
  status: 'needs_confirmation',
});

async function page(): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'playback.state.get': () => ok({ playing: false }),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_fx', currentFrame: 5 }),
    'element.get': () =>
      ok({
        id: 'el_fx',
        name: 'Jolt',
        elementType: 'shake',
        start: 1,
        duration: 24,
        loops: 1,
        annotation: false,
        role: 'normal',
        deformable: false,
      }),
    'fx.types.get': () => ok({ type: 'shake', paramsSchema: { properties: {} } }),
    'fx.get': () =>
      ok({ id: 'el_fx', type: 'shake', startFrame: 1, duration: 24, loops: 1, dynamic: {}, slots: [] }),
    'fx.params.get': () => ok({ values: { axis: 'xy' }, isKeyframe: false, derived: {} }),
    'fx.preset.list': () => ok({ presets }),
    'fx.preset.get': () => ok({ thumbnail: 'AAAA' }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="properties" />
    </HostProvider>,
  );
  const tab = await waitFor(() => el('properties.page.element'));
  fireEvent.click(tab);
  await waitFor(() => el('properties.effect.presets.user.0'));
  await settle();
  return h;
}

const el = (id: string): HTMLElement => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const settle = () =>
  act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
/** Opens a preset's menu, or the grid's, and chooses an item. */
const choose = async (presetId: string | null, label: string) => {
  if (presetId) fireEvent.contextMenu(el(`properties.effect.presets.${presetId}`));
  else fireEvent.click(el('properties.effect.presets.menu'));
  const item = await screen.findByRole('menuitem', { name: label });
  await settle();
  fireEvent.click(item);
};
const button = (name: string) => screen.findByRole('button', { name });
const typeName = async (name: string) => {
  const f = await waitFor(() => el('fx.savePreset.value') as HTMLInputElement);
  fireEvent.change(f, { target: { value: name } });
  fireEvent.click(await button('OK'));
};

describe('the preset grid (06 §3.7)', () => {
  it("shows the type's presets, built-in ones first, with their pictures; a click applies one", async () => {
    const h = await page();
    const ids = [...document.querySelectorAll('.preset-button')].map((b) => b.textContent);
    expect(ids).toEqual(['Small', 'Mine']);
    await waitFor(() => {
      expect(
        el('properties.effect.presets.builtin.shake.small').querySelector('img')?.getAttribute('src'),
      ).toBe('data:image/png;base64,AAAA');
    });
    fireEvent.click(el('properties.effect.presets.builtin.shake.small'));
    await waitFor(() => {
      expect(sent(h, 'fx.preset.apply')).toEqual([{ presetId: 'builtin.shake.small', effectId: 'el_fx' }]);
    });
  });

  it("a change in the library shows at once, and only the changed preset's picture is read again", async () => {
    const h = await page();
    const before = sent(h, 'fx.preset.get').length;
    presets = presets.map((p) => (p.id === 'user.0' ? { ...p, name: 'Harder' } : p));
    act(() => {
      h.event('fx.preset.changed', { presetId: 'user.0', change: 'renamed' });
    });
    await waitFor(() => {
      expect(el('properties.effect.presets.user.0').textContent).toBe('Harder');
    });
    await settle();
    expect(sent(h, 'fx.preset.get').slice(before)).toEqual([{ presetId: 'user.0', includeThumbnail: true }]);
  });

  it('a preset replaced while no grid is shown has its new picture when the grid is shown again (G-51 item 1)', async () => {
    const h = await page();
    const picture = () =>
      document.querySelector('[data-tt-id="properties.effect.presets.user.0"] img')?.getAttribute('src');
    await waitFor(() => {
      expect(picture()).toBe('data:image/png;base64,AAAA');
    });
    const before = sent(h, 'fx.preset.get').length;
    fireEvent.click(el('properties.page.cells'));
    await waitFor(() => {
      expect(document.querySelector('.preset-button')).toBeNull();
    });
    h.handlers['fx.preset.get'] = () => ok({ thumbnail: 'BBBB' });
    act(() => {
      h.event('fx.preset.changed', { presetId: 'user.0', change: 'replaced' });
    });
    await settle();
    expect(sent(h, 'fx.preset.get')).toHaveLength(before);
    fireEvent.click(el('properties.page.element'));
    await waitFor(() => {
      expect(picture()).toBe('data:image/png;base64,BBBB');
    });
    expect(sent(h, 'fx.preset.get').slice(before)).toEqual([{ presetId: 'user.0', includeThumbnail: true }]);
  });

  it('Save as Preset: a free name is suggested; a taken one asks, and Cancel goes back to it (D-49)', async () => {
    const h = await page();
    h.handlers['fx.preset.create'] = (p) =>
      p['onConflict'] === undefined ? asks('Mine') : ok({ presetId: 'user.1' });
    fireEvent.click(el('properties.effect.presets.save'));
    await waitFor(() => {
      expect((el('fx.savePreset.value') as HTMLInputElement).value).toBe('Preset 1');
    });
    await typeName('Mine');
    expect(
      (await screen.findAllByText(/already have a preset named \u201cMine\u201d/)).length,
    ).toBeGreaterThan(0);
    fireEvent.click(await button('Cancel'));
    await waitFor(() => {
      expect((el('fx.savePreset.value') as HTMLInputElement).value).toBe('Mine');
    });
    fireEvent.click(await button('OK'));
    fireEvent.click(await button('Replace'));
    await waitFor(() => {
      expect(sent(h, 'fx.preset.create').pop()).toEqual({
        effectId: 'el_fx',
        name: 'Mine',
        onConflict: 'replace',
      });
    });
    expect(sent(h, 'fx.preset.create')).toHaveLength(3);
  });

  it('Keep Both numbers the name', async () => {
    const h = await page();
    h.handlers['fx.preset.create'] = (p) =>
      p['onConflict'] === undefined ? asks('Mine') : ok({ presetId: 'user.1' });
    fireEvent.click(el('properties.effect.presets.save'));
    await typeName('Mine');
    fireEvent.click(await button('Keep Both'));
    await waitFor(() => {
      expect(sent(h, 'fx.preset.create').pop()).toMatchObject({ name: 'Mine', onConflict: 'rename' });
    });
  });

  it('Rename starts from the name it has, and a refused one keeps the prompt open with the reason', async () => {
    const h = await page();
    h.handlers['fx.preset.rename'] = () => fail('fx.presetNameExists', 'a user preset `Other` exists');
    await choose('user.0', 'Rename…');
    const f = (await waitFor(() => el('fx.renamePreset.value'))) as HTMLInputElement;
    expect(f.value).toBe('Mine');
    fireEvent.change(f, { target: { value: 'Other' } });
    fireEvent.click(await button('OK'));
    await waitFor(() => {
      expect(sent(h, 'fx.preset.rename')).toEqual([{ presetId: 'user.0', name: 'Other' }]);
    });
    await settle();
    expect((el('fx.renamePreset.value') as HTMLInputElement).value).toBe('Other');
    expect(document.body.textContent).toContain('a user preset `Other` exists');
  });

  it('Delete asks first: Cancel deletes nothing', async () => {
    const h = await page();
    h.handlers['fx.preset.delete'] = (p) => (p['confirm'] === true ? ok({ deleted: true }) : asks('Mine'));
    await choose('user.0', 'Delete…');
    fireEvent.click(await button('Cancel'));
    await settle();
    expect(sent(h, 'fx.preset.delete')).toEqual([{ presetId: 'user.0' }]);
    await choose('user.0', 'Delete…');
    fireEvent.click(await button('Delete'));
    await waitFor(() => {
      expect(sent(h, 'fx.preset.delete').pop()).toEqual({ presetId: 'user.0', confirm: true });
    });
  });

  it('Import and Export take their file from the system; Export All of Mine names every saved preset', async () => {
    const h = await page();
    h.handlers['fx.preset.import'] = () => ok({ presetIds: ['user.2'], skipped: ['Mine'] });
    h.picked = '/tmp/in.json';
    await choose(null, 'Import…');
    await waitFor(() => {
      expect(sent(h, 'fx.preset.import')).toEqual([{ path: '/tmp/in.json' }]);
    });
    h.picked = '/tmp/out.json';
    await choose(null, 'Export All of Mine…');
    await waitFor(() => {
      expect(sent(h, 'fx.preset.export')).toEqual([
        { presetIds: ['user.0'], path: '/tmp/out.json', overwrite: true },
      ]);
    });
    // A file choice that is cancelled sends nothing.
    h.picked = null;
    await choose('builtin.shake.small', 'Export…');
    await settle();
    expect(sent(h, 'fx.preset.export')).toHaveLength(1);
  });

  it('with no preset of their own, Export All of Mine is disabled and says why', async () => {
    presets = presets
      .filter((p) => p.source === 'builtin')
      .concat(preset('user.0', 'Mine', 'shake', 'builtin'));
    await page();
    fireEvent.click(el('properties.effect.presets.menu'));
    const item = await screen.findByRole('menuitem', { name: /Export All of Mine/ });
    expect(item.getAttribute('aria-disabled')).toBe('true');
    expect(item.outerHTML).toContain('you have saved no preset yet');
  });

  it('a malformed entry is left out', () => {
    expect(parsePresets({ presets: [{ id: 1 }, null, preset('a', 'A', 'blur', 'user')] })).toHaveLength(1);
    expect(presetsOf(parsePresets({ presets }), 'shake').map((p) => p.id)).toEqual([
      'builtin.shake.small',
      'user.0',
    ]);
  });
});

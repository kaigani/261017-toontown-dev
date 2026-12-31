// Preferences › Display, "Final pictures" (06 §6.9; M7 C7.2b, design note 5 §5.4): the renderer's options without a
// preference key are staged, sent at OK as one `fx.renderer.options.set` with what changed, and dropped by Cancel.
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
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
import { parseRendererOptions, recommendedCache, rendererChanges } from './rendererOptions';

afterEach(cleanup);

const VALUES = {
  interactiveAntialiasing: false,
  overlayBuffering: true,
  finalHighQualityTextures: true,
  finalTextureCacheMB: 2048,
  previewCacheMB: 300,
};
const PROJECT = {
  id: 'pr_1',
  name: 'Walk',
  path: '/p/Walk.animpkg',
  dirty: false,
  globalLibraryDirty: false,
  readOnly: false,
};

async function page(project = true): Promise<{ h: ScriptedHost; dialog: HTMLElement }> {
  const h = createScriptedHost({
    'app.state.get': () =>
      ok(
        project
          ? {
              ...NO_PROJECT_STATE,
              project: PROJECT,
              scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
              startScreenVisible: false,
            }
          : NO_PROJECT_STATE,
      ),
    'fx.renderer.options.get': () => ok({ values: VALUES }),
    'fx.renderer.capabilities.get': () => ok({ recommendedTextureCacheMB: 1024 }),
    'fx.renderer.options.set': () => ok({ values: VALUES, restartRequired: false }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  await screen.findByRole('toolbar', { name: 'Main toolbar' });
  await act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });
  act(() => {
    h.event('shell.preferences', { category: 'display' });
  });
  return { h, dialog: await screen.findByRole('dialog', { name: 'Preferences' }) };
}
const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="preferences.renderer.${id}"]`);
  if (!(e instanceof HTMLInputElement)) throw new Error(`no ${id}`);
  return e;
};
const sets = (h: ScriptedHost) =>
  h.sent.filter((s) => s.command === 'fx.renderer.options.set' && !s.dryRun).map((s) => s.params);
const type = (id: string, value: string) => {
  fireEvent.change(el(id), { target: { value } });
  fireEvent.blur(el(id));
};

describe('Preferences, Display: Final pictures (06 §6.9)', () => {
  it('shows the values with the recommended cache, and OK sends only what changed', async () => {
    const { h, dialog } = await page();
    await waitFor(() => {
      expect(el('previewCacheMB').value).toBe('300');
    });
    expect(dialog.textContent).toContain('Recommended here: at most 1024 MB.');
    fireEvent.click(el('overlayBuffering'));
    type('previewCacheMB', '400');
    type('finalTextureCacheMB', '63');
    expect(sets(h)).toEqual([]);
    expect(el('finalTextureCacheMB').value).toBe('2048');
    fireEvent.click(within(dialog).getByRole('button', { name: 'OK' }));
    await waitFor(() => {
      expect(sets(h)).toEqual([{ values: { overlayBuffering: false, previewCacheMB: 400 } }]);
    });
  });

  it('Cancel sends nothing; a refusal keeps the window open with its reason', async () => {
    const { h, dialog } = await page();
    h.handlers['fx.renderer.options.set'] = () => fail('arg.invalid', 'not this one');
    await waitFor(() => el('previewCacheMB'));
    fireEvent.click(el('finalHighQualityTextures'));
    fireEvent.click(within(dialog).getByRole('button', { name: 'OK' }));
    await waitFor(() => {
      expect(dialog.textContent).toContain('not this one');
    });
    expect(el('finalHighQualityTextures').checked).toBe(false);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(sets(h)).toHaveLength(1);
  });

  it('Restore defaults stages the defaults, the recommended cache among them', async () => {
    const { h, dialog } = await page();
    await waitFor(() => {
      expect(dialog.textContent).toContain('1024 MB');
    });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Restore defaults' }));
    expect(el('finalTextureCacheMB').value).toBe('1024');
    fireEvent.click(within(dialog).getByRole('button', { name: 'OK' }));
    await waitFor(() => {
      expect(sets(h)).toEqual([{ values: { finalTextureCacheMB: 1024, previewCacheMB: 200 } }]);
    });
  });

  it('without a project it says why there is nothing to change, and asks nothing', async () => {
    const { h, dialog } = await page(false);
    expect(dialog.textContent).toContain('Open a project to change these.');
    expect(h.sent.some((s) => s.command === 'fx.renderer.capabilities.get')).toBe(false);
  });

  it('the model: an incomplete answer is none, unchanged values are no change', () => {
    expect(parseRendererOptions({ values: { overlayBuffering: true } })).toBeNull();
    const base = parseRendererOptions({ values: VALUES });
    expect(base).not.toBeNull();
    expect(rendererChanges(base, { overlayBuffering: true })).toBeNull();
    // Nothing was read (no project is open): there is nothing to change.
    expect(rendererChanges(null, { overlayBuffering: false })).toBeNull();
    expect(recommendedCache({})).toBeNull();
  });
});

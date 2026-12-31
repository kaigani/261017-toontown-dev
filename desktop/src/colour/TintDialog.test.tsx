// M7 design note 3 §5 (03 §4.5, §4.6): the tint dialogs, opened by the kernel's notice in the main window. Each change
// sends a dry run whose changed values are relayed as previews; only the newest answer is drawn; a swatch the newest
// answer no longer changes is relayed null; a change to the target palette re-runs the dry run; OK sends the command
// once and clears the previews; Cancel clears them and sends nothing; a refusal stays on the dialog.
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
import { changedOf, OFFSETS, tintCall } from './tintModel';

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

const TARGET = { paletteId: 'pal_1', styleId: 'sty_day' };

/** The dry run's answer: every red offset brightens col_a; one above 100 also changes col_b. */
function answer(p: Record<string, unknown>) {
  const red = typeof p['red'] === 'number' ? p['red'] : 0;
  const changed = [];
  if (red !== 0)
    changed.push({ colourId: 'col_a', before: { rgba: '#000000FF' }, after: { rgba: '#280000FF' } });
  if (red > 100)
    changed.push({ colourId: 'col_b', before: { rgba: '#000000FF' }, after: { rgba: '#FF0000FF' } });
  return ok({ changed });
}

function mount(overrides: Record<string, (p: Record<string, unknown>) => unknown> = {}): ScriptedHost {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'colour.tintOffset.apply': answer,
    'colour.tintBlend.apply': () =>
      ok({ changed: [{ colourId: 'col_a', before: { rgba: '#000000FF' }, after: { rgba: '#000040FF' } }] }),
    ...overrides,
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  return h;
}

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const field = (id: string) => {
  const e = el(id);
  const input = e instanceof HTMLInputElement ? e : e.querySelector('input');
  if (!input) throw new Error(`no field ${id}`);
  return input;
};
function typeIn(id: string, value: number) {
  const f = field(id);
  act(() => {
    fireEvent.change(f, { target: { value: String(value) } });
  });
  act(() => {
    fireEvent.keyDown(f, { key: 'Enter' });
  });
}
/** The command's calls: its dry runs (the command's own `dryRun` parameter) or the sends. */
const calls = (h: ScriptedHost, command: string, dry: boolean) =>
  h.sent.filter((s) => s.command === command && (s.params['dryRun'] === true) === dry).map((s) => s.params);
const relays = (h: ScriptedHost) =>
  h.sent
    .filter((s) => s.command === 'colour_preview')
    .map((s) => s.params as { colourId: string; value: unknown });

async function opened(h: ScriptedHost, mode: 'offset' | 'blend') {
  await waitFor(() => {
    expect(h.handlers['app.state.get']).toBeDefined();
  });
  act(() => {
    h.event('shell.tintDialog', { open: true, mode, ...TARGET });
  });
  await waitFor(() => {
    expect(
      document.querySelector(`[data-tt-id="colour.${mode === 'offset' ? 'tintOffset' : 'tintBlend'}"]`),
    ).not.toBeNull();
  });
}

describe('the tint dialogs (design note 3 §5)', () => {
  it('a change previews its dry run; OK sends the command once, then clears the previews', async () => {
    const h = mount();
    await opened(h, 'offset');
    typeIn('colour.tintOffset.red', 40);
    await waitFor(() => {
      expect(relays(h).at(-1)).toEqual({
        colourId: 'col_a',
        styleId: 'sty_day',
        value: { rgba: '#280000FF' },
      });
    });
    expect(calls(h, 'colour.tintOffset.apply', true).at(-1)).toEqual({
      ...TARGET,
      mode: 'rgb',
      red: 40,
      green: 0,
      blue: 0,
      alpha: 0,
      blending: 100,
      dryRun: true,
    });
    // A typed value outside the range is clamped (03 §4.5).
    typeIn('colour.tintOffset.red', 400);
    await waitFor(() => {
      expect(relays(h).some((r) => r.colourId === 'col_b')).toBe(true);
    });
    expect(field('colour.tintOffset.red').value).toBe('255');
    // Back under 100: col_b is no longer changed and its preview is cleared.
    typeIn('colour.tintOffset.red', 40);
    await waitFor(() => {
      expect(relays(h)).toContainEqual({ colourId: 'col_b', styleId: 'sty_day', value: null });
    });
    expect(calls(h, 'colour.tintOffset.apply', false)).toEqual([]);
    act(() => {
      el('colour.tintOffset.submit').click();
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="colour.tintOffset"]')).toBeNull();
    });
    expect(calls(h, 'colour.tintOffset.apply', false)).toEqual([
      { ...TARGET, mode: 'rgb', red: 40, green: 0, blue: 0, alpha: 0, blending: 100 },
    ]);
    const after = relays(h).slice(-1);
    expect(after).toEqual([{ colourId: 'col_a', styleId: 'sty_day', value: null }]);
  });

  it('Cancel clears the previews and sends nothing; a change to the palette re-runs the dry run', async () => {
    const h = mount();
    await opened(h, 'offset');
    typeIn('colour.tintOffset.red', 40);
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#280000FF' });
    });
    const before = calls(h, 'colour.tintOffset.apply', true).length;
    act(() => {
      h.event('colour.swatch.changed', {
        paletteId: 'pal_1',
        colourId: 'col_a',
        styleId: 'sty_day',
        change: 'edited',
      });
    });
    await waitFor(() => {
      expect(calls(h, 'colour.tintOffset.apply', true).length).toBe(before + 1);
    });
    // Another palette's change does not.
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_2', colourId: 'col_x', change: 'edited' });
    });
    act(() => {
      el('colour.tintOffset.cancel').click();
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="colour.tintOffset"]')).toBeNull();
    });
    expect(calls(h, 'colour.tintOffset.apply', true).length).toBe(before + 1);
    expect(calls(h, 'colour.tintOffset.apply', false)).toEqual([]);
    expect(relays(h).at(-1)).toEqual({ colourId: 'col_a', styleId: 'sty_day', value: null });
  });

  it("OK's own change event asks no dry run on the committed values", async () => {
    const box: { host: ScriptedHost | null } = { host: null };
    const h = mount({
      'colour.tintOffset.apply': (p) => {
        // The commit changes the palette: its event arrives while OK is out.
        if (p['dryRun'] !== true)
          box.host?.event('colour.swatch.changed', {
            paletteId: 'pal_1',
            colourId: 'col_a',
            styleId: 'sty_day',
            change: 'edited',
          });
        return answer(p);
      },
    });
    box.host = h;
    await opened(h, 'offset');
    typeIn('colour.tintOffset.red', 40);
    await waitFor(() => {
      expect(relays(h).at(-1)?.value).toEqual({ rgba: '#280000FF' });
    });
    const before = calls(h, 'colour.tintOffset.apply', true).length;
    act(() => {
      el('colour.tintOffset.submit').click();
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="colour.tintOffset"]')).toBeNull();
    });
    expect(calls(h, 'colour.tintOffset.apply', false)).toHaveLength(1);
    expect(calls(h, 'colour.tintOffset.apply', true)).toHaveLength(before);
    expect(relays(h).at(-1)).toEqual({ colourId: 'col_a', styleId: 'sty_day', value: null });
  });

  it('only the newest answer is drawn while dry runs are in flight', async () => {
    let release: (() => void) | null = null;
    const h = mount({
      'colour.tintOffset.apply': (p) => {
        if (p['red'] === 10)
          return new Promise((r) => {
            release = () => {
              r(answer({ red: 200 }));
            };
          });
        return answer(p);
      },
    });
    await opened(h, 'offset');
    // The dialog asks for its starting settings first (all zero). Each step waits for the one before: a value typed while
    // an earlier dry run is in flight may be superseded unsent, which is what 20 is here for.
    await waitFor(() => {
      expect(calls(h, 'colour.tintOffset.apply', true)).toHaveLength(1);
    });
    typeIn('colour.tintOffset.red', 10);
    await waitFor(() => {
      expect(release).not.toBeNull();
    });
    typeIn('colour.tintOffset.red', 20);
    typeIn('colour.tintOffset.red', 30);
    act(() => {
      release?.();
    });
    await waitFor(() => {
      expect(calls(h, 'colour.tintOffset.apply', true).map((p) => p['red'])).toEqual([0, 10, 30]);
    });
    await waitFor(() => {
      expect(relays(h).length).toBeGreaterThan(0);
    });
    // The first (slow) answer changed col_b too; it was superseded and never drawn.
    expect(relays(h).some((r) => r.colourId === 'col_b')).toBe(false);
  });

  it('Tint Blend sends its colour and blending; a refusal stays on the dialog', async () => {
    const h = mount({
      'colour.tintBlend.apply': (p) =>
        p['dryRun'] === true
          ? ok({
              changed: [{ colourId: 'col_a', before: { rgba: '#000000FF' }, after: { rgba: '#000040FF' } }],
            })
          : fail('colour.paletteLocked', 'the palette is locked'),
    });
    await opened(h, 'blend');
    typeIn('colour.tintBlend.colour.field.b', 255);
    typeIn('colour.tintBlend.blending', 25);
    await waitFor(() => {
      expect(calls(h, 'colour.tintBlend.apply', true).at(-1)).toEqual({
        ...TARGET,
        colour: '#0000FFFF',
        blending: 25,
        dryRun: true,
      });
    });
    act(() => {
      el('colour.tintBlend.submit').click();
    });
    await waitFor(() => {
      expect(document.body.textContent).toContain('the palette is locked');
    });
    expect(document.querySelector('[data-tt-id="colour.tintBlend"]')).not.toBeNull();
  });
});

describe('the tint arithmetic', () => {
  it('sends only the active mode’s offsets, and reads a dry run’s changes', () => {
    const hsb = tintCall(
      { mode: 'offset', ...TARGET },
      { ...OFFSETS, mode: 'hsb', red: 9, hue: 30 },
      {
        colour: { r: 0, g: 0, b: 0, a: 255 },
        blending: 50,
      },
    );
    expect(hsb.params).toEqual({
      ...TARGET,
      mode: 'hsb',
      hue: 30,
      saturation: 0,
      brightness: 0,
      alpha: 0,
      blending: 100,
    });
    expect(
      changedOf({ changed: [{ colourId: 'c', before: {}, after: { rgba: '#000000FF' } }] })?.get('c'),
    ).toEqual({
      rgba: '#000000FF',
    });
    expect(changedOf({ changed: [{ colourId: 1 }] })).toBeNull();
    expect(changedOf(null)).toBeNull();
  });
});

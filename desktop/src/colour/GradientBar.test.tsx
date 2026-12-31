// M7 design note 3 §4.3: the gradient bar's gestures, through the editor's own window. Each changes the pending value
// only (relayed, nothing sent to the kernel until OK); a held drag shows what its release leaves; a click or a drag is
// decided by the click path; a drag away removes a stop unless two remain; Escape cancels a drag, not the editor; a
// drag that comes back to the committed value leaves nothing to commit.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { REMOVE_PX } from './GradientBar';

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

/** The bar's box in the window: 200 wide, 36 high (its strip and stop row). */
const BAR = { left: 0, top: 0, width: 200, height: 36 };

interface WireStop {
  position: number;
  rgba: string;
}

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    const r =
      this.dataset['ttId'] === 'colourEditor.gradientBar' ? BAR : { left: 0, top: 0, width: 0, height: 0 };
    return {
      ...r,
      x: r.left,
      y: r.top,
      right: r.left + r.width,
      bottom: r.top + r.height,
      toJSON: () => r,
    };
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function mount(stops: WireStop[]) {
  let value = stops;
  const swatch = () => ({
    colourId: 'col_sky',
    name: 'Sky',
    kind: 'linearGradient',
    deformable: false,
    values: { sty_day: { stops: value } },
  });
  const h: ScriptedHost = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'colour.swatch.get': () => ok({ paletteId: 'pal_1', index: 0, swatch: swatch(), resolved: {} }),
    'colour.swatch.set': (p) => {
      if (Array.isArray(p['stops'])) value = p['stops'] as WireStop[];
      return ok({ swatch: swatch() });
    },
    'colour.editor.close': (p) => {
      queueMicrotask(() => {
        h.event('shell.colourEditor', { open: false, commit: p['commit'] !== false });
      });
      return ok({});
    },
    'colour.editor.open': () => ok({}),
  });
  h.editorTarget = { paletteId: 'pal_1', colourId: 'col_sky', styleId: 'sty_day' };
  render(
    <HostProvider api={createHostApi(h)}>
      <App surface="colourEditor" />
    </HostProvider>,
  );
  return h;
}

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const field = (axis: string) => {
  const e = el(`colourEditor.field.${axis}`);
  return (e.querySelector('input') ?? (e as HTMLInputElement)).value;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const lastRelay = (h: ScriptedHost) =>
  (sent(h, 'colour_preview').at(-1) as { value: unknown } | undefined)?.value;
const stopIds = () =>
  Array.from(document.querySelectorAll('[data-tt-id^="colourEditor.stop."]:not([data-tt-removed])')).map(
    (e) => (e as HTMLElement).dataset['ttId']?.slice('colourEditor.stop.'.length),
  );
/** Two frames: the relay waits for the next one. */
const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

async function loaded(n: number) {
  await waitFor(() => {
    expect(stopIds()).toHaveLength(n);
  });
}

/** A press on `id` at (x0, y0), moves through `path`, a release at its last point. */
function drag(id: string, x0: number, y0: number, path: [number, number][]) {
  const t = el(id);
  act(() => {
    fireEvent.pointerDown(t, { button: 0, clientX: x0, clientY: y0 });
  });
  for (const [x, y] of path)
    act(() => {
      fireEvent.pointerMove(t, { clientX: x, clientY: y });
    });
  const [x, y] = path.at(-1) ?? [x0, y0];
  act(() => {
    fireEvent.pointerUp(t, { button: 0, clientX: x, clientY: y });
  });
}

const BW: WireStop[] = [
  { position: 0, rgba: '#000000FF' },
  { position: 1, rgba: '#FFFFFFFF' },
];

describe('the gradient bar (design note 3 §4.3)', () => {
  it('a click on a stop selects it; a click below the bar adds a stop with the colour there, selected', async () => {
    const h = mount(BW);
    await loaded(2);
    expect(field('r')).toBe('0');
    drag('colourEditor.stop.1', 200, 28, [[201, 29]]);
    expect(field('r')).toBe('255');
    expect(el('colourEditor.stop.1').getAttribute('aria-pressed')).toBe('true');
    await frames();
    expect(sent(h, 'colour_preview')).toEqual([]);
    const add = el('colourEditor.gradientBar.add');
    act(() => {
      fireEvent.pointerDown(add, { button: 0, clientX: 100, clientY: 28 });
      fireEvent.pointerUp(add, { button: 0, clientX: 100, clientY: 28 });
    });
    expect(stopIds()).toEqual(['0', '1', '2']);
    expect(el('colourEditor.stop.2').getAttribute('aria-pressed')).toBe('true');
    expect(field('r')).toBe('128');
    await frames();
    expect(lastRelay(h)).toEqual({
      stops: [
        { position: 0, rgba: '#000000FF' },
        { position: 0.5, rgba: '#808080FF' },
        { position: 1, rgba: '#FFFFFFFF' },
      ],
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
  });

  it('a sideways drag moves the stop, sorted, the held value equal to the released one; OK commits it once', async () => {
    const h = mount([...BW.slice(0, 1), { position: 0.5, rgba: '#FF0000FF' }, ...BW.slice(1)]);
    await loaded(3);
    const t = el('colourEditor.stop.0');
    act(() => {
      fireEvent.pointerDown(t, { button: 0, clientX: 0, clientY: 28 });
    });
    act(() => {
      fireEvent.pointerMove(t, { clientX: 180, clientY: 30 });
    });
    await frames();
    const held = lastRelay(h);
    expect(held).toEqual({
      stops: [
        { position: 0.5, rgba: '#FF0000FF' },
        { position: 0.9, rgba: '#000000FF' },
        { position: 1, rgba: '#FFFFFFFF' },
      ],
    });
    expect(el('colourEditor.stop.0').style.left).toBe('90%');
    act(() => {
      fireEvent.pointerUp(t, { button: 0, clientX: 180, clientY: 30 });
    });
    await frames();
    expect(lastRelay(h)).toEqual(held);
    // Past the end, a stop is clamped.
    drag('colourEditor.stop.0', 180, 28, [[400, 28]]);
    act(() => {
      el('colourEditor.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([
      {
        colourId: 'col_sky',
        styleId: 'sty_day',
        stops: [
          { position: 0.5, rgba: '#FF0000FF' },
          { position: 1, rgba: '#000000FF' },
          { position: 1, rgba: '#FFFFFFFF' },
        ],
      },
    ]);
  });

  it('a drag away removes the stop, back over the bar it returns; with two stops it only moves', async () => {
    const h = mount([...BW.slice(0, 1), { position: 0.5, rgba: '#FF0000FF' }, ...BW.slice(1)]);
    await loaded(3);
    const t = el('colourEditor.stop.1');
    act(() => {
      fireEvent.pointerDown(t, { button: 0, clientX: 100, clientY: 28 });
    });
    act(() => {
      fireEvent.pointerMove(t, { clientX: 100, clientY: BAR.height + REMOVE_PX + 1 });
    });
    expect(stopIds()).toEqual(['0', '2']);
    // Drawn, marked removed, while the pointer holds it.
    expect(el('colourEditor.stop.1').dataset['ttRemoved']).toBe('true');
    // At the bound it is not away yet.
    act(() => {
      fireEvent.pointerMove(t, { clientX: 60, clientY: BAR.height + REMOVE_PX });
    });
    expect(stopIds()).toEqual(['0', '1', '2']);
    act(() => {
      fireEvent.pointerMove(t, { clientX: 60, clientY: -REMOVE_PX - 1 });
    });
    act(() => {
      fireEvent.pointerUp(t, { button: 0, clientX: 60, clientY: -REMOVE_PX - 1 });
    });
    expect(stopIds()).toEqual(['0', '2']);
    expect(document.querySelector('[data-tt-id="colourEditor.stop.1"]')).toBeNull();
    await frames();
    expect(lastRelay(h)).toEqual({ stops: BW });
    // Two remain: the drag away moves the stop instead.
    drag('colourEditor.stop.2', 200, 28, [[150, BAR.height + REMOVE_PX + 40]]);
    expect(stopIds()).toEqual(['0', '2']);
    await frames();
    expect(lastRelay(h)).toEqual({
      stops: [
        { position: 0, rgba: '#000000FF' },
        { position: 0.75, rgba: '#FFFFFFFF' },
      ],
    });
  });

  it('Escape during a drag restores the value at the press and leaves the editor open', async () => {
    const h = mount(BW);
    await loaded(2);
    const t = el('colourEditor.stop.0');
    act(() => {
      fireEvent.pointerDown(t, { button: 0, clientX: 0, clientY: 28 });
    });
    act(() => {
      fireEvent.pointerMove(t, { clientX: 80, clientY: 28 });
    });
    await frames();
    expect(lastRelay(h)).toEqual({
      stops: [
        { position: 0.4, rgba: '#000000FF' },
        { position: 1, rgba: '#FFFFFFFF' },
      ],
    });
    act(() => {
      fireEvent.keyDown(document.body, { key: 'Escape' });
    });
    // Back to the committed value: no edit is left, and the committed value is drawn again.
    await frames();
    expect(lastRelay(h)).toBeNull();
    expect(sent(h, 'colour.editor.close')).toEqual([]);
    // The release after the cancel changes nothing.
    act(() => {
      fireEvent.pointerUp(t, { button: 0, clientX: 80, clientY: 28 });
    });
    expect(stopIds()).toEqual(['0', '1']);
    act(() => {
      el('colourEditor.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
  });

  it('a press that stays within the click slop is a click; a drag back to its place leaves nothing to commit', async () => {
    const h = mount(BW);
    await loaded(2);
    // Stop 0 is selected at first; a press on stop 1 that moves 3 pixels at most selects it and moves nothing.
    drag('colourEditor.stop.1', 200, 28, [[198, 30]]);
    expect(field('r')).toBe('255');
    drag('colourEditor.stop.0', 0, 28, [
      [3, 28],
      [1, 30],
    ]);
    await frames();
    expect(sent(h, 'colour_preview')).toEqual([]);
    expect(field('r')).toBe('0');
    expect(el('colourEditor.stop.0').getAttribute('aria-pressed')).toBe('true');
    drag('colourEditor.stop.1', 200, 28, [
      [120, 28],
      [200, 28],
    ]);
    await frames();
    expect(lastRelay(h)).toBeNull();
    act(() => {
      el('colourEditor.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
  });
});

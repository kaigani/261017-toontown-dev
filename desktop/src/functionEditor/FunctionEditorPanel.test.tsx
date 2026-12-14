// The function editor panel's gestures (05 §11.3; M6 C6.2b fix round, rulings F-99 and F-101):
// - the commit is computed from the release position, not the last move (F-99 item 1);
// - Escape and a lost capture cancel every plot gesture: nothing committed, the preview cleared (F-101 item 1);
// - a refresh between press and release: the drag follows the grabbed key by its id (a key inserted before it), and
//   ends with a status line, committing nothing, when that key changed under it (F-99 item 2);
// - a path projection's commits subtract the static offset of the plot's own answer (F-99 item 4), and a control point
//   moves along the projected axis only (F-99 item 3).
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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 48 },
  frame: 5,
  mode: 'staging',
  startScreenVisible: false,
};

const VIEW = { grid: true, zoomX: 1, zoomY: 1, showPanel: true, showToolbars: true, panelSide: 'bottom' };

const KEYS = [
  {
    id: 'ch_r/k1',
    frame: 4,
    value: 0,
    at: [40, 100],
    constant: false,
    right: [60, 90],
    rightOffset: { dt: 2, dv: 1 },
  },
  {
    id: 'ch_r/k2',
    frame: 20,
    value: 5,
    at: [200, 50],
    constant: false,
    left: [180, 60],
    leftOffset: { dt: -2, dv: -1 },
  },
  { id: 'ch_r/k3', frame: 30, value: -5, at: [300, 150], constant: false },
];

function answer(over: Record<string, unknown> = {}) {
  return {
    nodeId: 'el_bob',
    channel: 'rotation',
    projection: '',
    staticOffset: 0,
    frames: [0, 40],
    values: [-10, 10],
    width: 400,
    height: 200,
    curve: Array.from({ length: 401 }, (_, x) => 100 - x / 8),
    keys: KEYS,
    controlPoints: [],
    currentFrame: { frame: 5, x: 50 },
    rulers: { frames: [{ frame: 0, x: 0, label: '0' }], values: [{ value: 0, y: 100, label: '0°' }] },
    ...over,
  };
}

let plotNow: Record<string, unknown> = answer();

async function mount(
  editor: Record<string, unknown> = {},
  extra: Parameters<typeof createScriptedHost>[0] = {},
): Promise<ScriptedHost> {
  plotNow = answer();
  const h = createScriptedHost({
    ...extra,
    'app.state.get': () => ok(STATE),
    'anim.functionEditor.get': () =>
      ok({
        nodeId: 'el_bob',
        channel: 'rotation',
        projection: '',
        selectedFrames: [],
        syncFrame: false,
        view: VIEW,
        ...editor,
      }),
    'anim.function.list': () =>
      ok({
        channels: [
          {
            channel: 'rotation',
            curveType: 'spline',
            keyCount: 3,
            allowedCurveTypes: ['spline', 'interpolation'],
          },
        ],
      }),
    function_plot: () => plotNow,
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="functionEditor" />
    </HostProvider>,
  );
  await waitFor(() => {
    const c = document.querySelector('[data-tt-id="functionEditor.plot"]');
    if (!c?.getAttribute('data-tt-value')) throw new Error('no plot yet');
  });
  return h;
}

const canvas = () => {
  const c = document.querySelector('[data-tt-id="functionEditor.plot"]');
  if (!(c instanceof HTMLCanvasElement)) throw new Error('no plot canvas');
  return c;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const commits = (h: ScriptedHost) =>
  h.sent.filter(
    (s) => !s.dryRun && /^anim\.(function|path)\./.test(s.command) && !s.command.endsWith('.list'),
  );

interface Mods {
  shiftKey?: boolean;
  ctrlKey?: boolean;
  metaKey?: boolean;
  altKey?: boolean;
}
const press = (x: number, y: number, m: Mods = {}) => {
  fireEvent.pointerDown(canvas(), { button: 0, buttons: 1, clientX: x, clientY: y, pointerId: 1, ...m });
};
const move = (x: number, y: number, m: Mods = {}) => {
  fireEvent.pointerMove(canvas(), { buttons: 1, clientX: x, clientY: y, pointerId: 1, ...m });
};
const release = (x: number, y: number, m: Mods = {}) => {
  fireEvent.pointerUp(canvas(), { button: 0, clientX: x, clientY: y, pointerId: 1, ...m });
};

describe('the plot gestures (F-99, F-101)', () => {
  it('a value drag commits where the key is dropped, not where it last moved (F-99 item 1)', async () => {
    const h = await mount();
    press(200, 50);
    move(200, 60);
    // Values -10 to 10 over 200 px: row 60 is 4, row 80 (the drop) is 2.
    release(200, 80);
    await waitFor(() => {
      expect(sent(h, 'anim.function.key.set')).toEqual([
        { nodeId: 'el_bob', channel: 'rotation', frame: 20, value: 2 },
      ]);
    });
  });

  const gestures: [string, () => void, Mods][] = [
    [
      'value',
      () => {
        press(200, 50);
        move(200, 70);
      },
      {},
    ],
    [
      'timing',
      () => {
        press(200, 50, { shiftKey: true });
        move(240, 50, { shiftKey: true });
      },
      { shiftKey: true },
    ],
    [
      'duplicate',
      () => {
        press(200, 50, { ctrlKey: true, metaKey: true });
        move(240, 50, { ctrlKey: true, metaKey: true });
      },
      { ctrlKey: true, metaKey: true },
    ],
    [
      'handle',
      () => {
        press(60, 90);
        move(70, 80);
      },
      {},
    ],
  ];

  for (const [name, start, mods] of gestures) {
    it(`Escape during a held ${name} drag commits nothing and clears the preview (F-101 item 1)`, async () => {
      const h = await mount();
      act(start);
      act(() => {
        fireEvent.keyDown(window, { key: 'Escape' });
      });
      release(250, 120, mods);
      await new Promise((r) => setTimeout(r, 30));
      expect(commits(h)).toEqual([]);
    });

    it(`a lost capture during a held ${name} drag commits nothing (F-101 item 1)`, async () => {
      const h = await mount();
      act(start);
      act(() => {
        fireEvent.lostPointerCapture(canvas(), { pointerId: 1 });
      });
      release(250, 120, mods);
      await new Promise((r) => setTimeout(r, 30));
      expect(commits(h)).toEqual([]);
    });
  }

  it('a refresh between press and release: the drag follows the key by its id (F-99 item 2)', async () => {
    const h = await mount();
    press(200, 50);
    move(200, 60);
    // An agent inserts a key before it; the plot is read again while the drag is held.
    plotNow = answer({
      keys: [{ id: 'ch_r/k0', frame: 2, value: 1, at: [20, 90], constant: false }, ...KEYS],
    });
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      expect(
        (JSON.parse(canvas().getAttribute('data-tt-value') ?? '{}') as { keys: unknown[] }).keys.length,
      ).toBe(4);
    });
    release(200, 80);
    await waitFor(() => {
      expect(sent(h, 'anim.function.key.set')).toEqual([
        { nodeId: 'el_bob', channel: 'rotation', frame: 20, value: 2 },
      ]);
    });
  });

  it('a refresh that changes the grabbed key ends the drag with a status line and commits nothing (F-99 item 2)', async () => {
    const h = await mount();
    press(200, 50);
    move(200, 60);
    plotNow = answer({ keys: KEYS.map((k) => (k.id === 'ch_r/k2' ? { ...k, value: 7, at: [200, 30] } : k)) });
    act(() => {
      h.event('doc.changed', {});
    });
    // The drag ended at the refresh (the status line is the main window's: the OS-form row reads it).
    await waitFor(() => {
      expect(JSON.parse(canvas().getAttribute('data-tt-value') ?? '{}') as unknown).toMatchObject({
        keys: expect.arrayContaining([expect.objectContaining({ frame: 20, at: [200, 30] })]) as unknown,
      });
    });
    release(200, 80);
    await new Promise((r) => setTimeout(r, 30));
    expect(commits(h)).toEqual([]);
  });

  it("a path projection's value commit subtracts the answer's own static offset; a control point moves on its axis (F-99 items 3, 4)", async () => {
    const h = await mount({ channel: 'position', projection: 'x' });
    plotNow = answer({
      channel: 'position',
      projection: 'x',
      staticOffset: 3,
      controlPoints: [{ id: 'ch_p/mp_c', frame: 25, value: 2, at: [250, 80], selected: false }],
    });
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      expect(
        (JSON.parse(canvas().getAttribute('data-tt-value') ?? '{}') as { controls?: unknown[] }).controls
          ?.length,
      ).toBe(1);
    });
    press(200, 50);
    move(200, 60);
    release(200, 80);
    await waitFor(() => {
      // The drop's effective value 2, less the offset 3.
      expect(sent(h, 'anim.function.key.set')).toEqual([
        { nodeId: 'el_bob', channel: 'position.x', frame: 20, value: -1 },
      ]);
    });
    press(250, 80);
    move(250, 70);
    release(250, 60);
    await waitFor(() => {
      // Row 60 is 4; less the offset 3: x 1. The point's frame is not sent (only its value moves).
      expect(sent(h, 'anim.path.point.set')).toEqual([{ pointIds: ['ch_p/mp_c'], x: 1 }]);
    });
  });

  it("F-99 item 6: a path projection's Value shows and is typed in the coordinate unit (centimetres)", async () => {
    const h = await mount(
      { channel: 'position', projection: 'x', selectedFrames: [20] },
      {
        'prefs.get': () =>
          ok({ values: { 'staging.units.coordinate': 'centimetres', 'staging.units.showSuffix': false } }),
      },
    );
    plotNow = answer({ channel: 'position', projection: 'x', staticOffset: 1 });
    act(() => {
      h.event('doc.changed', {});
    });
    const field = await waitFor(() => {
      const f = document.querySelector('[data-tt-id="functionEditor.value"]');
      if (!(f instanceof HTMLInputElement) || f.value !== '12.7') throw new Error('no value in cm yet');
      return f;
    });
    // 2.54 cm is 1 field; less the static offset 1: the channel's own 0.
    fireEvent.change(field, { target: { value: '2.54' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.function.key.set')).toContainEqual({
        nodeId: 'el_bob',
        channel: 'position.x',
        frame: 20,
        value: 0,
      });
    });
  });

  it('F-102 item 7: the current-frame line follows playback (newest notice wins) and is right after stop', async () => {
    const h = await mount();
    const summary = () => JSON.parse(canvas().getAttribute('data-tt-value') ?? '{}') as { current?: number };
    expect(summary().current).toBe(5);
    const reads = () => h.sent.filter((s) => s.command === 'function_plot').length;
    const before = reads();
    expect(before).toBeGreaterThan(0);
    for (const frame of [6, 7, 8, 9]) {
      act(() => {
        h.event('app.state.changed', {
          changed: ['frame', 'playback'],
          state: { ...STATE, frame, playback: { playing: true } },
        });
      });
    }
    await waitFor(() => {
      expect(summary().current).toBe(9);
    });
    // The line follows the notices without a plot read per frame.
    expect(reads()).toBe(before);
    // The stop's notice: the line is at the frame playback stopped on.
    act(() => {
      h.event('app.state.changed', {
        changed: ['playback'],
        state: { ...STATE, frame: 12, playback: { playing: false } },
      });
    });
    await waitFor(() => {
      expect(summary().current).toBe(12);
    });
  });

  it('F-101 step 6: zero-length handles on a key: the first move picks the left or right handle, or the key', async () => {
    const zero = KEYS.map((k) => (k.frame === 20 ? { ...k, left: [200, 50], right: [200, 50] } : k));
    const run = async (to: [number, number]) => {
      const h = await mount({ selectedFrames: [20] });
      plotNow = answer({ keys: zero });
      act(() => {
        h.event('doc.changed', {});
      });
      await waitFor(() => {
        const v = JSON.parse(canvas().getAttribute('data-tt-value') ?? '{}') as {
          keys?: { frame: number; left?: unknown }[];
        };
        if (!v.keys?.some((k) => k.frame === 20 && k.left)) throw new Error('no zero-length handles yet');
      });
      act(() => {
        press(200, 50);
        move((200 + to[0]) / 2, (50 + to[1]) / 2);
        move(to[0], to[1]);
        release(to[0], to[1]);
      });
      await waitFor(() => {
        expect(sent(h, 'anim.function.key.set').length).toBe(1);
      });
      const p: Record<string, unknown> = sent(h, 'anim.function.key.set')[0] ?? {};
      cleanup();
      return p;
    };
    const right = await run([230, 52]);
    expect(right['right']).toBeDefined();
    expect(right['left']).toBeUndefined();
    const left = await run([170, 52]);
    expect(left['left']).toBeDefined();
    expect(left['right']).toBeUndefined();
    // Mostly vertical: the key under the handles drags its value.
    const value = await run([201, 20]);
    expect(value['left']).toBeUndefined();
    expect(value['right']).toBeUndefined();
    expect(typeof value['value']).toBe('number');
  });

  it('F-101 step 1: the header names the node shown (05 line 823), not its id; an unread name shows the id', async () => {
    await mount({}, { 'element.get': () => ok({ id: 'el_bob', name: 'Bob', type: 'drawing' }) });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="functionEditor.header"]')?.textContent).toBe(
        'rotation — Bob',
      );
    });
    cleanup();
    await mount();
    expect(document.querySelector('[data-tt-id="functionEditor.header"]')?.textContent).toBe(
      'rotation — el_bob',
    );
  });

  it('F-101 step 2: the motion path shows the curve type selector with no type enabled (it has none)', async () => {
    plotNow = answer({ channel: 'position', projection: 'x' });
    const h = createScriptedHost({
      'app.state.get': () => ok(STATE),
      'anim.functionEditor.get': () =>
        ok({
          nodeId: 'el_bob',
          channel: 'position',
          projection: 'x',
          selectedFrames: [],
          syncFrame: false,
          view: VIEW,
        }),
      'anim.function.list': () =>
        ok({ channels: [{ channel: 'position', curveType: null, keyCount: 3, allowedCurveTypes: [] }] }),
      function_plot: () => plotNow,
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="functionEditor" />
      </HostProvider>,
    );
    const select = await waitFor(() => {
      const e = document.querySelector('[data-tt-id="functionEditor.curveType"]');
      if (!(e instanceof HTMLSelectElement)) throw new Error('no curve type selector');
      return e;
    });
    // Disabled, a placeholder that sends nothing: no type can be chosen for the path.
    expect(select.disabled).toBe(true);
    expect(select.value).toBe('');
    expect(select.getAttribute('data-tt-gui-only')).toBe('placeholder');
    expect([...select.options].map((o) => o.value)).toEqual(['']);
  });

  it("Escape during a held control point drag commits nothing (F-101 item 1; a path projection's point)", async () => {
    const h = await mount({ channel: 'position', projection: 'x' });
    plotNow = answer({
      channel: 'position',
      projection: 'x',
      controlPoints: [{ id: 'ch_p/mp_c', frame: 12, value: 1, at: [120, 80], selected: false }],
    });
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      const v = JSON.parse(canvas().getAttribute('data-tt-value') ?? '{}') as { controls?: unknown[] };
      if (!v.controls?.length) throw new Error('no control point yet');
    });
    act(() => {
      press(120, 80);
      move(120, 70);
      move(120, 60);
    });
    act(() => {
      fireEvent.keyDown(window, { key: 'Escape' });
    });
    release(120, 60);
    await new Promise((r) => setTimeout(r, 30));
    expect(commits(h)).toEqual([]);
  });

  it('the window losing focus during a held drag cancels it (Windows takes Ctrl+Escape for its Start menu)', async () => {
    const h = await mount();
    act(() => {
      press(200, 50, { ctrlKey: true, metaKey: true });
      move(240, 50, { ctrlKey: true, metaKey: true });
    });
    act(() => {
      fireEvent.blur(window);
    });
    release(240, 50, { ctrlKey: true, metaKey: true });
    await new Promise((r) => setTimeout(r, 30));
    expect(commits(h)).toEqual([]);
  });

  it("a motion point selected after the plot was read: the plot is read again (its control points' selection)", async () => {
    const h = await mount();
    const reads = () => h.sent.filter((s) => s.command === 'function_plot').length;
    const before = reads();
    act(() => {
      h.event('edit.selection.changed', { context: 'functionEditor', ids: ['ch_p/mp_c'] });
    });
    await waitFor(() => {
      expect(reads()).toBeGreaterThan(before);
    });
    // Another context's selection reads nothing more.
    const now = reads();
    act(() => {
      h.event('edit.selection.changed', { context: 'staging', ids: ['el_bob'] });
    });
    await new Promise((r) => setTimeout(r, 30));
    expect(reads()).toBe(now);
  });

  it('a typed angle on a zero-length handle gives it a third of the gap to the neighbouring key', async () => {
    const zero = KEYS.map((k) =>
      k.frame === 20
        ? {
            ...k,
            left: [200, 50],
            right: [200, 50],
            leftOffset: { dt: 0, dv: 0 },
            rightOffset: { dt: 0, dv: 0 },
          }
        : k,
    );
    const h = await mount({ selectedFrames: [20] });
    plotNow = answer({ keys: zero });
    act(() => {
      h.event('doc.changed', {});
    });
    const field = await waitFor(() => {
      const f = document.querySelector('[data-tt-id="functionEditor.rightAngle"]');
      if (!(f instanceof HTMLInputElement)) throw new Error('no right angle field');
      return f;
    });
    fireEvent.change(field, { target: { value: '10' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.function.key.set').length).toBe(1);
    });
    const p: Record<string, unknown> = sent(h, 'anim.function.key.set')[0] ?? {};
    const r = p['right'] as { dt: number; dv: number };
    // The next key is at 30: a third of the 10-frame gap, turned 10 degrees.
    expect(Math.hypot(r.dt, r.dv)).toBeCloseTo(10 / 3, 6);
    expect(r.dt).toBeGreaterThan(0);
    expect(r.dv).toBeGreaterThan(0);
  });

  it("F-101 step 7: after refused field values, a click on Constant segment sets the segment (the reviewer's sequence)", async () => {
    const h = await mount(
      { selectedFrames: [20] },
      {
        'anim.function.key.set': (p: unknown) =>
          (p as { newFrame?: unknown }).newFrame === 30
            ? fail('anim.keyExists', 'a key exists at frame 30', { frame: 30 })
            : ok({ modifiedIds: [] }),
      },
    );
    const field = (id: string) =>
      waitFor(() => {
        const f = document.querySelector(`[data-tt-id="functionEditor.${id}"]`);
        if (!(f instanceof HTMLInputElement)) throw new Error(`no ${id}`);
        return f;
      });
    const value = await field('value');
    fireEvent.change(value, { target: { value: 'abc' } });
    fireEvent.keyDown(value, { key: 'Enter' });
    const frame = await field('frame');
    fireEvent.change(frame, { target: { value: '30' } });
    fireEvent.keyDown(frame, { key: 'Enter' });
    // The refused frame returns the field to the key's own frame.
    await waitFor(() => {
      expect(frame.value).toBe('20');
    });
    const constant = await field('constant');
    fireEvent.blur(frame);
    fireEvent.click(constant);
    await waitFor(() => {
      expect(sent(h, 'anim.function.key.set')).toContainEqual({
        nodeId: 'el_bob',
        channel: 'rotation',
        frame: 20,
        constantSegment: true,
      });
    });
  });

  it('F-105 item 1: while the plot of the new state is read, the old plot takes no press and no field commits', async () => {
    const h = await mount({ selectedFrames: [20] });
    // The state moves to node B; B's plot answer is held back.
    let resolveB: (v: unknown) => void = () => undefined;
    plotNow = answer();
    const pending = new Promise((r) => {
      resolveB = r;
    });
    h.handlers['function_plot'] = () => pending;
    act(() => {
      h.event('shell.functionEditor', {
        nodeId: 'el_b',
        channel: 'rotation',
        projection: '',
        selectedFrames: [20],
        syncFrame: false,
        view: VIEW,
      });
    });
    await new Promise((r) => setTimeout(r, 30));
    // A's key at 20 is still drawn: a drag on it commits nothing.
    act(() => {
      press(200, 50);
      move(200, 70);
      release(200, 90);
    });
    await new Promise((r) => setTimeout(r, 30));
    expect(commits(h)).toEqual([]);
    // No value field shows A's values for B.
    expect(document.querySelector('[data-tt-id="functionEditor.value"]')).toBeNull();
    // B's answer arrives: the fields come back, for B.
    act(() => {
      resolveB(answer({ nodeId: 'el_b' }));
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="functionEditor.value"]')).not.toBeNull();
    });
  });

  it('F-105 item 1: a held drag whose state moves on ends with the changed-key line and commits nothing', async () => {
    const h = await mount({ selectedFrames: [20] });
    act(() => {
      press(200, 50);
      move(200, 70);
    });
    act(() => {
      h.event('shell.functionEditor', {
        nodeId: 'el_b',
        channel: 'rotation',
        projection: '',
        selectedFrames: [20],
        syncFrame: false,
        view: VIEW,
      });
    });
    act(() => {
      release(200, 90);
    });
    await new Promise((r) => setTimeout(r, 30));
    expect(commits(h)).toEqual([]);
  });

  it('F-105 item 2: the Delete button removes a selected control point', async () => {
    const h = await mount({ channel: 'position', projection: 'x' });
    plotNow = answer({
      channel: 'position',
      projection: 'x',
      controlPoints: [{ id: 'ch_p/mp_c', frame: 12, value: 1, at: [120, 80], selected: true }],
    });
    act(() => {
      h.event('doc.changed', {});
    });
    const button = await waitFor(() => {
      const b = document.querySelector('[data-tt-id="functionEditor.deleteKey"]');
      if (!(b instanceof HTMLButtonElement) || b.disabled) throw new Error('no enabled Delete');
      return b;
    });
    fireEvent.click(button);
    await waitFor(() => {
      expect(sent(h, 'anim.path.point.remove')).toEqual([{ pointIds: ['ch_p/mp_c'] }]);
    });
  });

  it('F-104 item 1: the pivot path is one picker entry with a Pivot X / Pivot Y selector', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok(STATE),
      'anim.functionEditor.get': () =>
        ok({
          nodeId: 'el_bob',
          channel: 'pivot.y',
          projection: '',
          selectedFrames: [],
          syncFrame: false,
          view: VIEW,
        }),
      'anim.function.list': () =>
        ok({
          channels: ['position', 'pivot.x', 'pivot.y', 'rotation'].map((c) => ({
            channel: c,
            curveType: c === 'position' ? null : 'interpolation',
            keyCount: 2,
            allowedCurveTypes: c === 'position' ? [] : ['spline', 'interpolation'],
          })),
        }),
      function_plot: () => answer({ channel: 'pivot.y' }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="functionEditor" />
      </HostProvider>,
    );
    const channel = await waitFor(() => {
      const e = document.querySelector('[data-tt-id="functionEditor.channel"]');
      if (!(e instanceof HTMLSelectElement) || e.options.length < 3) throw new Error('no channel list');
      return e;
    });
    expect([...channel.options].map((o) => o.textContent)).toEqual(['motion path', 'pivot path', 'rotation']);
    expect(channel.value).toBe('pivot.x');
    const pivot = document.querySelector('[data-tt-id="functionEditor.pivotProjection"]');
    if (!(pivot instanceof HTMLSelectElement)) throw new Error('no pivot projection');
    expect(pivot.value).toBe('pivot.y');
    fireEvent.change(pivot, { target: { value: 'pivot.x' } });
    await waitFor(() => {
      expect(sent(h, 'anim.functionEditor.open')).toContainEqual({ nodeId: 'el_bob', channel: 'pivot.x' });
    });
  });

  it('F-104 item 2: the wheel zooms the plot about the pointer; Shift scrolls its frames', async () => {
    const h = await mount();
    const reads = () => h.sent.filter((x) => x.command === 'function_plot').map((x) => x.params);
    const before = reads().length;
    act(() => {
      fireEvent.wheel(canvas(), { deltaY: -200, clientX: 200, clientY: 100 });
    });
    await waitFor(() => {
      expect(reads().length).toBeGreaterThan(before);
    });
    const zoomed = reads()[reads().length - 1] as { frames?: number[] };
    expect(zoomed.frames?.[1] ?? 0).toBeLessThan(40);
    expect(zoomed.frames?.[0] ?? -1).toBeGreaterThan(0);
  });

  it('F-103: the header marks the current element shown because nothing is selected', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok({ ...STATE, element: { id: 'el_bob', name: 'Bob', type: 'drawing' } }),
      'anim.functionEditor.get': () =>
        ok({
          nodeId: 'el_bob',
          channel: 'rotation',
          projection: '',
          selectedFrames: [],
          syncFrame: false,
          view: VIEW,
        }),
      'anim.function.list': () => ok({ channels: [] }),
      'element.get': () => ok({ id: 'el_bob', name: 'Bob', type: 'drawing' }),
      'edit.selection.get': () => ok({ context: 'staging', ids: [] }),
      function_plot: () => answer(),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="functionEditor" />
      </HostProvider>,
    );
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="functionEditor.header"]')?.textContent).toBe(
        'rotation — Bob (current element)',
      );
    });
  });

  it('F-106 item 2: a click with no move on a key under zero-length handles selects the key', async () => {
    const zero = KEYS.map((k) => (k.frame === 20 ? { ...k, left: [200, 50], right: [200, 50] } : k));
    const h = await mount();
    plotNow = answer({ keys: zero });
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      const v = JSON.parse(canvas().getAttribute('data-tt-value') ?? '{}') as {
        keys?: { frame: number; left?: unknown }[];
      };
      if (!v.keys?.some((k) => k.frame === 20 && k.left)) throw new Error('no zero-length handles yet');
    });
    act(() => {
      press(200, 50);
      release(200, 50);
    });
    await waitFor(() => {
      expect(sent(h, 'edit.selection.set')).toContainEqual({ context: 'functionEditor', ids: ['ch_r/k2'] });
    });
  });
});

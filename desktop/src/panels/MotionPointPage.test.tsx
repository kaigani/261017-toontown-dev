// The Properties panel's Motion point page (05 §9.4; design note 10 §4): the selected motion points from the window's
// `motion_points` read; every change one `anim.path.point.set` naming every selected point; a keyframe's frame and its
// values at that frame editable, a control point's frame read-only; the TCB sliders preview the path through
// `tt-path-preview` and commit one step on release; the page reads again when the selection changes.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { PATH_PREVIEW_EVENT } from './MotionPointPage';
import { parseMotionPoints, selectionFacts } from './motionPointModel';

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
  frame: 5,
  mode: 'staging',
  startScreenVisible: false,
};

const KEY = {
  id: 'ch_1/mp_k',
  nodeId: 'el_bob',
  nodeName: 'Bob',
  kind: 'key',
  frame: 6,
  x: 1.5,
  y: -2,
  z: 0,
  tension: 0,
  continuity: 0.25,
  bias: 0,
  constantSegment: false,
  lockDepth: false,
  arcLength: 0,
  atFrame: { rotation: 30, scale: { x: 2, y: 4 }, pivot: { x: 0.5, y: 0 } },
};
const CONTROL = {
  id: 'ch_1/mp_c',
  nodeId: 'el_bob',
  nodeName: 'Bob',
  kind: 'control',
  frame: 9.5,
  x: 3,
  y: 0,
  z: 0,
  tension: 0.5,
  continuity: 0,
  bias: 0,
  arcLength: 4,
};

async function page(
  points: () => unknown[],
  extra: Parameters<typeof createScriptedHost>[0] = {},
): Promise<ScriptedHost> {
  const h = createScriptedHost({
    ...extra,
    'app.state.get': () => ok(STATE),
    motion_points: () => ({ points: points() }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="properties" />
    </HostProvider>,
  );
  const tab = await waitFor(() => {
    const t = document.querySelector('[data-tt-id="properties.page.motionPoint"]');
    if (!(t instanceof HTMLElement)) throw new Error('no Motion point tab');
    return t;
  });
  fireEvent.click(tab);
  return h;
}

const el = <T extends Element>(id: string, kind: new () => T): T => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof kind)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

describe('the motion point model', () => {
  it('parses the read and states the selection', () => {
    const pts = parseMotionPoints({ points: [KEY, CONTROL] });
    expect(pts.map((p) => [p.kind, p.atFrame !== null])).toEqual([
      ['key', true],
      ['control', false],
    ]);
    expect(selectionFacts(pts)).toEqual({ owner: 'Bob', allKeys: false, ids: ['ch_1/mp_k', 'ch_1/mp_c'] });
    expect(
      selectionFacts([...pts, { ...pts[0], id: 'x', nodeName: 'Ann' } as (typeof pts)[number]]).owner,
    ).toBe('Several nodes');
    expect(() => parseMotionPoints({ points: [{ ...KEY, kind: 'bezier' }] })).toThrow(/kind/);
    expect(() => parseMotionPoints({})).toThrow(/points/);
  });
});

describe('the Motion point page (05 §9.4)', () => {
  it('with nothing selected it says so', async () => {
    await page(() => []);
    await waitFor(() => {
      expect(el('properties.motionPoint.none', HTMLElement).textContent).toMatch(/No motion point/);
    });
  });

  it('a keyframe: its owner, frame and values at the frame; a change is one command naming the point', async () => {
    const h = await page(() => [KEY]);
    await waitFor(() => {
      expect(el('properties.motionPoint.owner', HTMLElement).textContent).toBe('Bob');
    });
    expect(el('properties.motionPoint.frame', HTMLInputElement).value).toBe('6');
    expect(el('properties.motionPoint.rotation', HTMLInputElement).value).toBe('30');
    const lock = el('properties.motionPoint.lockInTime', HTMLInputElement);
    expect(lock.checked).toBe(true);
    fireEvent.click(lock);
    await waitFor(() => {
      expect(sent(h, 'anim.path.point.set')).toContainEqual({ pointIds: ['ch_1/mp_k'], lockInTime: false });
    });
    const x = el('properties.motionPoint.x', HTMLInputElement);
    fireEvent.change(x, { target: { value: '2.25' } });
    fireEvent.keyDown(x, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.path.point.set')).toContainEqual({ pointIds: ['ch_1/mp_k'], x: 2.25 });
    });
  });

  it('a keyframe and a control point: the frame is read-only, no values at a frame, a change names both', async () => {
    const h = await page(() => [KEY, CONTROL]);
    await waitFor(() => {
      expect(el('properties.motionPoint.count', HTMLElement).textContent).toMatch(/2 points/);
    });
    expect(el('properties.motionPoint.frame', HTMLElement).tagName).toBe('SPAN');
    expect(document.querySelector('[data-tt-id="properties.motionPoint.rotation"]')).toBeNull();
    expect(el('properties.motionPoint.constantSegment', HTMLInputElement).disabled).toBe(true);
    const y = el('properties.motionPoint.y', HTMLInputElement);
    fireEvent.change(y, { target: { value: '1' } });
    fireEvent.keyDown(y, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.path.point.set')).toContainEqual({ pointIds: ['ch_1/mp_k', 'ch_1/mp_c'], y: 1 });
    });
  });

  it('a TCB drag previews the path and commits one step on release', async () => {
    const h = await page(() => [KEY]);
    const previews: unknown[] = [];
    const listen = (e: Event) => previews.push((e as CustomEvent).detail);
    window.addEventListener(PATH_PREVIEW_EVENT, listen);
    try {
      const tension = await waitFor(() => el('properties.motionPoint.tension', HTMLInputElement));
      fireEvent.change(tension, { target: { value: '0.4' } });
      fireEvent.change(tension, { target: { value: '0.6' } });
      expect(previews).toEqual([
        { pointIds: ['ch_1/mp_k'], tension: 0.4 },
        { pointIds: ['ch_1/mp_k'], tension: 0.6 },
      ]);
      expect(sent(h, 'anim.path.point.set')).toEqual([]);
      fireEvent.pointerUp(tension);
      await waitFor(() => {
        expect(sent(h, 'anim.path.point.set')).toEqual([{ pointIds: ['ch_1/mp_k'], tension: 0.6 }]);
      });
      expect(previews.at(-1)).toBeNull();
    } finally {
      window.removeEventListener(PATH_PREVIEW_EVENT, listen);
    }
  });

  it('F-99 item 6: the position and the pivots show and are typed in the coordinate unit (centimetres)', async () => {
    const h = await page(() => [KEY], {
      'prefs.get': () =>
        ok({ values: { 'staging.units.coordinate': 'centimetres', 'staging.units.showSuffix': false } }),
    });
    await waitFor(() => {
      expect(el('properties.motionPoint.x', HTMLInputElement).value).toBe('3.81');
    });
    expect(el('properties.motionPoint.y', HTMLInputElement).value).toBe('-5.08');
    expect(el('properties.motionPoint.pivotX', HTMLInputElement).value).toBe('1.27');
    const x = el('properties.motionPoint.x', HTMLInputElement);
    fireEvent.change(x, { target: { value: '2.54' } });
    fireEvent.keyDown(x, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.path.point.set')).toContainEqual({ pointIds: ['ch_1/mp_k'], x: 1 });
    });
  });

  it('reads again when the selection changes', async () => {
    let now: unknown[] = [];
    const h = await page(() => now);
    await waitFor(() => {
      expect(el('properties.motionPoint.none', HTMLElement)).toBeTruthy();
    });
    now = [CONTROL];
    act(() => {
      h.event('edit.selection.changed', { context: 'functionEditor' });
    });
    await waitFor(() => {
      expect(el('properties.motionPoint.frame', HTMLElement).textContent).toBe('9.50');
    });
  });

  it("05 §9.4's actions: add a keyframe or a control point, remove the selected, previous and next", async () => {
    const h = await page(() => [KEY], {
      'anim.path.point.add': () => ok({ pointId: 'ch_1/mp_n', frame: 5 }),
      'anim.path.point.remove': () => ok({ removed: ['ch_1/mp_k'] }),
      'anim.path.point.select': () => ok({ pointIds: ['ch_1/mp_c'] }),
    });
    const click = async (id: string) => {
      const b = await waitFor(() => el(`properties.motionPoint.${id}`, HTMLButtonElement));
      await waitFor(() => {
        expect(b.disabled).toBe(false);
      });
      fireEvent.click(b);
    };
    await click('addKey');
    await click('addControl');
    await click('remove');
    await click('next');
    await click('previous');
    await waitFor(() => {
      expect(sent(h, 'anim.path.point.add')).toEqual([
        { nodeId: 'el_bob', kind: 'key' },
        { nodeId: 'el_bob', kind: 'control' },
      ]);
      expect(sent(h, 'anim.path.point.remove')).toEqual([{ pointIds: ['ch_1/mp_k'] }]);
      expect(sent(h, 'anim.path.point.select')).toEqual([
        { nodeId: 'el_bob', relation: 'next' },
        { nodeId: 'el_bob', relation: 'prev' },
      ]);
    });
  });
});

// The Properties panel's transform fields (05 §8.1-§8.2, §1.2; rulings F-5, F-19 item 1; design note 4 §3.7): the
// fields show the node's static values and commit them with `anim.transform.set {target: "static"}`, one command per
// commit; Keep proportions keeps the scale ratio; distances show in the display unit with the direction suffix and
// read typed suffixes; the options send `anim.node.options.set`; a field whose channel is animated at the current frame
// carries F-5's hint from `anim.evaluate`; a refused value returns the field to the kernel's value with the reason.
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
import { formatDistance, hintOf, parseDistance, tidy } from './transformModel';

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

const facts = (id: string, elementType: string) => ({
  id,
  name: id,
  elementType,
  start: 1,
  duration: 12,
  loops: 1,
  annotation: false,
  role: 'normal',
  deformable: false,
});

const node = (kind: string, options: Record<string, unknown> = {}) => ({
  id: 'n',
  kind,
  static: {
    position: { x: 1.5, y: -2, z: 0 },
    rotation: 30,
    skew: 0,
    scale: { x: 2, y: 4 },
    ...(kind === 'peg'
      ? { pivot: { x: 0, y: 0 } }
      : { rotationPivot: { x: 0, y: 0 }, scalePivot: { x: 0, y: 0 } }),
  },
  options: { keepProportions: false, orientToPath: false, ...options },
  channels: [],
  loop: { loops: 1, loopType: null, positionLoop: null, cycleLength: null },
  parentId: null,
  childIds: [],
});

const evaluation = (animated: Record<string, unknown>) => ({
  frames: [
    {
      frame: 5,
      nodes: [
        {
          id: 'n',
          kind: 'drawing',
          localFrame: 5,
          animated: {
            position: { x: 0, y: 0, z: 0 },
            rotation: 0,
            scale: { x: 1, y: 1 },
            skew: 0,
            pivot: { x: 0, y: 0 },
            velocity: 0,
            orientAngle: 0,
            ...animated,
          },
        },
      ],
    },
  ],
});

async function page(opts: {
  kind: 'drawing' | 'peg';
  options?: Record<string, unknown>;
  animated?: Record<string, unknown>;
  prefs?: Record<string, unknown>;
  /** The current frame `cell.selection.get` answers (a test moves it). */
  at?: { frame: number };
}): Promise<ScriptedHost> {
  const id = opts.kind === 'peg' ? 'el_peg' : 'el_bob';
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({
        elementIds: [],
        from: 0,
        to: 0,
        rowsSelected: 0,
        currentElementId: id,
        currentFrame: opts.at?.frame ?? 5,
      }),
    'element.get': () => ok(facts(id, opts.kind)),
    'anim.key.list': () => ok({ keys: [] }),
    'anim.node.get': () => ok(node(opts.kind, opts.options)),
    'anim.evaluate': () => ok(evaluation(opts.animated ?? {})),
    'prefs.get': () => ok({ values: opts.prefs ?? {} }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="properties" />
    </HostProvider>,
  );
  const tab = await waitFor(() => {
    const t = document.querySelector('[data-tt-id="properties.page.element"]');
    if (!(t instanceof HTMLElement)) throw new Error('no Element tab');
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

async function field(id: string): Promise<HTMLInputElement> {
  return waitFor(() => {
    const f = el(id, HTMLInputElement);
    if (f.disabled) throw new Error(`${id} is disabled`);
    return f;
  });
}

function type(f: HTMLInputElement, text: string) {
  fireEvent.change(f, { target: { value: text } });
  fireEvent.keyDown(f, { key: 'Enter' });
}

describe('the distance and hint rules', () => {
  it('a distance shows its direction suffix in place of the minus sign, and reads it back', () => {
    const x = { pos: 'E', neg: 'W' };
    expect(formatDistance(3.5, x, true)).toBe('3.5 E');
    expect(formatDistance(-1.25, x, true)).toBe('1.25 W');
    expect(formatDistance(-1.25, x, false)).toBe('-1.25');
    expect(formatDistance(0, x, true)).toBe('0');
    expect(parseDistance('3.5 W', {}, x)).toEqual({ ok: true, value: -3.5 });
    expect(parseDistance('2e', {}, x)).toEqual({ ok: true, value: 2 });
    expect(parseDistance('-4', {}, x)).toEqual({ ok: true, value: -4 });
    expect(parseDistance('1e2', {}, x)).toEqual({ ok: true, value: 100 });
    const wrong = parseDistance('3 N', {}, x);
    expect(wrong.ok).toBe(false);
    expect(parseDistance('', {}, x).ok).toBe(false);
  });

  it("the hint appears only where the channel's animated value is not its identity", () => {
    expect(hintOf(0, 'adds', tidy)).toBeNull();
    expect(hintOf(1, 'multiplies', tidy)).toBeNull();
    expect(hintOf(null, 'adds', tidy)).toBeNull();
    expect(hintOf(12.5, 'adds', tidy)).toBe('Static value; the animation adds 12.5 at this frame.');
    expect(hintOf(1.5, 'multiplies', tidy)).toBe(
      'Static value; the animation multiplies it by 1.5 at this frame.',
    );
  });
});

describe('the transform fields', () => {
  it("show the element's static values and commit each as one static anim.transform.set", async () => {
    const h = await page({ kind: 'drawing' });
    const rotation = await field('properties.element.rotation');
    expect(rotation.value).toBe('30');
    expect(el('properties.element.offsetEW', HTMLInputElement).value).toBe('1.5 E');
    expect(el('properties.element.offsetNS', HTMLInputElement).value).toBe('2 S');
    type(rotation, '45');
    type(el('properties.element.offsetNS', HTMLInputElement), '3 N');
    type(el('properties.element.scaleEW', HTMLInputElement), '3');
    type(el('properties.element.rotationPivotEW', HTMLInputElement), '0.5 W');
    await waitFor(() => {
      expect(sent(h, 'anim.transform.set')).toEqual([
        { nodeIds: ['el_bob'], target: 'static', rotation: 45 },
        { nodeIds: ['el_bob'], target: 'static', position: { y: 3 } },
        { nodeIds: ['el_bob'], target: 'static', scale: { x: 3 } },
        { nodeIds: ['el_bob'], target: 'static', rotationPivot: { x: -0.5 } },
      ]);
    });
  });

  it('Keep proportions sends both scale values in the kept ratio', async () => {
    const h = await page({ kind: 'drawing', options: { keepProportions: true } });
    type(await field('properties.element.scaleEW'), '3');
    await waitFor(() => {
      expect(sent(h, 'anim.transform.set')).toEqual([
        { nodeIds: ['el_bob'], target: 'static', scale: { x: 3, y: 6 } },
      ]);
    });
    expect(el('properties.element.keepProportions', HTMLInputElement).checked).toBe(true);
  });

  it('distances show in the display unit and are sent in fields', async () => {
    const h = await page({
      kind: 'drawing',
      prefs: { 'staging.units.coordinate': 'centimetres', 'staging.units.showSuffix': false },
    });
    await waitFor(() => {
      expect(el('properties.element.offsetEW', HTMLInputElement).value).toBe('3.81');
    });
    type(el('properties.element.offsetEW', HTMLInputElement), '5.08');
    await waitFor(() => {
      expect(sent(h, 'anim.transform.set')).toEqual([
        { nodeIds: ['el_bob'], target: 'static', position: { x: 2 } },
      ]);
    });
  });

  it("a peg's options and pivot send anim.node.options.set and the static pivot", async () => {
    const h = await page({
      kind: 'peg',
      options: { pivotAppliesTo: 'rotation', useChildDrawingPivot: false },
    });
    type(await field('properties.peg.pivotEW'), '1 E');
    fireEvent.click(el('properties.peg.orientToPath', HTMLInputElement));
    fireEvent.click(el('properties.peg.groupOnExport', HTMLInputElement));
    fireEvent.change(el('properties.peg.pivotAppliesTo', HTMLSelectElement), { target: { value: 'both' } });
    await waitFor(() => {
      expect(sent(h, 'anim.transform.set')).toEqual([
        { nodeIds: ['el_peg'], target: 'static', pivot: { x: 1 } },
      ]);
      expect(sent(h, 'anim.node.options.set')).toEqual([
        { nodeIds: ['el_peg'], orientToPath: true },
        { nodeIds: ['el_peg'], groupOnExport: true },
        { nodeIds: ['el_peg'], pivotAppliesTo: 'both' },
      ]);
    });
  });

  it("an animated channel's field carries F-5's hint from anim.evaluate; the others do not", async () => {
    const h = await page({ kind: 'drawing', animated: { rotation: 15, scale: { x: 1, y: 1.5 } } });
    await waitFor(() => {
      expect(el('properties.element.rotation.hint', HTMLElement).textContent).toBe(
        'Static value; the animation adds 15 at this frame.',
      );
    });
    expect(el('properties.element.scaleNS.hint', HTMLElement).textContent).toBe(
      'Static value; the animation multiplies it by 1.5 at this frame.',
    );
    expect(document.querySelector('[data-tt-id="properties.element.skew.hint"]')).toBeNull();
    expect(sent(h, 'anim.evaluate')[0]).toEqual({ nodeIds: ['el_bob'], frames: [5], include: ['animated'] });
  });

  it('playback queues no read per frame: the node is read without a frame, the hint once playback stops', async () => {
    // CI's D-39 Play/Stop row (run 47041121239): each frame change re-read the node and the hint, doubling the
    // engine's work per played frame.
    const at = { frame: 5 };
    const h = await page({ kind: 'drawing', animated: { rotation: 15 }, at });
    await waitFor(() => {
      expect(el('properties.element.rotation.hint', HTMLElement).textContent).toContain('adds 15');
    });
    expect(sent(h, 'anim.node.get')[0]).toEqual({ nodeId: 'el_bob' });
    const nodes = sent(h, 'anim.node.get').length;
    const hints = sent(h, 'anim.evaluate').length;
    const selections = sent(h, 'cell.selection.get').length;
    for (let f = 6; f <= 10; f++) {
      at.frame = f;
      h.event('timeline.currentFrame.changed', { sceneId: 'sc_1', frame: f, source: 'playback' });
    }
    await waitFor(() => {
      expect(sent(h, 'cell.selection.get').length).toBeGreaterThan(selections);
    });
    expect(sent(h, 'anim.node.get').length).toBe(nodes);
    expect(sent(h, 'anim.evaluate').length).toBe(hints);
    // While playback runs the hint is not read at all, however long a frame stays (F-45 item 7).
    await act(async () => {
      await new Promise((r) => setTimeout(r, 400));
    });
    expect(sent(h, 'anim.evaluate').length).toBe(hints);
    await act(async () => {
      h.event('playback.stopped', { sceneId: 'sc_1', frame: 10, reason: 'user' });
      await Promise.resolve();
    });
    await waitFor(
      () => {
        expect(sent(h, 'anim.evaluate').length).toBe(hints + 1);
      },
      { timeout: 2000 },
    );
    expect(sent(h, 'anim.evaluate').at(-1)).toEqual({
      nodeIds: ['el_bob'],
      frames: [10],
      include: ['animated'],
    });
    expect(sent(h, 'anim.node.get').length).toBe(nodes);
  });

  it('every animatable field has the function editor beside it, disabled with its owner', async () => {
    await page({ kind: 'drawing' });
    await field('properties.element.rotation');
    for (const id of ['rotation', 'skew', 'offsetFB', 'scaleNS']) {
      const b = el(`properties.element.${id}.function`, HTMLButtonElement);
      expect(b.disabled).toBe(true);
      expect(b.title).toContain('M6 C6.2');
    }
    // The element's rotation and scale pivots are static only: no function editor.
    expect(document.querySelector('[data-tt-id="properties.element.rotationPivotEW.function"]')).toBeNull();
  });

  it("a refused value returns the field to the kernel's value with the reason under it", async () => {
    const h = await page({ kind: 'drawing' });
    h.handlers['anim.transform.set'] = () =>
      fail('anim.valueOutOfRange', 'scale must be at least 0.001 in magnitude', { min: 0.001 });
    const scale = await field('properties.element.scaleEW');
    type(scale, '0');
    await waitFor(() => {
      // The status line's words under the field too (one wording, ruling F-45 item 3).
      expect(scale.getAttribute('data-tt-problem')).toBe(
        'Set transform: scale must be at least 0.001 in magnitude',
      );
    });
    expect(scale.value).toBe('2');
  });

  it('a skew outside -89 to 89 is refused in the field and on the status line in one wording, nothing sent', async () => {
    // Ruling F-45 item 3 (C61B-R1S-03; 05 lines 563-565, E-82 item 5): the field's own refusal goes through the one
    // reporter with `anim.valueOutOfRange` and the range; the field and the status line show the same line.
    const lines: string[] = [];
    const on = (e: Event) => {
      lines.push((e as CustomEvent<{ text?: string } | null>).detail?.text ?? '');
    };
    window.addEventListener('tt-status-line', on);
    try {
      const h = await page({ kind: 'drawing' });
      const skew = await field('properties.element.skew');
      type(skew, '95');
      const line = 'Set transform: The value is from -89 to 89.';
      await waitFor(() => {
        expect(skew.getAttribute('data-tt-problem')).toBe(line);
      });
      await waitFor(() => {
        expect(lines).toContain(line);
      });
      expect(sent(h, 'anim.transform.set')).toEqual([]);
    } finally {
      window.removeEventListener('tt-status-line', on);
    }
  });
});

// An effect's page in Properties (06 §2.11, §3; M7 C7.2b, design note 5 §5): one `fx.params.set` per edit, a slider's
// moves previewed through `fx_preview` and committed once at its release, the keyframe button and steps, the function
// editor's control, and a shadow's transform through `fx.dropShadow.transform.set`.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import {
  createScriptedHost,
  fail,
  NO_PROJECT_STATE,
  ok,
  type ScriptedHost,
} from '../test-support/scriptedHost';
import { effectChannelLabel, keyModeText, nearestFrame, parseEffect, shadowParts } from './effectModel';
import { EFFECT_HELD_EVENT, HeldEffect } from './heldEffect';

afterEach(cleanup);

const state = (frame: number) => ({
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
  frame,
  mode: 'staging',
  startScreenVisible: false,
});
const param = (minimum: number, maximum: number, animatable = true, type = 'number') => ({
  type,
  minimum,
  maximum,
  animatable,
});
const TYPES: Record<string, Record<string, unknown>> = {
  colourTransform: {
    ...Object.fromEntries(['Red', 'Green', 'Blue', 'Alpha'].map((c) => [`mult${c}`, param(0, 1)])),
    ...Object.fromEntries(['Red', 'Green', 'Blue', 'Alpha'].map((c) => [`add${c}`, param(-255, 255)])),
    flatten: { type: 'boolean', animatable: false },
  },
  blur: {
    radial: { type: 'boolean', animatable: false },
    radius: param(0, 500),
    angle: param(-360, 360),
  },
  dropShadow: {
    colour: { type: 'string', animatable: false },
    opacity: param(0, 100),
    hideElements: { type: 'boolean', animatable: false },
    parentColourTransformMode: { enum: ['drawingsOnly'], animatable: false },
  },
  shake: {
    axis: { enum: ['x', 'y'], animatable: false },
    waveTime: param(1, 999, false, 'integer'),
    decayHalfLifeFrames: param(0.1, 999, false),
    amplitude: param(0, 100),
  },
  clipping: { inverted: { type: 'boolean', animatable: false } },
};
const VALUES: Record<string, Record<string, unknown>> = {
  colourTransform: {
    multRed: 1,
    multGreen: 1,
    multBlue: 1,
    multAlpha: 0.428817920058698,
    addRed: 0,
    addGreen: 0,
    addBlue: 0,
    addAlpha: 0,
    flatten: true,
  },
  blur: { radial: true, radius: 10, angle: 0 },
  dropShadow: {
    colour: '#203050FF',
    opacity: 60,
    hideElements: false,
    parentColourTransformMode: 'drawingsOnly',
    transform: { xAxis: { x: 1, y: 0 }, yAxis: { x: 0, y: 1 }, origin: { x: 0.5, y: -0.25 } },
  },
  shake: { axis: 'xy', waveTime: 4, decayHalfLifeFrames: 6, amplitude: 0.5 },
  clipping: { inverted: false },
};

interface Page {
  h: ScriptedHost;
  values: Record<string, unknown>;
  facts: { isKeyframe: boolean; derived: Record<string, unknown> };
}

async function page(type: string, frame = 5, more: Record<string, unknown> = {}): Promise<Page> {
  const values = { ...VALUES[type] };
  const facts = { isKeyframe: false, derived: {} as Record<string, unknown> };
  const h = createScriptedHost({
    'app.state.get': () => ok(state(frame)),
    'playback.state.get': () => ok({ playing: false }),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_fx', currentFrame: frame }),
    'element.get': (p) =>
      ok({
        id: (p as { elementId: string }).elementId,
        name: (p as { elementId: string }).elementId === 'el_fx' ? 'Fade' : 'Mask 1',
        elementType: type,
        start: 1,
        duration: 24,
        loops: 1,
        annotation: false,
        role: 'normal',
        deformable: false,
      }),
    'fx.types.get': () => ok({ type, paramsSchema: { type: 'object', properties: TYPES[type] } }),
    'fx.get': () =>
      ok({
        id: 'el_fx',
        type,
        startFrame: 1,
        duration: 24,
        loops: 1,
        animated: false,
        dynamic: {},
        slots: [],
        ...more,
      }),
    'fx.params.get': () => ok({ values: { ...values }, ...facts }),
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
  await waitFor(() => {
    el('properties.effect', HTMLElement);
  });
  await act(async () => {
    await new Promise((r) => setTimeout(r, 50));
  });
  return { h, values, facts };
}

const el = <T extends Element>(id: string, kind: new () => T): T => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof kind)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const type = (id: string, value: string) => {
  const f = el(id, HTMLInputElement);
  fireEvent.change(f, { target: { value } });
  fireEvent.keyDown(f, { key: 'Enter' });
};
const previews = (h: ScriptedHost) => sent(h, 'fx_preview').map((p) => p['value']);
const settle = () =>
  act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });

describe("an effect's page (06 §2.11, §3)", () => {
  it('a typed value is one fx.params.set at the current frame; the shown value has no more digits than it needs', async () => {
    const { h } = await page('colourTransform');
    expect(el('properties.effect.multAlpha', HTMLInputElement).value).toBe('0.4288');
    type('properties.effect.multAlpha', '0.5');
    await waitFor(() => {
      expect(sent(h, 'fx.params.set')).toEqual([{ effectId: 'el_fx', frame: 5, values: { multAlpha: 0.5 } }]);
    });
  });

  it("a value past the kernel's range sends nothing and says the range", async () => {
    const { h } = await page('colourTransform');
    type('properties.effect.addRed', '256');
    await settle();
    expect(sent(h, 'fx.params.set')).toEqual([]);
    expect(el('properties.effect.addRed', HTMLInputElement).getAttribute('aria-invalid')).toBe('true');
  });

  it('a slider previews each move and commits once at the release (F-132 item 3)', async () => {
    const { h, values } = await page('blur');
    h.handlers['fx.params.set'] = (p) => {
      Object.assign(values, p['values']);
      return ok({});
    };
    const s = el('properties.effect.radius.slider', HTMLInputElement);
    fireEvent.pointerDown(s);
    for (const v of ['12', '20', '31']) {
      fireEvent.change(s, { target: { value: v } });
      await settle();
    }
    expect(previews(h)).toEqual(
      [12, 20, 31].map((radius) => ({ effectId: 'el_fx', frame: 5, values: { radius } })),
    );
    expect(sent(h, 'fx.params.set')).toEqual([]);
    fireEvent.pointerUp(s);
    fireEvent.blur(s);
    await settle();
    expect(sent(h, 'fx.params.set')).toEqual([{ effectId: 'el_fx', frame: 5, values: { radius: 31 } }]);
    // The commit clears the hold itself: no drop follows it.
    expect(previews(h)).toHaveLength(3);
    // The sent value does not come back when the kernel's returns to the first one (an undo).
    values['radius'] = 31;
    act(() => {
      h.event('doc.changed', {});
    });
    await settle();
    values['radius'] = 10;
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      expect(el('properties.effect.radius.slider', HTMLInputElement).value).toBe('10');
    });
  });

  it('Escape ends a drag without a commit, and the moves after it do nothing', async () => {
    const { h } = await page('blur');
    const s = el('properties.effect.radius.slider', HTMLInputElement);
    fireEvent.pointerDown(s);
    fireEvent.change(s, { target: { value: '40' } });
    await settle();
    fireEvent.keyDown(s, { key: 'Escape' });
    fireEvent.change(s, { target: { value: '50' } });
    fireEvent.pointerUp(s);
    await settle();
    expect(sent(h, 'fx.params.set')).toEqual([]);
    expect(previews(h)).toEqual([{ effectId: 'el_fx', frame: 5, values: { radius: 40 } }, null]);
    expect(s.value).toBe('10');
  });

  it('a value changed elsewhere under a drag: nothing is sent, and the window says so (E-23)', async () => {
    const { h, values } = await page('blur');
    const s = el('properties.effect.radius.slider', HTMLInputElement);
    fireEvent.pointerDown(s);
    fireEvent.change(s, { target: { value: '40' } });
    values['radius'] = 22;
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      expect(s.value).toBe('22');
    });
    fireEvent.pointerUp(s);
    await settle();
    expect(sent(h, 'fx.params.set')).toEqual([]);
    expect(previews(h).pop()).toBeNull();
    expect(el('properties.effect.radius.slider.problem', HTMLElement).textContent).toContain(
      'what you dragged changed meanwhile; nothing was changed',
    );
  });

  it('a refused release shows the value the kernel has', async () => {
    const { h } = await page('blur');
    h.handlers['fx.params.set'] = () => fail('element.locked', 'The element is locked.');
    const s = el('properties.effect.radius.slider', HTMLInputElement);
    fireEvent.pointerDown(s);
    fireEvent.change(s, { target: { value: '40' } });
    fireEvent.pointerUp(s);
    await waitFor(() => {
      expect(sent(h, 'fx.params.set')).toHaveLength(1);
    });
    await waitFor(() => {
      expect(s.value).toBe('10');
    });
    expect(el('properties.effect.radius.slider.problem', HTMLElement).textContent).toContain('locked');
  });

  it('a blur in all directions has no angle, and says why', async () => {
    const { h } = await page('blur');
    const angle = el('properties.effect.angle', HTMLInputElement);
    expect(angle.disabled).toBe(true);
    expect(angle.title).toBe('The blur is alike in all directions.');
    expect(el('properties.effect.angle.slider', HTMLInputElement).disabled).toBe(true);
    fireEvent.click(el('properties.effect.radial', HTMLInputElement));
    await waitFor(() => {
      expect(sent(h, 'fx.params.set')).toEqual([{ effectId: 'el_fx', frame: 5, values: { radial: false } }]);
    });
  });

  it('outside its frames the page shows the nearest frame and an edit goes there', async () => {
    const { h } = await page('blur', 40);
    expect(el('properties.effect.frameNote', HTMLElement).textContent).toContain('frame 24');
    expect(el('properties.effect.key', HTMLButtonElement).disabled).toBe(true);
    const s = el('properties.effect.radius.slider', HTMLInputElement);
    fireEvent.pointerDown(s);
    fireEvent.change(s, { target: { value: '40' } });
    fireEvent.pointerUp(s);
    await waitFor(() => {
      expect(sent(h, 'fx.params.set')).toEqual([{ effectId: 'el_fx', frame: 24, values: { radius: 40 } }]);
    });
    expect(previews(h)).toEqual([]);
  });

  it('the keyframe button adds or removes, and the steps go to the keyframes beside the current one', async () => {
    const keys = [1, 5, 12].map((frame) => ({ frame, value: 1 }));
    const { h, facts } = await page('colourTransform', 5, {
      animated: true,
      dynamic: { multAlpha: { keyframes: keys } },
    });
    expect(el('properties.effect.keyMode', HTMLElement).textContent).toBe(keyModeText(true, false));
    fireEvent.click(el('properties.effect.key', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'fx.keyframe.add')).toEqual([{ effectId: 'el_fx', frame: 5 }]);
    });
    facts.isKeyframe = true;
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      expect(el('properties.effect.key', HTMLButtonElement).textContent).toBe('Remove Keyframe');
    });
    await settle();
    fireEvent.click(el('properties.effect.key', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'fx.keyframe.remove')).toEqual([{ effectId: 'el_fx', frame: 5 }]);
    });
    fireEvent.click(el('properties.effect.key.previous', HTMLButtonElement));
    fireEvent.click(el('properties.effect.key.next', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'timeline.currentFrame.set')).toEqual([{ frame: 1 }, { frame: 12 }]);
    });
  });

  it('f(x) opens the parameter in the function editor, and shows the panel', async () => {
    const { h } = await page('shake');
    fireEvent.click(el('properties.effect.amplitude.function', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'window.panel.set')).toContainEqual({ panelId: 'functionEditor', visible: true });
    });
    expect(sent(h, 'anim.functionEditor.open')).toEqual([{ nodeId: 'el_fx', channel: 'amplitude' }]);
    // A parameter that cannot be animated has none.
    expect(document.querySelector('[data-tt-id="properties.effect.waveTime.function"]')).toBeNull();
  });

  it("a shadow's fields send its transform, each in its own terms", async () => {
    const { h, facts } = await page('dropShadow');
    type('properties.effect.transform.x', '1.5');
    await waitFor(() => {
      expect(sent(h, 'fx.dropShadow.transform.set')).toEqual([
        { effectId: 'el_fx', offset: { x: 1.5, y: -0.25 } },
      ]);
    });
    type('properties.effect.transform.skew', '20');
    fireEvent.click(el('properties.effect.transform.reset', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'fx.dropShadow.transform.set').slice(1)).toEqual([
        { effectId: 'el_fx', skew: 20 },
        { effectId: 'el_fx', reset: true },
      ]);
    });
    // SI-258: where the choice does nothing, the page says so.
    expect(
      document.querySelector('[data-tt-id="properties.effect.parentColourTransformMode.note"]'),
    ).toBeNull();
    facts.derived = { parentColourTransformModeApplies: false };
    act(() => {
      h.event('doc.changed', {});
    });
    await waitFor(() => {
      el('properties.effect.parentColourTransformMode.note', HTMLElement);
    });
  });

  it("a clipping's page names its mask's elements", async () => {
    await page('clipping', 5, { slots: [{ slot: 'mask', elementId: 'el_row', attachedIds: ['el_m1'] }] });
    await waitFor(() => {
      expect(el('properties.effect.mask', HTMLElement).textContent).toBe('Mask 1');
    });
    expect(document.querySelector('[data-tt-id="properties.effect.key"]')).toBeNull();
  });

  it('reads no value for a played frame, and once when playback stops (E-84 item 3)', async () => {
    const { h } = await page('blur');
    const reads = () => h.sent.filter((s) => s.command === 'fx.params.get').length;
    act(() => {
      h.event('playback.started', { sceneId: 'sc_1', frame: 5, mode: 'scene' });
    });
    await settle();
    const before = reads();
    for (let f = 6; f < 16; f++)
      await act(async () => {
        h.event('app.state.changed', { changed: ['frame'], state: state(f) });
        h.event('shell.playbackFrame', { sceneId: 'sc_1', frame: f, playing: true });
        h.event('timeline.currentFrame.changed', { sceneId: 'sc_1', frame: f, source: 'playback' });
        await new Promise((r) => setTimeout(r, 10));
      });
    expect(reads()).toBe(before);
    act(() => {
      h.event('playback.stopped', { sceneId: 'sc_1', frame: 15, reason: 'user' });
    });
    await settle();
    expect(reads()).toBe(before + 1);
  });
});

describe('the model', () => {
  it('an effect: its span with loops, its keyframes over all parameters, its mask', () => {
    const e = parseEffect({
      id: 'el_1',
      type: 'clipping',
      startFrame: 3,
      duration: 10,
      loops: 2,
      animated: true,
      dynamic: {
        a: { keyframes: [{ frame: 9 }, { frame: 3 }] },
        b: { keyframes: [{ frame: 3 }] },
        c: { value: 1 },
      },
      slots: [{ slot: 'mask', attachedIds: ['x', 'y'] }],
    });
    expect(e).toMatchObject({ first: 3, last: 22, keyframes: [3, 9], mask: ['x', 'y'] });
    expect(e && [1, 10, 40].map((f) => nearestFrame(e, f))).toEqual([3, 10, 22]);
    expect(parseEffect({ id: 'x' })).toBeNull();
  });

  it('a skewed shadow reads back as the skew it was given, a flat one without a division by zero', () => {
    const t = Math.tan((20 * Math.PI) / 180);
    const m = { xAxis: { x: 2, y: 0 }, yAxis: { x: 0.5 * t, y: 0.5 }, origin: { x: 0, y: 0 } };
    expect(shadowParts(m)).toEqual({ x: 0, y: 0, scaleX: 2, scaleY: 0.5, skew: 20 });
    expect(shadowParts({ ...m, yAxis: { x: 1, y: 0 } }).skew).toBe(0);
  });

  it("a parameter's name in the function editor", () => {
    expect(effectChannelLabel('multRed')).toBe('Multiply Red');
    expect(effectChannelLabel('radius')).toBe('Radius (px)');
    expect(effectChannelLabel('scale.x')).toBeNull();
  });
});

describe('the held value', () => {
  it('one call at a time, the newest only; a release waits for the one on its way and sends none after it', async () => {
    const calls: unknown[] = [];
    const answers: (() => void)[] = [];
    const held = new HeldEffect((v) => {
      calls.push(v);
      return new Promise((r) => {
        answers.push(r);
      });
    });
    const v = (radius: number) => ({ effectId: 'e', frame: 1, values: { radius } });
    held.hold(v(1));
    held.hold(v(2));
    held.hold(v(3));
    expect(calls).toEqual([v(1)]);
    answers[0]?.();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
    expect(calls).toEqual([v(1), v(3)]);
    held.hold(v(4));
    let done = false;
    const released = held.release().then(() => {
      done = true;
    });
    await Promise.resolve();
    expect(done).toBe(false);
    answers[1]?.();
    await released;
    expect(calls).toEqual([v(1), v(3)]);
    held.drop();
    expect(calls).toHaveLength(2);
  });

  it('tells the views once the kernel has taken, refused or dropped one, never before', async () => {
    let told = 0;
    const tell = () => {
      told++;
    };
    window.addEventListener(EFFECT_HELD_EVENT, tell);
    const answers: { take: () => void; refuse: (e: Error) => void }[] = [];
    const refused: unknown[] = [];
    const held = new HeldEffect(
      () =>
        new Promise((take, refuse) => {
          answers.push({ take, refuse });
        }),
      (e) => refused.push(e),
    );
    const settled = async (n: number) => {
      await vi.waitFor(() => {
        expect(told).toBe(n);
      });
    };
    held.hold({ effectId: 'e', frame: 1, values: { radius: 1 } });
    await Promise.resolve();
    expect(told).toBe(0);
    answers[0]?.take();
    await settled(1);
    held.hold({ effectId: 'e', frame: 1, values: { radius: -1 } });
    answers[1]?.refuse(new Error('out of range'));
    await settled(2);
    expect(refused).toHaveLength(1);
    held.drop();
    answers[2]?.take();
    await settled(3);
    window.removeEventListener(EFFECT_HELD_EVENT, tell);
  });
});

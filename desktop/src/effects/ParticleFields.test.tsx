// A particle effect's page in Properties (06 §2.11, §3.8; M7 C7.3b, design note 7 §6): the block under the current frame
// from one read of the kernel, each control's one command, the slider's held value, what is disabled and why, and the
// number of particles, which nothing waits for.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import effectTypes from '../test-support/effect-types.json';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { particleIcon } from './particleIcons';
import {
  fieldRange,
  MOTION_ROWS,
  PARTICLE_ROWS,
  parseParticlePage,
  parseParticleTypes,
  particleName,
  REGION_ROWS,
  TIME_ROWS,
} from './particleModel';

afterEach(cleanup);

type Obj = Record<string, unknown>;
const NATURE = effectTypes.types.find((t) => t.type === 'natureParticles') as unknown as Obj;
const IMPACT = effectTypes.types.find((t) => t.type === 'actionParticles') as unknown as Obj;
const SETS = [
  { id: 'snow.flakes', name: 'Flakes', particleTypes: ['snow'], variantCount: 3 },
  { id: 'snow.blossom', name: 'Blossom', particleTypes: ['snow', 'rain'], variantCount: 2 },
  { id: 'rain.streaks', name: 'Streaks', particleTypes: ['rain'], variantCount: 2 },
];

const VALUES: Obj = {
  background: 'transparent',
  simulationStart: 25,
  firstFrame: 25,
  duration: 24,
  maxParticles: 1500,
  lifetimeFrames: -1,
  fade: true,
  areaWidth: 1600,
  areaHeight: 1200,
  areaDepth: 600,
  floorLevel: 170,
  intensity: 5,
  scale: 100,
  bounciness: 0,
  speedMin: 3,
  speedMax: 6,
  directionEW: 0,
  directionNS: -1000,
  directionFB: 0,
};
/** The kernel's answer for the second of three blocks. */
const answer = (frame: number, more: Obj = {}, block: Obj = {}): Obj => ({
  effectId: 'el_fx',
  asked: frame,
  frame,
  inside: true,
  first: 1,
  last: 72,
  count: 3,
  previousBlock: 1,
  nextBlock: 49,
  block: {
    id: 'pb_2',
    index: 1,
    type: 'snow',
    variant: null,
    presetId: null,
    seed: 77,
    spriteSetId: null,
    static: {},
    dynamic: {},
    ...block,
  },
  known: true,
  bounces: false,
  values: VALUES,
  isKeyframe: false,
  animated: false,
  previousKey: null,
  nextKey: null,
  drawings: 0,
  liveCount: 128,
  ...more,
});

interface Shown {
  h: ScriptedHost;
  /** What the kernel answers from now on. */
  next: { page: Obj };
}

async function page(more: Obj = {}, block: Obj = {}, type = 'particleNature', frame = 30): Promise<Shown> {
  const next = { page: answer(frame, more, block) };
  const h = createScriptedHost({
    'app.state.get': () =>
      ok({
        ...NO_PROJECT_STATE,
        project: {
          id: 'pr_1',
          name: 'Walk',
          path: '/p/Walk.animpkg',
          dirty: false,
          globalLibraryDirty: false,
          readOnly: false,
        },
        scene: { id: 'sc_1', name: 'Scene 1', frameCount: 96 },
        frame,
        mode: 'staging',
        startScreenVisible: false,
      }),
    'playback.state.get': () => ok({ playing: false }),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_fx', currentFrame: frame }),
    'element.get': () =>
      ok({
        id: 'el_fx',
        name: 'Flakes',
        elementType: type,
        start: 1,
        duration: 72,
        loops: 1,
        annotation: false,
        role: 'normal',
        deformable: false,
      }),
    'fx.types.get': () => ok(type === 'particleNature' ? NATURE : IMPACT),
    'fx.spriteSet.list': () => ok({ spriteSets: SETS }),
    'fx.preset.list': () =>
      ok({
        presets: ['snow', 'rain'].flatMap((t) =>
          ['One', 'Two'].map((n) => ({
            id: `builtin.${t}.${n}`,
            name: n,
            source: 'builtin',
            effectType: 'natureParticles',
            particleType: t,
          })),
        ),
      }),
    'fx.preset.get': () => ok({ thumbnail: 'AAAA' }),
    'fx.params.get': () => ok({ values: {}, isKeyframe: false, derived: { liveCount: 41 } }),
  });
  h.handlers['effect_page'] = (p) => ({ ...next.page, asked: (p as { frame: number }).frame });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="properties" />
    </HostProvider>,
  );
  const tab = await waitFor(() => el('properties.page.element', HTMLElement));
  fireEvent.click(tab);
  await waitFor(() => {
    el('properties.effect.block.place', HTMLElement);
    el('properties.effect.presets', HTMLElement);
  });
  await settle();
  return { h, next };
}

const el = <T extends Element>(id: string, kind: new () => T): T => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof kind)) throw new Error(`no ${id}`);
  return e;
};
const button = (id: string) => el(`properties.effect.${id}`, HTMLButtonElement);
const input = (id: string) => el(`properties.effect.${id}`, HTMLInputElement);
const settle = (ms = 30) =>
  act(async () => {
    await new Promise((r) => setTimeout(r, ms));
  });
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const held = (h: ScriptedHost) => sent(h, 'fx_preview').map((p) => p['value']);
const type = (id: string, value: string) => {
  fireEvent.change(input(id), { target: { value } });
  fireEvent.keyDown(input(id), { key: 'Enter' });
};
/** A command the page must have sent once, with these parameters, and nothing else that changes the document. */
const only = async (h: ScriptedHost, command: string, params: Obj) => {
  await waitFor(() => {
    expect(sent(h, command)).toEqual([params]);
  });
  const others = h.sent.filter(
    (s) => /^fx\.(params\.set|block|keyframe|preset\.apply)/.test(s.command) && s.command !== command,
  );
  expect(others.map((s) => s.command)).toEqual([]);
};

describe("a particle effect's page (06 §2.11, §3.8)", () => {
  it('names the block, its frames and how many there are, and shows every value', async () => {
    await page();
    expect(el('properties.effect.block.place', HTMLElement).textContent).toBe(
      'Block 2 of 3, frames 25 to 48',
    );
    for (const r of [...MOTION_ROWS, ...PARTICLE_ROWS, ...REGION_ROWS, ...TIME_ROWS]) {
      const v = VALUES[r.param];
      expect(input(r.param).value, r.param).toBe(v === -1 ? 'unlimited' : String(v));
      expect(
        document.querySelector(`[data-tt-id="properties.effect.${r.param}.slider"]`) === null,
        r.param,
      ).toBe(r.field === true);
    }
    expect(input('seed').value).toBe('77');
    expect(el('properties.effect.liveCount', HTMLElement).textContent).toBe('128 at this frame');
    expect(button('type.snow').getAttribute('aria-pressed')).toBe('true');
    expect(el('properties.effect.spriteSetId', HTMLSelectElement).selectedOptions[0]?.textContent).toBe(
      'Flakes',
    );
  });

  it.each([
    ['intensity', '7', 'fx.params.set', { effectId: 'el_fx', frame: 30, values: { intensity: 7 } }],
    ['areaWidth', '900', 'fx.block.set', { blockId: 'pb_2', values: { areaWidth: 900 } }],
    ['lifetimeFrames', '48', 'fx.block.set', { blockId: 'pb_2', values: { lifetimeFrames: 48 } }],
    // A count over the type's greatest goes to the kernel, which holds it to that (06 §3.8.3).
    ['maxParticles', '9000', 'fx.block.set', { blockId: 'pb_2', values: { maxParticles: 9000 } }],
    ['simulationStart', '-900', 'fx.block.set', { blockId: 'pb_2', values: { simulationStart: -900 } }],
    ['seed', '4294967295', 'fx.block.seed.set', { blockId: 'pb_2', seed: 4294967295 }],
  ])('%s typed is one command', async (id, value, command, params) => {
    const { h } = await page();
    type(id, value);
    await only(h, command, params);
  });

  it.each([
    // The block before keeps one frame, and so does this one.
    ['firstFrame', '1', 'from 2 to 48'],
    ['firstFrame', '49', 'from 2 to 48'],
    ['simulationStart', '26', 'from -974 to 25'],
    ['lifetimeFrames', '513', 'from -1 to 512'],
    ['seed', '4294967296', 'from 0 to 4294967295'],
  ])('%s: %s is refused with its range', async (id, value, range) => {
    const { h } = await page();
    type(id, value);
    await settle();
    expect(input(id).getAttribute('data-tt-problem')).toContain(range);
    expect(sent(h, 'fx.block.set').concat(sent(h, 'fx.block.seed.set'))).toEqual([]);
  });

  it.each([
    ['type.rain', 'fx.block.type.set', { blockId: 'pb_2', type: 'rain' }],
    ['block.add', 'fx.block.add', { effectId: 'el_fx', frame: 30 }],
    ['block.remove', 'fx.block.remove', { blockId: 'pb_2' }],
    ['seed.new', 'fx.block.seed.set', { blockId: 'pb_2' }],
    ['reset', 'fx.block.defaults.apply', { blockId: 'pb_2' }],
    ['key', 'fx.keyframe.add', { effectId: 'el_fx', frame: 30 }],
    [
      'presets.builtin.snow.Two',
      'fx.preset.apply',
      { presetId: 'builtin.snow.Two', effectId: 'el_fx', blockId: 'pb_2' },
    ],
  ])('%s is one command', async (id, command, params) => {
    const { h } = await page();
    fireEvent.click(button(id));
    await only(h, command, params);
  });

  it('the lists and the checkbox send the block’s setting', async () => {
    const { h } = await page();
    fireEvent.change(el('properties.effect.background', HTMLSelectElement), {
      target: { value: 'darkSkyGradient' },
    });
    fireEvent.change(el('properties.effect.spriteSetId', HTMLSelectElement), {
      target: { value: 'snow.blossom' },
    });
    fireEvent.click(input('fade'));
    await waitFor(() => {
      expect(sent(h, 'fx.block.set').map((p) => p['values'])).toEqual([
        { background: 'darkSkyGradient' },
        { spriteSetId: 'snow.blossom' },
        { fade: false },
      ]);
    });
  });

  it('the steps go to the blocks and keyframes beside the frame, whichever block has them', async () => {
    const { h } = await page({ previousKey: 12, nextKey: 60, animated: false });
    for (const id of ['block.previous', 'block.next', 'key.previous', 'key.next'])
      fireEvent.click(button(id));
    await waitFor(() => {
      expect(sent(h, 'timeline.currentFrame.set').map((p) => p['frame'])).toEqual([1, 49, 12, 60]);
    });
  });

  it('a slider of a setting holds it in the block and commits once, with its press', async () => {
    const { h } = await page();
    const s = input('areaWidth.slider');
    fireEvent.pointerDown(s);
    for (const v of ['1500', '800']) fireEvent.change(s, { target: { value: v } });
    await settle();
    expect(sent(h, 'fx.block.set')).toEqual([]);
    expect(held(h)).toEqual([
      { effectId: 'el_fx', frame: 30, press: true },
      { effectId: 'el_fx', frame: 30, settings: { blockId: 'pb_2', values: { areaWidth: 800 } } },
    ]);
    fireEvent.pointerUp(s);
    await waitFor(() => {
      expect(
        h.sent.filter((x) => x.command === 'fx.block.set').map((x) => [x.params, x.effectPress]),
      ).toEqual([[{ blockId: 'pb_2', values: { areaWidth: 800 } }, 1]]);
    });
  });

  it('a value past the slider’s end stays until the slider is moved (ruling G-58 condition 5)', async () => {
    const { h } = await page({ values: { ...VALUES, intensity: 900 } });
    const s = input('intensity.slider');
    expect([s.value, s.max, input('intensity').value]).toEqual(['300', '300', '900']);
    fireEvent.focus(s);
    fireEvent.pointerDown(s);
    fireEvent.pointerUp(s);
    fireEvent.keyDown(s, { key: 'ArrowRight' });
    fireEvent.keyUp(s, { key: 'ArrowRight' });
    fireEvent.blur(s);
    await settle(50);
    expect(sent(h, 'fx.params.set')).toEqual([]);
    expect(input('intensity').value).toBe('900');
    fireEvent.pointerDown(s);
    fireEvent.change(s, { target: { value: '250' } });
    fireEvent.pointerUp(s);
    await only(h, 'fx.params.set', { effectId: 'el_fx', frame: 30, values: { intensity: 250 } });
  });

  it('Escape during a hold gives back a value past the slider’s end and sends nothing (ruling G-64 item 1)', async () => {
    const { h } = await page({ values: { ...VALUES, intensity: 800 } });
    const s = input('intensity.slider');
    fireEvent.focus(s);
    fireEvent.pointerDown(s);
    for (const v of ['250', '160', '78.7']) fireEvent.change(s, { target: { value: v } });
    await settle(20);
    // Escape pressed and let go with the button still down; the browser then hands the thumb's value again, at the
    // release as well.
    fireEvent.keyDown(s, { key: 'Escape' });
    fireEvent.keyUp(s, { key: 'Escape' });
    fireEvent.change(s, { target: { value: '78.7' } });
    fireEvent.pointerUp(s);
    fireEvent.change(s, { target: { value: '78.7' } });
    fireEvent.blur(s);
    await settle(50);
    expect(sent(h, 'fx.params.set')).toEqual([]);
    expect([s.value, input('intensity').value]).toEqual(['300', '800']);
    // The next drag is a drag again.
    fireEvent.pointerDown(s);
    fireEvent.change(s, { target: { value: '120' } });
    fireEvent.pointerUp(s);
    await only(h, 'fx.params.set', { effectId: 'el_fx', frame: 30, values: { intensity: 120 } });
  });

  it('outside every block it shows the nearest, disabled until the frame is in one; the blocks’ buttons work', async () => {
    const { h } = await page({ inside: false, frame: 72, nextBlock: null, liveCount: 0 });
    const why = 'Move the current frame into the effect to change it.';
    expect(el('properties.effect.note', HTMLElement).textContent).toBe(why);
    for (const id of ['intensity', 'intensity.slider', 'areaWidth', 'fade', 'seed', 'firstFrame'])
      expect([input(id).disabled, input(id).title], id).toEqual([true, why]);
    // Their values are there to read.
    expect(input('intensity').value).toBe('5');
    for (const id of ['type.rain', 'seed.new', 'reset', 'key', 'presets.builtin.snow.One'])
      expect([button(id).disabled, button(id).title], id).toEqual([true, why]);
    expect(button('block.next').disabled).toBe(true);
    expect(button('block.previous').disabled).toBe(false);
    // From outside a block goes on after the last.
    expect(button('block.add').textContent).toBe('Add Block');
    fireEvent.click(button('block.add'));
    await only(h, 'fx.block.add', { effectId: 'el_fx', frame: 73 });
  });

  it('a block of an unknown type says so, shows its icon and takes a type or a preset', async () => {
    const { h } = await page({ known: false }, { type: 'aurora' });
    expect(el('properties.effect.note', HTMLElement).textContent).toBe(
      'Unknown type: aurora. It draws nothing; choose a type to use this block.',
    );
    const icon = el('properties.effect.block.place', HTMLElement).querySelector('path')?.getAttribute('d');
    expect(icon).toBe(particleIcon('aurora'));
    expect(
      Object.values(NATURE['particleTypes'] as Obj[]).map((t) => particleIcon(String(t['type']))),
    ).not.toContain(icon);
    for (const id of ['intensity', 'areaWidth', 'seed']) expect(input(id).disabled, id).toBe(true);
    // What its numbers mean is not this version's to say.
    expect(input('intensity').value).toBe('');
    expect(document.querySelectorAll('.particle-types [aria-pressed="true"]')).toHaveLength(0);
    expect(document.querySelector('[data-tt-id="properties.effect.presets.builtin.snow.One"]')).toBeNull();
    fireEvent.click(button('presets.type.snow'));
    fireEvent.click(button('presets.builtin.snow.One'));
    await only(h, 'fx.preset.apply', { presetId: 'builtin.snow.One', effectId: 'el_fx', blockId: 'pb_2' });
    fireEvent.click(button('type.hail'));
    await waitFor(() => {
      expect(sent(h, 'fx.block.type.set')).toEqual([{ blockId: 'pb_2', type: 'hail' }]);
    });
  });

  it('a reason stands on what does nothing here', async () => {
    await page({ drawings: 3 });
    expect(el('properties.effect.spriteSetId', HTMLSelectElement).disabled).toBe(true);
    expect(el('properties.effect.spriteSetId', HTMLSelectElement).title).toBe(
      'The drawings on the Sprites row are used: 3',
    );
    expect([input('bounciness').disabled, input('bounciness').title]).toEqual([
      true,
      'Snow does not bounce.',
    ]);
    expect(input('bounciness').value).toBe('0');
    for (const r of MOTION_ROWS) {
      expect(button(`${r.param}.function`).disabled).toBe(true);
      expect(button(`${r.param}.function`).title).toContain('no curve to edit');
    }
  });

  it('the kernel’s reason stands on the only block’s Remove', async () => {
    const h = (await page()).h;
    h.available = (ref) =>
      ref.commandId === 'fx.block.remove'
        ? { enabled: false, reason: 'the only block of an effect cannot be removed' }
        : { enabled: true };
    await act(async () => {
      h.event('doc.changed', {});
      await new Promise((r) => setTimeout(r, 80));
    });
    await waitFor(() => {
      expect(button('block.remove').disabled).toBe(true);
    });
    expect(button('block.remove').title).toContain('only block');
  });

  it('the headings of the other types are closed, and one opened sends nothing', async () => {
    const { h } = await page();
    expect(button('presets.type.snow').getAttribute('aria-expanded')).toBe('true');
    expect(button('presets.type.rain').getAttribute('aria-expanded')).toBe('false');
    expect(document.querySelector('[data-tt-id="properties.effect.presets.builtin.rain.One"]')).toBeNull();
    fireEvent.click(button('presets.type.rain'));
    expect(button('presets.builtin.rain.One').title).toBe('One: makes the block Rain');
    expect(button('presets.type.snow').getAttribute('aria-expanded')).toBe('true');
    await settle();
    expect(h.sent.filter((s) => /^fx\.(params\.set|block|preset\.apply)/.test(s.command))).toEqual([]);
  });

  it('the block’s own type heads the presets, the others follow in their order (ruling G-64 item 2)', async () => {
    await page();
    const order = () =>
      [...document.querySelectorAll('[data-tt-id^="properties.effect.presets.type."]')].map((e) =>
        (e.getAttribute('data-tt-id') ?? '').replace('properties.effect.presets.type.', ''),
      );
    const buttons = [...document.querySelectorAll('.particle-types > button')].map((e) =>
      (e.getAttribute('data-tt-id') ?? '').replace('properties.effect.type.', ''),
    );
    expect(order()[0]).toBe('snow');
    expect(order().slice(1)).toEqual(buttons.filter((t) => t !== 'snow'));
  });

  it('a type with variants offers them; another type’s page has none', async () => {
    const { h } = await page({}, { type: 'magic', variant: 'bubbles' }, 'particleImpact');
    const list = el('properties.effect.variant', HTMLSelectElement);
    expect([...list.options].map((o) => o.textContent)).toEqual([
      'Glitter',
      'Bubbles',
      'Radiating Stars',
      'Spinning Stars',
      'Circling Stars',
    ]);
    expect(list.value).toBe('bubbles');
    fireEvent.change(list, { target: { value: 'glitter' } });
    await only(h, 'fx.block.type.set', { blockId: 'pb_2', type: 'magic', variant: 'glitter' });
    cleanup();
    await page();
    expect(document.querySelector('[data-tt-id="properties.effect.variant"]')).toBeNull();
  });

  it('the page shows at once; the count is asked for at rest and given up with the frame', async () => {
    const { h, next } = await page({ liveCount: null });
    const count = () => el('properties.effect.liveCount', HTMLElement).textContent;
    expect(count()).toBe('Counting the particles at this frame');
    expect(sent(h, 'fx.params.get')).toEqual([]);
    await waitFor(() => {
      expect(count()).toBe('41 at this frame');
    });
    expect(sent(h, 'fx.params.get')).toEqual([{ effectId: 'el_fx', blockId: 'pb_2', frame: 30 }]);
    // A change: the old count is of another picture.
    next.page = answer(30, { liveCount: null, values: { ...VALUES, intensity: 9 } });
    h.handlers['fx.params.get'] = () => new Promise(() => undefined);
    await act(async () => {
      h.event('fx.changed', {});
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(count()).toBe('Counting the particles at this frame');
  });

  it('a type’s command that took keyframes says so on the status line', async () => {
    const { h } = await page();
    h.handlers['fx.block.type.set'] = () => ({
      ...(ok({ block: {} }) as object),
      warnings: [{ code: 'fx.keyframesDropped', message: 'the block lost its keyframes at frames 27, 31' }],
    });
    const lines: (string | undefined)[] = [];
    const told = (e: Event) => lines.push((e as CustomEvent<{ text: string } | null>).detail?.text);
    window.addEventListener('tt-status-line', told);
    fireEvent.click(button('type.rain'));
    await waitFor(() => {
      expect(lines).toContain('The block lost its keyframes at frames 27, 31.');
    });
    window.removeEventListener('tt-status-line', told);
  });
});

describe('the page’s facts', () => {
  it('every type and variant of the kernel has a name and an icon of its own', () => {
    const types = [NATURE, IMPACT].flatMap(parseParticleTypes);
    expect(types).toHaveLength(12);
    const ids = types.flatMap((t) => [t.type, ...t.variants]);
    expect(ids.filter((id) => particleName(id) === id)).toEqual([]);
    expect(new Set(types.map((t) => particleIcon(t.type))).size).toBe(12);
    for (const t of types)
      for (const r of [...MOTION_ROWS, ...PARTICLE_ROWS, ...REGION_ROWS, ...TIME_ROWS])
        expect(t.ranges[r.param], `${t.type} ${r.param}`).toBeDefined();
    expect(types.filter((t) => t.cap === 50).map((t) => t.type)).toEqual(['fog', 'cloud']);
  });

  it('the first block may begin at frame 1, and no field forbids what its neighbours allow', () => {
    const p = parseParticlePage(answer(30, { previousBlock: null }));
    if (!p) throw new Error('no page');
    expect(fieldRange(p, 'firstFrame', {})).toEqual({ min: 1, max: 48, integer: true });
    expect(parseParticlePage({ ...answer(30), block: { id: 'pb_2' } })).toBeNull();
    expect(parseParticlePage(null)).toBeNull();
  });
});

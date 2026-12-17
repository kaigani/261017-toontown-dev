// The presets' pictures and what makes them stale, for as long as the window lives (ruling G-51 item 1).
import { describe, expect, it } from 'vitest';

import { createHostApi } from '../ipc';
import { createScriptedHost, fail, ok } from '../test-support/scriptedHost';
import { createPresetPictures } from './presetPictures';

const settle = () => new Promise((r) => setTimeout(r, 0));
const url = (png: string) => `data:image/png;base64,${png}`;

/** The pictures over a host whose answers the test gives, the oldest question first. */
function setup() {
  const waiting: ((v: unknown) => void)[] = [];
  const h = createScriptedHost({ 'fx.preset.get': () => new Promise((r) => waiting.push(r)) });
  const told: (string | undefined)[] = [];
  return {
    h,
    told,
    pictures: createPresetPictures(createHostApi(h).engine),
    answer: async (png: string) => {
      waiting.shift()?.(ok({ thumbnail: png }));
      await settle();
    },
    refuse: async () => {
      waiting.shift()?.(fail('fx.presetNotFound', 'no such preset'));
      await settle();
    },
    changed: async () => {
      h.event('fx.preset.changed', { presetId: 'p', change: 'replaced' });
      await settle();
    },
    asked: () => h.sent.filter((s) => s.command === 'fx.preset.get').length,
  };
}

describe('the pictures of the presets', () => {
  it('are asked for once, kept, and asked for again after a change, also one that nothing shown heard', async () => {
    const t = setup();
    const end = t.pictures.watch('p', (u) => t.told.push(u));
    const also = t.pictures.watch('p', () => undefined);
    await settle();
    expect(t.asked()).toBe(1);
    await t.answer('A');
    expect(t.told).toEqual([undefined, url('A')]);
    end();
    also();
    await t.changed();
    expect([t.asked(), t.pictures.get('p')]).toEqual([1, undefined]);
    t.pictures.watch('p', (u) => t.told.push(u));
    await settle();
    expect(t.asked()).toBe(2);
    await t.answer('B');
    expect(t.told).toEqual([undefined, url('A'), undefined, url('B')]);
  });

  it('an answer that comes after the change is dropped', async () => {
    const t = setup();
    t.pictures.watch('p', (u) => t.told.push(u));
    await settle();
    await t.changed();
    expect(t.asked()).toBe(2);
    await t.answer('old');
    expect(t.pictures.get('p')).toBeUndefined();
    await t.answer('new');
    expect(t.told).toEqual([undefined, undefined, url('new')]);
  });

  it('an answer of a watch that ended is dropped after a change, and kept without one', async () => {
    const t = setup();
    t.pictures.watch('p', () => undefined)();
    await settle();
    await t.changed();
    await t.answer('old');
    expect(t.pictures.get('p')).toBeUndefined();
    t.pictures.watch('p', () => undefined)();
    await settle();
    await t.answer('new');
    expect(t.pictures.get('p')).toBe(url('new'));
  });

  it('a refused one is asked for again when a button is shown again', async () => {
    const t = setup();
    const end = t.pictures.watch('p', () => undefined);
    await settle();
    await t.refuse();
    end();
    t.pictures.watch('p', () => undefined);
    await settle();
    expect(t.asked()).toBe(2);
  });
});

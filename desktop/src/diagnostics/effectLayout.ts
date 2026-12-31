// The layout check's rows of M7 C7.2b (design note 5 §5.1, §9): the Effect tools palette, the page of every effect type
// with its presets and with a refused value, the preset dialogs and their questions, and the renderer's options in
// Preferences, each judged by `layoutRules.ts` as `LayoutCheck.tsx` opens it. Not product code.
import type { ActionsApi } from '../shell/actionsApi';
import { cutWords, type LayoutProblem, partedTicks, sideways } from './layoutRules';

/** What `LayoutCheck.tsx` lends: its steps, and its rows. */
export interface EffectLayoutTools {
  run(command: string, params: Record<string, unknown>): Promise<Record<string, unknown>>;
  row(name: string, work: () => Promise<{ controls: number; problems: LayoutProblem[] }>): Promise<void>;
  click(id: string): Promise<void>;
  gone(id: string): Promise<unknown>;
  settled(id: string): Promise<HTMLElement>;
  layoutProblems(root: Element): { controls: number; problems: LayoutProblem[] };
  actions: ActionsApi;
}

export const TYPES: readonly (readonly [type: string, label: string, refused: string])[] = [
  ['colourTransform', 'Colour Transform', 'multRed'],
  ['clipping', 'Clipping', ''],
  ['dropShadow', 'Drop Shadow', 'opacity'],
  ['blur', 'Blur', 'radius'],
  ['shake', 'Shake', 'amplitude'],
];

/** The effects the rows work on, one of each type with the longest name one may have, made once; and a preset of the person's own. */
export async function layoutEffects(t: EffectLayoutTools): Promise<{ ids: string[]; presetId: string }> {
  const ids: string[] = [];
  for (const [type, label] of TYPES) {
    const made = await t.run('fx.create', {
      type,
      name: `${label} with a long name`.slice(0, 20),
      startFrame: 1,
    });
    const id = String((made['effectIds'] as unknown[] | undefined)?.[0]);
    // A Clipping and a Drop Shadow have nothing to animate.
    if (type !== 'clipping' && type !== 'dropShadow')
      await t.run('fx.keyframe.add', { effectId: id, frame: 1 });
    ids.push(id);
  }
  const saved = await t.run('fx.preset.create', { name: 'Layout preset', effectId: ids[3] ?? '' });
  return { ids, presetId: String(saved['presetId']) };
}

/** Types `text` in a field. */
function write(field: HTMLInputElement, text: string) {
  field.focus();
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(field, text);
  field.dispatchEvent(new Event('input', { bubbles: true }));
}

/** Types `text` in a numeric field and presses Enter. */
function enter(field: HTMLInputElement, text: string) {
  write(field, text);
  field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
}

export async function effectLayoutRows(
  t: EffectLayoutTools,
  made: { ids: string[]; presetId: string },
  at: string,
): Promise<void> {
  const ask = (command: string, params: Record<string, unknown>) => {
    void t.actions.perform(command, params);
  };
  /** The dialog or question `id` that `open` brings, judged, then cancelled with `cancel`. */
  const asked = (name: string, id: string, cancel: string, open: () => void | Promise<void>) =>
    t.row(`${name}${at}`, async () => {
      await open();
      const r = t.layoutProblems(await t.settled(id));
      await t.click(cancel);
      await t.gone(id);
      return r;
    });

  /** An effect's page: its controls, that it fits the panel's width, and that no word of it is cut. */
  const page = async () => {
    const root = await t.settled('properties.effect');
    const { controls, problems } = t.layoutProblems(root);
    return { controls, problems: [...problems, ...sideways(root), ...cutWords(root), ...partedTicks(root)] };
  };

  await t.run('window.toolbar.set', { toolbarId: 'effectTools', visible: true, floating: false });
  await t.row(`Effect tools${at}`, async () => {
    const button = await t.settled('effectTools.blur');
    const palette = button.closest('[data-tt-id="effectTools"]') ?? button.parentElement;
    if (!palette) throw new Error('the palette has no root');
    return t.layoutProblems(palette);
  });
  await t.run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
  await t.click('properties.page.element');
  for (const [i, [, label, refused]] of TYPES.entries()) {
    await t.row(`Effect page, ${label}${at}`, async () => {
      await t.run('app.context.set', { elementId: made.ids[i] ?? '', frame: 1 });
      await t.settled(refused ? `properties.effect.${refused}.slider` : 'properties.effect.mask');
      return page();
    });
    if (refused === '') continue;
    await t.row(`Effect page, ${label}, a value refused${at}`, async () => {
      const field = await t.settled(`properties.effect.${refused}`);
      if (!(field instanceof HTMLInputElement)) throw new Error(`${refused} is no field`);
      enter(field, '99999');
      await t.settled('properties.effect');
      if (field.dataset['ttProblem'] === undefined) throw new Error(`${refused} shows no refusal`);
      return page();
    });
  }
  const effectId = made.ids[3] ?? '';
  await asked('Save as Preset', 'fx.savePreset', 'fx.savePreset.cancel', () => {
    ask('fx.preset.create', { effectId });
  });
  await t.row(`Save as Preset, a taken name${at}`, async () => {
    ask('fx.preset.create', { effectId });
    const field = await t.settled('fx.savePreset.value');
    if (!(field instanceof HTMLInputElement)) throw new Error('the name is no field');
    write(field, 'Layout preset');
    // A made-up Enter submits no form.
    await t.click('fx.savePreset.submit');
    const r = t.layoutProblems(await t.settled('message.fx.presetExists'));
    await t.click('message.cancel');
    await t.gone('message.fx.presetExists');
    await t.click('fx.savePreset.cancel');
    await t.gone('fx.savePreset');
    return r;
  });
  await asked('Rename Preset', 'fx.renamePreset', 'fx.renamePreset.cancel', () => {
    ask('fx.preset.rename', { presetId: made.presetId });
  });
  await asked('Delete Preset', 'message.fx.deletePreset', 'message.cancel', () => {
    ask('fx.preset.delete', { presetId: made.presetId });
  });
  await t.row(`Preferences, the final pictures${at}`, async () => {
    ask('ui.preferences.open', {});
    await t.click('preferences.category.display');
    const r = t.layoutProblems(await t.settled('preferences.renderer'));
    await t.click('preferences.cancel');
    await t.gone('preferences');
    return r;
  });
}

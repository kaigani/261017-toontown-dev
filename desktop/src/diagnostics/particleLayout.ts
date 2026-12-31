// The layout check's rows of M7 C7.3b (design note reviews/M7-design-particles-window.md §6.6, §8): a particle effect's
// page with a block of every type, with a type of a later version, outside its blocks, with drawings for sprites and with
// a refused value, and the Effect preview panel in each of its states; each at the docked width and at the least a float
// has. Not product code.
import type { EngineApi } from '../ipc';
import type { EffectLayoutTools } from './effectLayout';
import {
  cutWords,
  layoutProblems,
  type LayoutProblem,
  overruns,
  partedTicks,
  sideways,
  tenInView,
} from './layoutRules';
import { el, until } from './waiting';

const PAGES = [
  ['natureParticles', 'Snow with a long name'],
  ['actionParticles', 'Burst with a long name'],
] as const;

/** The widths: the docked panel as it is, its default, and the least a float's window has. */
const WIDTHS = [null, 330, 160] as const;

interface Made {
  /** Each effect with the types of its blocks, 4 frames each. */
  readonly effects: readonly { readonly id: string; readonly types: readonly string[] }[];
}

const first = (v: unknown) => (Array.isArray(v) ? String(v[0]) : '');

/** The heading of a particle type's presets and its buttons, once they are read. */
export async function presetsOf(type: string): Promise<{ heading: Element; buttons: Element[] }> {
  return until(`the presets of ${type}`, () => {
    const heading = el(`properties.effect.presets.type.${type}`);
    const grid = heading?.nextElementSibling;
    const buttons = grid?.classList.contains('preset-grid')
      ? Array.from(grid.querySelectorAll('.preset-button'))
      : [];
    return heading && buttons.length > 0 ? { heading, buttons } : null;
  });
}

/** The frame the row "a value refused" leaves the page at. */
export const REFUSED_FRAME = 2;

/** The rows whose page is given the kernel's answer with other facts, and the frames each moves the current frame to
 *  (ruling G-70 item 5). Each row ends at a frame other than the one the row before left, so the page reads it: two
 *  frame changes in a row that end where the page already is can be drawn as one with nothing to read (the macOS
 *  runner, run 52899782744: 6 then 7 after a row that ended at 7, "waited for the page to be read"). */
export const SUPPLIED_ROWS = [
  { name: 'a type of a later version', frames: [6] },
  { name: 'drawings for sprites', frames: [7] },
] as const;

/** The block's type pressed on the Element page of Properties. Every change of the arrangement rebuilds the dock
 *  (`applyPlan`), and Properties mounts again on its first page; the command's answer can come before the rebuild (the
 *  macOS runner, run 52809834970: the twelve rows of Properties alone in its column waited for the button), so a page
 *  chosen at once can be the page of the panel about to go. The Element page is chosen again while the panel that is
 *  there does not show it, as a person would after the panels moved. */
export function typePressed(type: string): Promise<Element> {
  return until(`the ${type} button to be pressed`, () => {
    const tab = el('properties.page.element');
    if (tab && tab.getAttribute('aria-selected') !== 'true') tab.click();
    return document.querySelector(`[data-tt-id="properties.effect.type.${type}"][aria-pressed="true"]`);
  });
}

/** Ten presets of the block's type without scrolling (06 §3.7, ruling G-64 item 2). `top`: with the page as it opens;
 *  `heading`: once the page is scrolled to the type's heading, the group needs no more. */
export async function tenPresets(type: string, at: 'top' | 'heading'): Promise<LayoutProblem[]> {
  const { heading, buttons } = await presetsOf(type);
  return tenInView(`properties.effect.presets.type.${type}`, heading, buttons, at);
}

/** An effect of each kind with a block of every type it has; drawings stand for the sprites of the second's last. */
export async function layoutParticles(t: EffectLayoutTools): Promise<Made> {
  const effects: { id: string; types: string[] }[] = [];
  for (const [type, name] of PAGES) {
    const facts = (await t.run('fx.types.get', { effectType: type }))['particleTypes'];
    const types = (Array.isArray(facts) ? (facts as { type: string }[]) : []).map((x) => x.type);
    const id = first(
      (
        await t.run('fx.create', {
          type,
          name: name.slice(0, 20),
          startFrame: 1,
          duration: 4 * types.length,
          params: {},
        })
      )['effectIds'],
    );
    for (const [i, particleType] of types.entries())
      if (i === 0) {
        const block = await t.run('fx.block.get', { effectId: id, frame: 1 });
        await t.run('fx.block.type.set', { blockId: block['id'], type: particleType });
      } else await t.run('fx.block.add', { effectId: id, frame: 4 * i + 1, type: particleType });
    effects.push({ id, types });
  }
  return { effects };
}

export async function particleLayoutRows(
  t: EffectLayoutTools,
  engine: EngineApi,
  made: Made,
  at: string,
  percent: number,
): Promise<void> {
  const judged = async (id: string): Promise<{ controls: number; problems: LayoutProblem[] }> => {
    const root = await t.settled(id);
    const { controls, problems } = layoutProblems(root, false);
    return {
      controls,
      problems: [...problems, ...sideways(root), ...cutWords(root), ...partedTicks(root), ...overruns(root)],
    };
  };
  const narrow = document.createElement('style');
  const placed = (text: string) =>
    until(`the page to show "${text}"`, () => {
      const p = el('properties.effect.block.place');
      return p?.textContent.includes(text) ? p : null;
    });
  const original = engine.effectPage?.bind(engine);
  for (const width of WIDTHS) {
    narrow.textContent =
      width === null
        ? ''
        : `.properties-panel, .effect-preview { width: ${String(width)}px; box-sizing: border-box }`;
    document.head.append(narrow);
    const where = `, ${width === null ? 'docked' : `${String(width)} wide`}${at}`;
    try {
      await t.run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
      await t.click('properties.page.element');
      for (const e of made.effects) {
        for (const [i, type] of e.types.entries())
          await t.row(`Particle page, ${type}${where}`, async () => {
            await t.run('app.context.set', { elementId: e.id, frame: 4 * i + 2 });
            await placed(`Block ${String(i + 1)} of`);
            await typePressed(type);
            return judged('properties.effect');
          });
      }
      const [nature] = made.effects;
      if (!nature) throw new Error('no effect');
      await t.row(`Particle page, outside its blocks${where}`, async () => {
        await t.run('app.context.set', { elementId: nature.id, frame: 4 * nature.types.length + 3 });
        await until('the note', () => el('properties.effect.note'));
        return judged('properties.effect');
      });
      await t.row(`Particle page, a value refused${where}`, async () => {
        await t.run('app.context.set', { elementId: nature.id, frame: REFUSED_FRAME });
        await until('the note to go', () => !el('properties.effect.note'));
        const field = await t.settled('properties.effect.areaWidth');
        if (!(field instanceof HTMLInputElement)) throw new Error('areaWidth is no field');
        field.focus();
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(field, '9999');
        field.dispatchEvent(new Event('input', { bubbles: true }));
        field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
        await until('the refusal', () => field.dataset['ttProblem'] !== undefined);
        return judged('properties.effect');
      });
      // No command makes these two on their own: a type of a later version comes from a file, and drawings on the
      // Sprites row would change the other rows. The page is given the kernel's answer with the facts of each.
      for (const [{ name, frames }, change] of [
        [
          SUPPLIED_ROWS[0],
          (p: Record<string, unknown>) => ({
            ...p,
            known: false,
            block: { ...(p['block'] as object), type: 'aurora borealis' },
          }),
        ],
        [SUPPLIED_ROWS[1], (p: Record<string, unknown>) => ({ ...p, drawings: 12 })],
      ] as const)
        await t.row(`Particle page, ${name}${where}`, async () => {
          if (!original) throw new Error('this window has no page read');
          const last = frames[frames.length - 1];
          let given = false;
          engine.effectPage = async (request) => {
            const page = change((await original(request)) as Record<string, unknown>);
            if (request.frame === last) given = true;
            return page;
          };
          try {
            for (const frame of frames) await t.run('app.context.set', { elementId: nature.id, frame });
            await until('the page to be read', () => given);
            return await judged('properties.effect');
          } finally {
            engine.effectPage = original;
          }
        });
      await previewRows(t, judged, where);
    } finally {
      narrow.remove();
    }
  }
  await t.run('window.panel.set', { panelId: 'effectPreview', visible: false });
  // Ten presets of each type, in two layouts. The Default workspace, where Properties shares its column with the Pen,
  // Text and Cells panels: the group fits its view once the page is scrolled to it, at 100 and at 150 percent. And
  // Properties alone in its column, as the live review had it (C73B-R1L-02): ten with the page at its top, at 100
  // percent (at 150 the window has two thirds of the height it has on a display at 150 percent).
  await t.run('workspace.reset', { name: 'Default', select: true });
  const layouts = [['the Default workspace', 'heading', []]] as [string, 'top' | 'heading', string[]][];
  if (percent === 100) layouts.push(['Properties alone in its column', 'top', ['pen', 'text', 'cells']]);
  for (const [layout, mode, hide] of layouts) {
    for (const panelId of hide) await t.run('window.panel.set', { panelId, visible: false });
    await t.run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
    await t.click('properties.page.element');
    for (const e of made.effects)
      for (const [i, type] of e.types.entries())
        await t.row(`Particle page, ten presets of ${type}, ${layout}${at}`, async () => {
          await t.run('app.context.set', { elementId: e.id, frame: 4 * i + 2 });
          await typePressed(type);
          await t.settled('properties.effect');
          const problems = await tenPresets(type, mode);
          return { controls: Math.min(10, (await presetsOf(type)).buttons.length), problems };
        });
  }
  await t.run('workspace.reset', { name: 'Default', select: true });
  await t.run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
}

/** The Effect preview panel: nothing kept, a kept frame, a job in its work and one that was stopped. */
async function previewRows(
  t: EffectLayoutTools,
  judged: (id: string) => Promise<{ controls: number; problems: LayoutProblem[] }>,
  where: string,
) {
  const caption = (text: string) =>
    until(`the caption "${text}"`, () => el('effectPreview.caption')?.textContent.includes(text));
  await t.run('fx.preview.cache.delete', {});
  await t.run('fx.preview.options.set', {
    size: 'quarter',
    followCurrentFrame: true,
    defaultRange: 'single',
  });
  await t.run('app.context.set', { frame: 2 });
  await t.run('fx.preview.open', {});
  await t.row(`Effect preview, nothing kept${where}`, async () => {
    await caption('No preview of frame 2');
    return judged('effectPreview');
  });
  await t.row(`Effect preview, a kept frame${where}`, async () => {
    const job = await t.run('fx.preview.render', {});
    await t.run('job.wait', { jobId: job['jobId'] });
    await until('the picture', () => el('effectPreview.picture'));
    return judged('effectPreview');
  });
  await t.row(`Effect preview, rendering${where}`, async () => {
    await t.run('fx.preview.options.set', { size: 'full', defaultRange: 'fromCurrent' });
    await t.run('fx.preview.render', { startFrame: 1, endFrame: 99_999 });
    try {
      await until('the step', () => el('effectPreview.step'));
      const r = await judged('effectPreview');
      if (!el('effectPreview.stop')) throw new Error('the job ended before the panel was judged');
      return r;
    } finally {
      await t.run('fx.preview.stop', {});
      await until('Render', () => el('effectPreview.render'));
    }
  });
}

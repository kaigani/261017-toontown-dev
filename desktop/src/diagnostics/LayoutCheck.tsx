// The layout check of M7 C7.1's dialogs and windows (ruling G-28 item 4; `toontown --layout-check <out>`, a diagnostics
// build only; desktop/src-tauri/src/timing_check.rs). The window opens each one through its own actions, in the running
// application with its own styles, and judges every control by `layoutRules.ts`: it has a size, a visible name and a
// place in its window. The main window is judged at 100 and at 150 percent. The colour editor's window judges itself and
// leaves the answer with the host, where this one reads it. So does the Properties panel in its floating window, whose
// colour chooser is judged at 260 and at 160 wide, the least a float has (ruling G-34 item 5). A control case must fail: the tint dialog with its names
// taken away, and its chip with no size (both defects of C7.1b's first build). Not product code.
import { useEffect, useRef } from 'react';

import { useHost, type HostApi } from '../ipc';
import { useActions, type ActionsApi } from '../shell/actionsApi';
import { useDialogs, type DialogsApi } from '../shell/dialogsApi';
import { openTimelineDialog } from '../timeline/dialogOpen';
import { judgeForm, shownForm } from './editorForm';
import { effectLayoutRows, layoutEffects, TYPES } from './effectLayout';
import {
  cutWords,
  layoutProblems,
  type LayoutProblem,
  mainViewProblems,
  overruns,
  sideways,
} from './layoutRules';
import { layoutParticles, particleLayoutRows, tenPresets } from './particleLayout';
import { layoutElements, propertiesLayoutRows } from './propertiesLayout';
import { layoutSound, soundLayoutRows } from './soundLayout';
import { el, pause, until } from './waiting';

interface Row {
  name: string;
  ok: boolean;
  controls: number;
  problems: LayoutProblem[];
  error?: string;
  /** Of a control case: it holds when the rules find these. */
  expects?: string[];
  /** Of the main window's row: the view it was given, in logical pixels. */
  view?: { width: number; height: number };
}

/** What another window found of itself. */
interface EditorAnswer {
  kind: string;
  name: string;
  /** When the window was made: its beats are its own, and the editor's is made anew when it was closed. */
  shownAt?: number;
  beat: number;
  width: number;
  height: number;
  controls: number;
  problems: LayoutProblem[];
}

/** The element, once its box has not changed for a few frames. */
async function settled(id: string): Promise<HTMLElement> {
  const found = await until(id, () => el(id));
  let last = '';
  let same = 0;
  await until(`${id} to settle`, async () => {
    await pause(40);
    const r = (el(id) ?? found).getBoundingClientRect();
    const now = `${String(r.left)} ${String(r.top)} ${String(r.width)} ${String(r.height)}`;
    same = now === last ? same + 1 : 0;
    last = now;
    return same >= 3;
  });
  return el(id) ?? found;
}

/** The least layer of what the application floats over the docking layout (`styles.css`: a status popup). */
const LEAST_LAYER = 40;

/** Whether each divider of the docking layout lies under what the application floats: one above it would take a press
 *  meant for a menu or a chooser. (Under a dialog the layout is inert, so it takes none there.) */
function dividersUnder(): { controls: number; problems: LayoutProblem[] } {
  const problems: LayoutProblem[] = [];
  const cover = document.createElement('div');
  cover.style.cssText = `position: fixed; inset: 0; z-index: ${String(LEAST_LAYER)}`;
  document.body.append(cover);
  let controls = 0;
  for (const s of Array.from(document.querySelectorAll('.tt-dockview .dv-sash'))) {
    const r = s.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    controls += 1;
    const top = document.elementFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    if (top && top !== cover)
      problems.push({ id: `divider ${String(controls)}`, rule: 'covered', detail: 'it lies above a menu' });
  }
  cover.remove();
  return { controls, problems };
}

/** The colour editor's window: its own answer, over and over, for the main window to read. An answer is of one form,
 *  shown from its start to its end. */
async function judgeEditor(host: HostApi, stopped: () => boolean) {
  for (let beat = 0; !stopped(); beat += 1) {
    const form = shownForm();
    const judged = form && (await judgeForm(form));
    if (judged) {
      const answer: EditorAnswer = {
        kind: form.kind,
        name: form.name,
        shownAt: performance.timeOrigin,
        beat,
        width: window.innerWidth,
        height: window.innerHeight,
        ...judged,
      };
      await host.layoutCheckPut(answer);
    }
    await pause(150);
  }
}

const BONE_COLOUR = 'properties.skeleton.boneColour';
/** The main window's view asked for every row it judges, in logical pixels: the height is judged. */
const MAIN_VIEW = [1024, 640] as const;

/** The window's view once it has moved from `was` (2 s at most) and then held its size for 300 ms. */
async function viewSettled(was: readonly [number, number]): Promise<void> {
  const now = () => `${String(window.innerWidth)} ${String(window.innerHeight)}`;
  const before = `${String(was[0])} ${String(was[1])}`;
  for (let t = 0; t < 40 && now() === before; t += 1) await pause(50);
  let last = '';
  let same = 0;
  await until('the window to hold its size', async () => {
    await pause(100);
    same = now() === last ? same + 1 : 0;
    last = now();
    return same >= 3;
  });
}

/** The Properties panel in its floating window: the colour chooser opened over and over, its answer left for the main
 *  window with the width it was judged at. */
async function judgeFloat(host: HostApi, stopped: () => boolean) {
  for (let beat = 0; !stopped(); beat += 1) {
    try {
      (await until('properties.page.element', () => el('properties.page.element'))).click();
      const chip = await until(`${BONE_COLOUR}, enabled`, () => {
        const found = el(BONE_COLOUR);
        return found instanceof HTMLButtonElement && !found.disabled ? found : null;
      });
      const width = window.innerWidth;
      chip.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      chip.click();
      const judged = layoutProblems(await settled('colourChooser'));
      (await until('colourChooser.cancel', () => el('colourChooser.cancel'))).click();
      // Resized meanwhile: judged again at its new width.
      if (window.innerWidth === width)
        await host.layoutCheckPut({
          kind: 'float',
          name: '',
          beat,
          width,
          height: window.innerHeight,
          ...judged,
        });
    } catch {
      // Not there yet: the main window says what it waited for.
    }
    await pause(150);
  }
}

async function runChecks(
  host: HostApi,
  actions: ActionsApi,
  dialogs: DialogsApi,
  image: string | null,
  dir: string | null,
): Promise<Row[]> {
  const rows: Row[] = [];
  const run = async (command: string, params: Record<string, unknown>) => {
    const env = await host.engine.run(command, params).done;
    if (env.status !== 'ok') throw new Error(`${command}: ${env.error?.message ?? env.status}`);
    return (env.result ?? {}) as Record<string, unknown>;
  };
  const row = async (name: string, work: () => Promise<{ controls: number; problems: LayoutProblem[] }>) => {
    try {
      const r = await work();
      rows.push({ ...r, name, ok: r.controls > 0 && r.problems.length === 0 });
    } catch (e: unknown) {
      rows.push({
        name,
        ok: false,
        controls: 0,
        problems: [],
        error: e instanceof Error ? e.message : String(e),
      });
    }
  };
  const click = async (id: string) => {
    (await until(id, () => el(id))).click();
  };
  const gone = (id: string) => until(`${id} to close`, () => el(id) === null);
  const strings = (v: unknown) =>
    Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];

  // The main window's view, the same height on both systems (rulings G-69 item 4, G-70 item 4). The window opens at
  // 1280 x 800; the macOS runner gave it a view of 1280 x 642 (run 52809834970: the system fits a window to the room
  // its screen has free), so the rows at 150 percent were judged in a view 428 high there and 533 high on Windows. The
  // check asks for a view of 1024 x 640: asked for 1280 wide, the macOS runner gave 1024 and the Windows runner 1536 (run
  // 52875910717). A window's view on macOS is lower than the size asked (32 px: the colour editor's 600 gave 568), so
  // the height is asked once more with the difference. The height is what the rows depend on and is judged; the width
  // a runner gives is reported.
  const [width, height] = MAIN_VIEW;
  await row(`The main window's view, ${String(height)} high`, async () => {
    for (let ask = 0; ask < 2; ask += 1) {
      const [w, h] = [window.innerWidth, window.innerHeight];
      if (h === height) break;
      await host.layoutCheckView({ size: [width, ask === 0 ? height : 2 * height - h] });
      await viewSettled([w, h]);
    }
    const view = { width: window.innerWidth, height: window.innerHeight };
    return { controls: 1, problems: mainViewProblems(view, height), view };
  });

  const made = await run('colour.palette.create', {
    name: 'Layout',
    styles: ['Day', 'Night'],
    makeCurrent: true,
    swatches: [
      { name: 'Flat', value: { rgba: '#FF000080' } },
      { name: 'Fade', value: { rgba: '#00FF00FF' } },
    ],
  });
  const paletteId = String(made['paletteId']);
  const [flat, fade] = strings(made['colourIds']);
  if (!flat || !fade) throw new Error('the palette has no colours');
  await run('colour.swatch.set', { colourId: fade, kind: 'linearGradient' });
  const cloth = image
    ? String(
        (
          await run('colour.swatch.create', {
            paletteId,
            name: 'Cloth',
            kind: 'texture',
            value: { image },
            makeCurrent: false,
          })
        )['colourId'],
      )
    : null;
  await run('window.panel.set', { panelId: 'colour', visible: true, floating: false, focus: true });
  await run('colour.current.set', { colourId: flat });

  // The colour editor's window, at its first size and at its least.
  let beat = -1;
  for (const size of ['first', 'least'] as const) {
    for (const [label, colourId, kind, name] of [
      ['a solid', flat, 'solid', 'Flat'],
      ['a gradient', fade, 'gradient', 'Fade'],
      ['a texture', cloth, 'texture', 'Cloth'],
    ] as const) {
      await row(`Colour editor, ${label}, at its ${size} size`, async () => {
        if (!colourId) throw new Error('no texture image was given');
        await run('colour.editor.open', { colourId });
        if (size === 'least') await host.layoutCheckView({ editor: 'least' });
        await pause(600);
        const start = (await host.layoutCheckGet()) as EditorAnswer | null;
        beat = start?.beat ?? -1;
        return until(`the editor to show ${name}`, async () => {
          const a = (await host.layoutCheckGet()) as EditorAnswer | null;
          const later = a && (a.shownAt !== start?.shownAt || a.beat > beat + 1);
          return later && a.kind === kind && a.name === name ? a : null;
        });
      });
    }
  }
  await run('colour.editor.close', { commit: false });

  /** A dialog the window opens for `command`, judged, then cancelled. */
  const dialog = async (name: string, id: string, open: () => void, inside?: () => Promise<void>) => {
    await row(name, async () => {
      open();
      const r = layoutProblems(await settled(id));
      await inside?.();
      await click(`${id}.cancel`);
      await gone(id);
      return r;
    });
  };
  const ask = (command: string, params: Record<string, unknown>) => () => {
    void actions.perform(command, params);
  };
  const chooser = (where: string, chip: string) =>
    row(`Colour chooser, ${where}`, async () => {
      // Enabled once the kernel's answer about its command has come.
      const ready = () => {
        const found = el(chip);
        return found instanceof HTMLButtonElement && found.disabled ? null : found;
      };
      (await until(`${chip}, enabled`, ready)).scrollIntoView({ block: 'nearest' });
      await click(chip);
      const r = layoutProblems(await settled('colourChooser'));
      await click('colourChooser.cancel');
      await gone('colourChooser');
      return r;
    });

  const effectTools = { run, row, click, gone, settled, layoutProblems, actions };
  const effects = await layoutEffects(effectTools);
  const particles = await layoutParticles(effectTools);
  const skeletonId = await run('anim.skeleton.create', {}).then((r) => String(r['skeletonId']));
  const elements = await layoutElements(
    effectTools,
    skeletonId,
    TYPES.map(([, label], i) => [label, effects.ids[i] ?? '']),
  );
  const sound = await layoutSound(effectTools, host, dir);
  for (const percent of [100, 150]) {
    const at = ` at ${String(percent)} percent`;
    await host.layoutCheckView({ zoom: percent / 100 });
    await pause(400);
    for (const mode of ['offset', 'blend'] as const) {
      const id = mode === 'offset' ? 'colour.tintOffset' : 'colour.tintBlend';
      await dialog(`Tint ${mode}${at}`, id, ask('colour.tintDialog.open', { mode }), async () => {
        if (mode === 'blend') return;
        await click('colour.tintOffset.mode.hsb');
        await row(`Tint offset, HSB${at}`, async () => layoutProblems(await settled(id)));
      });
    }
    await row(`Menus over the layout's dividers${at}`, () => Promise.resolve(dividersUnder()));
    await dialog(`New Palette${at}`, 'colour.newPalette', ask('colour.palette.create', {}));
    await dialog(`Rename Palette${at}`, 'colour.renamePalette', ask('colour.palette.rename', { paletteId }));
    await dialog(`Export Palette${at}`, 'colour.export', ask('colour.palette.export', {}));
    await dialog(`Replace Uses${at}`, 'colour.replace', ask('colour.recolour.apply', { fromColourId: flat }));
    await dialog(`Missing Colours${at}`, 'colour.missing', ask('colour.missing.list', {}));
    await dialog(
      `Element Colours${at}`,
      'timelineColours',
      ask('element.colour.set', { elementId: skeletonId }),
      async () => {
        await chooser(`Element Colours, marker${at}`, 'timelineColours.marker.chooser');
        await chooser(`Element Colours, background${at}`, 'timelineColours.background.chooser');
      },
    );
    for (const [title, item, id] of [
      ['Marker Colour', 'markerColour', 'timelineMarkerColour'],
      ['Background Colour', 'backgroundColour', 'timelineBackgroundColour'],
    ] as const)
      await dialog(
        `${title}${at}`,
        id,
        () => {
          void openTimelineDialog(
            dialogs,
            { id: item, label: title, dialog: item, elementId: skeletonId },
            { rows: [], selected: [], scene: null },
            () => Promise.resolve(null),
          );
        },
        () => chooser(`${title}${at}`, `${id}.chooser`),
      );
    await row(`Preferences' colours${at}`, async () => {
      void actions.perform('ui.preferences.open', {});
      await click('preferences.category.drawingAids');
      for (const c of ['previousColour', 'nextColour'])
        await chooser(`Preferences, ${c}${at}`, `pref.drawing.onionSkin.${c}.chooser`);
      const r = layoutProblems(await settled('preferences'));
      await click('preferences.cancel');
      await gone('preferences');
      return r;
    });
    await run('window.panel.set', { panelId: 'properties', visible: true, focus: true });
    await run('xsheet.currentCell.set', { elementId: skeletonId, frame: 1 });
    await click('properties.page.element');
    await chooser(`Properties, a skeleton's bone colour${at}`, BONE_COLOUR);
    await effectLayoutRows(effectTools, effects, at);
    await propertiesLayoutRows(effectTools, elements, at);
    await particleLayoutRows(effectTools, host.engine, particles, at, percent);
    await soundLayoutRows(effectTools, sound, at);
    // The skeleton again: the floating panel below shows its page.
    await run('xsheet.currentCell.set', { elementId: skeletonId, frame: 1 });
    await run('window.panel.set', { panelId: 'colour', visible: true, focus: true });
    await row(`Colour panel${at}`, async () => layoutProblems(await settled('colour'), false));
  }
  await host.layoutCheckView({ zoom: 1 });
  await pause(400);

  // The chooser in a floating panel, at a narrow width and at the least one.
  for (const width of [260, 160]) {
    await row(`Colour chooser, in a float ${String(width)} wide`, async () => {
      const geometry = { x: 120, y: 120, width, height: 480 };
      await run('window.panel.set', { panelId: 'properties', visible: true, floating: true, geometry });
      return until(`the float to be ${String(width)} wide with its chooser open`, async () => {
        const a = (await host.layoutCheckGet()) as EditorAnswer | null;
        return a?.kind === 'float' && Math.abs(a.width - width) <= 2 ? a : null;
      });
    });
  }
  await run('window.panel.set', { panelId: 'properties', visible: true, floating: false });

  // The controls: the defects of earlier builds, put back for one look each.
  const control = async (css: string, expects: LayoutProblem['rule'][], look: () => Promise<void>) => {
    const broken = document.createElement('style');
    broken.textContent = css;
    document.head.append(broken);
    const from = rows.length;
    await look();
    broken.remove();
    const found = rows.slice(from).find((r) => r.name.startsWith('Control:'));
    if (found) {
      found.expects = expects;
      found.ok =
        found.error === undefined && expects.every((rule) => found.problems.some((p) => p.rule === rule));
    }
  };
  await control(
    '.colour-editor-letter, .tint-field-letter { display: none } .colour-chip { width: 0 }',
    ['label', 'size'],
    () =>
      dialog(
        'Control: names and a size taken away',
        'colour.tintBlend',
        ask('colour.tintDialog.open', { mode: 'blend' }),
      ),
  );
  await control('.effect-row { min-width: 400px }', ['sideways'], () =>
    row('Control: an effect page wider than its panel', async () => {
      await run('window.panel.set', { panelId: 'properties', visible: true, focus: true });
      await run('app.context.set', { elementId: effects.ids[3] ?? '', frame: 1 });
      await click('properties.page.element');
      return { controls: 0, problems: sideways(await settled('properties.effect')) };
    }),
  );
  await control('.field-label { flex: none !important; width: 8px; min-width: 0 !important }', ['cut'], () =>
    row('Control: names with no room beside their fields', async () => {
      await run('app.context.set', { elementId: effects.ids[3] ?? '', frame: 1 });
      return { controls: 0, problems: cutWords(await settled('properties.effect')) };
    }),
  );
  await control('.tt-dockview { isolation: auto !important }', ['covered'], () =>
    row("Control: the layout's dividers above a menu", () => Promise.resolve(dividersUnder())),
  );
  // C7.3b's two (ruling G-64 item 2): the type buttons as the first build had them, a name past its button at 160 px,
  // and a preset grid of two a line at the default width, ten not in its view in the Default workspace.
  const [nature] = particles.effects;
  const eruption = nature ? nature.types.indexOf('eruption') : -1;
  await control(
    '.properties-panel { width: 160px; box-sizing: border-box } .particle-types > button { flex: 1 1 0 !important; min-width: 0 !important }',
    ['overrun'],
    () =>
      row("Control: a particle type's name past its button at 160 px", async () => {
        await run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
        await run('app.context.set', { elementId: nature?.id ?? '', frame: 4 * eruption + 2 });
        await click('properties.page.element');
        await until('the eruption button to be pressed', () =>
          document.querySelector('[data-tt-id="properties.effect.type.eruption"][aria-pressed="true"]'),
        );
        return { controls: 0, problems: overruns(await settled('properties.effect.type')) };
      }),
  );
  await control(
    '.preset-grid { grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)) !important }',
    ['ten'],
    () =>
      row('Control: two presets a line at the default width', async () => {
        await run('workspace.reset', { name: 'Default', select: true });
        await run('window.panel.set', { panelId: 'properties', visible: true, floating: false, focus: true });
        await click('properties.page.element');
        await run('app.context.set', { elementId: nature?.id ?? '', frame: 4 * eruption + 2 });
        await settled('properties.effect');
        return { controls: 0, problems: await tenPresets('eruption', 'heading') };
      }),
  );
  return rows;
}

export default function LayoutCheck({ editor, float }: { editor: boolean; float?: string | undefined }) {
  const host = useHost();
  const actions = useActions();
  const dialogs = useDialogs();
  const latest = useRef({ actions, dialogs });
  useEffect(() => {
    latest.current = { actions, dialogs };
  });
  useEffect(() => {
    const life = { stopped: false };
    void (async () => {
      // No plan: an ordinary run of a diagnostics build, or a host without the check.
      const plan = await host.layoutCheckPlan().catch(() => null);
      if (!plan || life.stopped) return;
      if (editor) {
        await judgeEditor(host, () => life.stopped);
        return;
      }
      if (float !== undefined) {
        if (float === 'properties') await judgeFloat(host, () => life.stopped);
        return;
      }
      const { actions: act, dialogs: open } = latest.current;
      const rows = await runChecks(host, act, open, plan.image, plan.dir ?? null).catch(
        (e: unknown): Row[] => [
          {
            name: 'the check itself',
            ok: false,
            controls: 0,
            problems: [],
            error: e instanceof Error ? e.message : String(e),
          },
        ],
      );
      await host.timingCheckReport({ ok: rows.every((r) => r.ok), rows });
    })();
    return () => {
      life.stopped = true;
    };
  }, [editor, float, host]);
  return null;
}

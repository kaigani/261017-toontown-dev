// The Effect tools palette and an effect's icon in the Timeline (06 §2.5, §2.7, §2.9; M7 C7.2b, design note 5 §3, §4): a
// button makes an effect, makes it current and shows its page; the two switches are the kernel's; an icon says whether
// its effect acts.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import {
  createScriptedHost,
  DEFAULT_LAYOUT,
  NO_PROJECT_STATE,
  ok,
  type ScriptedHost,
} from '../test-support/scriptedHost';
import { hasEffectIcon } from './effectTools';

afterEach(cleanup);

const state = (mode: string, element: { id: string; name: string; type: string } | null) => ({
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
  element,
  frame: 5,
  mode,
  startScreenVisible: false,
});
const row = (elementId: string, type: string, visibleInScene: boolean) => ({
  elementId,
  name: elementId,
  type,
  depth: 0,
  parentId: null,
  collapsed: false,
  visibleInScene,
  hiddenByParent: false,
  locked: false,
  bar: { start: 1, end: 24, loops: 1 },
  keyframes: [],
  childKeyframeFrames: [],
});
const el = (id: string): HTMLElement => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const press = async (id: string) => {
  const b = await waitFor(() => {
    const e = el(id) as HTMLButtonElement;
    expect(e.disabled).toBe(false);
    return e;
  });
  fireEvent.click(b);
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);
const settle = () =>
  act(async () => {
    await new Promise((r) => setTimeout(r, 30));
  });

async function shell(
  mode: string,
  element: { id: string; name: string; type: string } | null,
  warnings: { code: string; message: string }[] = [],
): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(state(mode, element)),
    'workspace.get': () => {
      const layout = {
        ...DEFAULT_LAYOUT,
        toolPalettes: [{ id: 'effectTools', visible: true, floating: false }],
      };
      return ok({ ...layout, fullScreen: layout });
    },
    'fx.types.list': () => ok({ types: [{ type: 'blur', displayName: 'Blur' }] }),
    'fx.create': () => ({ ...(ok({ effectIds: ['el_new'], paramElementIds: {} }) as object), warnings }),
    'element.current.set': () => ok({}),
  });
  h.available = (ref) =>
    ref.commandId === 'fx.allEffects.set'
      ? { enabled: true, checked: true, params: { enabled: false } }
      : ref.commandId === 'timeline.effectParameterRows.set'
        ? { enabled: true, checked: false, params: { ...ref.params, visible: true } }
        : { enabled: true };
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  await waitFor(() => el('effectTools.blur'));
  return h;
}

describe('the Effect tools palette (06 §2.5)', () => {
  it('a button makes the effect, makes it current and asks for its page', async () => {
    const h = await shell('staging', null);
    const pages: unknown[] = [];
    const heard = (e: Event) => pages.push((e as CustomEvent).detail);
    window.addEventListener('tt-properties-page', heard);
    await press('effectTools.blur');
    await waitFor(() => {
      expect(sent(h, 'element.current.set')).toEqual([{ elementId: 'el_new' }]);
    });
    await settle();
    window.removeEventListener('tt-properties-page', heard);
    expect(sent(h, 'fx.create')).toEqual([{ type: 'blur' }]);
    expect(pages).toEqual(['element']);
    expect(document.body.textContent).not.toContain('Staging Mode only');
  });

  it('in drawing mode the tooltip says where it shows, and the status line after', async () => {
    await shell('drawing', null, [{ code: 'fx.notVisibleInDrawingMode', message: 'm' }]);
    await waitFor(() => {
      expect(el('effectTools.blur').title).toBe('Blur: seen in Staging Mode only (View › Staging Mode)');
    });
    await press('effectTools.blur');
    await waitFor(() => {
      expect(document.body.textContent).toContain(
        'The effect is made. It shows in Staging Mode only (View › Staging Mode).',
      );
    });
  });

  it('the particle types are made as the others, by the name the effect commands have for them', async () => {
    const h = await shell('staging', null);
    await press('effectTools.natureParticles');
    await waitFor(() => {
      expect(sent(h, 'fx.create')).toEqual([{ type: 'natureParticles' }]);
      // It is the current element then, as every effect a person makes.
      expect(sent(h, 'element.current.set')).toEqual([{ elementId: 'el_new' }]);
    });
    expect(hasEffectIcon('actionParticles') && hasEffectIcon('particleImpact')).toBe(true);
    expect(el('effectTools.actionParticles').querySelector('svg')).not.toBeNull();
  });

  it("the switches send the kernel's next state; the parameter rows need an effect", async () => {
    const h = await shell('staging', { id: 'el_fx', name: 'Soft', type: 'blur' });
    // What each declares (an agent follows it) is what its press sends.
    const declared = (id: string) => JSON.parse(el(id).getAttribute('data-tt-params') ?? 'null') as unknown;
    await waitFor(() => {
      expect(declared('effectTools.allEffects')).toEqual({ enabled: false });
      expect(declared('effectTools.parameterRows')).toEqual({ elementId: 'el_fx', visible: true });
    });
    await press('effectTools.allEffects');
    await press('effectTools.parameterRows');
    await waitFor(() => {
      expect(sent(h, 'fx.allEffects.set')).toEqual([{ enabled: false }]);
      expect(sent(h, 'timeline.effectParameterRows.set')).toEqual([{ elementId: 'el_fx', visible: true }]);
    });
    cleanup();
    await shell('staging', { id: 'el_bob', name: 'Bob', type: 'drawing' });
    const b = el('effectTools.parameterRows') as HTMLButtonElement;
    expect(b.disabled).toBe(true);
    expect(b.title).toBe('Select an effect first.');
  });
});

describe("an effect's icon in the Timeline (06 §2.7)", () => {
  const acts = { active: true, frames: { start: 1, end: 24 }, why: null };
  const never = (why: string) => ({ active: false, frames: null, why });
  let switchedOn = true;
  const timeline = async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok(state('staging', null)),
      'timeline.rows.list': () =>
        ok({
          sceneId: 'sc_1',
          sceneLength: 24,
          currentFrame: 5,
          playbackRange: { mode: 'auto', start: 1, end: 24 },
          rows: [
            { ...row('el_a', 'blur', true), effect: switchedOn ? acts : never('switchedOff') },
            { ...row('el_b', 'clipping', false), effect: never('hidden') },
            row('el_c', 'drawing', true),
          ],
        }),
      'timeline.view.set': () => ok({ zoomLevel: 6, firstFrame: 1, lastFrame: 40 }),
      'cell.selection.get': () =>
        ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_a', currentFrame: 5 }),
      'timeline.playbackRange.get': () => ok({ mode: 'auto', start: 1, end: 24 }),
      'xsheet.exposures.get': () => ok({ columns: [] }),
      'timeline.frameLabel.get': (p) =>
        ok({ labels: (Array.isArray(p['frames']) ? (p['frames'] as number[]) : []).map(String) }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="timeline" />
      </HostProvider>,
    );
    await waitFor(() => el('timeline.row.el_a.effect'));
    await settle();
    return h;
  };
  const label = (id: string) => el(`timeline.row.${id}.effect`).getAttribute('data-tt-label');

  it('is plain when the effect acts, dimmed with the reason when not; a drawing has none', async () => {
    await timeline();
    expect(label('el_a')).toBe('active');
    expect(label('el_b')).toBe('inactive: It is hidden.');
    expect(el('timeline.row.el_b.effect').querySelector('.dim')).not.toBeNull();
    expect(document.querySelector('[data-tt-id="timeline.row.el_c.effect"]')).toBeNull();
  });

  it('the switch of all effects dims every one: the rows are read again at its event', async () => {
    const h = await timeline();
    expect(label('el_a')).toBe('active');
    const read = () => sent(h, 'timeline.rows.list').length;
    const before = read();
    switchedOn = false;
    act(() => {
      h.event('anim.display.changed', { option: 'onionSkin', value: true });
    });
    await settle();
    expect(read()).toBe(before);
    act(() => {
      h.event('anim.display.changed', { option: 'effects', value: false });
    });
    await waitFor(() => {
      expect(label('el_a')).toBe('inactive: Effects in Views is off.');
    });
    switchedOn = true;
  });
});

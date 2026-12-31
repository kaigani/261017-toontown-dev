// Ruling E-84 item 3 (M5 C5.2b round 2): playback costs nothing outside the panels that show the frame (the C5.1b rule).
// The shell is mounted with a project open and the default arrangement (the Camera view, the Timeline with the
// Exposure Sheet behind it, the colour and Properties tabs, History), thirty playback frames arrive as the kernel sends
// them (`app.state.changed` with the frame alone, `shell.playbackFrame`, and `timeline.currentFrame.changed` ten times a
// second), and the components that rendered meanwhile are those of the allow-list below, each with its reason.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { setRenderProbe } from '../state/renderProbe';
import effectTypes from '../test-support/effect-types.json';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';

afterEach(() => {
  setRenderProbe(null);
  cleanup();
});

const PROJECT_STATE = {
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
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

/** The components that may render at a playback frame: each shows something that changes with the frame. */
const FRAME_SHOWING: Readonly<Record<string, string>> = {
  WindowTitle: "the main window's title names the frame (01 §5.1)",
  StatusBar: "the status bar's playback segment shows the frame (01 §9.1)",
  TimelinePanel: 'the playhead follows every played frame (04 §9; `shell.playbackFrame`)',
  CanvasView: 'the Camera and Drawing views draw the played frame (09 §2)',
  ExposureSheetPanel:
    "the current cell's row follows the current frame (04 §12.5; `timeline.currentFrame.changed`)",
  SheetHeaders: 'inside the Exposure Sheet panel, rendered with its current-frame row',
  SheetToolbar: 'inside the Exposure Sheet panel, rendered with its current-frame row',
  ElementListPanel: 'inside the Exposure Sheet panel, rendered with its current-frame row',
  LightTablePanel: 'inside the Exposure Sheet panel, rendered with its current-frame row',
  DrawingInspectorPage: 'shows the drawing exposed at the current frame (02 §6; SI-168)',
  ElementPage:
    "the Element page's fields are those of the current frame (05 §7; `timeline.currentFrame.changed`)",
  EffectFields:
    "an effect's values, its keyframe controls and the note of their frame follow the current frame (06 §2.11; design note 5 §5.1)",
  ParticleFields:
    'the page is of the block at the current frame and is read again when playback stops (06 §3.8.2; design note 7 §6.1); what it shows, `ParticleBlockPage`, waits for that',
  PreviewArea:
    "the Effect preview panel's picture is that of the current frame (06 §5.2; design note 7 §8); its controls wait",
};

/** Thirty playback frames as the kernel sends them, and what rendered meanwhile. */
async function play(h: ScriptedHost, frameIs: (f: number) => void = () => undefined) {
  const rendered = new Map<string, number>();
  setRenderProbe((name) => {
    rendered.set(name, (rendered.get(name) ?? 0) + 1);
  });
  for (let f = 2; f <= 31; f++) {
    await act(async () => {
      frameIs(f);
      h.event('app.state.changed', { changed: ['frame'], state: { ...PROJECT_STATE, frame: f } });
      h.event('shell.playbackFrame', { sceneId: 'sc_1', frame: f, playing: true });
      if (f % 3 === 0)
        h.event('timeline.currentFrame.changed', { sceneId: 'sc_1', frame: f, source: 'playback' });
      await new Promise((r) => setTimeout(r, 5));
    });
  }
  await act(async () => {
    await new Promise((r) => setTimeout(r, 200));
  });
  const outside = [...rendered.keys()].filter((name) => !(name in FRAME_SHOWING)).sort();
  expect(outside, `rendered at a playback frame: ${JSON.stringify(Object.fromEntries(rendered))}`).toEqual(
    [],
  );
  return rendered;
}

describe('thirty playback frames (ruling E-84 item 3)', () => {
  it('render only the components that show the frame', async () => {
    const h = createScriptedHost({ 'app.state.get': () => ok(PROJECT_STATE) });
    render(
      <HostProvider api={createHostApi(h)}>
        <App />
      </HostProvider>,
    );
    await screen.findByText('Walk', { exact: false }).catch(() => undefined);
    // The shell settles (its reads answered, the dock built).
    await act(async () => {
      await new Promise((r) => setTimeout(r, 400));
    });
    const rendered = await play(h);
    // And the frame-showing components did follow the frames (the probe saw the playback).
    expect(rendered.get('WindowTitle') ?? 0).toBeGreaterThan(0);
  });

  it("with an effect's page shown: the page follows, its presets do not, and nothing of the effect is read before the stop", async () => {
    let frame = 1;
    const h = createScriptedHost({
      'app.state.get': () => ok({ ...PROJECT_STATE, frame }),
      'playback.state.get': () => ok({ playing: false }),
      'cell.selection.get': () =>
        ok({
          elementIds: [],
          from: 0,
          to: 0,
          rowsSelected: 0,
          currentElementId: 'el_fx',
          currentFrame: frame,
        }),
      'element.get': () =>
        ok({
          id: 'el_fx',
          name: 'Haze',
          elementType: 'shake',
          start: 1,
          duration: 24,
          loops: 1,
          annotation: false,
          role: 'normal',
          deformable: false,
        }),
      'fx.types.get': () =>
        ok({
          type: 'shake',
          paramsSchema: {
            type: 'object',
            properties: { amplitude: { type: 'number', minimum: 0, maximum: 100, animatable: true } },
          },
        }),
      'fx.get': () =>
        ok({
          id: 'el_fx',
          type: 'shake',
          startFrame: 1,
          duration: 24,
          loops: 1,
          animated: false,
          dynamic: {},
          slots: [],
        }),
      'fx.params.get': () => ok({ values: { amplitude: 0.5 }, isKeyframe: false, derived: {} }),
      'fx.preset.list': () =>
        ok({ presets: [{ id: 'fxp_1', name: 'Tremor', effectType: 'shake', source: 'builtin' }] }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="properties" />
      </HostProvider>,
    );
    const at = (id: string) => document.querySelector(`[data-tt-id="${id}"]`);
    fireEvent.click(
      await waitFor(() => {
        const tab = at('properties.page.element');
        if (!tab) throw new Error('no Element tab');
        return tab;
      }),
    );
    await waitFor(() => {
      expect(at('properties.effect.amplitude')).not.toBeNull();
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 100));
    });
    act(() => {
      h.event('playback.started', { sceneId: 'sc_1', frame: 1 });
    });
    const reads = () => h.sent.filter((c) => c.command === 'fx.params.get').length;
    const before = reads();
    const rendered = await play(h, (f) => {
      frame = f;
    });
    expect(rendered.get('EffectFields') ?? 0).toBeGreaterThan(0);
    expect(reads()).toBe(before);
    // The kernel tells the frame it stops at, then that it stopped.
    act(() => {
      h.event('timeline.currentFrame.changed', { sceneId: 'sc_1', frame, source: 'playback' });
      h.event('playback.stopped', { sceneId: 'sc_1', frame });
    });
    await waitFor(() => {
      expect(h.sent.filter((c) => c.command === 'fx.params.get').at(-1)?.params).toMatchObject({ frame });
    });
    expect(reads()).toBeLessThanOrEqual(before + 2);
  });

  it("with a particle effect's page shown: its block's page waits for the stop, and nothing of it is read before", async () => {
    let frame = 1;
    const own = effectTypes.types
      .find((t) => t.type === 'natureParticles')
      ?.particleTypes?.find((t) => t.type === 'snow');
    if (!own) throw new Error('no facts of snow');
    const values = Object.fromEntries(
      Object.entries(own.paramsSchema.properties).map(([name, p]) => [name, 'default' in p ? p.default : 0]),
    );
    const h = createScriptedHost({
      'app.state.get': () => ok({ ...PROJECT_STATE, frame }),
      'playback.state.get': () => ok({ playing: false }),
      'cell.selection.get': () =>
        ok({
          elementIds: [],
          from: 0,
          to: 0,
          rowsSelected: 0,
          currentElementId: 'el_fx',
          currentFrame: frame,
        }),
      'element.get': () =>
        ok({
          id: 'el_fx',
          name: 'Snowfall',
          elementType: 'particleNature',
          start: 1,
          duration: 48,
          loops: 1,
          annotation: false,
          role: 'normal',
          deformable: false,
        }),
      'fx.types.get': () => ok(effectTypes.types.find((t) => t.type === 'natureParticles')),
      'fx.spriteSet.list': () => ok({ spriteSets: [] }),
      'fx.preset.list': () => ok({ presets: [] }),
      'fx.params.get': () => ok({ values: {}, isKeyframe: false, derived: { liveCount: 12 } }),
    });
    h.handlers['effect_page'] = () => ({
      effectId: 'el_fx',
      asked: frame,
      frame,
      inside: true,
      first: 1,
      last: 48,
      count: 1,
      previousBlock: null,
      nextBlock: null,
      block: {
        id: 'pb_1',
        index: 0,
        type: 'snow',
        variant: null,
        presetId: null,
        seed: 7,
        spriteSetId: null,
      },
      known: true,
      bounces: false,
      values: { ...values, firstFrame: 1, duration: 48, simulationStart: 1 },
      isKeyframe: false,
      animated: false,
      previousKey: null,
      nextKey: null,
      drawings: 0,
      liveCount: 12,
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="properties" />
      </HostProvider>,
    );
    const at = (id: string) => document.querySelector(`[data-tt-id="${id}"]`);
    fireEvent.click(
      await waitFor(() => {
        const tab = at('properties.page.element');
        if (!tab) throw new Error('no Element tab');
        return tab;
      }),
    );
    await waitFor(() => {
      expect(at('properties.effect.block.place')).not.toBeNull();
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 100));
    });
    act(() => {
      h.event('playback.started', { sceneId: 'sc_1', frame: 1 });
    });
    const reads = () => h.sent.filter((c) => c.command === 'effect_page').length;
    const before = reads();
    expect(before).toBeGreaterThan(0);
    const rendered = await play(h, (f) => {
      frame = f;
    });
    expect(rendered.get('ParticleBlockPage') ?? 0).toBe(0);
    expect(reads()).toBe(before);
    act(() => {
      h.event('timeline.currentFrame.changed', { sceneId: 'sc_1', frame, source: 'playback' });
      h.event('playback.stopped', { sceneId: 'sc_1', frame });
    });
    await waitFor(() => {
      expect(h.sent.filter((c) => c.command === 'effect_page').at(-1)?.params).toMatchObject({ frame });
    });
  });

  it('with the Effect preview panel shown: its picture follows every frame, its controls none', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok(PROJECT_STATE),
      'fx.preview.options.get': () =>
        ok({ size: 'quarter', followCurrentFrame: true, defaultRange: 'single' }),
      'fx.preview.status.get': () => ok({ rendering: false, cacheUsedMB: 0, usedPercent: 0, sizes: [] }),
    });
    const api = createHostApi(h);
    const asked: number[] = [];
    api.engine.previewPicture = ({ frame }) => {
      asked.push(frame);
      const b = new ArrayBuffer(40);
      const v = new DataView(b);
      v.setUint32(0, 0x54545058, false);
      for (const [o, n] of [
        [4, 1],
        [24, frame],
        [28, 480],
        [32, 270],
        [36, 2],
      ] as const)
        v.setUint32(o, n, true);
      return Promise.resolve(b);
    };
    render(
      <HostProvider api={api}>
        <App floatPanel="effectPreview" />
      </HostProvider>,
    );
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="effectPreview.caption"]')?.textContent).toContain(
        'frame 1 ',
      );
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 100));
    });
    const controls = () =>
      h.sent.filter((c) => /^fx\.preview\.(options|status)\.get$/.test(c.command)).length;
    const before = controls();
    const rendered = await play(h);
    expect(rendered.get('PreviewArea') ?? 0).toBeGreaterThan(0);
    expect(asked.at(-1)).toBe(31);
    expect(controls()).toBe(before);
  });
});

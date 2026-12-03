// Ruling F-45 item 7 (C6.1b round 1): the playback render rule (E-84 item 3) for the components C6.1b added. The Element
// page is shown with a node's transform fields, thirty playback frames arrive as the kernel sends them, then playback
// stops. The Animation tools palette renders at no played frame; the transform fields (and their function-editor
// buttons) render only as the Element page passes them the frame, each listed below with its reason; the hint is not
// read while playback runs and is read once after it stops.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { setRenderProbe } from '../state/renderProbe';
import { createScriptedHost, DEFAULT_LAYOUT, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';

afterEach(() => {
  setRenderProbe(null);
  cleanup();
});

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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 48 },
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

/** C6.1b's components that may render at a played frame, each with its reason. */
const FRAME_FOLLOWING: Readonly<Record<string, string>> = {
  TransformFields:
    'inside the Element page, which passes the current frame (the hint is the animation at this frame, F-5); it reads nothing while playback runs (F-45 item 7)',
  FunctionEditor: "each transform field's function-editor button, rendered with its field",
};

/** The main window's default layout with the Animation tools palette shown (it is not in the default layout) and the
 *  Properties panel in front of its dock. */
const LAYOUT = {
  ...DEFAULT_LAYOUT,
  docks: {
    ...DEFAULT_LAYOUT.docks,
    right: [
      { tabs: ['colour', 'properties', 'library'], current: 'properties', size: 330 },
      { tabs: ['history'], current: 'history' },
    ],
  },
  toolPalettes: [
    { id: 'drawingTools', visible: true, floating: false },
    { id: 'animationTools', visible: true, floating: false },
  ],
};

/** C6.1b's components a played frame must not render. */
const STILL = ['AnimationToolButtons'];

const node = {
  id: 'n',
  kind: 'drawing',
  static: {
    position: { x: 0, y: 0, z: 0 },
    rotation: 0,
    skew: 0,
    scale: { x: 1, y: 1 },
    rotationPivot: { x: 0, y: 0 },
    scalePivot: { x: 0, y: 0 },
  },
  options: { keepProportions: false, orientToPath: false },
  channels: [],
  loop: { loops: 1, loopType: null, positionLoop: null, cycleLength: null },
  parentId: null,
  childIds: [],
};

describe('playback over the Element page and the Animation tools (rulings E-84 item 3, F-45 item 7)', () => {
  it('renders only the frame-following components and reads the hint only once playback stops', async () => {
    const at = { frame: 1 };
    const h = createScriptedHost({
      'app.state.get': () => ok(STATE),
      'cell.selection.get': () =>
        ok({
          elementIds: [],
          from: 0,
          to: 0,
          rowsSelected: 0,
          currentElementId: 'el_bob',
          currentFrame: at.frame,
        }),
      'element.get': () =>
        ok({
          id: 'el_bob',
          name: 'Bob',
          elementType: 'drawing',
          start: 1,
          duration: 48,
          loops: 1,
          annotation: false,
          role: 'normal',
          deformable: false,
        }),
      'anim.key.list': () => ok({ keys: [] }),
      'anim.node.get': () => ok(node),
      'anim.evaluate': () =>
        ok({ frames: [{ frame: at.frame, nodes: [{ id: 'n', kind: 'drawing', animated: {} }] }] }),
      'anim.tool.get': () => ok({ tool: 'select' }),
      'prefs.get': () => ok({ values: {} }),
      'workspace.get': () => ok({ ...LAYOUT, fullScreen: LAYOUT }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App />
      </HostProvider>,
    );
    const tab = await waitFor(() => {
      const t = document.querySelector('[data-tt-id="properties.page.element"]');
      if (!(t instanceof HTMLElement)) throw new Error('no Element tab');
      return t;
    });
    fireEvent.click(tab);
    await waitFor(() => {
      if (!document.querySelector('[data-tt-id="properties.element.rotation"]'))
        throw new Error('no fields yet');
    });
    // The palette is on screen, so its absence from the played frames below is a rule, not an absence.
    await waitFor(() => {
      expect(
        document.querySelector('[data-tt-id="animationTools.select"]')?.getAttribute('aria-pressed'),
      ).toBe('true');
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 400));
    });
    const hints = () => h.sent.filter((s) => s.command === 'anim.evaluate' && !s.dryRun).length;
    const before = hints();
    const rendered = new Map<string, number>();
    setRenderProbe((name) => {
      rendered.set(name, (rendered.get(name) ?? 0) + 1);
    });
    await act(async () => {
      h.event('playback.started', { sceneId: 'sc_1', frame: 1, mode: 'scene' });
      await new Promise((r) => setTimeout(r, 5));
    });
    for (let f = 2; f <= 31; f++) {
      at.frame = f;
      await act(async () => {
        h.event('app.state.changed', { changed: ['frame'], state: { ...STATE, frame: f } });
        h.event('shell.playbackFrame', { sceneId: 'sc_1', frame: f, playing: true });
        h.event('timeline.currentFrame.changed', { sceneId: 'sc_1', frame: f, source: 'playback' });
        // A slow rate: the settle would pass between frames (F-45 item 7's case).
        await new Promise((r) => setTimeout(r, 30));
      });
    }
    await act(async () => {
      await new Promise((r) => setTimeout(r, 300));
    });
    expect(hints(), 'no hint read while playback runs').toBe(before);
    for (const name of STILL) expect(rendered.get(name) ?? 0, `${name} rendered at a played frame`).toBe(0);
    const ours = [...rendered.keys()].filter((n) => n in FRAME_FOLLOWING || STILL.includes(n));
    for (const name of ours) expect(name in FRAME_FOLLOWING, `${name} has no reason to render`).toBe(true);
    await act(async () => {
      h.event('playback.stopped', { sceneId: 'sc_1', frame: 31, reason: 'user' });
      await Promise.resolve();
    });
    // The stop's render and effect are flushed when the act above ends; the settle runs after it.
    await act(async () => {
      await new Promise((r) => setTimeout(r, 400));
    });
    expect(hints(), 'the hint is read once playback stops').toBe(before + 1);
    expect(h.sent.filter((s) => s.command === 'anim.evaluate').at(-1)?.params).toEqual({
      nodeIds: ['el_bob'],
      frames: [31],
      include: ['animated'],
    });
  });

  it('fields mounted while playback runs read the playback state first and no hint until it stops (F-53 item 2)', async () => {
    // C61B-R2S-02: the Element page opened during playback sent `anim.evaluate` at once and again once subscribed.
    const at = { frame: 5, playing: true };
    const h = createScriptedHost({
      'app.state.get': () => ok({ ...STATE, frame: at.frame }),
      'playback.state.get': () => ok({ playing: at.playing }),
      'cell.selection.get': () =>
        ok({
          elementIds: [],
          from: 0,
          to: 0,
          rowsSelected: 0,
          currentElementId: 'el_bob',
          currentFrame: at.frame,
        }),
      'element.get': () =>
        ok({
          id: 'el_bob',
          name: 'Bob',
          elementType: 'drawing',
          start: 1,
          duration: 48,
          loops: 1,
          annotation: false,
          role: 'normal',
          deformable: false,
        }),
      'anim.key.list': () => ok({ keys: [] }),
      'anim.node.get': () => ok(node),
      'anim.evaluate': () =>
        ok({ frames: [{ frame: at.frame, nodes: [{ id: 'n', kind: 'drawing', animated: {} }] }] }),
      'anim.tool.get': () => ok({ tool: 'select' }),
      'prefs.get': () => ok({ values: {} }),
      'workspace.get': () => ok({ ...LAYOUT, fullScreen: LAYOUT }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App />
      </HostProvider>,
    );
    // Playback is running before the fields exist.
    await act(async () => {
      h.event('playback.started', { sceneId: 'sc_1', frame: 5, mode: 'scene' });
      await new Promise((r) => setTimeout(r, 5));
    });
    const tab = await waitFor(() => {
      const t = document.querySelector('[data-tt-id="properties.page.element"]');
      if (!(t instanceof HTMLElement)) throw new Error('no Element tab');
      return t;
    });
    fireEvent.click(tab);
    await waitFor(() => {
      if (!document.querySelector('[data-tt-id="properties.element.rotation"]'))
        throw new Error('no fields yet');
    });
    for (let f = 6; f <= 12; f++) {
      at.frame = f;
      await act(async () => {
        h.event('timeline.currentFrame.changed', { sceneId: 'sc_1', frame: f, source: 'playback' });
        await new Promise((r) => setTimeout(r, 60));
      });
    }
    await act(async () => {
      await new Promise((r) => setTimeout(r, 400));
    });
    const hints = () => h.sent.filter((s) => s.command === 'anim.evaluate' && !s.dryRun).length;
    expect(
      h.sent.some((s) => s.command === 'playback.state.get'),
      'the fields read the playback state',
    ).toBe(true);
    expect(hints(), 'no hint read while playback runs, mounted during it').toBe(0);
    at.playing = false;
    await act(async () => {
      h.event('playback.stopped', { sceneId: 'sc_1', frame: 12, reason: 'user' });
      await Promise.resolve();
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 400));
    });
    expect(hints(), 'the hint is read once playback stops').toBe(1);
  });
});

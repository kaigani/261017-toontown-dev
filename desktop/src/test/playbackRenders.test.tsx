// Ruling E-84 item 3 (M5 C5.2b round 2): playback costs nothing outside the panels that show the frame (the C5.1b rule).
// The shell is mounted with a project open and the default arrangement (the Camera view, the Timeline with the
// Exposure Sheet behind it, the colour and Properties tabs, History), thirty playback frames arrive as the kernel sends
// them (`app.state.changed` with the frame alone, `shell.playbackFrame`, and `timeline.currentFrame.changed` ten times a
// second), and the components that rendered meanwhile are those of the allow-list below, each with its reason.
import { act, cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { setRenderProbe } from '../state/renderProbe';
import { createScriptedHost, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';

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
};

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
    const rendered = new Map<string, number>();
    setRenderProbe((name) => {
      rendered.set(name, (rendered.get(name) ?? 0) + 1);
    });
    for (let f = 2; f <= 31; f++) {
      await act(async () => {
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
    // And the frame-showing components did follow the frames (the probe saw the playback).
    expect(rendered.get('WindowTitle') ?? 0).toBeGreaterThan(0);
  });
});

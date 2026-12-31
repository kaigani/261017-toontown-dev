// C81B-R1S-02 (H-23): both of the editor's axes scroll, so a placement at frame 1000 and an in-point at 60 s can be
// reached at every zoom: the axes follow the selected placement and the current frame, and the wheel and the
// scrollbars move them. jsdom has no ResizeObserver: the canvases are 400 pixels wide.
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';

afterEach(cleanup);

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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 2000 },
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

const FAR = {
  placementId: 'pl_1',
  elementId: 'el_s',
  assetName: 'line1.wav',
  startFrame: 1000,
  stopFrame: 1008,
  naturalEndFrame: 1060,
  inPoint: 60,
  outPoint: 62.5,
  loops: 1,
  volume: 0,
  envelope: [],
  hasLipSync: false,
  missing: true,
};

function panel(selected: string | null, currentFrame: number): ScriptedHost {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_s', currentFrame: 1 }),
    'sound.editor.state.get': () =>
      ok({
        open: true,
        elementId: 'el_s',
        selectedPlacementId: selected,
        currentFrame,
        zoom: 50,
        scrubbing: false,
        loop: false,
        dirty: false,
      }),
    'sound.placement.list': () => ok({ placements: [FAR], streamed: false }),
    'element.get': () => ok({ id: 'el_s', name: 'Dialogue', elementType: 'sound' }),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="soundEditor" />
    </HostProvider>,
  );
  return h;
}

const el = (id: string): HTMLElement => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const scrollOf = (id: string) => Number(el(id).dataset['ttScroll']);
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

// Zoom 50: 16 pixels a frame, 160 a second; the tail 64 pixels and the margin 24.
/** The placement lies right of the view: its end (16,128) comes in a margin from the right edge. */
const FOLLOWED = 1008 * 16 - 400 + 24;

describe('the sound editor axes scroll (C81B-R1S-02)', () => {
  it('follows a selected placement at frame 1000 and its in-point at 60 s; a ruler click there reaches frame 1000', async () => {
    const h = panel('pl_1', 1);
    await waitFor(() => {
      expect(scrollOf('soundEditor.elementPanel')).toBe(FOLLOWED);
      // The kept segment 60-62.5 s is as wide as the view: its start a margin in.
      expect(scrollOf('soundEditor.sourcePanel')).toBe(60 * 160 - 24);
    });
    // The placement is under x = 999 * 16 - scroll + 8 on the ruler: a click there sets frame 1000.
    const canvas = el('soundEditor.elementPanel');
    const x = 999 * 16 - FOLLOWED + 8;
    fireEvent.pointerDown(canvas, { button: 0, clientX: x, clientY: 8, pointerId: 1 });
    fireEvent.pointerUp(canvas, { button: 0, clientX: x, clientY: 8, pointerId: 1 });
    await waitFor(() => {
      expect(sent(h, 'sound.editor.state.set')).toContainEqual({ currentFrame: 1000 });
    });
  });

  it('follows the current frame with nothing selected', async () => {
    panel(null, 700);
    // Frame 700 ends at 11,200: its end a margin in from the right edge (the content ends there too, with its tail).
    await waitFor(() => {
      expect(scrollOf('soundEditor.elementPanel')).toBe(700 * 16 - 400 + 24);
    });
  });

  it('a horizontal wheel turn, or Shift with the wheel, scrolls an axis; a plain turn does not', async () => {
    panel('pl_1', 1);
    await waitFor(() => {
      expect(scrollOf('soundEditor.elementPanel')).toBe(FOLLOWED);
    });
    const canvas = el('soundEditor.elementPanel');
    fireEvent.wheel(canvas, { deltaX: -100 });
    await waitFor(() => {
      expect(scrollOf('soundEditor.elementPanel')).toBe(FOLLOWED - 100);
    });
    fireEvent.wheel(canvas, { deltaY: -100 });
    fireEvent.wheel(canvas, { deltaY: -50, shiftKey: true });
    await waitFor(() => {
      expect(scrollOf('soundEditor.elementPanel')).toBe(FOLLOWED - 150);
    });
    const source = el('soundEditor.sourcePanel');
    fireEvent.wheel(source, { deltaX: -1000 });
    await waitFor(() => {
      expect(scrollOf('soundEditor.sourcePanel')).toBe(60 * 160 - 24 - 1000);
    });
  });

  it('the scrollbars move the axes to the start', async () => {
    panel('pl_1', 1);
    await waitFor(() => {
      expect(scrollOf('soundEditor.elementPanel')).toBe(FOLLOWED);
    });
    for (const [bar, canvas] of [
      ['soundEditor.elementScroll', 'soundEditor.elementPanel'],
      ['soundEditor.sourceScroll', 'soundEditor.sourcePanel'],
    ] as const) {
      const b = el(bar);
      b.scrollLeft = 0;
      fireEvent.scroll(b);
      await waitFor(() => {
        expect(scrollOf(canvas)).toBe(0);
      });
    }
  });
});

// Ruling F-82 item 3 (design note 10 §9a): on a slow machine the answers to the panels' per-frame reads take longer
// than a played frame. With a host whose answers are delayed past a frame and ten frames played in a row, each panel
// keeps at most one read of a kind in flight, and after playback stops it shows the stopped frame's facts after at
// most one more read.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';

afterEach(cleanup);

/** Longer than a frame at 24 fps (about 42 ms). */
const DELAY_MS = 60;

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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

/** A host whose per-frame reads answer after `DELAY_MS`, counting the reads of each command in flight. */
function slowHost() {
  let frame = 1;
  const inFlight = new Map<string, number>();
  const most = new Map<string, number>();
  const asked = new Map<string, number>();
  const slow =
    (command: string, answer: (params: Record<string, unknown>) => unknown) =>
    (params: Record<string, unknown>) => {
      const n = (inFlight.get(command) ?? 0) + 1;
      inFlight.set(command, n);
      most.set(command, Math.max(most.get(command) ?? 0, n));
      asked.set(command, (asked.get(command) ?? 0) + 1);
      // The answer is the state when the read was asked (as the kernel's).
      const value = answer(params);
      return new Promise((resolve) =>
        setTimeout(() => {
          inFlight.set(command, (inFlight.get(command) ?? 1) - 1);
          resolve(value);
        }, DELAY_MS),
      );
    };
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': slow('cell.selection.get', () =>
      ok({
        elementIds: [],
        from: 0,
        to: 0,
        rowsSelected: 0,
        currentElementId: 'el_bob',
        currentFrame: frame,
      }),
    ),
    'element.get': slow('element.get', () =>
      ok({ id: 'el_bob', name: 'Bob', elementType: 'drawing', start: 1, duration: 24, loops: 1 }),
    ),
    'xsheet.exposures.get': slow('xsheet.exposures.get', (p) => ok({ columns: [], from: p['from'] })),
    'element.drawing.list': slow('element.drawing.list', () => ok({ drawings: [] })),
    'ui.statusBar.get': slow('ui.statusBar.get', () => ok({ frame })),
  });
  return {
    h,
    most,
    asked: (c: string) => asked.get(c) ?? 0,
    lastSent: (c: string) => h.sent.filter((s) => s.command === c).at(-1)?.params,
    /** Plays frames 2 to 11 in a row (one notice per frame, faster than the answers), then stops at 11. */
    play: () => {
      act(() => {
        for (let f = 2; f <= 11; f++) {
          frame = f;
          h.event('timeline.currentFrame.changed', { frame: f, source: 'playback' });
          h.event('cell.selection.changed', {});
          h.event('app.state.changed', { changed: ['frame'], state: { ...STATE, frame: f } });
        }
        h.event('playback.stopped', { frame: 11 });
      });
    },
  };
}

async function mount(h: ScriptedHost, panel: string, page?: string) {
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel={panel} />
    </HostProvider>,
  );
  if (page) {
    const tab = await waitFor(() => {
      const t = document.querySelector(`[data-tt-id="properties.page.${page}"]`);
      if (!(t instanceof HTMLElement)) throw new Error(`no ${page} tab`);
      return t;
    });
    fireEvent.click(tab);
  }
}

/** Waits until every delayed read has answered (a read and the one more after it, with margin). */
async function quiet() {
  await act(async () => {
    await new Promise((r) => setTimeout(r, DELAY_MS * 4));
  });
}

describe('the per-frame reads are bounded (ruling F-82 item 3)', () => {
  it('the Cells panel: one read of each kind in flight; the stopped frame read after at most one more', async () => {
    const s = slowHost();
    await mount(s.h, 'cells');
    await quiet();
    const before = s.asked('cell.selection.get');
    s.play();
    await quiet();
    for (const c of ['cell.selection.get', 'element.get', 'xsheet.exposures.get', 'element.drawing.list'])
      expect(s.most.get(c) ?? 0, c).toBeLessThanOrEqual(1);
    // Ten frames played: the read in flight and one more, not ten.
    expect(s.asked('cell.selection.get') - before).toBeLessThanOrEqual(2);
    // The cell read last is the stopped frame's.
    expect(s.lastSent('xsheet.exposures.get')?.['from']).toBe(11);
  });

  it("the Element page: one read of the current element in flight; the stopped frame's after at most one more", async () => {
    const s = slowHost();
    await mount(s.h, 'properties', 'element');
    await quiet();
    const before = s.asked('cell.selection.get');
    s.play();
    await quiet();
    expect(s.most.get('cell.selection.get') ?? 0).toBeLessThanOrEqual(1);
    expect(s.asked('cell.selection.get') - before).toBeLessThanOrEqual(2);
    expect(s.asked('cell.selection.get') - before).toBeGreaterThanOrEqual(1);
  });

  it('the Exposure Sheet: one read of the selection in flight; after at most one more read', async () => {
    const s = slowHost();
    await mount(s.h, 'xsheet');
    await quiet();
    const before = s.asked('cell.selection.get');
    s.play();
    await quiet();
    expect(s.most.get('cell.selection.get') ?? 0).toBeLessThanOrEqual(1);
    expect(s.asked('cell.selection.get') - before).toBeLessThanOrEqual(2);
    expect(s.asked('cell.selection.get') - before).toBeGreaterThanOrEqual(1);
  });

  it("the store's status bar: one refresh in flight while frames play, one more after it", async () => {
    const s = slowHost();
    await mount(s.h, 'history');
    await quiet();
    const before = s.asked('ui.statusBar.get');
    act(() => {
      for (let f = 2; f <= 11; f++)
        s.h.event('app.state.changed', { changed: ['frame'], state: { ...STATE, frame: f } });
    });
    await quiet();
    expect(s.most.get('ui.statusBar.get') ?? 0).toBeLessThanOrEqual(1);
    expect(s.asked('ui.statusBar.get') - before).toBeLessThanOrEqual(2);
    expect(s.asked('ui.statusBar.get') - before).toBeGreaterThanOrEqual(1);
  });
});

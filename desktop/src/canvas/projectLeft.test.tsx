// A canvas that leaves its project for another (M7 C7.2b; rulings G-47 item 1 and G-49): mounted as the application a
// person starts mounts it, with no measuring switch. What was held or waited for was the old project's: nothing of it
// is sent, and nothing of it stays on the canvas.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { at, layOut, openIn, overlayOf, settle, type Seen } from '../test-support/canvasHarness';
import { createScriptedHost, ok } from '../test-support/scriptedHost';
import { canvasLaunch } from './launch';
import fixture from './testdata/scene/valid/drawing-1.1.json';

const seen = vi.hoisted((): Seen => ({ last: null, picture: null, scopes: 'none' }));

// No graphics device in jsdom: a back end that keeps what the last frame was asked to draw.
vi.mock('./backend', async (original) => ({
  ...(await original<typeof import('./backend')>()),
  startRenderer: (await import('../test-support/canvasHarness')).fakeStart(seen),
}));

beforeEach(() => {
  seen.last = null;
  layOut();
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const VIEW = 'drawingView';
const STATE = openIn(VIEW, 'drawing');
/** The Drawing view of project `opening` at `documentRev`, empty, with the window on it. */
async function view(opening: number, documentRev: number) {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'view.list': () => ok([{ viewId: VIEW, panelId: VIEW, type: 'drawing', active: true }]),
  });
  const show = (o: number, rev: number) => {
    h.scenes[VIEW] = {
      generation: h.generation,
      scene: { ...fixture.scene, opening: o, documentRev: rev, entries: [] },
    };
  };
  show(opening, documentRev);
  let commits = 0;
  let answer: unknown = ok({ commands: [] });
  const invoke = h.invoke.bind(h);
  h.invoke = (command, args) => {
    if (command !== 'gesture_commit') return invoke(command, args);
    commits++;
    return Promise.resolve(answer);
  };
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel={VIEW} />
    </HostProvider>,
  );
  const canvas = await waitFor(() => {
    const c = document.querySelector('canvas');
    if (!c) throw new Error('no canvas');
    return c;
  });
  await waitFor(() => {
    expect(seen.last).not.toBeNull();
  });
  await settle();
  let seq = 100;
  return {
    canvas,
    /** Another project: its notice, and from then on its answers. */
    open: (o: number, rev: number) => {
      show(o, rev);
      act(() => {
        h.emit('engine-event', { seq: ++seq, name: 'project.opened', payload: {} });
      });
    },
    /** Its answer alone, as a commit's trip or another change brings it. */
    change: (o: number, rev: number) => {
      show(o, rev);
      act(() => {
        h.emit('engine-event', { seq: ++seq, name: 'doc.changed', payload: {} });
      });
    },
    commits: () => commits,
    answers: (v: unknown) => {
      answer = v;
    },
  };
}

/** How much the last frame had to draw over the drawings: the pivot's mark, and what a gesture adds. */
const ink = () => overlayOf(seen)?.vertexCount ?? 0;

describe('a canvas leaves its project (G-49)', () => {
  it('has no measuring switch here', () => {
    expect(canvasLaunch().metrics).toBe(false);
  });

  for (const how of ['open', 'change'] as const) {
    it(`a stroke held while another project comes (${how}): nothing stays of it, and its release sends nothing`, async () => {
      const v = await view(1, 20);
      const empty = ink();
      fireEvent.pointerDown(v.canvas, at(40, 0, 1));
      fireEvent.pointerMove(v.canvas, at(80, -1, 1));
      fireEvent.pointerMove(v.canvas, at(120, -1, 1));
      await settle();
      expect(ink()).toBeGreaterThan(empty);
      v[how](2, 3);
      await settle();
      expect(ink()).toBe(empty);
      fireEvent.pointerMove(v.canvas, at(160, -1, 1));
      fireEvent.pointerUp(v.canvas, at(160, 0, 0));
      await settle();
      expect(v.commits()).toBe(0);
      expect(ink()).toBe(empty);
      // The next stroke is the new project's own.
      fireEvent.pointerDown(v.canvas, at(40, 0, 1));
      fireEvent.pointerMove(v.canvas, at(80, -1, 1));
      fireEvent.pointerUp(v.canvas, at(80, 0, 0));
      await waitFor(() => {
        expect(v.commits()).toBe(1);
      });
    });
  }

  it('a stroke committed at a high revision, then a project at a low one: the stroke leaves with its project', async () => {
    const v = await view(1, 20);
    const empty = ink();
    v.answers({
      ...(ok({ commands: [] }) as object),
      undo: { stepId: 'u1', label: 'Brush' },
      documentRev: 50,
    });
    fireEvent.pointerDown(v.canvas, at(40, 0, 1));
    fireEvent.pointerMove(v.canvas, at(80, -1, 1));
    fireEvent.pointerMove(v.canvas, at(120, -1, 1));
    await settle();
    expect(ink()).toBeGreaterThan(empty);
    fireEvent.pointerUp(v.canvas, at(120, 0, 0));
    await waitFor(() => {
      expect(v.commits()).toBe(1);
    });
    await settle();
    // The view has not drawn revision 50 yet, so the stroke is still held over it.
    expect(ink()).toBeGreaterThan(empty);
    v.open(2, 3);
    await settle();
    expect(ink()).toBe(empty);
  });
});

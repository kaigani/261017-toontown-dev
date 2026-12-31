// The held width of a line in a Camera view (M7 C7.2b; ruling G-52 item 1): the mounted view asks for the mapping of the
// current drawing again when the current element changes, also when nothing of the picture does, and the ink is as wide as
// that mapping makes the pen.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { at, layOut, openIn, overlayOf, settle, type Seen } from '../test-support/canvasHarness';
import { createScriptedHost, ok } from '../test-support/scriptedHost';
import fixture from './testdata/scene/valid/camera-1.11-first-stroke.json';

const seen = vi.hoisted((): Seen => ({ last: null, picture: null, scopes: 'none' }));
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

const VIEW = 'cameraView';
const PEN = 20;

/** How far the last frame's overlay reaches above and below the pointer's way, which is level: the ink's width. */
const widthShown = (): number => {
  const d = overlayOf(seen)?.float32 ?? new Float32Array();
  // The camera frame's lines lie outside the view.
  const ys = Array.from(d).filter((y, i) => i % 6 === 1 && y > 0 && y < 80);
  return ys.length === 0 ? 0 : Math.max(...ys) - Math.min(...ys);
};

describe('the held width of a line in a Camera view (G-52)', () => {
  it('follows the drawing that is current now, though the picture has not changed', async () => {
    let scale = 0.82;
    const h = createScriptedHost({
      'app.state.get': () => ok(openIn(VIEW, 'camera')),
      'view.list': () => ok([{ viewId: VIEW, panelId: VIEW, type: 'camera', active: true }]),
      'tool.active.get': () => ok({ toolId: 'brush' }),
      'tool.pen.list': () =>
        ok({
          pens: [{ penId: 'pen_1', type: 'brush', maxSize: PEN, minSize: PEN }],
          currentBrushPenId: 'pen_1',
          currentEraserPenId: null,
        }),
      'draw.viewMapping.get': () =>
        ok({ drawingToView: [scale, 0, 0, -scale, 200, 150], viewToDrawing: null }),
    });
    const staging = { ...fixture.scene.staging, bones: [] };
    h.scenes[VIEW] = {
      generation: h.generation,
      scene: { ...fixture.scene, staging, entries: [], draws: null },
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
    act(() => {
      h.event('tool.active.changed', { toolId: 'brush' });
    });
    await settle();
    const held = async () => {
      fireEvent.pointerDown(canvas, at(40, 0, 1));
      fireEvent.pointerMove(canvas, at(120, -1, 1));
      await settle();
      const width = widthShown();
      fireEvent.keyDown(window, { key: 'Escape' });
      await settle();
      return width;
    };
    expect(await held()).toBeCloseTo(PEN * 0.82, 0);
    // Another element is current: an empty drawing at another depth. The answer's picture is the one shown.
    expect(
      JSON.parse(document.querySelector('[data-tt-role="canvas"]')?.getAttribute('data-tt-value') ?? '{}'),
    ).toMatchObject({ viewType: 'camera', failures: [] });
    scale = 1;
    act(() => {
      h.event('app.context.changed', { elementId: 'el_2', frame: 1 });
    });
    await settle();
    expect(await held()).toBeCloseTo(PEN, 0);
  });
});

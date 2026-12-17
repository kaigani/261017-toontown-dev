// A canvas whose engine is replaced by another (M7 C7.2b; ruling G-51 item 3): the final renderer's picture that it showed
// for its effects was the old engine's. The new engine answers the same opening, revision and frame with other content, so
// the old picture is neither kept nor taken when it arrives late.
import { act, cleanup, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { layOut, openIn, settle, type Seen } from '../test-support/canvasHarness';
import { createScriptedHost, ok } from '../test-support/scriptedHost';
import type { EffectPicture } from './effectFallback';
import fixture from './testdata/scene/valid/camera-1.11-first-stroke.json';

const seen = vi.hoisted((): Seen => ({ last: null, picture: null, scopes: 'refused' }));
vi.mock('./backend', async (original) => ({
  ...(await original<typeof import('./backend')>()),
  startRenderer: (await import('../test-support/canvasHarness')).fakeStart(seen),
}));

beforeEach(() => {
  seen.last = seen.picture = null;
  layOut();
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const VIEW = 'cameraView';

/** A picture of one pixel that the engine `generation` made (TTPX, docs/canvas-format.md §24.6). */
function picture(generation: number, red: number): ArrayBuffer {
  const v = new DataView(new ArrayBuffer(44));
  v.setUint32(0, 0x54545058, false);
  v.setUint32(4, 1, true);
  v.setBigUint64(8, BigInt(generation), true);
  v.setBigUint64(16, BigInt(fixture.scene.documentRev), true);
  v.setUint32(24, 1, true);
  v.setUint32(28, 1, true);
  v.setUint32(32, 1, true);
  v.setUint8(40, red);
  v.setUint8(43, 255);
  return v.buffer;
}
/** The red of the picture the back end was last given; null without one. */
const shown = () => (seen.picture as EffectPicture | null)?.rgba[0] ?? null;

/** The Camera view, its effects shown by the final renderer. `asked` holds the pictures asked for and not answered. */
async function view() {
  const h = createScriptedHost({
    'app.state.get': () => ok(openIn(VIEW, 'camera')),
    'view.list': () => ok([{ viewId: VIEW, panelId: VIEW, type: 'camera', active: true }]),
  });
  const asked: ((v: ArrayBuffer) => void)[] = [];
  h.invokeBinary = (command) =>
    command === 'canvas_picture'
      ? new Promise((r) => asked.push(r))
      : Promise.reject(new Error(`no ${command} here`));
  const scene = (generation: number) => {
    h.scenes[VIEW] = { generation, scene: fixture.scene };
  };
  const heard = (generation: number) => {
    h.generation = generation;
    act(() => {
      h.emit('engine-event', { seq: 1, generation, name: 'doc.changed', payload: {} });
    });
  };
  scene(1);
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel={VIEW} />
    </HostProvider>,
  );
  await waitFor(() => {
    expect(seen.last).not.toBeNull();
  });
  heard(1);
  await settle();
  const answer = async (generation: number, red: number) => {
    await waitFor(() => {
      expect(asked.length).toBeGreaterThan(0);
    });
    asked.shift()?.(picture(generation, red));
    await settle();
  };
  return {
    asked,
    answer,
    /** The engine is replaced; the new one's scene has the key of the old one's. */
    replace: async () => {
      scene(2);
      heard(2);
      await settle();
    },
  };
}

describe('a canvas leaves its engine (G-51 item 3)', () => {
  it("the old engine's picture goes, and the new engine is asked for its own", async () => {
    const v = await view();
    while (shown() === null) await v.answer(1, 10);
    v.asked.length = 0;
    await v.replace();
    expect(shown()).toBeNull();
    await v.answer(2, 20);
    expect(shown()).toBe(20);
  });

  it("the old engine's picture that arrives late is not taken, and the new engine is asked at once", async () => {
    const v = await view();
    await waitFor(() => {
      expect(v.asked.length).toBeGreaterThan(0);
    });
    const old = v.asked.splice(0);
    await v.replace();
    expect(v.asked.length).toBeGreaterThan(0);
    for (const o of old) o(picture(1, 10));
    await settle();
    expect(shown()).toBeNull();
    await v.answer(2, 20);
    expect(shown()).toBe(20);
  });
});

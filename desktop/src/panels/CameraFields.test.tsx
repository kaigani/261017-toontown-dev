// The camera page (05 §12.3; design note 10 §5; M6 C6.2b step 4): the camera's resolution, offset, roll, FOV mode and
// FOV from `anim.camera.get`; each field commits one `anim.camera.set` naming the camera; the offset keeps the other two
// coordinates; the FOV keeps 05's range; Velocity… opens the function editor on the camera's velocity.
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { parseCamera } from './cameraModel';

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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
  frame: 5,
  mode: 'staging',
  startScreenVisible: false,
};

const BOB = {
  id: 'el_bob',
  name: 'Bob',
  elementType: 'drawing',
  start: 1,
  duration: 12,
  loops: 1,
  annotation: false,
  role: 'normal',
  deformable: false,
};
const CAM = { ...BOB, id: 'el_cam', name: 'Camera', elementType: 'camera' };
const CAMERA = {
  id: 'el_cam',
  position: { x: 0.5, y: -1, z: 16 },
  roll: 10,
  fovMode: 'static',
  fov: 41.1121,
  effectiveFov: 41.1121,
  resolution: { w: 1920, h: 1080 },
};

async function page(extra: Parameters<typeof createScriptedHost>[0] = {}): Promise<ScriptedHost> {
  const h = createScriptedHost({
    ...extra,
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_cam', currentFrame: 5 }),
    'element.get': () => ok(CAM),
    'anim.camera.get': () => ok(CAMERA),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="properties" />
    </HostProvider>,
  );
  const tab = await waitFor(() => {
    const t = document.querySelector('[data-tt-id="properties.page.element"]');
    if (!(t instanceof HTMLElement)) throw new Error('no Element tab');
    return t;
  });
  fireEvent.click(tab);
  return h;
}

const el = <T extends Element>(id: string, kind: new () => T): T => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof kind)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

describe('the camera page (05 §12.3)', () => {
  it("reads the camera's fields at the current frame", async () => {
    const h = await page();
    await waitFor(() => {
      expect(el('properties.camera.resolution', HTMLElement).textContent).toBe('1920 × 1080');
    });
    // A distance in the coordinate unit with its direction suffix (05 §1.2; F-99 item 6).
    expect(el('properties.camera.offsetX', HTMLInputElement).value).toBe('0.5 E');
    expect(el('properties.camera.roll', HTMLInputElement).value).toBe('10');
    expect(el('properties.camera.fovMode', HTMLSelectElement).value).toBe('static');
    expect(sent(h, 'anim.camera.get')).toContainEqual({ cameraId: 'el_cam', frame: 5 });
  });

  it('each field commits one anim.camera.set naming the camera; the offset keeps the other coordinates', async () => {
    const h = await page();
    const x = await waitFor(() => el('properties.camera.offsetX', HTMLInputElement));
    fireEvent.change(x, { target: { value: '2' } });
    fireEvent.keyDown(x, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.camera.set')).toContainEqual({
        cameraId: 'el_cam',
        position: { x: 2, y: -1, z: 16 },
      });
    });
    const roll = el('properties.camera.roll', HTMLInputElement);
    fireEvent.change(roll, { target: { value: '-15' } });
    fireEvent.keyDown(roll, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.camera.set')).toContainEqual({ cameraId: 'el_cam', roll: -15 });
    });
    fireEvent.change(el('properties.camera.fovMode', HTMLSelectElement), { target: { value: 'dynamic' } });
    await waitFor(() => {
      expect(sent(h, 'anim.camera.set')).toContainEqual({ cameraId: 'el_cam', fovMode: 'dynamic' });
    });
  });

  it('F-99 item 6: the offsets show and are typed in the coordinate unit (centimetres)', async () => {
    const h = await page({
      'prefs.get': () =>
        ok({ values: { 'staging.units.coordinate': 'centimetres', 'staging.units.showSuffix': false } }),
    });
    await waitFor(() => {
      expect(el('properties.camera.offsetX', HTMLInputElement).value).toBe('1.27');
    });
    expect(el('properties.camera.offsetZ', HTMLInputElement).value).toBe('40.64');
    const x = el('properties.camera.offsetX', HTMLInputElement);
    fireEvent.change(x, { target: { value: '2.54' } });
    fireEvent.keyDown(x, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.camera.set')).toContainEqual({
        cameraId: 'el_cam',
        position: { x: 1, y: -1, z: 16 },
      });
    });
  });

  it('Velocity… opens the function editor on the camera', async () => {
    const h = await page();
    const v = await waitFor(() => {
      const b = el('properties.camera.velocity', HTMLButtonElement);
      expect(b.disabled).toBe(false);
      return b;
    });
    fireEvent.click(v);
    await waitFor(() => {
      expect(sent(h, 'anim.functionEditor.open')).toEqual([{ nodeId: 'el_cam', channel: 'velocity' }]);
    });
  });

  it('the model refuses an answer without a member the page shows', () => {
    expect(parseCamera(CAMERA)?.fov).toBeCloseTo(41.1121);
    expect(parseCamera({ ...CAMERA, fovMode: 'other' })).toBeNull();
    expect(parseCamera({ ...CAMERA, position: { x: 0, y: 0 } })).toBeNull();
    expect(parseCamera({ ...CAMERA, resolution: undefined })?.resolution).toBeNull();
  });
});

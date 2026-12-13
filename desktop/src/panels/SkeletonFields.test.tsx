// The bone and skeleton pages (05 §13.5, §13.6; M6 C6.3b, design note 13 §5): one `anim.skeleton.get` read (the bone
// page by its bone); the bone page's fields are the rest values under Bone setup (`anim.bone.rest.set`) and the values
// at the current frame otherwise, editing keying them (`anim.bone.pose.set`); a chained bone has no position fields;
// the zone's fields and Clear go to `anim.bone.influence.set`; the skeleton page's toggles, quality and rest-pose
// buttons send `anim.skeleton.set` and `anim.skeleton.restPose.apply`.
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
  scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
  frame: 5,
  mode: 'staging',
  startScreenVisible: false,
};
const ELEMENT = { start: 1, duration: 24, loops: 1, annotation: false, role: 'normal', deformable: false };
const ELEMENTS: Record<string, unknown> = {
  el_rig: { ...ELEMENT, id: 'el_rig', name: 'Rig', elementType: 'skeleton' },
  el_arm: { ...ELEMENT, id: 'el_arm', name: 'Arm', elementType: 'bone' },
  el_hand: { ...ELEMENT, id: 'el_hand', name: 'Hand', elementType: 'bone' },
};
const SKELETON = {
  skeletonId: 'el_rig',
  boneGroupId: 'el_bones',
  skinGroupId: 'el_skin',
  skinIds: [],
  boneColour: null,
  showTrack: false,
  showRoot: true,
  showBones: true,
  showInfluence: false,
  vectorQuality: 'medium',
  deformationEnabled: true,
  bones: [
    {
      id: 'el_arm',
      name: 'Arm',
      parentBoneId: null,
      rest: { x: -1, y: 0, rotation: 0, length: 2 },
      current: { x: -1, y: 0.5, rotation: 30, length: 2.5 },
      influence: {
        type: 'elliptical',
        lengthRadius: 1.5,
        widthRadius: 0.5,
        region: [
          { x: 0, y: 0 },
          { x: 1, y: 0 },
          { x: 0, y: 1 },
        ],
      },
    },
    {
      id: 'el_hand',
      name: 'Hand',
      parentBoneId: 'el_arm',
      rest: { x: 2, y: 0, rotation: 10, length: 1 },
      current: { x: 2, y: 0, rotation: 45, length: 1 },
      influence: { type: 'infinite', lengthRadius: 0, widthRadius: 0, region: null },
    },
  ],
};

async function page(current: string, tool = 'select'): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: current, currentFrame: 5 }),
    'element.get': (p) => ok(ELEMENTS[(p as { elementId: string }).elementId]),
    'anim.skeleton.get': () => ok(SKELETON),
    'anim.tool.get': () => ok({ tool }),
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
const type = (id: string, value: string) => {
  const f = el(id, HTMLInputElement);
  fireEvent.change(f, { target: { value } });
  fireEvent.keyDown(f, { key: 'Enter' });
};

describe('the bone page (05 §13.5)', () => {
  it('shows the values at the current frame and keys an edit with anim.bone.pose.set', async () => {
    const h = await page('el_arm');
    await waitFor(() => {
      expect(el('properties.bone.mode', HTMLElement).textContent).toBe('At frame 5');
    });
    expect(sent(h, 'anim.skeleton.get')).toContainEqual({ skeletonId: 'el_arm', frame: 5 });
    expect(el('properties.bone.rotation', HTMLInputElement).value).toBe('30');
    expect(el('properties.bone.y', HTMLInputElement).value).toBe('0.5 N');
    type('properties.bone.rotation', '60');
    await waitFor(() => {
      expect(sent(h, 'anim.bone.pose.set')).toContainEqual({
        frame: 5,
        bones: [{ boneId: 'el_arm', rotation: 60 }],
      });
    });
    type('properties.bone.length', '3');
    await waitFor(() => {
      expect(sent(h, 'anim.bone.pose.set')).toContainEqual({
        frame: 5,
        bones: [{ boneId: 'el_arm', length: 3 }],
      });
    });
  });

  it('under Bone setup shows and sets the rest values (anim.bone.rest.set)', async () => {
    const h = await page('el_arm', 'boneSetup');
    await waitFor(() => {
      expect(el('properties.bone.mode', HTMLElement).textContent).toBe('Rest values (Bone setup)');
    });
    await waitFor(() => {
      expect(el('properties.bone.rotation', HTMLInputElement).value).toBe('0');
    });
    type('properties.bone.rotation', '15');
    await waitFor(() => {
      expect(sent(h, 'anim.bone.rest.set')).toContainEqual({ boneId: 'el_arm', rotation: 15 });
    });
  });

  it('a chained bone has no position fields', async () => {
    await page('el_hand');
    await waitFor(() => {
      expect(el('properties.bone.rotation', HTMLInputElement).value).toBe('45');
    });
    expect(document.querySelector('[data-tt-id="properties.bone.x"]')).toBeNull();
    expect(document.querySelector('[data-tt-id="properties.bone.y"]')).toBeNull();
  });

  it("the zone's fields and Clear go to anim.bone.influence.set", async () => {
    const h = await page('el_arm');
    await waitFor(() => {
      expect(el('properties.bone.region', HTMLElement).textContent).toBe('3 vertices');
    });
    fireEvent.change(el('properties.bone.influenceType', HTMLSelectElement), {
      target: { value: 'infinite' },
    });
    await waitFor(() => {
      expect(sent(h, 'anim.bone.influence.set')).toContainEqual({ boneId: 'el_arm', type: 'infinite' });
    });
    type('properties.bone.widthRadius', '0.75');
    await waitFor(() => {
      expect(sent(h, 'anim.bone.influence.set')).toContainEqual({ boneId: 'el_arm', widthRadius: 0.75 });
    });
    fireEvent.click(el('properties.bone.regionClear', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'anim.bone.influence.set')).toContainEqual({ boneId: 'el_arm', regionPath: [] });
    });
  });

  // A bone's rotation channel is `rotation` (the kernel's listed channels: bone.x, bone.y, rotation, bone.length);
  // `bone.rotation` was refused by the precheck, so the button stayed disabled (found by its D-39 row, C6.3b).
  it('Function editor… opens the bone’s rotation channel and shows the editor', async () => {
    const h = await page('el_arm');
    const button = await waitFor(() => {
      const b = el('properties.bone.functionEditor', HTMLButtonElement);
      expect(b.disabled).toBe(false);
      return b;
    });
    fireEvent.click(button);
    await waitFor(() => {
      expect(sent(h, 'anim.functionEditor.open')).toContainEqual({ nodeId: 'el_arm', channel: 'rotation' });
    });
    await waitFor(() => {
      expect(sent(h, 'window.panel.set')).toContainEqual({ panelId: 'functionEditor', visible: true });
    });
  });
});

describe('the skeleton page (05 §13.6)', () => {
  it("carries the peg's fields, then the skeleton's own", async () => {
    const h = await page('el_rig');
    await waitFor(() => {
      expect(el('properties.skeleton.showRoot', HTMLInputElement).checked).toBe(true);
    });
    expect(document.querySelector('[data-tt-id="properties.skeleton.loops"]')).not.toBeNull();
    fireEvent.click(el('properties.skeleton.showInfluence', HTMLInputElement));
    await waitFor(() => {
      expect(sent(h, 'anim.skeleton.set')).toContainEqual({ skeletonId: 'el_rig', showInfluence: true });
    });
    fireEvent.change(el('properties.skeleton.vectorQuality', HTMLSelectElement), {
      target: { value: 'high' },
    });
    await waitFor(() => {
      expect(sent(h, 'anim.skeleton.set')).toContainEqual({ skeletonId: 'el_rig', vectorQuality: 'high' });
    });
    fireEvent.click(el('properties.skeleton.restPoseFrame', HTMLButtonElement));
    fireEvent.click(el('properties.skeleton.restPoseAll', HTMLButtonElement));
    await waitFor(() => {
      expect(sent(h, 'anim.skeleton.restPose.apply')).toEqual([
        { skeletonId: 'el_rig', scope: 'frame', frame: 5 },
        { skeletonId: 'el_rig', scope: 'allKeyframes' },
      ]);
    });
  });

  it('sends the chosen bone colour, upper-case', async () => {
    const h = await page('el_rig');
    await waitFor(() => {
      expect(el('properties.skeleton.boneColour', HTMLInputElement).disabled).toBe(false);
    });
    fireEvent.change(el('properties.skeleton.boneColour', HTMLInputElement), {
      target: { value: '#12ab9f' },
    });
    await waitFor(() => {
      expect(sent(h, 'anim.skeleton.set')).toContainEqual({ skeletonId: 'el_rig', boneColour: '#12AB9F' });
    });
  });
});

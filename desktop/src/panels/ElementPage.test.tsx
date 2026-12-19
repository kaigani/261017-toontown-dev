// The Properties panel's Element page (04 §6.1, §6.3; ruling E-59): the fields M5 owns send their commands; the
// transform fields are live (M6) and Velocity… opens the function editor (C6.2b); the page follows the current element.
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
const PEG = { ...BOB, id: 'el_peg', name: 'Bob-P', elementType: 'peg', loops: 2 };

async function page(current: string, elements: Record<string, unknown>): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: current, currentFrame: 5 }),
    'element.get': (p) => ok(elements[String(p['elementId'])]),
    // The transform fields' read (M6 C6.1b): the kind's default static values.
    'anim.node.get': (p) =>
      ok({
        kind: (elements[String(p['nodeId'])] as { elementType?: string } | undefined)?.elementType,
        static: {},
        options: {},
      }),
    'anim.key.list': () =>
      ok({
        keys: [
          { frame: 1, channels: ['position'], constant: [] },
          { frame: 9, channels: ['position'], constant: [] },
        ],
      }),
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

describe('the Element page', () => {
  it("shows a drawing element's name, start and duration; Type and Deformable send element.properties.set", async () => {
    const h = await page('el_bob', { el_bob: BOB });
    await waitFor(() => {
      expect(el('properties.element.name', HTMLElement).textContent).toBe('Bob');
    });
    expect(el('properties.element.duration', HTMLElement).textContent).toBe('12');
    const type = el('properties.element.type', HTMLSelectElement);
    await waitFor(() => {
      expect(type.disabled).toBe(false);
    });
    fireEvent.change(type, { target: { value: 'foreground' } });
    fireEvent.click(el('properties.element.deformable', HTMLElement));
    await waitFor(() => {
      expect(sent(h, 'element.properties.set')).toEqual([
        { elementId: 'el_bob', role: 'foreground' },
        { elementId: 'el_bob', deformable: true },
      ]);
    });
  });

  it('the transform fields are live (M6 C6.1b, TransformFields.test.tsx); Velocity… opens the function editor on velocity (C6.2b)', async () => {
    const h = await page('el_bob', { el_bob: BOB });
    await waitFor(() => {
      for (const id of ['rotation', 'skew', 'offsetEW', 'scaleNS', 'orientToPath']) {
        expect(el(`properties.element.${id}`, HTMLInputElement).disabled).toBe(false);
      }
    });
    const velocity = await waitFor(() => {
      const b = el('properties.element.velocity', HTMLButtonElement);
      expect(b.disabled).toBe(false);
      return b;
    });
    fireEvent.click(velocity);
    await waitFor(() => {
      expect(sent(h, 'anim.functionEditor.open')).toEqual([{ nodeId: 'el_bob', channel: 'velocity' }]);
      expect(sent(h, 'window.panel.set')).toContainEqual({ panelId: 'functionEditor', visible: true });
    });
  });

  it("a peg's loops send anim.loop.set; Constant Z names the segment at the current frame", async () => {
    const h = await page('el_peg', { el_peg: PEG });
    // The kernel completes the toggle's next state (O-10): the segment is not constant, so `enabled: true`.
    h.available = (ref) =>
      ref.commandId === 'anim.path.lockDepth.set'
        ? { enabled: true, checked: false, params: { ...ref.params, enabled: true } }
        : { enabled: true };
    const constantZ = await waitFor(() => {
      const c = el('properties.peg.constantZ', HTMLInputElement);
      // The motion keys at frames 1 and 9: the segment at frame 5 starts at 1.
      expect(JSON.parse(c.dataset['ttParams'] ?? '{}')).toEqual({
        nodeId: 'el_peg',
        frame: 1,
        enabled: true,
      });
      expect(c.disabled).toBe(false);
      return c;
    });
    fireEvent.click(constantZ);
    const loops = el('properties.peg.loops', HTMLInputElement);
    fireEvent.change(loops, { target: { value: '4' } });
    fireEvent.keyDown(loops, { key: 'Enter' });
    await waitFor(() => {
      expect(sent(h, 'anim.loop.set')).toEqual([{ nodeId: 'el_peg', loops: 4 }]);
    });
    expect(sent(h, 'anim.path.lockDepth.set')).toEqual([{ nodeId: 'el_peg', frame: 1, enabled: true }]);
  });

  it("a sound element shows 07 §5's panel: Import, Edit Sound and Lip-sync, each as the kernel allows", async () => {
    const SOUND = { ...BOB, id: 'el_s', name: 'Dialogue', elementType: 'sound' };
    const h = await page('el_s', { el_s: SOUND });
    // Import and the Lip-sync panel arrive with later parts: the kernel refuses them.
    h.available = (ref) =>
      ref.commandId === 'sound.editor.open'
        ? { enabled: true }
        : { enabled: false, reason: `${ref.commandId} arrives with a later checkpoint` };
    const edit = await waitFor(() => {
      expect(el('properties.element.name', HTMLElement).textContent).toBe('Dialogue');
      const b = el('properties.sound.edit', HTMLButtonElement);
      expect(b.disabled).toBe(false);
      return b;
    });
    for (const [id, command, params] of [
      ['import', 'sound.import', { elementId: 'el_s' }],
      ['lipSync', 'lipsync.panel.open', { soundElementId: 'el_s' }],
    ] as const) {
      const b = el(`properties.sound.${id}`, HTMLButtonElement);
      expect(b.disabled).toBe(true);
      expect(b.title).toBe(`${command} arrives with a later checkpoint`);
      expect(b.dataset['ttCommand']).toBe(command);
      expect(JSON.parse(b.dataset['ttParams'] ?? '{}')).toEqual(params);
    }
    expect(document.querySelector('[data-tt-id="properties.sound.owner"]')).toBeNull();
    fireEvent.click(edit);
    await waitFor(() => {
      expect(sent(h, 'sound.editor.open')).toEqual([{ elementId: 'el_s' }]);
    });
  });
});

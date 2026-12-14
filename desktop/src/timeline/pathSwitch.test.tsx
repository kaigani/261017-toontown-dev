// The Timeline's per-row motion-path switch (05 §4 line 371; SI-229; design note 4 §3.9; M6 C6.1b): a transformable
// row carries it beside the visibility control; the kernel completes `visible` and marks it (O-10), so a click sends
// the next state and the mark follows the kernel's `anim.display.changed`, an agent's change included; a row without
// a transformation carries none. The row context's Show Motion Path sends the same reference.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { rowMenu } from './menus';

afterEach(cleanup);

const PROJECT = {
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

const row = (elementId: string, type: string) => ({
  elementId,
  name: elementId,
  type,
  depth: 0,
  parentId: null,
  collapsed: false,
  visibleInScene: true,
  hiddenByParent: false,
  locked: false,
  bar: null,
  keyframes: [],
  childKeyframeFrames: [],
});

async function timeline(shown: Set<string>): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok({ ...PROJECT }),
    'timeline.rows.list': () =>
      ok({
        sceneId: 'sc_1',
        sceneLength: 24,
        currentFrame: 1,
        playbackRange: { mode: 'auto', start: 1, end: 24 },
        rows: [row('el_bob', 'drawing'), row('el_peg', 'peg'), row('el_snd', 'sound')],
      }),
    'timeline.view.set': () => ok({ zoomLevel: 6, firstFrame: 1, lastFrame: 40 }),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_bob', currentFrame: 1 }),
    'prefs.get': () => ok({ values: {} }),
    'timeline.playbackRange.get': () => ok({ mode: 'auto', start: 1, end: 24 }),
    'xsheet.exposures.get': () => ok({ columns: [] }),
    'timeline.frameLabel.get': (p) =>
      ok({ labels: (Array.isArray(p['frames']) ? (p['frames'] as number[]) : []).map(String) }),
  });
  // The kernel's completion: one node's switch, shown when hidden and hidden when shown.
  h.available = (ref) => {
    if (ref.commandId !== 'anim.node.pathDisplay.set') return { enabled: true };
    const id = String((ref.params['nodeIds'] as string[])[0]);
    return { enabled: true, checked: shown.has(id), params: { ...ref.params, visible: !shown.has(id) } };
  };
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="timeline" />
    </HostProvider>,
  );
  await waitFor(() => {
    expect(document.querySelector('[data-tt-id="timeline.row.el_bob"]')).not.toBeNull();
  });
  return h;
}

const button = (id: string): HTMLButtonElement => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLButtonElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost) =>
  h.sent.filter((s) => s.command === 'anim.node.pathDisplay.set' && !s.dryRun).map((s) => s.params);

describe("the Timeline's motion-path switch", () => {
  it('transformable rows carry it, a sound row does not; a click sends the state the kernel completes', async () => {
    const shown = new Set<string>();
    const h = await timeline(shown);
    const bob = await waitFor(() => {
      const b = button('timeline.row.el_bob.path');
      expect(b.disabled).toBe(false);
      return b;
    });
    expect(button('timeline.row.el_peg.path')).toBeTruthy();
    expect(document.querySelector('[data-tt-id="timeline.row.el_snd.path"]')).toBeNull();
    expect(bob.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(bob);
    await waitFor(() => {
      expect(sent(h)).toEqual([{ nodeIds: ['el_bob'], visible: true }]);
    });
  });

  it("the mark follows the kernel's anim.display.changed (an agent's change), and the next click hides", async () => {
    const shown = new Set<string>();
    const h = await timeline(shown);
    await waitFor(() => {
      expect(button('timeline.row.el_bob.path').disabled).toBe(false);
    });
    shown.add('el_bob');
    act(() => {
      h.event('anim.display.changed', {
        option: 'pathDisplay',
        value: { nodeIds: ['el_bob'], visible: true },
      });
    });
    await waitFor(() => {
      expect(button('timeline.row.el_bob.path').getAttribute('aria-pressed')).toBe('true');
    });
    fireEvent.click(button('timeline.row.el_bob.path'));
    await waitFor(() => {
      expect(sent(h)).toEqual([{ nodeIds: ['el_bob'], visible: false }]);
    });
  });

  it("the row context's Show Motion Path is the same reference, a check item, on transformable rows only", () => {
    const items = (type: string) =>
      rowMenu(row('el_x', type), [row('el_x', type)], [])
        .groups.flatMap((g) => g.items)
        .filter((i) => i.id === 'timeline.row.pathDisplay');
    expect(items('drawing')).toEqual([
      {
        id: 'timeline.row.pathDisplay',
        label: 'Show Motion Path',
        command: 'anim.node.pathDisplay.set',
        params: { nodeIds: ['el_x'] },
        check: true,
      },
    ]);
    expect(items('sound')).toEqual([]);
  });
});

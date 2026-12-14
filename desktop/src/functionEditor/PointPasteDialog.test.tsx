// Paste Special with a motion point on the clipboard (05 §15; design note 10 §7): the dialog lists 05's properties, a
// keyframe's rotation and scale disabled when a control point was copied; OK sends edit.pasteSpecial with the options
// chosen (the kernel applies it to the selected motion point); Cancel sends nothing; another clipboard kind keeps the
// earlier path (no point dialog).
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';
import { copiedKeyframe, initialOptions, skippedLine, targetPivots } from './pointPaste';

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

const KEY_CLIP = {
  kind: 'motionPoint',
  itemCount: 1,
  items: [{ channel: 'position', elementId: 'el_p', point: { kind: 'key' }, values: { rotation: 30 } }],
};
const CONTROL_CLIP = {
  kind: 'motionPoint',
  itemCount: 1,
  items: [{ channel: 'position', elementId: 'el_p', point: {} }],
};

async function app(clip: unknown): Promise<ScriptedHost> {
  const h = createScriptedHost({ 'app.state.get': () => ok(STATE), 'edit.clipboard.get': () => ok(clip) });
  render(
    <HostProvider api={createHostApi(h)}>
      <App />
    </HostProvider>,
  );
  await screen.findByRole('toolbar', { name: 'Main toolbar' });
  return h;
}

const box = (id: string) => {
  const e = document.querySelector(`[data-tt-id="pointPaste.${id}"]`);
  if (!(e instanceof HTMLInputElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

describe('Paste Special with a motion point (05 §15)', () => {
  it('a copied keyframe: every property offered; OK sends edit.pasteSpecial with the options chosen', async () => {
    const h = await app(KEY_CLIP);
    act(() => {
      h.menu('edit.pasteSpecial', {});
    });
    await screen.findByRole('dialog', { name: 'Paste Motion Point Properties' });
    expect(box('angle').disabled).toBe(false);
    act(() => {
      fireEvent.click(box('tension'));
      fireEvent.click(box('scaleY'));
    });
    act(() => {
      fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    });
    await waitFor(() => {
      expect(sent(h, 'edit.pasteSpecial')).toEqual([
        { options: { ...initialOptions(true), tension: false, scaleY: false } },
      ]);
    });
  });

  it("a copied control point: a keyframe's properties disabled and not sent", async () => {
    const h = await app(CONTROL_CLIP);
    act(() => {
      h.menu('edit.pasteSpecial', {});
    });
    await screen.findByRole('dialog', { name: 'Paste Motion Point Properties' });
    for (const id of ['angle', 'rotationPivot', 'scaleX', 'scaleY', 'scalePivot']) {
      expect(box(id).disabled, id).toBe(true);
      expect(box(id).checked, id).toBe(false);
    }
    act(() => {
      fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    });
    await waitFor(() => {
      expect(sent(h, 'edit.pasteSpecial')).toEqual([{ options: initialOptions(false) }]);
    });
  });

  it('Cancel sends nothing; another clipboard kind opens no point dialog', async () => {
    const h = await app(KEY_CLIP);
    act(() => {
      h.menu('edit.pasteSpecial', {});
    });
    await screen.findByRole('dialog', { name: 'Paste Motion Point Properties' });
    act(() => {
      fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    });
    await waitFor(() => {
      expect(screen.queryByRole('dialog', { name: 'Paste Motion Point Properties' })).toBeNull();
    });
    expect(sent(h, 'edit.pasteSpecial')).toEqual([]);
    cleanup();
    const other = await app({ kind: 'elements', itemCount: 1 });
    act(() => {
      other.menu('edit.pasteSpecial', {});
    });
    await waitFor(() => {
      expect(sent(other, 'edit.pasteSpecial')).toEqual([{}]);
    });
    expect(screen.queryByRole('dialog', { name: 'Paste Motion Point Properties' })).toBeNull();
  });

  it('F-102 item 5: Edit › Paste Special Again (`useLast`) sends the last choices without a dialog', async () => {
    const menu = (await import('../ui-bindings/menu.json')).default as {
      menus: { id: string; items: { command?: string; label?: string; params?: unknown }[] }[];
    };
    const item = menu.menus
      .find((m) => m.id === 'edit')
      ?.items.find((i) => i.label === 'Paste Special Again');
    expect(item).toMatchObject({ command: 'edit.pasteSpecial', params: { useLast: true } });
    const h = await app(KEY_CLIP);
    act(() => {
      h.menu('edit.pasteSpecial', { useLast: true });
    });
    await waitFor(() => {
      expect(sent(h, 'edit.pasteSpecial')).toEqual([{ useLast: true }]);
    });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it("F-87: a pivot row no target takes is disabled; a paste's skipped targets are reported on the status line", async () => {
    const h = await app(KEY_CLIP);
    h.handlers['motion_points'] = () => ({
      points: [
        { id: 'ch_p/mp_1', nodeId: 'el_peg', pivotApplies: { rotation: false, scaling: true } },
        { id: 'ch_e/mp_2', nodeId: 'el_el', pivotApplies: { rotation: false, scaling: true } },
      ],
    });
    h.handlers['edit.pasteSpecial'] = () =>
      ok({
        applied: ['x', 'y', 'scalePivot'],
        skipped: [{ property: 'scalePivot', reason: 'pivotNotForScaling', pointIds: ['ch_e/mp_2'] }],
      });
    act(() => {
      h.menu('edit.pasteSpecial', {});
    });
    await screen.findByRole('dialog', { name: 'Paste Motion Point Properties' });
    expect(box('rotationPivot').disabled).toBe(true);
    expect(box('rotationPivot').checked).toBe(false);
    expect(box('rotationPivot').closest('label')?.getAttribute('title')).toMatch(/rotation pivot/);
    expect(box('scalePivot').disabled).toBe(false);
    act(() => {
      fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    });
    await waitFor(() => {
      expect(sent(h, 'edit.pasteSpecial')).toEqual([
        { options: initialOptions(true, { rotation: false, scaling: true }) },
      ]);
    });
    expect(
      await screen.findByText(
        /Paste Special skipped: Pivot \(where the target pivot applies to scaling\) on 1 point/,
      ),
    ).toBeTruthy();
  });

  it('the model: the targets pivots and the skipped line', () => {
    expect(targetPivots(null)).toEqual({ rotation: true, scaling: true });
    expect(
      targetPivots({
        points: [
          { pivotApplies: { rotation: true, scaling: false } },
          { pivotApplies: { rotation: false, scaling: false } },
        ],
      }),
    ).toEqual({ rotation: true, scaling: false });
    expect(skippedLine({ applied: ['x'], skipped: [] })).toBeNull();
    expect(
      skippedLine({ skipped: [{ property: 'angle', reason: 'targetControlPoint', pointIds: ['a', 'b'] }] }),
    ).toBe('Paste Special skipped: Angle on 2 points (the target is a control point)');
  });

  it('the model: a keyframe is told by its values', () => {
    expect(copiedKeyframe(KEY_CLIP)).toBe(true);
    expect(copiedKeyframe(CONTROL_CLIP)).toBe(false);
    expect(copiedKeyframe(null)).toBe(false);
  });
});

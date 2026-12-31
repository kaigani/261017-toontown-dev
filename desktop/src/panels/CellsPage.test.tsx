// The Cells panel (04 §6.2; ruling E-58): the cells' drawing by name, the slider (one substitution at the release,
// Escape cancels), the preview, disabled for a column that is not of cells.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import {
  createScriptedHost,
  fail,
  NO_PROJECT_STATE,
  ok,
  type ScriptedHost,
} from '../test-support/scriptedHost';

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
  frame: 2,
  mode: 'staging',
  startScreenVisible: false,
};
const BANK = [
  { id: 'dr_1', name: '1' },
  { id: 'dr_2', name: '2' },
  { id: 'dr_3', name: '3' },
];

async function mounted(type = 'drawing', refuse = false): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'cell.selection.get': () =>
      ok({
        elementIds: ['el_bob'],
        from: 2,
        to: 3,
        rowsSelected: 0,
        currentElementId: 'el_bob',
        currentFrame: 2,
      }),
    'element.get': () => ok({ id: 'el_bob', name: 'Bob', elementType: type }),
    'xsheet.exposures.get': () =>
      ok({
        sceneId: 'sc_1',
        rev: 1,
        sceneLength: 24,
        from: 2,
        to: 2,
        columns: [
          {
            elementId: 'el_bob',
            name: 'Bob',
            elementType: type,
            visible: true,
            exposures: [{ drawing: '1', drawingId: 'dr_1', from: 1, to: 6 }],
          },
        ],
      }),
    'element.drawing.list': () => ok({ drawings: BANK }),
    'cell.label.set': () =>
      refuse
        ? fail('cell.drawingNotFound', 'no drawing named Z in Bob')
        : ok({ drawingId: 'dr_2', name: '2', changed: [] }),
    thumbnails_read: (p) => {
      const items = (p['items'] ?? []) as { drawingId: string; size: number }[];
      return {
        ready: items.map((i) => ({ ...i, rev: 1, png: `png-${i.drawingId}` })),
        pending: [],
        missing: [],
        failed: [],
      };
    },
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="cells" />
    </HostProvider>,
  );
  await waitFor(() => {
    expect(document.querySelector('[data-tt-id="cells.drawing"]')).not.toBeNull();
  });
  return h;
}

const el = <T extends Element>(id: string, kind: new () => T): T => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof kind)) throw new Error(`no ${id}`);
  return e;
};
const labels = (h: ScriptedHost) => h.sent.filter((s) => s.command === 'cell.label.set').map((s) => s.params);

describe('the Cells panel', () => {
  it("shows the cells' element, frames, drawing and preview", async () => {
    await mounted();
    await waitFor(() => {
      expect(el('cells.drawing', HTMLInputElement).value).toBe('1');
    });
    expect(el('cells.element', HTMLElement).textContent).toBe('Bob');
    expect(el('cells.frames', HTMLElement).textContent).toBe('Frames 2–3');
    await waitFor(() => {
      expect(el('cells.preview', HTMLImageElement).src).toContain('png-dr_1');
    });
  });

  it("reads the picture again after a change, and shows none of the earlier project's in another (G-47 item 1)", async () => {
    const h = await mounted();
    await waitFor(() => {
      expect(el('cells.preview', HTMLImageElement).src).toContain('png-dr_1');
    });
    const answers = (png: string) => () => ({
      ready: [{ drawingId: 'dr_1', size: 96, rev: 1, png }],
      pending: [],
      missing: [],
      failed: [],
    });
    h.handlers['thumbnails_read'] = answers('changed');
    h.event('doc.changed', { rev: 9 });
    await waitFor(() => {
      expect(el('cells.preview', HTMLImageElement).src).toContain('changed');
    });
    // The other project: the same drawing id at the same revision. Its picture is not ready yet.
    h.handlers['thumbnails_read'] = () => ({
      ready: [],
      pending: [{ drawingId: 'dr_1', rev: 1, size: 96 }],
      missing: [],
      failed: [],
    });
    h.event('project.opened', {});
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="cells.preview"]')).toBeNull();
    });
  });

  it('a name typed and Enter substitutes it in the selected cells; an unknown name keeps the text with the refusal', async () => {
    const h = await mounted('drawing', true);
    await waitFor(() => {
      expect(el('cells.drawing', HTMLInputElement).value).toBe('1');
    });
    const field = el('cells.drawing', HTMLInputElement);
    fireEvent.change(field, { target: { value: 'Z' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => {
      expect(field.getAttribute('aria-invalid')).toBe('true');
    });
    expect(field.value).toBe('Z');
    expect(labels(h)).toEqual([{ elementIds: ['el_bob'], from: 2, to: 3, drawing: 'Z' }]);
  });

  it('the slider: the name and preview follow the drag; the release sends one substitution; Escape cancels', async () => {
    const h = await mounted();
    await waitFor(() => {
      expect(el('cells.slider', HTMLInputElement).disabled).toBe(false);
    });
    const slider = el('cells.slider', HTMLInputElement);
    fireEvent.pointerDown(slider);
    fireEvent.change(slider, { target: { value: '2' } });
    await waitFor(() => {
      expect(el('cells.drawing', HTMLInputElement).value).toBe('3');
    });
    fireEvent.change(slider, { target: { value: '1' } });
    expect(labels(h)).toEqual([]);
    fireEvent.pointerUp(slider);
    await waitFor(() => {
      expect(labels(h)).toEqual([{ elementIds: ['el_bob'], from: 2, to: 3, drawing: '2' }]);
    });
    // Escape during a drag: nothing sent.
    fireEvent.pointerDown(slider);
    fireEvent.change(slider, { target: { value: '2' } });
    fireEvent.keyDown(slider, { key: 'Escape' });
    fireEvent.pointerUp(slider);
    expect(labels(h)).toHaveLength(1);
  });

  it('a slider drag whose bank order changed meanwhile is refused and substitutes nothing (ruling E-82 item 4)', async () => {
    const h = await mounted();
    await waitFor(() => {
      expect(el('cells.slider', HTMLInputElement).disabled).toBe(false);
    });
    const slider = el('cells.slider', HTMLInputElement);
    fireEvent.pointerDown(slider);
    fireEvent.change(slider, { target: { value: '2' } });
    // An agent reorders the bank while the person drags.
    h.handlers['element.drawing.list'] = () => ok({ drawings: [BANK[2], BANK[0], BANK[1]] });
    fireEvent.pointerUp(slider);
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(labels(h)).toEqual([]);
  });

  it('a slider drag whose bank changed and that loses the capture says the refusal (ruling E-86 item 1)', async () => {
    const lines: string[] = [];
    const on = (e: Event) => {
      lines.push((e as CustomEvent<{ text?: string } | null>).detail?.text ?? '');
    };
    window.addEventListener('tt-status-line', on);
    try {
      const h = await mounted();
      await waitFor(() => {
        expect(el('cells.slider', HTMLInputElement).disabled).toBe(false);
      });
      fireEvent.pointerDown(el('cells.slider', HTMLInputElement));
      h.handlers['element.drawing.list'] = () => ok({ drawings: [BANK[2], BANK[0], BANK[1]] });
      h.event('element.drawing.changed', {});
      await waitFor(() => {
        expect(h.sent.filter((x) => x.command === 'element.drawing.list').length).toBeGreaterThan(1);
      });
      await act(async () => {
        await new Promise((r) => setTimeout(r, 30));
      });
      fireEvent.lostPointerCapture(el('cells.slider', HTMLInputElement));
      await waitFor(() => {
        expect(lines.some((l) => l.includes('changed meanwhile'))).toBe(true);
      });
      expect(labels(h)).toEqual([]);
    } finally {
      window.removeEventListener('tt-status-line', on);
    }
  });

  it('the release substitutes the drawing at the slider as it stands, even when no change event came (round 3)', async () => {
    const h = await mounted();
    await waitFor(() => {
      expect(el('cells.slider', HTMLInputElement).disabled).toBe(false);
    });
    const slider = el('cells.slider', HTMLInputElement);
    fireEvent.pointerDown(slider);
    // The slider moved under the pointer and React skipped its change event (the OS-form run's case).
    slider.value = '2';
    fireEvent.pointerUp(slider);
    await waitFor(() => {
      expect(labels(h)).toEqual([{ elementIds: ['el_bob'], from: 2, to: 3, drawing: '3' }]);
    });
  });

  it('is disabled when the cells are not of a drawing, image, media or annotation element', async () => {
    await mounted('sound');
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="cells.notCells"]')).not.toBeNull();
    });
    expect(el('cells.drawing', HTMLInputElement).disabled).toBe(true);
    expect(el('cells.slider', HTMLInputElement).disabled).toBe(true);
  });
});

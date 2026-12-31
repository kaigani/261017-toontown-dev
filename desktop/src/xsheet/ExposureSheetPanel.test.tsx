// The Exposure Sheet panel's reads (M5 C5.2b; reviews/M5-design-xsheet-view.md section 2): what it reads when it
// mounts, the cells read again after a change of cells, the view notice applied without a read, the hidden columns not
// drawn.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, fail, ok, type Handler, type ScriptedHost } from '../test-support/scriptedHost';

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

function sheet(columns: unknown[]) {
  return { sceneId: 'sc_1', rev: 3, sceneLength: 24, from: 1, to: 60, columns };
}

const BOB = {
  elementId: 'el_bob',
  name: 'Bob',
  elementType: 'drawing',
  visible: true,
  exposures: [{ drawing: '1', drawingId: 'dr_1', from: 1, to: 6 }],
};
const NOTES = {
  elementId: 'el_notes',
  name: 'Notes',
  elementType: 'annotation',
  visible: false,
  exposures: [],
};

async function mounted(columns: () => unknown[], extra: Record<string, Handler> = {}): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok({ ...PROJECT }),
    'xsheet.exposures.get': () => ok(sheet(columns())),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_bob', currentFrame: 1 }),
    ...extra,
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel="xsheet" />
    </HostProvider>,
  );
  await waitFor(() => {
    expect(document.querySelector('[data-tt-id="xsheet.grid"]')).not.toBeNull();
  });
  return h;
}

const grid = () => {
  const e = document.querySelector('[data-tt-id="xsheet.grid"]');
  if (!(e instanceof HTMLElement)) throw new Error('no grid');
  return e;
};
const reads = (h: ScriptedHost, command: string) => h.sent.filter((s) => s.command === command).length;

describe('the Exposure Sheet panel', () => {
  it('reads the cells, the view state and the selection, and draws only the columns the sheet shows', async () => {
    const h = await mounted(() => [BOB, NOTES]);
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob']));
    });
    expect(reads(h, 'xsheet.exposures.get')).toBeGreaterThan(0);
    expect(reads(h, 'xsheet_view_read')).toBeGreaterThan(0);
    expect(reads(h, 'cell.selection.get')).toBeGreaterThan(0);
  });

  it('reads neither the cells nor the selection while no project is open', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok({ ...PROJECT, project: null, scene: null, startScreenVisible: false }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="xsheet" />
      </HostProvider>,
    );
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.empty"]')).not.toBeNull();
    });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(reads(h, 'xsheet.exposures.get')).toBe(0);
    expect(reads(h, 'cell.selection.get')).toBe(0);
  });

  it('reads the cells again after a change of cells, and follows the view notice without a read', async () => {
    let columns: unknown[] = [BOB];
    const h = await mounted(() => columns);
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob']));
    });
    columns = [BOB, { ...BOB, elementId: 'el_ann', name: 'Ann' }];
    h.event('cell.exposures.changed', { elementId: 'el_ann', from: 1, to: 6, rev: 4 });
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob', 'Ann']));
    });
    const viewReads = reads(h, 'xsheet_view_read');
    h.event('shell.xsheetView', {
      thumbnails: true,
      exposureText: false,
      elementNames: false,
      notes: true,
      elementList: false,
      lightTable: false,
      toolbar: true,
      columnWidths: {},
    });
    await waitFor(() => {
      expect(grid().dataset['ttThumbnails']).toBe('true');
    });
    expect(reads(h, 'xsheet_view_read')).toBe(viewReads);
  });
});

const ANN = { ...BOB, elementId: 'el_ann', name: 'Ann' };
const gestures = (h: ScriptedHost) =>
  h.sent.filter((x) => x.command === 'timing_gesture').map((x) => x.params);
const sentOf = (h: ScriptedHost, command: string) => h.sent.filter((x) => x.command === command);

describe('the Exposure Sheet panel: gestures, keys and the in-cell editor', () => {
  it("sends a click to the interpreter on the sheet's grid and draws the selection from the release's answer", async () => {
    const h = await mounted(() => [BOB, ANN], {
      timing_gesture: (p) =>
        p['phase'] === 'press'
          ? {
              grabId: 7,
              target: { kind: 'sheetCell', column: 1, element: 'el_ann', frame: 2, selected: false },
            }
          : {
              plan: {
                commands: [
                  ['cell.select', { elementIds: ['el_ann'], from: 2, to: 2 }],
                  ['xsheet.currentCell.set', { elementId: 'el_ann', frame: 2 }],
                ],
              },
              envelopes: [
                { status: 'ok', result: { elementIds: ['el_ann'], from: 2, to: 2 }, documentRev: 3 },
                { status: 'ok', result: { elementId: 'el_ann', frame: 2 }, documentRev: 3 },
              ],
            },
    });
    const selectionReads = reads(h, 'cell.selection.get');
    fireEvent.pointerDown(grid(), { button: 0, buttons: 1, clientX: 90, clientY: 25, pointerId: 1 });
    fireEvent.pointerUp(grid(), { button: 0, clientX: 90, clientY: 25, pointerId: 1 });
    await waitFor(() => {
      expect(grid().dataset['ttCells']).toBe(JSON.stringify({ elementIds: ['el_ann'], from: 2, to: 2 }));
    });
    expect(grid().dataset['ttCurrent']).toBe(JSON.stringify({ elementId: 'el_ann', frame: 2 }));
    const [press, release] = gestures(h);
    expect(press).toMatchObject({
      phase: 'press',
      layout: { surface: 'xsheetGrid', scrollTop: 0, scrollLeft: 0, zoomLevel: 0, firstFrame: 1 },
      sample: { x: 90, y: 25 },
    });
    expect(release).toMatchObject({ phase: 'release', grabId: 7 });
    // The selection was drawn from the answer: no selection read was needed for it.
    expect(reads(h, 'cell.selection.get')).toBe(selectionReads);
  });

  it('a press on the headers names the header surface, unscrolled vertically', async () => {
    const h = await mounted(() => [BOB]);
    const headers = document.querySelector('[data-tt-id="xsheet.headers"]');
    if (!(headers instanceof HTMLElement)) throw new Error('no headers');
    fireEvent.pointerDown(headers, { button: 0, buttons: 1, clientX: 10, clientY: 5, pointerId: 1 });
    await waitFor(() => {
      expect(gestures(h)[0]).toMatchObject({
        phase: 'press',
        layout: { surface: 'xsheetHeaders', scrollTop: 0 },
      });
    });
  });

  it('a drag previews the rectangle it selects until the release', async () => {
    const h = await mounted(() => [BOB, ANN], {
      timing_gesture: (p) =>
        p['phase'] === 'press'
          ? {
              grabId: 3,
              target: { kind: 'sheetCell', column: 0, element: 'el_bob', frame: 1, selected: false },
            }
          : { cancelled: true, error: { code: 'timeline.targetChanged', message: 'changed' } },
    });
    fireEvent.pointerDown(grid(), { button: 0, buttons: 1, clientX: 10, clientY: 5, pointerId: 1 });
    await waitFor(() => {
      expect(gestures(h)).toHaveLength(1);
    });
    await act(async () => {
      await Promise.resolve();
    });
    fireEvent.pointerMove(grid(), { buttons: 1, clientX: 120, clientY: 70, pointerId: 1 });
    await waitFor(() => {
      expect(grid().dataset['ttPreview']).toBe('select');
    });
    // A cancelled release clears the preview at once.
    fireEvent.pointerUp(grid(), { button: 0, clientX: 120, clientY: 70, pointerId: 1 });
    await waitFor(() => {
      expect(grid().dataset['ttPreview']).toBe('');
    });
  });

  it('the arrows move the current cell: up and down a frame, left and right a shown column', async () => {
    const h = await mounted(() => [BOB, ANN]);
    await waitFor(() => {
      expect(grid().dataset['ttCurrent']).toBe(JSON.stringify({ elementId: 'el_bob', frame: 1 }));
    });
    const box = document.querySelector('[data-tt-id="xsheet"]');
    if (!(box instanceof HTMLElement)) throw new Error('no sheet');
    fireEvent.keyDown(box, { key: 'ArrowDown' });
    fireEvent.keyDown(box, { key: 'ArrowRight' });
    fireEvent.keyDown(box, { key: 'ArrowLeft' });
    fireEvent.keyDown(box, { key: 'ArrowUp' });
    await waitFor(() => {
      expect(sentOf(h, 'xsheet.currentCell.set')).toHaveLength(4);
    });
    expect(sentOf(h, 'xsheet.currentCell.set').map((x) => x.params)).toEqual([
      { elementId: 'el_bob', frame: 2 },
      { elementId: 'el_ann', frame: 1 },
      // The first column has no left neighbour; frame 1 has none above.
      { elementId: 'el_bob', frame: 1 },
      { elementId: 'el_bob', frame: 1 },
    ]);
  });

  it('typing opens the in-cell editor; Enter sends one cell.label.set with createMissing; a refusal keeps it open', async () => {
    let refuse = true;
    const h = await mounted(() => [BOB], {
      // The current cell is the selected cell (typing opens the editor only while cells are selected, E-82 item 9).
      'cell.selection.get': () =>
        ok({
          elementIds: ['el_bob'],
          from: 1,
          to: 1,
          rowsSelected: 0,
          currentElementId: 'el_bob',
          currentFrame: 1,
        }),
      'cell.label.set': () =>
        refuse
          ? fail('arg.invalid', 'the name has a forbidden character')
          : ok({ drawingId: 'dr_9', name: '9', changed: [] }),
    });
    await waitFor(() => {
      expect(grid().dataset['ttCurrent']).toBe(JSON.stringify({ elementId: 'el_bob', frame: 1 }));
    });
    const box = document.querySelector('[data-tt-id="xsheet"]');
    if (!(box instanceof HTMLElement)) throw new Error('no sheet');
    fireEvent.keyDown(box, { key: '9' });
    const editor = await waitFor(() => {
      const e = document.querySelector('[data-tt-id="xsheet.cellEditor"]');
      if (!(e instanceof HTMLInputElement)) throw new Error('no editor');
      return e;
    });
    expect(editor.value).toBe('9');
    fireEvent.keyDown(editor, { key: 'Enter' });
    await waitFor(() => {
      expect(editor.getAttribute('aria-invalid')).toBe('true');
    });
    expect(sentOf(h, 'cell.label.set').map((x) => x.params)).toEqual([
      { elementIds: ['el_bob'], from: 1, to: 1, drawing: '9', createMissing: true },
    ]);
    refuse = false;
    fireEvent.keyDown(editor, { key: 'Enter' });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.cellEditor"]')).toBeNull();
    });
    expect(sentOf(h, 'cell.label.set')).toHaveLength(2);
  });

  it('a double click opens the editor prefilled with the drawing; unchanged text or Escape sends nothing', async () => {
    const h = await mounted(() => [BOB]);
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob']));
    });
    fireEvent.doubleClick(grid(), { clientX: 10, clientY: 45 });
    const editor = await waitFor(() => {
      const e = document.querySelector('[data-tt-id="xsheet.cellEditor"]');
      if (!(e instanceof HTMLInputElement)) throw new Error('no editor');
      return e;
    });
    // Frame 3 of Bob's run of drawing 1 (frames 1 to 6).
    expect(editor.value).toBe('1');
    expect(JSON.parse(editor.dataset['ttParams'] ?? '{}')).toMatchObject({ from: 3, to: 3 });
    fireEvent.keyDown(editor, { key: 'Enter' });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.cellEditor"]')).toBeNull();
    });
    fireEvent.doubleClick(grid(), { clientX: 10, clientY: 45 });
    const again = await waitFor(() => {
      const e = document.querySelector('[data-tt-id="xsheet.cellEditor"]');
      if (!(e instanceof HTMLInputElement)) throw new Error('no editor');
      return e;
    });
    fireEvent.change(again, { target: { value: '2' } });
    fireEvent.keyDown(again, { key: 'Escape' });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.cellEditor"]')).toBeNull();
    });
    expect(sentOf(h, 'cell.label.set')).toHaveLength(0);
  });
});

describe('the Exposure Sheet toolbar', () => {
  const button = (id: string) => {
    const e = document.querySelector(`[data-tt-id="xsheet.${id}"]`);
    if (!(e instanceof HTMLButtonElement)) throw new Error(`no ${id}`);
    return e;
  };

  it('quick-adds the five cell-based types and toggles the display and panels to their next state', async () => {
    const h = await mounted(() => [BOB]);
    await waitFor(() => {
      expect(button('thumbnails').disabled).toBe(false);
    });
    for (const type of ['drawing', 'image', 'sound', 'media', 'annotation']) {
      fireEvent.click(button(`add.${type}`));
    }
    expect(button('thumbnails').getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(button('thumbnails'));
    fireEvent.click(button('lightTablePanel'));
    fireEvent.click(button('elementList'));
    await waitFor(() => {
      expect(sentOf(h, 'xsheet.panel.set')).toHaveLength(2);
    });
    expect(sentOf(h, 'element.create').map((x) => x.params['type'])).toEqual([
      'drawing',
      'image',
      'sound',
      'media',
      'annotation',
    ]);
    expect(sentOf(h, 'xsheet.display.set').map((x) => x.params)).toEqual([{ thumbnails: true }]);
    expect(sentOf(h, 'xsheet.panel.set').map((x) => x.params)).toEqual([
      { lightTable: true },
      { elementList: true },
    ]);
    // An agent's change arrives as the notice alone (E-6): the toggle shows it and sends the next state from it.
    h.event('shell.xsheetView', {
      thumbnails: true,
      exposureText: false,
      elementNames: false,
      notes: true,
      elementList: false,
      lightTable: false,
      toolbar: true,
      columnWidths: {},
    });
    await waitFor(() => {
      expect(button('thumbnails').getAttribute('aria-pressed')).toBe('true');
    });
    expect(JSON.parse(button('thumbnails').dataset['ttParams'] ?? '{}')).toEqual({ thumbnails: false });
  });

  it('a refused item stays disabled with its reason; the scene selector waits for its owner', async () => {
    const h = await mounted(() => [BOB]);
    h.available = (ref) =>
      ref.commandId === 'element.create' && ref.params['type'] === 'sound'
        ? { enabled: false, reason: 'sound elements arrive with M8' }
        : { enabled: true };
    h.event('app.state.changed', {});
    await waitFor(() => {
      expect(button('add.sound').disabled).toBe(true);
    });
    expect(button('add.sound').title).toContain('sound elements arrive with M8');
    const scene = document.querySelector('[data-tt-id="xsheet.scene"]');
    if (!(scene instanceof HTMLSelectElement)) throw new Error('no scene selector');
    expect(scene.disabled).toBe(true);
    expect(scene.title).toContain('M9 C9.2');
    expect(scene.value).toBe('Scene 1');
  });

  it('the toolbar hides when the view state says so', async () => {
    const h = await mounted(() => [BOB]);
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.toolbar"]')).not.toBeNull();
    });
    h.event('shell.xsheetView', {
      thumbnails: false,
      exposureText: false,
      elementNames: false,
      notes: true,
      elementList: false,
      lightTable: false,
      toolbar: false,
      columnWidths: {},
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.toolbar"]')).toBeNull();
    });
  });
});

/** A ResizeObserver that reports the sheet at 800 by 600 pixels (jsdom lays nothing out): the headers in view. */
class SizedObserver {
  constructor(private readonly cb: ResizeObserverCallback) {}
  observe = (): undefined => {
    const entry = { contentRect: { width: 848, height: 624 } } as unknown as ResizeObserverEntry;
    this.cb([entry], this);
    return undefined;
  };
  unobserve = (): undefined => undefined;
  disconnect = (): undefined => undefined;
}

describe('the Exposure Sheet column headers', () => {
  beforeEach(() => {
    vi.stubGlobal('ResizeObserver', SizedObserver);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });
  const header = (id: string, part = '') => {
    const e = document.querySelector(`[data-tt-id="xsheet.header.${id}${part}"]`);
    if (!(e instanceof HTMLElement)) throw new Error(`no header ${id}${part}`);
    return e;
  };

  it('renders a DOM header per column in view, with its name', async () => {
    await mounted(() => [BOB, ANN]);
    await waitFor(() => {
      expect(header('el_ann').dataset['ttLabel']).toBe('Ann');
    });
    expect(header('el_bob', '.label').textContent).toBe('Bob');
  });

  it('shows the colour marker, the type, the role and the note of each column in view (04 §12.2)', async () => {
    const h = await mounted(() => [BOB, ANN], {
      'element.get': (p) =>
        ok(
          p['elementId'] === 'el_bob'
            ? { effectiveMarkerColour: '#FF8800FF', note: 'redraw the hands', role: 'foreground' }
            : { effectiveMarkerColour: '#00AA00FF', note: '', role: 'normal' },
        ),
    });
    await waitFor(() => {
      expect(header('el_bob', '.note').dataset['ttValue']).toBe('redraw the hands');
    });
    expect(header('el_bob', '.marker').dataset['ttValue']).toBe('#FF8800FF');
    expect(header('el_bob', '.type').textContent).toBe('D');
    expect(header('el_bob', '.role').textContent).toBe('F');
    expect(document.querySelector('[data-tt-id="xsheet.header.el_ann.role"]')).toBeNull();
    expect(document.querySelector('[data-tt-id="xsheet.header.el_ann.note"]')).toBeNull();
    // An element changed: read again (a note set by an agent shows after the notice alone, E-6).
    const reads = h.sent.filter((x) => x.command === 'element.get').length;
    h.event('element.state.changed', { elementIds: ['el_ann'] });
    await waitFor(() => {
      expect(h.sent.filter((x) => x.command === 'element.get').length).toBeGreaterThan(reads);
    });
  });

  it('a double click renames in place: Enter sends element.rename; unchanged text sends nothing', async () => {
    const h = await mounted(() => [BOB]);
    await waitFor(() => {
      expect(header('el_bob')).toBeTruthy();
    });
    fireEvent.doubleClick(header('el_bob'));
    const input = header('el_bob', '.name');
    if (!(input instanceof HTMLInputElement)) throw new Error('no editor');
    expect(input.value).toBe('Bob');
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.header.el_bob.name"]')).toBeNull();
    });
    expect(sentOf(h, 'element.rename')).toHaveLength(0);
    fireEvent.doubleClick(header('el_bob'));
    const again = header('el_bob', '.name');
    fireEvent.change(again, { target: { value: 'Robert' } });
    fireEvent.keyDown(again, { key: 'Enter' });
    await waitFor(() => {
      expect(sentOf(h, 'element.rename').map((x) => x.params)).toEqual([
        { elementId: 'el_bob', name: 'Robert' },
      ]);
    });
  });

  it('a border drag previews the width in the header and the grid, then sends one xsheet.columnWidth.set, clamped', async () => {
    const h = await mounted(() => [BOB, ANN]);
    await waitFor(() => {
      expect(header('el_bob')).toBeTruthy();
    });
    const border = header('el_bob', '.border');
    fireEvent.pointerDown(border, { button: 0, buttons: 1, clientX: 80, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(border, { buttons: 1, clientX: 120, clientY: 10, pointerId: 1 });
    await waitFor(() => {
      expect(header('el_bob').style.width).toBe('120px');
    });
    // The next column moved with it.
    expect(header('el_ann').style.left).toBe('120px');
    // No interpreter press was made for the border.
    expect(gestures(h)).toHaveLength(0);
    expect(sentOf(h, 'xsheet.columnWidth.set')).toHaveLength(0);
    fireEvent.pointerUp(border, { button: 0, clientX: 2000, clientY: 10, pointerId: 1 });
    await waitFor(() => {
      expect(sentOf(h, 'xsheet.columnWidth.set').map((x) => x.params)).toEqual([
        { elementId: 'el_bob', width: 1000 },
      ]);
    });
    // The committed width holds until the notice carries it.
    expect(header('el_bob').style.width).toBe('1000px');
  });
});

describe('the Exposure Sheet context menus', () => {
  const item = async (menuId: string, id: string) =>
    waitFor(() => {
      const b = document.querySelector<HTMLElement>(`[data-tt-id="${menuId}.${id}"]`);
      if (!b || b.getAttribute('aria-disabled') === 'true') throw new Error(`${id} not enabled`);
      return b;
    });

  it("a drawing cell's context sends its command for the clicked cell", async () => {
    const h = await mounted(() => [BOB, ANN]);
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob', 'Ann']));
    });
    // Ann's column (x 80-159), frame 3 (y 40-59).
    fireEvent.contextMenu(grid(), { clientX: 100, clientY: 45 });
    fireEvent.click(await item('xsheet.cellMenu', 'xsheet.cell.insertBlank'));
    await waitFor(() => {
      expect(sentOf(h, 'cell.blank.add').map((x) => x.params)).toEqual([
        { elementIds: ['el_ann'], frame: 3 },
      ]);
    });
  });

  it('the menu key acts on the current cell as the kernel has it when pressed (E-48), not the last one read', async () => {
    let current = { currentElementId: 'el_bob', currentFrame: 1 };
    const h = await mounted(() => [BOB, ANN], {
      'cell.selection.get': () => ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, ...current }),
    });
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob', 'Ann']));
    });
    // An agent moves the current cell; no notice has reached the panel yet.
    current = { currentElementId: 'el_ann', currentFrame: 5 };
    fireEvent.contextMenu(grid(), { clientX: 0, clientY: 0 });
    // The menu renders at once from the panel's last read, then is corrected in place to the kernel's current cell; the
    // corrected item's availability is asked again, so the click waits for it to be enabled (a click on the item while
    // that answer was out sent nothing: lint (windows-latest), run 46587159372).
    const insert = await waitFor(() => {
      const b = document.querySelector<HTMLElement>('[data-tt-id="xsheet.cellMenu.xsheet.cell.insertBlank"]');
      if (!b?.dataset['ttParams']?.includes('el_ann')) throw new Error('not corrected yet');
      if (b.getAttribute('aria-disabled') === 'true') throw new Error('not enabled yet');
      return b;
    });
    fireEvent.click(insert);
    await waitFor(() => {
      expect(sentOf(h, 'cell.blank.add').map((x) => x.params)).toEqual([
        { elementIds: ['el_ann'], frame: 5 },
      ]);
    });
  });

  it('Set Exposure to N opens prefilled with the exposure’s length and sends it at OK', async () => {
    const h = await mounted(() => [BOB]);
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob']));
    });
    fireEvent.contextMenu(grid(), { clientX: 10, clientY: 25 });
    fireEvent.click(await item('xsheet.cellMenu', 'xsheet.cell.exposureN'));
    const field = await waitFor(() => {
      const f = document.querySelector('[data-tt-id="cellExposureN.value"]');
      if (!(f instanceof HTMLInputElement)) throw new Error('no field');
      return f;
    });
    // Bob's run of drawing 1 is frames 1 to 6.
    expect(field.value).toBe('6');
    const ok = document.querySelector<HTMLElement>('[data-tt-id="cellExposureN.submit"]');
    if (!ok) throw new Error('no OK');
    fireEvent.click(ok);
    await waitFor(() => {
      expect(sentOf(h, 'cell.exposure.set').map((x) => x.params)).toEqual([
        { elementIds: ['el_bob'], from: 2, to: 2, length: 6 },
      ]);
    });
  });

  it("a header's Rename opens the in-place editor; the empty area gives the grid's menu", async () => {
    const h = await mounted(() => [BOB]);
    const header = await waitFor(() => {
      const e = document.querySelector<HTMLElement>('[data-tt-id="xsheet.header.el_bob"]');
      if (!e) throw new Error('no header');
      return e;
    });
    fireEvent.contextMenu(header, { clientX: 10, clientY: 5 });
    fireEvent.click(await item('xsheet.headerMenu', 'xsheet.header.rename'));
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.header.el_bob.name"]')).not.toBeNull();
    });
    const nameEditor = document.querySelector('[data-tt-id="xsheet.header.el_bob.name"]');
    if (!nameEditor) throw new Error('no name editor');
    fireEvent.keyDown(nameEditor, { key: 'Escape' });
    // Right of the last column.
    fireEvent.contextMenu(grid(), { clientX: 400, clientY: 5 });
    fireEvent.click(await item('xsheet.gridMenu', 'xsheet.grid.thumbnails'));
    await waitFor(() => {
      expect(sentOf(h, 'xsheet.display.set').map((x) => x.params)).toEqual([{ thumbnails: true }]);
    });
  });

  it.each([
    ['a column header', 'xsheet.headerMenu', 'xsheet.header.add.dropShadow'],
    ['the empty area', 'xsheet.gridMenu', 'xsheet.grid.add.dropShadow'],
  ])('%s adds a Drop Shadow and its page comes forward (06 line 138; G-47)', async (_where, menu, id) => {
    const h = await mounted(() => [BOB]);
    h.handlers['element.create'] = () => ok({ elementIds: ['el_shadow'] });
    const header = await waitFor(() => {
      const e = document.querySelector<HTMLElement>('[data-tt-id="xsheet.header.el_bob"]');
      if (!e) throw new Error('no header');
      return e;
    });
    if (menu === 'xsheet.headerMenu') fireEvent.contextMenu(header, { clientX: 10, clientY: 5 });
    else fireEvent.contextMenu(grid(), { clientX: 400, clientY: 5 });
    fireEvent.click(await item(menu, id));
    await waitFor(() => {
      expect(sentOf(h, 'element.create').map((x) => x.params)).toEqual([{ type: 'dropShadow' }]);
      expect(sentOf(h, 'properties_page').map((x) => x.params)).toEqual([{ page: 'element' }]);
    });
  });
});

describe('the Exposure Sheet element list (04 §12.6)', () => {
  const view = (elementList: boolean) => ({
    thumbnails: false,
    exposureText: false,
    elementNames: false,
    notes: true,
    elementList,
    lightTable: false,
    toolbar: true,
    columnWidths: {},
  });
  const item = (id: string) => {
    const e = document.querySelector(`[data-tt-id="xsheet.elementList.${id}"]`);
    if (!(e instanceof HTMLElement)) throw new Error(`no item ${id}`);
    return e;
  };

  it('lists every cell-based element in sheet order, hidden ones with their state; selects; sets visibility; reorders', async () => {
    const h = await mounted(() => [BOB, NOTES, ANN], { xsheet_view_read: () => view(true) });
    await waitFor(() => {
      expect(item('el_ann')).toBeTruthy();
    });
    // The hidden column is listed, unchecked.
    const notesBox = document.querySelector('[data-tt-id="xsheet.elementList.el_notes.visible"]');
    if (!(notesBox instanceof HTMLInputElement)) throw new Error('no visibility box');
    expect(notesBox.checked).toBe(false);
    fireEvent.click(notesBox);
    fireEvent.pointerDown(item('el_bob'), { button: 0, buttons: 1, clientY: 10, pointerId: 1 });
    fireEvent.pointerUp(item('el_bob'), { button: 0, clientY: 10, pointerId: 1 });
    fireEvent.pointerDown(item('el_bob'), { button: 0, buttons: 1, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(item('el_bob'), { buttons: 1, clientY: 54, pointerId: 1 });
    fireEvent.pointerUp(item('el_bob'), { button: 0, clientY: 54, pointerId: 1 });
    await waitFor(() => {
      expect(sentOf(h, 'element.order.set').map((x) => x.params)).toEqual([
        { order: 'xsheet', elementIds: ['el_notes', 'el_ann', 'el_bob'] },
      ]);
    });
    expect(sentOf(h, 'element.visibility.set').map((x) => x.params)).toEqual([
      { elementIds: ['el_notes'], scope: 'xsheet', visible: true },
    ]);
    expect(sentOf(h, 'element.select').map((x) => x.params)).toEqual([{ elementIds: ['el_bob'] }]);
  });

  it('is not shown while the view state hides it', async () => {
    await mounted(() => [BOB], { xsheet_view_read: () => view(false) });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.grid"]')).not.toBeNull();
    });
    expect(document.querySelector('[data-tt-id="xsheet.elementListPanel"]')).toBeNull();
  });
});

describe('the Exposure Sheet thumbnails (04 §12.3; E-56)', () => {
  it('with the option on, asks the host for the drawings in view, shows the work left, reads again when more are ready', async () => {
    let pending = 1;
    const h = await mounted(() => [BOB], {
      xsheet_view_read: () => ({
        thumbnails: true,
        exposureText: false,
        elementNames: false,
        notes: true,
        elementList: false,
        lightTable: false,
        toolbar: true,
        columnWidths: {},
      }),
      thumbnails_read: () =>
        pending > 0
          ? { ready: [], pending: [{ drawingId: 'dr_1', rev: 1, size: 48 }], missing: [], failed: [] }
          : {
              ready: [{ drawingId: 'dr_1', rev: 1, size: 48, png: 'cG5n' }],
              pending: [],
              missing: [],
              failed: [],
            },
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.thumbnailsProgress"]')?.textContent).toBe(
        'Computing thumbnails: 1 left',
      );
    });
    const asked = h.sent.filter((x) => x.command === 'thumbnails_read');
    expect(asked[0]?.params).toEqual({ items: [{ drawingId: 'dr_1', size: 48 }] });
    pending = 0;
    h.event('shell.thumbnailsReady', { drawingId: 'dr_1', rev: 1, size: 48 });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.thumbnailsProgress"]')).toBeNull();
    });
  });
});

describe('the Exposure Sheet frame column (04 §11.4; E-6)', () => {
  it('reads its labels for the frames drawn, again when a preference changes (an agent’s change shows alone)', async () => {
    const h = await mounted(() => [BOB], {
      'timeline.frameLabel.get': (p) =>
        ok({ labels: ((p['frames'] ?? []) as number[]).map((f) => `0-${String(f).padStart(2, '0')}`) }),
    });
    await waitFor(() => {
      expect(sentOf(h, 'timeline.frameLabel.get').length).toBeGreaterThan(0);
    });
    const first = sentOf(h, 'timeline.frameLabel.get')[0]?.params['frames'] as number[];
    expect(first[0]).toBe(1);
    const n = sentOf(h, 'timeline.frameLabel.get').length;
    h.event('prefs.changed', { keys: ['interface.timeMeasurement'] });
    await waitFor(() => {
      expect(sentOf(h, 'timeline.frameLabel.get').length).toBe(n + 1);
    });
  });
});

// ----- M5 C5.2b round 1, ruling E-82 ------------------------------------------------------------------------------

const box = () => {
  const e = document.querySelector('[data-tt-id="xsheet"]');
  if (!(e instanceof HTMLElement)) throw new Error('no sheet');
  return e;
};
const editorNow = () => document.querySelector('[data-tt-id="xsheet.cellEditor"]');
const openEditor = async () =>
  waitFor(() => {
    const e = editorNow();
    if (!(e instanceof HTMLInputElement)) throw new Error('no editor');
    return e;
  });
const selection = (cells: { elementIds: string[]; from: number; to: number } | null, frame: number) => () =>
  ok({
    ...(cells ?? { elementIds: ['el_bob'], from: 0, to: 0 }),
    rowsSelected: cells ? 0 : 1,
    currentElementId: 'el_bob',
    currentFrame: frame,
  });

describe('the Exposure Sheet after round 1 (ruling E-82)', () => {
  it('item 1: a typed name changes the selected cells when the edited cell is in the selection, else that cell', async () => {
    let frame = 3;
    const h = await mounted(() => [BOB, ANN], {
      'cell.selection.get': () => selection({ elementIds: ['el_bob', 'el_ann'], from: 1, to: 5 }, frame)(),
      'cell.label.set': () => ok({ drawingId: 'dr_1', name: '1', changed: [] }),
    });
    await waitFor(() => {
      expect(grid().dataset['ttCurrent']).toBe(JSON.stringify({ elementId: 'el_bob', frame: 3 }));
    });
    fireEvent.keyDown(box(), { key: '7', code: 'Digit7' });
    const editor = await openEditor();
    expect(JSON.parse(editor.dataset['ttParams'] ?? '{}')).toMatchObject({
      elementIds: ['el_bob', 'el_ann'],
      from: 1,
      to: 5,
    });
    fireEvent.keyDown(editor, { key: 'Enter' });
    await waitFor(() => {
      expect(sentOf(h, 'cell.label.set')).toHaveLength(1);
    });
    expect(sentOf(h, 'cell.label.set')[0]?.params).toEqual({
      elementIds: ['el_bob', 'el_ann'],
      from: 1,
      to: 5,
      drawing: '7',
      createMissing: true,
    });
    // The current cell outside the selection: that cell alone.
    frame = 8;
    h.event('cell.selection.changed', {});
    await waitFor(() => {
      expect(grid().dataset['ttCurrent']).toBe(JSON.stringify({ elementId: 'el_bob', frame: 8 }));
    });
    fireEvent.keyDown(box(), { key: '7', code: 'Digit7' });
    fireEvent.keyDown(await openEditor(), { key: 'Enter' });
    await waitFor(() => {
      expect(sentOf(h, 'cell.label.set')).toHaveLength(2);
    });
    expect(sentOf(h, 'cell.label.set')[1]?.params).toMatchObject({ elementIds: ['el_bob'], from: 8, to: 8 });
  });

  it('item 8: an empty name refused (drawing.nameEmpty) keeps the editor open, marked invalid, with no message box', async () => {
    const h = await mounted(() => [BOB], {
      'cell.selection.get': selection({ elementIds: ['el_bob'], from: 1, to: 1 }, 1),
      'cell.label.set': () => fail('drawing.nameEmpty', 'name must not be empty'),
    });
    await waitFor(() => {
      expect(grid().dataset['ttCells']).not.toBe('');
    });
    fireEvent.doubleClick(grid(), { clientX: 10, clientY: 5 });
    const editor = await openEditor();
    fireEvent.change(editor, { target: { value: '' } });
    fireEvent.keyDown(editor, { key: 'Enter' });
    await waitFor(() => {
      expect(editor.getAttribute('aria-invalid')).toBe('true');
    });
    expect(sentOf(h, 'cell.label.set')).toHaveLength(1);
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
    expect(editorNow()).not.toBeNull();
  });

  it("item 9: after a header click, or with no cell selected, typing changes no cell; a bound key is the keymap's", async () => {
    const h = await mounted(() => [BOB], {
      'cell.selection.get': selection(null, 1),
      'keymap.list': () => ok([]),
    });
    await waitFor(() => {
      expect(grid().dataset['ttCurrent']).toBe(JSON.stringify({ elementId: 'el_bob', frame: 1 }));
    });
    fireEvent.keyDown(box(), { key: 'A', code: 'KeyA' });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(editorNow()).toBeNull();
    expect(sentOf(h, 'cell.label.set')).toHaveLength(0);
  });

  it('item 5: a refused Extend Exposure keeps the dialog open with its value and the refusal; no message box', async () => {
    let refuse = true;
    const h = await mounted(() => [BOB], {
      'cell.fill.apply': () =>
        refuse
          ? fail('cell.frameBeforeSelection', 'the target frame 1 is before the selection')
          : ok({ changed: [] }),
    });
    await waitFor(() => {
      expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob']));
    });
    // Bob, frame 2.
    fireEvent.contextMenu(grid(), { clientX: 10, clientY: 25 });
    const extend = await waitFor(() => {
      const b = document.querySelector<HTMLElement>('[data-tt-id="xsheet.cellMenu.xsheet.cell.extend"]');
      if (!b || b.getAttribute('aria-disabled') === 'true') throw new Error('Extend not enabled');
      return b;
    });
    fireEvent.click(extend);
    const ok_ = await waitFor(() => {
      const b = document.querySelector<HTMLElement>('[data-tt-id="cellExtend.submit"]');
      if (!b) throw new Error('no dialog');
      return b;
    });
    const field = document.querySelector<HTMLInputElement>('[data-tt-id="cellExtend.value"]');
    const typed = field?.value;
    fireEvent.click(ok_);
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="cellExtend.refusal"]')?.textContent).toContain(
        'before the selection',
      );
    });
    expect(document.querySelector('[data-tt-id="cellExtend"]')).not.toBeNull();
    expect(document.querySelector<HTMLInputElement>('[data-tt-id="cellExtend.value"]')?.value).toBe(typed);
    expect(document.querySelector('[role="alertdialog"]')).toBeNull();
    // Taken, the dialog closes (one command per OK).
    refuse = false;
    fireEvent.click(ok_);
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="cellExtend"]')).toBeNull();
    });
    expect(sentOf(h, 'cell.fill.apply')).toHaveLength(2);
  });

  // Ruling E-85 item 3: while a submission is out the dialog cannot be dismissed; the answer closes it or keeps it.
  for (const outcome of ['refused', 'taken'] as const) {
    it(`E-85 item 3: Escape while Extend Exposure's submission is out does nothing; ${outcome}, the dialog ${outcome === 'taken' ? 'closes' : 'stays with the reason'}`, async () => {
      let answer: (v: unknown) => void = () => undefined;
      const h = await mounted(() => [BOB], {
        'cell.fill.apply': () =>
          new Promise((resolve) => {
            answer = resolve;
          }),
      });
      await waitFor(() => {
        expect(grid().dataset['ttColumns']).toBe(JSON.stringify(['Bob']));
      });
      fireEvent.contextMenu(grid(), { clientX: 10, clientY: 25 });
      const extend = await waitFor(() => {
        const b = document.querySelector<HTMLElement>('[data-tt-id="xsheet.cellMenu.xsheet.cell.extend"]');
        if (!b || b.getAttribute('aria-disabled') === 'true') throw new Error('Extend not enabled');
        return b;
      });
      fireEvent.click(extend);
      const okButton = await waitFor(() => {
        const b = document.querySelector<HTMLElement>('[data-tt-id="cellExtend.submit"]');
        if (!b) throw new Error('no dialog');
        return b;
      });
      fireEvent.click(okButton);
      await waitFor(() => {
        expect(sentOf(h, 'cell.fill.apply')).toHaveLength(1);
      });
      const dialog = () => document.querySelector<HTMLElement>('[data-tt-id="cellExtend"]');
      await waitFor(() => {
        expect(dialog()?.getAttribute('aria-busy')).toBe('true');
      });
      // The dialog's modal rules are in force (the sheet behind it is inert), so the Escape below meets them.
      expect(grid().closest('[inert]')).not.toBeNull();
      // Escape and Cancel while the answer is out: the dialog stays.
      fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
      const cancel = document.querySelector<HTMLButtonElement>('[data-tt-id="cellExtend.cancel"]');
      expect(cancel?.disabled).toBe(true);
      if (cancel) fireEvent.click(cancel);
      expect(dialog()).not.toBeNull();
      await act(async () => {
        answer(
          outcome === 'taken'
            ? ok({ changed: [] })
            : fail('cell.frameBeforeSelection', 'before the selection'),
        );
        await Promise.resolve();
      });
      if (outcome === 'taken') {
        await waitFor(() => {
          expect(dialog()).toBeNull();
        });
      } else {
        await waitFor(() => {
          expect(document.querySelector('[data-tt-id="cellExtend.refusal"]')?.textContent).toContain(
            'before',
          );
        });
        expect(dialog()?.getAttribute('aria-busy')).toBe('false');
        // Now Escape cancels as usual.
        fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
        await waitFor(() => {
          expect(dialog()).toBeNull();
        });
      }
      expect(sentOf(h, 'cell.fill.apply')).toHaveLength(1);
    });
  }

  it('item 2: an image belongs to its drawing revision: a drawing queued at a new revision drops its old image', async () => {
    let answer: unknown = {
      ready: [{ drawingId: 'dr_1', rev: 1, size: 48, png: 'cG5n' }],
      pending: [],
      missing: [],
      failed: [],
    };
    const h = await mounted(() => [BOB], {
      xsheet_view_read: () => ({
        thumbnails: true,
        exposureText: false,
        elementNames: false,
        notes: true,
        elementList: false,
        lightTable: false,
        toolbar: true,
        columnWidths: {},
      }),
      thumbnails_read: () => answer,
    });
    await waitFor(() => {
      expect(h.sent.filter((x) => x.command === 'thumbnails_read').length).toBeGreaterThan(0);
    });
    const asked = h.sent.filter((x) => x.command === 'thumbnails_read').length;
    // The drawing is edited: a document change asks again, and the kernel queues the new revision.
    answer = { ready: [], pending: [{ drawingId: 'dr_1', rev: 2, size: 48 }], missing: [], failed: [] };
    h.event('doc.changed', { rev: 9 });
    await waitFor(() => {
      expect(h.sent.filter((x) => x.command === 'thumbnails_read').length).toBeGreaterThan(asked);
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.thumbnailsProgress"]')?.textContent).toBe(
        'Computing thumbnails: 1 left',
      );
    });
    // The old image is gone once the new revision is known (E-85 item 4).
    expect(grid().dataset['ttThumbs']).toBe('[]');
  });

  const thumbsView = () => ({
    thumbnails: true,
    exposureText: false,
    elementNames: false,
    notes: true,
    elementList: false,
    lightTable: false,
    toolbar: true,
    columnWidths: {},
  });
  const READY_1 = {
    ready: [{ drawingId: 'dr_1', rev: 1, size: 48, png: 'cG5n' }],
    pending: [],
    missing: [],
    failed: [],
  };

  for (const [what, after, kept] of [
    [
      'a refresh for a project since replaced (stale) drops an image not confirmed since the change',
      { ready: [], pending: [], missing: [], failed: [], stale: true },
      false,
    ],
    [
      'a drawing the document no longer has drops its image',
      { ready: [], pending: [], missing: ['dr_1'], failed: [] },
      false,
    ],
    [
      'an image confirmed at its revision stays while it is made again (04 line 830)',
      { ready: [], pending: [{ drawingId: 'dr_1', rev: 1, size: 48 }], missing: [], failed: [] },
      true,
    ],
  ] as const) {
    it(`E-85 item 4: ${what}`, async () => {
      let answer: unknown = READY_1;
      const h = await mounted(() => [BOB], { xsheet_view_read: thumbsView, thumbnails_read: () => answer });
      await waitFor(() => {
        expect(grid().dataset['ttThumbs']).toBe(JSON.stringify(['dr_1']));
      });
      const asked = h.sent.filter((x) => x.command === 'thumbnails_read').length;
      answer = after;
      h.event('doc.changed', { rev: 9 });
      await waitFor(() => {
        expect(h.sent.filter((x) => x.command === 'thumbnails_read').length).toBeGreaterThan(asked);
      });
      await act(async () => {
        await new Promise((r) => setTimeout(r, 30));
      });
      expect(grid().dataset['ttThumbs']).toBe(kept ? JSON.stringify(['dr_1']) : '[]');
    });
  }

  it('G-47 item 1: another project keeps no image of the one before, though its drawing has the same id and revision', async () => {
    let answer: unknown = READY_1;
    const h = await mounted(() => [BOB], { xsheet_view_read: thumbsView, thumbnails_read: () => answer });
    await waitFor(() => {
      expect(grid().dataset['ttThumbs']).toBe(JSON.stringify(['dr_1']));
    });
    // Its image is still being made: a change in one project keeps the old one meanwhile, another project does not.
    answer = { ready: [], pending: [{ drawingId: 'dr_1', rev: 1, size: 48 }], missing: [], failed: [] };
    h.event('project.opened', {});
    await waitFor(() => {
      expect(grid().dataset['ttThumbs']).toBe('[]');
    });
    answer = READY_1;
    h.event('shell.thumbnailsReady', { drawingId: 'dr_1', rev: 1, size: 48 });
    await waitFor(() => {
      expect(grid().dataset['ttThumbs']).toBe(JSON.stringify(['dr_1']));
    });
  });

  it('G-47 item 1: a preview held for a revision of the project before goes with it', async () => {
    const h = await mounted(() => [BOB, ANN], {
      timing_gesture: (p) =>
        p['phase'] === 'press'
          ? {
              grabId: 3,
              target: { kind: 'sheetCell', column: 0, element: 'el_bob', frame: 1, selected: false },
            }
          : {
              plan: { commands: [['cell.move', {}]] },
              envelopes: [{ status: 'ok', result: {}, documentRev: 90 }],
            },
    });
    fireEvent.pointerDown(grid(), { button: 0, buttons: 1, clientX: 10, clientY: 5, pointerId: 1 });
    await waitFor(() => {
      expect(gestures(h)).toHaveLength(1);
    });
    await act(async () => {
      await Promise.resolve();
    });
    fireEvent.pointerMove(grid(), { buttons: 1, clientX: 120, clientY: 70, pointerId: 1 });
    fireEvent.pointerUp(grid(), { button: 0, clientX: 120, clientY: 70, pointerId: 1 });
    await waitFor(() => {
      expect(gestures(h)).toHaveLength(2);
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 30));
    });
    expect(grid().dataset['ttPreview']).toBe('select'); // the sheet read is below revision 90
    h.event('project.opened', {});
    await waitFor(() => {
      expect(grid().dataset['ttPreview']).toBe('');
    });
  });

  it('item 4: an element-list drag whose order changed meanwhile is refused and sends nothing', async () => {
    let columns: unknown[] = [BOB, ANN];
    const h = await mounted(() => columns, {
      xsheet_view_read: () => ({
        thumbnails: false,
        exposureText: false,
        elementNames: false,
        notes: true,
        elementList: true,
        lightTable: false,
        toolbar: true,
        columnWidths: {},
      }),
    });
    const item = (id: string) => {
      const e = document.querySelector(`[data-tt-id="xsheet.elementList.${id}"]`);
      if (!(e instanceof HTMLElement)) throw new Error(`no item ${id}`);
      return e;
    };
    await waitFor(() => {
      expect(item('el_ann')).toBeTruthy();
    });
    fireEvent.pointerDown(item('el_bob'), { button: 0, buttons: 1, clientY: 10, pointerId: 1 });
    // An agent reorders while the person holds the item.
    columns = [ANN, BOB];
    fireEvent.pointerMove(item('el_bob'), { buttons: 1, clientY: 40, pointerId: 1 });
    fireEvent.pointerUp(item('el_bob'), { button: 0, clientY: 40, pointerId: 1 });
    await waitFor(() => {
      expect(h.sent.filter((x) => x.command === 'xsheet.exposures.get' && x.params['to'] === 1).length).toBe(
        1,
      );
    });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(sentOf(h, 'element.order.set')).toHaveLength(0);
  });

  it('E-86 item 1: an order changed under a held element-list drag loses the capture; the refusal is said', async () => {
    let columns: unknown[] = [BOB, ANN];
    const lines: string[] = [];
    const on = (e: Event) => {
      lines.push((e as CustomEvent<{ text?: string } | null>).detail?.text ?? '');
    };
    window.addEventListener('tt-status-line', on);
    try {
      const h = await mounted(() => columns, {
        xsheet_view_read: () => ({
          thumbnails: false,
          exposureText: false,
          elementNames: false,
          notes: true,
          elementList: true,
          lightTable: false,
          toolbar: true,
          columnWidths: {},
        }),
      });
      const item = (id: string) => {
        const e = document.querySelector(`[data-tt-id="xsheet.elementList.${id}"]`);
        if (!(e instanceof HTMLElement)) throw new Error(`no item ${id}`);
        return e;
      };
      await waitFor(() => {
        expect(item('el_ann')).toBeTruthy();
      });
      fireEvent.pointerDown(item('el_bob'), { button: 0, buttons: 1, clientY: 10, pointerId: 1 });
      // An agent reorders; the list reads again and its keyed items move, which loses the pointer capture.
      columns = [ANN, BOB];
      h.event('element.state.changed', { elementIds: ['el_ann'] });
      await waitFor(() => {
        const ids = [
          ...document.querySelectorAll('[data-tt-id^="xsheet.elementList.el_"][role="option"]'),
        ].map((e) => (e as HTMLElement).dataset['ttId']);
        expect(ids).toEqual(['xsheet.elementList.el_ann', 'xsheet.elementList.el_bob']);
      });
      fireEvent.lostPointerCapture(item('el_bob'), { pointerId: 1 });
      await waitFor(() => {
        expect(lines.some((l) => l.includes('changed meanwhile'))).toBe(true);
      });
      expect(sentOf(h, 'element.order.set')).toHaveLength(0);
    } finally {
      window.removeEventListener('tt-status-line', on);
    }
  });

  it('item 3: every sample after the press carries the scroll it was taken at', async () => {
    const h = await mounted(() => [BOB, ANN], {
      timing_gesture: (p) =>
        p['phase'] === 'press'
          ? {
              grabId: 4,
              target: { kind: 'sheetCell', column: 0, element: 'el_bob', frame: 1, selected: false },
            }
          : { cancelled: true, error: { code: 'timeline.targetChanged', message: 'changed' } },
    });
    fireEvent.pointerDown(grid(), { button: 0, buttons: 1, clientX: 10, clientY: 5, pointerId: 1 });
    fireEvent.pointerMove(grid(), { buttons: 1, clientX: 30, clientY: 40, pointerId: 1 });
    fireEvent.pointerUp(grid(), { button: 0, clientX: 30, clientY: 40, pointerId: 1 });
    await waitFor(() => {
      expect(gestures(h).some((g) => g['phase'] === 'release')).toBe(true);
    });
    const release = gestures(h).find((g) => g['phase'] === 'release');
    const samples = release?.['samples'] as Record<string, unknown>[];
    expect(samples[0]).not.toHaveProperty('scrollTop');
    for (const s of samples.slice(1)) {
      expect(typeof s['scrollTop']).toBe('number');
      expect(typeof s['scrollLeft']).toBe('number');
    }
  });
});

describe('the Exposure Sheet headers after round 1 (ruling E-82 item 9)', () => {
  beforeEach(() => {
    vi.stubGlobal('ResizeObserver', SizedObserver);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it('a double click on the header strip (which holds the pointer capture) renames the header under the pointer', async () => {
    await mounted(() => [BOB, ANN]);
    const strip = await waitFor(() => {
      const e = document.querySelector<HTMLElement>('[data-tt-id="xsheet.headers"]');
      if (!e?.querySelector('[data-tt-id="xsheet.header.el_ann"]')) throw new Error('no headers');
      return e;
    });
    // The event reaches the strip itself (as with a captured pointer): Ann's column is x 80 to 159.
    fireEvent.doubleClick(strip, { clientX: 100, clientY: 10 });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="xsheet.header.el_ann.name"]')).not.toBeNull();
    });
    expect(document.querySelector('[data-tt-id="xsheet.header.el_bob.name"]')).toBeNull();
  });
});

// M8 C8.1b (07 §7.1): a sound column's clips show their waveforms, the kernel's summary read once a clip; an edge the
// read window cuts is not a change of the clip (a scroll reads no waveform again); with Waveform Display saved off, none.
describe("the Exposure Sheet's sound waveforms", () => {
  const sound = (to: number) => ({
    elementId: 'el_snd',
    name: 'Dialogue',
    elementType: 'sound',
    visible: true,
    exposures: [],
    clips: [{ clipId: 'pl_1', file: 'line1.wav', from: 3, to, continues: 'after' }],
  });
  const waves = (h: ScriptedHost) =>
    h.sent.filter((s) => s.command === 'sound.waveform.get').map((s) => s.params);
  const wave = () =>
    ok({ fps: 24, startFrame: 3, endFrame: 90, frames: [{ frame: 3, min: -0.5, max: 0.5, rms: 0.2 }] });

  it('reads each clip once, and not again when only the window cuts it elsewhere', async () => {
    let to = 60;
    const h = await mounted(() => [BOB, sound(to)], { 'sound.waveform.get': wave });
    await waitFor(() => {
      expect(waves(h)).toEqual([{ placementId: 'pl_1' }]);
    });
    to = 80;
    act(() => {
      h.event('cell.exposures.changed', { elementId: 'el_bob', from: 1, to: 6, rev: 4 });
    });
    await waitFor(() => {
      expect(reads(h, 'xsheet.exposures.get')).toBeGreaterThan(1);
    });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(waves(h)).toHaveLength(1);
    act(() => {
      h.event('sound.element.changed', { elementId: 'el_snd', placementIds: ['pl_1'] });
    });
    await waitFor(() => {
      expect(waves(h)).toHaveLength(2);
    });
  });

  it('reads none while Waveform Display is saved off', async () => {
    const h = await mounted(() => [BOB, sound(60)], {
      'sound.settings.get': () =>
        ok({
          playback: true,
          scrubbing: false,
          waveforms: false,
          deviceAvailable: false,
          outputDevice: null,
        }),
      'sound.waveform.get': wave,
    });
    await waitFor(() => {
      expect(reads(h, 'sound.settings.get')).toBe(1);
    });
    await new Promise((resolve) => setTimeout(resolve, 30));
    const before = waves(h).length;
    act(() => {
      h.event('sound.element.changed', { elementId: 'el_snd', placementIds: ['pl_1'] });
    });
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(waves(h)).toHaveLength(before);
  });
});

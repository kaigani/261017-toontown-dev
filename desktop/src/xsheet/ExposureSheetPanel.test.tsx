// The Exposure Sheet panel's reads (M5 C5.2b; reviews/M5-design-xsheet-view.md section 2): what it reads when it
// mounts, the cells read again after a change of cells, the view notice applied without a read, the hidden columns not
// drawn.
import { cleanup, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, ok, type ScriptedHost } from '../test-support/scriptedHost';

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

async function mounted(columns: () => unknown[]): Promise<ScriptedHost> {
  const h = createScriptedHost({
    'app.state.get': () => ok({ ...PROJECT }),
    'xsheet.exposures.get': () => ok(sheet(columns())),
    'cell.selection.get': () =>
      ok({ elementIds: [], from: 0, to: 0, rowsSelected: 0, currentElementId: 'el_bob', currentFrame: 1 }),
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

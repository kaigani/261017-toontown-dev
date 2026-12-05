// C61C-R1-02 (ruling F-81 item 2; 01 line 876): every main toolbar button and every tool describes itself on the status
// bar while the pointer is over it, and the kernel's `ui.statusBar.get` gets the same text; leaving clears both. The test
// walks the rendered inventory (every described control), not a hand-picked list.
import { readFileSync } from 'node:fs';

import { act, cleanup, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, DEFAULT_LAYOUT, NO_PROJECT_STATE, ok } from '../test-support/scriptedHost';
import { describedControl, descriptionOf, toolWords } from './hoverDescription';

afterEach(cleanup);

// The inventory: the kernel's default main toolbar and every drawing tool of its gesture table (as the parity manifest
// reads them). Vitest runs from `desktop/`.
const repo = `${process.cwd().split('\\').join('/')}/../`;
const readJson = (path: string): unknown => JSON.parse(readFileSync(`${repo}${path}`, 'utf8')) as unknown;
const TOOLBAR = readJson('crates/executor/src/toolbar-default.json') as string[];
const GESTURES = readJson('crates/executor/src/gesture-table.json') as {
  rows: { view: string; tool: string }[];
};
const TOOLS = [
  ...new Set(GESTURES.rows.filter((r) => r.view === 'drawing' && r.tool !== '*').map((r) => r.tool)),
];

const OPEN = {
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
  frame: 1,
  mode: 'staging',
  startScreenVisible: false,
};

/** A recorded `report_shell` call's `description` (the record is the JSON text or the parsed value). */
function reported(r: unknown): unknown {
  const v = (typeof r === 'string' ? JSON.parse(r) : r) as { description?: unknown } | null;
  return v?.description;
}

function description(): string {
  return document.querySelector('[data-tt-id="status.description"]')?.textContent ?? '';
}

describe('the description of the toolbar button or tool under the pointer (01 line 876)', () => {
  it('every described control has one, shows it on hover, reports it, and clears it on leave', async () => {
    const h = createScriptedHost({
      'app.state.get': () => ok(OPEN),
      'workspace.get': () =>
        ok({ ...DEFAULT_LAYOUT, mainToolbar: { visible: true, items: TOOLBAR }, fullScreen: DEFAULT_LAYOUT }),
      'tool.list': () => ok({ tools: TOOLS.map((toolId) => ({ toolId })), activeToolId: 'brush' }),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App />
      </HostProvider>,
    );
    await screen.findByRole('toolbar', { name: 'Main toolbar' });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="drawingTools.closeGap"]')).not.toBeNull();
    });
    const controls = [...document.querySelectorAll<HTMLElement>('[data-tt-id]')].filter(
      (el) => describedControl(el) === el,
    );
    // The main toolbar's buttons and fields (separators and spaces aside), and every drawing tool.
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="mainToolbar.workspaceList"]')).not.toBeNull();
    });
    const ids = controls.map((e) => e.dataset['ttId'] ?? '');
    for (const tool of TOOLS) expect(ids, tool).toContain(`drawingTools.${tool}`);
    const items = TOOLBAR.filter((i) => !['separator', 'space', 'flexibleSpace'].includes(i));
    expect(ids.filter((i) => i.startsWith('mainToolbar.')).length).toBeGreaterThanOrEqual(items.length);
    const missing = controls.filter((el) => descriptionOf(el) === '').map((el) => el.dataset['ttId']);
    expect(missing).toEqual([]);
    for (const el of controls) {
      const want = descriptionOf(el);
      act(() => {
        el.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
      });
      await waitFor(() => {
        expect(description(), el.dataset['ttId']).toBe(want);
      });
      expect(h.reports.some((r) => reported(r) === want)).toBe(true);
    }
    act(() => {
      controls[0]?.dispatchEvent(
        new PointerEvent('pointerout', { bubbles: true, relatedTarget: document.body }),
      );
    });
    await waitFor(() => {
      expect(description()).toBe('');
    });
    // The last report that names a description cleared it (other sensors report in between).
    const described = h.reports.map(reported).filter((d) => d !== undefined);
    expect(described[described.length - 1]).toBe('');
  });

  it('a drawing tool is described in words', () => {
    expect(toolWords('closeGap')).toBe('Close gap');
    expect(toolWords('paintUnpainted')).toBe('Paint unpainted');
    expect(toolWords('brush')).toBe('Brush');
  });
});

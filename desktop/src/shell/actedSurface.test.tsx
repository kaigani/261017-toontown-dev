// Ruling F-108 item 2 (C62B-R3-02; 01 lines 584-585): the generic View commands with no view named go to the surface
// the person last acted in, not to the page's focused element. The tracker (presses, focus moves, the kernel's focused
// panel) and `makeActions`' routing (the function editor's plot, the Timeline's zoom, otherwise the active view).
import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { actedSurface, setActedSurface, surfaceOf, surfaceOfPanel, useActedSurface } from './actedSurface';
import { makeActions } from './makeActions';
import type { ShellServices } from '../state/context';
import type { MessagesApi } from './messagesApi';
import type { DialogsApi } from './dialogsApi';

afterEach(() => {
  cleanup();
  setActedSurface(null);
});

function Surfaces({ panel }: { panel: string | null }) {
  useActedSurface(panel);
  return (
    <div>
      <div className="function-editor">
        <canvas data-tt-id="plot" />
      </div>
      <div className="timeline-panel">
        <button type="button" data-tt-id="timeline-button" />
      </div>
      <div className="xsheet-panel">
        <div data-tt-id="sheet-cell" />
      </div>
      <div data-tt-role="canvas" data-tt-id="cameraView.canvas">
        <canvas data-tt-id="camera" />
      </div>
      <div data-tt-id="properties">
        <input data-tt-id="field" />
      </div>
    </div>
  );
}

const el = (id: string): HTMLElement => {
  const found = document.querySelector<HTMLElement>(`[data-tt-id="${id}"]`);
  if (!found) throw new Error(`no ${id}`);
  return found;
};

describe('the surface the person last acted in', () => {
  it('names the function editor, the Timeline, the Exposure Sheet and a canvas view, and nothing else', () => {
    render(<Surfaces panel={null} />);
    expect(surfaceOf(el('plot'))).toBe('functionEditor');
    expect(surfaceOf(el('timeline-button'))).toBe('timeline');
    expect(surfaceOf(el('sheet-cell'))).toBe('xsheet');
    expect(surfaceOf(el('camera'))).toBe('view');
    expect(surfaceOf(el('field'))).toBeNull();
    expect(surfaceOfPanel('cameraView')).toBe('view');
    expect(surfaceOfPanel('properties')).toBeNull();
  });

  it('follows presses in both orders; a press elsewhere leaves it as it was', () => {
    render(<Surfaces panel={null} />);
    fireEvent.pointerDown(el('plot'));
    expect(actedSurface()).toBe('functionEditor');
    // The review's step 10: the Camera view pressed after the plot, the focus still in the editor.
    el('plot').setAttribute('tabindex', '0');
    el('plot').focus();
    fireEvent.pointerDown(el('camera'));
    expect(actedSurface()).toBe('view');
    fireEvent.pointerDown(el('plot'));
    expect(actedSurface()).toBe('functionEditor');
    fireEvent.pointerDown(el('timeline-button'));
    expect(actedSurface()).toBe('timeline');
    fireEvent.pointerDown(el('field'));
    // A press in Properties changes nothing.
    expect(actedSurface()).toBe('timeline');
  });

  it('follows the focus moving into a surface, and the kernel focusing a panel', () => {
    const r = render(<Surfaces panel={null} />);
    el('timeline-button').focus();
    expect(actedSurface()).toBe('timeline');
    r.rerender(<Surfaces panel="functionEditor" />);
    expect(actedSurface()).toBe('functionEditor');
  });
});

/** `makeActions` over an engine that records what it is asked, answering the editor's view and the Timeline's zoom. */
function actions() {
  const calls: [string, Record<string, unknown>][] = [];
  const engine = {
    run: (command: string, params: Record<string, unknown>) => {
      calls.push([command, params]);
      const result =
        command === 'anim.functionEditor.get'
          ? { view: { zoomX: 1, zoomY: 1 } }
          : command === 'timeline.view.set'
            ? { zoomLevel: 3, firstFrame: 1, lastFrame: 40 }
            : {};
      return { token: 1, done: Promise.resolve({ status: 'ok', result, warnings: [] }) };
    },
  };
  const services = { engine } as unknown as ShellServices;
  const messages = { failure: () => Promise.resolve(), status: () => undefined } as unknown as MessagesApi;
  const a = makeActions(
    services,
    messages,
    {} as DialogsApi,
    () => undefined,
    () => undefined,
  );
  return { a, calls };
}

describe('the View commands follow the surface (01 lines 584-585)', () => {
  it('Zoom In goes to the function editor plot after it was pressed, and to the active view after a Camera press', async () => {
    const { a, calls } = actions();
    setActedSurface('functionEditor');
    await a.perform('view.zoom.set', { steps: 1 });
    expect(calls.some(([c, p]) => c === 'anim.functionEditor.view.set' && (p['zoomX'] as number) > 1)).toBe(
      true,
    );
    expect(calls.some(([c]) => c === 'view.zoom.set')).toBe(false);
    calls.length = 0;
    setActedSurface('view');
    await a.perform('view.zoom.set', { steps: 1 });
    expect(calls).toEqual([['view.zoom.set', { steps: 1 }]]);
  });

  it('Zoom In and Out step the Timeline after it was pressed (04 line 650)', async () => {
    const { a, calls } = actions();
    setActedSurface('timeline');
    await a.perform('view.zoom.set', { steps: 1 });
    expect(calls.at(-1)).toEqual(['timeline.view.set', { zoomLevel: 4 }]);
    await a.perform('view.zoom.set', { steps: -1 });
    expect(calls.at(-1)).toEqual(['timeline.view.set', { zoomLevel: 2 }]);
  });

  it('the Exposure Sheet takes no zoom: the active view does; a named view is never rerouted', async () => {
    const { a, calls } = actions();
    setActedSurface('xsheet');
    await a.perform('view.zoom.set', { steps: 1 });
    expect(calls).toEqual([['view.zoom.set', { steps: 1 }]]);
    calls.length = 0;
    setActedSurface('functionEditor');
    await a.perform('view.zoom.set', { viewId: 'cameraView', steps: 1 });
    expect(calls).toEqual([['view.zoom.set', { viewId: 'cameraView', steps: 1 }]]);
  });
});

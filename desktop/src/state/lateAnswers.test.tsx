// An answer of the old project that arrives after the notice of the next one (ruling G-51 item 2; docs/canvas-format.md
// §24.8), on the mounted pages: the palette, an effect's page and the Cells page read again while the old read is still
// under way, show the new project, and the old answer changes nothing when it comes. Both projects have the same ids.
import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { openIn } from '../test-support/canvasHarness';
import { createScriptedHost, ok, type Handler } from '../test-support/scriptedHost';
import { createStore } from './store';

afterEach(cleanup);

const el = (id: string): HTMLElement => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const settle = () =>
  act(async () => {
    await new Promise((r) => setTimeout(r, 60));
  });

/** What one project answers, by command. */
type Answers = Record<string, Handler>;

/** The panel of `of('Old')`. `leave` asks everything again through `change`, holds those answers, opens `of('New')`, and
 *  gives the held answers once the new project is shown. */
function mounted(panel: string, of: (project: string) => Answers) {
  let now = of('Old');
  let holding = false;
  const held: (() => void)[] = [];
  const h = createScriptedHost({
    'app.state.get': () => ok({ ...openIn('cameraView', 'camera'), activeView: null }),
    ...Object.fromEntries(
      Object.keys(now).map((command): [string, Handler] => [
        command,
        (p, s) => {
          const answer = now[command]?.(p, s);
          return holding
            ? new Promise((r) =>
                held.push(() => {
                  r(answer);
                }),
              )
            : answer;
        },
      ]),
    ),
  });
  render(
    <HostProvider api={createHostApi(h)}>
      <App floatPanel={panel} />
    </HostProvider>,
  );
  return {
    async leave(change: string, payload: unknown, shown: () => void) {
      holding = true;
      act(() => {
        h.event(change, payload);
      });
      await settle();
      expect(held.length).toBeGreaterThan(0);
      holding = false;
      now = of('New');
      act(() => {
        h.event('project.opened', {});
      });
      // The new project's reads did not wait for the old one's answers.
      await waitFor(shown);
      // The old answers come one after the other, each with the reads it would go on to.
      while (held.length > 0) {
        held.shift()?.();
        await settle();
        shown();
      }
    },
  };
}

describe("the old project's answer after the notice is not shown (G-51)", () => {
  it('the palette', async () => {
    const style = { id: 'sty_1', name: 'Day', index: 0, sceneIds: ['sc_1'] };
    const page = mounted('colour', (project) => ({
      'colour.palette.list': () =>
        ok({
          palettes: [{ id: 'pal_1', name: project, hidden: false, styles: [style], swatchCount: 1 }],
          currentPaletteId: 'pal_1',
        }),
      'colour.swatch.list': () =>
        ok({
          paletteId: 'pal_1',
          styleId: 'sty_1',
          swatches: [
            {
              colourId: 'col_1',
              name: project,
              kind: 'solid',
              index: 0,
              deformable: false,
              value: { rgba: '#FF0000FF' },
            },
          ],
        }),
      'colour.style.list': () => ok({ styles: [style] }),
      'colour.current.get': () =>
        ok({ paletteId: 'pal_1', colourId: 'col_1', styleId: 'sty_1', swatch: null }),
      'colour.sceneStyles.get': () => ok({ sceneId: 'sc_1', styles: { pal_1: 'sty_1' } }),
    }));
    const shows = (project: string) => () => {
      expect(el('colour.swatch.col_1').getAttribute('data-tt-label')).toBe(project);
      expect((el('colour.palette') as HTMLSelectElement).selectedOptions[0]?.text).toBe(project);
    };
    await waitFor(shows('Old'));
    await page.leave('colour.palette.changed', { paletteId: 'pal_1' }, shows('New'));
  });

  it("an effect's page, the names in its mask too", async () => {
    const page = mounted('properties', (project) => ({
      'playback.state.get': () => ok({ playing: false }),
      'cell.selection.get': () =>
        ok({
          elementIds: [],
          from: 0,
          to: 0,
          rowsSelected: 0,
          currentElementId: 'el_fx',
          currentFrame: 1,
        }),
      'element.get': (p) =>
        ok({
          id: p['elementId'],
          name: p['elementId'] === 'el_fx' ? 'Clip' : project,
          elementType: 'clipping',
          start: 1,
          duration: 24,
          loops: 1,
          annotation: false,
          role: 'normal',
          deformable: false,
        }),
      'fx.types.get': () =>
        ok({
          type: 'clipping',
          paramsSchema: {
            type: 'object',
            properties: { inverted: { type: 'boolean', animatable: false } },
          },
        }),
      'fx.get': () =>
        ok({
          id: 'el_fx',
          type: 'clipping',
          startFrame: 1,
          duration: 24,
          loops: 1,
          animated: false,
          dynamic: {},
          slots: [{ slot: 'mask', elementId: 'el_row', attachedIds: ['el_m1'] }],
        }),
      'fx.params.get': () => ok({ values: { inverted: project === 'New' }, isKeyframe: false, derived: {} }),
    }));
    fireEvent.click(await waitFor(() => el('properties.page.element')));
    const shows = (project: string) => () => {
      expect(el('properties.effect.mask').textContent).toBe(project);
      expect((el('properties.effect.inverted') as HTMLInputElement).checked).toBe(project === 'New');
    };
    await waitFor(shows('Old'));
    await page.leave('doc.changed', { documentRev: 2 }, shows('New'));
  });

  it('the Cells page', async () => {
    const page = mounted('cells', (project) => ({
      'cell.selection.get': () =>
        ok({
          elementIds: ['el_1'],
          from: 1,
          to: 1,
          rowsSelected: 0,
          currentElementId: 'el_1',
          currentFrame: 1,
        }),
      'element.get': () => ok({ id: 'el_1', name: project, elementType: 'drawing' }),
      'xsheet.exposures.get': () =>
        ok({
          sceneId: 'sc_1',
          rev: 1,
          sceneLength: 24,
          from: 1,
          to: 1,
          columns: [
            {
              elementId: 'el_1',
              name: project,
              elementType: 'drawing',
              visible: true,
              exposures: [{ drawing: project, drawingId: 'dr_1', from: 1, to: 6 }],
            },
          ],
        }),
      'element.drawing.list': () => ok({ drawings: [{ id: 'dr_1', name: project }] }),
      thumbnails_read: () => ({
        ready: [{ drawingId: 'dr_1', size: 96, rev: 1, png: project }],
        pending: [],
        missing: [],
        failed: [],
      }),
    }));
    const shows = (project: string) => () => {
      expect(el('cells.element').textContent).toBe(project);
      expect((el('cells.drawing') as HTMLInputElement).value).toBe(project);
      expect((el('cells.preview') as HTMLImageElement).src).toContain(`base64,${project}`);
    };
    await waitFor(shows('Old'));
    await page.leave('doc.changed', { documentRev: 2 }, shows('New'));
  });

  it("the store's slices: an older read does not undo what was read after it", async () => {
    const answers: ((v: unknown) => void)[] = [];
    const h = createScriptedHost({ 'app.state.get': () => new Promise((r) => answers.push(r)) });
    const store = createStore(createHostApi(h).engine);
    const old = store.refresh(['appState']);
    const next = store.refresh(['appState']);
    await waitFor(() => {
      expect(answers).toHaveLength(2);
    });
    answers[1]?.(ok({ project: 'New' }));
    await next;
    answers[0]?.(ok({ project: 'Old' }));
    await old;
    expect(store.getState().slices.appState).toEqual({ project: 'New' });
  });

  it("the palette's count of a swatch's uses goes with its project", async () => {
    const style = { id: 'sty_1', name: 'Day', index: 0, sceneIds: ['sc_1'] };
    const counts: ((v: unknown) => void)[] = [];
    const swatch = {
      colourId: 'col_1',
      name: 'Ink',
      kind: 'solid',
      index: 0,
      deformable: false,
      value: { rgba: '#FF0000FF' },
    };
    const h = createScriptedHost({
      'app.state.get': () => ok({ ...openIn('cameraView', 'camera'), activeView: null }),
      'colour.palette.list': () =>
        ok({
          palettes: [{ id: 'pal_1', name: 'Main', hidden: false, styles: [style], swatchCount: 1 }],
          currentPaletteId: 'pal_1',
        }),
      'colour.swatch.list': () => ok({ paletteId: 'pal_1', styleId: 'sty_1', swatches: [swatch] }),
      'colour.style.list': () => ok({ styles: [style] }),
      'colour.usage.list': () => new Promise((r) => counts.push(r)),
    });
    render(
      <HostProvider api={createHostApi(h)}>
        <App floatPanel="colour" />
      </HostProvider>,
    );
    fireEvent.pointerEnter(await waitFor(() => el('colour.swatch.col_1')));
    await waitFor(() => {
      expect(counts).toHaveLength(1);
    });
    expect(el('colour.usage').textContent).toBe('Counting uses of Ink…');
    act(() => {
      h.event('project.opened', {});
    });
    expect(el('colour.usage').textContent).toBe('');
    counts[0]?.(ok({ uses: [], pens: [], total: 0 }));
    await settle();
    expect(el('colour.usage').textContent).toBe('');
  });
});

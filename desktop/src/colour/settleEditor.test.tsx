// M7 ruling G-25 item 11: a quit or a project close with the colour editor open. Two windows on one host, as in the
// application: the main window and the editor's, with an edit not yet committed. The close commits the edit first, and
// only then is the unsaved-changes question asked, of a project that the edit made dirty; Cancel there closes nothing.
// A Save leaves the pending edit pending and saves the committed document.
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import { App } from '../App';
import { createHostApi, HostProvider } from '../ipc';
import { createScriptedHost, NO_PROJECT_STATE, ok, type ScriptedHost } from '../test-support/scriptedHost';

afterEach(cleanup);

const TARGET = { paletteId: 'pal_1', colourId: 'col_skin', styleId: 'sty_day' };

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
/** The commands that change something or end the project, in order. */
const order = (h: ScriptedHost) =>
  h.sent
    .filter(
      (s) =>
        !s.dryRun &&
        ['colour.editor.close', 'colour.swatch.set', 'project.save', 'project.close', 'app.quit'].includes(
          s.command,
        ),
    )
    .map((s) => s.command);

async function mount(): Promise<ScriptedHost> {
  let rgba = '#F2D3B4FF';
  let dirty = false;
  const swatch = () => ({
    colourId: 'col_skin',
    name: 'Skin',
    kind: 'solid',
    deformable: false,
    values: { sty_day: { rgba } },
  });
  const h: ScriptedHost = createScriptedHost({
    'app.state.get': () =>
      ok({
        ...NO_PROJECT_STATE,
        project: {
          id: 'pr_1',
          name: 'Walk',
          path: '/p/Walk.animpkg',
          dirty,
          globalLibraryDirty: false,
          readOnly: false,
        },
        scene: { id: 'sc_1', name: 'Scene 1', frameCount: 24 },
        frame: 1,
        mode: 'drawing',
        startScreenVisible: false,
      }),
    'colour.swatch.get': () => ok({ paletteId: 'pal_1', index: 0, swatch: swatch(), resolved: { rgba } }),
    'colour.swatch.set': async (p) => {
      // The commit takes a moment: what closes the project must wait for it.
      await new Promise((r) => setTimeout(r, 60));
      rgba = String(p['rgba']);
      dirty = true;
      return ok({ swatch: swatch() });
    },
    'colour.editor.close': (p) => {
      h.editorTarget = null;
      queueMicrotask(() => {
        h.event('shell.colourEditor', { open: false, commit: p['commit'] !== false });
      });
      return ok({});
    },
    'project.save': () => {
      dirty = false;
      return ok({});
    },
  });
  h.editorTarget = TARGET;
  const api = createHostApi(h);
  render(
    <HostProvider api={api}>
      <App />
    </HostProvider>,
  );
  render(
    <HostProvider api={createHostApi(h)}>
      <App surface="colourEditor" />
    </HostProvider>,
  );
  await waitFor(() => {
    expect((el('colourEditor.name') as HTMLInputElement).value).toBe('Skin');
  });
  return h;
}

function pending(text: string) {
  const f = el('colourEditor.field.r') as HTMLInputElement;
  act(() => {
    fireEvent.change(f, { target: { value: text } });
  });
  act(() => {
    fireEvent.keyDown(f, { key: 'Enter' });
  });
}

describe('the colour editor before the project goes (G-25 item 11)', () => {
  for (const command of ['app.quit', 'project.close']) {
    it(`${command}: the edit is committed, then the question is asked; Save saves it, then the command runs`, async () => {
      const h = await mount();
      pending('0');
      act(() => {
        h.menu(command);
      });
      const question = await screen.findByRole('alertdialog');
      expect(order(h)).toEqual(['colour.editor.close', 'colour.swatch.set']);
      expect(h.sent.find((s) => s.command === 'colour.swatch.set')?.params).toEqual({
        colourId: 'col_skin',
        styleId: 'sty_day',
        rgba: '#00D3B4FF',
      });
      act(() => {
        fireEvent.click(question.querySelector('[data-tt-id="message.save"]') ?? question);
      });
      await waitFor(() => {
        expect(order(h)).toEqual(['colour.editor.close', 'colour.swatch.set', 'project.save', command]);
      });
    });
  }

  it('Cancel at the question closes nothing; the edit stays in the project', async () => {
    const h = await mount();
    pending('0');
    act(() => {
      h.menu('project.close');
    });
    const question = await screen.findByRole('alertdialog');
    act(() => {
      fireEvent.click(question.querySelector('[data-tt-id="message.cancel"]') ?? question);
    });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 40));
    });
    expect(order(h)).toEqual(['colour.editor.close', 'colour.swatch.set']);
  });

  it('an editor with no edit closes, and a clean project is closed without a question', async () => {
    const h = await mount();
    act(() => {
      h.menu('project.close');
    });
    await waitFor(() => {
      expect(order(h)).toEqual(['colour.editor.close', 'project.close']);
    });
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('a Save leaves the edit pending and the editor open', async () => {
    const h = await mount();
    pending('0');
    act(() => {
      h.menu('project.save');
    });
    await waitFor(() => {
      expect(order(h)).toEqual(['project.save']);
    });
    expect((el('colourEditor.field.r') as HTMLInputElement).value).toBe('0');
    expect(h.editorDone).toBe(0);
  });
});

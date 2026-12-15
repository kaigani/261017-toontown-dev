// M7 design note 3 §4.5 (03 §6.6): texture properties, in the editor's window on a texture swatch. The fields are a
// draft; OK sends one colour.swatch.set with every changed field and closes; OK with nothing changed only closes; a
// refusal keeps the form open with its message; Cancel sends nothing.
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
  frame: 1,
  mode: 'drawing',
  startScreenVisible: false,
};

function mount(refuse = false) {
  const swatch = {
    colourId: 'col_wood',
    name: 'Wood',
    kind: 'texture',
    deformable: false,
    values: { sty_day: { image: 'textures/wood.png', tile: true, width: 64, height: 32 } },
  };
  const h: ScriptedHost = createScriptedHost({
    'app.state.get': () => ok(STATE),
    'colour.swatch.get': (p) =>
      ok({
        paletteId: 'pal_1',
        index: 2,
        swatch,
        resolved: swatch.values.sty_day,
        width: 64,
        height: 32,
        ...(p['thumbnail'] === true ? { thumbnail: 'iVBORw0KGgo=' } : {}),
      }),
    'colour.swatch.set': () =>
      refuse ? fail('colour.imageLoadFailed', 'the image could not be read') : ok({ swatch }),
    'colour.editor.close': (p) => {
      queueMicrotask(() => {
        h.event('shell.colourEditor', { open: false, commit: p['commit'] !== false });
      });
      return ok({});
    },
  });
  h.editorTarget = { paletteId: 'pal_1', colourId: 'col_wood', styleId: 'sty_day' };
  render(
    <HostProvider api={createHostApi(h)}>
      <App surface="colourEditor" />
    </HostProvider>,
  );
  return h;
}

const el = (id: string) => {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  if (!(e instanceof HTMLElement)) throw new Error(`no ${id}`);
  return e;
};
const sent = (h: ScriptedHost, command: string) =>
  h.sent.filter((s) => s.command === command && !s.dryRun).map((s) => s.params);

async function loaded() {
  await waitFor(() => {
    expect((el('textureProperties.name') as HTMLInputElement).value).toBe('Wood');
  });
}

describe('texture properties (design note 3 §4.5)', () => {
  it('shows the texture; OK with nothing changed sends no edit and closes', async () => {
    const h = mount();
    await loaded();
    expect(el('textureProperties.size').textContent).toContain('64 × 32 pixels');
    expect((el('textureProperties.tile') as HTMLInputElement).checked).toBe(true);
    expect((el('textureProperties.deformable') as HTMLInputElement).checked).toBe(false);
    expect(el('textureProperties.preview').getAttribute('src')).toBe('data:image/png;base64,iVBORw0KGgo=');
    // The colour controls are not shown for a texture.
    expect(document.querySelector('[data-tt-id="colourEditor.area"]')).toBeNull();
    act(() => {
      el('textureProperties.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
    expect(sent(h, 'colour.editor.close')).toEqual([{ commit: false }]);
  });

  it('OK sends one edit with every changed field, the new image among them, then closes', async () => {
    const h = mount();
    await loaded();
    act(() => {
      fireEvent.change(el('textureProperties.name'), { target: { value: 'Oak' } });
    });
    act(() => {
      el('textureProperties.tile').click();
    });
    act(() => {
      el('textureProperties.deformable').click();
    });
    // A field changed and changed back is not sent.
    act(() => {
      el('textureProperties.deformable').click();
    });
    h.picked = 'C:/art/oak.png';
    act(() => {
      el('textureProperties.replace').click();
    });
    await waitFor(() => {
      expect(el('textureProperties.newImage').textContent).toContain('oak.png');
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
    act(() => {
      el('textureProperties.ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([
      { colourId: 'col_wood', styleId: 'sty_day', name: 'Oak', tile: false, image: 'C:/art/oak.png' },
    ]);
  });

  it('closing the window, or selecting another swatch, commits the form in one edit (03 lines 487-489)', async () => {
    for (const notice of [
      { open: false, commit: true },
      { open: true, follow: true, paletteId: 'pal_1', colourId: 'col_other', styleId: 'sty_day' },
    ]) {
      const h = mount();
      await loaded();
      act(() => {
        fireEvent.change(el('textureProperties.name'), { target: { value: 'Oak' } });
      });
      act(() => {
        el('textureProperties.tile').click();
      });
      act(() => {
        h.event('shell.colourEditor', notice);
      });
      await waitFor(() => {
        expect(sent(h, 'colour.swatch.set')).toEqual([
          { colourId: 'col_wood', styleId: 'sty_day', name: 'Oak', tile: false },
        ]);
      });
      cleanup();
    }
  });

  it('a refusal keeps the form open with its message; Cancel then sends nothing more', async () => {
    const h = mount(true);
    await loaded();
    h.picked = 'C:/art/broken.png';
    act(() => {
      el('textureProperties.replace').click();
    });
    await waitFor(() => {
      expect(document.querySelector('[data-tt-id="textureProperties.newImage"]')).not.toBeNull();
    });
    act(() => {
      el('textureProperties.ok').click();
    });
    await waitFor(() => {
      expect(document.body.textContent).toContain('the image could not be read');
    });
    expect(sent(h, 'colour.editor.close')).toEqual([]);
    act(() => {
      el('textureProperties.cancel').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
    expect(sent(h, 'colour.editor.close')).toEqual([{ commit: false }]);
  });
});

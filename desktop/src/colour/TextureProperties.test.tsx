// M7 design note 3 §4.5 (03 §6.6): texture properties, in the editor's window on a texture swatch. The fields are a
// draft; OK sends one colour.swatch.set with every changed field and closes; OK with nothing changed only closes; a
// refusal keeps the form open with its message; Cancel sends nothing. A change elsewhere of a field the draft touches
// drops the draft with the editor's line; a change of another field keeps it (ruling G-34 item 2).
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
  /** Another writer changes the texture; `told`: its event has arrived. */
  const elsewhere = (patch: { name?: string; deformable?: boolean; image?: string }, told = true) => {
    if (patch.name !== undefined) swatch.name = patch.name;
    if (patch.deformable !== undefined) swatch.deformable = patch.deformable;
    if (patch.image !== undefined) swatch.values.sty_day.image = patch.image;
    if (!told) return;
    act(() => {
      h.event('colour.swatch.changed', { paletteId: 'pal_1', colourId: 'col_wood', change: 'edited' });
    });
  };
  return Object.assign(h, { elsewhere });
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

  const field = (id: string) => el(`textureProperties.${id}`) as HTMLInputElement;
  const typeName = (name: string) => {
    act(() => {
      fireEvent.change(field('name'), { target: { value: name } });
    });
  };
  const replace = async (h: ReturnType<typeof mount>) => {
    h.picked = 'C:/art/oak.png';
    act(() => {
      field('replace').click();
    });
    await waitFor(() => {
      expect(field('newImage').textContent).toContain('oak.png');
    });
  };
  const line = () => document.querySelector('[data-tt-id="textureProperties.line"]')?.textContent ?? null;

  it('a change elsewhere of a field the draft touches drops the draft with the line (G-34 item 2)', async () => {
    // The name; and the image, which a chosen replacement touches.
    for (const image of [false, true]) {
      const h = mount();
      await loaded();
      if (image) await replace(h);
      else typeName('Oak');
      act(() => {
        field('tile').click();
      });
      h.elsewhere(image ? { image: 'textures/new.png' } : { name: 'Beech' });
      await waitFor(() => {
        expect(line()).toContain('changed elsewhere');
      });
      expect(field('name').value).toBe(image ? 'Wood' : 'Beech');
      expect(field('tile').checked).toBe(true);
      expect(document.querySelector('[data-tt-id="textureProperties.newImage"]')).toBeNull();
      // Nothing is left to send.
      act(() => {
        field('ok').click();
      });
      await waitFor(() => {
        expect(h.editorDone).toBe(1);
      });
      expect(sent(h, 'colour.swatch.set')).toEqual([]);
      cleanup();
    }
  });

  it('a change elsewhere of another field is shown and the draft kept', async () => {
    const h = mount();
    await loaded();
    typeName('Oak');
    await replace(h);
    h.elsewhere({ deformable: true });
    await waitFor(() => {
      expect(field('deformable').checked).toBe(true);
    });
    expect([field('name').value, line()]).toEqual(['Oak', null]);
    act(() => {
      field('ok').click();
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([
      { colourId: 'col_wood', styleId: 'sty_day', name: 'Oak', image: 'C:/art/oak.png' },
    ]);
  });

  it('a change whose event is still on its way is not written over by OK', async () => {
    const h = mount();
    await loaded();
    typeName('Oak');
    h.elsewhere({ name: 'Beech' }, false);
    act(() => {
      field('ok').click();
    });
    await waitFor(() => {
      expect(line()).toContain('changed elsewhere');
    });
    expect(field('name').value).toBe('Beech');
    expect([sent(h, 'colour.swatch.set'), sent(h, 'colour.editor.close')]).toEqual([[], []]);
  });

  it('a form refused as the editor closes or moves on is dropped and told in the main window (G-34 item 3)', async () => {
    for (const notice of [
      { open: false, commit: true },
      { open: true, follow: true, paletteId: 'pal_1', colourId: 'col_other', styleId: 'sty_day', session: 2 },
    ]) {
      const h = mount(true);
      await loaded();
      typeName('Oak');
      act(() => {
        h.event('shell.colourEditor', notice);
      });
      await waitFor(() => {
        expect(h.editorRefused).toEqual([
          { name: 'Wood', part: 'edit', message: 'the image could not be read' },
        ]);
      });
      expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
      expect(document.body.textContent).not.toContain('the image could not be read');
      cleanup();
    }
  });

  it('a change elsewhere found as the editor closes is told there too, and nothing is written over', async () => {
    const h = mount();
    await loaded();
    typeName('Oak');
    h.elsewhere({ name: 'Beech' }, false);
    act(() => {
      h.event('shell.colourEditor', { open: false, commit: true });
    });
    await waitFor(() => {
      expect(h.editorDone).toBe(1);
    });
    expect(sent(h, 'colour.swatch.set')).toEqual([]);
    expect(h.editorRefused).toHaveLength(1);
    expect(h.editorRefused[0]?.['message']).toContain('changed elsewhere');
  });

  it("OK's refusal that comes after the editor moved on is told in the main window, and the editor stays", async () => {
    const h = mount(true);
    await loaded();
    typeName('Oak');
    let release: () => void = () => undefined;
    const set = h.handlers['colour.swatch.set'];
    h.handlers['colour.swatch.set'] = (p, s) =>
      new Promise((resolve) => {
        release = () => {
          resolve(set?.(p, s));
        };
      });
    act(() => {
      field('ok').click();
    });
    await waitFor(() => {
      expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
    });
    act(() => {
      h.event('shell.colourEditor', {
        open: true,
        paletteId: 'pal_1',
        colourId: 'col_other',
        styleId: 'sty_day',
        session: 2,
      });
    });
    act(() => {
      release();
    });
    await waitFor(() => {
      expect(h.editorRefused).toEqual([
        { name: 'Wood', part: 'edit', message: 'the image could not be read' },
      ]);
    });
    expect(sent(h, 'colour.swatch.set')).toHaveLength(1);
    expect(sent(h, 'colour.editor.close')).toEqual([]);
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
    // What scrolls in a low window leaves the refusal and the buttons where they are (G-37 item 3).
    const scrolled = document.querySelector('.colour-editor-body');
    expect(scrolled?.contains(el('textureProperties.name'))).toBe(true);
    for (const id of ['refusal', 'ok', 'cancel'])
      expect(scrolled?.contains(el(`textureProperties.${id}`)), id).toBe(false);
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

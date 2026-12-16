// M7 design note 3 §4.2: the colour editor's preview in a canvas. A relayed solid replaces its colour in the scene
// answer's colours and a null relay restores the committed value; a preview applies only where its style is the one the
// current scene uses (read when the first preview arrives and again when the scene or its styles change, the newest
// answer applied); a gradient's stops are decoded in position order; a malformed or texture value draws the committed
// value.
import { describe, expect, it } from 'vitest';

import type { EngineEvent } from '../ipc';
import { createPreviewSource, decodePreview, gradientPreviews, withSolidPreviews } from './colourPreview';
import type { Rgba } from './format';

const COLOURS: Record<string, Rgba> = { col_skin: [242, 211, 180, 255], col_sky: [135, 206, 235, 255] };
const ev = (name: string, payload: unknown): EngineEvent => ({ seq: 1, name, payload });

/** A source whose style reads are answered by hand, in any order. */
function source() {
  const asks: ((m: Record<string, string> | null) => void)[] = [];
  const src = createPreviewSource(
    () =>
      new Promise((resolve) => {
        asks.push(resolve);
      }),
  );
  return { src, asks };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

describe('the colour preview in a canvas', () => {
  it('replaces a solid while it is relayed and restores the committed value at the null relay', async () => {
    const { src, asks } = source();
    let calls = 0;
    src.subscribe(() => {
      calls += 1;
    });
    src.relay({ colourId: 'col_skin', styleId: 'sty_day', value: { rgba: '#FF000080' } });
    // The style map is not known yet: nothing applies until it is.
    expect(withSolidPreviews(COLOURS, src.applying())).toBe(COLOURS);
    expect(asks).toHaveLength(1);
    asks[0]?.({ pal_1: 'sty_day', pal_2: 'sty_fx' });
    await settle();
    const shown = withSolidPreviews(COLOURS, src.applying());
    expect(shown).toEqual({ ...COLOURS, col_skin: [255, 0, 0, 128] });
    expect(COLOURS['col_skin']).toEqual([242, 211, 180, 255]);
    // A second relay of the same colour moves it; no second read (the map is still current).
    src.relay({ colourId: 'col_skin', styleId: 'sty_day', value: { rgba: '#00FF00FF' } });
    expect(withSolidPreviews(COLOURS, src.applying())['col_skin']).toEqual([0, 255, 0, 255]);
    expect(asks).toHaveLength(1);
    src.relay({ colourId: 'col_skin', styleId: 'sty_day', value: null });
    expect(withSolidPreviews(COLOURS, src.applying())).toBe(COLOURS);
    expect(calls).toBe(4);
    // A null relay for a colour not previewed changes nothing.
    src.relay({ colourId: 'col_sky', styleId: 'sty_day', value: null });
    expect(calls).toBe(4);
  });

  it("applies only where the preview's style is the scene's, read again when the scene changes, newest first", async () => {
    const { src, asks } = source();
    src.relay({ colourId: 'col_skin', styleId: 'sty_night', value: { rgba: '#000000FF' } });
    asks[0]?.({ pal_1: 'sty_day' });
    await settle();
    // The scene uses another style of the palette: the committed value is drawn.
    expect(src.applying().size).toBe(0);
    // Another scene becomes current: read again. Two changes in a row: the older answer arriving last is not applied.
    src.event(ev('app.state.changed', { changed: ['scene'] }));
    src.event(ev('colour.sceneStyle.changed', { sceneId: 'sc_2', paletteId: 'pal_1', styleId: 'sty_night' }));
    expect(asks).toHaveLength(3);
    asks[2]?.({ pal_1: 'sty_night' });
    await settle();
    asks[1]?.({ pal_1: 'sty_day' });
    await settle();
    expect(withSolidPreviews(COLOURS, src.applying())['col_skin']).toEqual([0, 0, 0, 255]);
    // Other events read nothing.
    src.event(ev('app.state.changed', { changed: ['frame'] }));
    src.event(ev('doc.changed', {}));
    expect(asks).toHaveLength(3);
  });

  it('ends with the project it was made in: the next one may have the same colours (G-47 item 1)', async () => {
    for (const name of ['project.opened', 'project.closed']) {
      const { src, asks } = source();
      src.relay({ colourId: 'col_skin', styleId: 'sty_day', value: { rgba: '#FF0000FF' } });
      asks[0]?.({ pal_1: 'sty_day' });
      await settle();
      expect(src.applying().size).toBe(1);
      let told = 0;
      src.subscribe(() => told++);
      src.event(ev(name, {}));
      expect(src.applying().size).toBe(0);
      expect(src.inStyle('sty_day').size).toBe(0);
      expect(told).toBe(1);
    }
  });

  it('decodes gradients in position order and draws the committed value for anything else', () => {
    expect(
      decodePreview({
        stops: [
          { position: 1, rgba: '#FFFFFFFF' },
          { position: 0, rgba: '#000000FF' },
        ],
      }),
    ).toEqual({
      stops: [
        [0, [0, 0, 0, 255]],
        [1, [255, 255, 255, 255]],
      ],
    });
    for (const bad of [
      { rgba: '#FFF' },
      { rgba: 7 },
      { stops: [{ position: 0, rgba: '#000000FF' }] },
      {
        stops: [
          { position: 2, rgba: '#000000FF' },
          { position: 0, rgba: '#000000FF' },
        ],
      },
      { image: 'img_1', tile: true },
    ])
      expect(decodePreview(bad)).toBeNull();
    const m = gradientPreviews(new Map([['col_sky', { stops: [[0, [0, 0, 0, 255]] as const] }]]));
    expect([...m.keys()]).toEqual(['col_sky']);
  });

  it('leaves a colour no drawing uses out of the scene colours', async () => {
    const { src, asks } = source();
    src.relay({ colourId: 'col_unused', styleId: 'sty_day', value: { rgba: '#FF0000FF' } });
    asks[0]?.({ pal_1: 'sty_day' });
    await settle();
    expect(src.applying().size).toBe(1);
    expect(withSolidPreviews(COLOURS, src.applying())).toBe(COLOURS);
  });
});

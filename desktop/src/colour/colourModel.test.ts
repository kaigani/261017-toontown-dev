// @vitest-environment node
// M7 design note 3 §3.2, §3.3: the Colour panel's model. The four reads' answers are parsed (a malformed answer is
// null, so the panel shows nothing rather than a guess); a chip's picture follows the swatch's value in the scene's
// style; and each colour event re-reads only what it changed.
import { describe, expect, it } from 'vitest';

import {
  chipBackground,
  cssColour,
  parseCurrent,
  parsePalette,
  parsePaletteList,
  parseSceneStyles,
  readsFor,
  type Swatch,
} from './colourModel';

const PALETTE = {
  id: 'pal_1',
  type: 'palette',
  rev: 1,
  name: 'Main',
  styles: [
    { id: 'sty_day', name: 'Day' },
    { id: 'sty_night', name: 'Night' },
  ],
  swatches: [
    {
      colourId: 'col_skin',
      name: 'Skin',
      kind: 'solid',
      deformable: false,
      values: { sty_day: { rgba: '#F2D3B4FF' }, sty_night: { rgba: '#8C7A8A80' } },
    },
    {
      colourId: 'col_sky',
      name: 'Sky',
      kind: 'linearGradient',
      deformable: true,
      values: {
        sty_day: {
          stops: [
            { position: 1, rgba: '#0000FFFF' },
            { position: 0, rgba: '#FFFFFFFF' },
          ],
        },
      },
    },
    {
      colourId: 'col_wood',
      name: 'Wood',
      kind: 'texture',
      deformable: false,
      values: { sty_day: { image: 'img_1', tile: true, width: 64, height: 32 } },
      thumbnail: 'AAAA',
    },
  ],
  hidden: false,
};

describe("the Colour panel's model", () => {
  it('parses the four reads and refuses a malformed answer', () => {
    const list = parsePaletteList({
      palettes: [
        { id: 'pal_1', name: 'Main', hidden: false, styles: [{ id: 's', name: 'S' }], swatchCount: 3 },
      ],
      currentPaletteId: 'pal_1',
    });
    expect(list?.palettes[0]?.swatchCount).toBe(3);
    expect(list?.currentPaletteId).toBe('pal_1');
    expect(parsePaletteList({ palettes: [], currentPaletteId: null })).toEqual({
      palettes: [],
      currentPaletteId: null,
    });
    expect(parsePaletteList({ palettes: [{ id: 'p' }] })).toBeNull();

    const p = parsePalette(PALETTE);
    expect(p?.swatches.map((s) => s.kind)).toEqual(['solid', 'linearGradient', 'texture']);
    expect(p?.swatches[2]?.thumbnail).toBe('AAAA');
    expect(p?.swatches[2]?.values['sty_day']).toEqual({ image: 'img_1', tile: true, width: 64, height: 32 });
    expect(parsePalette({ ...PALETTE, swatches: [{ ...PALETTE.swatches[0], kind: 'plaid' }] })).toBeNull();
    expect(
      parsePalette({ ...PALETTE, swatches: [{ ...PALETTE.swatches[0], values: { s: { rgba: 3 } } }] }),
    ).toBeNull();

    expect(parseCurrent({ paletteId: 'pal_1', colourId: null, styleId: 'sty_day', swatch: null })).toEqual({
      paletteId: 'pal_1',
      colourId: null,
      styleId: 'sty_day',
    });
    expect(parseCurrent({ colourId: 'c' })).toBeNull();
    expect(parseSceneStyles({ sceneId: 'sc', styles: { pal_1: 'sty_night' } })).toEqual({
      pal_1: 'sty_night',
    });
  });

  it("draws a chip from the swatch's value in the scene's style", () => {
    const swatches = parsePalette(PALETTE)?.swatches ?? [];
    const at = (i: number): Swatch => {
      const s = swatches[i];
      if (!s) throw new Error(`no swatch ${String(i)}`);
      return s;
    };
    const [skin, sky, wood] = [at(0), at(1), at(2)];
    expect(cssColour('#8C7A8A80')).toBe('rgba(140, 122, 138, 0.502)');
    expect(cssColour('#ABC')).toBe('transparent');
    expect(chipBackground(skin, 'sty_night')).toBe(
      'linear-gradient(rgba(140, 122, 138, 0.502), rgba(140, 122, 138, 0.502))',
    );
    // The stops in position order, left to right.
    expect(chipBackground(sky, 'sty_day')).toBe(
      'linear-gradient(to right, rgba(255, 255, 255, 1.000) 0.00%, rgba(0, 0, 255, 1.000) 100.00%)',
    );
    expect(chipBackground({ ...sky, kind: 'radialGradient' }, 'sty_day')).toMatch(
      /^radial-gradient\(circle closest-side, /,
    );
    expect(chipBackground(wood, 'sty_day')).toBe(
      'url("data:image/png;base64,AAAA") center / 100% 100% no-repeat',
    );
    // No value in the style: the checker alone.
    expect(chipBackground(sky, 'sty_night')).toBeNull();
  });

  it('re-reads only what an event changed', () => {
    expect(readsFor('colour.swatch.changed', { paletteId: 'pal_1', change: 'edited' }, 'pal_1')).toEqual([
      'palette',
    ]);
    expect(readsFor('colour.swatch.changed', { paletteId: 'pal_1', change: 'moved' }, 'pal_1')).toEqual([
      'palette',
    ]);
    expect(readsFor('colour.swatch.changed', { paletteId: 'pal_1', change: 'created' }, 'pal_1')).toEqual([
      'palettes',
      'palette',
      'current',
    ]);
    // Another palette's edit changes nothing shown; its new swatch changes the list's count.
    expect(readsFor('colour.swatch.changed', { paletteId: 'pal_2', change: 'edited' }, 'pal_1')).toEqual([]);
    expect(readsFor('colour.swatch.changed', { paletteId: 'pal_2', change: 'created' }, 'pal_1')).toEqual([
      'palettes',
    ]);
    expect(readsFor('colour.current.changed', { paletteId: 'pal_1', colourId: 'c' }, 'pal_1')).toEqual([
      'current',
    ]);
    expect(readsFor('colour.current.changed', { paletteId: 'pal_2', colourId: null }, 'pal_1')).toEqual([
      'current',
      'palette',
      'palettes',
    ]);
    expect(readsFor('colour.sceneStyle.changed', { paletteId: 'pal_1', styleId: 's' }, 'pal_1')).toContain(
      'palette',
    );
    expect(readsFor('app.state.changed', { changed: ['frame'] }, 'pal_1')).toEqual([]);
    expect(readsFor('app.state.changed', { changed: ['scene'] }, 'pal_1')).toContain('sceneStyles');
    expect(readsFor('doc.changed', {}, 'pal_1')).toEqual([]);
  });
});

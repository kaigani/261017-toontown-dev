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
  staleSwatch,
  withSwatches,
  type ReadSwatch,
  type ShownPalette,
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

describe("one swatch's change (ruling G-21 item 4)", () => {
  const one = (id: string, name = id, kind: Swatch['kind'] = 'solid'): Swatch => ({
    colourId: id,
    name,
    kind,
    deformable: false,
    values: { sty_day: { rgba: '#010203FF' }, sty_night: { rgba: '#040506FF' } },
  });
  const shown: ShownPalette = {
    id: 'pal_1',
    name: 'Main',
    hidden: false,
    styleId: 'sty_night',
    styles: [],
    swatches: ['a', 'b', 'c', 'd'].map((id) => one(id)),
  };
  const read = (swatch: Swatch, index: number, rev = 5): ReadSwatch => ({
    paletteId: 'pal_1',
    index,
    swatch,
    rev,
  });
  const edited = { moved: false, rev: 5 };
  const moved = { moved: true, rev: 5 };
  const ids = (p: ShownPalette | null) => p?.swatches.map((s) => s.colourId).join('') ?? null;

  it('names the swatch an edit or a move of the shown palette changed, and nothing else', () => {
    const p = { paletteId: 'pal_1', colourId: 'a' };
    expect(staleSwatch('colour.swatch.changed', { ...p, change: 'edited' }, 'pal_1', 5)).toEqual({
      colourId: 'a',
      stale: edited,
    });
    expect(staleSwatch('colour.swatch.changed', { ...p, change: 'moved' }, 'pal_1', 5)?.stale).toEqual(moved);
    expect(staleSwatch('colour.swatch.changed', { ...p, change: 'deleted' }, 'pal_1', 5)).toBeNull();
    expect(staleSwatch('colour.swatch.changed', { ...p, change: 'edited' }, 'pal_2', 5)).toBeNull();
    expect(staleSwatch('colour.style.changed', { ...p, change: 'edited' }, 'pal_1', 5)).toBeNull();
  });

  it('an edit keeps its place and shows the shown style; a move takes the answered place', () => {
    const e = withSwatches(shown, [{ stale: edited, read: read(one('b', 'New'), 3) }]);
    expect(ids(e)).toBe('abcd');
    expect(e?.swatches[1]).toMatchObject({ name: 'New', values: { sty_night: { rgba: '#040506FF' } } });
    expect(Object.keys(e?.swatches[1]?.values ?? {})).toEqual(['sty_night']);
    expect(ids(withSwatches(shown, [{ stale: moved, read: read(one('d'), 1) }]))).toBe('adbc');
    expect(ids(withSwatches(shown, [{ stale: moved, read: read(one('a'), 3) }]))).toBe('bcda');
  });

  it('reads the palette whole when one swatch does not tell the list', () => {
    const none = (stale: typeof moved, r: ReadSwatch) => withSwatches(shown, [{ stale, read: r }]);
    expect(none(moved, read(one('d'), 1, 6))).toBeNull(); // a later revision's place
    expect(none({ moved: true, rev: null } as never, read(one('d'), 1))).toBeNull();
    expect(none(edited, read(one('x'), 1))).toBeNull(); // not held
    expect(none(edited, { ...read(one('a'), 0), paletteId: 'pal_2' })).toBeNull();
    expect(none(edited, read(one('a', 'a', 'texture'), 0))).toBeNull(); // no picture
    expect(
      withSwatches(shown, [
        { stale: moved, read: read(one('a'), 1) },
        { stale: moved, read: read(one('b'), 0) },
      ]),
    ).toBeNull();
  });
});

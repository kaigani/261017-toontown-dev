// The Exposure Sheet's contexts against 04 §12.8 (lines 882-898), transcribed item by item (as E-47 did for the
// Timeline): every command the table says MUST be reachable from a column type's cells, the column headers and the grid's
// empty area is an item of that menu, with the command (or the later owner) that performs it.
import { describe, expect, it } from 'vitest';

import { sheetCellMenu, sheetGridMenu, sheetHeaderMenu, type CellTarget, type SheetGroup } from './menus';
import type { SheetColumn } from './model';

const column = (elementType: string): SheetColumn => ({
  elementId: 'el_a',
  name: 'A',
  elementType,
  visible: true,
  runs: [{ drawing: '1', drawingId: 'dr_1', from: 1, to: 4, continues: null }],
  notes: new Map(),
  clips: [{ clipId: 'pl_1', file: 'a.wav', from: 1, to: 10, continues: null }],
  mouths: [],
});
const T: CellTarget = { elementIds: ['el_a'], from: 2, to: 2, elementId: 'el_a', frame: 2 };
const D = { id: 'dr_1', name: '1', locked: false };

/** Each entry: the table's words, and the item ids that provide them (all must be present). */
type Row = readonly [string, readonly string[]];

const EXPOSURE: readonly Row[] = [
  ['add/remove exposure', ['xsheet.cell.addExposure', 'xsheet.cell.removeExposure']],
  [
    'set exposure to 1/2/3/N',
    ['xsheet.cell.exposure1', 'xsheet.cell.exposure2', 'xsheet.cell.exposure3', 'xsheet.cell.exposureN'],
  ],
  ['extend exposure', ['xsheet.cell.extend']],
  ['insert cells', ['xsheet.cell.insertCells']],
  ['insert blank cell', ['xsheet.cell.insertBlank']],
  ['delete blank cell', ['xsheet.cell.deleteBlank']],
  ['create cycle', ['xsheet.cell.cycle']],
  ['columnate', ['xsheet.cell.columnate']],
];
const EDIT: readonly Row[] = [
  ['cut, copy, paste', ['xsheet.cell.cut', 'xsheet.cell.copy', 'xsheet.cell.paste']],
  ['delete', ['xsheet.cell.delete']],
];
/** 04 lines 893-894 (drawing / annotation, image; 13.20 line 1105; ruling E-80). */
const PASTE_NEW: Row = ['paste as new drawings', ['xsheet.cell.pasteNewDrawings']];
const NAMING: readonly Row[] = [
  ['change label', ['xsheet.cell.changeLabel']],
  ['set cell note', ['xsheet.cell.note']],
  ['send to static light table', ['xsheet.cell.lightTable']],
];

/** 04 line 892: drawing / annotation. (Paste as new drawings: its command is agent-only by E-55; asked of the
 *  orchestrator in the C5.2b notes.) */
const DRAWING: readonly Row[] = [
  ...EXPOSURE,
  ['duplicate drawing', ['xsheet.cell.duplicateDrawing']],
  ['clear drawing', ['xsheet.cell.clearDrawing']],
  ['lock/unlock drawing', ['xsheet.cell.lock']],
  [
    'import vector/PDF artwork, import-and-vectorise, capture device or scanner (09)',
    ['xsheet.cell.importArtwork', 'xsheet.cell.vectorize', 'xsheet.cell.capture', 'xsheet.cell.scanner'],
  ],
  ...EDIT,
  ...NAMING,
  ['rename drawing', ['xsheet.cell.renameDrawing']],
  PASTE_NEW,
];
/** 04 line 893: image. */
const IMAGE: readonly Row[] = [
  ['import movie as image sequence', ['xsheet.cell.importMovie']],
  [
    'import images (file, keying, capture device, scanner)',
    ['xsheet.cell.importImages', 'xsheet.cell.capture', 'xsheet.cell.scanner'],
  ],
  ['convert element to vector', ['xsheet.cell.convertToVector']],
  ...EXPOSURE,
  ...EDIT,
  ...NAMING,
  ['rename image', ['xsheet.cell.renameDrawing']],
  PASTE_NEW,
];
/** 04 line 894: media. */
const MEDIA: readonly Row[] = [
  ...EXPOSURE,
  ['reset media', ['xsheet.cell.resetMedia']],
  ...EDIT,
  ['play/stop sound (07)', ['xsheet.cell.play', 'xsheet.cell.stop']],
];
/** 04 line 895: sound. */
const SOUND: readonly Row[] = [
  ['import sound file', ['xsheet.cell.importSound']],
  ['insert cells', ['xsheet.cell.insertCells']],
  ['insert blank cell', ['xsheet.cell.insertBlank']],
  ['delete blank cell', ['xsheet.cell.deleteBlank']],
  [
    'select whole sound, back to its start, to its end',
    ['xsheet.cell.selectSound', 'xsheet.cell.selectToStart', 'xsheet.cell.selectToEnd'],
  ],
  ['play, stop', ['xsheet.cell.play', 'xsheet.cell.stop']],
  ...EDIT,
  ['delete sound', ['xsheet.cell.deleteSound']],
  ['show/hide lip-sync', ['xsheet.cell.lipSync']],
  ['recompute lip-sync', ['xsheet.cell.recomputeLipSync']],
];

const ids = (groups: readonly SheetGroup[]) => groups.flatMap((g) => g.items.map((i) => i.id));
const missing = (groups: readonly SheetGroup[], rows: readonly Row[]) => {
  const have = new Set(ids(groups));
  return rows.flatMap(([words, need]) => need.filter((n) => !have.has(n)).map((n) => `${words}: ${n}`));
};

describe("the Exposure Sheet's cell contexts (04 §12.8's table)", () => {
  it.each([
    ['drawing', DRAWING],
    ['annotation', DRAWING],
    ['image', IMAGE],
    ['media', MEDIA],
    ['sound', SOUND],
  ] as const)('%s cells reach every command the table requires', (type, rows) => {
    expect(missing(sheetCellMenu(column(type), T, D), rows)).toEqual([]);
  });

  it('sound with lip-sync shown adds the mouth positions A-G and X', () => {
    const shown = ids(sheetCellMenu(column('sound'), T, null, true));
    expect(
      ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'X'].map((m) => shown.includes(`xsheet.cell.mouth${m}`)),
    ).toEqual(Array<boolean>(8).fill(true));
    expect(ids(sheetCellMenu(column('sound'), T, null)).some((i) => i.startsWith('xsheet.cell.mouth'))).toBe(
      false,
    );
  });

  it('07 line 280: Play plays the placement under the cell, from the selection within it (C81B-R1S-01)', () => {
    const two: SheetColumn = {
      ...column('sound'),
      clips: [
        { clipId: 'pl_1', file: 'a.wav', from: 1, to: 8, continues: null },
        { clipId: 'pl_2', file: 'a.wav', from: 25, to: 32, continues: null },
      ],
    };
    const play = (t: CellTarget) =>
      sheetCellMenu(two, t, null)
        .flatMap((g) => g.items)
        .find((i) => i.id === 'xsheet.cell.play');
    const at = (frame: number, from = frame, to = frame, selected = false): CellTarget => ({
      elementIds: ['el_a'],
      from,
      to,
      elementId: 'el_a',
      frame,
      selected,
    });
    // Nothing selected: the second placement alone, from its start.
    expect(play(at(27))?.params).toEqual({ placementId: 'pl_2' });
    expect(play(at(27))?.unavailable).toBeUndefined();
    // A selection within the placement: from its first frame.
    expect(play(at(29, 28, 30, true))?.params).toEqual({ placementId: 'pl_2', fromFrame: 28 });
    // A selection that starts before the placement: from the placement's start.
    expect(play(at(27, 3, 30, true))?.params).toEqual({ placementId: 'pl_2', fromFrame: 25 });
    // A blank cell: disabled with its reason, never asked of the kernel.
    const blank = play(at(15));
    expect(blank?.unavailable).toBe('No sound under this cell');
    expect(blank?.command).toBe('sound.play');
  });

  it('13.20: no cycle or columnate on sound; no drawing commands on media', () => {
    expect(ids(sheetCellMenu(column('sound'), T, null))).not.toContain('xsheet.cell.cycle');
    const media = ids(sheetCellMenu(column('media'), T, null));
    expect(media).not.toContain('xsheet.cell.pasteNewDrawings');
    expect(media).not.toContain('xsheet.cell.duplicateDrawing');
    expect(media).not.toContain('xsheet.cell.changeLabel');
  });

  it('Paste as New Drawings sends the new-drawings mode at the clicked cell (E-80)', () => {
    const item = sheetCellMenu(column('drawing'), T, D)
      .flatMap((g) => g.items)
      .find((i) => i.id === 'xsheet.cell.pasteNewDrawings');
    expect(item).toMatchObject({
      command: 'cell.clipboard.apply',
      params: { elementId: 'el_a', frame: 2, mode: 'newDrawings' },
    });
  });

  it('lock presents itself as unlock on a locked drawing (13.12) and sends the next state', () => {
    const lock = (locked: boolean) =>
      sheetCellMenu(column('drawing'), T, { ...D, locked })
        .flatMap((g) => g.items)
        .find((i) => i.id === 'xsheet.cell.lock');
    expect(lock(false)).toMatchObject({
      label: 'Lock Drawing',
      params: { drawingIds: ['dr_1'], locked: true },
    });
    expect(lock(true)).toMatchObject({
      label: 'Unlock Drawing',
      params: { drawingIds: ['dr_1'], locked: false },
    });
  });

  it('the items act on the selection when the clicked cell is in it', () => {
    const t = { elementIds: ['el_a', 'el_b'], from: 2, to: 6, elementId: 'el_a', frame: 3 };
    const add = sheetCellMenu(column('drawing'), t, D)
      .flatMap((g) => g.items)
      .find((i) => i.id === 'xsheet.cell.addExposure');
    expect(add?.params).toEqual({ elementIds: ['el_a', 'el_b'], from: 2, to: 6 });
  });
});

describe("the Exposure Sheet's header and empty-area contexts (04 §12.8)", () => {
  const HEADER: readonly Row[] = [
    [
      'arrange (9.1)',
      [
        'xsheet.header.arrange.front',
        'xsheet.header.arrange.forward',
        'xsheet.header.arrange.backward',
        'xsheet.header.arrange.back',
      ],
    ],
    [
      'hide, show all, hide all others (10.2)',
      ['xsheet.header.hide', 'xsheet.header.showAll', 'xsheet.header.hideOthers'],
    ],
    ['marker colour and default colour', ['xsheet.header.markerColour', 'xsheet.header.defaultColour']],
    ['cut and copy of the whole element', ['xsheet.header.cut', 'xsheet.header.copy']],
    [
      'clone, duplicate, delete, rename element',
      ['xsheet.header.clone', 'xsheet.header.duplicate', 'xsheet.header.delete', 'xsheet.header.rename'],
    ],
    ['set element note', ['xsheet.header.note']],
    ['send to static light table', ['xsheet.header.lightTable']],
  ];

  it.each(['drawing', 'image', 'media', 'annotation'])('a %s column header reaches every command', (type) => {
    expect(missing(sheetHeaderMenu(column(type), 1), HEADER)).toEqual([]);
  });

  it('a sound header: the same without duplicate, plus edit sound; lip-sync shown adds the mapping', () => {
    const sound = sheetHeaderMenu(column('sound'), 1);
    const rows = HEADER.map(([w, n]) => [w, n.filter((x) => x !== 'xsheet.header.duplicate')] as const);
    expect(missing(sound, [...rows, ['edit sound', ['xsheet.header.editSound']]])).toEqual([]);
    expect(ids(sound)).not.toContain('xsheet.header.duplicate');
    expect(ids(sheetHeaderMenu(column('sound'), 1, true))).toContain('xsheet.header.lipSyncMapping');
  });

  it('the empty area: add the five types, the display options with their states, import file', () => {
    const grid = sheetGridMenu(null);
    expect(
      missing(grid, [
        [
          'add drawing/image/sound/media/annotation element',
          ['drawing', 'image', 'sound', 'media', 'annotation'].map((t) => `xsheet.grid.add.${t}`),
        ],
        [
          'display options (12.4)',
          [
            'xsheet.grid.thumbnails',
            'xsheet.grid.exposureText',
            'xsheet.grid.elementNames',
            'xsheet.grid.notes',
            'xsheet.grid.resetWidths',
          ],
        ],
        ['import file (09)', ['xsheet.grid.import']],
      ]),
    ).toEqual([]);
    const thumbnails = grid.flatMap((g) => g.items).find((i) => i.id === 'xsheet.grid.thumbnails');
    expect(thumbnails).toMatchObject({ check: true, params: { thumbnails: true } });
  });

  it('06 line 138 (G-47 item 6): Drop Shadow from a header and from the empty area, at the kernel’s own place', () => {
    const item = (groups: SheetGroup[], id: string) =>
      groups.flatMap((g) => g.items).find((i) => i.id === id);
    const header = item(sheetHeaderMenu(column('drawing'), 1), 'xsheet.header.add.dropShadow');
    const empty = item(sheetGridMenu(null), 'xsheet.grid.add.dropShadow');
    for (const i of [header, empty])
      expect(i).toMatchObject({ command: 'element.create', params: { type: 'dropShadow' } });
  });
});

describe('Change Label (M5 C5.2b round 1)', () => {
  const item = (d: typeof D | null) =>
    sheetCellMenu(column('drawing'), T, d)
      .flatMap((g) => g.items)
      .find((i) => i.id === 'xsheet.cell.changeLabel');

  it("asks its availability of a reference the kernel can judge: the cell's own drawing, or a new name for a blank cell", () => {
    expect(item(D)?.params).toEqual({ elementIds: ['el_a'], from: 2, to: 2, drawingId: 'dr_1' });
    expect(item(null)?.params).toEqual({
      elementIds: ['el_a'],
      from: 2,
      to: 2,
      drawing: '1',
      createMissing: true,
    });
    expect(item(D)?.editor).toEqual({ elementId: 'el_a', frame: 2 });
  });
});

// M5 C5.1b: the Timeline's three-way check through the window's event path (plan §9; `toontown --timing-check`, a
// diagnostics build only; desktop/src-tauri/src/timing_check.rs). The host has opened the kernel's sample document.
// For each gesture of the plan's §6.3 the window:
//
// 1. starts from the sample document (reopened, its changes discarded), the view at zoom 6 from frame 1, the layer list
//    scrolled to the case's first row;
// 2. makes the gesture through its own event path: pointer events dispatched on the Timeline's canvas or layer list
//    (the handlers a person's pointer reaches), or, with `external`, waits while a script makes it with real OS input
//    at the points the window publishes (`window.__ttTimingCheck`);
// 3. records the press's layout and the release's samples, and before the release is sent replays them through the
//    kernel interpreter (the host's replay, nothing committed: the state the release then commits from);
// 4. compares the replay's plan with the plan its release committed, exactly; then the state the commit made with the
//    state the plan's commands make run directly from the same start (an undone commit for a document change, the
//    selection, current element and frame and playback range restored for a UI change), exactly.
//
// The report goes to the host, which writes it and exits. Not product code: absent from the default build.
import type { HostApi, TimingGestureAnswer, TimingGestureRequest } from '../ipc';
import { LAYOUT, platformOf, type Platform } from '../timeline/geometry';
import { LAYOUT as XS } from '../xsheet/geometry';
import { EDGE_BAND } from '../xsheet/gesture';
import { runSheetBudgets } from './sheetBudgets';
import { runSoundEditorCases } from './soundEditorCheck';
import { runSyncCheck } from './syncCheck';
import { runTimelineBudgets } from './timelineBudgets';

type Json = Record<string, unknown>;
interface Point {
  readonly x: number;
  readonly y: number;
}
type Surface = 'ruler' | 'tracks' | 'layers' | 'xsheetGrid' | 'xsheetHeaders';
/** The height the sheet's dock area is given for its cases (pixels): room for the cases' points outside the edge band.
 *  The rig's cases give the Timeline's area the same height (the rig adds seven rows; the default arrangement shows
 *  about three, and a real press below them falls outside the window). */
const SHEET_AREA = 420;
type Role = 'extend' | 'toggle' | 'singleCell' | 'copy' | 'link';

interface Case {
  readonly name: string;
  readonly spec: string;
  readonly surface: Surface;
  /** The command the plan must hold (the case reaches the gesture it names). */
  readonly command: string | null;
  /** M6 C6.3b (design note 13 §6): a skeleton "Body" made first, Bob in its skin, with a bone "Upper" from (0, 0) to
   *  (1, 0) and a freestanding bone "Lower" from (0, −2) to (0, −1) (the sample's own rig is "Rig" with a bone "Arm").
   *  `ids` gains Body, Upper, Lower and "Body skin" (its skin group). */
  readonly rig?: boolean;
  /** M7 C7.3b: a particle effect "Snowfall" over the sample with three blocks, from frames 1, 9 and 17. */
  readonly particles?: boolean;
  /** Commands run before the gesture (each from the reopened sample document; after the rig). */
  readonly setup?: (ids: Ids) => [string, Json][];
  /** The layer list's first shown row (so the case's rows are in view). */
  readonly scrollRow?: number;
  /** The layer list scrolled so the topmost row of these `ids` entries is the first shown (rows the rig adds move the
   *  sample's own rows below the list's visible height; a real press there falls outside the window). */
  readonly scrollTo?: readonly string[];
  /** The points in the surface's own pixels, the layer list scrolled as `scrollRow` says. */
  readonly points: (g: Geometry) => Point[];
  readonly roles?: readonly Role[];
  /** Escape before the release: nothing may be sent or change. */
  readonly escape?: boolean;
  /** The refusal the plan's command must answer, from the window and run directly; nothing may change (E-50 item 2). */
  readonly refused?: string;
  /** Commands run after the case (a preference the case set: the sample document's reopening keeps preferences). */
  readonly teardown?: (ids: Ids) => [string, Json][];
  /** The Delete key after the release (C81B-R1L-01, H-25): dispatched, or the real key with `external`. The press
   *  made the Timeline the panel Delete acts in, so the window's Delete is the direct run's `edit.delete` in the
   *  Timeline's context; `kept` names the elements that must still be there after it. */
  readonly then?: { readonly key: 'Delete'; readonly kept: readonly string[] };
}

type Ids = Readonly<Record<string, string>>;

interface Geometry {
  /** A row's index in the shown rows, by name. */
  row(name: string): number;
  /** The x of a frame's cell centre. */
  frame(f: number): number;
  /** The x of a frame's left edge. */
  edge(f: number): number;
  /** A y inside a row: `at` 'top' (upper quarter), 'upper' (upper half), 'middle', 'lower' (lower half). */
  y(name: string, at: 'top' | 'upper' | 'middle' | 'lower'): number;
  /** The same by the row's element id (rows whose names repeat: a skeleton's groups). */
  yId(id: string, at: 'top' | 'upper' | 'middle' | 'lower'): number;
  /** An element's id by name (the case's ids). */
  id(name: string): string;
  /** An x on a row's name in the layer list, just past its switches (their number and the row's indent vary: since
   *  M7 a row at depth 2 holds a switch at `NAME_X`, which keeps a real press to itself). */
  nameX(name: string): number;
  /** The Exposure Sheet (M5 C5.2b; its cases only): a shown column's centre x by element name, its index, a frame's
   *  row centre y and the y just above its row's bottom edge (the exposure edge's grab zone), the last frame of the
   *  run that holds a frame, and the x right of the grid (the static light-table panel). */
  sheet: {
    x(name: string): number;
    column(index: number): string;
    cellY(frame: number): number;
    edgeY(frame: number): number;
    runEnd(name: string, frame: number): number;
    rightOfGrid(): number;
  };
}

const ZOOM = 6;
/** A press on a row's name, past its disclosure and visibility controls (they keep the press to themselves). */
const NAME_X = 120;
/** The zoom level's cell (zoom 6: 16 pixels, one frame per cell). */
const CELL = LAYOUT.zoomLevels[ZOOM] ?? { cellWidth: 16, framesPerCell: 1 };
const RULER_Y = 12;
const CASES: readonly Case[] = [
  {
    name: 'ruler: a click sets the current frame',
    spec: '04 line 612; plan §6.3 row 1',
    surface: 'ruler',
    command: 'timeline.currentFrame.set',
    points: (g) => [
      { x: g.frame(7), y: RULER_Y },
      { x: g.frame(7), y: RULER_Y },
    ],
  },
  {
    name: 'ruler: a drag scrubs',
    spec: '04 line 612; plan §6.3 rows 1-2',
    surface: 'ruler',
    command: 'timeline.currentFrame.set',
    points: (g) => [
      { x: g.frame(3), y: RULER_Y },
      { x: g.frame(6), y: RULER_Y },
      { x: g.frame(9), y: RULER_Y },
    ],
  },
  {
    name: 'ruler: a free range’s start marker dragged',
    spec: '04 line 669; plan §6.3 row 3',
    surface: 'ruler',
    command: 'timeline.playbackRange.set',
    setup: () => [['timeline.playbackRange.set', { mode: 'free', start: 5, end: 30 }]],
    points: (g) => [
      { x: g.frame(5), y: RULER_Y },
      { x: g.frame(10), y: RULER_Y },
    ],
  },
  {
    name: 'layer list: a click on a row name selects it',
    scrollRow: 2,
    spec: '04 §9.3; plan §6.3 row 4',
    surface: 'layers',
    command: 'element.select',
    points: (g) => [
      { x: NAME_X, y: g.y('Background', 'middle') },
      { x: NAME_X, y: g.y('Background', 'middle') },
    ],
  },
  {
    name: 'layer list: extend + click',
    scrollRow: 4,
    spec: '04 §16; plan §6.3 row 4',
    surface: 'layers',
    command: 'element.select',
    setup: (ids) => [['element.select', { elementIds: [ids['Background']] }]],
    roles: ['extend'],
    points: (g) => [
      { x: NAME_X, y: g.y('Dialogue', 'middle') },
      { x: NAME_X, y: g.y('Dialogue', 'middle') },
    ],
  },
  {
    name: 'layer list: toggle + click',
    scrollRow: 3,
    spec: '04 §16; plan §6.3 row 4',
    surface: 'layers',
    command: 'element.select',
    setup: (ids) => [['element.select', { elementIds: [ids['Background']] }]],
    roles: ['toggle'],
    points: (g) => [
      { x: NAME_X, y: g.y('Notes', 'middle') },
      { x: NAME_X, y: g.y('Notes', 'middle') },
    ],
  },
  {
    name: 'tracks: a click on a cell selects it',
    scrollRow: 1,
    spec: '04 §11.1; plan §6.3 row 5',
    surface: 'tracks',
    command: 'cell.select',
    points: (g) => [
      { x: g.frame(4), y: g.y('Bob', 'lower') },
      { x: g.frame(4), y: g.y('Bob', 'lower') },
    ],
  },
  {
    name: 'tracks: a drag across cells selects them',
    scrollRow: 1,
    spec: '04 §11.1; plan §6.3 row 5',
    surface: 'tracks',
    command: 'cell.select',
    points: (g) => [
      { x: g.frame(3), y: g.y('Bob', 'lower') },
      { x: g.frame(5), y: g.y('Bob', 'lower') },
      { x: g.frame(7), y: g.y('Bob', 'lower') },
    ],
  },
  {
    name: 'layer list: a row dropped between rows of its level reorders',
    scrollRow: 1,
    spec: '04 line 478; plan §6.3 row 6',
    surface: 'layers',
    command: 'element.order.set',
    points: (g) => [
      { x: NAME_X, y: g.y('Background', 'middle') },
      { x: NAME_X, y: g.y('Background', 'middle') - 12 },
      { x: NAME_X, y: g.y('Bob-P', 'top') },
    ],
  },
  {
    name: 'layer list: a row dropped onto a peg row is attached',
    scrollRow: 1,
    spec: '04 §9.2 line 487; plan §6.3 row 7',
    surface: 'layers',
    command: 'element.parent.set',
    points: (g) => [
      { x: NAME_X, y: g.y('Background', 'middle') },
      { x: NAME_X, y: g.y('Background', 'middle') - 12 },
      { x: NAME_X, y: g.y('Bob-P', 'middle') },
    ],
  },
  {
    name: 'layer list: a row dropped between rows of another level',
    scrollRow: 1,
    spec: '04 §9.2; plan §6.3 row 7',
    surface: 'layers',
    command: 'element.parent.set',
    points: (g) => [
      { x: NAME_X, y: g.y('Background', 'middle') },
      { x: NAME_X, y: g.y('Background', 'middle') - 12 },
      { x: NAME_X, y: g.y('Bob', 'top') },
    ],
  },
  {
    name: 'tracks: a bar body dragged',
    spec: '04 line 717; plan §6.3 row 8',
    surface: 'tracks',
    command: 'element.timing.set',
    scrollRow: 13,
    points: (g) => [
      { x: g.frame(20), y: g.y('Fade', 'middle') },
      { x: g.frame(21), y: g.y('Fade', 'middle') },
      { x: g.frame(23), y: g.y('Fade', 'middle') },
    ],
  },
  {
    name: 'tracks: a bar’s end dragged',
    spec: '04 line 718; plan §6.3 row 9',
    surface: 'tracks',
    command: 'element.timing.set',
    scrollRow: 13,
    setup: (ids) => [['element.timing.set', { elementIds: [ids['Fade']], duration: 20 }]],
    points: (g) => [
      { x: g.edge(21) - 2, y: g.y('Fade', 'lower') },
      { x: g.edge(21) - 2 + 2 * CELL.cellWidth, y: g.y('Fade', 'lower') },
      { x: g.edge(21) - 2 + 6 * CELL.cellWidth, y: g.y('Fade', 'lower') },
    ],
  },
  {
    name: 'tracks: a bar’s start dragged',
    spec: '04 line 719; plan §6.3 row 10',
    surface: 'tracks',
    command: 'element.timing.set',
    scrollRow: 13,
    points: (g) => [
      { x: g.edge(1) + 2, y: g.y('Fade', 'lower') },
      { x: g.edge(1) + 2 + 2 * CELL.cellWidth, y: g.y('Fade', 'lower') },
      { x: g.edge(1) + 2 + 4 * CELL.cellWidth, y: g.y('Fade', 'lower') },
    ],
  },
  {
    name: 'tracks: the loop handle dragged',
    spec: '04 line 720; plan §6.3 row 11',
    surface: 'tracks',
    command: 'element.timing.set',
    scrollRow: 13,
    setup: (ids) => [['element.timing.set', { elementIds: [ids['Fade']], duration: 12 }]],
    points: (g) => [
      { x: g.edge(13), y: g.y('Fade', 'upper') },
      { x: g.edge(19), y: g.y('Fade', 'upper') },
      { x: g.edge(25), y: g.y('Fade', 'upper') },
    ],
  },
  {
    name: 'tracks: a keyframe symbol dragged',
    scrollRow: 1,
    spec: '04 line 621; plan §6.3 row 12',
    surface: 'tracks',
    command: 'anim.key.move',
    points: (g) => [
      { x: g.frame(1), y: g.y('Bob-P', 'middle') },
      { x: g.frame(3), y: g.y('Bob-P', 'middle') },
      { x: g.frame(5), y: g.y('Bob-P', 'middle') },
    ],
  },
  ...(['move', 'copy', 'link'] as const).map((mode): Case => ({
    name: `tracks: selected cells dragged (${mode})`,
    spec: '04 §11.13; plan §6.3 row 13',
    surface: 'tracks',
    command: 'cell.range.move',
    scrollRow: 1,
    setup: (ids) => [['cell.select', { elementIds: [ids['Bob']], from: 2, to: 3 }]],
    ...(mode === 'move' ? {} : { roles: [mode] }),
    points: (g) => [
      { x: g.frame(2), y: g.y('Bob', 'lower') },
      { x: g.frame(5), y: g.y('Bob', 'lower') },
      { x: g.frame(14), y: g.y('Bob', 'lower') },
    ],
  })),
  // Ruling E-50 item 2 (04 lines 571-572): a locked element's timing and exposure still change in the Timeline; the
  // drawing lock refuses a move that overwrites the cells showing that drawing (04 §13.12, §13.16).
  {
    name: 'tracks: a locked peg’s bar body dragged',
    spec: '04 lines 571-572, 717; ruling E-50 item 2',
    surface: 'tracks',
    command: 'element.timing.set',
    scrollRow: 1,
    setup: (ids) => [['element.lock.set', { elementIds: [ids['Bob-P']], locked: true }]],
    points: (g) => [
      { x: g.frame(20), y: g.y('Bob-P', 'middle') },
      { x: g.frame(21), y: g.y('Bob-P', 'middle') },
      { x: g.frame(23), y: g.y('Bob-P', 'middle') },
    ],
  },
  {
    name: 'tracks: a locked drawing element’s selected cells dragged',
    spec: '04 lines 571-572, §11.13; ruling E-50 item 2',
    surface: 'tracks',
    command: 'cell.range.move',
    scrollRow: 1,
    setup: (ids) => [
      ['element.lock.set', { elementIds: [ids['Bob']], locked: true }],
      ['cell.select', { elementIds: [ids['Bob']], from: 2, to: 3 }],
    ],
    points: (g) => [
      { x: g.frame(2), y: g.y('Bob', 'lower') },
      { x: g.frame(5), y: g.y('Bob', 'lower') },
      { x: g.frame(14), y: g.y('Bob', 'lower') },
    ],
  },
  {
    name: 'tracks: cells dragged over a locked drawing are refused',
    spec: '04 §13.12, §13.16 (drawing.locked); ruling E-50 item 2',
    surface: 'tracks',
    command: 'cell.range.move',
    refused: 'drawing.locked',
    scrollRow: 1,
    // Bob's drawing at frame 10 locked; Drag and Drop with Exposure off overwrites the cells it lands on.
    setup: (ids) => [
      ['app.context.set', { elementId: ids['Bob'], frame: 10 }],
      ['draw.lock.set', { locked: true }],
      ['timeline.transferOptions.set', { operation: 'dragDrop', options: { exposure: false } }],
      ['cell.select', { elementIds: [ids['Bob']], from: 2, to: 3 }],
    ],
    teardown: () => [
      ['timeline.transferOptions.set', { operation: 'dragDrop', options: { exposure: true } }],
    ],
    points: (g) => [
      { x: g.frame(2), y: g.y('Bob', 'lower') },
      { x: g.frame(6), y: g.y('Bob', 'lower') },
      { x: g.frame(10), y: g.y('Bob', 'lower') },
    ],
  },
  {
    name: 'tracks: Escape during a drag sends and changes nothing',
    spec: '01 §6.1 line 495; plan §6.3 last row',
    surface: 'tracks',
    command: null,
    scrollRow: 13,
    escape: true,
    points: (g) => [
      { x: g.frame(20), y: g.y('Fade', 'middle') },
      { x: g.frame(24), y: g.y('Fade', 'middle') },
      { x: g.frame(28), y: g.y('Fade', 'middle') },
    ],
  },
  // ----- M5 C5.2b: the Exposure Sheet (04 §12.5, §12.9; the C5.2a interpreter's sheet surfaces; D-32, E-7) -----
  {
    name: 'sheet: a click on a cell selects it and makes it current',
    spec: '04 §12.5 row 1',
    surface: 'xsheetGrid',
    command: 'cell.select',
    points: (g) => [
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(4) },
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(4) },
    ],
  },
  {
    name: 'sheet: a drag from a cell selects the rectangle',
    spec: '04 §12.5 row 2',
    surface: 'xsheetGrid',
    command: 'cell.select',
    points: (g) => [
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(2) },
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(4) },
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(6) },
    ],
  },
  {
    name: 'sheet: the selected cells dragged move',
    spec: '04 §12.9 row 1; 11.13',
    surface: 'xsheetGrid',
    command: 'cell.range.move',
    setup: (ids) => [['cell.select', { elementIds: [ids['Bob']], from: 2, to: 3 }]],
    points: (g) => [
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(2) },
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(6) },
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(10) },
    ],
  },
  {
    name: 'sheet: an exposure’s bottom edge dragged lengthens it',
    spec: '04 §12.9 row 2',
    surface: 'xsheetGrid',
    command: 'cell.exposure.add',
    points: (g) => {
      const end = g.sheet.runEnd('Bob', 1);
      return [
        { x: g.sheet.x('Bob'), y: g.sheet.edgeY(end) },
        { x: g.sheet.x('Bob'), y: g.sheet.edgeY(end + 1) },
        { x: g.sheet.x('Bob'), y: g.sheet.edgeY(end + 3) },
      ];
    },
  },
  {
    name: 'sheet: the selected cells dropped on the static light table',
    spec: '04 §12.9 row 6; §15.2',
    surface: 'xsheetGrid',
    command: 'xsheet.lightTable.add',
    setup: (ids) => [
      ['xsheet.panel.set', { lightTable: true }],
      ['cell.select', { elementIds: [ids['Bob']], from: 2, to: 2 }],
    ],
    teardown: () => [
      ['xsheet.lightTable.remove', { all: true }],
      ['xsheet.panel.set', { lightTable: false }],
    ],
    points: (g) => [
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(2) },
      { x: g.sheet.rightOfGrid() - 40, y: g.sheet.cellY(2) },
      { x: g.sheet.rightOfGrid() + 60, y: g.sheet.cellY(2) },
    ],
  },
  {
    name: 'sheet: Escape during a drag sends nothing',
    spec: '01 line 495; E-10',
    surface: 'xsheetGrid',
    command: null,
    escape: true,
    points: (g) => [
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(2) },
      { x: g.sheet.x('Bob'), y: g.sheet.cellY(6) },
    ],
  },
  {
    name: 'sheet headers: a click selects the column',
    spec: '04 §12.5 row 3',
    surface: 'xsheetHeaders',
    command: 'element.select',
    points: (g) => [
      { x: g.sheet.x('Bob'), y: HEADER_Y },
      { x: g.sheet.x('Bob'), y: HEADER_Y },
    ],
  },
  {
    name: 'sheet headers: a header dragged reorders the columns',
    spec: '04 §12.9 row 3; E-71',
    surface: 'xsheetHeaders',
    command: 'element.order.set',
    points: (g) => [
      { x: g.sheet.x(g.sheet.column(0)), y: HEADER_Y },
      { x: g.sheet.x(g.sheet.column(1)), y: HEADER_Y },
      { x: g.sheet.x(g.sheet.column(1)) + XS.columnWidth / 2 + 4, y: HEADER_Y },
    ],
  },
  // M6 C6.3b (design note 13 §6; 05 §13.1): the skeleton's drops, the interpreter's targets (timing_gesture's
  // skeleton_drop), each as the battery's layers:drag rows make them.
  {
    name: 'layer list: a bone row dropped onto another bone row chains it',
    spec: '05 §13.1; design note 13 §6',
    surface: 'layers',
    command: 'anim.bone.parent.set',
    rig: true,
    setup: (ids) => [['element.select', { elementIds: [ids['Lower']] }]],
    points: (g) => [
      { x: NAME_X, y: g.y('Lower', 'middle') },
      { x: NAME_X, y: g.y('Lower', 'middle') - 12 },
      { x: NAME_X, y: g.y('Upper', 'middle') },
    ],
  },
  {
    name: 'layer list: an element row dropped onto the skin group joins the skin',
    spec: '05 §13.1 line 919; design note 13 §6',
    surface: 'layers',
    command: 'anim.skeleton.skin.add',
    rig: true,
    scrollTo: ['Body skin', 'Bob'],
    setup: (ids) => [['element.select', { elementIds: [ids['Background']] }]],
    points: (g) => [
      { x: NAME_X, y: g.y('Background', 'middle') },
      { x: NAME_X, y: g.y('Background', 'middle') - 12 },
      { x: NAME_X, y: g.yId(g.id('Body skin'), 'middle') },
    ],
  },
  {
    name: 'layer list: a skin element dropped between rows of the top level leaves the skin',
    spec: '05 §13.1; design note 13 §6',
    surface: 'layers',
    command: 'anim.skeleton.skin.remove',
    rig: true,
    scrollTo: ['Body skin', 'Bob'],
    setup: (ids) => [['element.select', { elementIds: [ids['Bob']] }]],
    points: (g) => [
      { x: g.nameX('Bob'), y: g.y('Bob', 'middle') },
      { x: g.nameX('Bob'), y: g.y('Bob', 'middle') + 12 },
      { x: g.nameX('Bob'), y: g.y('Camera', 'top') },
    ],
  },
  // M7 C7.3b (design note reviews/M7-design-particles-window.md §7): the line between two blocks. The press is just left
  // of it, where the block's first keyframe does not reach.
  {
    name: 'tracks: the line between two particle blocks dragged',
    spec: '06 §3.8.2; design note 7 of M7 §7',
    surface: 'tracks',
    command: 'fx.block.set',
    particles: true,
    scrollTo: ['Snowfall'],
    points: (g) => [
      { x: g.edge(9) - 2, y: g.y('Snowfall', 'middle') },
      { x: g.edge(10) - 2, y: g.y('Snowfall', 'middle') },
      { x: g.edge(12) - 2, y: g.y('Snowfall', 'middle') },
    ],
  },
  // ----- M8 C8.1b (design note 5 §3): the sample's Dialogue placement, frames 1-8 -----
  {
    name: 'tracks: a click on a sound clip selects the row and the placement’s frames',
    spec: '07 §6.2, §7.2; design note 5 of M8 §3',
    surface: 'tracks',
    command: 'sound.range.select',
    scrollTo: ['Dialogue'],
    points: (g) => [
      { x: g.frame(3), y: g.y('Dialogue', 'middle') },
      { x: g.frame(3), y: g.y('Dialogue', 'middle') },
    ],
  },
  {
    name: 'tracks: a sound clip dragged',
    spec: '07 §6.2; design note 5 of M8 §3',
    surface: 'tracks',
    command: 'sound.placement.move',
    scrollTo: ['Dialogue'],
    points: (g) => [
      { x: g.frame(3), y: g.y('Dialogue', 'middle') },
      { x: g.frame(4), y: g.y('Dialogue', 'middle') },
      { x: g.frame(7), y: g.y('Dialogue', 'middle') },
    ],
  },
  {
    name: 'tracks: a sound clip’s end dragged',
    spec: '07 §6.2; design note 5 of M8 §3',
    surface: 'tracks',
    command: 'sound.placement.trim',
    scrollTo: ['Dialogue'],
    points: (g) => [
      { x: g.edge(9) - 2, y: g.y('Dialogue', 'middle') },
      { x: g.edge(9) - 2 + 2 * CELL.cellWidth, y: g.y('Dialogue', 'middle') },
      { x: g.edge(9) - 2 + 4 * CELL.cellWidth, y: g.y('Dialogue', 'middle') },
    ],
  },
  {
    name: 'tracks: a sound clip clicked, then Delete removes the placement, not the element',
    spec: '04 line 640; 07 §6.2; C81B-R1L-01',
    surface: 'tracks',
    command: 'sound.range.select',
    scrollTo: ['Dialogue'],
    then: { key: 'Delete', kept: ['Dialogue'] },
    points: (g) => [
      { x: g.frame(3), y: g.y('Dialogue', 'middle') },
      { x: g.frame(3), y: g.y('Dialogue', 'middle') },
    ],
  },
  {
    name: 'tracks: a sound clip dragged onto the next is refused',
    spec: '07 §6.2 (sound.overlap); design note 5 of M8 §3',
    surface: 'tracks',
    command: 'sound.placement.move',
    refused: 'sound.overlap',
    scrollTo: ['Dialogue'],
    // Split at 5: frames 1-4 and 5-8; the first dragged three frames later overlaps the second.
    setup: () => [
      ['sound.placement.split', { placementId: 'scene:"Intro"/element:"Dialogue"/placement:#1', frame: 5 }],
    ],
    points: (g) => [
      { x: g.frame(2), y: g.y('Dialogue', 'middle') },
      { x: g.frame(3), y: g.y('Dialogue', 'middle') },
      { x: g.frame(5), y: g.y('Dialogue', 'middle') },
    ],
  },
];

interface Recording {
  layout?: unknown;
  samples?: unknown;
  replay?: unknown;
  answer?: TimingGestureAnswer;
  /** The press's answer and an abort, when one came (a probe's evidence). */
  pressAnswer?: unknown;
  aborted?: boolean;
  /** The UI state the release started from (restored before a UI plan's commands run directly). */
  before?: UiState;
  released: Promise<void>;
  resolve: () => void;
}

interface UiState {
  readonly timelineIds: readonly string[];
  readonly element: string | null;
  readonly frame: number;
  readonly range: Json;
}

const sleep = (ms: number) =>
  new Promise<void>((r) => {
    setTimeout(r, ms);
  });

const SURFACE_ID: Record<Surface, string> = {
  ruler: 'timeline.ruler',
  tracks: 'timeline.tracks',
  layers: 'timeline.layers',
  xsheetGrid: 'xsheet.grid',
  xsheetHeaders: 'xsheet.headers',
};
const isSheet = (s: Surface) => s === 'xsheetGrid' || s === 'xsheetHeaders';
const HEADER_Y = 12;

function el(id: string): HTMLElement | null {
  const e = document.querySelector(`[data-tt-id="${id}"]`);
  return e instanceof HTMLElement ? e : null;
}

/** Deep copy without the revision numbers (a commit and its direct run reach the same state at other revisions). */
function strip(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(strip);
  if (v && typeof v === 'object') {
    const out: Json = {};
    for (const [k, x] of Object.entries(v as Json)) {
      if (k === 'rev' || k === 'documentRev' || k === 'revision') continue;
      out[k] = strip(x);
    }
    return out;
  }
  return v;
}

function same(a: unknown, b: unknown): boolean {
  return JSON.stringify(strip(a)) === JSON.stringify(strip(b));
}

export async function maybeRunTimingCheck(host: HostApi): Promise<boolean> {
  const plan = await host.timingCheckPlan();
  if (!plan) return false;
  if (plan.budgets) {
    // Plan §6.2's window budgets instead of the three-way rows.
    // `--only xsheet` with the budgets: the Exposure Sheet's (plan §11 of the C5.2 plan) instead of the Timeline's.
    // `--only sync`: M8 C8.1b's sync receipt (SI-281, `syncCheck.ts`) on a workstation with an output device.
    const measure =
      plan.only === 'xsheet' ? runSheetBudgets : plan.only === 'sync' ? runSyncCheck : runTimelineBudgets;
    const budgets = await measure(host, plan.workDir).catch((e: unknown) => ({
      ok: false,
      error: e instanceof Error ? e.message : String(e),
    }));
    await host.timingCheckReport({ ok: budgets.ok === true, budgets });
    return true;
  }
  const engine = host.engine;
  const run = async (command: string, params: Json): Promise<Json> => {
    const env = await engine.run(command, params).done;
    if (env.status !== 'ok')
      throw new Error(`${command}: ${env.error?.code ?? 'error'} ${env.error?.message ?? ''}`);
    return (env.result ?? {}) as Json;
  };
  const platform: Platform = platformOf(navigator.userAgent);
  const modifiers = LAYOUT.modifiers[platform];
  const keysOf = (roles: readonly Role[] = []): string[] => [
    ...new Set(roles.flatMap((r) => [...(modifiers?.[r] ?? [])])),
  ];

  // The recorder: the panel's gesture controller calls `engine.timingGesture` at each phase.
  let rec: Recording | null = null;
  const original = engine.timingGesture.bind(engine);
  const uiState = async (): Promise<UiState> => {
    const sel = await run('edit.selection.get', { context: 'timeline' });
    const app = await run('app.state.get', {});
    const element = app['element'] as Json | null | undefined;
    return {
      timelineIds: Array.isArray(sel['ids']) ? (sel['ids'] as string[]) : [],
      element: typeof element?.['id'] === 'string' ? element['id'] : null,
      frame: typeof app['frame'] === 'number' ? app['frame'] : 1,
      range: await run('timeline.playbackRange.get', {}),
    };
  };
  (engine as { timingGesture: typeof engine.timingGesture }).timingGesture = async (
    request: TimingGestureRequest,
  ) => {
    const r = rec;
    if (r && request.phase === 'press') r.layout = request.layout;
    if (r && request.phase === 'abort') r.aborted = true;
    if (r && request.phase === 'release') {
      r.samples = request.samples;
      r.before = await uiState();
      r.replay = await host
        .timingReplay({ layout: r.layout, samples: request.samples })
        .catch((e: unknown) => ({ error: String(e) }));
    }
    const answer = await original(request);
    if (r && request.phase === 'press')
      r.pressAnswer = answer.ok ? { ok: true } : { ok: false, code: answer.error.code };
    if (r && request.phase === 'release') {
      r.answer = answer;
      r.resolve();
    }
    return answer;
  };

  const state = async () => {
    const history = await run('edit.history.get', { limit: 1000 });
    const entries = Array.isArray(history['entries']) ? (history['entries'] as Json[]) : [];
    const ui = await uiState();
    return {
      rows: await run('timeline.rows.list', {}),
      sheet: await run('xsheet.exposures.get', {}),
      // The light table's items by what they show (an item's id is new at each add).
      lightTable: (((await run('xsheet.lightTable.list', {}))['items'] as Json[] | undefined) ?? []).map(
        (i) => ({
          elementId: i['elementId'],
          drawingId: i['drawingId'],
          visible: i['visible'],
          placement: i['placement'],
        }),
      ),
      cells: await run('cell.selection.get', {}),
      ui,
      history: { position: history['position'], labels: entries.map((e) => e['label']) },
    };
  };

  const rows: Json[] = [];
  const external = plan.external;
  const shared = window as unknown as { __ttTimingCheck?: Json };
  const only = plan.only;
  for (const [index, c] of CASES.entries()) {
    if (only !== null && !c.name.includes(only)) continue;
    const row: Json = { name: c.name, spec: c.spec, surface: c.surface };
    // A probe's evidence for a dropped gesture: blurs of the window during the case.
    let blurs = 0;
    const onBlurAll = () => {
      blurs += 1;
    };
    window.addEventListener('blur', onBlurAll);
    const seen: string[] = [];
    const onAny = (e: Event) => {
      seen.push(e.type);
    };
    for (const t of ['pointercancel', 'lostpointercapture', 'dragstart'])
      document.addEventListener(t, onAny, true);
    const selectedAtStart = String(document.getSelection() ?? '');
    let caseIds: Ids = {};
    try {
      await host.timingCheckReset();
      await sleep(300);
      const listed = await run('element.list', {});
      const ids: Record<string, string> = {};
      caseIds = ids;
      for (const e of (listed['elements'] as Json[] | undefined) ?? []) {
        if (typeof e['name'] === 'string' && typeof e['id'] === 'string') ids[e['name']] = e['id'];
      }
      const sheetCase = isSheet(c.surface);
      await run('window.panel.set', {
        panelId: sheetCase ? 'xsheet' : 'timeline',
        visible: true,
        focus: true,
      });
      // The sheet's cases (ruling E-82 item 3): the sheet's dock area given a known height (the same-place move that
      // records an area's size), so the cases' points lie inside the grid and outside its edge band, where a held drag
      // auto-scrolls; the CI runner's default arrangement shows six rows.
      if (sheetCase || c.rig === true) {
        const panelId = sheetCase ? 'xsheet' : 'timeline';
        const listed = (await run('window.panel.list', {})) as unknown;
        const panels = Array.isArray(listed) ? (listed as Json[]) : [];
        const area = panels.find((p) => p['panelId'] === panelId)?.['area'];
        if (area === 'bottom' || area === 'top' || area === 'left' || area === 'right') {
          await run('window.panel.move', {
            panelId,
            area,
            relativeTo: panelId,
            position: 'tab',
            size: SHEET_AREA,
          });
        }
      }
      if (c.rig === true) {
        const made = await run('anim.skeleton.create', { name: 'Body', skinIds: [ids['Bob'] ?? ''] });
        const sk = made['skeletonId'] as string;
        ids['Body'] = sk;
        ids['Body skin'] = made['skinGroupId'] as string;
        const bone = async (name: string, root: Json, tip: Json) =>
          (await run('anim.bone.create', { skeletonId: sk, name, root, tip }))['boneId'] as string;
        ids['Upper'] = await bone('Upper', { x: 0, y: 0 }, { x: 1, y: 0 });
        ids['Lower'] = await bone('Lower', { x: 0, y: -2 }, { x: 0, y: -1 });
      }
      if (c.particles === true) {
        const made = await run('element.create', { type: 'particleNature', name: 'Snowfall' });
        ids['Snowfall'] = (made['elementIds'] as string[])[0] ?? '';
        for (const frame of [9, 17]) await run('fx.block.add', { effectId: ids['Snowfall'], frame });
      }
      for (const [command, params] of c.setup?.(ids) ?? []) await run(command, params);
      if (!sheetCase) await run('timeline.view.set', { zoomLevel: ZOOM, firstFrame: 1 });
      // The panel shows the view and the rows (a wait for a state; the bound guards a hang). The sheet: its grid has
      // drawn the document's present revision and Bob's header is shown. The bound is 20 s: on the macOS runner the
      // sheet's first case once found no grid after 5 s (run 49178353744), the panel opened for the first time.
      const rev = sheetCase
        ? (((await run('doc.state.get', {}))['documentRev'] as number | undefined) ?? 0)
        : 0;
      for (let i = 0; i < 400; i++) {
        if (sheetCase) {
          const grid = el('xsheet.grid');
          if (Number(grid?.dataset['ttValue'] ?? -1) >= rev && el(`xsheet.header.${ids['Bob'] ?? ''}`)) break;
        } else {
          const t = el('timeline.tracks');
          if (
            t?.dataset['ttZoom'] === String(ZOOM) &&
            t.dataset['ttFirstFrame'] === '1' &&
            el(`timeline.row.${ids['Bob'] ?? ''}`)
          )
            break;
        }
        await sleep(50);
      }
      const list = el('timeline.layers');
      if (list) {
        list.scrollTop = (c.scrollRow ?? 0) * LAYOUT.rowHeight;
        list.dispatchEvent(new Event('scroll'));
      }
      // The sheet scrolled back to its top and left (an earlier case's drag may have auto-scrolled it), as the points
      // are given from there; a wait for the state the grid reports.
      if (sheetCase) {
        el('xsheet')?.dispatchEvent(
          new WheelEvent('wheel', { deltaX: -1e7, deltaY: -1e7, bubbles: true, cancelable: true }),
        );
        for (let i = 0; i < 40 && el('xsheet.grid')?.dataset['ttScroll'] !== '{"top":0,"left":0}'; i++)
          await sleep(50);
      }
      await sleep(250);
      const sheetRead = sheetCase ? await run('xsheet.exposures.get', {}) : {};
      const sheetColumns = ((sheetRead['columns'] as Json[] | undefined) ?? []).filter(
        (x) => x['visible'] === true,
      );
      const gridBox = el('xsheet.grid')?.getBoundingClientRect();
      const shownRows = ((await run('timeline.rows.list', {}))['rows'] as Json[] | undefined) ?? [];
      const order = shownRows.map((r) => r['name'] as string);
      const orderIds = shownRows.map((r) => r['elementId'] as string);
      if (c.scrollTo !== undefined && list) {
        const at = c.scrollTo.map((n) => orderIds.indexOf(ids[n] ?? '')).filter((i) => i >= 0);
        list.scrollTop = (at.length > 0 ? Math.min(...at) : 0) * LAYOUT.rowHeight;
        list.dispatchEvent(new Event('scroll'));
        await sleep(250);
      }
      const scroll = list?.scrollTop ?? 0;
      const z = CELL;
      const g: Geometry = {
        row: (name) => order.indexOf(name),
        frame: (f) => (f - 1) * (z.cellWidth / z.framesPerCell) + z.cellWidth / 2,
        edge: (f) => (f - 1) * (z.cellWidth / z.framesPerCell),
        y: (name, at) => {
          const top = order.indexOf(name) * LAYOUT.rowHeight - scroll;
          const h = LAYOUT.rowHeight;
          return top + (at === 'top' ? 2 : at === 'upper' ? 5 : at === 'middle' ? h / 2 : h - 6);
        },
        yId: (id, at) => {
          const top = orderIds.indexOf(id) * LAYOUT.rowHeight - scroll;
          const h = LAYOUT.rowHeight;
          return top + (at === 'top' ? 2 : at === 'upper' ? 5 : at === 'middle' ? h / 2 : h - 6);
        },
        id: (name) => ids[name] ?? '',
        nameX: (name) => {
          const row = el(`timeline.row.${ids[name] ?? ''}`);
          const listBox = list?.getBoundingClientRect();
          if (!row || !listBox) throw new Error(`the layer list shows no row ${name}`);
          const controls = [...row.querySelectorAll('button')].map((x) => x.getBoundingClientRect().right);
          return Math.max(NAME_X, ...controls.map((r) => r - listBox.left + 8));
        },
        sheet: {
          x: (name) => {
            const h = el(`xsheet.header.${ids[name] ?? ''}`)?.getBoundingClientRect();
            if (!h || !gridBox) throw new Error(`the sheet shows no column ${name}`);
            return h.left - gridBox.left + Math.min(20, h.width / 2);
          },
          column: (index) => {
            const col = sheetColumns[index];
            if (!col || typeof col['name'] !== 'string')
              throw new Error(`the sheet has no column ${String(index)}`);
            return col['name'];
          },
          cellY: (f) => (f - 1) * XS.rowHeight + XS.rowHeight / 2,
          edgeY: (f) => f * XS.rowHeight - 2,
          runEnd: (name, f) => {
            const col = sheetColumns.find((x) => x['name'] === name);
            const runs = (col?.['exposures'] as Json[] | undefined) ?? [];
            const r = runs.find((x) => (x['from'] as number) <= f && f <= (x['to'] as number));
            if (!r) throw new Error(`${name} exposes nothing at frame ${String(f)}`);
            return r['to'] as number;
          },
          rightOfGrid: () => gridBox?.width ?? 0,
        },
      };
      const surface = el(SURFACE_ID[c.surface]);
      if (!surface) throw new Error(`no ${SURFACE_ID[c.surface]}`);
      const points = c.points(g);
      // A sheet case's points inside the grid and outside its edge band (a held drag there auto-scrolls, which moves
      // the destination the case names): the case says so instead of judging a gesture it did not make.
      if (c.surface === 'xsheetGrid' && gridBox) {
        const near = points.filter(
          (p) => p.y < EDGE_BAND || (p.y > gridBox.height - EDGE_BAND && p.x <= gridBox.width),
        );
        if (near.length > 0 && points.length > 2)
          throw new Error(
            `the sheet is ${String(Math.round(gridBox.height))} px high: the case's points ${JSON.stringify(near)} are in its edge band`,
          );
      }
      const keys = keysOf(c.roles);
      const before = await state();
      let resolve: () => void = () => undefined;
      const released = new Promise<void>((r) => {
        resolve = r;
      });
      rec = { released, resolve };
      // A probe's evidence for a dropped gesture: the layer list replaced during the case (a remount).
      const listAtStart = el('timeline.layers');
      row['focusedAtStart'] = document.hasFocus();
      const box = surface.getBoundingClientRect();
      if (external) {
        // A script makes the gesture with real input at these viewport points (CSS pixels), then waits for `done`.
        shared.__ttTimingCheck = {
          index,
          name: c.name,
          points: points.map((p) => ({ x: box.left + p.x, y: box.top + p.y })),
          // What a real press there reaches (a probe's evidence when the press does not reach the surface).
          under: points.map((p) => {
            const hit = document.elementFromPoint(box.left + p.x, box.top + p.y);
            return hit instanceof HTMLElement ? (hit.dataset['ttId'] ?? hit.tagName) : null;
          }),
          modifiers: keys,
          escape: c.escape === true,
          then: c.then?.key ?? null,
          done: index - 1,
        };
      } else {
        const fire = (type: string, p: Point, buttons: number) => {
          surface.dispatchEvent(
            new PointerEvent(type, {
              bubbles: true,
              cancelable: true,
              composed: true,
              clientX: box.left + p.x,
              clientY: box.top + p.y,
              button: 0,
              buttons,
              pointerId: 41,
              pointerType: 'mouse',
              isPrimary: true,
              shiftKey: keys.includes('shift'),
              ctrlKey: keys.includes('ctrl'),
              altKey: keys.includes('alt'),
              metaKey: keys.includes('meta'),
            }),
          );
        };
        const [first, ...rest] = points;
        if (!first) throw new Error('no points');
        fire('pointerdown', first, 1);
        await sleep(60);
        for (const p of rest.slice(0, -1)) {
          fire('pointermove', p, 1);
          await sleep(60);
        }
        const last = rest[rest.length - 1] ?? first;
        if (c.escape) {
          fire('pointermove', last, 1);
          await sleep(60);
          window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
          await sleep(60);
        }
        fire('pointerup', last, 0);
      }
      const answered = await Promise.race([
        released.then(() => true),
        sleep(external ? 20_000 : 10_000).then(() => false),
      ]);
      if (c.escape) {
        await sleep(500);
        const after = await state();
        row['sent'] = answered;
        row['unchanged'] = same(before, after);
        row['ok'] = !answered && row['unchanged'] === true;
      } else {
        if (c.then) {
          // The key after the release: dispatched here (the real key is the driver's), then its change awaited (a
          // wait for a state, D-45; the bound guards a hang).
          if (!external) {
            await sleep(200);
            (document.activeElement ?? document.body).dispatchEvent(
              new KeyboardEvent('keydown', {
                key: c.then.key,
                code: c.then.key,
                bubbles: true,
                cancelable: true,
              }),
            );
          }
          const t0 = performance.now();
          let hist = before.history;
          while (same(hist, before.history) && performance.now() - t0 < (external ? 20_000 : 5_000)) {
            await sleep(100);
            const h = await run('edit.history.get', { limit: 1000 });
            const entries = Array.isArray(h['entries']) ? (h['entries'] as Json[]) : [];
            hist = { position: h['position'], labels: entries.map((e) => e['label']) };
          }
          await sleep(200);
        }
        const r = rec;
        const value = r.answer?.ok ? (r.answer.value as Json) : null;
        const windowPlan = value?.['plan'];
        const replay = (r.replay ?? {}) as Json;
        row['pressSeen'] = r.layout !== undefined;
        row['pressAnswer'] = r.pressAnswer;
        row['blurs'] = blurs;
        row['remounted'] = el('timeline.layers') !== listAtStart;
        row['aborted'] = r.aborted === true;
        row['samples'] = r.samples;
        row['layout'] = r.layout;
        row['windowPlan'] = windowPlan;
        row['replayPlan'] = replay['plan'];
        const planOk = answered && windowPlan !== undefined && same(windowPlan, replay['plan']);
        const commands =
          ((windowPlan as Json | undefined)?.['commands'] as [string, Json][] | undefined) ?? [];
        const hits = c.command === null || commands.some(([name]) => name === c.command);
        const envelopes = (value?.['envelopes'] as Json[] | undefined) ?? [];
        const code = (e: Json) => (e['error'] as Json | undefined)?.['code'];
        // A refused case: every envelope answers the refusal (nothing committed).
        const committed = c.refused
          ? envelopes.length > 0 && envelopes.every((e) => e['status'] !== 'ok' && code(e) === c.refused)
          : envelopes.length > 0 && envelopes.every((e) => e['status'] === 'ok');
        const windowState = await state();
        // The same start: a document change undone; a UI change's state restored.
        const changedDocument = JSON.stringify(windowState.history) !== JSON.stringify(before.history);
        if (changedDocument) {
          await run('edit.undo', {});
        } else if (r.before) {
          // A UI change to the light table (no undo step): the window's new items are removed before the direct run.
          const items = ((await run('xsheet.lightTable.list', {}))['items'] as Json[] | undefined) ?? [];
          const added = items.slice(before.lightTable.length).map((i) => i['itemId']);
          if (added.length > 0) await run('xsheet.lightTable.remove', { itemIds: added });
          const cells = before.cells;
          const ids = Array.isArray(cells['elementIds']) ? (cells['elementIds'] as string[]) : [];
          // A cell range only (rows selected answer frame 0; the Timeline's selection below restores rows).
          const from = typeof cells['from'] === 'number' ? cells['from'] : 0;
          const rowsSelected = typeof cells['rowsSelected'] === 'number' ? cells['rowsSelected'] : 0;
          if (ids.length > 0 && from >= 1 && rowsSelected === 0)
            await run('cell.select', { elementIds: ids, from, to: cells['to'] });
          await run('edit.selection.set', { context: 'timeline', ids: r.before.timelineIds });
          if (r.before.element)
            await run('app.context.set', { elementId: r.before.element, frame: r.before.frame });
          const range = r.before.range;
          await run(
            'timeline.playbackRange.set',
            range['mode'] === 'free'
              ? { mode: 'free', start: range['start'], end: range['end'] }
              : { mode: 'auto' },
          );
        }
        for (const [name, params] of commands) {
          if (c.refused) {
            const env = await engine.run(name, params).done;
            row['directError'] = env.status === 'ok' ? null : (env.error?.code ?? 'error');
          } else await run(name, params);
        }
        if (c.then) await run('edit.delete', { context: 'timeline' });
        const directState = await state();
        row['planEqual'] = planOk;
        row['hitsTheGesture'] = hits;
        row['committed'] = committed;
        row['stateEqual'] = same(windowState, directState);
        if (row['stateEqual'] !== true) row['difference'] = { window: windowState, direct: directState };
        row['ok'] = planOk && hits && committed && row['stateEqual'] === true;
        if (c.then) {
          // The key changed the document (a placement went), and the elements it must keep are still rows.
          const shown = ((windowState.rows['rows'] as Json[] | undefined) ?? []).map((x) => x['elementId']);
          const missing = c.then.kept.filter((n) => !shown.includes(caseIds[n] ?? ''));
          row['keyChangedDocument'] = changedDocument;
          row['keptElements'] = missing.length === 0 ? true : { missing };
          row['ok'] = row['ok'] === true && changedDocument && missing.length === 0;
        }
        if (c.refused) {
          row['refused'] = c.refused;
          row['unchanged'] = !changedDocument && same(before.history, windowState.history);
          row['ok'] = row['ok'] === true && row['directError'] === c.refused && row['unchanged'] === true;
        }
      }
    } catch (e: unknown) {
      row['ok'] = false;
      row['error'] = e instanceof Error ? e.message : String(e);
    }
    window.removeEventListener('blur', onBlurAll);
    for (const t of ['pointercancel', 'lostpointercapture', 'dragstart'])
      document.removeEventListener(t, onAny, true);
    row['events'] = seen;
    row['selectedTextAtStart'] = selectedAtStart;
    rows.push(row);
    // A preference the case set is put back (the sample document's reopening keeps preferences).
    for (const [command, params] of c.teardown?.(caseIds) ?? []) {
      await run(command, params).catch(() => undefined);
    }
    if (external) shared.__ttTimingCheck = { ...(shared.__ttTimingCheck ?? {}), done: index };
    rec = null;
  }
  // M8 C8.1b: the sound element editor's window-only gestures, after the Timeline's (`soundEditorCheck.ts`).
  rows.push(...(await runSoundEditorCases(host, { external, only, firstIndex: CASES.length })));
  const failed = rows.filter((r) => r['ok'] !== true).map((r) => r['name']);
  await host.timingCheckReport({ ok: failed.length === 0, platform, external, rows, failed });
  return true;
}

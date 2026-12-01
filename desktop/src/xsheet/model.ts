// The Exposure Sheet panel's read model (M5 C5.2b; reviews/M5-design-xsheet-view.md section 2): the kernel's answers,
// checked, never trusted as typed. A parser answers null for an answer of the wrong shape, so the grid keeps what it
// last drew; an entry of the wrong shape inside a good answer is left out.

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v);
const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const str = (v: unknown): v is string => typeof v === 'string';
const bool = (v: unknown): v is boolean => typeof v === 'boolean';

/** Where a run continues outside the read window. */
export type Continues = 'before' | 'after' | 'both' | null;

/** An exposed run of a drawing, image, annotation or media column (a media column's names its media item). */
export interface SheetRun {
  readonly drawing: string;
  readonly drawingId: string;
  readonly from: number;
  readonly to: number;
  readonly continues: Continues;
}

/** A sound column's clip in the window. */
export interface SheetClip {
  readonly clipId: string;
  readonly file: string;
  readonly from: number;
  readonly to: number;
  readonly continues: Continues;
}

/** One column of `xsheet.exposures.get` (04 §17.2). */
export interface SheetColumn {
  readonly elementId: string;
  readonly name: string;
  readonly elementType: string;
  readonly visible: boolean;
  readonly runs: readonly SheetRun[];
  readonly notes: ReadonlyMap<number, string>;
  readonly clips: readonly SheetClip[];
  readonly mouths: readonly { readonly mouth: string; readonly from: number; readonly to: number }[];
}

/** The exposure-sheet object of a frame window. */
export interface SheetAnswer {
  readonly sceneId: string;
  readonly rev: number;
  readonly sceneLength: number;
  readonly from: number;
  readonly to: number;
  /** Every column in Exposure Sheet order (the hidden ones included: `visible` says which the sheet shows). */
  readonly columns: readonly SheetColumn[];
}

function continues(v: unknown): Continues {
  return v === 'before' || v === 'after' || v === 'both' ? v : null;
}

function run(v: unknown): SheetRun | null {
  if (!isObj(v) || !str(v['drawing']) || !str(v['drawingId']) || !num(v['from']) || !num(v['to']))
    return null;
  return {
    drawing: v['drawing'],
    drawingId: v['drawingId'],
    from: v['from'],
    to: v['to'],
    continues: continues(v['continues']),
  };
}

function clip(v: unknown): SheetClip | null {
  if (!isObj(v) || !str(v['clipId']) || !str(v['file']) || !num(v['from']) || !num(v['to'])) return null;
  return {
    clipId: v['clipId'],
    file: v['file'],
    from: v['from'],
    to: v['to'],
    continues: continues(v['continues']),
  };
}

function column(v: unknown): SheetColumn | null {
  if (!isObj(v) || !str(v['elementId']) || !str(v['name']) || !str(v['elementType']) || !bool(v['visible'])) {
    return null;
  }
  const list = (x: unknown): unknown[] => (Array.isArray(x) ? x : []);
  const notes = new Map<number, string>();
  for (const n of list(v['notes'])) {
    if (isObj(n) && num(n['frame']) && str(n['text'])) notes.set(n['frame'], n['text']);
  }
  const mouths = list(v['mouths'])
    .filter(isObj)
    .filter((m) => str(m['mouth']) && num(m['from']) && num(m['to']))
    .map((m) => ({ mouth: m['mouth'] as string, from: m['from'] as number, to: m['to'] as number }));
  return {
    elementId: v['elementId'],
    name: v['name'],
    elementType: v['elementType'],
    visible: v['visible'],
    runs: list(v['exposures'])
      .map(run)
      .filter((r): r is SheetRun => r !== null),
    notes,
    clips: list(v['clips'])
      .map(clip)
      .filter((c): c is SheetClip => c !== null),
    mouths,
  };
}

/** `xsheet.exposures.get`'s answer. */
export function parseSheet(v: unknown): SheetAnswer | null {
  if (
    !isObj(v) ||
    !str(v['sceneId']) ||
    !num(v['rev']) ||
    !num(v['sceneLength']) ||
    !num(v['from']) ||
    !num(v['to']) ||
    !Array.isArray(v['columns'])
  ) {
    return null;
  }
  return {
    sceneId: v['sceneId'],
    rev: v['rev'],
    sceneLength: v['sceneLength'],
    from: v['from'],
    to: v['to'],
    columns: v['columns'].map(column).filter((c): c is SheetColumn => c !== null),
  };
}

/** What a cell shows (04 §12.3): the run's drawing at its first frame, the hold below it, or blank. */
export type CellText =
  | { readonly kind: 'blank' }
  | { readonly kind: 'label'; readonly text: string }
  | { readonly kind: 'hold'; readonly text: string };

/**
 * The text of one cell. `exposureText` repeats the drawing's name in held cells (12.4), else a hold line; `elementNames`
 * prefixes the element's name (`<element>-<drawing>`).
 */
export function cellText(
  col: SheetColumn,
  frame: number,
  options: { readonly exposureText: boolean; readonly elementNames: boolean },
): CellText {
  const r = col.runs.find((x) => frame >= x.from && frame <= x.to);
  if (!r) return { kind: 'blank' };
  const name = options.elementNames ? `${col.name}-${r.drawing}` : r.drawing;
  const first = frame === r.from && r.continues !== 'before' && r.continues !== 'both';
  if (first) return { kind: 'label', text: name };
  return options.exposureText ? { kind: 'label', text: name } : { kind: 'hold', text: name };
}

/** The view state the window follows (`xsheet_view_read`, `shell.xsheetView`). */
export interface XsheetView {
  readonly thumbnails: boolean;
  readonly exposureText: boolean;
  readonly elementNames: boolean;
  readonly notes: boolean;
  readonly elementList: boolean;
  readonly lightTable: boolean;
  readonly toolbar: boolean;
  readonly columnWidths: ReadonlyMap<string, number>;
}

export function parseXsheetView(v: unknown): XsheetView | null {
  const o: Obj = isObj(v) ? v : {};
  const b = (k: string) => o[k] === true;
  if (typeof o['thumbnails'] !== 'boolean') return null;
  const widths = new Map<string, number>();
  const cw = o['columnWidths'];
  for (const [k, w] of Object.entries(isObj(cw) ? cw : {})) {
    if (typeof w === 'number' && Number.isFinite(w)) widths.set(k, w);
  }
  return {
    thumbnails: b('thumbnails'),
    exposureText: b('exposureText'),
    elementNames: b('elementNames'),
    notes: b('notes'),
    elementList: b('elementList'),
    lightTable: b('lightTable'),
    toolbar: b('toolbar'),
    columnWidths: widths,
  };
}

/** What a column header shows of its element (04 §12.2): the colour marker, the note, the composite role. */
export interface HeaderFacts {
  readonly marker: string;
  readonly note: string;
  readonly role: string;
}

/** `element.get`'s answer as a header shows it. */
export function parseHeaderFacts(v: unknown): HeaderFacts | null {
  if (!isObj(v) || !str(v['effectiveMarkerColour'])) return null;
  return {
    marker: v['effectiveMarkerColour'],
    note: str(v['note']) ? v['note'] : '',
    role: str(v['role']) ? v['role'] : 'normal',
  };
}

/** A column type's letter in its header (04 §12.2's type icon): D, I, M, S, A. */
export const TYPE_LETTER: Readonly<Record<string, string>> = {
  drawing: 'D',
  image: 'I',
  media: 'M',
  sound: 'S',
  annotation: 'A',
};

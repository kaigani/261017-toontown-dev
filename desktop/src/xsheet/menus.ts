// The Exposure Sheet's context menus (04 §12.8; reviews/M5-design-xsheet-view.md section 5), as data for the shared
// `ContextMenu` (D-60, D-66): the cell context per column type, the column-header context and the grid's empty area.
// Each item is a command reference with the clicked cells' parameters; its availability, check state and disabled
// reason come from the kernel (O-10), so a command a later checkpoint owns shows that owner (the deferred list, or the
// kernel's "arrives with"). Items that collect a value name the dialog they open (`dialog`) or the editor (`editor`);
// the reference stays their availability and their parity binding. `menus.test.ts` holds these models against 04
// §12.8's tables, transcribed item by item (as E-47 did for the Timeline).
import type { MenuCommand, MenuGroup } from '../shell/contextMenuModel';
import { cellDialogCommand, type CellDialog, type CellDialogItem } from './cellDialogs';
import type { SheetColumn, XsheetView } from './model';

/** A sheet menu item: a command reference, or one that opens a dialog or the in-cell editor first. */
export type SheetItem = MenuCommand & {
  readonly dialog?: CellDialogItem;
  /** Change Label: the in-cell editor on the clicked cell (13.13). */
  readonly editor?: { readonly elementId: string; readonly frame: number };
};

export interface SheetGroup extends MenuGroup {
  readonly items: readonly SheetItem[];
}

/** The cells a cell context acts on: the selection when the clicked cell is in it, else the clicked cell. */
export interface CellTarget {
  readonly elementIds: readonly string[];
  readonly from: number;
  readonly to: number;
  /** The clicked cell. */
  readonly elementId: string;
  readonly frame: number;
  /** Whether `from`-`to` is the sheet's selection (the clicked cell is in it), not the clicked cell alone. */
  readonly selected?: boolean;
}

/** 07 line 280: the sheet's Play plays only the placement under the cell, from the start of the selection within it, or
 *  from the placement's start when nothing within it is selected; on a blank cell it is disabled with its reason
 *  (C81B-R1S-01, C81B-R1L-02: it sent the element, so the element's other placements played too). */
function playItem(t: CellTarget, clip: { clipId: string; from: number; to: number } | undefined): SheetItem {
  const item = { id: 'xsheet.cell.play', label: 'Play', command: 'sound.play' };
  if (!clip) return { ...item, params: {}, unavailable: 'No sound under this cell' };
  const within = t.selected === true && t.from <= clip.to && t.to >= clip.from;
  return {
    ...item,
    params: within
      ? { placementId: clip.clipId, fromFrame: Math.max(t.from, clip.from) }
      : { placementId: clip.clipId },
  };
}

/** The drawing at the clicked cell, with its lock (read from the bank when the menu opens). */
export interface CellDrawing {
  readonly id: string;
  readonly name: string;
  readonly locked: boolean;
}

const DRAWING_LIKE = new Set(['drawing', 'annotation']);

function dialogItem(id: string, label: string, dialog: CellDialog, t: CellTarget): SheetItem {
  const item: CellDialogItem = { id, label, dialog, elementIds: t.elementIds, from: t.from, to: t.to };
  return { id, label, ...cellDialogCommand(item), dialog: item };
}

/** The exposure group (13.1 to 13.5): drawing, annotation, image and media columns. */
function exposureGroup(t: CellTarget): SheetGroup {
  const range = { elementIds: [...t.elementIds], from: t.from, to: t.to };
  return {
    label: 'Exposure',
    items: [
      { id: 'xsheet.cell.addExposure', label: 'Add Exposure', command: 'cell.exposure.add', params: range },
      {
        id: 'xsheet.cell.removeExposure',
        label: 'Remove Exposure',
        command: 'cell.exposure.remove',
        params: range,
      },
      ...([1, 2, 3] as const).map((n) => ({
        id: `xsheet.cell.exposure${String(n)}`,
        label: `Set Exposure to ${String(n)}`,
        command: 'cell.exposure.set',
        params: { ...range, length: n },
      })),
      dialogItem('xsheet.cell.exposureN', 'Set Exposure to N…', 'exposureN', t),
      dialogItem('xsheet.cell.extend', 'Extend Exposure…', 'extend', t),
    ],
  };
}

/** The cells group (13.6 to 13.10); sound columns have no cycle or columnate (13.20). */
function cellsGroup(t: CellTarget, cycles: boolean): SheetGroup {
  const at = { elementIds: [...t.elementIds], frame: t.from };
  return {
    label: 'Cells',
    items: [
      dialogItem('xsheet.cell.insertCells', 'Insert Cells…', 'insertCells', t),
      { id: 'xsheet.cell.insertBlank', label: 'Insert Blank Cell', command: 'cell.blank.add', params: at },
      { id: 'xsheet.cell.deleteBlank', label: 'Delete Blank Cell', command: 'cell.blank.remove', params: at },
      ...(cycles
        ? [
            dialogItem('xsheet.cell.cycle', 'Create Cycle…', 'cycle', t),
            dialogItem('xsheet.cell.columnate', 'Columnate…', 'columnate', t),
          ]
        : []),
    ],
  };
}

/** Cut, Copy, Paste and Delete: the `edit.*` forms in the sheet's context (E-5, E-17, E-55). */
function editGroup(t?: CellTarget): SheetGroup {
  const ctx = { context: 'xsheet' };
  return {
    items: [
      { id: 'xsheet.cell.cut', label: 'Cut', command: 'edit.cut', params: ctx },
      { id: 'xsheet.cell.copy', label: 'Copy', command: 'edit.copy', params: ctx },
      { id: 'xsheet.cell.paste', label: 'Paste', command: 'edit.paste', params: ctx },
      ...(t ? [pasteAsNewDrawings('xsheet.cell.pasteNewDrawings', t.elementId, t.from)] : []),
      { id: 'xsheet.cell.delete', label: 'Delete', command: 'edit.delete', params: ctx },
    ],
  };
}

/** Paste as New Drawings (04 §13.16; drawing, image and annotation cells, 13.20; ruling E-80): the copied cells as new
 *  drawings at the clicked cell. No `edit.*` form has this mode, so the window sends the cell form; the kernel's
 *  availability enables it only with cells on the clipboard, and its refusal is the disabled item's reason. */
export function pasteAsNewDrawings(id: string, elementId: string, frame: number) {
  return {
    id,
    label: 'Paste as New Drawings',
    command: 'cell.clipboard.apply',
    params: { elementId, frame, mode: 'newDrawings' },
  };
}

/** The drawing group of drawing, annotation and image columns (13.11 to 13.15, 13.18, the cell note). */
function drawingGroup(col: SheetColumn, t: CellTarget, d: CellDrawing | null): SheetGroup {
  const ids = d ? [d.id] : [];
  const drawingLike = DRAWING_LIKE.has(col.elementType);
  const image = col.elementType === 'image';
  return {
    label: image ? 'Image' : 'Drawing',
    items: [
      ...(drawingLike
        ? [
            {
              id: 'xsheet.cell.duplicateDrawing',
              label: 'Duplicate Drawing',
              command: 'cell.drawing.duplicate',
              params: { elementId: t.elementId, from: t.from, to: t.to },
            },
            {
              id: 'xsheet.cell.clearDrawing',
              label: 'Clear Drawing',
              command: 'element.drawingContent.delete',
              params: { drawingIds: ids },
            },
            {
              id: 'xsheet.cell.lock',
              label: d?.locked ? 'Unlock Drawing' : 'Lock Drawing',
              command: 'element.drawingLock.set',
              params: { drawingIds: ids, locked: !(d?.locked ?? false) },
            },
          ]
        : []),
      {
        id: 'xsheet.cell.changeLabel',
        label: 'Change Label',
        command: 'cell.label.set',
        // The item opens the in-cell editor, which sends the typed name (to the selection, E-82 item 1). Its
        // availability is asked of a reference the kernel can judge: the clicked cell keeping the drawing it shows (the
        // same locks and prechecks, no change), or for a blank cell a name with `createMissing` (a dry run creates
        // nothing). Without a name the kernel refused the reference and the item was never enabled (M5 C5.2b round 1).
        params: {
          elementIds: [t.elementId],
          from: t.frame,
          to: t.frame,
          ...(d ? { drawingId: d.id } : { drawing: '1', createMissing: true }),
        },
        editor: { elementId: t.elementId, frame: t.frame },
      },
      dialogItem(
        'xsheet.cell.renameDrawing',
        image ? 'Rename Image…' : 'Rename Drawing…',
        'renameDrawing',
        t,
      ),
      dialogItem('xsheet.cell.note', 'Set Cell Note…', 'cellNote', t),
      {
        id: 'xsheet.cell.lightTable',
        label: 'Send to Static Light Table',
        command: 'xsheet.lightTable.add',
        // The selection's drawings when the clicked cell is in a range, else the clicked cell's (13.18).
        params:
          t.from === t.to && t.elementIds.length === 1
            ? { items: [{ elementId: t.elementId, frame: t.frame }] }
            : {},
      },
    ],
  };
}

/** The imports a column type offers (09; their owners come from the deferred list or the kernel). */
function importGroup(type: string, t: CellTarget): SheetGroup | null {
  const at = { elementId: t.elementId, frame: t.frame };
  if (DRAWING_LIKE.has(type)) {
    return {
      label: 'Import',
      items: [
        { id: 'xsheet.cell.importArtwork', label: 'Import Artwork…', command: 'import.file.run', params: {} },
        {
          id: 'xsheet.cell.vectorize',
          label: 'Import and Vectorize…',
          command: 'draw.vectorize.run',
          params: {},
        },
        { id: 'xsheet.cell.capture', label: 'Capture from Device…', command: '', owner: 'M10 C10.2' },
        { id: 'xsheet.cell.scanner', label: 'Import from Scanner…', command: '', owner: 'M10 C10.2' },
      ],
    };
  }
  if (type === 'image') {
    return {
      label: 'Import',
      items: [
        {
          id: 'xsheet.cell.importMovie',
          label: 'Import Movie as Image Sequence…',
          command: 'import.movie.run',
          params: {},
        },
        { id: 'xsheet.cell.importImages', label: 'Import Images…', command: 'import.file.run', params: {} },
        { id: 'xsheet.cell.capture', label: 'Capture from Device…', command: '', owner: 'M10 C10.2' },
        { id: 'xsheet.cell.scanner', label: 'Import from Scanner…', command: '', owner: 'M10 C10.2' },
        {
          id: 'xsheet.cell.convertToVector',
          label: 'Convert to Vector…',
          command: 'draw.vectorize.run',
          params: { elementId: t.elementId },
        },
      ],
    };
  }
  if (type === 'sound') {
    return {
      label: 'Import',
      items: [{ id: 'xsheet.cell.importSound', label: 'Import Sound…', command: 'sound.import', params: at }],
    };
  }
  return null;
}

/** The cell context of a column (04 §12.8's table, by column type). */
export function sheetCellMenu(
  col: SheetColumn,
  t: CellTarget,
  drawing: CellDrawing | null,
  lipSyncShown = false,
): SheetGroup[] {
  const type = col.elementType;
  const imports = importGroup(type, t);
  if (type === 'sound') {
    const el = { elementId: t.elementId };
    const clip = col.clips.find((c) => t.frame >= c.from && t.frame <= c.to);
    return [
      ...(imports ? [imports] : []),
      cellsGroup(t, false),
      {
        label: 'Sound',
        items: [
          // 07 §7.2: the placement under the cell (none: the command lacks `placementId` and is disabled).
          {
            id: 'xsheet.cell.selectSound',
            label: 'Select Whole Sound',
            command: 'sound.range.select',
            params: clip ? { placementId: clip.clipId, mode: 'whole', frame: t.frame } : {},
          },
          {
            id: 'xsheet.cell.selectToStart',
            label: 'Select to Sound Start',
            command: 'sound.range.select',
            params: clip ? { placementId: clip.clipId, mode: 'fromStart', frame: t.frame } : {},
          },
          {
            id: 'xsheet.cell.selectToEnd',
            label: 'Select to Sound End',
            command: 'sound.range.select',
            params: clip ? { placementId: clip.clipId, mode: 'toEnd', frame: t.frame } : {},
          },
          playItem(t, clip),
          { id: 'xsheet.cell.stop', label: 'Stop', command: 'sound.stop', params: {} },
          {
            id: 'xsheet.cell.deleteSound',
            label: 'Delete Sound',
            command: 'sound.placement.remove',
            params: clip ? { placementId: clip.clipId } : {},
          },
          {
            id: 'xsheet.cell.lipSync',
            label: lipSyncShown ? 'Hide Lip-sync' : 'Show Lip-sync',
            command: 'lipsync.display.set',
            params: { elementId: t.elementId, enabled: !lipSyncShown },
          },
          {
            id: 'xsheet.cell.recomputeLipSync',
            label: 'Recompute Lip-sync',
            command: 'lipsync.detect',
            params: el,
          },
          ...(lipSyncShown
            ? (['A', 'B', 'C', 'D', 'E', 'F', 'G', 'X'] as const).map((m) => ({
                id: `xsheet.cell.mouth${m}`,
                label: `Mouth ${m}`,
                command: 'lipsync.mouth.set',
                params: { elementId: t.elementId, startFrame: t.frame, mouth: m },
              }))
            : []),
        ],
      },
      editGroup(),
    ];
  }
  const groups: SheetGroup[] = [];
  if (imports) groups.push(imports);
  groups.push(exposureGroup(t), cellsGroup(t, true));
  if (type === 'media') {
    groups.push({
      label: 'Media',
      items: [
        // E-75: disabled with owner M8 C8.3 while the natural length is unknown (the kernel's `command.disabled`).
        {
          id: 'xsheet.cell.resetMedia',
          label: 'Reset Media',
          command: 'element.mediaLength.set',
          params: { elementId: t.elementId },
        },
        { id: 'xsheet.cell.play', label: 'Play', command: 'sound.play', params: { elementId: t.elementId } },
        { id: 'xsheet.cell.stop', label: 'Stop', command: 'sound.stop', params: {} },
      ],
    });
  } else {
    groups.push(drawingGroup(col, t, drawing));
  }
  // Media cells have no Paste as New Drawings (13.20).
  groups.push(editGroup(type === 'media' ? undefined : t));
  return groups;
}

/** The column-header context (04 §12.8): arrange, visibility, colours, cut and copy of the element, clone, duplicate
 *  (not for sound), delete, rename, note, send to the static light table; sound adds Edit Sound and, with lip-sync
 *  shown, Modify Lip-sync Mapping. */
export function sheetHeaderMenu(col: SheetColumn, currentFrame: number, lipSyncShown = false): SheetGroup[] {
  const id = col.elementId;
  const ids = { elementIds: [id] };
  const sound = col.elementType === 'sound';
  return [
    {
      label: 'Arrange',
      items: (
        [
          ['front', 'Bring to Front'],
          ['forward', 'Bring Forward'],
          ['backward', 'Send Backward'],
          ['back', 'Send to Back'],
        ] as const
      ).map(([to, label]) => ({
        id: `xsheet.header.arrange.${to}`,
        label,
        command: 'element.order.move',
        params: { ...ids, to, order: 'timeline' },
      })),
    },
    {
      label: 'Visibility',
      items: [
        {
          id: 'xsheet.header.hide',
          label: 'Hide',
          command: 'element.visibility.set',
          params: { ...ids, scope: 'xsheet', visible: false },
        },
        {
          id: 'xsheet.header.showAll',
          label: 'Show All',
          command: 'element.visibility.set',
          params: { scope: 'xsheet', visible: true, apply: 'all' },
        },
        {
          id: 'xsheet.header.hideOthers',
          label: 'Hide All Others',
          command: 'element.visibility.set',
          params: { ...ids, scope: 'xsheet', visible: false, apply: 'others' },
        },
      ],
    },
    {
      label: 'Colour',
      items: [
        {
          id: 'xsheet.header.markerColour',
          label: 'Marker Colour…',
          command: 'element.colour.set',
          params: ids,
        },
        {
          id: 'xsheet.header.defaultColour',
          label: 'Default Colour',
          command: 'element.colour.set',
          params: { ...ids, marker: '' },
        },
      ],
    },
    {
      items: [
        // 04 §12.8: cut and copy of the whole element. The header click selects the element (`element.select`, the
        // rows' selection), and the edit context whose selection that is takes whole elements: `timeline` (the
        // `xsheet` context turns a selected column into its cells, 13.16's cell copy).
        { id: 'xsheet.header.cut', label: 'Cut', command: 'edit.cut', params: { context: 'timeline' } },
        { id: 'xsheet.header.copy', label: 'Copy', command: 'edit.copy', params: { context: 'timeline' } },
        { id: 'xsheet.header.clone', label: 'Clone', command: 'element.clone', params: { elementId: id } },
        ...(sound
          ? []
          : [
              {
                id: 'xsheet.header.duplicate',
                label: 'Duplicate',
                command: 'element.duplicate',
                params: ids,
              },
            ]),
        { id: 'xsheet.header.delete', label: 'Delete', command: 'element.delete', params: ids },
        { id: 'xsheet.header.rename', label: 'Rename', command: 'element.rename', params: { elementId: id } },
        {
          id: 'xsheet.header.note',
          label: 'Set Element Note…',
          command: 'element.note.set',
          params: { elementId: id },
        },
        {
          id: 'xsheet.header.lightTable',
          label: 'Send to Static Light Table',
          command: 'xsheet.lightTable.add',
          params: { items: [{ elementId: id, frame: currentFrame }] },
        },
      ],
    },
    {
      // 06 line 138: an effect from the sheet, at least a Drop Shadow, at the kernel's own place (ruling G-47 item 6).
      label: 'Add',
      items: [
        {
          id: 'xsheet.header.add.dropShadow',
          label: 'Add Drop Shadow',
          command: 'element.create',
          params: { type: 'dropShadow' },
        },
      ],
    },
    ...(sound
      ? [
          {
            label: 'Sound',
            items: [
              {
                id: 'xsheet.header.editSound',
                label: 'Edit Sound',
                command: 'sound.editor.open',
                params: { elementId: id },
              },
              ...(lipSyncShown
                ? [
                    {
                      id: 'xsheet.header.lipSyncMapping',
                      label: 'Modify Lip-sync Mapping',
                      command: 'lipsync.panel.open',
                      params: { soundElementId: id },
                    },
                  ]
                : []),
            ],
          },
        ]
      : []),
  ];
}

/** The grid's empty area (04 §12.8): add the five cell-based types, the display options with their states (12.4),
 *  Reset Column Width, Import File. */
export function sheetGridMenu(view: XsheetView | null): SheetGroup[] {
  const v = (k: 'thumbnails' | 'exposureText' | 'elementNames' | 'notes') => view?.[k] ?? k === 'notes';
  const option = (k: 'thumbnails' | 'exposureText' | 'elementNames' | 'notes', label: string): SheetItem => ({
    id: `xsheet.grid.${k}`,
    label,
    command: 'xsheet.display.set',
    params: { [k]: !v(k) },
    check: true,
  });
  return [
    {
      label: 'Add',
      items: (
        [
          ['drawing', 'Add Drawing Element'],
          ['image', 'Add Image Element'],
          ['sound', 'Add Sound Element'],
          ['media', 'Add Media Element'],
          ['annotation', 'Add Annotation Element'],
          ['dropShadow', 'Add Drop Shadow'],
        ] as const
      ).map(([type, label]) => ({
        id: `xsheet.grid.add.${type}`,
        label,
        command: 'element.create',
        params: { type },
      })),
    },
    {
      label: 'Display',
      items: [
        option('thumbnails', 'Thumbnails'),
        option('exposureText', 'Exposure'),
        option('elementNames', 'Element Name'),
        option('notes', 'Notes'),
        {
          id: 'xsheet.grid.resetWidths',
          label: 'Reset Column Width',
          command: 'xsheet.columnWidth.set',
          params: { reset: true },
        },
      ],
    },
    {
      items: [{ id: 'xsheet.grid.import', label: 'Import File…', command: 'import.file.run', params: {} }],
    },
  ];
}

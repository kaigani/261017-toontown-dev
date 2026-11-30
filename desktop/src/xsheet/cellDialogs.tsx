// The cell dialogs of both views (04 §13; reviews/M5-C5.2-plan.md §10; reviews/M5-design-xsheet-view.md section 5), on
// the shared modal manager (D-44, D-49): Set Exposure to N, Extend Exposure, Insert Cells, Create Cycle, Columnate,
// Rename Drawing and the cell note. Each collects what its command needs and answers the completed reference; Cancel
// answers nothing and nothing is sent. A typed name or note goes through `submit` (ruling E-53: the kernel decides; a
// refusal keeps the dialog open). Every number is the window's one numeric field (D-61). Each title is written where
// the dialog opens, so the D-44 inventory finds every dialog.
import type { DialogsApi } from '../shell/dialogsApi';
import type { CompletedRef, SubmitTyped } from '../timeline/dialogOpen';
import { NumberDialog, TextDialog } from '../timeline/dialogs';
import { ColumnateDialog, InsertCellsDialog } from './cellDialogViews';

/** The dialogs a cell context opens. */
export type CellDialog =
  'exposureN' | 'extend' | 'insertCells' | 'cycle' | 'columnate' | 'renameDrawing' | 'cellNote';

/** A cell context's dialog item and the cells it acts on (the selection when the clicked cell is in it). */
export interface CellDialogItem {
  readonly id: string;
  readonly label: string;
  readonly dialog: CellDialog;
  readonly elementIds: readonly string[];
  readonly from: number;
  readonly to: number;
}

/** What the dialogs prefill from (read when the menu opened, or when the dialog opens). */
export interface CellDialogContext {
  /** The length of the exposure at the clicked cell (13.4's default), when it exposes a drawing. */
  readonly exposureLength: number | null;
  readonly currentFrame: number;
  /** The drawing at the clicked cell, with its id, when there is one. */
  readonly drawing: { readonly id: string; readonly name: string } | null;
  /** The element type of the clicked column (`image`: the rename dialog says "image", 13.14). */
  readonly elementType: string;
  /** The cell's note, when it has one (Update Cell Note, R1S-05). */
  readonly note: string;
  /** The drawings at the first and last selected cells (Columnate's defaults). */
  readonly firstDrawing: string | null;
  readonly lastDrawing: string | null;
  /** The element's drawing bank in bank order (Columnate's pickers), read when the dialog opens. */
  bank(): Promise<readonly string[]>;
  /** A view that does not hold the cells (the Timeline) reads the exposure at the clicked cell and the drawings at the
   *  first and last selected cells when the dialog opens: the defaults of 13.4 and 13.10. */
  readRun?(): Promise<{
    readonly length: number | null;
    readonly first: string | null;
    readonly last: string | null;
  } | null>;
}

/** The reference a dialog item completes (its menu item's availability is asked of it). */
export function cellDialogCommand(d: CellDialogItem): { command: string; params: Record<string, unknown> } {
  const first = d.elementIds[0] ?? '';
  const range = { elementIds: [...d.elementIds], from: d.from, to: d.to };
  switch (d.dialog) {
    case 'exposureN':
      return { command: 'cell.exposure.set', params: range };
    case 'extend':
      return { command: 'cell.fill.apply', params: { elementIds: [...d.elementIds], frame: d.from } };
    case 'insertCells':
      return { command: 'cell.range.add', params: { elementIds: [...d.elementIds], frame: d.from } };
    case 'cycle':
      return { command: 'cell.cycle.create', params: { elementId: first, from: d.from, to: d.to } };
    case 'columnate':
      return { command: 'cell.columnate.apply', params: { elementId: first, frame: d.from } };
    case 'renameDrawing':
      return { command: 'element.drawing.rename', params: {} };
    case 'cellNote':
      return { command: 'cell.note.set', params: { elementId: first, frame: d.from } };
  }
}

/** Opens a cell dialog; resolves with the reference to send, or null when cancelled or when the dialog sent its typed
 *  value itself through `submit` (E-53). */
export async function openCellDialog(
  dialogs: DialogsApi,
  item: CellDialogItem,
  ctx: CellDialogContext,
  submit: SubmitTyped,
): Promise<CompletedRef | null> {
  const ids = [...item.elementIds];
  const first = ids[0] ?? '';
  if (ctx.readRun && (item.dialog === 'exposureN' || item.dialog === 'columnate')) {
    const run = await ctx.readRun();
    ctx = {
      ...ctx,
      exposureLength: run?.length ?? ctx.exposureLength,
      firstDrawing: run?.first ?? ctx.firstDrawing,
      lastDrawing: run?.last ?? ctx.lastDrawing,
    };
  }
  switch (item.dialog) {
    case 'exposureN':
      return dialogs.open<CompletedRef>('Set Exposure', (close) => (
        <NumberDialog
          id="cellExposureN"
          title="Set Exposure"
          label="Frames"
          initial={ctx.exposureLength ?? 1}
          min={1}
          max={9999}
          command="cell.exposure.set"
          onDone={(n) => {
            close(
              n === null
                ? null
                : {
                    command: 'cell.exposure.set',
                    params: { elementIds: ids, from: item.from, to: item.to, length: n },
                  },
            );
          }}
        />
      ));
    case 'extend':
      return dialogs.open<CompletedRef>('Extend Exposure', (close) => (
        <NumberDialog
          id="cellExtend"
          title="Extend Exposure"
          label="To frame"
          initial={Math.max(item.from, ctx.currentFrame)}
          min={1}
          max={9999}
          command="cell.fill.apply"
          onDone={(n) => {
            close(
              n === null
                ? null
                : { command: 'cell.fill.apply', params: { elementIds: ids, frame: item.from, toFrame: n } },
            );
          }}
        />
      ));
    case 'insertCells':
      return dialogs.open<CompletedRef>('Insert Cells', (close) => (
        <InsertCellsDialog
          onDone={(v) => {
            close(
              v === null
                ? null
                : {
                    command: 'cell.range.add',
                    params: {
                      ...(v.all ? { allElements: true } : { elementIds: ids }),
                      frame: item.from,
                      count: v.count,
                      position: v.before ? 'before' : 'after',
                      named: v.named,
                    },
                  },
            );
          }}
        />
      ));
    case 'cycle':
      return dialogs.open<CompletedRef>('Create Cycle', (close) => (
        <NumberDialog
          id="cellCycle"
          title="Create Cycle"
          label="Number of cycles"
          initial={2}
          min={1}
          max={999}
          command="cell.cycle.create"
          onDone={(n) => {
            close(
              n === null
                ? null
                : {
                    command: 'cell.cycle.create',
                    params: { elementId: first, from: item.from, to: item.to, cycles: n },
                  },
            );
          }}
        />
      ));
    case 'columnate': {
      const bank = await ctx.bank();
      const firstName = ctx.firstDrawing ?? bank[0] ?? '';
      const lastName = ctx.lastDrawing ?? bank[bank.length - 1] ?? '';
      return dialogs.open<CompletedRef>('Columnate', (close) => (
        <ColumnateDialog
          bank={bank}
          first={firstName}
          last={lastName}
          each={ctx.exposureLength ?? 1}
          onDone={(v) => {
            if (v === null) {
              close(null);
              return;
            }
            close({
              command: 'cell.columnate.apply',
              params: {
                elementId: first,
                frame: item.from,
                firstDrawing: v.firstDrawing,
                lastDrawing: v.lastDrawing,
                exposeEach: v.exposeEach,
                exposeLast: v.exposeLast,
                loopMode: v.loopMode,
                ...(v.loopMode === 'none' ? {} : { loops: v.loops }),
                ...(v.totalFrames === null ? {} : { totalFrames: v.totalFrames }),
                placement: v.placement,
              },
            });
          }}
        />
      ));
    }
    case 'renameDrawing': {
      const drawing = ctx.drawing;
      if (!drawing) return null;
      const image = ctx.elementType === 'image';
      const render = (title: string) =>
        function Rendered(close: (v: CompletedRef | null) => void) {
          return (
            <TextDialog
              id="cellRenameDrawing"
              title={title}
              label={image ? 'Image name' : 'Drawing name'}
              initial={drawing.name}
              command="element.drawing.rename"
              submit={(name) =>
                submit({ command: 'element.drawing.rename', params: { drawingId: drawing.id, name } })
              }
              onDone={() => {
                close(null);
              }}
            />
          );
        };
      // 13.14: for image elements the dialog says "image". Each title is written where its dialog opens (D-44).
      return image
        ? dialogs.open<CompletedRef>('Rename Image', render('Rename Image'))
        : dialogs.open<CompletedRef>('Rename Drawing', render('Rename Drawing'));
    }
    case 'cellNote': {
      // With a note, the action is Update Cell Note and the editor opens with its text (R1S-05, as the element note).
      const render = (title: string) =>
        function Rendered(close: (v: CompletedRef | null) => void) {
          return (
            <TextDialog
              id="cellNote"
              title={title}
              label="Note (empty removes it)"
              initial={ctx.note}
              command="cell.note.set"
              multiline
              submit={(text) =>
                submit({ command: 'cell.note.set', params: { elementId: first, frame: item.from, text } })
              }
              onDone={() => {
                close(null);
              }}
            />
          );
        };
      return ctx.note !== ''
        ? dialogs.open<CompletedRef>('Update Cell Note', render('Update Cell Note'))
        : dialogs.open<CompletedRef>('Set Cell Note', render('Set Cell Note'));
    }
  }
}

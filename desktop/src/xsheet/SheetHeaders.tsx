// The Exposure Sheet's column headers (04 §12.2; reviews/M5-design-xsheet-view.md sections 1 and 3): DOM, so each
// header, its name editor and its border are in the window tree with their references. Only the headers in view (with
// a margin of one) are rendered. A press on a header goes to the kernel's timing-gesture interpreter (the panel's
// handlers on the strip: click selects the element, a drag reorders); a double click renames in place (E-50, with E-53's
// rule; read on the strip, which holds the pointer capture, E-82 item 9); the border is a window-only drag that previews the width and sends one `xsheet.columnWidth.set` at release.
import { useEffect, useImperativeHandle, useRef, useState, type Ref } from 'react';

import { columnAt, columnBoxes, sheetWindow } from './geometry';
import { TYPE_LETTER, type HeaderFacts, type SheetColumn } from './model';
import { useRenderProbe } from '../state/renderProbe';

/** `#RRGGBBAA` as CSS (the kernel's colours carry alpha); transparent when unknown. */
function cssColour(c: string | undefined): string {
  if (!c || !/^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(c)) return 'transparent';
  return c;
}

/** The foreground / background indicator (04 §6.1: the composite role shows in the column header). */
function roleMark(role: string | undefined): string {
  return role === 'foreground' ? 'F' : role === 'background' ? 'B' : role === 'envelope' ? 'E' : '';
}

/** The widths `xsheet.columnWidth.set` accepts (spec A: 20 to 1000). */
export const WIDTH_MIN = 20;
export const WIDTH_MAX = 1000;
/** The border's grab zone in pixels each side of a header's right edge. */
const BORDER_GRAB = 3;

const clampWidth = (w: number) => Math.max(WIDTH_MIN, Math.min(WIDTH_MAX, Math.round(w)));

interface Renaming {
  readonly elementId: string;
  readonly text: string;
  readonly refusal?: string;
}

/** What the panel can ask of the headers: the rename editor a context item opens (E-50: one thing with the double
 *  click's). */
export interface SheetHeadersApi {
  rename(elementId: string): void;
}

export interface SheetHeadersProps {
  readonly apiRef?: Ref<SheetHeadersApi>;
  /** A header's context menu (the pointer's, or the keyboard's on the current column). */
  onHeaderMenu(e: React.MouseEvent<HTMLElement>, elementId: string): void;
  readonly columns: readonly SheetColumn[];
  readonly widths: readonly number[];
  readonly scrollLeft: number;
  readonly width: number;
  readonly height: number;
  readonly left: number;
  readonly currentElementId: string | null;
  /** The headers' facts read for the columns in view (the colour marker, the note, the role). */
  readonly facts?: ReadonlyMap<string, HeaderFacts>;
  /** A header drag in progress: the column it lands before. */
  readonly dropIndex: number | null;
  /** The strip's pointer handlers (the interpreter's `xsheetHeaders` surface). */
  readonly pointer: Readonly<Record<string, (e: React.PointerEvent<HTMLElement>) => void>>;
  /** Sends a typed name (E-53): null when taken, else the refusal's line. */
  rename(elementId: string, name: string): Promise<string | null>;
  /** The width being dragged (`null` when the drag ends), so the grid follows the preview. */
  previewWidth(drag: { readonly elementId: string; readonly width: number } | null): void;
  /** The release of a border drag: one command. */
  commitWidth(elementId: string, width: number): void;
}

export function SheetHeaders(p: SheetHeadersProps) {
  useRenderProbe('SheetHeaders');
  const boxes = columnBoxes(p.widths);
  const win = sheetWindow(
    { width: p.width, height: 1, scrollTop: 0, scrollLeft: p.scrollLeft },
    p.widths,
    false,
    1,
  );

  // ----- rename in place (E-50, E-53) ---------------------------------------------------------------------------------
  const [renaming, setRenaming] = useState<Renaming | null>(null);
  const renameNow = useRef<Renaming | null>(null);
  const putRenaming = (next: Renaming | null) => {
    renameNow.current = next;
    setRenaming(next);
  };
  const sending = useRef(false);
  const editor = useRef<HTMLInputElement | null>(null);
  useImperativeHandle(p.apiRef, () => ({
    rename: (elementId: string) => {
      const col = p.columns.find((c) => c.elementId === elementId);
      if (col) putRenaming({ elementId, text: col.name });
    },
  }));
  const renamingId = renaming?.elementId ?? null;
  useEffect(() => {
    if (renamingId !== null) editor.current?.select();
  }, [renamingId]);
  const endRename = (commit: boolean) => {
    const r = renameNow.current;
    if (!r) return;
    const col = p.columns.find((c) => c.elementId === r.elementId);
    if (!commit || !col || r.text === col.name) {
      putRenaming(null);
      return;
    }
    if (sending.current) return;
    sending.current = true;
    void p.rename(r.elementId, r.text).then((refused) => {
      sending.current = false;
      const now = renameNow.current;
      if (now?.elementId !== r.elementId) return;
      putRenaming(refused === null ? null : { ...now, refusal: refused });
    });
  };

  // ----- the border drag (window-only, one command at release) --------------------------------------------------------
  const drag = useRef<{ elementId: string; startX: number; startWidth: number; width: number } | null>(null);
  // The handlers read the column from the border's attributes (one set of handlers for every border).
  const borderOf = (e: React.PointerEvent<HTMLElement>) => {
    const elementId = e.currentTarget.dataset['elementId'] ?? '';
    const width = Number(e.currentTarget.dataset['width']);
    return { elementId, width: Number.isFinite(width) ? width : WIDTH_MIN };
  };
  const onBorderDown = (e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    // The border's own drag: the strip's interpreter press is not made.
    e.stopPropagation();
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // A synthetic event has no capturable pointer.
    }
    const b = borderOf(e);
    drag.current = { elementId: b.elementId, startX: e.clientX, startWidth: b.width, width: b.width };
    p.previewWidth({ elementId: b.elementId, width: b.width });
  };
  const onBorderMove = (e: React.PointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d) return;
    d.width = clampWidth(d.startWidth + e.clientX - d.startX);
    p.previewWidth({ elementId: d.elementId, width: d.width });
  };
  const onBorderUp = (e: React.PointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d) return;
    drag.current = null;
    const width = clampWidth(d.startWidth + e.clientX - d.startX);
    p.previewWidth(null);
    if (width !== d.startWidth) p.commitWidth(d.elementId, width);
  };
  const onBorderLost = () => {
    if (!drag.current) return;
    drag.current = null;
    p.previewWidth(null);
  };

  // Rename in place by a double click (04 lines 817, 1251; E-50; ruling E-82 item 9). The strip's pointer handler
  // captures the pointer at each press, so the browser sends the click and the double click to the strip, not to the
  // header under the pointer (the Timeline's layer list met the same in C5.1b, E-50): the header is the one under the
  // pointer, or the one the event came from when it reached a header itself.
  const onStripDoubleClick = (e: React.MouseEvent<HTMLElement>) => {
    const t = e.target;
    if (t instanceof HTMLElement && t.closest('input, .xsheet-header-border')) return;
    const own = t instanceof HTMLElement ? t.closest<HTMLElement>('.xsheet-header') : null;
    const fromHeader = own?.dataset['elementId'];
    const col =
      fromHeader !== undefined
        ? p.columns.find((c) => c.elementId === fromHeader)
        : p.columns[
            columnAt(p.widths, p.scrollLeft, e.clientX - e.currentTarget.getBoundingClientRect().left) ?? -1
          ];
    if (col) putRenaming({ elementId: col.elementId, text: col.name });
  };

  const dropBox = p.dropIndex === null ? null : (boxes[p.dropIndex] ?? null);
  const end = boxes[boxes.length - 1];
  const dropX =
    p.dropIndex === null ? null : (dropBox ? dropBox.x : end ? end.x + end.width : 0) - p.scrollLeft;

  const shown: React.ReactNode[] = [];
  for (let c = win.firstColumn; c <= win.lastColumn; c++) {
    const col = p.columns[c];
    const box = boxes[c];
    if (!col || !box) continue;
    const left = box.x - p.scrollLeft;
    const editing = renaming?.elementId === col.elementId ? renaming : null;
    shown.push(
      <div
        key={col.elementId}
        className={`xsheet-header${p.currentElementId === col.elementId ? ' current' : ''}`}
        data-element-id={col.elementId}
        data-tt-role="group"
        data-tt-id={`xsheet.header.${col.elementId}`}
        data-tt-label={col.name}
        data-tt-value={col.elementType}
        style={{
          position: 'absolute',
          left,
          top: 0,
          width: box.width,
          height: p.height,
          boxSizing: 'border-box',
        }}
        onContextMenu={(e) => {
          p.onHeaderMenu(e, col.elementId);
        }}
      >
        {/* 04 §12.2: the colour marker, the type icon, the foreground / background and annotation indicators, the
            note indicator (its text on hover). */}
        <span
          className="xsheet-header-marker"
          data-tt-role="text"
          data-tt-id={`xsheet.header.${col.elementId}.marker`}
          data-tt-value={p.facts?.get(col.elementId)?.marker ?? ''}
          style={{
            position: 'absolute',
            left: 0,
            top: 0,
            width: 3,
            height: '100%',
            background: cssColour(p.facts?.get(col.elementId)?.marker),
          }}
        />
        <span
          className="xsheet-header-type"
          data-tt-role="text"
          data-tt-id={`xsheet.header.${col.elementId}.type`}
          data-tt-value={col.elementType}
          title={col.elementType}
        >
          {TYPE_LETTER[col.elementType] ?? '?'}
        </span>{' '}
        {roleMark(p.facts?.get(col.elementId)?.role) ? (
          <span
            className="xsheet-header-role"
            data-tt-role="text"
            data-tt-id={`xsheet.header.${col.elementId}.role`}
            data-tt-value={p.facts?.get(col.elementId)?.role ?? ''}
            title={p.facts?.get(col.elementId)?.role ?? ''}
          >
            {roleMark(p.facts?.get(col.elementId)?.role)}
          </span>
        ) : null}
        {(p.facts?.get(col.elementId)?.note ?? '') !== '' ? (
          <span
            className="xsheet-header-note"
            data-tt-role="text"
            data-tt-id={`xsheet.header.${col.elementId}.note`}
            data-tt-value={p.facts?.get(col.elementId)?.note ?? ''}
            title={p.facts?.get(col.elementId)?.note ?? ''}
          >
            ✎
          </span>
        ) : null}
        {editing ? (
          <input
            ref={editor}
            className="xsheet-header-rename"
            value={editing.text}
            aria-label="Element name"
            {...(editing.refusal !== undefined
              ? { 'aria-invalid': true, title: editing.refusal, 'data-tt-problem': editing.refusal }
              : {})}
            data-tt-role="textField"
            data-tt-id={`xsheet.header.${col.elementId}.name`}
            data-tt-command="element.rename"
            data-tt-params={JSON.stringify({ elementId: col.elementId })}
            style={{ width: '100%', height: '100%', boxSizing: 'border-box', userSelect: 'text' }}
            onPointerDown={(e) => {
              e.stopPropagation();
            }}
            onChange={(e) => {
              const now = renameNow.current;
              if (now) putRenaming({ ...now, text: e.currentTarget.value });
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') endRename(true);
              if (e.key === 'Escape') endRename(false);
              e.stopPropagation();
            }}
            onBlur={() => {
              endRename(true);
            }}
          />
        ) : (
          <span
            className="xsheet-header-name"
            data-tt-role="text"
            data-tt-id={`xsheet.header.${col.elementId}.label`}
          >
            {col.name}
          </span>
        )}
        <div
          className="xsheet-header-border"
          data-tt-id={`xsheet.header.${col.elementId}.border`}
          style={{
            position: 'absolute',
            top: 0,
            right: -BORDER_GRAB,
            width: BORDER_GRAB * 2,
            height: '100%',
            cursor: 'col-resize',
            touchAction: 'none',
            zIndex: 1,
          }}
          data-element-id={col.elementId}
          data-width={box.width}
          onPointerDown={onBorderDown}
          onPointerMove={onBorderMove}
          onPointerUp={onBorderUp}
          onLostPointerCapture={onBorderLost}
        />
      </div>,
    );
  }

  return (
    <div
      className="xsheet-headers"
      data-tt-role="list"
      data-tt-id="xsheet.headers"
      style={{
        position: 'absolute',
        left: p.left,
        top: 0,
        width: p.width,
        height: p.height,
        overflow: 'hidden',
        touchAction: 'none',
      }}
      {...p.pointer}
      onDoubleClick={onStripDoubleClick}
    >
      {shown}
      {dropX !== null ? (
        <div
          className="xsheet-header-drop"
          data-tt-id="xsheet.headers.drop"
          style={{ position: 'absolute', left: dropX - 1, top: 0, width: 2, height: '100%' }}
        />
      ) : null}
    </div>
  );
}

// The Exposure Sheet's element list panel (04 §12.6; M5 C5.2b): the scene's cell-based elements in Exposure Sheet order
// (the hidden ones included) with name and a visibility control (`element.visibility.set {scope: "xsheet"}`, 10.2).
// Selecting an item selects the element (`element.select`); dragging an item to another place reorders the columns, a
// window-only drag that sends one `element.order.set {order: "xsheet"}` with the complete order at release (one undo
// step). It shows what the sheet read (`xsheet.exposures.get`'s columns), so it reads nothing of its own.
import { useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import type { SheetColumn } from './model';

const ITEM_HEIGHT = 22;

/** The order after moving `from` to `to` (indices in `ids`). */
function moved(ids: readonly string[], from: number, to: number): string[] {
  const out = [...ids];
  const [x] = out.splice(from, 1);
  if (x !== undefined) out.splice(Math.max(0, Math.min(out.length, to)), 0, x);
  return out;
}

export function ElementListPanel(props: {
  readonly columns: readonly SheetColumn[];
  readonly selectedIds: readonly string[];
  readonly width: number;
}) {
  const actions = useActions();
  const press = useRef<{ index: number; y: number } | null>(null);
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);
  const ids = props.columns.map((c) => c.elementId);
  const at = (p: { index: number; y: number }, y: number) =>
    Math.max(0, Math.min(ids.length - 1, p.index + Math.round((y - p.y) / ITEM_HEIGHT)));

  return (
    <div
      className="xsheet-element-list"
      data-tt-role="list"
      data-tt-id="xsheet.elementListPanel"
      data-tt-label="Element list"
      style={{ width: props.width, height: '100%', overflowY: 'auto', boxSizing: 'border-box' }}
    >
      {props.columns.map((c, i) => (
        <div
          key={c.elementId}
          role="option"
          aria-selected={props.selectedIds.includes(c.elementId)}
          className={props.selectedIds.includes(c.elementId) ? 'selected' : undefined}
          data-tt-role="listitem"
          data-tt-id={`xsheet.elementList.${c.elementId}`}
          data-tt-label={c.name}
          data-tt-command="element.select"
          data-tt-params={JSON.stringify({ elementIds: [c.elementId] })}
          data-index={i}
          style={{
            height: ITEM_HEIGHT,
            display: 'flex',
            alignItems: 'center',
            gap: 4,
            touchAction: 'none',
            ...(drag?.from === i ? { opacity: 0.6 } : {}),
          }}
          onPointerDown={(e) => {
            if (e.button !== 0) return;
            try {
              e.currentTarget.setPointerCapture(e.pointerId);
            } catch {
              // A synthetic event has no capturable pointer.
            }
            press.current = { index: Number(e.currentTarget.dataset['index']), y: e.clientY };
          }}
          onPointerMove={(e) => {
            const p = press.current;
            if (p) setDrag({ from: p.index, to: at(p, e.clientY) });
          }}
          onPointerUp={(e) => {
            const p = press.current;
            press.current = null;
            setDrag(null);
            if (!p) return;
            const to = at(p, e.clientY);
            const id = ids[p.index];
            if (to !== p.index) {
              void actions.run('element.order.set', { order: 'xsheet', elementIds: moved(ids, p.index, to) });
            } else if (id) {
              void actions.run('element.select', { elementIds: [id] });
            }
          }}
          onLostPointerCapture={() => {
            press.current = null;
            setDrag(null);
          }}
        >
          <input
            type="checkbox"
            checked={c.visible}
            aria-label={`Show ${c.name} in the Exposure Sheet`}
            data-tt-role="checkbox"
            data-tt-id={`xsheet.elementList.${c.elementId}.visible`}
            data-tt-command="element.visibility.set"
            data-tt-params={JSON.stringify({
              elementIds: [c.elementId],
              scope: 'xsheet',
              visible: !c.visible,
            })}
            onPointerDown={(e) => {
              e.stopPropagation();
            }}
            onChange={() => {
              void actions.run('element.visibility.set', {
                elementIds: [c.elementId],
                scope: 'xsheet',
                visible: !c.visible,
              });
            }}
          />
          <span data-tt-role="text" data-tt-id={`xsheet.elementList.${c.elementId}.name`}>
            {c.name}
          </span>
        </div>
      ))}
    </div>
  );
}

// The Exposure Sheet's element list panel (04 §12.6; M5 C5.2b): the scene's cell-based elements in Exposure Sheet order
// (the hidden ones included) with name and a visibility control (`element.visibility.set {scope: "xsheet"}`, 10.2).
// Selecting an item selects the element (`element.select`); dragging an item to another place reorders the columns, a
// window-only drag that sends one `element.order.set {order: "xsheet"}` with the complete order at release (one undo
// step). The item is fixed by id at the press, with the order shown then; the order is read again at the release and a
// drag whose order changed meanwhile is refused (ruling E-82 item 4, `windowDrag.ts`). It shows what the sheet read
// (`xsheet.exposures.get`'s columns), so it reads nothing else of its own.
import { useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import { useMessages } from '../shell/messagesApi';
import { useShell } from '../state/context';
import { parseSheet, type SheetColumn } from './model';
import { changedMeanwhile, moved, sameOrder } from './windowDrag';
import { useRenderProbe } from '../state/renderProbe';

const ITEM_HEIGHT = 22;

export function ElementListPanel(props: {
  readonly columns: readonly SheetColumn[];
  readonly selectedIds: readonly string[];
  readonly width: number;
}) {
  useRenderProbe('ElementListPanel');
  const actions = useActions();
  const messages = useMessages();
  const { engine } = useShell();
  /** The press: the item by id, its place and the order shown then (E-82 item 4). */
  const press = useRef<{ id: string; index: number; y: number; order: readonly string[] } | null>(null);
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
            const index = Number(e.currentTarget.dataset['index']);
            const id = ids[index];
            if (id === undefined) return;
            press.current = { id, index, y: e.clientY, order: ids };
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
            if (to === p.index) {
              void actions.run('element.select', { elementIds: [p.id] });
              return;
            }
            // The order as the kernel has it now: changed since the press (an agent reordered, an element went), the
            // drag is refused and nothing is sent; else the complete order with the pressed item moved.
            void engine
              .run('xsheet.exposures.get', { from: 1, to: 1 })
              .done.then((env) => {
                const now = (env.status === 'ok' ? parseSheet(env.result)?.columns : undefined)?.map(
                  (c) => c.elementId,
                );
                if (!now || !sameOrder(now, p.order) || now[p.index] !== p.id) {
                  changedMeanwhile(messages, 'element.order.set');
                  return;
                }
                void actions.run('element.order.set', {
                  order: 'xsheet',
                  elementIds: moved(now, p.index, to),
                });
              })
              .catch(() => undefined);
          }}
          onLostPointerCapture={() => {
            // The pointer capture lost during the drag: an order changed under it reorders the keyed items, which
            // loses the capture before any release (ruling E-86 item 1): the refusal is said here too.
            const p = press.current;
            press.current = null;
            setDrag(null);
            if (p && !sameOrder(ids, p.order)) changedMeanwhile(messages, 'element.order.set');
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

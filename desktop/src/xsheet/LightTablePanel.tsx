// The static light table panel (04 §15; M5 C5.2b; ruling E-57: one panel, in the Exposure Sheet, sending the
// `xsheet.lightTable.*` family): an ordered list of items in stacking order, each with a visibility control, an
// over/under control and the label `<drawing> in <element>`. Dragging an item reorders it (a window-only drag, one
// `xsheet.lightTable.move` at release); the item and empty-panel contexts hold 15.4's commands. Read with the C5.1b
// discipline: a read gate, the subscription made once per engine, a read again after `xsheet.lightTable.changed` or a
// project change.
import { useCallback, useEffect, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import { ContextMenu } from '../shell/ContextMenu';
import { menuAt, type MenuAt, type MenuGroup } from '../shell/contextMenuModel';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { lightTableItemMenu, lightTablePanelMenu, parseLightTable, type LightItem } from './lightTableModel';

const REREAD = new Set(['xsheet.lightTable.changed', 'doc.changed', 'project.opened', 'project.closed']);
/** An item row's height (the drag's drop index). */
const ITEM_HEIGHT = 24;

export function LightTablePanel(props: { readonly width: number }) {
  const { engine } = useShell();
  const actions = useActions();
  const [items, setItems] = useState<readonly LightItem[]>([]);
  const [menu, setMenu] = useState<{ at: MenuAt; id: string; groups: readonly MenuGroup[] } | null>(null);
  const [drag, setDrag] = useState<{ itemId: string; index: number } | null>(null);
  const press = useRef<{ itemId: string; y: number; from: number } | null>(null);
  const gate = useReadGate();

  const read = useCallback(() => {
    const live = gate();
    void engine
      .run('xsheet.lightTable.list', {})
      .done.then((env) => {
        if (live() && env.status === 'ok') setItems(parseLightTable(env.result));
      })
      .catch(() => undefined);
  }, [engine, gate]);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        if (REREAD.has(e.name)) reader.current();
      })
      .then((u) => {
        if (stopped) u();
        else {
          off = u;
          reader.current();
        }
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);

  const onItemDown = (e: React.PointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    const itemId = e.currentTarget.dataset['itemId'] ?? '';
    const from = items.findIndex((i) => i.itemId === itemId);
    if (from < 0) return;
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // A synthetic event has no capturable pointer.
    }
    press.current = { itemId, y: e.clientY, from };
  };
  const onItemMove = (e: React.PointerEvent<HTMLElement>) => {
    const p = press.current;
    if (!p) return;
    const index = Math.max(
      0,
      Math.min(items.length - 1, p.from + Math.round((e.clientY - p.y) / ITEM_HEIGHT)),
    );
    setDrag({ itemId: p.itemId, index });
  };
  const onItemUp = (e: React.PointerEvent<HTMLElement>) => {
    const p = press.current;
    press.current = null;
    setDrag(null);
    if (!p) return;
    const index = Math.max(
      0,
      Math.min(items.length - 1, p.from + Math.round((e.clientY - p.y) / ITEM_HEIGHT)),
    );
    if (index !== p.from) void actions.run('xsheet.lightTable.move', { itemId: p.itemId, index });
  };
  const onItemLost = () => {
    press.current = null;
    setDrag(null);
  };

  return (
    <div
      className="xsheet-light-table"
      data-tt-role="list"
      data-tt-id="xsheet.lightTable"
      data-tt-label="Static light table"
      style={{
        width: props.width,
        height: '100%',
        overflowY: 'auto',
        boxSizing: 'border-box',
        position: 'relative',
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        setMenu({ at: menuAt(e), id: 'xsheet.lightTablePanelMenu', groups: lightTablePanelMenu() });
      }}
    >
      {items.length === 0 ? (
        <p data-tt-role="text" data-tt-id="xsheet.lightTable.empty">
          Send drawings here from the cell or column contexts.
        </p>
      ) : null}
      {items.map((it, i) => (
        <div
          key={it.itemId}
          className="xsheet-light-table-item"
          data-tt-role="group"
          data-tt-id={`xsheet.lightTable.${it.itemId}`}
          data-tt-label={it.label}
          data-item-id={it.itemId}
          style={{
            height: ITEM_HEIGHT,
            display: 'flex',
            alignItems: 'center',
            gap: 4,
            touchAction: 'none',
            ...(drag?.itemId === it.itemId ? { opacity: 0.6 } : {}),
          }}
          onPointerDown={onItemDown}
          onPointerMove={onItemMove}
          onPointerUp={onItemUp}
          onLostPointerCapture={onItemLost}
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            setMenu({ at: menuAt(e), id: 'xsheet.lightTableItemMenu', groups: lightTableItemMenu(it) });
          }}
        >
          <input
            type="checkbox"
            checked={it.visible}
            aria-label={`Show ${it.label}`}
            data-tt-role="checkbox"
            data-tt-id={`xsheet.lightTable.${it.itemId}.visible`}
            data-tt-command="xsheet.lightTable.set"
            data-tt-params={JSON.stringify({ itemIds: [it.itemId], visible: !it.visible })}
            onPointerDown={(e) => {
              e.stopPropagation();
            }}
            onChange={() => {
              void actions.run('xsheet.lightTable.set', { itemIds: [it.itemId], visible: !it.visible });
            }}
          />
          <button
            type="button"
            aria-label={it.placement === 'over' ? 'Over' : 'Under'}
            aria-pressed={it.placement === 'over'}
            data-tt-role="button"
            data-tt-id={`xsheet.lightTable.${it.itemId}.placement`}
            data-tt-command="xsheet.lightTable.set"
            data-tt-params={JSON.stringify({
              itemIds: [it.itemId],
              placement: it.placement === 'over' ? 'under' : 'over',
            })}
            onPointerDown={(e) => {
              e.stopPropagation();
            }}
            onClick={() => {
              void actions.run('xsheet.lightTable.set', {
                itemIds: [it.itemId],
                placement: it.placement === 'over' ? 'under' : 'over',
              });
            }}
          >
            {it.placement === 'over' ? 'Over' : 'Under'}
          </button>
          <span data-tt-role="text" data-tt-id={`xsheet.lightTable.${it.itemId}.label`}>
            {it.label}
          </span>
          {drag?.itemId === it.itemId && drag.index !== i ? (
            <span
              data-tt-role="text"
              data-tt-id="xsheet.lightTable.dropAt"
              data-tt-value={String(drag.index)}
            />
          ) : null}
        </div>
      ))}
      {menu && (
        <ContextMenu
          id={menu.id}
          label="Static light table"
          at={menu.at}
          groups={menu.groups}
          onClose={() => {
            setMenu(null);
          }}
        />
      )}
    </div>
  );
}

// The Colour panel's swatch list (03 §2.3; M7 design note 3 §3.3; ruling G-6): virtualised from the start, so a
// 10,000-swatch palette mounts in the time of its visible rows. Names shown: rows of chip and name. Names hidden: a
// wrapping grid of chips, the name as a tooltip. A click makes the swatch current; a double-click edits it; a drag
// moves it, sent once at the drop (`colour.swatch.move`); a drop on its own place is a click, as the Exposure Sheet's
// element list decides. The swatch dragged is fixed by its id at the press (the gesture rule, E-23): a list read again
// meanwhile moves that swatch or, when it is gone, nothing (ruling G-25 item 3); a release outside the list cancels
// (item 4). Arrows move the current swatch, Enter edits it, Delete deletes it. The swatch under the pointer is reported
// for its usage line (design note 3 §3.6).
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';

import type { Swatch } from './colourModel';
import { CELL_SIZE, chipStyle, UNMEASURED, visibleRange } from './swatchLayout';

export interface SwatchListProps {
  readonly swatches: readonly Swatch[];
  readonly currentId: string | null;
  readonly namesShown: boolean;
  readonly background: (s: Swatch) => string | null;
  readonly onChoose: (s: Swatch) => void;
  readonly onEdit: (s: Swatch) => void;
  readonly onMove: (s: Swatch, index: number) => void;
  /** Delete on the focused list: the current swatch goes, as the panel's button does it. */
  readonly onDelete: () => void;
  /** The swatch the pointer entered, or null when it left one. */
  readonly onHover?: (s: Swatch | null) => void;
}

export function SwatchList(props: SwatchListProps) {
  const { swatches, currentId, namesShown } = props;
  const box = useRef<HTMLDivElement | null>(null);
  const [size, setSize] = useState(UNMEASURED);
  const [scrollTop, setScrollTop] = useState(0);
  // The press: the swatch's id, the slot pressed, and whether the pointer has left that slot since.
  const press = useRef<{ colourId: string; slot: number; left: boolean } | null>(null);
  const [drag, setDrag] = useState<{ colourId: string; to: number | null } | null>(null);

  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const measure = () => {
      if (el.clientWidth > 0 && el.clientHeight > 0)
        setSize({ width: el.clientWidth, height: el.clientHeight });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => {
      ro.disconnect();
    };
  }, []);

  // A release anywhere ends the press: the pressed row may have left the list (deleted, scrolled out), and its own
  // release is then never delivered to it. After the row's handler, which React runs first.
  useEffect(() => {
    const end = () => {
      press.current = null;
      setDrag(null);
    };
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
    return () => {
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
    };
  }, []);

  const range = visibleRange(swatches.length, namesShown, size, scrollTop);
  /** The slot under a point, or null outside the list's rectangle (a list not laid out yet has none to leave). */
  const slotAt = (clientX: number, clientY: number): number | null => {
    const el = box.current;
    if (!el) return null;
    const r = el.getBoundingClientRect();
    if (
      r.width > 0 &&
      r.height > 0 &&
      (clientX < r.left || clientX >= r.right || clientY < r.top || clientY >= r.bottom)
    )
      return null;
    const row = Math.floor((clientY - r.top + el.scrollTop) / range.rowHeight);
    const col = namesShown ? 0 : Math.floor((clientX - r.left) / CELL_SIZE);
    const at = Math.max(0, row) * range.columns + Math.min(range.columns - 1, Math.max(0, col));
    return Math.min(swatches.length - 1, Math.max(0, at));
  };

  const currentIndex = swatches.findIndex((s) => s.colourId === currentId);
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = { ArrowDown: range.columns, ArrowUp: -range.columns, ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (step !== undefined && swatches.length > 0) {
      e.preventDefault();
      const next =
        swatches[Math.min(swatches.length - 1, Math.max(0, (currentIndex < 0 ? 0 : currentIndex) + step))];
      if (next && next.colourId !== currentId) props.onChoose(next);
      return;
    }
    const s = swatches[currentIndex];
    if (e.key === 'Enter' && s) {
      e.preventDefault();
      props.onEdit(s);
    }
    if (e.key === 'Delete' && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
      // The list's own key, also with nothing to delete: the drawing's selection is not what the person means here.
      e.preventDefault();
      if (s) props.onDelete();
    }
  };

  const items = [];
  for (let i = range.first; i < range.last; i++) {
    const s = swatches[i];
    if (!s) continue;
    const row = Math.floor(i / range.columns);
    const col = i % range.columns;
    const current = s.colourId === currentId;
    items.push(
      <div
        key={s.colourId}
        role="option"
        aria-selected={current}
        title={namesShown ? undefined : s.name}
        className={`swatch${current ? ' current' : ''}${drag?.to === i && drag.colourId !== s.colourId ? ' drop-target' : ''}`}
        style={{
          position: 'absolute',
          top: row * range.rowHeight,
          left: namesShown ? 0 : col * CELL_SIZE,
          height: range.rowHeight,
          width: namesShown ? '100%' : CELL_SIZE,
        }}
        data-index={i}
        data-tt-role="listItem"
        data-tt-id={`colour.swatch.${s.colourId}`}
        data-tt-label={s.name}
        data-tt-command="colour.current.set"
        data-tt-params={JSON.stringify({ colourId: s.colourId })}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          try {
            e.currentTarget.setPointerCapture(e.pointerId);
          } catch {
            // A synthetic event has no capturable pointer.
          }
          press.current = { colourId: s.colourId, slot: i, left: false };
        }}
        onPointerMove={(e) => {
          const p = press.current;
          if (!p) return;
          const to = slotAt(e.clientX, e.clientY);
          if (to !== p.slot) p.left = true;
          setDrag({ colourId: p.colourId, to });
        }}
        onPointerUp={(e) => {
          const p = press.current;
          press.current = null;
          setDrag(null);
          if (!p) return;
          const to = slotAt(e.clientX, e.clientY);
          const at = swatches.findIndex((x) => x.colourId === p.colourId);
          const moved = swatches[at];
          if (to === null || !moved) return;
          // A press and release on one slot is a click, also when the list changed under it.
          if (to === at || (to === p.slot && !p.left)) props.onChoose(moved);
          else props.onMove(moved, to);
        }}
        onPointerCancel={() => {
          press.current = null;
          setDrag(null);
        }}
        onDoubleClick={() => {
          props.onEdit(s);
        }}
        onPointerEnter={() => {
          props.onHover?.(s);
        }}
        onPointerLeave={() => {
          props.onHover?.(null);
        }}
      >
        <span className="chip" style={chipStyle(props.background(s))} />
        {namesShown && <span className="name">{s.name}</span>}
      </div>,
    );
  }

  return (
    <div
      ref={box}
      className={`swatch-list ${namesShown ? 'rows' : 'grid'}`}
      role="listbox"
      aria-label="Swatches"
      tabIndex={0}
      data-tt-role="list"
      data-tt-id="colour.swatches"
      onScroll={(e) => {
        setScrollTop(e.currentTarget.scrollTop);
      }}
      onKeyDown={onKeyDown}
    >
      <div style={{ position: 'relative', height: range.rows * range.rowHeight }}>{items}</div>
    </div>
  );
}

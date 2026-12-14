// The Colour panel's swatch list (03 §2.3; M7 design note 3 §3.3; ruling G-6): virtualised from the start, so a
// 10,000-swatch palette mounts in the time of its visible rows. Names shown: rows of chip and name. Names hidden: a
// wrapping grid of chips, the name as a tooltip. A click makes the swatch current; a double-click edits it; a drag
// moves it, sent once at the drop (`colour.swatch.move`); a drop on its own place is a click, as the Exposure Sheet's
// element list decides. Arrows move the current swatch, Enter edits. The swatch under the pointer is reported for its
// usage line (design note 3 §3.6).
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
  /** The swatch the pointer entered, or null when it left one. */
  readonly onHover?: (s: Swatch | null) => void;
}

export function SwatchList(props: SwatchListProps) {
  const { swatches, currentId, namesShown } = props;
  const box = useRef<HTMLDivElement | null>(null);
  const [size, setSize] = useState(UNMEASURED);
  const [scrollTop, setScrollTop] = useState(0);
  const press = useRef<{ index: number } | null>(null);
  const [drag, setDrag] = useState<{ from: number; to: number } | null>(null);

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

  const range = visibleRange(swatches.length, namesShown, size, scrollTop);
  const slotAt = (clientX: number, clientY: number): number => {
    const el = box.current;
    if (!el) return 0;
    const r = el.getBoundingClientRect();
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
        className={`swatch${current ? ' current' : ''}${drag?.to === i && drag.from !== i ? ' drop-target' : ''}`}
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
          press.current = { index: i };
        }}
        onPointerMove={(e) => {
          const p = press.current;
          if (p) setDrag({ from: p.index, to: slotAt(e.clientX, e.clientY) });
        }}
        onPointerUp={(e) => {
          const p = press.current;
          press.current = null;
          setDrag(null);
          if (!p) return;
          const to = slotAt(e.clientX, e.clientY);
          const moved = swatches[p.index];
          if (!moved) return;
          if (to === p.index) props.onChoose(moved);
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

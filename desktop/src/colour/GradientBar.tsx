// The colour editor's gradient bar (M7 design note 3 §4.3; 03 §6.4). Every gesture changes the pending value only:
// - a click on a stop selects it, and the colour controls then edit it;
// - a click on the strip just below the bar adds a stop with the gradient's colour there, and selects it;
// - a sideways drag of a stop moves it, clamped to 0-1, the list kept sorted;
// - a drag away from the bar removes the stop, unless only two remain (back over the bar, it returns).
// The stop is fixed at the press by its stable index; click or drag is decided by the kernel's click path (every point
// within the click slop of the press). Each move derives the value from the value at the press, so a held drag shows
// what its release leaves, and a cancelled one (Escape, a lost pointer) restores the value at the press. Keys on a
// focused stop: Left and Right move it by a hundredth (Shift: a tenth), Delete removes it.
import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent as ReactPointerEvent,
} from 'react';

import { isClickPath } from '../canvas/contour';
import {
  addStop,
  barBackground,
  barPosition,
  MAX_GRADIENT_STOPS,
  moveStop,
  removeStop,
  type EditValue,
  type Stop,
} from './editorModel';
import { chipStyle, colourChipStyle } from './swatchLayout';

/** How far beyond the bar (CSS pixels, above or below) a dragged stop is removed. */
export const REMOVE_PX = 24;

type Gradient = Extract<EditValue, { kind: 'gradient' }>;

interface Props {
  value: Gradient;
  /** The selected stop's index (the first stop when none is). */
  selected: number | null;
  disabled: boolean;
  /** Why it is disabled, when the person can do something about it (a solid colour). */
  disabledReason?: string | undefined;
  onSelect: (index: number | null) => void;
  onChange: (value: EditValue) => void;
}

interface Press {
  readonly index: number;
  readonly start: Gradient;
  readonly points: [number, number][];
}

export function GradientBar({ value, selected, disabled, disabledReason, onSelect, onChange }: Props) {
  const bar = useRef<HTMLDivElement | null>(null);
  const press = useRef<Press | null>(null);
  const shownSelected = value.stops.some((s) => s.index === selected)
    ? selected
    : (value.stops[0]?.index ?? null);
  const full = value.stops.length >= MAX_GRADIENT_STOPS;

  /** The bar's position under `x` (0-1), and whether `y` is away from the bar (its strip and stop row). */
  const place = (x: number, y: number) => {
    const r = bar.current?.getBoundingClientRect();
    if (!r || r.width <= 0) return { t: 0, away: false };
    return { t: (x - r.left) / r.width, away: y < r.top - REMOVE_PX || y > r.bottom + REMOVE_PX };
  };
  /** The value a drag of `p` to (x, y) leaves. */
  const dragged = (p: Press, x: number, y: number): EditValue => {
    const { t, away } = place(x, y);
    return (away ? removeStop(p.start, p.index) : null) ?? moveStop(p.start, p.index, t);
  };

  // Escape during a press cancels the drag, not the editor: caught on the window before the editor's own key handler
  // (a pressed button is not focused on every system).
  const escape = useRef<((e: globalThis.KeyboardEvent) => void) | null>(null);
  // A stop dragged away stays drawn, marked removed, until the release: its button keeps the pointer.
  const [ghost, setGhost] = useState<Stop | null>(null);
  const release = () => {
    press.current = null;
    setGhost(null);
    if (escape.current) window.removeEventListener('keydown', escape.current, true);
    escape.current = null;
  };
  const onStopDown = (e: ReactPointerEvent<HTMLButtonElement>, s: Stop) => {
    if (e.button !== 0 || disabled) return;
    release();
    escape.current = (k) => {
      if (k.key !== 'Escape') return;
      k.preventDefault();
      k.stopImmediatePropagation();
      cancel();
    };
    window.addEventListener('keydown', escape.current, true);
    try {
      e.currentTarget.setPointerCapture(e.pointerId);
    } catch {
      // A synthetic event has no capturable pointer.
    }
    press.current = { index: s.index, start: value, points: [[e.clientX, e.clientY]] };
  };
  const onStopMove = (e: ReactPointerEvent<HTMLButtonElement>) => {
    const p = press.current;
    if (!p) return;
    p.points.push([e.clientX, e.clientY]);
    if (isClickPath(p.points)) return;
    const v = dragged(p, e.clientX, e.clientY);
    onChange(v);
    const own = p.start.stops.find((s) => s.index === p.index);
    const gone = v.kind === 'gradient' && !v.stops.some((s) => s.index === p.index);
    setGhost(gone && own ? { ...own, position: barPosition(place(e.clientX, e.clientY).t) } : null);
  };
  const onStopUp = (e: ReactPointerEvent<HTMLButtonElement>) => {
    const p = press.current;
    release();
    if (!p) return;
    p.points.push([e.clientX, e.clientY]);
    if (isClickPath(p.points)) {
      onSelect(p.index);
      return;
    }
    const v = dragged(p, e.clientX, e.clientY);
    onChange(v);
    const kept = v.kind === 'gradient' && v.stops.some((s) => s.index === p.index);
    onSelect(kept ? p.index : null);
  };
  function cancel() {
    const p = press.current;
    release();
    if (p) onChange(p.start);
  }
  const onStopKey = (e: KeyboardEvent<HTMLButtonElement>, s: Stop) => {
    if (disabled || press.current) return;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
      e.preventDefault();
      const step = (e.shiftKey ? 0.1 : 0.01) * (e.key === 'ArrowLeft' ? -1 : 1);
      onChange(moveStop(value, s.index, s.position + step));
      onSelect(s.index);
    } else if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      const v = removeStop(value, s.index);
      if (v) {
        onChange(v);
        onSelect(null);
      }
    }
  };

  useEffect(
    () => () => {
      if (escape.current) window.removeEventListener('keydown', escape.current, true);
    },
    [],
  );
  const add = useRef<[number, number] | null>(null);
  // In index order, placed by position: a drag past another stop moves no button, so the dragged one keeps the pointer.
  const drawn = [
    ...value.stops,
    ...(ghost && !value.stops.some((s) => s.index === ghost.index) ? [ghost] : []),
  ].sort((a, b) => a.index - b.index);
  return (
    <div className="gradient-bar-named">
      <span className="colour-editor-model-name" aria-hidden="true">
        Gradient
      </span>
      <div
        ref={bar}
        className="gradient-bar"
        role="group"
        aria-label="Gradient"
        aria-disabled={disabled}
        data-tt-role="group"
        data-tt-id="colourEditor.gradientBar"
        title={disabledReason}
      >
        <div
          className="gradient-bar-strip"
          data-tt-role="image"
          data-tt-id="colourEditor.gradientBar.strip"
          style={chipStyle(barBackground(value.stops))}
        />
        <div
          className="gradient-bar-stops"
          role="button"
          data-tt-role="button"
          data-tt-id="colourEditor.gradientBar.add"
          data-tt-gui-only="geometry"
          aria-disabled={disabled || full}
          title={
            disabledReason ??
            (full
              ? `A gradient holds at most ${String(MAX_GRADIENT_STOPS)} stops.`
              : 'Click to add a stop with the colour there')
          }
          onPointerDown={(e) => {
            add.current = e.button === 0 && e.target === e.currentTarget ? [e.clientX, e.clientY] : null;
          }}
          onPointerUp={(e) => {
            const a = add.current;
            add.current = null;
            if (!a || disabled || e.target !== e.currentTarget || !isClickPath([a, [e.clientX, e.clientY]]))
              return;
            const r = addStop(value, place(e.clientX, e.clientY).t);
            if (!r) return;
            onChange(r.value);
            onSelect(r.index);
          }}
        >
          {drawn.map((s) => (
            <button
              key={s.index}
              type="button"
              className="gradient-bar-stop"
              data-tt-role="button"
              data-tt-id={`colourEditor.stop.${String(s.index)}`}
              data-tt-gui-only="geometry"
              data-tt-removed={s === ghost ? 'true' : undefined}
              aria-label={`Stop at ${String(Math.round(s.position * 100))}%`}
              aria-pressed={!disabled && shownSelected === s.index}
              disabled={disabled}
              title={disabledReason ?? `Stop at ${String(Math.round(s.position * 100))}%`}
              style={{ ...colourChipStyle(s.rgba), left: `${String(s.position * 100)}%` }}
              onPointerDown={(e) => {
                onStopDown(e, s);
              }}
              onPointerMove={onStopMove}
              onPointerUp={onStopUp}
              onPointerCancel={cancel}
              onLostPointerCapture={() => {
                if (press.current) cancel();
              }}
              onKeyDown={(e) => {
                onStopKey(e, s);
              }}
            />
          ))}
        </div>
      </div>
    </div>
  );
}

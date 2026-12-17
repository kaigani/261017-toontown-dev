// A swatch's usage line (M7 design note 3 §3.6): a pointer that rests on a swatch for USAGE_DELAY_MS asks
// `colour.usage.list {colourId}` once. The line says the count is running while the call runs (ruling G-12: the first
// call over a large project may take a few hundred milliseconds; it stays a query), then the count. Leaving the
// swatch, or reaching another, drops the line; a late answer for a swatch the pointer left is dropped by the read gate.
import { useCallback, useEffect, useRef, useState } from 'react';

import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { usageText, type Swatch } from './colourModel';

/** How long the pointer rests on a swatch before its uses are counted. */
export const USAGE_DELAY_MS = 600;

export interface SwatchUsage {
  /** The line under the list, or null when no swatch is rested on. */
  readonly line: string | null;
  /** The swatch under the pointer, or null when it left the list's swatches. */
  readonly hover: (s: Swatch | null) => void;
}

export function useSwatchUsage(): SwatchUsage {
  const { engine } = useShell();
  const gate = useReadGate();
  const [line, setLine] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const hovered = useRef<string | null>(null);

  useEffect(
    () => () => {
      if (timer.current !== null) clearTimeout(timer.current);
    },
    [],
  );

  const hover = useCallback(
    (s: Swatch | null) => {
      const id = s?.colourId ?? null;
      if (id === hovered.current) return;
      hovered.current = id;
      if (timer.current !== null) clearTimeout(timer.current);
      timer.current = null;
      // A new gate ticket: any answer still on its way for the swatch left is dropped.
      const live = gate();
      setLine(null);
      if (!s) return;
      timer.current = setTimeout(() => {
        timer.current = null;
        setLine(`Counting uses of ${s.name}…`);
        void engine
          .run('colour.usage.list', { colourId: s.colourId })
          .done.then((env) => {
            if (live()) setLine(env.status === 'ok' ? usageText(s.name, env.result) : null);
          })
          .catch(() => {
            if (live()) setLine(null);
          });
      }, USAGE_DELAY_MS);
    },
    [engine, gate],
  );

  // The swatch was the old project's, and so is the count on its way.
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        if (e.name === 'project.opened' || e.name === 'project.closed') hover(null);
      })
      .then((u) => {
        if (stopped) u();
        else off = u;
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, hover]);

  return { line, hover };
}

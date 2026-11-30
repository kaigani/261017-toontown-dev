// The Exposure Sheet panel (M5 C5.2b; reviews/M5-design-xsheet-view.md): the frame numbers, the column headers and the
// grid, virtualised in both directions, read from the kernel with the Timeline's read discipline (read gates, one heavy
// read in flight, the subscription made once per engine, reads only of what a notice changed).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { useShell, useSlice } from '../state/context';
import type { AppState } from '../state/types';
import { useReadGate } from '../state/readGate';
import { drawFrameNumbers, drawGrid, drawHeaders, type GridModel } from './draw';
import { LAYOUT, rowHeight, sheetWindow } from './geometry';
import { parseSheet, parseXsheetView, type SheetAnswer, type XsheetView } from './model';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

/** Events after which the sheet's cells are read again. */
const REREAD = new Set([
  'cell.exposures.changed',
  'element.state.changed',
  'element.drawing.changed',
  'doc.changed',
  'project.opened',
  'project.closed',
]);
/** Events after which the selection is read again. */
const SELECTION = new Set(['cell.selection.changed', 'app.state.changed']);

const HEADER_HEIGHT = 24;
const NUMBERS_WIDTH = 48;
/** Rows and columns read beyond the window in view, so a short scroll draws without waiting. */
const READ_MARGIN = 20;

export function ExposureSheetPanel() {
  const { engine } = useShell();
  const app = useSlice('appState') as AppState | null | undefined;
  const open = Boolean(app?.project);

  const [sheet, setSheet] = useState<SheetAnswer | null>(null);
  const [view, setView] = useState<XsheetView | null>(null);
  const [cells, setCells] = useState<GridModel['cells']>(null);
  const [current, setCurrent] = useState<{ elementId: string | null; frame: number }>({
    elementId: null,
    frame: 1,
  });
  const [scroll, setScroll] = useState({ top: 0, left: 0 });
  const [size, setSize] = useState({ width: 0, height: 0 });

  const sheetGate = useReadGate();
  const viewGate = useReadGate();
  const selGate = useReadGate();

  const gridRef = useRef<HTMLCanvasElement | null>(null);
  const headersRef = useRef<HTMLCanvasElement | null>(null);
  const numbersRef = useRef<HTMLCanvasElement | null>(null);
  const boxRef = useRef<HTMLDivElement | null>(null);

  const thumbnails = view?.thumbnails ?? false;
  const shown = useMemo(() => (sheet?.columns ?? []).filter((c) => c.visible), [sheet]);
  const widths = useMemo(
    () => shown.map((c) => view?.columnWidths.get(c.elementId) ?? LAYOUT.columnWidth),
    [shown, view],
  );

  // ----- reads ----------------------------------------------------------------------------------------------------------

  // The frames to read: the rows in view with a margin (the columns are all read: each answer lists every column).
  const win = sheetWindow(
    { width: size.width, height: size.height, scrollTop: scroll.top, scrollLeft: scroll.left },
    widths,
    thumbnails,
    READ_MARGIN,
  );
  const from = win.from;
  const to = win.to;

  // One sheet read in flight: a newer request makes the answer in flight stale (the read gate) and is sent when it
  // returns; only the newest waiting request is kept (the Timeline's rows discipline, C5.1b).
  const sheetFlight = useRef<{ busy: boolean; queued: (() => void) | null }>({ busy: false, queued: null });
  const readSheet = useCallback(() => {
    // No project, nothing to read (the Timeline's rule): the start screen sends no sheet read.
    if (!open) return;
    const flight = sheetFlight.current;
    const live = sheetGate();
    const send = () => {
      flight.busy = true;
      void engine
        .run('xsheet.exposures.get', { from, to, include: ['notes'] })
        .done.then((env) => {
          if (live()) setSheet(env.status === 'ok' ? parseSheet(env.result) : null);
        })
        .catch(() => undefined)
        .finally(() => {
          flight.busy = false;
          const next = flight.queued;
          flight.queued = null;
          next?.();
        });
    };
    if (flight.busy) flight.queued = send;
    else send();
  }, [engine, sheetGate, open, from, to]);

  const readView = useCallback(() => {
    const live = viewGate();
    void engine
      .xsheetViewRead()
      .then((v) => {
        if (live()) setView(parseXsheetView(v));
      })
      .catch(() => undefined);
  }, [engine, viewGate]);

  const readSelection = useCallback(() => {
    if (!open) return;
    const live = selGate();
    void engine
      .run('cell.selection.get', {})
      .done.then((env) => {
        if (!live() || env.status !== 'ok') return;
        const r = obj(env.result);
        const ids = Array.isArray(r['elementIds'])
          ? r['elementIds'].filter((x): x is string => typeof x === 'string')
          : [];
        const f = typeof r['from'] === 'number' ? r['from'] : 1;
        const t = typeof r['to'] === 'number' ? r['to'] : f;
        setCells(ids.length > 0 ? { elementIds: ids, from: f, to: t } : null);
        setCurrent({
          elementId: typeof r['currentElementId'] === 'string' ? r['currentElementId'] : null,
          frame: typeof r['currentFrame'] === 'number' ? r['currentFrame'] : 1,
        });
      })
      .catch(() => undefined);
  }, [engine, selGate, open]);

  // The newest readers, for the subscription made once per engine.
  const readers = useRef({ readSheet, readView, readSelection });
  useEffect(() => {
    readers.current = { readSheet, readView, readSelection };
  });

  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    const readAll = () => {
      readers.current.readView();
      readers.current.readSheet();
      readers.current.readSelection();
    };
    void engine
      .onEvent((e) => {
        // A project closed or opened: the cells and selection drawn are dropped, so a project never draws another's
        // while its own are read.
        if (e.name === 'project.closed' || e.name === 'project.opened') {
          setSheet(null);
          setCells(null);
        }
        if (e.name === 'shell.xsheetView') {
          const v = parseXsheetView(e.payload);
          if (v) setView(v);
        }
        if (REREAD.has(e.name)) readers.current.readSheet();
        if (SELECTION.has(e.name)) readers.current.readSelection();
        if (e.name === 'timeline.currentFrame.changed') {
          const f = obj(e.payload)['frame'];
          if (typeof f === 'number') setCurrent((c) => ({ ...c, frame: f }));
        }
      })
      .then((u) => {
        if (stopped) u();
        else {
          off = u;
          readAll();
        }
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);

  // A project opened, or the frames to read changed (a scroll past the read margin): the cells are read again.
  useEffect(() => {
    if (open) readSheet();
  }, [open, readSheet]);
  useEffect(() => {
    if (open) readSelection();
  }, [open, readSelection]);

  // ----- size and scroll ------------------------------------------------------------------------------------------------

  useEffect(() => {
    const el = boxRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return undefined;
    const ro = new ResizeObserver((entries) => {
      const r = entries[0]?.contentRect;
      if (r)
        setSize({
          width: Math.max(0, r.width - NUMBERS_WIDTH),
          height: Math.max(0, r.height - HEADER_HEIGHT),
        });
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
    };
  }, []);

  const onWheel = useCallback(
    (e: React.WheelEvent) => {
      const rh = rowHeight(thumbnails);
      const total = widths.reduce((a, w) => a + w, 0);
      setScroll((s) => ({
        top: Math.max(0, Math.min(99_999 * rh, s.top + e.deltaY)),
        left: Math.max(0, Math.min(Math.max(0, total - size.width), s.left + e.deltaX)),
      }));
    },
    [thumbnails, widths, size.width],
  );

  // ----- draw -----------------------------------------------------------------------------------------------------------

  const model: GridModel = useMemo(
    () => ({
      columns: shown,
      widths,
      display: {
        thumbnails,
        exposureText: view?.exposureText ?? false,
        elementNames: view?.elementNames ?? false,
        notes: view?.notes ?? true,
      },
      cells,
      currentElementId: current.elementId,
      currentFrame: current.frame,
      background: '#2b2b2b',
    }),
    [shown, widths, thumbnails, view, cells, current],
  );

  useEffect(() => {
    const ctx = gridRef.current?.getContext('2d');
    if (ctx)
      drawGrid(ctx, model, {
        width: size.width,
        height: size.height,
        scrollTop: scroll.top,
        scrollLeft: scroll.left,
      });
    const h = headersRef.current?.getContext('2d');
    if (h) drawHeaders(h, model, { width: size.width, height: HEADER_HEIGHT, scrollLeft: scroll.left });
    const n = numbersRef.current?.getContext('2d');
    if (n) drawFrameNumbers(n, model, { width: NUMBERS_WIDTH, height: size.height, scrollTop: scroll.top });
  }, [model, size, scroll]);

  if (!open) {
    return (
      <div className="panel-empty" data-tt-id="xsheet.empty">
        No project is open.
      </div>
    );
  }
  return (
    <div
      ref={boxRef}
      className="xsheet"
      data-tt-id="xsheet"
      onWheel={onWheel}
      style={{ position: 'relative', width: '100%', height: '100%', overflow: 'hidden' }}
    >
      <canvas
        ref={headersRef}
        data-tt-id="xsheet.headers"
        width={size.width}
        height={HEADER_HEIGHT}
        style={{ position: 'absolute', left: NUMBERS_WIDTH, top: 0 }}
      />
      <canvas
        ref={numbersRef}
        data-tt-id="xsheet.frames"
        width={NUMBERS_WIDTH}
        height={size.height}
        style={{ position: 'absolute', left: 0, top: HEADER_HEIGHT }}
      />
      <canvas
        ref={gridRef}
        data-tt-id="xsheet.grid"
        data-tt-columns={JSON.stringify(shown.map((c) => c.name))}
        data-tt-thumbnails={String(thumbnails)}
        data-tt-window={JSON.stringify({ from, to })}
        width={size.width}
        height={size.height}
        style={{ position: 'absolute', left: NUMBERS_WIDTH, top: HEADER_HEIGHT }}
      />
    </div>
  );
}

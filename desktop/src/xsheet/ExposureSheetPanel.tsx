// The Exposure Sheet panel (M5 C5.2b; reviews/M5-design-xsheet-view.md): the frame numbers, the column headers and the
// grid, virtualised in both directions, read from the kernel with the Timeline's read discipline (read gates, one heavy
// read in flight, the subscription made once per engine, reads only of what a notice changed). Every press, drag and
// release goes to the kernel's timing-gesture interpreter on the sheet's surfaces (E-7, E-10), as the Timeline's do;
// the window draws only a local preview in between. The arrow keys move the current cell (04 §12.5: up and down a frame,
// left and right an element); typing or a double click opens the in-cell editor (`cell.label.set {createMissing}`,
// E-54).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { TimingLayout, TimingSample } from '../ipc';
import { useActions } from '../shell/actionsApi';
import { ContextMenu } from '../shell/ContextMenu';
import { menuAt, type MenuAt, type MenuGroup } from '../shell/contextMenuModel';
import { useDialogs } from '../shell/dialogsApi';
import { openTimelineDialog } from '../timeline/dialogOpen';
import { parseDisplay } from '../timeline/model';
import { useMessages } from '../shell/messagesApi';
import { useWaveforms } from '../sound/waveforms';
import { useShell, useSlice, useStoreValue } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';
import { appMode, frameOnlyNotice, projectOpen, sceneName } from '../state/selectors';
import type { Binding } from '../state/types';
import { isMac, sequenceOf } from '../keys/sequence';
import { useReadGate, useReadQueue } from '../state/readGate';
import { modifiersOf, platformOf } from '../timeline/geometry';
import { TimelineGesture, type Preview } from '../timeline/gesture';
import { drawFrameNumbers, drawGrid, type GridModel } from './draw';
import { columnAt, columnBoxes, frameAt, LAYOUT, rowHeight, sheetWindow } from './geometry';
import { NO_TRAVEL, previewOf } from './gesture';
import { EdgeScroller } from './edgeScroll';
import { openCellDialog, type CellDialogItem } from './cellDialogs';
import { sheetCellMenu, sheetGridMenu, sheetHeaderMenu, type CellDrawing, type SheetGroup } from './menus';
import { ElementListPanel } from './ElementListPanel';
import { LightTablePanel } from './LightTablePanel';
import { SheetHeaders, type SheetHeadersApi } from './SheetHeaders';
import { SheetToolbar } from './SheetToolbar';
import {
  cellText,
  parseHeaderFacts,
  parseSheet,
  parseXsheetView,
  type HeaderFacts,
  type SheetAnswer,
  type XsheetView,
} from './model';
import { recordingHeld } from '../canvas/recordingHold';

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
/** Events after which the headers' facts are read again. */
const FACTS = new Set(['element.state.changed', 'element.drawing.changed', 'doc.changed', 'project.opened']);
/** Events after which the selection is read again. */
const SELECTION = new Set(['cell.selection.changed', 'app.state.changed']);

const HEADER_HEIGHT = 24;
const NUMBERS_WIDTH = 48;
/** Rows and columns read beyond the window in view, so a short scroll draws without waiting. */
const READ_MARGIN = 20;
/** The static light-table panel's width (04 §12.2: optional, right). */
const LIGHT_TABLE_WIDTH = 200;
/** The element list panel's width (04 §12.2: optional, left). */
const ELEMENT_LIST_WIDTH = 160;
const PLATFORM = platformOf(typeof navigator === 'undefined' ? '' : navigator.userAgent);

/** The arrow keys' steps of the current cell (04 §12.5): up and down a frame, left and right a shown column. */
const ARROWS: Readonly<Record<string, { readonly columns: number; readonly frames: number }>> = {
  ArrowUp: { columns: 0, frames: -1 },
  ArrowDown: { columns: 0, frames: 1 },
  ArrowLeft: { columns: -1, frames: 0 },
  ArrowRight: { columns: 1, frames: 0 },
};

/** The in-cell editor: the cell it edits and the text typed (with the kernel's refusal while it stays open). */
interface Editing {
  readonly elementId: string;
  readonly frame: number;
  /** The drawing the cell showed when the editor opened (unchanged text closes it without a command). */
  readonly before: string;
  readonly text: string;
  readonly refusal?: string;
}

export function ExposureSheetPanel() {
  const { engine } = useShell();
  const actions = useActions();
  const messages = useMessages();
  const dialogs = useDialogs();
  useRenderProbe('ExposureSheetPanel');
  const open = useStoreValue(projectOpen);
  const mode = useStoreValue(appMode);
  const scene = useStoreValue(sceneName);
  const keymap = (useSlice('keymap') as readonly Binding[] | undefined) ?? [];

  const [sheet, setSheet] = useState<SheetAnswer | null>(null);
  const [view, setView] = useState<XsheetView | null>(null);
  const [cells, setCells] = useState<GridModel['cells']>(null);
  const [current, setCurrent] = useState<{ elementId: string | null; frame: number }>({
    elementId: null,
    frame: 1,
  });
  const [scroll, setScroll] = useState({ top: 0, left: 0 });
  const [size, setSize] = useState({ width: 0, height: 0 });
  const [preview, setPreview] = useState<Preview | null>(null);
  const [facts, setFacts] = useState<ReadonlyMap<string, HeaderFacts>>(new Map());
  /** Thumbnails decoded for the drawings the window exposes (E-56), and how many are still being made. */
  const [thumbs, setThumbs] = useState<ReadonlyMap<string, CanvasImageSource>>(new Map());
  const [thumbsPending, setThumbsPending] = useState(0);
  const [thumbsTick, setThumbsTick] = useState(0);
  /** Each image held: its drawing's revision and the document change it was last confirmed at (E-56: an image belongs to
   *  its drawing's revision; rulings E-82 item 2, E-85 item 4). */
  const thumbRev = useRef(new Map<string, { rev: number; change: number }>());
  /** Document changes seen (an image not confirmed since the latest may be of an older drawing). */
  const docChanges = useRef(0);
  /** The locked drawings of the columns in view (04 §12.3's lock indicator), from their banks. */
  const [locked, setLocked] = useState<ReadonlySet<string>>(new Set());
  /** The frame column's labels (04 §11.4) and the preference changes they follow (E-6). */
  const [labels, setLabels] = useState<ReadonlyMap<number, string>>(new Map());
  const [prefsTick, setPrefsTick] = useState(0);
  const [factsTick, setFactsTick] = useState(0);
  /** The revision a committed gesture's preview holds until (D-53: until a read at that revision is drawn). */
  const [committed, setCommitted] = useState<number | null>(null);
  const [editing, setEditing] = useState<Editing | null>(null);
  // The editor's state as the handlers see it, set with the state in the same call: a blur that follows Escape or
  // Enter (the focus going back to the sheet, or the input removed) must see the editor closed, not the render before.
  const editNow = useRef<Editing | null>(null);
  const putEditing = (next: Editing | null) => {
    editNow.current = next;
    setEditing(next);
  };
  const editSending = useRef(false);

  const sheetGate = useReadGate();
  const viewGate = useReadGate();
  const selGate = useReadGate();
  // One read of the selection in flight at a time (ruling F-82 item 3): the current frame is part of it.
  const selQueue = useReadQueue();

  const gridRef = useRef<HTMLCanvasElement | null>(null);
  const numbersRef = useRef<HTMLCanvasElement | null>(null);
  const boxRef = useRef<HTMLDivElement | null>(null);

  const thumbnails = view?.thumbnails ?? false;
  const lightTableShown = view?.lightTable === true;
  const shown = useMemo(() => (sheet?.columns ?? []).filter((c) => c.visible), [sheet]);
  // A header border dragged: its width while the drag lasts, then the committed width until the view notice carries
  // it (the override holds only under the view it was set with; a refusal drops it).
  const [widthDrag, setWidthDrag] = useState<{
    readonly elementId: string;
    readonly width: number;
    readonly view: XsheetView | null;
  } | null>(null);
  const widths = useMemo(
    () =>
      shown.map((c) =>
        widthDrag?.elementId === c.elementId && widthDrag.view === view
          ? widthDrag.width
          : (view?.columnWidths.get(c.elementId) ?? LAYOUT.columnWidth),
      ),
    [shown, view, widthDrag],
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
  const sheetQueue = useReadQueue();
  const readSheet = useCallback(() => {
    // No project, nothing to read (the Timeline's rule): the start screen sends no sheet read.
    if (!open) return;
    const live = sheetGate();
    sheetQueue(() =>
      engine.run('xsheet.exposures.get', { from, to, include: ['notes'] }).done.then((env) => {
        if (live()) setSheet(env.status === 'ok' ? parseSheet(env.result) : null);
      }),
    );
  }, [engine, sheetGate, sheetQueue, open, from, to]);

  const readView = useCallback(() => {
    const live = viewGate();
    void engine
      .xsheetViewRead()
      .then((v) => {
        if (live()) setView(parseXsheetView(v));
      })
      .catch(() => undefined);
  }, [engine, viewGate]);

  const readSelection = useCallback((): Promise<void> => {
    if (!open) return Promise.resolve();
    const live = selGate();
    return engine
      .run('cell.selection.get', {})
      .done.then((env) => {
        if (!live() || env.status !== 'ok') return;
        const r = obj(env.result);
        const ids = Array.isArray(r['elementIds'])
          ? r['elementIds'].filter((x): x is string => typeof x === 'string')
          : [];
        const f = typeof r['from'] === 'number' ? r['from'] : 0;
        const t = typeof r['to'] === 'number' ? r['to'] : f;
        // No cells selected (`from` 0: the selection is the rows a header click selected, or nothing): typing then
        // changes no cell (ruling E-82 item 9).
        setCells(ids.length > 0 && f >= 1 ? { elementIds: ids, from: f, to: t } : null);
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
      selQueue(() => readers.current.readSelection());
    };
    void engine
      .onEvent((e) => {
        // A project closed or opened: the cells and selection drawn are dropped, so a project never draws another's
        // while its own are read.
        if (e.name === 'project.closed' || e.name === 'project.opened') {
          setSheet(null);
          setCells(null);
          // Another project, or this file opened again: the same drawing at the same revision may hold other content, and
          // the revisions start anywhere (ruling G-47 item 1). No image and no held preview is kept across it.
          thumbRev.current.clear();
          setThumbs(new Map());
          setThumbsTick((n) => n + 1);
          setPreview(null);
          setCommitted(null);
          // What was asked for in the old project is dropped: the view, the selection and the frame labels are asked for
          // again, as the cells are below.
          readers.current.readView();
          selQueue(() => readers.current.readSelection());
          setPrefsTick((n) => n + 1);
        }
        if (e.name === 'shell.xsheetView') {
          const v = parseXsheetView(e.payload);
          if (v) setView(v);
        }
        if (REREAD.has(e.name)) readers.current.readSheet();
        if (FACTS.has(e.name)) setFactsTick((n) => n + 1);
        // A ready notice, or any document change (a drawing edited has a new revision, its image is made again: E-56,
        // ruling E-82 item 2): the drawings in view are asked again; the kernel answers what it holds at their revisions.
        if (e.name === 'doc.changed') docChanges.current += 1;
        if (e.name === 'shell.thumbnailsReady' || e.name === 'doc.changed') setThumbsTick((n) => n + 1);
        if (e.name === 'prefs.changed') setPrefsTick((n) => n + 1);
        // A playback frame's notice is not read for (E-84 item 3): the current frame comes with
        // `timeline.currentFrame.changed` below.
        if (SELECTION.has(e.name) && !frameOnlyNotice(e.name, e.payload))
          selQueue(() => readers.current.readSelection());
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
  }, [engine, selQueue]);

  // A project opened, or the frames to read changed (a scroll past the read margin): the cells are read again.
  useEffect(() => {
    if (open) readSheet();
  }, [open, readSheet]);
  useEffect(() => {
    if (open) selQueue(readSelection);
  }, [open, selQueue, readSelection]);

  // ----- size and scroll ------------------------------------------------------------------------------------------------

  // Observed again when the sheet's box mounts (the panel shows "No project is open" until a project opens: an
  // observer made at the first mount would find no box and the sheet would never learn its size).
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
  }, [open]);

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

  // ----- the headers' facts (04 §12.2: marker, role, note), read for the columns in view -----------------------------
  const factsGate = useReadGate();
  const headerWindow = sheetWindow(
    { width: size.width, height: 1, scrollTop: 0, scrollLeft: scroll.left },
    widths,
    false,
    1,
  );
  const inViewKey = shown
    .slice(headerWindow.firstColumn, Math.max(headerWindow.firstColumn, headerWindow.lastColumn + 1))
    .map((c) => c.elementId)
    .join('|');
  useEffect(() => {
    if (!open || inViewKey === '') return;
    const live = factsGate();
    void Promise.all(
      inViewKey.split('|').map((elementId) =>
        engine
          .run('element.get', { elementId })
          .done.then((env) => [elementId, env.status === 'ok' ? parseHeaderFacts(env.result) : null] as const)
          .catch(() => [elementId, null] as const),
      ),
    ).then((pairs) => {
      if (!live()) return;
      const m = new Map<string, HeaderFacts>();
      for (const [id, f] of pairs) if (f) m.set(id, f);
      setFacts(m);
    });
  }, [open, engine, factsGate, inViewKey, factsTick]);
  const lockGate = useReadGate();
  useEffect(() => {
    if (!open || inViewKey === '') return;
    const live = lockGate();
    void Promise.all(
      inViewKey.split('|').map((elementId) =>
        engine
          .run('element.drawing.list', { elementId })
          .done.then((env) => {
            const list = env.status === 'ok' ? obj(env.result)['drawings'] : null;
            return Array.isArray(list)
              ? list
                  .map(obj)
                  .flatMap((d) => (d['locked'] === true && typeof d['id'] === 'string' ? [d['id']] : []))
              : [];
          })
          .catch(() => [] as string[]),
      ),
    ).then((lists) => {
      if (live()) setLocked(new Set(lists.flat()));
    });
  }, [open, engine, lockGate, inViewKey, factsTick]);

  // ----- thumbnails in the cells (04 §12.3; E-56: the window's host read, never the document thread) ------------------
  const thumbsGate = useReadGate();
  const drawnWindow = sheetWindow(
    { width: size.width, height: size.height, scrollTop: scroll.top, scrollLeft: scroll.left },
    widths,
    thumbnails,
    2,
  );
  const exposedIds = thumbnails
    ? Array.from(
        new Set(
          shown
            .slice(drawnWindow.firstColumn, Math.max(drawnWindow.firstColumn, drawnWindow.lastColumn + 1))
            .flatMap((c) => c.runs.filter((r) => r.to >= drawnWindow.from && r.from <= drawnWindow.to))
            .map((r) => r.drawingId),
        ),
      )
    : [];
  // The effect's key: the drawings in view, as JSON (a read only when the set changes).
  const exposedKey = JSON.stringify(exposedIds);
  useEffect(() => {
    const ids = JSON.parse(exposedKey) as string[];
    if (!open || ids.length === 0) return;
    const live = thumbsGate();
    const side = LAYOUT.rowHeightThumbnails - 4;
    const asked = docChanges.current;
    const held = thumbRev.current;
    // An answer that confirms no revision (the read failed, or it was of a project since replaced): every image not
    // confirmed since the latest document change goes (ruling E-85 item 4); one confirmed since stays.
    const dropUnconfirmed = () => {
      const now = docChanges.current;
      setThumbs((prev) => {
        const next = new Map(prev);
        for (const [id, h] of held) {
          if (h.change < now) {
            next.delete(id);
            held.delete(id);
          }
        }
        return next.size === prev.size ? prev : next;
      });
    };
    void engine
      .thumbnailsRead(ids.map((drawingId) => ({ drawingId, size: side })))
      .then((t) => {
        if (!live()) return;
        if (t.stale === true) {
          dropUnconfirmed();
          return;
        }
        setThumbsPending(t.pending.length);
        setThumbs((prev) => {
          const next = new Map(prev);
          // A drawing queued (or failed) at its image's revision: the image is confirmed for the present drawing and
          // stays while it is made again (04 line 830, E-85 item 4); at another revision it is of an older drawing and
          // goes now; a drawing the document no longer has goes.
          for (const q of [...t.pending, ...t.failed]) {
            const h = held.get(q.drawingId);
            if (h?.rev === q.rev) h.change = asked;
            else {
              next.delete(q.drawingId);
              held.delete(q.drawingId);
            }
          }
          for (const id of t.missing) {
            next.delete(id);
            held.delete(id);
          }
          for (const r of t.ready) {
            // The same revision already held: confirmed, nothing to decode again.
            const h = held.get(r.drawingId);
            if (h?.rev === r.rev && next.has(r.drawingId)) {
              h.change = asked;
              continue;
            }
            held.set(r.drawingId, { rev: r.rev, change: asked });
            const img = new Image();
            img.src = `data:image/png;base64,${r.png}`;
            // Drawn once decoded: a new map makes the grid draw again.
            img.onload = () => {
              setThumbs((m) => new Map(m));
            };
            next.set(r.drawingId, img);
          }
          return next;
        });
      })
      .catch(() => {
        if (live()) dropUnconfirmed();
      });
  }, [open, engine, thumbsGate, exposedKey, thumbsTick]);

  // ----- the frame column's labels (04 §11.4: frames, or feet and frames, by `interface.timeMeasurement`) --------------
  const labelGate = useReadGate();
  const labelFrom = drawnWindow.from;
  const labelTo = drawnWindow.to;
  useEffect(() => {
    if (!open || labelTo < labelFrom) return;
    const frames: number[] = [];
    for (let f = labelFrom; f <= labelTo && frames.length < 400; f++) frames.push(f);
    const live = labelGate();
    void engine
      .run('timeline.frameLabel.get', { frames })
      .done.then((env) => {
        if (!live() || env.status !== 'ok') return;
        const list = obj(env.result)['labels'];
        const m = new Map<number, string>();
        if (Array.isArray(list))
          list.forEach((l, i) => {
            const f = frames[i];
            if (typeof l === 'string' && f !== undefined) m.set(f, l);
          });
        setLabels(m);
      })
      .catch(() => undefined);
  }, [open, engine, labelGate, labelFrom, labelTo, prefsTick]);

  // ----- gestures -------------------------------------------------------------------------------------------------------

  const gesture = useMemo(
    () =>
      new TimelineGesture(
        {
          timingGesture: (request) => engine.timingGesture(request),
          // The sheet has no ruler: nothing scrubs.
          scrub: () => Promise.resolve(),
        },
        {
          preview: (p) => {
            setPreview(p);
            if (p) setCommitted(null);
          },
          refusal: (error) => {
            if (!messages.refused(error, 'xsheet.gesture')) {
              messages.status(`${error.code}: ${error.message}`, 'warning');
            }
          },
          committed: (rev) => {
            if (rev === null) setPreview(null);
            else setCommitted(rev);
          },
          // A click's selection is drawn from the release's own answer (the Timeline's rule, plan §11: a click to the
          // selection drawn within two frames); the reads the change's events make confirm it.
          applied: (commands, envelopes) => {
            // A header click selects the element, not cells (E-82 item 9: typing then changes no cell).
            if (commands.some(([name]) => name === 'element.select')) {
              selGate();
              setCells(null);
            }
            const at = commands.findIndex(([name]) => name === 'cell.select');
            const env = envelopes[at];
            if (at < 0 || env?.['status'] !== 'ok') return;
            const result = obj(env['result']);
            const params = commands[at]?.[1] ?? {};
            const ids = Array.isArray(result['elementIds']) ? result['elementIds'] : params['elementIds'];
            const f = typeof result['from'] === 'number' ? result['from'] : params['from'];
            const t = typeof result['to'] === 'number' ? result['to'] : params['to'];
            if (!Array.isArray(ids) || typeof f !== 'number' || typeof t !== 'number') return;
            selGate();
            setCells({ elementIds: ids.filter((x): x is string => typeof x === 'string'), from: f, to: t });
            const cell = commands.find(([name]) => name === 'xsheet.currentCell.set')?.[1];
            const el = cell?.['elementId'];
            const fr = cell?.['frame'];
            if (typeof el === 'string' && typeof fr === 'number') setCurrent({ elementId: el, frame: fr });
          },
        },
        NO_TRAVEL,
      ),
    [engine, messages, selGate],
  );
  useEffect(
    () => () => {
      gesture.abort();
    },
    [gesture],
  );
  useEffect(() => {
    const blur = () => {
      gesture.abort();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && gesture.active) gesture.abort();
    };
    window.addEventListener('blur', blur);
    window.addEventListener('keydown', key, true);
    return () => {
      window.removeEventListener('blur', blur);
      window.removeEventListener('keydown', key, true);
    };
  }, [gesture]);

  const layoutFor = (surface: 'xsheetGrid' | 'xsheetHeaders'): TimingLayout => ({
    surface,
    zoomLevel: 0,
    firstFrame: 1,
    scrollTop: surface === 'xsheetHeaders' ? 0 : scroll.top,
    scrollLeft: scroll.left,
    // The static light-table panel right of the grid, in the grid's own pixels (cells dragged onto it are sent to it,
    // 04 §12.9, §15.2): only the grid's gestures drop there.
    ...(lightTableShown && surface === 'xsheetGrid'
      ? {
          lightTable: {
            x: size.width,
            y: -HEADER_HEIGHT,
            width: LIGHT_TABLE_WIDTH,
            height: size.height + HEADER_HEIGHT,
          },
        }
      : {}),
    platform: PLATFORM,
  });
  const sampleOf = (e: React.PointerEvent, el: Element): TimingSample => {
    const r = el.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top, modifiers: modifiersOf(e) };
  };

  // ----- the edge auto-scroll during a drag (04 line 818; ruling E-82 item 3; `edgeScroll.ts`) ---------------------
  const edge = useMemo(
    () =>
      new EdgeScroller({
        active: () => gesture.active,
        move: (sample) => {
          gesture.move(sample);
        },
        setScroll,
      }),
    [gesture],
  );
  useEffect(() => {
    edge.update({ size, widths, thumbnails, lightTableShown }, scroll);
  });
  useEffect(
    () => () => {
      edge.stop();
    },
    [edge],
  );

  const pointerHandlers = (surface: 'xsheetGrid' | 'xsheetHeaders') => ({
    onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
      if (e.button !== 0 || !open) return;
      const el = e.currentTarget;
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        // A synthetic event has no capturable pointer.
      }
      // The sheet (the canvas's box) takes the keyboard focus: the arrows then move the current cell, typing opens the
      // editor.
      el.parentElement?.focus({ preventScroll: true });
      const sample = sampleOf(e, el);
      edge.press(surface, sample);
      gesture.press(layoutFor(surface), sample);
    },
    onPointerMove: (e: React.PointerEvent<HTMLElement>) => {
      if (!gesture.active) return;
      const raw = sampleOf(e, e.currentTarget);
      gesture.move(edge.move(raw) ?? edge.sample(surface, raw.x, raw.y, raw.modifiers));
    },
    onPointerUp: (e: React.PointerEvent<HTMLElement>) => {
      const raw = sampleOf(e, e.currentTarget);
      edge.stop();
      if (gesture.active) void gesture.release(edge.sample(surface, raw.x, raw.y, raw.modifiers));
    },
    onLostPointerCapture: () => {
      edge.stop();
      if (gesture.active) gesture.abort();
    },
  });

  // ----- keys and the in-cell editor -----------------------------------------------------------------------------------

  /** Opens the editor on a cell, with `text` (typing: the first character; a double click: the drawing shown). */
  const openEditor = (elementId: string, frame: number, text: string | null) => {
    const col = shown.find((c) => c.elementId === elementId);
    if (!col) return;
    const t = cellText(col, frame, { exposureText: true, elementNames: false });
    const before = t.kind === 'blank' ? '' : t.text;
    putEditing({ elementId, frame, before, text: text ?? before });
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLElement>) => {
    // Ruling F-105 item 3: a key left with this panel while a recording's press is held elsewhere moves nothing (the
    // window's guard prevents the key's default, which this handler does not read).
    if (recordingHeld() || e.defaultPrevented) return;
    if (!open || e.altKey || e.ctrlKey || e.metaKey) return;
    const tgt = e.target;
    if (
      tgt instanceof HTMLInputElement ||
      tgt instanceof HTMLTextAreaElement ||
      tgt instanceof HTMLSelectElement
    )
      return;
    const step = ARROWS[e.key];
    if (step && !e.shiftKey) {
      if (shown.length === 0) return;
      e.preventDefault();
      const at = shown.findIndex((c) => c.elementId === current.elementId);
      const col = shown[Math.max(0, Math.min(shown.length - 1, (at < 0 ? 0 : at) + step.columns))];
      if (!col) return;
      void actions.run('xsheet.currentCell.set', {
        elementId: col.elementId,
        frame: Math.max(1, current.frame + step.frames),
      });
      return;
    }
    // A key the keymap binds in this mode is the keymap's (the frame keys, Previous / Next Element: E-82 item 7), not
    // the first character of a name.
    const seq = sequenceOf(e.nativeEvent, isMac());
    if (seq && keymap.some((b) => b.keys === seq && (b.context === 'global' || b.context === mode))) return;
    // Typing a character in the current cell opens the editor with it (04 §12.5, 13.13), only while cells are the
    // selection (04 line 864, "typing in a cell"; ruling E-82 item 9): after a header click typing changes no cell.
    if (e.key.length === 1 && e.key !== ' ' && current.elementId !== null && cells !== null) {
      e.preventDefault();
      openEditor(current.elementId, current.frame, e.key);
    }
  };

  const onDoubleClick = (e: React.MouseEvent<HTMLElement>) => {
    if (!open) return;
    const r = e.currentTarget.getBoundingClientRect();
    const c = columnAt(widths, scroll.left, e.clientX - r.left);
    const col = c === null ? undefined : shown[c];
    if (!col) return;
    openEditor(col.elementId, frameAt(thumbnails, scroll.top, e.clientY - r.top), null);
  };

  /** The cells a typed name changes (04 lines 1038 to 1041; ruling E-82 item 1): the selected cells when the edited
   *  cell lies inside the selection, else that cell alone. One rule for the menu's Change Label, typing and a double
   *  click, read when the name is committed. */
  const cellsNow = useRef(cells);
  useEffect(() => {
    cellsNow.current = cells;
  });
  const labelTarget = (
    ed: { readonly elementId: string; readonly frame: number },
    sel: GridModel['cells'],
  ): { readonly elementIds: readonly string[]; readonly from: number; readonly to: number } =>
    sel && sel.elementIds.includes(ed.elementId) && ed.frame >= sel.from && ed.frame <= sel.to
      ? { elementIds: sel.elementIds, from: sel.from, to: sel.to }
      : { elementIds: [ed.elementId], from: ed.frame, to: ed.frame };

  /** Ruling E-53's editor rule with E-54's command: Escape and unchanged text close it; every other text goes to the
   *  kernel, which decides (a new name creates the drawing, `createMissing`); refused, the editor stays open with the
   *  text, marked invalid, and the status line says why (no message box). One submission at a time. */
  const endEditing = (commit: boolean) => {
    const ed = editNow.current;
    if (!ed) return;
    if (!commit || ed.text === ed.before) {
      putEditing(null);
      return;
    }
    if (editSending.current) return;
    editSending.current = true;
    void actions
      .submitTyped('cell.label.set', {
        ...labelTarget(ed, cellsNow.current),
        drawing: ed.text,
        createMissing: true,
      })
      .then((refused) => {
        editSending.current = false;
        const now = editNow.current;
        if (now?.elementId !== ed.elementId || now.frame !== ed.frame) return;
        putEditing(refused === null ? null : { ...now, refusal: refused });
      });
  };
  const editorRef = useRef<HTMLInputElement | null>(null);
  const editingOpen = editing !== null;
  // The editor takes the focus once mounted (an effect, not `autoFocus`: the Timeline's rename rule); closed, the
  // focus goes back to the sheet, after the editor has gone (so its blur commits nothing).
  const wasEditing = useRef(false);
  useEffect(() => {
    if (editingOpen) editorRef.current?.focus({ preventScroll: true });
    else if (wasEditing.current) boxRef.current?.focus({ preventScroll: true });
    wasEditing.current = editingOpen;
  }, [editingOpen]);

  // ----- context menus (04 §12.8) ---------------------------------------------------------------------------------------

  const [menu, setMenu] = useState<{
    readonly at: MenuAt;
    readonly id: string;
    readonly label: string;
    readonly groups: readonly SheetGroup[];
  } | null>(null);
  const headersApi = useRef<SheetHeadersApi | null>(null);
  // A menu the keyboard opened (the context-menu key or Shift+F10: no pointer position, D-66 item 3) acts on the current
  // cell (ruling E-48).
  const byKeyboard = (e: React.MouseEvent) => e.clientX === 0 && e.clientY === 0;

  /** The drawing a column's run exposes at a frame, with its lock read from the bank (13.12). */
  const drawingAt = async (elementId: string, frame: number): Promise<CellDrawing | null> => {
    const col = shown.find((c) => c.elementId === elementId);
    const run = col?.runs.find((r) => frame >= r.from && frame <= r.to);
    if (!run) return null;
    const env = await engine.run('element.drawing.list', { elementId }).done.catch(() => null);
    const list = env?.status === 'ok' ? obj(env.result)['drawings'] : null;
    const entry = Array.isArray(list) ? list.map(obj).find((d) => d['id'] === run.drawingId) : undefined;
    return { id: run.drawingId, name: run.drawing, locked: entry?.['locked'] === true };
  };
  const bankOf = async (elementId: string): Promise<readonly string[]> => {
    const env = await engine.run('element.drawing.list', { elementId }).done.catch(() => null);
    const list = env?.status === 'ok' ? obj(env.result)['drawings'] : null;
    return Array.isArray(list)
      ? list.map(obj).flatMap((d) => (typeof d['name'] === 'string' ? [d['name']] : []))
      : [];
  };

  const runCellDialog = (item: CellDialogItem, drawing: CellDrawing | null) => {
    const col = shown.find((c) => c.elementId === item.elementIds[0]);
    if (!col) return;
    const run = col.runs.find((r) => item.from >= r.from && item.from <= r.to);
    const at = (f: number) => col.runs.find((r) => f >= r.from && f <= r.to)?.drawing ?? null;
    void openCellDialog(
      dialogs,
      item,
      {
        exposureLength: run ? run.to - run.from + 1 : null,
        currentFrame: current.frame,
        drawing: drawing ? { id: drawing.id, name: drawing.name } : null,
        elementType: col.elementType,
        note: col.notes.get(item.from) ?? '',
        firstDrawing: at(item.from),
        lastDrawing: at(item.to),
        bank: () => bankOf(col.elementId),
      },
      (ref) => actions.submitTyped(ref.command, ref.params),
    ).then((ref) => {
      if (ref) void actions.perform(ref.command, ref.params);
    });
  };

  /** The header's note and marker colour open the Timeline's dialogs on the element's display fields. */
  const runElementDialog = (dialog: 'note' | 'markerColour', elementId: string) => {
    void engine
      .run('element.get', { elementId })
      .done.catch(() => null)
      .then((env) => {
        const d = env?.status === 'ok' ? parseDisplay(env.result) : null;
        return openTimelineDialog(
          dialogs,
          { id: `xsheet.header.${dialog}`, label: '', dialog, elementId },
          { rows: [], selected: [elementId], scene: null, display: new Map(d ? [[elementId, d]] : []) },
          (ref) => actions.submitTyped(ref.command, ref.params),
        );
      })
      .then((ref) => {
        if (ref) void actions.perform(ref.command, ref.params);
      });
  };

  /** The element a header item names (`elementId`, else the first of `elementIds`). */
  const elementOf = (params: Readonly<Record<string, unknown>> | undefined): string => {
    const one = params?.['elementId'];
    if (typeof one === 'string') return one;
    const many = params?.['elementIds'];
    return Array.isArray(many) && typeof many[0] === 'string' ? many[0] : '';
  };
  /** The menu's groups for the shared ContextMenu: dialog and editor items run their own path when chosen. */
  const toGroups = (groups: readonly SheetGroup[], drawing: CellDrawing | null): MenuGroup[] =>
    groups.map((g) => ({
      ...g,
      items: g.items.map((i) => {
        const { dialog, editor, ...item } = i;
        if (dialog)
          return {
            ...item,
            onSelect: () => {
              runCellDialog(dialog, drawing);
            },
          };
        if (editor)
          return {
            ...item,
            onSelect: () => {
              openEditor(editor.elementId, editor.frame, null);
            },
          };
        if (item.id === 'xsheet.header.rename') {
          const id = elementOf(item.params);
          return {
            ...item,
            onSelect: () => {
              headersApi.current?.rename(id);
            },
          };
        }
        if (item.id === 'xsheet.header.note' || item.id === 'xsheet.header.markerColour') {
          const id = elementOf(item.params);
          const kind = item.id === 'xsheet.header.note' ? 'note' : 'markerColour';
          return {
            ...item,
            onSelect: () => {
              runElementDialog(kind, id);
            },
          };
        }
        return item;
      }),
    }));

  /** Where a keyboard-opened menu acts: the current cell and the selected cells. */
  interface Where {
    readonly elementId: string | null;
    readonly frame: number;
    readonly cells: GridModel['cells'];
  }
  const openGridMenu = (e: React.MouseEvent<HTMLElement>) => {
    e.preventDefault();
    if (!open) return;
    const at = menuAt(e);
    const r = e.currentTarget.getBoundingClientRect();
    const pointer = { x: e.clientX - r.left, y: e.clientY - r.top };
    const keyboard = byKeyboard(e);
    /** The menu for a cell, with the drawing's lock when known (Lock / Unlock, 13.12). */
    const build = (w: Where, locked: boolean | null) => {
      const c = keyboard
        ? shown.findIndex((x) => x.elementId === w.elementId)
        : (columnAt(widths, scroll.left, pointer.x) ?? -1);
      const col = c >= 0 ? shown[c] : undefined;
      if (!col)
        return {
          menu: { at, id: 'xsheet.gridMenu', label: 'Exposure Sheet', groups: sheetGridMenu(view) },
          col: null,
          frame: 1,
        };
      const frame = keyboard ? w.frame : frameAt(thumbnails, scroll.top, pointer.y);
      const sel = w.cells;
      const inSel = sel?.elementIds.includes(col.elementId) === true && frame >= sel.from && frame <= sel.to;
      const target = inSel
        ? {
            elementIds: sel.elementIds,
            from: sel.from,
            to: sel.to,
            elementId: col.elementId,
            frame,
            selected: true,
          }
        : { elementIds: [col.elementId], from: frame, to: frame, elementId: col.elementId, frame };
      const run = col.runs.find((x) => frame >= x.from && frame <= x.to);
      const drawing: CellDrawing | null = run
        ? { id: run.drawingId, name: run.drawing, locked: locked ?? false }
        : null;
      return {
        menu: {
          at,
          id: 'xsheet.cellMenu',
          label: 'Exposure Sheet cells',
          groups: toGroups(sheetCellMenu(col, target, drawing), drawing),
        },
        col,
        frame,
      };
    };
    // The menu renders at once from what the panel holds (an agent's menu key waits one frame for it, E-63, E-66),
    // then is corrected in place: the keyboard's current cell as the kernel has it now (the panel's last read can be a
    // notice behind), and the drawing's lock from the bank.
    const now: Where = { elementId: current.elementId, frame: current.frame, cells };
    const first = build(now, null);
    setMenu(first.menu);
    const fresh: Promise<Where> = keyboard
      ? engine
          .run('cell.selection.get', {})
          .done.then((env) => {
            const sel = obj(env.result);
            const ids = Array.isArray(sel['elementIds'])
              ? sel['elementIds'].filter((x): x is string => typeof x === 'string')
              : [];
            const f = typeof sel['from'] === 'number' ? sel['from'] : 1;
            return {
              elementId: typeof sel['currentElementId'] === 'string' ? sel['currentElementId'] : null,
              frame: typeof sel['currentFrame'] === 'number' ? sel['currentFrame'] : 1,
              cells:
                ids.length > 0
                  ? { elementIds: ids, from: f, to: typeof sel['to'] === 'number' ? sel['to'] : f }
                  : null,
            };
          })
          .catch(() => now)
      : Promise.resolve(now);
    void fresh.then(async (w) => {
      const next = build(w, null);
      const drawing = next.col ? await drawingAt(next.col.elementId, next.frame) : null;
      const settled = build(w, drawing?.locked ?? false);
      // Only the same opening is corrected (a menu closed or replaced meanwhile stays as it is).
      setMenu((m) => (m?.at === at ? settled.menu : m));
    });
  };
  const openHeaderMenu = (e: React.MouseEvent<HTMLElement>, elementId: string) => {
    e.preventDefault();
    e.stopPropagation();
    const col = shown.find((c) => c.elementId === elementId);
    if (!col) return;
    setMenu({
      at: menuAt(e),
      id: 'xsheet.headerMenu',
      label: 'Exposure Sheet column',
      groups: toGroups(sheetHeaderMenu(col, current.frame), null),
    });
  };

  // ----- draw -----------------------------------------------------------------------------------------------------------

  // The preview holds until a read at the committed revision is drawn (D-53).
  const drawn = committed !== null && sheet !== null && sheet.rev >= committed;
  const sheetPreview = preview && !drawn ? previewOf(preview, { thumbnails, widths }) : null;

  // A sound clip's band takes its element's marker colour (M8 design note 5 section 4), from the headers' facts.
  const markers = useMemo(() => new Map([...facts].map(([id, f]) => [id, f.marker] as const)), [facts]);
  // M8 C8.1b: the sound clips' waveforms (07 §7.1), while Waveform Display is on. An edge the read window cuts is not a
  // span change (the waveform is the whole placement's), so a scroll alone reads no clip again.
  const soundClips = useMemo(
    () =>
      shown.flatMap((col) =>
        col.clips.map((c) => ({
          clipId: c.clipId,
          file: c.file,
          from: c.continues === 'before' || c.continues === 'both' ? 0 : c.from,
          to: c.continues === 'after' || c.continues === 'both' ? 0 : c.to,
        })),
      ),
    [shown],
  );
  const waveforms = useWaveforms(engine, soundClips);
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
      preview: sheetPreview,
      thumbs,
      locked,
      markers,
      waveforms,
    }),
    [shown, widths, thumbnails, view, cells, current, sheetPreview, thumbs, locked, markers, waveforms],
  );

  useEffect(() => {
    const began = performance.now();
    const ctx = gridRef.current?.getContext('2d');
    if (ctx)
      drawGrid(ctx, model, {
        width: size.width,
        height: size.height,
        scrollTop: scroll.top,
        scrollLeft: scroll.left,
      });
    const n = numbersRef.current?.getContext('2d');
    if (n)
      drawFrameNumbers(
        n,
        { ...model, labels },
        { width: NUMBERS_WIDTH, height: size.height, scrollTop: scroll.top },
      );
    // M0 diagnostics only (plan §11's window budgets, desktop/src/diagnostics/sheetBudgets.ts): each draw's work and
    // what it showed. Absent from the default build.
    if (__TT_M0_DIAGNOSTICS__) {
      const probe = (window as { __ttSheetDraws?: unknown[] }).__ttSheetDraws;
      probe?.push({
        at: began,
        ms: performance.now() - began,
        scrollTop: scroll.top,
        scrollLeft: scroll.left,
        cells: model.cells
          ? `${model.cells.elementIds.join(',')}:${String(model.cells.from)}-${String(model.cells.to)}`
          : '',
        thumbs: model.thumbs?.size ?? 0,
      });
    }
  }, [model, size, scroll, labels]);

  const boxes = columnBoxes(widths);
  const editorBox = (elementId: string) => boxes[shown.findIndex((c) => c.elementId === elementId)];
  const editorLeft = (elementId: string) => editorBox(elementId)?.x ?? 0;
  const editorWidth = (elementId: string) => editorBox(elementId)?.width ?? LAYOUT.columnWidth;

  if (!open) {
    return (
      <div className="panel-empty" data-tt-id="xsheet.empty">
        No project is open.
      </div>
    );
  }
  return (
    <div
      className="xsheet-panel"
      style={{ display: 'flex', flexDirection: 'column', width: '100%', height: '100%', overflow: 'hidden' }}
    >
      {view?.toolbar !== false ? <SheetToolbar view={view} sceneName={scene} /> : null}
      <div style={{ display: 'flex', flex: '1 1 auto', minHeight: 0 }}>
        {view?.elementList === true ? (
          <ElementListPanel
            columns={sheet?.columns ?? []}
            selectedIds={current.elementId ? [current.elementId] : []}
            width={ELEMENT_LIST_WIDTH}
          />
        ) : null}
        <div
          ref={boxRef}
          className="xsheet"
          data-tt-id="xsheet"
          tabIndex={0}
          onWheel={onWheel}
          onKeyDown={onKeyDown}
          style={{ position: 'relative', flex: '1 1 auto', minWidth: 0, minHeight: 0, overflow: 'hidden' }}
        >
          <SheetHeaders
            columns={shown}
            widths={widths}
            scrollLeft={scroll.left}
            width={size.width}
            height={HEADER_HEIGHT}
            left={NUMBERS_WIDTH}
            currentElementId={current.elementId}
            facts={facts}
            dropIndex={sheetPreview?.kind === 'drop' ? sheetPreview.index : null}
            pointer={pointerHandlers('xsheetHeaders')}
            apiRef={headersApi}
            onHeaderMenu={openHeaderMenu}
            rename={(elementId, name) => actions.submitTyped('element.rename', { elementId, name })}
            previewWidth={(d) => {
              setWidthDrag(d ? { ...d, view } : null);
            }}
            commitWidth={(elementId, width) => {
              setWidthDrag({ elementId, width, view });
              void actions.run('xsheet.columnWidth.set', { elementId, width }).then((env) => {
                if (env.status !== 'ok') setWidthDrag(null);
              });
            }}
          />
          <canvas
            ref={numbersRef}
            data-tt-id="xsheet.frames"
            data-tt-role="canvas"
            data-tt-label="Frame numbers"
            data-tt-value={`${current.elementId ?? ''}@${String(current.frame)}`}
            width={NUMBERS_WIDTH}
            height={size.height}
            style={{ position: 'absolute', left: 0, top: HEADER_HEIGHT }}
          />
          <canvas
            ref={gridRef}
            data-tt-id="xsheet.grid"
            data-tt-role="canvas"
            data-tt-value={sheet ? String(sheet.rev) : ''}
            data-tt-columns={JSON.stringify(shown.map((c) => c.name))}
            data-tt-thumbnails={String(thumbnails)}
            data-tt-window={JSON.stringify({ from, to })}
            data-tt-preview={sheetPreview ? sheetPreview.kind : ''}
            data-tt-cells={cells ? JSON.stringify(cells) : ''}
            data-tt-current={JSON.stringify(current)}
            data-tt-scroll={JSON.stringify(scroll)}
            data-tt-thumbs={JSON.stringify([...thumbs.keys()].sort())}
            width={size.width}
            height={size.height}
            style={{ position: 'absolute', left: NUMBERS_WIDTH, top: HEADER_HEIGHT, touchAction: 'none' }}
            onDoubleClick={onDoubleClick}
            onContextMenu={openGridMenu}
            {...pointerHandlers('xsheetGrid')}
          />
          {editing ? (
            <input
              ref={editorRef}
              className="xsheet-cell-editor"
              value={editing.text}
              aria-label="Drawing name"
              {...(editing.refusal !== undefined
                ? { 'aria-invalid': true, title: editing.refusal, 'data-tt-problem': editing.refusal }
                : {})}
              data-tt-role="textField"
              data-tt-id="xsheet.cellEditor"
              data-tt-command="cell.label.set"
              data-tt-params={JSON.stringify({ ...labelTarget(editing, cells), createMissing: true })}
              style={{
                position: 'absolute',
                left: NUMBERS_WIDTH + editorLeft(editing.elementId) - scroll.left,
                top: HEADER_HEIGHT + (editing.frame - 1) * rowHeight(thumbnails) - scroll.top,
                width: editorWidth(editing.elementId),
                height: rowHeight(thumbnails),
                boxSizing: 'border-box',
                userSelect: 'text',
                WebkitUserSelect: 'text',
              }}
              onPointerDown={(e) => {
                e.stopPropagation();
              }}
              onChange={(e) => {
                const text = e.currentTarget.value;
                const now = editNow.current;
                if (now) putEditing({ ...now, text });
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') endEditing(true);
                if (e.key === 'Escape') endEditing(false);
                e.stopPropagation();
              }}
              onBlur={() => {
                endEditing(true);
              }}
            />
          ) : null}
          {thumbnails && thumbsPending > 0 ? (
            <div
              className="xsheet-thumbnails-progress"
              role="status"
              data-tt-role="text"
              data-tt-id="xsheet.thumbnailsProgress"
              data-tt-value={String(thumbsPending)}
              style={{ position: 'absolute', right: 8, bottom: 4 }}
            >
              {`Computing thumbnails: ${String(thumbsPending)} left`}
            </div>
          ) : null}
          {menu && (
            <ContextMenu
              id={menu.id}
              label={menu.label}
              at={menu.at}
              groups={menu.groups}
              onClose={() => {
                setMenu(null);
              }}
            />
          )}
        </div>
        {lightTableShown ? <LightTablePanel width={LIGHT_TABLE_WIDTH} /> : null}
      </div>
    </div>
  );
}

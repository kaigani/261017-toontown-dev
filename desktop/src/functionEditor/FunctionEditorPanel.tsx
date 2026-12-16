// The function editor panel (05 §11; M6 C6.2b, design note 10 §3). The kernel holds the editor's state
// (`anim.functionEditor.get`, announced by the host-only `shell.functionEditor`) and computes the plot (`function_plot`);
// this panel draws them and sends one command per gesture. A drag previews through the plot read (`preview`), so the
// committed curve equals the last preview (F-33).
//
// The fix round of C6.2b (rulings F-99, F-101):
// - every gesture's commit is computed from the release position, under the move's constraints (F-99 item 1);
// - a drag holds the grabbed key, handle or control point by its object id; when it is gone or changed under the drag
//   (an agent's change), the drag ends with a status line and nothing is committed to another key (item 2);
// - a path projection's static offset comes from the same plot answer as the plot (`staticOffset`); nothing that
//   depends on it is committed while it is unknown (item 4); every read is ticketed and the tickets end at unmount;
// - distances (a path projection, a pivot) show and are typed in the coordinate unit (item 6);
// - the handle angle and length fields, a control point's selection and value, Lock in time, the pan tool, the readout,
//   and the editing panel's and tool bars' show / hide and side (item 7);
// - Escape and a lost capture cancel every plot gesture: nothing committed, the preview cleared (item 8; F-101 item 1).
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from 'react';

import { distanceField, useDistanceUnits } from '../panels/useDistanceUnits';
import { AXES, tidy, UNIT_FACTOR, type Axis } from '../panels/transformModel';
import { useActions } from '../shell/actionsApi';
import { optionRef, runChosen } from '../shell/listControl';
import { useMessages } from '../shell/messagesApi';
import { NumericField } from '../shell/NumericField';
import { useShell, useStoreValue } from '../state/context';
import { currentElementId } from '../state/selectors';
import {
  dragEdit,
  EASINGS,
  editorStateOf,
  functionOf,
  grabbedOf,
  channelLabel,
  defaultHandleLength,
  handleFields,
  handleOffset,
  PATH,
  plotAction,
  regrab,
  type EditorState,
  type Grabbed,
  type ListedChannel,
} from './editor';
import {
  atFrame,
  drawPlot,
  frameAt,
  hitTest,
  parsePlot,
  pickOnMove,
  plotSummary,
  valueAt,
  type Plot,
  type PlotHit,
} from './plot';
import { PLOT_VIEW_EVENT, scrolledWindow, zoomedWindow, type PlotViewRequest } from './plotView';

interface Grab {
  /** The press's hit; overlapping handles are resolved at the first move (`pickOnMove`, F-101 step 6). */
  hit: PlotHit;
  /** What the press grabbed, by identity (F-99 item 2); null for the curve and nothing. */
  grabbed: Grabbed | null;
  readonly x0: number;
  readonly y0: number;
  readonly mods: { alt: boolean; primary: boolean; shift: boolean };
  moved: boolean;
  /** A pan drag (the pan tool): the window at the press. */
  readonly pan: PlotWindow | null;
}

interface PlotWindow {
  readonly frames: readonly [number, number];
  readonly values: readonly [number, number];
}

const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform);
const SIDES = ['left', 'right', 'top', 'bottom'] as const;
/** The pivot path's two coordinates (05 lines 829, 831; ruling F-104 item 1). */
const PIVOT_X = 'pivot.x';
const PIVOT_Y = 'pivot.y';
const CHANGED_LINE = 'The key changed under the drag (another change arrived): nothing was committed.';

/** A distance channel's axis (its values are in fields, shown in the coordinate unit), or null. */
function distanceAxis(s: EditorState | null): Axis | null {
  if (!s) return null;
  if (s.channel === PATH) return AXES[(s.projection || 'x') as 'x' | 'y' | 'z'];
  if (s.channel === 'pivot.x') return AXES.x;
  if (s.channel === 'pivot.y') return AXES.y;
  return null;
}

export function FunctionEditorPanel() {
  const { engine } = useShell();
  const actions = useActions();
  const messages = useMessages();
  const units = useDistanceUnits();
  const [state, setState] = useState<EditorState | null>(null);
  const [channels, setChannels] = useState<ListedChannel[]>([]);
  // The plot answer with the state it was asked for (node, channel, projection, engine generation; ruling F-105 item
  // 1): while the state has moved on, the old answer may stay drawn but nothing grabs or commits against it.
  const [held, setHeld] = useState<{ key: string; plot: Plot } | null>(null);
  const plot = held?.plot ?? null;
  const [preview, setPreview] = useState<Plot | null>(null);
  const [size, setSize] = useState<{ w: number; h: number }>({ w: 0, h: 0 });
  // The Reshape preset chosen (applied by the Reshape button).
  const [preset, setPreset] = useState<string>(EASINGS[0]);
  const [revision, setRevision] = useState(0);
  // The plot's tool (05 §11.2: Select or pan) and the panned window (null: the kernel's fitted, zoomed view).
  const [tool, setTool] = useState<'select' | 'pan'>('select');
  const [panned, setPanned] = useState<{ key: string; window: PlotWindow } | null>(null);
  // The readout (05 line 838): the frame and value under the pointer.
  const [hover, setHover] = useState<{ frame: number; value: number } | null>(null);
  // The current frame as the newest state notice tells it (F-102 item 7: the line follows playback and is right after
  // stop; the kernel sends no other notice of a frame change, and a plot read per playback frame is not needed for it).
  const [frameNow, setFrameNow] = useState<number | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const boxRef = useRef<HTMLDivElement | null>(null);
  const grab = useRef<Grab | null>(null);
  const plotSeq = useRef(0);
  const previewSeq = useRef(0);
  const stateSeq = useRef(0);
  const listSeq = useRef(0);
  // The shown node's name for the header (05 line 823: the header identifies the node; F-101 step 1): the newest read
  // for the node still shown; null until read (the id is shown meanwhile).
  const [nodeName, setNodeName] = useState<{ id: string; name: string } | null>(null);
  const nameSeq = useRef(0);
  // Ruling F-103 (05 line 823): whether any node is selected in the staging context; the header marks the current
  // element shown as the fallback (design note 6 §4) when none is. Null until read.
  const [stagingEmpty, setStagingEmpty] = useState<boolean | null>(null);
  const stagingSeq = useRef(0);
  const currentId = useStoreValue(currentElementId);
  // What is shown: nothing when the editor shows nothing.
  const shownPlot = useMemo(() => (state && plot ? atFrame(plot, frameNow) : null), [state, plot, frameNow]);
  const shownChannels = state ? channels : [];
  // The static offset of the plot shown (05 line 836), from its own answer; null: unknown.
  const askKey = state
    ? `${state.nodeId}|${state.channel}|${state.projection}|${String(engine.generation())}`
    : '';
  const plotCurrent = held !== null && held.key === askKey;
  const offset = shownPlot && plotCurrent ? shownPlot.staticOffset : null;
  const axis = distanceAxis(state);
  const dist = axis ? distanceField(units, axis) : null;
  const factor = axis ? UNIT_FACTOR[units.unit] : 1;

  // The state: the newest of the reads and the notices wins (a late read never replaces a newer notice).
  const readState = useCallback(() => {
    const seq = ++stateSeq.current;
    void engine
      .run('anim.functionEditor.get', {})
      .done.then((env) => {
        if (seq === stateSeq.current) setState(env.status === 'ok' ? editorStateOf(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine]);

  // The staging selection (F-103): the newest read wins.
  const readStaging = useCallback(() => {
    const seq = ++stagingSeq.current;
    void engine
      .run('edit.selection.get', { context: 'staging' })
      .done.then((env) => {
        if (seq !== stagingSeq.current) return;
        const ids = (env.result as { ids?: unknown } | undefined)?.ids;
        setStagingEmpty(env.status === 'ok' && Array.isArray(ids) ? ids.length === 0 : null);
      })
      .catch(() => undefined);
  }, [engine]);
  useEffect(() => {
    readStaging();
    const seq = stagingSeq;
    return () => {
      seq.current++;
    };
  }, [readStaging]);

  // The state at mount and on its notice; the plot again on a document or context change (D-86 item 2: read again once
  // subscribed).
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let stopped = false;
    const seq = stateSeq;
    readState();
    void engine
      .onEvent((e) => {
        if (e.name === 'shell.functionEditor') {
          stateSeq.current++;
          setState(editorStateOf(e.payload));
        } else if (e.name === 'app.state.changed') {
          const f = (e.payload as { state?: { frame?: unknown } } | null)?.state?.frame;
          if (typeof f === 'number') setFrameNow(f);
        } else if (
          e.name === 'doc.changed' ||
          e.name === 'app.context.changed' ||
          // A motion point selected or deselected: the plot's control points carry `selected` (found with real input:
          // a control point selected after the plot was read stayed unselected, and Lock in time disabled).
          (e.name === 'edit.selection.changed' &&
            (e.payload as { context?: unknown } | null)?.context === 'functionEditor')
        )
          setRevision((r) => r + 1);
        if (e.name === 'edit.selection.changed') readStaging();
      })
      .then((u) => {
        if (stopped) u();
        else {
          unlisten = u;
          readState();
        }
      });
    return () => {
      stopped = true;
      seq.current++;
      unlisten?.();
    };
  }, [engine, readState, readStaging]);

  // The channel picker's list for the node shown: only the newest list, and only for the node still shown.
  const nodeId = state?.nodeId ?? null;
  useEffect(() => {
    if (!nodeId) return;
    const tickets = listSeq;
    const seq = ++tickets.current;
    void engine
      .run('anim.function.list', { nodeId })
      .done.then((env) => {
        if (seq !== listSeq.current) return;
        const list = (env.result as { channels?: ListedChannel[] } | undefined)?.channels;
        setChannels(env.status === 'ok' && Array.isArray(list) ? list : []);
      })
      .catch(() => undefined);
    return () => {
      tickets.current++;
    };
  }, [engine, nodeId, revision]);

  // The node's name: once per node, and again on a document change (a rename).
  useEffect(() => {
    if (!nodeId) return;
    const tickets = nameSeq;
    const seq = ++tickets.current;
    void engine
      .run('element.get', { elementId: nodeId })
      .done.then((env) => {
        if (seq !== nameSeq.current) return;
        const name = (env.result as { name?: unknown } | undefined)?.name;
        setNodeName(env.status === 'ok' && typeof name === 'string' ? { id: nodeId, name } : null);
      })
      .catch(() => undefined);
    return () => {
      tickets.current++;
    };
  }, [engine, nodeId, revision]);

  // A panned window belongs to the channel it was panned on: another channel shows its own fitted view.
  const shownKey = state ? `${state.nodeId}|${state.channel}|${state.projection}` : '';
  const win = panned?.key === shownKey ? panned.window : null;
  const setWin = useCallback(
    (w: PlotWindow | null) => {
      setPanned(w ? { key: shownKey, window: w } : null);
    },
    [shownKey],
  );

  // The plot's size follows the panel's.
  useEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    const measure = () => {
      setSize({ w: Math.max(1, Math.floor(box.clientWidth)), h: Math.max(1, Math.floor(box.clientHeight)) });
    };
    // Measured once on the next tick as well as at each resize: the plot is asked for without waiting on the
    // observer's first call (a test environment's stub never makes one).
    const first = setTimeout(measure, 0);
    const ro = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure);
    ro?.observe(box);
    return () => {
      clearTimeout(first);
      ro?.disconnect();
    };
  }, []);

  // The wheel on the plot and the generic view commands (ruling F-104 item 2; `plotView.ts`): the plot's own window.
  const plotRef = useRef(plot);
  useEffect(() => {
    plotRef.current = plot;
  }, [plot]);
  // The last point over the plot (kept when the pointer leaves for the View menu: Centre on Pointer, 01 §6.5).
  const hoverRef = useRef(hover);
  useEffect(() => {
    if (hover) hoverRef.current = hover;
  }, [hover]);
  useEffect(() => {
    const c = canvasRef.current;
    if (!c) return;
    const onWheel = (e: WheelEvent) => {
      const p = plotRef.current;
      if (!p || grab.current) return;
      e.preventDefault();
      const r = c.getBoundingClientRect();
      const x = e.clientX - r.left;
      const y = e.clientY - r.top;
      // With the horizontal-scroll modifier the wheel scrolls the frames; else it zooms about the pointer (01 line 371).
      const w = e.shiftKey
        ? scrolledWindow(p.frames, p.values, (e.deltaY || e.deltaX) / Math.max(1, p.width))
        : zoomedWindow(
            p.frames,
            p.values,
            { frame: frameAt(p, x), value: valueAt(p, y) },
            Math.exp(e.deltaY * 0.0015),
          );
      setWin(w);
    };
    c.addEventListener('wheel', onWheel, { passive: false });
    return () => {
      c.removeEventListener('wheel', onWheel);
    };
  }, [setWin, state]);
  useEffect(() => {
    const on = (e: Event) => {
      const d = (e instanceof CustomEvent ? e.detail : null) as PlotViewRequest | null;
      const p = plotRef.current;
      if (d?.clearPan) setWin(null);
      if (d?.centreOnPointer && p && hoverRef.current) {
        const h = hoverRef.current;
        const df = h.frame - (p.frames[0] + p.frames[1]) / 2;
        const dv = h.value - (p.values[0] + p.values[1]) / 2;
        setWin({
          frames: [p.frames[0] + df, p.frames[1] + df],
          values: [p.values[0] + dv, p.values[1] + dv],
        });
      }
    };
    window.addEventListener(PLOT_VIEW_EVENT, on);
    return () => {
      window.removeEventListener(PLOT_VIEW_EVENT, on);
    };
  }, [setWin]);

  const windowed = useCallback(
    (req: Record<string, unknown>) => (win ? { ...req, frames: win.frames, values: win.values } : req),
    [win],
  );

  // The plot: asked again when the state, the document, the frame, the size or the window changes; the newest answer
  // wins, and an answer after the panel is gone is dropped (its ticket ended, F-99 item 8).
  useEffect(() => {
    if (!state || size.w < 1 || size.h < 1 || !engine.functionPlot) return;
    const tickets = plotSeq;
    const seq = ++tickets.current;
    const asked = askKey;
    void engine
      .functionPlot(windowed({ width: size.w, height: size.h }))
      .then((v) => {
        if (seq === plotSeq.current) setHeld({ key: asked, plot: parsePlot(v) });
      })
      .catch(() => {
        if (seq === plotSeq.current) setHeld(null);
      });
    return () => {
      tickets.current++;
    };
  }, [engine, state, size, revision, windowed, askKey]);
  useEffect(() => {
    const tickets = previewSeq;
    return () => {
      tickets.current++;
    };
  }, []);

  const cancelDrag = useCallback(
    (line?: string, why = 'changed') => {
      const g = grab.current;
      grab.current = null;
      // Why the held drag ended without a release, for the e2e and the rows (the release's outcome otherwise).
      if (g)
        canvasRef.current?.setAttribute('data-tt-gesture', JSON.stringify({ cancelled: why, pan: !!g.pan }));
      previewSeq.current++;
      setPreview(null);
      if (g?.pan) setWin(g.pan);
      if (line) messages.status(line, 'warning');
    },
    [messages, setWin],
  );

  // The shown state moved on under a held drag (another node, channel or projection): it ends with the changed-key line
  // and commits nothing (F-105 item 1).
  const askedAt = useRef(askKey);
  useEffect(() => {
    if (askedAt.current === askKey) return;
    askedAt.current = askKey;
    const g = grab.current;
    if (g && !g.pan) cancelDrag(CHANGED_LINE);
  }, [askKey, cancelDrag]);

  // A newer plot under a held drag: the grabbed key must still be the one pressed (F-99 item 2).
  useEffect(() => {
    const g = grab.current;
    if (g?.grabbed && plot && !regrab(plot, g.grabbed)) cancelDrag(CHANGED_LINE);
  }, [plot, cancelDrag]);

  // Escape during a held plot drag cancels it: nothing committed, the preview cleared (01 line 495; F-101 item 1).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || !grab.current) return;
      e.preventDefault();
      e.stopPropagation();
      cancelDrag(undefined, 'escape');
    };
    // The window losing focus during a held drag cancels it too: Windows takes Ctrl+Escape (the duplicate modifier
    // held, then Escape) for its Start menu, and the page never sees the Escape (found with real input).
    const onBlur = () => {
      if (grab.current) cancelDrag(undefined, 'blur');
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('blur', onBlur);
    };
  }, [cancelDrag]);

  // Draw (the preview while dragging).
  useEffect(() => {
    const c = canvasRef.current;
    const p = preview ?? shownPlot;
    if (!c || !p) return;
    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    c.width = Math.round(p.width * dpr);
    c.height = Math.round(p.height * dpr);
    const ctx = c.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    drawPlot(ctx, p, { grid: state?.view.grid ?? true, selected: state?.selectedFrames ?? [] });
  }, [shownPlot, preview, state]);

  const fn = state ? functionOf(state) : '';
  const reshapeParams: Record<string, unknown> = state
    ? {
        nodeId: state.nodeId,
        channel: fn,
        preset,
        ...(state.selectedFrames[0] !== undefined ? { frame: state.selectedFrames[0] } : {}),
      }
    : {};
  const run = (command: string, params: Record<string, unknown>) =>
    actions.run(command, state ? { nodeId: state.nodeId, channel: fn, ...params } : params);
  // A value the person typed in a field (ruling E-53): a refusal goes to the field and the status line, never to a
  // message box (found with real input, F-101 step 7: `run`'s message box held the refused Frame on screen and took
  // the next click, so Constant segment did nothing).
  const typed = (command: string, params: Record<string, unknown>) =>
    actions.submitTyped(command, state ? { nodeId: state.nodeId, channel: fn, ...params } : params);
  const projectionAxis = ((state?.projection ?? '') || 'x') as 'x' | 'y' | 'z';
  /** A control point's value commit: its own coordinate (the effective value less the static offset). */
  const setPoint = (id: string, effective: number) => {
    if (offset === null) return;
    void actions.run('anim.path.point.set', { pointIds: [id], [projectionAxis]: effective - offset });
  };

  const askPreview = (edit: Record<string, unknown>) => {
    if (!engine.functionPlot) return;
    const seq = ++previewSeq.current;
    void engine
      .functionPlot(windowed({ width: size.w, height: size.h, preview: edit }))
      .then((v) => {
        if (seq === previewSeq.current && grab.current) setPreview(parsePlot(v));
      })
      .catch(() => undefined);
  };

  const local = (e: ReactPointerEvent): { x: number; y: number } => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  /** The hit of a held drag in the plot now (the grabbed key by identity); null when it changed under the drag. */
  const hitNow = (g: Grab, p: Plot): PlotHit | null => (g.grabbed ? regrab(p, g.grabbed) : g.hit);

  const onDown = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    // Only the plot of the shown state takes a press (F-105 item 1: the old node's plot may still be drawn).
    if (!plot || !plotCurrent || e.button !== 0) return;
    const { x, y } = local(e);
    try {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    } catch {
      // A synthetic event has no capturable pointer.
    }
    const hit = tool === 'pan' ? ({ kind: 'none' } as const) : hitTest(plot, x, y);
    grab.current = {
      hit,
      grabbed: grabbedOf(plot, hit),
      x0: x,
      y0: y,
      mods: { alt: e.altKey, primary: isMac ? e.metaKey : e.ctrlKey, shift: e.shiftKey },
      moved: false,
      pan: tool === 'pan' ? { frames: plot.frames, values: plot.values } : null,
    };
  };

  const onMove = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const g = grab.current;
    if (!plot) return;
    const { x, y } = local(e);
    if (!g) {
      setHover({ frame: frameAt(plot, x), value: valueAt(plot, y) });
      return;
    }
    if (!g.moved && Math.hypot(x - g.x0, y - g.y0) < 3) return;
    if (!g.moved && g.hit.kind === 'handle' && g.hit.pick) {
      g.hit = pickOnMove(g.hit, x - g.x0, y - g.y0);
      g.grabbed = grabbedOf(plot, g.hit);
    }
    g.moved = true;
    if (g.pan) {
      // The pan tool: the window follows the pointer (frames across, values up).
      const df = ((x - g.x0) / plot.width) * (g.pan.frames[1] - g.pan.frames[0]);
      const dv = ((y - g.y0) / plot.height) * (g.pan.values[1] - g.pan.values[0]);
      setWin({
        frames: [g.pan.frames[0] - df, g.pan.frames[1] - df],
        values: [g.pan.values[0] + dv, g.pan.values[1] + dv],
      });
      return;
    }
    const hit = hitNow(g, plot);
    if (!hit) {
      cancelDrag(CHANGED_LINE);
      return;
    }
    const action = plotAction(hit, g.mods, true);
    const edit = dragEdit(plot, hit, action, x, y);
    // A duplicate previews nothing in the kernel (no such preview): the release adds the copy.
    if (edit && action !== 'duplicate') askPreview(edit);
  };

  const onUp = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const g = grab.current;
    grab.current = null;
    previewSeq.current++;
    setPreview(null);
    const target = e.currentTarget as HTMLElement;
    try {
      if (target.hasPointerCapture(e.pointerId)) target.releasePointerCapture(e.pointerId);
    } catch {
      // A synthetic event has no capturable pointer.
    }
    // The release's outcome on the canvas, for the e2e and the rows (as the Camera view's summary carries its last
    // gesture): what the press grabbed and the action the release took.
    const outcome = (what: Record<string, unknown>) => {
      target.setAttribute('data-tt-gesture', JSON.stringify(what));
    };
    if (!g) return;
    if (g.pan) {
      outcome({ pan: true, moved: g.moved });
      return;
    }
    if (!plot || !state) return;
    if (!plotCurrent) {
      outcome({ hit: 'changed' });
      messages.status(CHANGED_LINE, 'warning');
      return;
    }
    const hit = hitNow(g, plot);
    if (!hit) {
      outcome({ hit: 'changed' });
      messages.status(CHANGED_LINE, 'warning');
      return;
    }
    const action = plotAction(hit, g.mods, g.moved);
    outcome({
      hit: hit.kind,
      action,
      moved: g.moved,
      offset: offset !== null,
      at: [Math.round(g.x0), Math.round(g.y0)],
      plot: [plot.width, plot.height],
      tool,
    });
    // The commit is computed from the release position, under the move's constraints (F-99 item 1).
    const { x, y } = local(e);
    const edit = g.moved ? dragEdit(plot, hit, action, x, y) : null;
    const key = hit.kind === 'key' || hit.kind === 'handle' ? plot.keys[hit.index] : undefined;
    const point = hit.kind === 'controlPoint' ? plot.controlPoints[hit.index] : undefined;
    switch (action) {
      case 'add':
        if (hit.kind === 'curve') void run('anim.function.key.add', { frame: Math.round(hit.frame) });
        return;
      case 'remove':
        if (key) void run('anim.function.key.remove', { frames: [key.frame] });
        return;
      case 'select': {
        const id = key?.id ?? point?.id;
        if (id) void actions.run('edit.selection.set', { context: 'functionEditor', ids: [id] });
        return;
      }
      case 'duplicate':
        if (key && edit)
          void run('anim.function.key.duplicate', { frame: key.frame, toFrame: edit['newFrame'] });
        return;
      case 'timing':
      case 'handle':
        if (edit) void run('anim.function.key.set', edit);
        return;
      case 'value':
        // The command takes the channel's own value: a path projection's effective value less its static offset,
        // which comes from the plot's own answer; unknown, nothing is committed (F-99 item 4).
        if (edit && typeof edit['value'] === 'number' && offset !== null)
          void run('anim.function.key.set', { ...edit, value: edit['value'] - offset });
        return;
      case 'point':
        if (point && edit && typeof edit['value'] === 'number') setPoint(point.id, edit['value']);
        return;
      default:
        return;
    }
  };

  // No field shows (or commits) values of a plot that is not the shown state's (F-105 item 1).
  const selectedKey =
    (plotCurrent ? shownPlot?.keys.find((k) => state?.selectedFrames.includes(k.frame)) : undefined) ?? null;
  const selectedPoint = (plotCurrent ? shownPlot?.controlPoints.find((c) => c.selected) : undefined) ?? null;
  const listed = shownChannels.find((c) => c.channel === state?.channel);
  const spline = listed?.curveType === 'spline';
  const view = (params: Record<string, unknown>) => actions.run('anim.functionEditor.view.set', params);
  const zoomBy = (z: 'zoomX' | 'zoomY', f: number) => {
    if (!state) return;
    // A panned window zooms about its middle; the kernel's zoom is set as well (its view state).
    if (win) {
      const scale = (r: readonly [number, number]): [number, number] => {
        const mid = (r[0] + r[1]) / 2;
        const half = (r[1] - r[0]) / 2 / f;
        return [mid - half, mid + half];
      };
      setWin(z === 'zoomX' ? { ...win, frames: scale(win.frames) } : { ...win, values: scale(win.values) });
    }
    void view({ [z]: state.view[z] * f });
  };
  const shownValue = (v: number) => (dist ? dist.format(v * factor) : tidy(v));
  const readout = hover ?? selectedKey ?? selectedPoint ?? null;
  const side = state?.view.panelSide ?? 'left';
  const panelFirst = side === 'left' || side === 'top';
  const rowLayout = side === 'left' || side === 'right';

  /** A handle's angle or length field (05 lines 769-770, 834): the other member kept, committed as `{dt, dv}`. */
  const handleField = (which: 'left' | 'right', member: 'angle' | 'length') => {
    if (!selectedKey) return null;
    const o = which === 'left' ? selectedKey.leftOffset : selectedKey.rightOffset;
    const f = o ? handleFields(o, which, factor) : { angle: 0, length: 0 };
    const id = `functionEditor.${which}${member === 'angle' ? 'Angle' : 'Length'}`;
    const label = `${which === 'left' ? 'Left' : 'Right'} handle ${member}${member === 'angle' ? ' (°)' : ''}`;
    return (
      <label key={id} className="field">
        {label}{' '}
        <NumericField
          id={id}
          label={label}
          value={f[member]}
          range={member === 'angle' ? { min: -90, max: 90 } : { min: 0 }}
          command="anim.function.key.set"
          disabled={!spline || !o}
          disabledReason="handles are shown for spline keys only (05 line 834)"
          onCommit={(v) =>
            typed('anim.function.key.set', {
              frame: selectedKey.frame,
              [which]: handleOffset(
                member === 'angle' ? v : f.angle,
                member === 'length'
                  ? v
                  : f.length > 0
                    ? f.length
                    : defaultHandleLength(
                        (shownPlot?.keys ?? []).map((k) => k.frame),
                        selectedKey.frame,
                        which,
                      ),
                which,
                factor,
              ),
            })
          }
        />
      </label>
    );
  };

  const values = state?.view.showPanel !== false && (selectedKey ?? selectedPoint) && (
    <div
      className="function-editor-values"
      data-tt-role="group"
      data-tt-id="functionEditor.values"
      style={rowLayout ? { width: 200, flex: 'none', overflow: 'auto' } : { flex: 'none' }}
    >
      {selectedKey && (
        <>
          <NumericField
            id="functionEditor.frame"
            label="Frame"
            value={selectedKey.frame}
            range={{ min: 1, integer: true }}
            command="anim.function.key.set"
            onCommit={(v) => typed('anim.function.key.set', { frame: selectedKey.frame, newFrame: v })}
          />
          <NumericField
            id="functionEditor.value"
            label={dist ? `Value (${dist.unit})` : 'Value'}
            value={dist ? dist.shown(selectedKey.value) : selectedKey.value}
            range={shownPlot?.whole ? { integer: true } : {}}
            command="anim.function.key.set"
            disabled={offset === null}
            disabledReason="the plot's static offset is not known yet"
            {...(dist ? { format: dist.format, parse: dist.parse } : {})}
            onCommit={(v) =>
              offset === null
                ? Promise.resolve(null)
                : typed('anim.function.key.set', {
                    frame: selectedKey.frame,
                    value: (dist ? dist.stored(v) : v) - offset,
                  })
            }
          />
          {handleField('left', 'angle')}
          {handleField('left', 'length')}
          {handleField('right', 'angle')}
          {handleField('right', 'length')}
          <label>
            <input
              type="checkbox"
              data-tt-role="toggle"
              data-tt-id="functionEditor.constant"
              data-tt-command="anim.function.key.set"
              checked={selectedKey.constant}
              onChange={(e) =>
                void run('anim.function.key.set', {
                  frame: selectedKey.frame,
                  constantSegment: e.target.checked,
                })
              }
            />
            Constant segment
          </label>
        </>
      )}
      {!selectedKey && selectedPoint && (
        <>
          <div className="field">
            Frame{' '}
            <span data-tt-role="text" data-tt-id="functionEditor.pointFrame">
              {tidy(selectedPoint.frame)}
            </span>
          </div>
          <NumericField
            id="functionEditor.pointValue"
            label={dist ? `Value (${dist.unit})` : 'Value'}
            value={dist ? dist.shown(selectedPoint.value) : selectedPoint.value}
            range={{}}
            command="anim.path.point.set"
            disabled={offset === null}
            disabledReason="the plot's static offset is not known yet"
            {...(dist ? { format: dist.format, parse: dist.parse } : {})}
            onCommit={(v) =>
              offset === null
                ? Promise.resolve(null)
                : actions.submitTyped('anim.path.point.set', {
                    pointIds: [selectedPoint.id],
                    [projectionAxis]: (dist ? dist.stored(v) : v) - offset,
                  })
            }
          />
        </>
      )}
    </div>
  );

  return (
    <div
      className="function-editor"
      // The panel fills its dock area and the plot takes what the header, the tools and the values leave (the canvas
      // never sizes its own box: drawn at the device pixel ratio with no size of its own, it grew at every measure and
      // pushed the values below the window; the C6.2b OS-form rows; as the Timeline's, M5 C5.1b).
      style={{ display: 'flex', flexDirection: 'column', height: '100%', minHeight: 0, overflow: 'hidden' }}
      data-tt-role="panel"
      data-tt-id="functionEditor"
      data-tt-label="Function editor"
    >
      <header className="function-editor-header">
        <span data-tt-role="text" data-tt-id="functionEditor.header">
          {state
            ? `${channelLabel(state.channel)}${
                state.channel === PATH
                  ? ` (${(state.projection || 'x').toUpperCase()})`
                  : state.channel === PIVOT_X || state.channel === PIVOT_Y
                    ? ` (${state.channel === PIVOT_X ? 'X' : 'Y'})`
                    : ''
              } — ${
                nodeName?.id === state.nodeId ? nodeName.name : state.nodeId
              }${stagingEmpty === true && currentId === state.nodeId ? ' (current element)' : ''}`
            : 'Nothing selected'}
        </span>
        {state && (
          <button
            type="button"
            data-tt-role="toggle"
            data-tt-id="functionEditor.showToolbars"
            data-tt-command="anim.functionEditor.view.set"
            data-tt-params={JSON.stringify({ showToolbars: !state.view.showToolbars })}
            aria-pressed={state.view.showToolbars}
            onClick={() => void view({ showToolbars: !state.view.showToolbars })}
          >
            Tool bars
          </button>
        )}
      </header>
      {state?.view.showToolbars && (
        <div className="function-editor-toolbar" role="toolbar">
          {(['select', 'pan'] as const).map((t) => (
            <button
              key={t}
              type="button"
              data-tt-role="button"
              data-tt-id={`functionEditor.tool.${t}`}
              data-tt-gui-only="navigate"
              aria-pressed={tool === t}
              onClick={() => {
                setTool(t);
              }}
            >
              {t === 'select' ? 'Select' : 'Pan'}
            </button>
          ))}
          <select
            aria-label="Channel"
            data-tt-role="list"
            data-tt-id="functionEditor.channel"
            data-tt-command="anim.functionEditor.open"
            value={state.channel === PIVOT_Y ? PIVOT_X : state.channel}
            onChange={runChosen(actions)}
          >
            {/* 05 line 829: the pivot path is one entry; its coordinate is the projection selector's (line 831). */}
            {shownChannels
              .filter((c) => c.channel !== PIVOT_Y)
              .map((c) => (
                <option
                  key={c.channel}
                  value={c.channel}
                  {...optionRef(
                    'functionEditor.channel',
                    c.channel,
                    channelLabel(c.channel),
                    'anim.functionEditor.open',
                    { nodeId: state.nodeId, channel: c.channel },
                  )}
                >
                  {channelLabel(c.channel)}
                </option>
              ))}
          </select>
          {(state.channel === PIVOT_X || state.channel === PIVOT_Y) && (
            <select
              aria-label="Pivot projection"
              data-tt-role="list"
              data-tt-id="functionEditor.pivotProjection"
              data-tt-command="anim.functionEditor.open"
              value={state.channel}
              onChange={runChosen(actions)}
            >
              {[PIVOT_X, PIVOT_Y].map((c) => (
                <option
                  key={c}
                  value={c}
                  {...optionRef(
                    'functionEditor.pivotProjection',
                    c === PIVOT_X ? 'x' : 'y',
                    c === PIVOT_X ? 'Pivot X' : 'Pivot Y',
                    'anim.functionEditor.open',
                    { nodeId: state.nodeId, channel: c },
                  )}
                >
                  {c === PIVOT_X ? 'Pivot X' : 'Pivot Y'}
                </option>
              ))}
            </select>
          )}
          {state.channel === PATH && (
            <select
              aria-label="Projection"
              data-tt-role="list"
              data-tt-id="functionEditor.projection"
              data-tt-command="anim.functionEditor.open"
              value={state.projection || 'x'}
              onChange={runChosen(actions)}
            >
              {['x', 'y', 'z'].map((q) => (
                <option
                  key={q}
                  value={q}
                  {...optionRef('functionEditor.projection', q, q.toUpperCase(), 'anim.functionEditor.open', {
                    nodeId: state.nodeId,
                    channel: PATH,
                    projection: q,
                  })}
                >
                  {q.toUpperCase()}
                </option>
              ))}
            </select>
          )}
          {/* The curve type selector (05 line 830: only the types allowed for the channel are enabled). The motion path
              has no curve type (`anim.function.list`: null, no type allowed; its points' TCB shape it, 05 §9): the
              selector is shown disabled, a placeholder that sends nothing (F-101 step 2). */}
          {listed && !listed.curveType && (
            <select
              aria-label="Curve type"
              data-tt-role="list"
              data-tt-id="functionEditor.curveType"
              data-tt-gui-only="placeholder"
              value=""
              disabled
              title="The motion path has no curve type: its points' tension, continuity and bias shape it"
            >
              <option value="">none</option>
            </select>
          )}
          {listed?.curveType && (
            <select
              aria-label="Curve type"
              data-tt-role="list"
              data-tt-id="functionEditor.curveType"
              data-tt-command="anim.function.curveType.set"
              value={listed.curveType}
              onChange={runChosen(actions)}
            >
              {['spline', 'interpolation', 'velocityBased'].map((t) => (
                <option
                  key={t}
                  value={t}
                  disabled={!listed.allowedCurveTypes.includes(t)}
                  {...optionRef('functionEditor.curveType', t, t, 'anim.function.curveType.set', {
                    nodeId: state.nodeId,
                    channel: fn,
                    curveType: t,
                  })}
                >
                  {t}
                </option>
              ))}
            </select>
          )}
          <button
            type="button"
            data-tt-role="toggle"
            data-tt-id="functionEditor.grid"
            data-tt-command="anim.functionEditor.view.set"
            aria-pressed={state.view.grid}
            onClick={() => void view({ grid: !state.view.grid })}
          >
            Grid
          </button>
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="functionEditor.fit"
            data-tt-command="anim.functionEditor.view.set"
            data-tt-params={JSON.stringify({ fit: true })}
            onClick={() => {
              setWin(null);
              void view({ fit: true });
            }}
          >
            Fit
          </button>
          {(['zoomX', 'zoomY'] as const).map((z) =>
            [
              ['in', 2],
              ['out', 0.5],
            ].map(([dir, f]) => (
              <button
                key={`${z}-${String(dir)}`}
                type="button"
                data-tt-role="button"
                data-tt-id={`functionEditor.${z}.${String(dir)}`}
                data-tt-command="anim.functionEditor.view.set"
                onClick={() => {
                  zoomBy(z, Number(f));
                }}
              >
                {`${z === 'zoomX' ? 'Frames' : 'Values'} ${dir === 'in' ? '+' : '−'}`}
              </button>
            )),
          )}
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="functionEditor.addKey"
            data-tt-command="anim.function.key.add"
            onClick={() =>
              void run('anim.function.key.add', {
                frame: state.selectedFrames[0] ?? shownPlot?.currentFrame.frame ?? 1,
              })
            }
          >
            Add key
          </button>
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="functionEditor.deleteKey"
            data-tt-command="anim.function.key.remove anim.path.point.remove"
            disabled={state.selectedFrames.length === 0 && !selectedPoint}
            onClick={() =>
              void (selectedPoint
                ? actions.run('anim.path.point.remove', { pointIds: [selectedPoint.id] })
                : run('anim.function.key.remove', { frames: state.selectedFrames }))
            }
          >
            Delete key
          </button>
          {state.channel === PATH && (
            <button
              type="button"
              data-tt-role="button"
              data-tt-id="functionEditor.lockInTime"
              data-tt-command="anim.path.point.set"
              disabled={!selectedPoint}
              title={
                selectedPoint
                  ? 'Turn the selected control point into a keyframe (05 line 852)'
                  : 'Select a control point first (05 line 852)'
              }
              {...(selectedPoint
                ? { 'data-tt-params': JSON.stringify({ pointIds: [selectedPoint.id], lockInTime: true }) }
                : {})}
              onClick={() => {
                if (selectedPoint)
                  void actions.run('anim.path.point.set', { pointIds: [selectedPoint.id], lockInTime: true });
              }}
            >
              Lock in time
            </button>
          )}
          <label className="function-editor-sync">
            <input
              type="checkbox"
              data-tt-role="toggle"
              data-tt-id="functionEditor.syncFrame"
              data-tt-command="anim.functionEditor.syncFrame.set"
              checked={state.syncFrame}
              onChange={(e) =>
                void actions.run('anim.functionEditor.syncFrame.set', { enabled: e.target.checked })
              }
            />
            Sync current frame
          </label>
          {/* Reshape (05 §11.4): the preset is chosen, then applied with the button (every option of a commanded list
              declares its reference, C43B-R2-03; the chooser sends nothing, the button sends the preset chosen). */}
          <select
            aria-label="Reshape preset"
            data-tt-role="list"
            data-tt-id="functionEditor.reshapePreset"
            data-tt-gui-only="typing"
            value={preset}
            onChange={(e) => {
              setPreset(e.target.value);
            }}
          >
            {EASINGS.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
          </select>
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="functionEditor.reshape"
            data-tt-command="anim.function.preset.apply"
            data-tt-params={JSON.stringify(reshapeParams)}
            onClick={() => {
              void actions.run('anim.function.preset.apply', reshapeParams);
            }}
          >
            Reshape
          </button>
          <button
            type="button"
            data-tt-role="toggle"
            data-tt-id="functionEditor.showPanel"
            data-tt-command="anim.functionEditor.view.set"
            data-tt-params={JSON.stringify({ showPanel: !state.view.showPanel })}
            aria-pressed={state.view.showPanel}
            onClick={() => void view({ showPanel: !state.view.showPanel })}
          >
            Editing panel
          </button>
          <select
            aria-label="Editing panel side"
            data-tt-role="list"
            data-tt-id="functionEditor.panelSide"
            data-tt-command="anim.functionEditor.view.set"
            value={side}
            onChange={runChosen(actions)}
          >
            {SIDES.map((s) => (
              <option
                key={s}
                value={s}
                {...optionRef('functionEditor.panelSide', s, s, 'anim.functionEditor.view.set', {
                  panelSide: s,
                })}
              >
                {s}
              </option>
            ))}
          </select>
        </div>
      )}
      <div
        className="function-editor-body"
        data-side={side}
        style={{
          display: 'flex',
          flexDirection: rowLayout
            ? panelFirst
              ? 'row'
              : 'row-reverse'
            : panelFirst
              ? 'column'
              : 'column-reverse',
          flex: 1,
          minHeight: 0,
        }}
      >
        {values}
        <div
          className="function-editor-plot"
          ref={boxRef}
          style={{ position: 'relative', flex: 1, minHeight: 0, minWidth: 0 }}
        >
          <canvas
            ref={canvasRef}
            style={{
              position: 'absolute',
              inset: 0,
              width: '100%',
              height: '100%',
              cursor: tool === 'pan' ? 'grab' : 'default',
            }}
            data-tt-role="canvas"
            data-tt-id="functionEditor.plot"
            {...(shownPlot ? { 'data-tt-value': plotSummary(shownPlot) } : {})}
            onPointerDown={onDown}
            onPointerMove={onMove}
            onPointerUp={onUp}
            onPointerLeave={() => {
              setHover(null);
            }}
            onPointerCancel={() => {
              cancelDrag(undefined, 'pointercancel');
            }}
            onLostPointerCapture={() => {
              // A lost capture cancels the gesture (F-101 item 1); after a release the grab is already gone.
              if (grab.current) cancelDrag(undefined, 'lostCapture');
            }}
          />
        </div>
      </div>
      {/* The readout keeps its line when empty: its text appearing on hover resized the plot under the pointer, and
          the points moved away from a press (found with real input: a control point moved 8.5 pixels). */}
      <div
        className="function-editor-readout"
        data-tt-role="text"
        data-tt-id="functionEditor.readout"
        style={{ minHeight: '1.4em', whiteSpace: 'nowrap', overflow: 'hidden' }}
      >
        {readout ? `Frame ${tidy(readout.frame)} · Value ${shownValue(readout.value)}` : ''}
      </div>
    </div>
  );
}

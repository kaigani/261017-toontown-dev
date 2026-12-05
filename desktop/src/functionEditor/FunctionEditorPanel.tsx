// The function editor panel (05 §11; M6 C6.2b, design note 10 §3). The kernel holds the editor's state
// (`anim.functionEditor.get`, announced by the host-only `shell.functionEditor`) and computes the plot (`function_plot`);
// this panel draws them and sends one command per gesture. A drag previews through the plot read (`preview`), so the
// committed curve equals the last preview (F-33).
import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';

import { useActions } from '../shell/actionsApi';
import { NumericField } from '../shell/NumericField';
import { useShell } from '../state/context';
import {
  drawPlot,
  frameAt,
  hitTest,
  parsePlot,
  timingRange,
  valueAt,
  type Plot,
  type PlotHit,
} from './plot';

/** `anim.functionEditor.get`'s answer (ruling F-61). */
export interface EditorState {
  nodeId: string;
  channel: string;
  projection: string;
  selectedFrames: number[];
  syncFrame: boolean;
  view: { grid: boolean; zoomX: number; zoomY: number; showPanel: boolean; showToolbars: boolean; panelSide: string };
}

/** One channel of `anim.function.list`. */
export interface ListedChannel {
  channel: string;
  curveType: string | null;
  keyCount: number;
  allowedCurveTypes: string[];
}

/** The path channel: its plot is one projection (05 §11.4); its key commands name `position.<axis>`. */
export const PATH = 'position';
export const EASINGS = [
  'constant',
  'linear',
  'easeInOut',
  'fastInOut',
  'extremeEaseInOut',
  'extremeFastInOut',
  'slowAcceleration',
  'slowDeceleration',
] as const;

/** The channel the key commands take: a path projection's coordinate, else the channel. */
export function functionOf(s: Pick<EditorState, 'channel' | 'projection'>): string {
  return s.channel === PATH ? `${PATH}.${s.projection || 'x'}` : s.channel;
}

export function editorStateOf(v: unknown): EditorState | null {
  if (typeof v !== 'object' || v === null) return null;
  const o = v as Record<string, unknown>;
  const view = (typeof o['view'] === 'object' && o['view'] !== null ? o['view'] : {}) as Record<string, unknown>;
  if (typeof o['nodeId'] !== 'string' || typeof o['channel'] !== 'string') return null;
  return {
    nodeId: o['nodeId'],
    channel: o['channel'],
    projection: typeof o['projection'] === 'string' ? o['projection'] : '',
    selectedFrames: Array.isArray(o['selectedFrames'])
      ? (o['selectedFrames'] as unknown[]).filter((f): f is number => typeof f === 'number')
      : [],
    syncFrame: o['syncFrame'] === true,
    view: {
      grid: view['grid'] !== false,
      zoomX: typeof view['zoomX'] === 'number' ? view['zoomX'] : 1,
      zoomY: typeof view['zoomY'] === 'number' ? view['zoomY'] : 1,
      showPanel: view['showPanel'] !== false,
      showToolbars: view['showToolbars'] !== false,
      panelSide: typeof view['panelSide'] === 'string' ? view['panelSide'] : 'right',
    },
  };
}

/** The interim modifiers of the plot (SI-237, SI-241). */
export function plotAction(
  hit: PlotHit,
  mods: { alt: boolean; primary: boolean; shift: boolean },
  moved: boolean,
): 'add' | 'remove' | 'duplicate' | 'timing' | 'value' | 'handle' | 'select' | 'none' {
  if (!moved) {
    if (mods.alt && hit.kind === 'curve') return 'add';
    if (mods.alt && hit.kind === 'key') return 'remove';
    return hit.kind === 'key' || hit.kind === 'controlPoint' ? 'select' : 'none';
  }
  if (hit.kind === 'handle') return 'handle';
  if (hit.kind !== 'key') return 'none';
  if (mods.primary) return 'duplicate';
  if (mods.shift) return 'timing';
  return 'value';
}

/** The dragged key's edit (`anim.function.key.set`'s `preview` and parameters but the node and channel). */
export function dragEdit(
  plot: Plot,
  hit: PlotHit,
  action: ReturnType<typeof plotAction>,
  x: number,
  y: number,
): Record<string, unknown> | null {
  if (hit.kind === 'handle') {
    const k = plot.keys[hit.index];
    if (!k) return null;
    return { frame: k.frame, [hit.side]: { dt: frameAt(plot, x) - k.frame, dv: valueAt(plot, y) - k.value } };
  }
  if (hit.kind !== 'key') return null;
  const k = plot.keys[hit.index];
  if (!k) return null;
  if (action === 'value') return { frame: k.frame, value: valueAt(plot, y) };
  if (action === 'timing' || action === 'duplicate') {
    const [lo, hi] = action === 'timing' ? timingRange(plot, hit.index) : [-Infinity, Infinity];
    return { frame: k.frame, newFrame: Math.min(hi, Math.max(lo, Math.round(frameAt(plot, x)))) };
  }
  return null;
}

interface Grab {
  readonly hit: PlotHit;
  readonly x0: number;
  readonly y0: number;
  readonly mods: { alt: boolean; primary: boolean; shift: boolean };
  moved: boolean;
  edit: Record<string, unknown> | null;
}

const isMac = typeof navigator !== 'undefined' && /mac/i.test(navigator.platform);

export function FunctionEditorPanel() {
  const { engine } = useShell();
  const actions = useActions();
  const [state, setState] = useState<EditorState | null>(null);
  const [channels, setChannels] = useState<ListedChannel[]>([]);
  const [plot, setPlot] = useState<Plot | null>(null);
  const [preview, setPreview] = useState<Plot | null>(null);
  const [size, setSize] = useState<{ w: number; h: number }>({ w: 0, h: 0 });
  const [revision, setRevision] = useState(0);
  /** The static offset of a path projection (effective = animated + offset; 05 line 836): from the kernel's two reads. */
  const [offset, setOffset] = useState(0);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const boxRef = useRef<HTMLDivElement | null>(null);
  const grab = useRef<Grab | null>(null);
  const plotSeq = useRef(0);
  const previewSeq = useRef(0);

  const readState = useCallback(() => {
    void engine
      .run('anim.functionEditor.get', {})
      .done.then((env) => {
        setState(env.status === 'ok' ? editorStateOf(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine]);

  // The state at mount and on its notice; the plot again on a document or context change (D-86 item 2: read again once
  // subscribed).
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let stopped = false;
    readState();
    void engine
      .onEvent((e) => {
        if (e.name === 'shell.functionEditor') setState(editorStateOf(e.payload));
        else if (e.name === 'doc.changed' || e.name === 'app.context.changed') setRevision((r) => r + 1);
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
      unlisten?.();
    };
  }, [engine, readState]);

  // The channel picker's list for the node shown.
  useEffect(() => {
    if (!state) {
      setChannels([]);
      return;
    }
    void engine
      .run('anim.function.list', { nodeId: state.nodeId })
      .done.then((env) => {
        const list = (env.result as { channels?: ListedChannel[] } | undefined)?.channels;
        setChannels(env.status === 'ok' && Array.isArray(list) ? list : []);
      })
      .catch(() => undefined);
  }, [engine, state?.nodeId, revision, state]);

  // The plot's size follows the panel's.
  useEffect(() => {
    const box = boxRef.current;
    if (!box || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      setSize({ w: Math.max(1, Math.floor(box.clientWidth)), h: Math.max(1, Math.floor(box.clientHeight)) });
    });
    ro.observe(box);
    return () => {
      ro.disconnect();
    };
  }, []);

  // The plot: asked again when the state, the document, the frame or the size changes; the newest answer wins.
  useEffect(() => {
    if (!state || size.w < 1 || size.h < 1 || !engine.functionPlot) {
      setPlot(null);
      return;
    }
    const seq = ++plotSeq.current;
    void engine
      .functionPlot({ width: size.w, height: size.h })
      .then((v) => {
        if (seq === plotSeq.current) setPlot(parsePlot(v));
      })
      .catch(() => {
        if (seq === plotSeq.current) setPlot(null);
      });
  }, [engine, state, size, revision]);

  // A path projection's static offset: the plot's effective values against the channel's own (05 line 836).
  useEffect(() => {
    if (!state || state.channel !== PATH || !plot || plot.keys.length === 0) {
      setOffset(0);
      return;
    }
    void engine
      .run('anim.function.get', { nodeId: state.nodeId, channel: functionOf(state) })
      .done.then((env) => {
        const keys = (env.result as { keys?: { frame: number; value: number }[] } | undefined)?.keys ?? [];
        const k = plot.keys[0];
        const own = keys.find((q) => q.frame === k?.frame);
        setOffset(k && own ? k.value - own.value : 0);
      })
      .catch(() => undefined);
  }, [engine, state, plot]);

  // Draw (the preview while dragging).
  useEffect(() => {
    const c = canvasRef.current;
    const p = preview ?? plot;
    if (!c || !p) return;
    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    c.width = Math.round(p.width * dpr);
    c.height = Math.round(p.height * dpr);
    const ctx = c.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    drawPlot(ctx, p, { grid: state?.view.grid ?? true, selected: state?.selectedFrames ?? [] });
  }, [plot, preview, state]);

  const fn = state ? functionOf(state) : '';
  const run = (command: string, params: Record<string, unknown>) =>
    actions.run(command, state ? { nodeId: state.nodeId, channel: fn, ...params } : params);

  const askPreview = (edit: Record<string, unknown>) => {
    if (!engine.functionPlot) return;
    const seq = ++previewSeq.current;
    void engine
      .functionPlot({ width: size.w, height: size.h, preview: edit })
      .then((v) => {
        if (seq === previewSeq.current && grab.current) setPreview(parsePlot(v));
      })
      .catch(() => undefined);
  };

  const local = (e: ReactPointerEvent): { x: number; y: number } => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  const onDown = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    if (!plot || e.button !== 0) return;
    const { x, y } = local(e);
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    grab.current = {
      hit: hitTest(plot, x, y),
      x0: x,
      y0: y,
      mods: { alt: e.altKey, primary: isMac ? e.metaKey : e.ctrlKey, shift: e.shiftKey },
      moved: false,
      edit: null,
    };
  };

  const onMove = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const g = grab.current;
    if (!g || !plot) return;
    const { x, y } = local(e);
    if (!g.moved && Math.hypot(x - g.x0, y - g.y0) < 3) return;
    g.moved = true;
    const action = plotAction(g.hit, g.mods, true);
    g.edit = dragEdit(plot, g.hit, action, x, y);
    // A duplicate previews nothing in the kernel (no such preview): the release adds the copy.
    if (g.edit && action !== 'duplicate') askPreview(g.edit);
  };

  const onUp = (e: ReactPointerEvent<HTMLCanvasElement>) => {
    const g = grab.current;
    grab.current = null;
    previewSeq.current++;
    setPreview(null);
    (e.currentTarget as HTMLElement).releasePointerCapture?.(e.pointerId);
    if (!g || !plot || !state) return;
    const action = plotAction(g.hit, g.mods, g.moved);
    const key = g.hit.kind === 'key' || g.hit.kind === 'handle' ? plot.keys[g.hit.index] : undefined;
    switch (action) {
      case 'add':
        if (g.hit.kind === 'curve') void run('anim.function.key.add', { frame: Math.round(g.hit.frame) });
        return;
      case 'remove':
        if (key) void run('anim.function.key.remove', { frames: [key.frame] });
        return;
      case 'select':
        if (key?.id) void actions.run('edit.selection.set', { context: 'functionEditor', ids: [key.id] });
        return;
      case 'duplicate':
        if (key && g.edit) void run('anim.function.key.duplicate', { frame: key.frame, toFrame: g.edit['newFrame'] });
        return;
      case 'timing':
      case 'handle':
        if (g.edit) void run('anim.function.key.set', g.edit);
        return;
      case 'value':
        // The command takes the channel's own value: a path projection's effective value less its static offset.
        if (g.edit && typeof g.edit['value'] === 'number')
          void run('anim.function.key.set', { ...g.edit, value: g.edit['value'] - offset });
        return;
      default:
        return;
    }
  };

  const selectedKey = plot?.keys.find((k) => state?.selectedFrames.includes(k.frame)) ?? null;
  const listed = channels.find((c) => c.channel === state?.channel);
  const view = (params: Record<string, unknown>) => actions.run('anim.functionEditor.view.set', params);

  return (
    <div className="function-editor" data-tt-role="panel" data-tt-id="functionEditor" data-tt-label="Function editor">
      <header className="function-editor-header" data-tt-role="text" data-tt-id="functionEditor.header">
        {state ? `${state.channel}${state.channel === PATH ? ` (${state.projection || 'x'})` : ''} — ${state.nodeId}` : 'Nothing selected'}
      </header>
      {state && (state.view.showToolbars ?? true) && (
        <div className="function-editor-toolbar" role="toolbar">
          <select
            aria-label="Channel"
            data-tt-role="list"
            data-tt-id="functionEditor.channel"
            data-tt-command="anim.functionEditor.open"
            value={state.channel}
            onChange={(e) => {
              void actions.run('anim.functionEditor.open', { nodeId: state.nodeId, channel: e.target.value });
            }}
          >
            {channels.map((c) => (
              <option key={c.channel} value={c.channel}>
                {c.channel}
              </option>
            ))}
          </select>
          {state.channel === PATH && (
            <select
              aria-label="Projection"
              data-tt-role="list"
              data-tt-id="functionEditor.projection"
              data-tt-command="anim.functionEditor.open"
              value={state.projection || 'x'}
              onChange={(e) => {
                void actions.run('anim.functionEditor.open', {
                  nodeId: state.nodeId,
                  channel: PATH,
                  projection: e.target.value,
                });
              }}
            >
              {['x', 'y', 'z'].map((q) => (
                <option key={q} value={q}>
                  {q.toUpperCase()}
                </option>
              ))}
            </select>
          )}
          {listed?.curveType && (
            <select
              aria-label="Curve type"
              data-tt-role="list"
              data-tt-id="functionEditor.curveType"
              data-tt-command="anim.function.curveType.set"
              value={listed.curveType}
              onChange={(e) => {
                void run('anim.function.curveType.set', { curveType: e.target.value });
              }}
            >
              {['spline', 'interpolation', 'velocityBased'].map((t) => (
                <option key={t} value={t} disabled={!listed.allowedCurveTypes.includes(t)}>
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
            onClick={() => void view({ fit: true })}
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
                onClick={() => void view({ [z]: state.view[z] * Number(f) })}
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
            onClick={() => void run('anim.function.key.add', { frame: state.selectedFrames[0] ?? plot?.currentFrame.frame ?? 1 })}
          >
            Add key
          </button>
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="functionEditor.deleteKey"
            data-tt-command="anim.function.key.remove"
            disabled={state.selectedFrames.length === 0}
            onClick={() => void run('anim.function.key.remove', { frames: state.selectedFrames })}
          >
            Delete key
          </button>
          <label className="function-editor-sync">
            <input
              type="checkbox"
              data-tt-role="toggle"
              data-tt-id="functionEditor.syncFrame"
              data-tt-command="anim.functionEditor.syncFrame.set"
              checked={state.syncFrame}
              onChange={(e) => void actions.run('anim.functionEditor.syncFrame.set', { enabled: e.target.checked })}
            />
            Sync current frame
          </label>
          <select
            aria-label="Reshape"
            data-tt-role="list"
            data-tt-id="functionEditor.reshape"
            data-tt-command="anim.function.preset.apply"
            value=""
            onChange={(e) => {
              const preset = e.target.value;
              if (preset)
                void run('anim.function.preset.apply', {
                  preset,
                  ...(state.selectedFrames[0] !== undefined ? { frame: state.selectedFrames[0] } : {}),
                });
            }}
          >
            <option value="">Reshape…</option>
            {EASINGS.map((p) => (
              <option key={p} value={p}>
                {p}
              </option>
            ))}
          </select>
        </div>
      )}
      <div className="function-editor-body" data-side={state?.view.panelSide ?? 'right'}>
        <div className="function-editor-plot" ref={boxRef}>
          <canvas
            ref={canvasRef}
            data-tt-role="canvas"
            data-tt-id="functionEditor.plot"
            onPointerDown={onDown}
            onPointerMove={onMove}
            onPointerUp={onUp}
            onPointerCancel={() => {
              grab.current = null;
              setPreview(null);
            }}
          />
        </div>
        {state?.view.showPanel !== false && selectedKey && (
          <div className="function-editor-values" data-tt-role="group" data-tt-id="functionEditor.values">
            <NumericField
              id="functionEditor.frame"
              label="Frame"
              value={selectedKey.frame}
              range={{ min: 1, integer: true }}
              command="anim.function.key.set"
              onCommit={(v) => run('anim.function.key.set', { frame: selectedKey.frame, newFrame: v })}
            />
            <NumericField
              id="functionEditor.value"
              label="Value"
              value={selectedKey.value}
              range={{}}
              command="anim.function.key.set"
              onCommit={(v) => run('anim.function.key.set', { frame: selectedKey.frame, value: v - offset })}
            />
            <label>
              <input
                type="checkbox"
                data-tt-role="toggle"
                data-tt-id="functionEditor.constant"
                data-tt-command="anim.function.key.set"
                checked={selectedKey.constant}
                onChange={(e) =>
                  void run('anim.function.key.set', { frame: selectedKey.frame, constantSegment: e.target.checked })
                }
              />
              Constant segment
            </label>
          </div>
        )}
      </div>
    </div>
  );
}

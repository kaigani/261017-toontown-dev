// The function editor panel (05 §11; M6 C6.2b, design note 10 §3). The kernel holds the editor's state
// (`anim.functionEditor.get`, announced by the host-only `shell.functionEditor`) and computes the plot (`function_plot`);
// this panel draws them and sends one command per gesture. A drag previews through the plot read (`preview`), so the
// committed curve equals the last preview (F-33).
import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';

import { useActions } from '../shell/actionsApi';
import { optionRef, runChosen } from '../shell/listControl';
import { NumericField } from '../shell/NumericField';
import { useShell } from '../state/context';
import {
  dragEdit,
  EASINGS,
  editorStateOf,
  functionOf,
  PATH,
  plotAction,
  type EditorState,
  type ListedChannel,
} from './editor';
import { drawPlot, hitTest, parsePlot, plotSummary, type Plot, type PlotHit } from './plot';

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
  // The Reshape preset chosen (applied by the Reshape button).
  const [preset, setPreset] = useState<string>(EASINGS[0]);
  const [revision, setRevision] = useState(0);
  /** The static offset of a path projection (effective = animated + offset; 05 line 836): from the kernel's two reads. */
  const [offset, setOffset] = useState(0);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const boxRef = useRef<HTMLDivElement | null>(null);
  const grab = useRef<Grab | null>(null);
  const plotSeq = useRef(0);
  const previewSeq = useRef(0);
  // What is shown: nothing when the editor shows nothing; a static offset only on a path projection.
  const shownPlot = state ? plot : null;
  const shownChannels = state ? channels : [];
  const pathOffset = state?.channel === PATH ? offset : 0;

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
    if (!state) return;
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

  // The plot: asked again when the state, the document, the frame or the size changes; the newest answer wins.
  useEffect(() => {
    if (!state || size.w < 1 || size.h < 1 || !engine.functionPlot) return;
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
    if (state?.channel !== PATH || !plot || plot.keys.length === 0) return;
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
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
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
    (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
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
        if (key && g.edit)
          void run('anim.function.key.duplicate', { frame: key.frame, toFrame: g.edit['newFrame'] });
        return;
      case 'timing':
      case 'handle':
        if (g.edit) void run('anim.function.key.set', g.edit);
        return;
      case 'value':
        // The command takes the channel's own value: a path projection's effective value less its static offset.
        if (g.edit && typeof g.edit['value'] === 'number')
          void run('anim.function.key.set', { ...g.edit, value: g.edit['value'] - pathOffset });
        return;
      default:
        return;
    }
  };

  const selectedKey = shownPlot?.keys.find((k) => state?.selectedFrames.includes(k.frame)) ?? null;
  const listed = shownChannels.find((c) => c.channel === state?.channel);
  const view = (params: Record<string, unknown>) => actions.run('anim.functionEditor.view.set', params);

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
      <header className="function-editor-header" data-tt-role="text" data-tt-id="functionEditor.header">
        {state
          ? `${state.channel}${state.channel === PATH ? ` (${state.projection || 'x'})` : ''} — ${state.nodeId}`
          : 'Nothing selected'}
      </header>
      {state?.view.showToolbars && (
        <div className="function-editor-toolbar" role="toolbar">
          <select
            aria-label="Channel"
            data-tt-role="list"
            data-tt-id="functionEditor.channel"
            data-tt-command="anim.functionEditor.open"
            value={state.channel}
            onChange={runChosen(actions)}
          >
            {shownChannels.map((c) => (
              <option
                key={c.channel}
                value={c.channel}
                {...optionRef('functionEditor.channel', c.channel, c.channel, 'anim.functionEditor.open', {
                  nodeId: state.nodeId,
                  channel: c.channel,
                })}
              >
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
            onClick={() =>
              void run('anim.function.key.add', {
                frame: state.selectedFrames[0] ?? plot?.currentFrame.frame ?? 1,
              })
            }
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
        </div>
      )}
      <div
        className="function-editor-body"
        data-side={state?.view.panelSide ?? 'right'}
        style={{ display: 'flex', flexDirection: 'column', flex: 1, minHeight: 0 }}
      >
        <div
          className="function-editor-plot"
          ref={boxRef}
          style={{ position: 'relative', flex: 1, minHeight: 0, minWidth: 0 }}
        >
          <canvas
            ref={canvasRef}
            style={{ position: 'absolute', inset: 0, width: '100%', height: '100%' }}
            data-tt-role="canvas"
            data-tt-id="functionEditor.plot"
            {...(plot ? { 'data-tt-value': plotSummary(plot) } : {})}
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
              onCommit={(v) =>
                run('anim.function.key.set', { frame: selectedKey.frame, value: v - pathOffset })
              }
            />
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
          </div>
        )}
      </div>
    </div>
  );
}

// The Effect preview panel (06 §5.2; M7 C7.3b, design note reviews/M7-design-particles-window.md §8): frames of the
// scene as an export writes them, rendered by a job and kept by the kernel. The panel computes nothing: the settings, the
// job and the cache's use are read again at each notice of them, and the picture is the kept one of the frame shown. The
// controls stand apart from the picture, which is the one part a played frame renders (E-84 item 3).
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import { refusalOf } from '../ipc/engine';
import { optionRef, runChosen } from '../shell/listControl';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell, useStoreValue } from '../state/context';
import { useReadGate, useReadQueue } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { currentFrame, sceneId } from '../state/selectors';
import {
  decodePreviewPicture,
  parsePreviewOptions,
  parsePreviewStatus,
  RANGES,
  SIZES,
  sizeText,
  stepText,
  takesAway,
  type PreviewOptions,
  type PreviewPicture,
  type PreviewSize,
  type PreviewStatus,
} from './effectPreviewModel';

const SET = 'fx.preview.options.set';
const RENDER = 'fx.preview.render';
const STOP = 'fx.preview.stop';
const CLEAR = 'fx.preview.cache.delete';
/** What the kernel has before a project says otherwise. */
const DEFAULTS: PreviewOptions = { size: 'quarter', followCurrentFrame: true, defaultRange: 'single' };
const IDLE: PreviewStatus = { job: null, stopping: false, usedMB: 0, usedPercent: 0, pixels: new Map() };
/** Notices after which the cache's use, or a size's pixels (the camera's, 06 §5.2), may be others. */
const STATUS = new Set([
  'fx.preview.frameRendered',
  'fx.preview.invalidated',
  'fx.renderer.options.changed',
  'doc.changed',
]);

/** The area's own word that it hears the notices from now on. */
const SUBSCRIBED = 'subscribed';

const obj = (v: unknown): Record<string, unknown> =>
  typeof v === 'object' && v !== null ? (v as Record<string, unknown>) : {};

export function EffectPreviewPanel() {
  useRenderProbe('EffectPreviewPanel');
  const { engine } = useShell();
  const actions = useActions();
  const scene = useStoreValue(sceneId);
  const [known, setKnown] = useState<PreviewOptions | null>(null);
  const [status, setStatus] = useState<PreviewStatus>(IDLE);
  /** The job whose Stop was pressed: the button says so at once, then for as long as the kernel does. */
  const [stopping, setStopping] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  /** How many projects this panel has seen: two of them can have a scene of the same id. */
  const [opening, setOpening] = useState(0);
  const optionsGate = useReadGate();
  const statusGate = useReadGate();
  const optionsQueue = useReadQueue();
  const statusQueue = useReadQueue();
  /** Follow as the person just set it, until a read of the settings begun after the command's answer says what the
   *  kernel holds: the picture keeps to the click, not to the round trip after it (ruling G-67 item 1). */
  const [asked, setAsked] = useState<boolean | null>(null);
  const reads = useRef(0);
  const afterReads = useRef<{ after: number; then: () => void }[]>([]);

  const readOptions = useCallback(() => {
    optionsQueue(() => {
      const live = optionsGate();
      const no = (reads.current += 1);
      return engine.run('fx.preview.options.get', {}).done.then((env) => {
        if (!live()) return;
        setKnown(env.status === 'ok' ? parsePreviewOptions(env.result) : null);
        const due = afterReads.current.filter((w) => no > w.after);
        afterReads.current = afterReads.current.filter((w) => no <= w.after);
        for (const w of due) w.then();
      });
    });
  }, [engine, optionsGate, optionsQueue]);
  const readStatus = useCallback(() => {
    statusQueue(() => {
      const live = statusGate();
      return engine.run('fx.preview.status.get', {}).done.then((env) => {
        if (!live()) return;
        const now = env.status === 'ok' ? parsePreviewStatus(env.result) : IDLE;
        setStatus(now);
        setStopping((id) => (id === now.job?.id ? id : null));
      });
    });
  }, [engine, statusGate, statusQueue]);

  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    const read = () => {
      readOptions();
      readStatus();
    };
    read();
    void engine
      .onEvent((e) => {
        const p = obj(e.payload);
        if (e.name === 'project.opened' || e.name === 'project.closed') {
          // Nothing of the project before stays, not for a moment.
          setStatus(IDLE);
          setStopping(null);
          setFailed(null);
          setOpening((n) => n + 1);
          read();
        } else if (e.name === 'shell.effectPreview') readOptions();
        else if ((e.name === 'job.progress' || e.name === 'job.finished') && p['commandId'] === RENDER) {
          const why = obj(p['error'])['message'];
          setFailed(p['state'] !== 'failed' ? null : typeof why === 'string' ? why : 'the job failed');
          readStatus();
        } else if (STATUS.has(e.name)) readStatus();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2).
        read();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, readOptions, readStatus]);

  const options = known ?? DEFAULTS;
  const follow = asked ?? options.followCurrentFrame;
  const refs = useMemo(
    () => [
      { commandId: RENDER, params: {} },
      { commandId: STOP, params: {} },
      { commandId: SET, params: {} },
      { commandId: CLEAR, params: {} },
    ],
    [],
  );
  const availability = useAvailability(refs);
  const can = (commandId: string) => availability({ commandId, params: {} });
  const setting = { disabled: !enabledIn(can(SET)), title: can(SET)?.reason };
  const job = status.job;
  const ending = job ? stopping === job.id : status.stopping;
  const empty = status.usedMB <= 0;

  return (
    <div
      className="effect-preview"
      data-tt-role="panel"
      data-tt-id="effectPreview"
      data-tt-label="Effect preview"
    >
      <div className="effect-preview-controls">
        {job || ending ? (
          <button
            type="button"
            disabled={ending}
            title="Stop the render; the frames it has made stay (fx.preview.stop)"
            data-tt-role="button"
            data-tt-id="effectPreview.stop"
            data-tt-command={STOP}
            data-tt-params="{}"
            onClick={() => {
              setStopping(job?.id ?? null);
              void actions.run(STOP, {}).then((env) => {
                if (env.status !== 'ok') setStopping(null);
                readStatus();
              });
            }}
          >
            {ending ? 'Stopping' : 'Stop'}
          </button>
        ) : (
          <button
            type="button"
            disabled={!enabledIn(can(RENDER))}
            title={can(RENDER)?.reason ?? 'Render these frames as an export writes them (fx.preview.render)'}
            data-tt-role="button"
            data-tt-id="effectPreview.render"
            data-tt-command={RENDER}
            data-tt-params="{}"
            onClick={() => {
              setFailed(null);
              void actions.run(RENDER, {}).then(readStatus);
            }}
          >
            Render
          </button>
        )}
        <label>
          Frames{' '}
          <select
            aria-label="Frames to render"
            value={options.defaultRange}
            {...setting}
            data-tt-role="field"
            data-tt-id="effectPreview.range"
            data-tt-command={SET}
            onChange={runChosen(actions)}
          >
            {RANGES.map(([v, label]) => (
              <option
                key={v}
                value={v}
                {...optionRef('effectPreview.range', v, label, SET, { defaultRange: v })}
              >
                {label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Size{' '}
          <select
            aria-label="Size of the pictures"
            value={options.size}
            {...setting}
            data-tt-role="field"
            data-tt-id="effectPreview.size"
            data-tt-command={SET}
            onChange={runChosen(actions)}
          >
            {SIZES.map(([v, name]) => {
              const label = sizeText(name, status.pixels.get(v));
              return (
                <option key={v} value={v} {...optionRef('effectPreview.size', v, label, SET, { size: v })}>
                  {label}
                </option>
              );
            })}
          </select>
        </label>
        <label className="check-field">
          <input
            type="checkbox"
            checked={follow}
            {...setting}
            data-tt-role="checkbox"
            data-tt-id="effectPreview.follow"
            data-tt-command={SET}
            data-tt-params={JSON.stringify({ followCurrentFrame: !follow })}
            onChange={() => {
              const to = !follow;
              setAsked(to);
              const settled = () => {
                setAsked((a) => (a === to ? null : a));
              };
              void actions.run(SET, { followCurrentFrame: to }).then(() => {
                afterReads.current.push({ after: reads.current, then: settled });
                readOptions();
              }, settled);
            }}
          />{' '}
          Follow current frame
        </label>
        <button
          type="button"
          disabled={empty || !enabledIn(can(CLEAR))}
          title={
            can(CLEAR)?.reason ??
            (empty ? 'The cache is empty.' : 'Let the rendered frames go (fx.preview.cache.delete)')
          }
          data-tt-role="button"
          data-tt-id="effectPreview.clear"
          data-tt-command={CLEAR}
          data-tt-params="{}"
          onClick={() => {
            void actions.run(CLEAR, {});
          }}
        >
          Clear Cache ({status.usedPercent} %)
        </button>
        {job && (
          <span className="effect-preview-progress">
            <span data-tt-role="text" data-tt-id="effectPreview.step">
              {stepText(job.step)}
            </span>
            <progress
              max={1}
              value={job.progress}
              aria-label="Render progress"
              data-tt-role="progress"
              data-tt-id="effectPreview.progress"
              data-tt-value={String(Math.round(job.progress * 100))}
            />
          </span>
        )}
        {failed !== null && !job && (
          <p className="hint" role="status" data-tt-role="text" data-tt-id="effectPreview.failed">
            The render ended: {failed}
          </p>
        )}
      </div>
      <PreviewArea key={`${String(opening)}/${String(scene)}`} size={options.size} follow={follow} />
    </div>
  );
}

/** What the area shows: a kept picture, that there is none, or why none can be had. */
interface Shown {
  readonly size: PreviewSize;
  readonly frame: number;
  readonly picture: PreviewPicture | null;
  readonly why?: string;
}

/** The kept picture of the current frame, or, when it is not followed, of the frame rendered last. */
function PreviewArea({ size, follow }: { size: PreviewSize; follow: boolean }) {
  useRenderProbe('PreviewArea');
  const { engine } = useShell();
  const now = useStoreValue(currentFrame);
  const [shown, setShown] = useState<Shown | null>(null);
  /** The frame that stays while the current one is not followed: the one of the picture shown when the box was cleared
   *  (not the playhead's, which may be on its way), then each one as it is rendered (design note 7 §8; ruling G-63
   *  item 4). */
  const [stays, setStays] = useState<number | null>(null);
  if (follow ? stays !== null : stays === null && now !== null)
    setStays(follow ? null : (shown?.frame ?? now));
  const frame = follow ? now : (stays ?? now);
  const gate = useReadGate();
  const queue = useReadQueue();
  // The box cleared: an answer on its way for another frame does not take the place of the one shown.
  useEffect(() => {
    if (!follow) gate();
  }, [follow, gate]);

  // One request at a time and the newest frame next: a played frame that comes late is not waited for, and what comes is
  // shown under its own number.
  const ask = useCallback(() => {
    if (frame === null) return;
    queue(() => {
      const live = gate();
      const picture =
        engine.previewPicture?.({ frame, size }) ?? Promise.reject(new Error('not in this window'));
      return picture.then(
        (bytes) => {
          const p = decodePreviewPicture(bytes);
          if (live()) setShown({ size, frame, picture: p.rgba ? p : null });
        },
        (e: unknown) => {
          if (live()) setShown({ size, frame, picture: null, why: refusalOf(e).message });
        },
      );
    });
  }, [engine, frame, size, gate, queue]);
  useEffect(ask, [ask]);

  const heard = useRef<(name: string, payload: unknown) => void>(() => undefined);
  useEffect(() => {
    heard.current = (name, payload) => {
      if (frame === null) return;
      if (name === SUBSCRIBED) ask();
      else if (name === 'fx.preview.frameRendered') {
        const p = obj(payload);
        if (p['size'] !== size || typeof p['frame'] !== 'number') return;
        if (p['frame'] === frame) ask();
        else if (!follow) setStays(p['frame']);
      } else if (takesAway(payload, shown?.frame ?? frame) || takesAway(payload, frame)) {
        // An old picture is not kept, nor one that was on its way.
        gate();
        setShown({ size, frame, picture: null });
        ask();
      }
    };
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        if (e.name === 'fx.preview.frameRendered' || e.name === 'fx.preview.invalidated')
          heard.current(e.name, e.payload);
      })
      .then((u) => {
        if (stopped) u();
        else {
          off = u;
          // What was rendered between the first request and the subscription (D-86 item 2).
          heard.current(SUBSCRIBED, null);
        }
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);

  // Frames are kept by size: one of another size is not shown while this size's answer is on its way.
  const own = shown?.size === size ? shown : null;
  const picture = own?.picture ?? null;
  const canvas = useRef<HTMLCanvasElement | null>(null);
  useLayoutEffect(() => {
    const c = canvas.current;
    if (!c || !picture?.rgba) return;
    c.width = picture.width;
    c.height = picture.height;
    c.getContext('2d')?.putImageData(new ImageData(picture.rgba, picture.width, picture.height), 0, 0);
  }, [picture]);
  const dpr = window.devicePixelRatio || 1;
  return (
    <div className="effect-preview-area">
      {picture && (
        <div className="effect-preview-picture">
          <canvas
            ref={canvas}
            role="img"
            aria-label={`Frame ${String(picture.frame)} as it is exported`}
            style={{
              maxWidth: `${String(picture.width / dpr)}px`,
              maxHeight: `${String(picture.height / dpr)}px`,
            }}
            data-tt-role="image"
            data-tt-id="effectPreview.picture"
            data-tt-value={JSON.stringify({
              frame: picture.frame,
              size,
              width: picture.width,
              height: picture.height,
            })}
          />
        </div>
      )}
      <p data-tt-role="text" data-tt-id="effectPreview.caption">
        {caption(own, picture)}
      </p>
    </div>
  );
}

function caption(own: Shown | null, picture: PreviewPicture | null): string {
  if (picture) return `Frame ${String(picture.frame)}`;
  if (!own) return '';
  return own.why ?? `No preview of frame ${String(own.frame)} at this size yet.`;
}

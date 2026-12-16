// An effect's page in Properties (06 §2.11, §3; M7 C7.2b, design note reviews/M7-design-effects-window.md §5): its
// parameters at the current frame, each a slider and the window's numeric field, the keyframe button, the function
// editor's controls, and a shadow's transform. A slider previews through the kernel (`fx_preview`, the Camera view shows
// the held value) and commits once at its release; every commit is one `fx.params.set` or
// `fx.dropShadow.transform.set`, one undo step. Read with the C5.1b discipline: a gate per read, the subscription made
// once per engine, and nothing read for a played frame (E-84 item 3): once when playback stops.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { ColourChooserButton } from '../colour/ColourChooser';
import { refusalOf } from '../ipc/engine';
import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { optionRef, runChosen } from '../shell/listControl';
import type { NumericRange } from '../shell/numeric';
import { NumericField } from '../shell/NumericField';
import { refusalLine } from '../shell/refusals';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate, useReadQueue } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { usePlaying } from '../state/usePlaying';
import {
  EFFECT_ROWS,
  keyModeText,
  nearestFrame,
  parseEffect,
  parseEffectType,
  parseValues,
  shadowParts,
  SHADOW_FIELDS,
  tidy,
  type EffectFacts,
  type EffectRow,
  type EffectTypeFacts,
  type EffectValues,
} from './effectModel';
import { HeldEffect } from './heldEffect';
import { PresetGrid } from './PresetGrid';

const PREFIX = 'properties.effect';
const SET = 'fx.params.set';
const TRANSFORM = 'fx.dropShadow.transform.set';
/** Events after which the effect and its values are read again. */
const REREAD = new Set([
  'fx.changed',
  'anim.changed',
  'doc.changed',
  'element.state.changed',
  'project.opened',
]);
/** The most names of a mask's elements shown. */
const MASK_NAMES = 12;

/** A slider's own value: what it started from, and whether its commit is on the way. */
interface Slid {
  readonly from: number;
  /** The kernel's value when the move began, if the one before was still on its way. */
  readonly prior?: number;
  readonly frame: number;
  readonly v: number;
  readonly sent: boolean;
}

/** A slider that previews while it moves and hands its value once at the release; a move belongs to the value and the
 *  frame it started from (E-23). */
function EffectSlider(props: {
  id: string;
  label: string;
  value: number;
  frame: number;
  range: NumericRange;
  max: number;
  step: number;
  disabled: boolean;
  reason: string | undefined;
  params: Record<string, unknown>;
  onMove: (v: number) => void;
  onDrop: () => void;
  /** `from` is no longer the kernel's value, or the frame is another: nothing is sent, and the person is told. */
  onLost: () => void;
  /** Its answer is null when the command was taken. */
  onCommit: (v: number) => Promise<string | null>;
}) {
  const { id, label, value, frame, range, max, step, disabled } = props;
  const [slid, setSlid] = useState<Slid | null>(null);
  // Escape ends the drag although the button is still down: the moves that follow are not a new one.
  const ended = useRef(false);
  const held =
    slid !== null && (slid.from === value || slid.prior === value) && slid.frame === frame ? slid.v : null;
  // The sent value has arrived (or another one, or another frame): the slider shows the kernel's again. Kept, it would
  // come back with an undo to the value it started from.
  if (slid?.sent === true && held === null) setSlid(null);
  const release = () => {
    ended.current = false;
    // The focus loss after a release sends nothing again.
    if (slid === null || slid.sent) return;
    if (held === null) {
      setSlid(null);
      props.onDrop();
      props.onLost();
      return;
    }
    if (held === value) {
      setSlid(null);
      props.onDrop();
      return;
    }
    // The thumb keeps the value until the kernel's is here, or the refusal.
    const own = { ...slid, sent: true };
    setSlid(own);
    void props.onCommit(held).then((refusal) => {
      if (refusal !== null) setSlid((s) => (s === own ? null : s));
    });
  };
  return (
    <input
      type="range"
      min={range.min ?? 0}
      max={max}
      step={step}
      value={Math.min(max, held ?? value)}
      aria-label={`${label}: slider`}
      disabled={disabled}
      {...(props.reason ? { title: props.reason, 'data-tt-disabled-reason': props.reason } : {})}
      data-tt-role="slider"
      data-tt-id={`${id}.slider`}
      data-tt-command={SET}
      data-tt-params={JSON.stringify(props.params)}
      onPointerDown={() => {
        ended.current = false;
      }}
      onChange={(e) => {
        if (ended.current) return;
        const v = Number(e.currentTarget.value);
        setSlid((s) => {
          if (s === null) return { from: value, frame, v, sent: false };
          // A new move before the last one's value came back starts from that value.
          return s.sent ? { from: s.v, prior: value, frame, v, sent: false } : { ...s, v };
        });
        props.onMove(v);
      }}
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || slid === null || slid.sent) return;
        e.preventDefault();
        e.stopPropagation();
        ended.current = true;
        setSlid(null);
        props.onDrop();
      }}
      onPointerUp={release}
      onPointerCancel={() => {
        ended.current = false;
        setSlid(null);
        props.onDrop();
      }}
      onKeyUp={(e) => {
        if (e.key === 'Escape') ended.current = false;
        else release();
      }}
      onBlur={release}
    />
  );
}

export function EffectFields({ effectId, type, frame }: { effectId: string; type: string; frame: number }) {
  useRenderProbe('EffectFields');
  const { engine } = useShell();
  const actions = useActions();
  const playing = usePlaying(engine);
  const [typeFacts, setTypeFacts] = useState<{ type: string; facts: EffectTypeFacts } | null>(null);
  const [effect, setEffect] = useState<EffectFacts | null>(null);
  const [shown, setShown] = useState<{ frame: number; at: EffectValues } | null>(null);
  const [mask, setMask] = useState<readonly string[]>([]);
  // Why the last slide came to nothing, under its row: a panel in a window of its own has no status line.
  const [slideProblem, setSlideProblem] = useState<{ param: string; text: string } | null>(null);
  const typeGate = useReadGate();
  const effectGate = useReadGate();
  const valuesGate = useReadGate();
  const maskGate = useReadGate();
  const valuesQueue = useReadQueue();

  useEffect(() => {
    const live = typeGate();
    void engine
      .run('fx.types.get', { effectType: type })
      .done.then((env) => {
        if (live() && env.status === 'ok') setTypeFacts({ type, facts: parseEffectType(env.result) });
      })
      .catch(() => undefined);
  }, [engine, typeGate, type]);

  const readEffect = useCallback(() => {
    const live = effectGate();
    void engine
      .run('fx.get', { effectId })
      .done.then((env) => {
        if (live()) setEffect(env.status === 'ok' ? parseEffect(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine, effectGate, effectId]);
  const readValues = useCallback(() => {
    if (playing !== false) return;
    // One at a time, the newest frame last: a scrub asks for every frame it passes (F-82 item 3).
    valuesQueue(() => {
      const live = valuesGate();
      return engine.run('fx.params.get', { effectId, frame }).done.then((env) => {
        if (live()) setShown(env.status === 'ok' ? { frame, at: parseValues(env.result) } : null);
      });
    });
  }, [engine, valuesGate, valuesQueue, effectId, frame, playing]);
  const readers = useRef({ readEffect, readValues });
  useEffect(() => {
    readers.current = { readEffect, readValues };
  });
  useEffect(() => {
    readEffect();
  }, [readEffect]);
  useEffect(() => {
    readValues();
  }, [readValues]);
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    const both = () => {
      readers.current.readEffect();
      readers.current.readValues();
    };
    void engine
      .onEvent((e) => {
        if (REREAD.has(e.name)) both();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2).
        both();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);

  // The names in a Clipping's mask, read only.
  const maskIds = effect?.mask.slice(0, MASK_NAMES).join('\n') ?? '';
  useEffect(() => {
    const live = maskGate();
    const ids = maskIds === '' ? [] : maskIds.split('\n');
    void Promise.all(
      ids.map((elementId) =>
        engine.run('element.get', { elementId }).done.then(
          (env) => {
            const name = (env.result as { name?: unknown } | undefined)?.name;
            return typeof name === 'string' ? name : elementId;
          },
          () => elementId,
        ),
      ),
    ).then((names) => {
      if (live()) setMask(names);
    });
  }, [engine, maskGate, maskIds]);

  // One held value for the page: the drag's, dropped with the page or the effect.
  const held = useRef<HeldEffect | null>(null);
  const tell = useRef(actions);
  useEffect(() => {
    tell.current = actions;
  }, [actions]);
  useEffect(() => {
    const own = new HeldEffect(
      (v) => engine.fxPreview?.(v) ?? Promise.resolve(),
      (e) => {
        tell.current.refused(refusalOf(e), SET);
      },
    );
    held.current = own;
    return () => {
      own.drop();
      held.current = null;
    };
  }, [engine, effectId]);

  const facts = typeFacts?.type === type ? typeFacts.facts : null;
  const rows = EFFECT_ROWS[type] ?? [];
  const at = effect ? nearestFrame(effect, frame) : frame;
  const inside = at === frame;
  const values = shown?.at.values;
  const isKeyframe = shown?.at.isKeyframe === true;
  const animates = facts !== null && facts.animatable.size > 0;

  const keyParams = useMemo(() => ({ effectId, frame: at }), [effectId, at]);
  const keyCommand = isKeyframe ? 'fx.keyframe.remove' : 'fx.keyframe.add';
  const refs = useMemo<readonly CommandRef[]>(() => {
    if (!facts || !values) return [];
    const list: CommandRef[] = [
      { commandId: SET, params: { effectId } },
      { commandId: 'anim.loop.set', params: { nodeId: effectId } },
    ];
    if (animates) list.push({ commandId: keyCommand, params: keyParams });
    if (type === 'dropShadow') list.push({ commandId: TRANSFORM, params: { effectId, reset: true } });
    for (const p of facts.animatable)
      list.push({ commandId: 'anim.functionEditor.open', params: { nodeId: effectId, channel: p } });
    return list;
  }, [facts, values, animates, keyCommand, keyParams, type, effectId]);
  const availability = useAvailability(refs);

  if (!facts || !effect || !values || effect.id !== effectId) return null;

  const setFacts = availability({ commandId: SET, params: { effectId } });
  const enabled = enabledIn(setFacts);
  const params = (param: string, v: unknown) => ({ effectId, frame: at, values: { [param]: v } });
  const commit = async (param: string, v: unknown): Promise<string | null> => {
    await held.current?.release();
    return actions.submitTyped(SET, params(param, v));
  };

  const functionEditor = (param: string, label: string) => {
    const open = { nodeId: effectId, channel: param };
    const can = availability({ commandId: 'anim.functionEditor.open', params: open });
    return (
      <button
        type="button"
        className="function-editor"
        disabled={!enabledIn(can)}
        title={can?.reason ?? `Edit ${label} in the function editor`}
        aria-label={`${label}: function editor`}
        data-tt-role="button"
        data-tt-id={`${PREFIX}.${param}.function`}
        data-tt-command="anim.functionEditor.open"
        data-tt-params={JSON.stringify(open)}
        onClick={() => {
          void actions.perform('anim.functionEditor.open', open).then((env) => {
            if (env?.status === 'ok')
              void actions.perform('window.panel.set', { panelId: 'functionEditor', visible: true });
          });
        }}
      >
        f(x)
      </button>
    );
  };

  const number = (row: Extract<EffectRow, { kind: 'number' }>) => {
    const value = values[row.param];
    const range = facts.ranges[row.param];
    if (typeof value !== 'number' || !range) return null;
    const id = `${PREFIX}.${row.param}`;
    const name = row.group ? `${row.group} ${row.label}` : row.label;
    // A blur alike in all directions has no angle (06 §3.5): its field stays, with the reason.
    const noAngle =
      type === 'blur' && row.param === 'angle' && values['radial'] === true
        ? 'The blur is alike in all directions.'
        : undefined;
    const why = noAngle ?? setFacts?.reason;
    const off = !enabled || noAngle !== undefined;
    return (
      <div key={row.param} className="effect-row">
        <span className="effect-label">{row.label}</span>
        <EffectSlider
          id={id}
          label={name}
          value={value}
          frame={frame}
          range={range}
          max={row.sliderMax ?? range.max ?? 0}
          step={row.step}
          disabled={off}
          reason={why}
          params={params(row.param, value)}
          onMove={(v) => {
            // Outside its frames the effect draws nothing, so there is nothing to preview.
            setSlideProblem(null);
            if (inside) held.current?.hold(params(row.param, v));
          }}
          onDrop={() => {
            held.current?.drop();
          }}
          onLost={() => {
            const error = {
              code: 'gesture.targetChanged',
              message: `${name} changed during the drag; nothing was sent.`,
              details: { reason: 'value' },
            };
            actions.refused(error, SET);
            setSlideProblem({ param: row.param, text: refusalLine(error, SET) ?? error.message });
          }}
          onCommit={async (v) => {
            const refusal = await commit(row.param, v);
            if (refusal !== null) setSlideProblem({ param: row.param, text: refusal });
            return refusal;
          }}
        />
        <NumericField
          id={id}
          label={name}
          role="field"
          value={value}
          format={(v) => String(tidy(v))}
          range={range}
          step={row.step}
          command={SET}
          params={params(row.param, value)}
          disabled={off}
          {...(noAngle ? { disabledReason: noAngle } : {})}
          onCommit={(v) => commit(row.param, v)}
        />
        {facts.animatable.has(row.param) && functionEditor(row.param, name)}
        {slideProblem?.param === row.param && (
          <small
            className="field-problem"
            role="alert"
            data-tt-role="text"
            data-tt-id={`${id}.slider.problem`}
          >
            {slideProblem.text}
          </small>
        )}
      </div>
    );
  };

  const control = (row: EffectRow) => {
    const id = `${PREFIX}.${row.param}`;
    const value = values[row.param];
    const title = setFacts?.reason ? { title: setFacts.reason } : {};
    if (row.kind === 'number') return number(row);
    if (row.kind === 'check') {
      const flip = params(row.param, value !== true);
      return (
        <label key={row.param} className="field">
          <input
            type="checkbox"
            checked={value === true}
            disabled={!enabled}
            {...title}
            data-tt-role="checkbox"
            data-tt-id={id}
            data-tt-command={SET}
            data-tt-params={JSON.stringify(flip)}
            onChange={() => {
              void actions.perform(SET, flip);
            }}
          />{' '}
          {row.label}
        </label>
      );
    }
    if (row.kind === 'colour')
      return (
        <div key={row.param} className="field">
          <span>{row.label}</span>
          <ColourChooserButton
            id={id}
            value={typeof value === 'string' ? value.slice(0, 7) : ''}
            alpha={false}
            label={row.label}
            disabled={!enabled}
            command={SET}
            onPick={(text) => {
              void commit(row.param, text);
            }}
          />
        </div>
      );
    const idle = row.param === 'parentColourTransformMode' && !shown.at.modeApplies;
    return (
      <div key={row.param}>
        <label className="field">
          {row.label}{' '}
          <select
            aria-label={row.label}
            value={typeof value === 'string' ? value : ''}
            disabled={!enabled}
            {...title}
            data-tt-role="field"
            data-tt-id={id}
            data-tt-command={SET}
            onChange={runChosen(actions)}
          >
            {row.options.map(([v, label]) => (
              <option key={v} value={v} {...optionRef(id, v, label, SET, params(row.param, v))}>
                {label}
              </option>
            ))}
          </select>
        </label>
        {idle && (
          <small className="field-hint" data-tt-role="text" data-tt-id={`${id}.note`}>
            The effects above change the shadow and its elements as one picture here, so this choice does
            nothing.
          </small>
        )}
      </div>
    );
  };

  const groups: { name: string | null; rows: EffectRow[] }[] = [];
  for (const row of rows) {
    const name = row.kind === 'number' ? (row.group ?? null) : null;
    const last = groups[groups.length - 1];
    if (last?.name === name) last.rows.push(row);
    else groups.push({ name, rows: [row] });
  }

  const before = effect.keyframes.filter((f) => f < frame).pop();
  const after = effect.keyframes.find((f) => f > frame);
  const keyFacts = availability({ commandId: keyCommand, params: keyParams });
  const keyWhy = inside ? keyFacts?.reason : 'The current frame is outside the effect.';
  const step = (id: string, label: string, text: string, to: number | undefined) => (
    <button
      type="button"
      disabled={to === undefined}
      title={to === undefined ? `${label}: there is none.` : `${label}: frame ${String(to)}`}
      aria-label={label}
      data-tt-role="button"
      data-tt-id={`${PREFIX}.${id}`}
      data-tt-command="timeline.currentFrame.set"
      data-tt-params={JSON.stringify({ frame: to ?? frame })}
      onClick={() => {
        if (to !== undefined) void actions.perform('timeline.currentFrame.set', { frame: to });
      }}
    >
      {text}
    </button>
  );
  const loopFacts = availability({ commandId: 'anim.loop.set', params: { nodeId: effectId } });
  const shadow = type === 'dropShadow' ? shadowParts(values['transform']) : null;
  const resetParams = { effectId, reset: true };
  const transformFacts = availability({ commandId: TRANSFORM, params: resetParams });

  return (
    <div className="effect-page" data-tt-role="group" data-tt-id={PREFIX} data-tt-label="Effect">
      {!inside && (
        <p className="field-hint" data-tt-role="text" data-tt-id={`${PREFIX}.frameNote`}>
          {`The effect is not at frame ${String(frame)}: its values at frame ${String(at)}, and a change goes there.`}
        </p>
      )}
      {animates && (
        <div className="effect-keys" data-tt-role="group" data-tt-id={`${PREFIX}.keys`}>
          {step('key.previous', 'Previous keyframe', '‹', before)}
          <button
            type="button"
            aria-pressed={isKeyframe}
            disabled={!inside || !enabledIn(keyFacts)}
            {...(keyWhy ? { title: keyWhy } : {})}
            data-tt-role="button"
            data-tt-id={`${PREFIX}.key`}
            data-tt-command={keyCommand}
            data-tt-params={JSON.stringify(keyParams)}
            onClick={() => {
              void actions.perform(keyCommand, keyParams);
            }}
          >
            {isKeyframe ? 'Remove Keyframe' : 'Add Keyframe'}
          </button>
          {step('key.next', 'Next keyframe', '›', after)}
          <small data-tt-role="text" data-tt-id={`${PREFIX}.keyMode`}>
            {keyModeText(effect.animated, isKeyframe)}
          </small>
        </div>
      )}
      {groups.map((g) =>
        g.name === null ? (
          g.rows.map(control)
        ) : (
          <fieldset
            key={g.name}
            className="field-group"
            data-tt-role="group"
            data-tt-id={`${PREFIX}.${g.name.toLowerCase()}`}
          >
            <legend>{g.name}</legend>
            {g.rows.map(control)}
          </fieldset>
        ),
      )}
      {type === 'clipping' && (
        <div className="field">
          <span>Mask</span>
          <span data-tt-role="text" data-tt-id={`${PREFIX}.mask`} data-tt-value={mask.join(', ')}>
            {mask.length === 0
              ? 'Nothing yet: drop elements on its Mask row in the Timeline.'
              : `${mask.join(', ')}${effect.mask.length > mask.length ? ` and ${String(effect.mask.length - mask.length)} more` : ''}`}
          </span>
        </div>
      )}
      {shadow && (
        <fieldset className="field-group" data-tt-role="group" data-tt-id={`${PREFIX}.transform`}>
          <legend>Position</legend>
          {SHADOW_FIELDS.map((f) => {
            const now = { effectId, ...f.params(shadow[f.part], shadow) };
            return (
              <label key={f.part} className="field">
                {f.label}{' '}
                <NumericField
                  id={`${PREFIX}.transform.${f.part}`}
                  label={f.label}
                  role="field"
                  value={shadow[f.part]}
                  range={f.range}
                  command={TRANSFORM}
                  params={now}
                  disabled={!enabledIn(transformFacts)}
                  onCommit={(v) => actions.submitTyped(TRANSFORM, { effectId, ...f.params(v, shadow) })}
                />
              </label>
            );
          })}
          <button
            type="button"
            disabled={!enabledIn(transformFacts)}
            {...(transformFacts?.reason ? { title: transformFacts.reason } : {})}
            data-tt-role="button"
            data-tt-id={`${PREFIX}.transform.reset`}
            data-tt-command={TRANSFORM}
            data-tt-params={JSON.stringify(resetParams)}
            onClick={() => {
              void actions.perform(TRANSFORM, resetParams);
            }}
          >
            Reset Position
          </button>
        </fieldset>
      )}
      <label className="field">
        Loops (1: not looped){' '}
        <NumericField
          id={`${PREFIX}.loops`}
          label="Loops"
          role="field"
          command="anim.loop.set"
          params={{ nodeId: effectId, loops: effect.loops }}
          value={effect.loops}
          range={{ min: 1, max: 999, integer: true }}
          disabled={!enabledIn(loopFacts)}
          onCommit={(loops) => actions.submitTyped('anim.loop.set', { nodeId: effectId, loops })}
        />
      </label>
      <PresetGrid effectId={effectId} type={type} />
    </div>
  );
}

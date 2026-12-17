// The Properties panel's transform fields on the Element and Peg pages (05 §8.1-§8.2; ruling F-5; design note 4 §3.7;
// M6 C6.1b). The values are the node's static values (`anim.node.get`), edited with `anim.transform.set {target:
// "static"}` (SI-225's interim: the fields never key) and the options with `anim.node.options.set`; each commit is one
// undo step. Distances show in the display unit with the direction suffix of 05 §1.2 (`staging.units.*`). Where a
// field's channel is animated at the current frame (`anim.evaluate {include: ["animated"]}`, F-19 item 1), the field
// carries F-5's hint. Every animatable field has the function editor's control beside it, disabled with its owner. A
// refused value returns the field to the kernel's value with the reason under it and on the status line (E-53).
// Read with the C5.1b discipline: a read gate per read, the subscription made once per engine.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { optionRef, runChosen } from '../shell/listControl';
import type { NumericRange } from '../shell/numeric';
import { NumericField } from '../shell/NumericField';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import {
  AXES,
  FUNCTION_EDITOR_OWNER,
  formatDistance,
  hintOf,
  parseAnimated,
  parseDistance,
  parseNode,
  tidy,
  UNIT_FACTOR,
  UNIT_LABEL,
  unitOf,
  type Animated,
  type Axis,
  type Combine,
  type NodeFacts,
  type Unit,
} from './transformModel';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

const UNIT_PREFS = ['staging.units.coordinate', 'staging.units.showSuffix'];

/** Events after which the node is read again. */
const REREAD = new Set([
  'anim.changed',
  'doc.changed',
  'element.state.changed',
  'project.opened',
  'project.closed',
]);
/** How long the current frame stays put before the hint is read again (a frame change during playback comes every
 *  frame's duration, about 42 ms at 24 fps). */
const HINT_SETTLE_MS = 200;

/** One numeric field: what it shows, how a commit is sent, its hint's channel. */
interface Field {
  readonly id: string;
  readonly label: string;
  readonly value: number;
  /** The `anim.transform.set` members a value sends (absolute, static). */
  readonly params: (v: number) => Obj;
  readonly range: NumericRange;
  /** A distance on this axis (display unit, suffix); else a plain number. */
  readonly axis?: Axis;
  readonly degrees?: boolean;
  /** The animated value of the field's channel at this frame, and how it combines with the static value. */
  readonly animated: number | null;
  readonly combine: Combine;
  /** Whether the field's channel can be animated (the function editor's control beside it). */
  readonly animatable: boolean;
}

/** One option: a checkbox (`anim.node.options.set {<option>: !on}`). */
interface Toggle {
  readonly id: string;
  readonly label: string;
  readonly option: string;
}

const SKEW: NumericRange = { min: -89, max: 89 };

function fieldsOf(n: NodeFacts, a: Animated | null): { transformation: Field[]; pivots: Field[] } {
  const ratio = (v: number, from: number, to: number) => (from !== 0 ? (to * v) / from : to);
  const keep = n.options['keepProportions'] === true;
  const offset = (axis: 'x' | 'y' | 'z', label: string): Field => ({
    id: `offset${label}`,
    label: `Offset ${label}`,
    value: n.position[axis],
    params: (v) => ({ position: { [axis]: v } }),
    range: {},
    axis: AXES[axis],
    animated: a ? a.position[axis] : null,
    combine: 'adds',
    animatable: true,
  });
  const scale = (axis: 'x' | 'y', label: string): Field => {
    const other = axis === 'x' ? 'y' : 'x';
    return {
      id: `scale${label}`,
      label: `Scale ${label}`,
      value: n.scale[axis],
      // Keep proportions (05 §8.1): editing one scale value changes the other to keep their ratio.
      params: (v) =>
        keep
          ? { scale: { [axis]: v, [other]: ratio(v, n.scale[axis], n.scale[other]) } }
          : { scale: { [axis]: v } },
      range: {},
      animated: a ? a.scale[axis] : null,
      combine: 'multiplies',
      animatable: true,
    };
  };
  const transformation: Field[] = [
    offset('x', 'EW'),
    offset('y', 'NS'),
    offset('z', 'FB'),
    {
      id: 'rotation',
      label: 'Rotation',
      value: n.rotation,
      params: (v) => ({ rotation: v }),
      range: {},
      degrees: true,
      animated: a ? a.rotation : null,
      combine: 'adds',
      animatable: true,
    },
    {
      id: 'skew',
      label: 'Skew',
      value: n.skew,
      params: (v) => ({ skew: v }),
      range: SKEW,
      degrees: true,
      animated: a ? a.skew : null,
      combine: 'adds',
      animatable: true,
    },
    scale('x', 'EW'),
    scale('y', 'NS'),
  ];
  const pivot = (
    key: 'pivot' | 'rotationPivot' | 'scalePivot',
    name: string,
    p: { x: number; y: number },
    animated: boolean,
  ): Field[] =>
    (['x', 'y'] as const).map((axis) => ({
      id: `${key}${axis === 'x' ? 'EW' : 'NS'}`,
      label: `${name} ${axis === 'x' ? 'EW' : 'NS'}`,
      value: p[axis],
      params: (v: number) => ({ [key]: { [axis]: v } }),
      range: {},
      axis: AXES[axis],
      animated: animated && a ? a.pivot[axis] : null,
      combine: 'adds' as const,
      animatable: animated,
    }));
  const pivots = n.pivot
    ? pivot('pivot', 'Pivot', n.pivot, true)
    : [
        ...(n.rotationPivot ? pivot('rotationPivot', 'Rotation pivot', n.rotationPivot, false) : []),
        ...(n.scalePivot ? pivot('scalePivot', 'Scale pivot', n.scalePivot, false) : []),
      ];
  return { transformation, pivots };
}

const ELEMENT_TOGGLES: Toggle[] = [
  { id: 'keepProportions', label: 'Keep proportions', option: 'keepProportions' },
  { id: 'useRotationPivot', label: 'Use rotation pivot', option: 'rotateAboutPivot' },
  { id: 'orientToPath', label: 'Orient to path', option: 'orientToPath' },
];
const PEG_TOGGLES: Toggle[] = [
  { id: 'keepProportions', label: 'Keep proportions', option: 'keepProportions' },
  { id: 'useChildDrawingPivot', label: 'Use child drawing pivot', option: 'useChildDrawingPivot' },
  { id: 'orientToPath', label: 'Orient to path', option: 'orientToPath' },
];
const PEG_ADVANCED: Toggle[] = [
  { id: 'groupOnExport', label: 'Group on vector export', option: 'groupOnExport' },
  {
    id: 'compositeForExportGroup',
    label: 'Add composite for export group',
    option: 'compositeForExportGroup',
  },
];
const NO_TOGGLES: Toggle[] = [];
const PIVOT_APPLIES = [
  ['rotation', 'Rotation'],
  ['scaling', 'Scaling'],
  ['both', 'Both'],
] as const;

/** The function editor's control beside an animatable field (disabled with its owner, E-59). */
function FunctionEditor({ id, label }: { id: string; label: string }) {
  // The playback render rule (E-84 item 3; ruling F-45 item 7): `stagingPlayback.test.tsx`.
  useRenderProbe('FunctionEditor');
  return (
    <button
      type="button"
      disabled
      className="function-editor"
      title={`Edit ${label} in the function editor — arrives with ${FUNCTION_EDITOR_OWNER}`}
      aria-label={`${label}: function editor`}
      data-tt-role="button"
      data-tt-id={`${id}.function`}
      data-tt-gui-only="placeholder"
      data-tt-disabled-reason={`arrives with ${FUNCTION_EDITOR_OWNER}`}
    >
      f(x)
    </button>
  );
}

export function TransformFields({
  nodeId,
  frame,
  prefix,
}: {
  nodeId: string;
  frame: number;
  prefix: string;
}) {
  useRenderProbe('TransformFields');
  const { engine } = useShell();
  const actions = useActions();
  const [node, setNode] = useState<NodeFacts | null>(null);
  const [animated, setAnimated] = useState<Animated | null>(null);
  const [units, setUnits] = useState<{ unit: Unit; suffix: boolean }>({ unit: 'fields', suffix: true });
  // Playback (ruling F-45 item 7): the hint is read only while playback is stopped or paused, never per played frame.
  // Whether playback runs: unknown (null) until the fields have read it when they mount (ruling F-53 item 2,
  // C61B-R2S-02: a page opened during playback read the hint at once), then kept by the playback notices.
  const [playing, setPlaying] = useState<boolean | null>(null);
  const playingRef = useRef<boolean | null>(null);
  const nodeGate = useReadGate();
  const animatedGate = useReadGate();
  const unitsGate = useReadGate('window');
  const playbackGate = useReadGate();

  // The fields show static values and options, which no frame changes: the node is read without one, so a frame change
  // (ten a second during playback) reads nothing here (found by CI's D-39 Play/Stop row, run 47041121239).
  const readNode = useCallback(() => {
    const live = nodeGate();
    void engine
      .run('anim.node.get', { nodeId })
      .done.then((env) => {
        if (live()) setNode(env.status === 'ok' ? parseNode(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine, nodeGate, nodeId]);
  const readAnimated = useCallback(() => {
    const live = animatedGate();
    void engine
      .run('anim.evaluate', { nodeIds: [nodeId], frames: [frame], include: ['animated'] })
      .done.then((env) => {
        if (live()) setAnimated(env.status === 'ok' ? parseAnimated(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine, animatedGate, nodeId, frame]);
  const readUnits = useCallback(() => {
    const live = unitsGate();
    void engine
      .run('prefs.get', { keys: UNIT_PREFS })
      .done.then((env) => {
        if (!live() || env.status !== 'ok') return;
        const values = obj(obj(env.result)['values']);
        setUnits({
          unit: unitOf(values['staging.units.coordinate']),
          suffix: values['staging.units.showSuffix'] !== false,
        });
      })
      .catch(() => undefined);
  }, [engine, unitsGate]);

  // The playback state the Play/Stop button reads (`playback.state.get`); `then` is told the state now and before.
  const readPlayback = useCallback(
    (then?: (now: boolean, was: boolean | null) => void) => {
      const live = playbackGate();
      void engine
        .run('playback.state.get', {})
        .done.then((env) => {
          if (!live() || env.status !== 'ok') return;
          const now = obj(env.result)['playing'] === true;
          const was = playingRef.current;
          playingRef.current = now;
          setPlaying(now);
          then?.(now, was);
        })
        .catch(() => undefined);
    },
    [engine, playbackGate],
  );
  const readers = useRef({ readNode, readAnimated, readUnits, readPlayback });
  useEffect(() => {
    readers.current = { readNode, readAnimated, readUnits, readPlayback };
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    // The playback state first, before any hint read (F-53 item 2).
    readers.current.readPlayback();
    void engine
      .onEvent((e) => {
        const play =
          e.name === 'playback.started' ||
          (e.name === 'timeline.currentFrame.changed' && obj(e.payload)['source'] === 'playback');
        if (play || e.name === 'playback.stopped') {
          playingRef.current = play;
          setPlaying(play);
        }
        if (REREAD.has(e.name)) {
          readers.current.readNode();
          if (playingRef.current === false) readers.current.readAnimated();
        }
        // A state asked for in the project before is dropped with it.
        if (e.name === 'project.opened') readers.current.readPlayback();
        if (e.name === 'prefs.changed') {
          const keys = obj(e.payload)['keys'];
          if (Array.isArray(keys) && keys.some((k) => UNIT_PREFS.includes(String(k))))
            readers.current.readUnits();
        }
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-85, D-86 item 2; ruling F-45 item 5): a change between the first read and the
        // subscription is not lost; the playback state too, before any hint read (F-53 item 2).
        readers.current.readNode();
        // Stopped and unchanged: the hint is read now (the hint effect reads it when the state turns to stopped).
        readers.current.readPlayback((now, was) => {
          if (!now && was === false) readers.current.readAnimated();
        });
        readers.current.readUnits();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine]);
  useEffect(() => {
    readNode();
  }, [readNode]);
  // The hint is the animation at the current frame: read at once for a new node, and once the frame has stayed put for
  // HINT_SETTLE_MS after a frame change, so scrubbing queues no read per frame; while playback runs it is not read at
  // all, and it is read once the playback stops (F-45 item 7: a slow rate must not turn the settle into a read a frame).
  const hintNode = useRef<string | null>(null);
  useEffect(() => {
    if (playing !== false) return;
    if (hintNode.current !== nodeId) {
      hintNode.current = nodeId;
      readAnimated();
      return;
    }
    const t = setTimeout(readAnimated, HINT_SETTLE_MS);
    return () => {
      clearTimeout(t);
    };
  }, [readAnimated, nodeId, playing]);
  useEffect(() => {
    readUnits();
  }, [readUnits]);

  const groups = useMemo(() => (node ? fieldsOf(node, animated) : null), [node, animated]);
  const peg = node?.pivot !== null && node?.pivot !== undefined;
  const toggles = peg ? PEG_TOGGLES : ELEMENT_TOGGLES;
  const advanced = peg ? PEG_ADVANCED : NO_TOGGLES;
  const static_ = useCallback(
    (members: Obj): Obj => ({ nodeIds: [nodeId], target: 'static', ...members }),
    [nodeId],
  );
  const refs = useMemo<readonly CommandRef[]>(() => {
    if (!node || !groups) return [];
    const fields = [...groups.transformation, ...groups.pivots];
    const options = [...toggles, ...advanced].map((t): CommandRef => ({
      commandId: 'anim.node.options.set',
      params: { nodeIds: [nodeId], [t.option]: node.options[t.option] !== true },
    }));
    return [
      ...fields.map((f): CommandRef => ({
        commandId: 'anim.transform.set',
        params: static_(f.params(f.value)),
      })),
      ...options,
      ...(peg
        ? [
            {
              commandId: 'anim.node.options.set',
              params: { nodeIds: [nodeId], pivotAppliesTo: node.options['pivotAppliesTo'] ?? 'rotation' },
            },
          ]
        : []),
    ];
  }, [node, groups, toggles, advanced, nodeId, peg, static_]);
  const availability = useAvailability(refs);

  if (!node || !groups) return null;
  const factor = UNIT_FACTOR[units.unit];
  const field = (f: Field) => {
    const id = `${prefix}.${f.id}`;
    const params = static_(f.params(f.value));
    const facts = availability({ commandId: 'anim.transform.set', params });
    const distance = f.axis;
    const shownValue = distance ? f.value * factor : f.value;
    const shown = (v: number) => (distance ? formatDistance(v * factor, distance, units.suffix) : tidy(v));
    const hint = hintOf(f.animated, f.combine, shown);
    const label = distance
      ? `${f.label} (${UNIT_LABEL[units.unit]})`
      : f.degrees
        ? `${f.label} (°)`
        : f.label;
    return (
      <div key={f.id} className={f.animatable ? 'field with-function' : 'field'}>
        <label>
          <span className="field-label">{label}</span>{' '}
          <NumericField
            id={id}
            label={f.label}
            value={shownValue}
            range={distance ? {} : f.range}
            command="anim.transform.set"
            params={params}
            disabled={!enabledIn(facts)}
            {...(distance
              ? {
                  format: (v: number) => formatDistance(v, distance, units.suffix),
                  parse: (text: string, range: NumericRange) => parseDistance(text, range, distance),
                }
              : {})}
            onCommit={(v) =>
              actions.submitTyped('anim.transform.set', static_(f.params(distance ? v / factor : v)))
            }
          />
        </label>
        {f.animatable && <FunctionEditor id={id} label={f.label} />}
        {hint !== null && (
          <small className="field-hint" data-tt-role="text" data-tt-id={`${id}.hint`}>
            {hint}
          </small>
        )}
      </div>
    );
  };
  const toggle = (t: Toggle) => {
    const on = node.options[t.option] === true;
    const params = { nodeIds: [nodeId], [t.option]: !on };
    const facts = availability({ commandId: 'anim.node.options.set', params });
    return (
      <label key={t.id} className="field check-field">
        <input
          type="checkbox"
          checked={on}
          disabled={!enabledIn(facts)}
          {...(facts?.reason ? { title: facts.reason } : {})}
          data-tt-role="checkbox"
          data-tt-id={`${prefix}.${t.id}`}
          data-tt-command="anim.node.options.set"
          data-tt-params={JSON.stringify(params)}
          onChange={() => {
            void actions.perform('anim.node.options.set', params);
          }}
        />{' '}
        {t.label}
      </label>
    );
  };
  const applies =
    typeof node.options['pivotAppliesTo'] === 'string' ? node.options['pivotAppliesTo'] : 'rotation';
  const appliesFacts = availability({
    commandId: 'anim.node.options.set',
    params: { nodeIds: [nodeId], pivotAppliesTo: applies },
  });
  return (
    <>
      <fieldset className="field-group" data-tt-role="group" data-tt-id={`${prefix}.transformation`}>
        <legend>Transformation</legend>
        {groups.transformation.map(field)}
      </fieldset>
      <fieldset className="field-group" data-tt-role="group" data-tt-id={`${prefix}.controls`}>
        <legend>Controls</legend>
        {toggles.map(toggle)}
        {groups.pivots.map(field)}
        {peg && (
          <label className="field">
            <span className="field-label">Apply pivot to</span>{' '}
            <select
              aria-label="Apply pivot to"
              value={applies}
              disabled={!enabledIn(appliesFacts)}
              {...(appliesFacts?.reason ? { title: appliesFacts.reason } : {})}
              data-tt-role="field"
              data-tt-id={`${prefix}.pivotAppliesTo`}
              data-tt-command="anim.node.options.set"
              onChange={runChosen(actions)}
            >
              {PIVOT_APPLIES.map(([v, label]) => (
                <option
                  key={v}
                  value={v}
                  {...optionRef(`${prefix}.pivotAppliesTo`, v, label, 'anim.node.options.set', {
                    nodeIds: [nodeId],
                    pivotAppliesTo: v,
                  })}
                >
                  {label}
                </option>
              ))}
            </select>
          </label>
        )}
      </fieldset>
      {advanced.length > 0 && (
        <fieldset className="field-group" data-tt-role="group" data-tt-id={`${prefix}.advanced`}>
          <legend>Advanced</legend>
          {advanced.map(toggle)}
        </fieldset>
      )}
    </>
  );
}

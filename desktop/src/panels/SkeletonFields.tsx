// The Properties panel's bone and skeleton pages (05 §13.5, §13.6; M6 C6.3b, design note 13 §5). Both read
// `anim.skeleton.get` (a bone page by its bone), with a read gate and a read queue (F-82 item 3), again after a notice
// that can change what is shown.
// - The bone page: position X / Y (a root bone's only), length, rotation, the zone of influence (type, radii, a custom
//   region's vertex count with Clear) and Function editor…. With the Bone setup tool active the fields are the rest
//   values (`anim.bone.rest.set`); otherwise the values at the current frame, and editing keys them
//   (`anim.bone.pose.set`): 05 §13.5's design decision. The page says which.
// - The skeleton page: bone colour, show track / root / bones / influence, vector quality, deformation
//   (`anim.skeleton.set`), and Copy Rest Pose to Current Frame / to All Keyframes (`anim.skeleton.restPose.apply`).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { Envelope } from '../ipc';
import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { optionRef, runChosen } from '../shell/listControl';
import { NumericField } from '../shell/NumericField';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import type { NumericRange } from '../shell/numeric';
import { useShell } from '../state/context';
import { useReadGate, useReadQueue } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { parseSkeleton, VECTOR_QUALITIES, type BoneFacts, type SkeletonFacts } from './skeletonModel';
import { AXES } from './transformModel';
import { distanceField, useDistanceUnits } from './useDistanceUnits';

type Obj = Record<string, unknown>;
/** Events after which the skeleton is read again. */
const REREAD = new Set(['anim.changed', 'doc.changed', 'element.state.changed', 'project.opened']);
/** The length's floor in fields, itself refused (05 line 989: "distance > 0.01"; ruling F-130 item 2). */
const MIN_LENGTH = 0.01;

/** `anim.skeleton.get {skeletonId: ref, frame}` kept current, and the scene tool (`anim.tool.get`) when `tool`. */
function useSkeletonRead(ref: string, frame: number, tool: boolean) {
  const { engine } = useShell();
  const [skeleton, setSkeleton] = useState<SkeletonFacts | null>(null);
  const [sceneTool, setSceneTool] = useState<string | null>(null);
  const gate = useReadGate();
  const toolGate = useReadGate();
  const queue = useReadQueue();
  const read = useCallback((): Promise<void> => {
    const live = gate();
    return engine
      .run('anim.skeleton.get', { skeletonId: ref, frame })
      .done.then((env) => {
        if (live()) setSkeleton(env.status === 'ok' ? parseSkeleton(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine, gate, ref, frame]);
  const readTool = useCallback(() => {
    if (!tool) return;
    const live = toolGate();
    void engine
      .run('anim.tool.get', {})
      .done.then((env) => {
        const t = (env.result as Obj | undefined)?.['tool'];
        if (live() && env.status === 'ok') setSceneTool(typeof t === 'string' ? t : null);
      })
      .catch(() => undefined);
  }, [engine, toolGate, tool]);
  const readers = useRef({ read, readTool });
  useEffect(() => {
    readers.current = { read, readTool };
  });
  useEffect(() => {
    queue(read);
  }, [queue, read]);
  useEffect(() => {
    readTool();
  }, [readTool]);
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        if (REREAD.has(e.name)) queue(() => readers.current.read());
        if (e.name === 'anim.tool.changed') readers.current.readTool();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2).
        queue(() => readers.current.read());
        readers.current.readTool();
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, queue]);
  return { skeleton, sceneTool };
}

/** The bone page's fields (05 §13.5). */
export function BoneFields({ boneId, frame }: { boneId: string; frame: number }) {
  useRenderProbe('BoneFields');
  const actions = useActions();
  const units = useDistanceUnits();
  const { skeleton, sceneTool } = useSkeletonRead(boneId, frame, true);
  const bone: BoneFacts | undefined = skeleton?.bones.find((b) => b.id === boneId);
  const rest = sceneTool === 'boneSetup';
  const command = rest ? 'anim.bone.rest.set' : 'anim.bone.pose.set';
  const params = (members: Obj): Obj =>
    rest ? { boneId, ...members } : { frame, bones: [{ boneId, ...members }] };
  const shown = bone ? (rest ? bone.rest : bone.current) : null;
  const refs = useMemo<readonly CommandRef[]>(() => {
    const b = skeleton?.bones.find((x) => x.id === boneId);
    if (!b) return [];
    const members = { boneId, rotation: (rest ? b.rest : b.current).rotation };
    return [
      {
        commandId: rest ? 'anim.bone.rest.set' : 'anim.bone.pose.set',
        params: rest ? members : { frame, bones: [members] },
      },
      { commandId: 'anim.bone.influence.set', params: { boneId } },
      { commandId: 'anim.functionEditor.open', params: { nodeId: boneId, channel: 'rotation' } },
    ];
  }, [skeleton, rest, boneId, frame]);
  const availability = useAvailability(refs);
  if (!bone || !shown) return null;
  const [valueRef, influenceRef, editorRef] = refs;
  const enabled = valueRef ? enabledIn(availability(valueRef)) : false;
  const influenceEnabled = influenceRef ? enabledIn(availability(influenceRef)) : false;
  const editorFacts = editorRef ? availability(editorRef) : undefined;
  const prefix = 'properties.bone';
  const field = (
    id: string,
    label: string,
    value: number,
    members: (v: number) => Obj,
    opts: { range?: NumericRange; distance?: boolean; cmd?: string; on?: boolean } = {},
  ) => {
    const d = opts.distance ? distanceField(units, id === 'y' ? AXES.y : AXES.x) : null;
    // The range is in fields; a distance field shows and reads display units, so its bounds are converted too (to 12
    // significant digits, as a person reads them: 0.01 fields is 0.0254 cm, not 0.025400000000000002).
    const r = opts.range ?? {};
    const conv = (v: number) => (d ? Number(d.shown(v).toPrecision(12)) : v);
    const range: NumericRange = {
      ...r,
      ...(r.min !== undefined ? { min: conv(r.min) } : {}),
      ...(r.max !== undefined ? { max: conv(r.max) } : {}),
    };
    const cmd = opts.cmd ?? command;
    const p = (v: number) => (opts.cmd ? { boneId, ...members(v) } : params(members(v)));
    return (
      <div key={id} className="field">
        <label>
          {d ? `${label} (${d.unit})` : label}{' '}
          <NumericField
            id={`${prefix}.${id}`}
            label={label}
            value={d ? d.shown(value) : value}
            range={range}
            command={cmd}
            params={p(value)}
            disabled={!(opts.on ?? enabled)}
            {...(d && (id === 'x' || id === 'y') ? { format: d.format, parse: d.parse } : {})}
            onCommit={(v) => actions.submitTyped(cmd, p(d ? d.stored(v) : v))}
          />
        </label>
      </div>
    );
  };
  const editorParams = { nodeId: boneId, channel: 'rotation' };
  return (
    <>
      <p className="field" data-tt-role="text" data-tt-id={`${prefix}.mode`}>
        {rest ? 'Rest values (Bone setup)' : `At frame ${String(frame)}`}
      </p>
      {bone.parentBoneId === null && field('x', 'Position X', shown.x, (v) => ({ x: v }), { distance: true })}
      {bone.parentBoneId === null && field('y', 'Position Y', shown.y, (v) => ({ y: v }), { distance: true })}
      {field('length', 'Length', shown.length, (v) => ({ length: v }), {
        range: { min: MIN_LENGTH, minExclusive: true },
        distance: true,
      })}
      {field('rotation', 'Rotation (°)', shown.rotation, (v) => ({ rotation: v }))}
      <fieldset className="field-group" data-tt-role="group" data-tt-id={`${prefix}.influence`}>
        <legend>Influence</legend>
        <label className="field">
          Type{' '}
          <select
            aria-label="Influence type"
            value={bone.influence.type}
            disabled={!influenceEnabled}
            data-tt-role="field"
            data-tt-id={`${prefix}.influenceType`}
            data-tt-command="anim.bone.influence.set"
            onChange={runChosen(actions)}
          >
            {(
              [
                ['infinite', 'Infinite'],
                ['elliptical', 'Elliptical'],
              ] as const
            ).map(([type, label]) => (
              <option
                key={type}
                value={type}
                {...optionRef(`${prefix}.influenceType`, type, label, 'anim.bone.influence.set', {
                  boneId,
                  type,
                })}
              >
                {label}
              </option>
            ))}
          </select>
        </label>
        {field('lengthRadius', 'Length radius', bone.influence.lengthRadius, (v) => ({ lengthRadius: v }), {
          range: { min: 0 },
          distance: true,
          cmd: 'anim.bone.influence.set',
          on: influenceEnabled,
        })}
        {field('widthRadius', 'Width radius', bone.influence.widthRadius, (v) => ({ widthRadius: v }), {
          range: { min: 0 },
          distance: true,
          cmd: 'anim.bone.influence.set',
          on: influenceEnabled,
        })}
        <div className="field">
          Region{' '}
          <span data-tt-role="text" data-tt-id={`${prefix}.region`}>
            {bone.influence.regionVertices > 0 ? `${String(bone.influence.regionVertices)} vertices` : 'None'}
          </span>{' '}
          <button
            type="button"
            disabled={!influenceEnabled || bone.influence.regionVertices === 0}
            data-tt-role="button"
            data-tt-id={`${prefix}.regionClear`}
            data-tt-command="anim.bone.influence.set"
            data-tt-params={JSON.stringify({ boneId, regionPath: [] })}
            onClick={() => {
              void actions.perform('anim.bone.influence.set', { boneId, regionPath: [] });
            }}
          >
            Clear
          </button>
        </div>
      </fieldset>
      <button
        type="button"
        disabled={!enabledIn(editorFacts)}
        {...(editorFacts?.reason ? { title: editorFacts.reason } : {})}
        data-tt-role="button"
        data-tt-id={`${prefix}.functionEditor`}
        data-tt-command="anim.functionEditor.open"
        data-tt-params={JSON.stringify(editorParams)}
        onClick={() => {
          void actions.perform('anim.functionEditor.open', editorParams).then((env) => {
            if (env?.status === 'ok')
              void actions.perform('window.panel.set', { panelId: 'functionEditor', visible: true });
          });
        }}
      >
        Function editor…
      </button>
    </>
  );
}

/** `#RRGGBB` of a `#RRGGBBAA` (the colour input's form). */
const rgbOf = (c: string | null) => (c ?? '#7FA3C8FF').slice(0, 7).toLowerCase();

/** The Bone colour swatch (ruling F-132 item 3, C63B-R1B-01; 01 lines 494-495: "A multi-step interaction ... is
 *  recorded as one step"). The picker's changes while it is open are a draft the swatch shows; the visit's end, the
 *  native `change` when the picker closes or the swatch losing focus, sends one `anim.skeleton.set` with the colour the
 *  swatch holds, unless it is the colour already set or already sent. The draft stays until the skeleton is read again
 *  with another colour, or the command is refused. */
function BoneColourField(props: {
  colour: string | null;
  disabled: boolean;
  id: string;
  command: string;
  onCommit: (rgb: string) => Promise<Envelope | null>;
}) {
  const { colour, disabled, id, command, onCommit } = props;
  const current = rgbOf(colour);
  // The draft and what was sent hold the colour read when they were made: a new read with another colour ends both.
  const [draft, setDraft] = useState<{ base: string; value: string } | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const sentRef = useRef<{ base: string; value: string } | null>(null);
  const latest = useRef({ current, onCommit });
  useEffect(() => {
    latest.current = { current, onCommit };
  });
  const commit = useCallback(() => {
    const el = input.current;
    if (!el) return;
    const v = el.value.toLowerCase();
    const { current: now, onCommit: send } = latest.current;
    const sent = sentRef.current;
    if (v === now || (sent?.base === now && sent.value === v)) return;
    sentRef.current = { base: now, value: v };
    void send(v.toUpperCase()).then((env) => {
      if (env?.status !== 'ok') {
        sentRef.current = null;
        setDraft(null);
      }
    });
  }, []);
  useEffect(() => {
    const el = input.current;
    if (!el) return;
    el.addEventListener('change', commit);
    return () => {
      el.removeEventListener('change', commit);
    };
  }, [commit]);
  return (
    <input
      ref={input}
      type="color"
      aria-label="Bone colour"
      value={draft?.base === current ? draft.value : current}
      disabled={disabled}
      data-tt-role="field"
      data-tt-id={id}
      data-tt-command={command}
      onChange={(e) => {
        setDraft({ base: current, value: e.currentTarget.value.toLowerCase() });
      }}
      onBlur={commit}
    />
  );
}

/** The skeleton page's own fields (05 §13.6). */
export function SkeletonFields({ skeletonId, frame }: { skeletonId: string; frame: number }) {
  useRenderProbe('SkeletonFields');
  const actions = useActions();
  const { skeleton } = useSkeletonRead(skeletonId, frame, false);
  const SET = 'anim.skeleton.set';
  const APPLY = 'anim.skeleton.restPose.apply';
  const refs = useMemo<readonly CommandRef[]>(
    () =>
      skeleton
        ? [
            { commandId: SET, params: { skeletonId, showRoot: skeleton.showRoot } },
            { commandId: APPLY, params: { skeletonId, scope: 'frame', frame } },
            { commandId: APPLY, params: { skeletonId, scope: 'allKeyframes' } },
          ]
        : [],
    [skeleton, skeletonId, frame],
  );
  const availability = useAvailability(refs);
  if (!skeleton) return null;
  const [setRef, frameRef, allRef] = refs;
  const enabled = setRef ? enabledIn(availability(setRef)) : false;
  const prefix = 'properties.skeleton';
  const toggle = (
    id: 'showTrack' | 'showRoot' | 'showBones' | 'showInfluence' | 'deformationEnabled',
    label: string,
  ) => {
    const p = { skeletonId, [id]: !skeleton[id] };
    return (
      <label key={id} className="field">
        <input
          type="checkbox"
          checked={skeleton[id]}
          disabled={!enabled}
          data-tt-role="checkbox"
          data-tt-id={`${prefix}.${id}`}
          data-tt-command={SET}
          data-tt-params={JSON.stringify(p)}
          onChange={() => {
            void actions.perform(SET, p);
          }}
        />{' '}
        {label}
      </label>
    );
  };
  const apply = (ref: CommandRef | undefined, id: string, label: string) => {
    const facts = ref ? availability(ref) : undefined;
    return (
      <button
        type="button"
        disabled={!enabledIn(facts)}
        {...(facts?.reason ? { title: facts.reason } : {})}
        data-tt-role="button"
        data-tt-id={`${prefix}.${id}`}
        data-tt-command={APPLY}
        data-tt-params={JSON.stringify(ref?.params ?? {})}
        onClick={() => {
          if (ref) void actions.perform(APPLY, ref.params);
        }}
      >
        {label}
      </button>
    );
  };
  return (
    <>
      <label className="field">
        Bone colour{' '}
        <BoneColourField
          colour={skeleton.boneColour}
          disabled={!enabled}
          id={`${prefix}.boneColour`}
          command={SET}
          onCommit={(boneColour) => actions.perform(SET, { skeletonId, boneColour })}
        />
        {skeleton.boneColour === null ? ' (preference)' : ''}
      </label>
      {toggle('showTrack', 'Show track')}
      {toggle('showRoot', 'Show root')}
      {toggle('showBones', 'Show bones')}
      {toggle('showInfluence', 'Show influence')}
      <label className="field">
        Vector quality{' '}
        <select
          aria-label="Vector quality"
          value={skeleton.vectorQuality}
          disabled={!enabled}
          data-tt-role="field"
          data-tt-id={`${prefix}.vectorQuality`}
          data-tt-command={SET}
          onChange={runChosen(actions)}
        >
          {VECTOR_QUALITIES.map(([q, label]) => (
            <option
              key={q}
              value={q}
              {...optionRef(`${prefix}.vectorQuality`, q, label, SET, { skeletonId, vectorQuality: q })}
            >
              {label}
            </option>
          ))}
        </select>
      </label>
      {toggle('deformationEnabled', 'Deformation')}
      {apply(frameRef, 'restPoseFrame', 'Copy Rest Pose to Current Frame')}
      {apply(allRef, 'restPoseAll', 'Copy Rest Pose to All Keyframes')}
    </>
  );
}

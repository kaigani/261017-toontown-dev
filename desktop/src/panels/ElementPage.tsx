// The Properties panel's Element page (04 §6.1, §6.3; M5 C5.2b; ruling E-59): the current element's panel. The Element
// panel (drawing, image, media, annotation) and the Peg panel build the fields whose commands M5 owns: name, start and
// duration (read-only), Type and Deformable (`element.properties.set`), the peg's loops (`anim.loop.set`, one state with
// the Timeline's `element.timing.set {loops}`, E-3) and Constant Z (the segment at the current frame, as the Timeline's
// toggle). The transform fields and options are 05's (M6 C6.1b: `TransformFields.tsx`, static values per SI-225's
// interim and ruling F-5). Velocity… opens the function editor on the node's `velocity` channel (M6 C6.2b, design note
// 10 §5), and the camera page shows the camera's fields (`CameraFields.tsx`, 05 §12.3). The sound panel is 07 §5's
// (M8 C8.1b, design note 5 section 7). Read with the C5.1b discipline: a read gate per read,
// the subscription made once per engine, a read again only after a notice that can change what is shown.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { optionRef, runChosen } from '../shell/listControl';
import { NumericField } from '../shell/NumericField';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell, useStoreValue } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';
import { frameOnlyNotice, projectOpen } from '../state/selectors';
import { useReadGate, useReadQueue } from '../state/readGate';
import { CameraFields } from './CameraFields';
import { EffectFields } from '../effects/EffectFields';
import { EFFECT_PAGES, PARTICLE_PAGES } from '../effects/effectModel';
import { OpenPreview } from '../effects/OpenPreview';
import { ParticleFields } from '../effects/ParticleFields';
import { BoneFields, SkeletonFields } from './SkeletonFields';
import { TransformFields } from './TransformFields';
import { parseElement, SOUND_BUTTONS, type ElementFacts } from './elementModel';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

const ROLES = [
  ['normal', 'Normal'],
  ['foreground', 'Foreground'],
  ['background', 'Background'],
  ['envelope', 'Envelope'],
] as const;

const CELL_BASED = new Set(['drawing', 'image', 'media', 'annotation']);

/** Events after which the element is read again. */
const REREAD = new Set([
  'element.state.changed',
  'doc.changed',
  'cell.exposures.changed',
  'anim.changed',
  'project.opened',
  'project.closed',
]);
/** Events after which the current element is read again. */
const CURRENT = new Set([
  'cell.selection.changed',
  'app.state.changed',
  'timeline.currentFrame.changed',
  'project.opened',
  'project.closed',
]);

function ReadOnly(props: { id: string; label: string; value: string }) {
  return (
    <div className="field">
      <span className="field-label">{props.label}</span>{' '}
      <span data-tt-role="text" data-tt-id={props.id} data-tt-value={props.value}>
        {props.value}
      </span>
    </div>
  );
}

export function ElementPage() {
  const { engine } = useShell();
  const actions = useActions();
  useRenderProbe('ElementPage');
  const open = useStoreValue(projectOpen);
  const [currentId, setCurrentId] = useState<string | null>(null);
  const [frame, setFrame] = useState(1);
  const [el, setEl] = useState<ElementFacts | null>(null);
  /** The motion keyframe that starts the segment at the current frame (a peg's Constant Z), when there is one. */
  const [segmentStart, setSegmentStart] = useState<number | null>(null);
  const currentGate = useReadGate();
  // One read of the current element in flight at a time (ruling F-82 item 3): it follows every played frame.
  const currentQueue = useReadQueue();
  const elementGate = useReadGate();
  const keysGate = useReadGate();

  const readCurrent = useCallback((): Promise<void> => {
    if (!open) return Promise.resolve();
    const live = currentGate();
    return engine
      .run('cell.selection.get', {})
      .done.then((env) => {
        if (!live() || env.status !== 'ok') return;
        const r = obj(env.result);
        setCurrentId(typeof r['currentElementId'] === 'string' ? r['currentElementId'] : null);
        setFrame(typeof r['currentFrame'] === 'number' ? r['currentFrame'] : 1);
      })
      .catch(() => undefined);
  }, [engine, currentGate, open]);

  const readElement = useCallback(() => {
    if (!open || currentId === null) return;
    const live = elementGate();
    void engine
      .run('element.get', { elementId: currentId })
      .done.then((env) => {
        if (live()) setEl(env.status === 'ok' ? parseElement(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine, elementGate, open, currentId]);

  // A skeleton is a peg with bones (05 §13.6): its page carries the peg's fields.
  const peg = el?.type === 'peg' || el?.type === 'skeleton';
  const readKeys = useCallback(() => {
    if (!open || currentId === null || !peg) return;
    const live = keysGate();
    void engine
      .run('anim.key.list', { nodeId: currentId, to: frame })
      .done.then((env) => {
        if (!live() || env.status !== 'ok') return;
        const keys = obj(env.result)['keys'];
        const starts = Array.isArray(keys)
          ? keys
              .map(obj)
              .filter((k) => typeof k['frame'] === 'number' && Array.isArray(k['channels']))
              .filter((k) => (k['channels'] as unknown[]).includes('position'))
              .map((k) => k['frame'] as number)
              .filter((f) => f <= frame)
          : [];
        setSegmentStart(starts.length > 0 ? Math.max(...starts) : null);
      })
      .catch(() => undefined);
  }, [engine, keysGate, open, currentId, peg, frame]);

  const readers = useRef({ readCurrent, readElement, readKeys });
  useEffect(() => {
    readers.current = { readCurrent, readElement, readKeys };
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        // A playback frame's notice is not read for (E-84 item 3): the frame comes with `timeline.currentFrame.changed`.
        if (CURRENT.has(e.name) && !frameOnlyNotice(e.name, e.payload))
          currentQueue(() => readers.current.readCurrent());
        if (REREAD.has(e.name)) {
          readers.current.readElement();
          readers.current.readKeys();
        }
      })
      .then((u) => {
        if (stopped) u();
        else off = u;
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, currentQueue]);
  useEffect(() => {
    currentQueue(readCurrent);
  }, [currentQueue, readCurrent]);
  useEffect(() => {
    readElement();
  }, [readElement]);
  useEffect(() => {
    readKeys();
  }, [readKeys]);

  // The editable fields' references, asked of the kernel (O-10).
  const refs = useMemo<readonly CommandRef[]>(() => {
    if (!el) return [];
    // Velocity… (design note 10 §5), last: the pages read their own references by position.
    const velocityRef: CommandRef = {
      commandId: 'anim.functionEditor.open',
      params: { nodeId: el.id, channel: 'velocity' },
    };
    if (CELL_BASED.has(el.type)) {
      return [
        { commandId: 'element.properties.set', params: { elementId: el.id, role: el.role } },
        { commandId: 'element.properties.set', params: { elementId: el.id, deformable: !el.deformable } },
        velocityRef,
      ];
    }
    if (el.type === 'peg' || el.type === 'skeleton') {
      return [
        { commandId: 'anim.loop.set', params: { nodeId: el.id, loops: el.loops } },
        {
          commandId: 'anim.path.lockDepth.set',
          params:
            segmentStart === null
              ? { nodeId: el.id, frame, enabled: true }
              : { nodeId: el.id, frame: segmentStart },
        },
        velocityRef,
      ];
    }
    if (el.type === 'camera' || el.type === 'bone') return [velocityRef];
    if (el.type === 'sound')
      return SOUND_BUTTONS.map((b) => ({ commandId: b.command, params: b.params(el.id) }));
    return [];
  }, [el, segmentStart, frame]);
  const availability = useAvailability(refs);

  if (!open || currentId === null || !el) {
    return (
      <p className="panel-empty" data-tt-role="text" data-tt-id="properties.element.none">
        No current element.
      </p>
    );
  }
  const common = (
    <>
      <ReadOnly id="properties.element.name" label="Name" value={el.name} />
      <ReadOnly id="properties.element.start" label="Start" value={String(el.start)} />
      <ReadOnly id="properties.element.duration" label="Duration" value={String(el.duration)} />
    </>
  );
  // Velocity… (05 §10.3; design note 10 §5): the function editor on the node's `velocity` channel, the panel shown.
  const velocityParams = { nodeId: el.id, channel: 'velocity' };
  const velocityFacts = availability({ commandId: 'anim.functionEditor.open', params: velocityParams });
  const velocity = (
    <button
      type="button"
      disabled={!enabledIn(velocityFacts)}
      {...(velocityFacts?.reason ? { title: velocityFacts.reason } : {})}
      data-tt-role="button"
      data-tt-id={`properties.${['peg', 'camera', 'skeleton', 'bone'].includes(el.type) ? el.type : 'element'}.velocity`}
      data-tt-command="anim.functionEditor.open"
      data-tt-params={JSON.stringify(velocityParams)}
      onClick={() => {
        void actions.perform('anim.functionEditor.open', velocityParams).then((env) => {
          if (env?.status === 'ok')
            void actions.perform('window.panel.set', { panelId: 'functionEditor', visible: true });
        });
      }}
    >
      Velocity…
    </button>
  );

  if (CELL_BASED.has(el.type)) {
    const [roleRef, deformRef] = refs;
    const roleFacts = roleRef ? availability(roleRef) : undefined;
    const deformFacts = deformRef ? availability(deformRef) : undefined;
    return (
      <div
        className="element-page"
        data-tt-role="group"
        data-tt-id="properties.element"
        data-tt-label="Element"
      >
        {common}
        {velocity}
        {el.annotation ? (
          <ReadOnly id="properties.element.type" label="Type" value="Annotation" />
        ) : (
          <label className="field">
            <span className="field-label">Type</span>{' '}
            <select
              aria-label="Type"
              value={el.role}
              disabled={!enabledIn(roleFacts)}
              {...(roleFacts?.reason ? { title: roleFacts.reason } : {})}
              data-tt-role="field"
              data-tt-id="properties.element.type"
              data-tt-command="element.properties.set"
              onChange={runChosen(actions)}
            >
              {ROLES.map(([role, label]) => (
                <option
                  key={role}
                  value={role}
                  {...optionRef('properties.element.type', role, label, 'element.properties.set', {
                    elementId: el.id,
                    role,
                  })}
                >
                  {label}
                </option>
              ))}
            </select>
          </label>
        )}
        <label className="field check-field">
          <input
            type="checkbox"
            checked={el.deformable}
            disabled={!enabledIn(deformFacts)}
            data-tt-role="checkbox"
            data-tt-id="properties.element.deformable"
            data-tt-command="element.properties.set"
            data-tt-params={JSON.stringify({ elementId: el.id, deformable: !el.deformable })}
            onChange={() => {
              void actions.perform('element.properties.set', {
                elementId: el.id,
                deformable: !el.deformable,
              });
            }}
          />{' '}
          Deformable
        </label>
        <TransformFields nodeId={el.id} frame={frame} prefix="properties.element" />
      </div>
    );
  }

  if (el.type === 'peg' || el.type === 'skeleton') {
    const [loopRef, depthRef] = refs;
    const kind = el.type;
    const loopFacts = loopRef ? availability(loopRef) : undefined;
    const depthFacts = depthRef ? availability(depthRef) : undefined;
    const depthParams =
      depthFacts && depthFacts.params !== null && typeof depthFacts.params === 'object'
        ? (depthFacts.params as Record<string, unknown>)
        : (depthRef?.params ?? {});
    return (
      <div
        className="element-page"
        data-tt-role="group"
        data-tt-id={`properties.${kind}`}
        data-tt-label={kind === 'peg' ? 'Peg' : 'Skeleton'}
      >
        {common}
        {velocity}
        <label className="field">
          <span className="field-label">Loops (1: not looped)</span>{' '}
          <NumericField
            id={`properties.${kind}.loops`}
            label="Loops"
            role="field"
            command="anim.loop.set"
            params={{ nodeId: el.id }}
            value={el.loops}
            range={{ min: 1, max: 10_000, integer: true }}
            disabled={!enabledIn(loopFacts)}
            onCommit={(loops) => {
              void actions.perform('anim.loop.set', { nodeId: el.id, loops });
            }}
          />
        </label>
        <label className="field check-field">
          <input
            type="checkbox"
            checked={depthFacts?.checked === true}
            disabled={!enabledIn(depthFacts)}
            {...(depthFacts?.reason ? { title: depthFacts.reason } : {})}
            data-tt-role="checkbox"
            data-tt-id={`properties.${kind}.constantZ`}
            data-tt-command="anim.path.lockDepth.set"
            data-tt-params={JSON.stringify(depthParams)}
            onChange={() => {
              void actions.perform('anim.path.lockDepth.set', depthParams);
            }}
          />{' '}
          Constant Z
        </label>
        <TransformFields nodeId={el.id} frame={frame} prefix={`properties.${kind}`} />
        {kind === 'skeleton' && <SkeletonFields skeletonId={el.id} frame={frame} />}
      </div>
    );
  }

  if (el.type === 'bone') {
    return (
      <div className="element-page" data-tt-role="group" data-tt-id="properties.bone" data-tt-label="Bone">
        {common}
        <BoneFields boneId={el.id} frame={frame} />
      </div>
    );
  }

  if (el.type === 'camera') {
    return (
      <div
        className="element-page"
        data-tt-role="group"
        data-tt-id="properties.camera"
        data-tt-label="Camera"
      >
        <ReadOnly id="properties.element.name" label="Name" value={el.name} />
        {velocity}
        <CameraFields cameraId={el.id} frame={frame} />
      </div>
    );
  }

  // An effect's page (06 §2.11; M7 C7.2b, design note 5 §5). Keyed: a drag belongs to one effect.
  if (EFFECT_PAGES.has(el.type)) {
    return (
      <div
        className="element-page"
        data-tt-role="group"
        data-tt-id="properties.element"
        data-tt-label="Element"
      >
        {common}
        <EffectFields key={el.id} effectId={el.id} type={el.type} frame={frame} />
        <OpenPreview />
      </div>
    );
  }

  // A particle effect's page: its block under the current frame (M7 C7.3b, design note 7 §6).
  if (PARTICLE_PAGES.has(el.type)) {
    return (
      <div
        className="element-page"
        data-tt-role="group"
        data-tt-id="properties.element"
        data-tt-label="Element"
      >
        {common}
        <ParticleFields key={el.id} effectId={el.id} type={el.type} frame={frame} />
        <OpenPreview />
      </div>
    );
  }

  // 07 §5: the sound panel. Each button's state is the kernel's (Import and Lip-sync arrive with later parts).
  if (el.type === 'sound') {
    return (
      <div className="element-page" data-tt-role="group" data-tt-id="properties.sound" data-tt-label="Sound">
        <ReadOnly id="properties.element.name" label="Name" value={el.name} />
        <div className="field">
          {SOUND_BUTTONS.map((b) => {
            const params = b.params(el.id);
            const facts = availability({ commandId: b.command, params });
            return (
              <button
                key={b.id}
                type="button"
                disabled={!enabledIn(facts)}
                {...(facts?.reason ? { title: facts.reason } : {})}
                data-tt-role="button"
                data-tt-id={`properties.sound.${b.id}`}
                data-tt-command={b.command}
                data-tt-params={JSON.stringify(params)}
                onClick={() => {
                  void actions.perform(b.command, params);
                }}
              >
                {b.label}
              </button>
            );
          })}
        </div>
      </div>
    );
  }

  return (
    <div
      className="element-page"
      data-tt-role="group"
      data-tt-id="properties.element"
      data-tt-label="Element"
    >
      {common}
    </div>
  );
}

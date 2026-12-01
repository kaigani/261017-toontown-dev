// The Properties panel's Element page (04 §6.1, §6.3; M5 C5.2b; ruling E-59): the current element's panel. The Element
// panel (drawing, image, media, annotation) and the Peg panel build the fields whose commands M5 owns: name, start and
// duration (read-only), Type and Deformable (`element.properties.set`), the peg's loops (`anim.loop.set`, one state with
// the Timeline's `element.timing.set {loops}`, E-3) and Constant Z (the segment at the current frame, as the Timeline's
// toggle). The transform fields and velocity are 05's (owner M6, SI-096 unresolved): present and disabled with that
// owner. The camera panel is M6's and the sound panel M8's (E-59). Read with the C5.1b discipline: a read gate per read,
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
import { useReadGate } from '../state/readGate';
import {
  parseElement,
  SOUND_OWNER,
  TRANSFORM_OWNER,
  VELOCITY_OWNER,
  type ElementFacts,
} from './elementModel';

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
const CURRENT = new Set(['cell.selection.changed', 'app.state.changed', 'timeline.currentFrame.changed']);

/** A field present and disabled with its owner (E-59: disabled rather than hidden). */
function Owned(props: { id: string; label: string; owner: string }) {
  return (
    <label className="field owned">
      {props.label}{' '}
      <input
        disabled
        aria-label={props.label}
        title={`${props.label} — arrives with ${props.owner}`}
        data-tt-role="field"
        data-tt-id={props.id}
        data-tt-gui-only="placeholder"
        data-tt-disabled-reason={`arrives with ${props.owner}`}
        value=""
        onChange={() => undefined}
      />
    </label>
  );
}

function ReadOnly(props: { id: string; label: string; value: string }) {
  return (
    <div className="field">
      <span>{props.label}</span>{' '}
      <span data-tt-role="text" data-tt-id={props.id} data-tt-value={props.value}>
        {props.value}
      </span>
    </div>
  );
}

const ELEMENT_TRANSFORM: readonly (readonly [string, string])[] = [
  ['rotation', 'Rotation'],
  ['skew', 'Skew'],
  ['offsetEW', 'Offset EW'],
  ['offsetNS', 'Offset NS'],
  ['offsetFB', 'Offset FB'],
  ['scaleEW', 'Scale EW'],
  ['scaleNS', 'Scale NS'],
  ['keepProportions', 'Keep proportions'],
  ['rotationPivotEW', 'Rotation pivot EW'],
  ['rotationPivotNS', 'Rotation pivot NS'],
  ['useRotationPivot', 'Use rotation pivot'],
  ['scalePivotEW', 'Scale pivot EW'],
  ['scalePivotNS', 'Scale pivot NS'],
  ['orientToPath', 'Orient to path'],
];
const PEG_TRANSFORM: readonly (readonly [string, string])[] = [
  ['scaleEW', 'Scale EW'],
  ['scaleNS', 'Scale NS'],
  ['keepProportions', 'Keep proportions'],
  ['skew', 'Skew'],
  ['rotation', 'Rotation'],
  ['pivotApplication', 'Pivot application'],
  ['orientToPath', 'Orient to path'],
];
const CAMERA_FIELDS: readonly (readonly [string, string])[] = [
  ['resolution', 'Resolution'],
  ['offsetEW', 'Offset EW'],
  ['offsetNS', 'Offset NS'],
  ['offsetFB', 'Offset FB'],
  ['fieldOfView', 'Field of view'],
];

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
  const elementGate = useReadGate();
  const keysGate = useReadGate();

  const readCurrent = useCallback(() => {
    if (!open) return;
    const live = currentGate();
    void engine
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

  const peg = el?.type === 'peg';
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
        if (CURRENT.has(e.name) && !frameOnlyNotice(e.name, e.payload)) readers.current.readCurrent();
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
  }, [engine]);
  useEffect(() => {
    readCurrent();
  }, [readCurrent]);
  useEffect(() => {
    readElement();
  }, [readElement]);
  useEffect(() => {
    readKeys();
  }, [readKeys]);

  // The editable fields' references, asked of the kernel (O-10).
  const refs = useMemo<readonly CommandRef[]>(() => {
    if (!el) return [];
    if (CELL_BASED.has(el.type)) {
      return [
        { commandId: 'element.properties.set', params: { elementId: el.id, role: el.role } },
        { commandId: 'element.properties.set', params: { elementId: el.id, deformable: !el.deformable } },
      ];
    }
    if (el.type === 'peg') {
      return [
        { commandId: 'anim.loop.set', params: { nodeId: el.id, loops: el.loops } },
        {
          commandId: 'anim.path.lockDepth.set',
          params:
            segmentStart === null
              ? { nodeId: el.id, frame, enabled: true }
              : { nodeId: el.id, frame: segmentStart },
        },
      ];
    }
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
  const velocity = (
    <button
      type="button"
      disabled
      title={`Velocity — arrives with ${VELOCITY_OWNER}`}
      data-tt-role="button"
      data-tt-id="properties.element.velocity"
      data-tt-gui-only="placeholder"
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
            Type{' '}
            <select
              aria-label="Type"
              value={el.role}
              disabled={!enabledIn(roleFacts)}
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
        <label className="field">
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
        {ELEMENT_TRANSFORM.map(([id, label]) => (
          <Owned key={id} id={`properties.element.${id}`} label={label} owner={TRANSFORM_OWNER} />
        ))}
      </div>
    );
  }

  if (el.type === 'peg') {
    const [loopRef, depthRef] = refs;
    const loopFacts = loopRef ? availability(loopRef) : undefined;
    const depthFacts = depthRef ? availability(depthRef) : undefined;
    const depthParams =
      depthFacts && depthFacts.params !== null && typeof depthFacts.params === 'object'
        ? (depthFacts.params as Record<string, unknown>)
        : (depthRef?.params ?? {});
    return (
      <div className="element-page" data-tt-role="group" data-tt-id="properties.peg" data-tt-label="Peg">
        {common}
        {velocity}
        <label className="field">
          Loops (1: not looped){' '}
          <NumericField
            id="properties.peg.loops"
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
        <label className="field">
          <input
            type="checkbox"
            checked={depthFacts?.checked === true}
            disabled={!enabledIn(depthFacts)}
            {...(depthFacts?.reason ? { title: depthFacts.reason } : {})}
            data-tt-role="checkbox"
            data-tt-id="properties.peg.constantZ"
            data-tt-command="anim.path.lockDepth.set"
            data-tt-params={JSON.stringify(depthParams)}
            onChange={() => {
              void actions.perform('anim.path.lockDepth.set', depthParams);
            }}
          />{' '}
          Constant Z
        </label>
        {PEG_TRANSFORM.map(([id, label]) => (
          <Owned key={id} id={`properties.peg.${id}`} label={label} owner={TRANSFORM_OWNER} />
        ))}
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
        {CAMERA_FIELDS.map(([id, label]) => (
          <Owned key={id} id={`properties.camera.${id}`} label={label} owner={TRANSFORM_OWNER} />
        ))}
      </div>
    );
  }

  if (el.type === 'sound') {
    return (
      <div className="element-page" data-tt-role="group" data-tt-id="properties.sound" data-tt-label="Sound">
        <ReadOnly id="properties.element.name" label="Name" value={el.name} />
        <p data-tt-role="text" data-tt-id="properties.sound.owner">
          {`The sound panel arrives with ${SOUND_OWNER}.`}
        </p>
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

// The Properties panel's camera page (05 §12.3; design note 10 §5; M6 C6.2b step 4): the camera's resolution
// (read-only, the project's camera size), its offset (the static position X / Y / Z), roll, FOV mode and FOV, read
// with `anim.camera.get {cameraId, frame}` and each committed as one `anim.camera.set` (one undo step). A refused value
// returns the field to the kernel's value with the reason (E-53, the numeric field and the actions' refusal line). Read
// with a read gate and a read queue (ruling F-82 item 3): a played frame asks no more than one read at a time.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { optionRef, runChosen } from '../shell/listControl';
import { NumericField } from '../shell/NumericField';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate, useReadQueue } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { parseCamera, type CameraFacts } from './cameraModel';
import { AXES, type Axis } from './transformModel';
import { distanceField, useDistanceUnits } from './useDistanceUnits';

type Obj = Record<string, unknown>;

const COMMAND = 'anim.camera.set';
const PREFIX = 'properties.camera';
/** Events after which the camera is read again. */
const REREAD = new Set([
  'anim.changed',
  'doc.changed',
  'element.state.changed',
  'project.opened',
  'project.closed',
]);
const FOV_MODES: readonly (readonly ['static' | 'dynamic', string])[] = [
  ['static', 'Static'],
  ['dynamic', 'Dynamic (the fov channel)'],
];

export function CameraFields({ cameraId, frame }: { cameraId: string; frame: number }) {
  useRenderProbe('CameraFields');
  const { engine } = useShell();
  const actions = useActions();
  const [camera, setCamera] = useState<CameraFacts | null>(null);
  const gate = useReadGate();
  const queue = useReadQueue();
  // The offsets in the coordinate unit (05 line 840; ruling F-99 item 6).
  const units = useDistanceUnits();

  const read = useCallback((): Promise<void> => {
    const live = gate();
    return engine
      .run('anim.camera.get', { cameraId, frame })
      .done.then((env) => {
        if (live()) setCamera(env.status === 'ok' ? parseCamera(env.result) : null);
      })
      .catch(() => undefined);
  }, [engine, gate, cameraId, frame]);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    queue(read);
  }, [queue, read]);
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        if (REREAD.has(e.name)) queue(() => reader.current());
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2): a change between the first read and the subscription is not lost.
        queue(() => reader.current());
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, queue]);

  const set = useCallback((members: Obj) => ({ cameraId, ...members }), [cameraId]);
  const refs = useMemo<readonly CommandRef[]>(
    () => (camera ? [{ commandId: COMMAND, params: set({ roll: camera.roll }) }] : []),
    [camera, set],
  );
  const availability = useAvailability(refs);

  if (!camera) return null;
  const facts = availability({ commandId: COMMAND, params: set({ roll: camera.roll }) });
  const enabled = enabledIn(facts);
  const field = (
    id: string,
    label: string,
    value: number,
    members: (v: number) => Obj,
    range: { min?: number; max?: number } = {},
    axis: Axis | null = null,
  ) => {
    const d = axis ? distanceField(units, axis) : null;
    return (
      <div key={id} className="field">
        <label>
          <span className="field-label">{d ? `${label} (${d.unit})` : label}</span>{' '}
          <NumericField
            id={`${PREFIX}.${id}`}
            label={label}
            value={d ? d.shown(value) : value}
            range={range}
            command={COMMAND}
            params={set(members(value))}
            disabled={!enabled}
            {...(d ? { format: d.format, parse: d.parse } : {})}
            onCommit={(v) => actions.submitTyped(COMMAND, set(members(d ? d.stored(v) : v)))}
          />
        </label>
      </div>
    );
  };
  const at = camera.position;
  return (
    <>
      <div className="field">
        <span className="field-label">Resolution</span>{' '}
        <span data-tt-role="text" data-tt-id={`${PREFIX}.resolution`}>
          {camera.resolution ? `${String(camera.resolution.w)} × ${String(camera.resolution.h)}` : '—'}
        </span>
      </div>
      <fieldset className="field-group" data-tt-role="group" data-tt-id={`${PREFIX}.offset`}>
        <legend>Offset</legend>
        {field('offsetX', 'Offset X', at.x, (v) => ({ position: { ...at, x: v } }), {}, AXES.x)}
        {field('offsetY', 'Offset Y', at.y, (v) => ({ position: { ...at, y: v } }), {}, AXES.y)}
        {field('offsetZ', 'Offset Z', at.z, (v) => ({ position: { ...at, z: v } }), {}, AXES.z)}
      </fieldset>
      {field('roll', 'Roll (°)', camera.roll, (v) => ({ roll: v }))}
      <label className="field">
        <span className="field-label">FOV mode</span>{' '}
        <select
          aria-label="FOV mode"
          value={camera.fovMode}
          disabled={!enabled}
          {...(facts?.reason ? { title: facts.reason } : {})}
          data-tt-role="field"
          data-tt-id={`${PREFIX}.fovMode`}
          data-tt-command={COMMAND}
          onChange={runChosen(actions)}
        >
          {FOV_MODES.map(([mode, label]) => (
            <option
              key={mode}
              value={mode}
              {...optionRef(`${PREFIX}.fovMode`, mode, label, COMMAND, set({ fovMode: mode }))}
            >
              {label}
            </option>
          ))}
        </select>
      </label>
      {field('fov', 'FOV (°)', camera.fov, (v) => ({ fov: v }), { min: 1, max: 179 })}
    </>
  );
}

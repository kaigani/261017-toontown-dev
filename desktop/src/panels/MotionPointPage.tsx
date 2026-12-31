// The Properties panel's Motion point page (05 §9.4; design note 10 §4; M6 C6.2b step 3). It shows the selected motion
// points (the `functionEditor` context's selection, read through the window's `motion_points` read): the owner, the
// frame (a keyframe's, editable; a control point's derived passage frame, read-only), Lock in time, Constant segment,
// the position, for keyframes the node's rotation, scale and pivot at the keyframe's frame, and the TCB sliders. Every
// change is one `anim.path.point.set` naming every selected point (05 §9.4). A TCB slider's drag previews the path in
// the scene views (`tt-path-preview`, which each scene view answers through `scene_path_preview {view, set}`) and
// commits one step on release (05 line 702). A refused value returns the field to the kernel's value with the reason
// (E-53, through the numeric field and the actions' refusal line).
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import type { CommandRef } from '../shell/availability';
import { NumericField } from '../shell/NumericField';
import { enabledIn, useAvailability } from '../shell/useAvailability';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { useRenderProbe } from '../state/renderProbe';
import { parseMotionPoints, selectionFacts, TCB, type MotionPoint } from './motionPointModel';
import { AXES, type Axis } from './transformModel';
import { distanceField, useDistanceUnits } from './useDistanceUnits';

const COMMAND = 'anim.path.point.set';
const PREFIX = 'properties.motionPoint';

/** 05 §9.4's actions (§9.5, §9.6). */
const PAGE_ACTIONS = [
  { id: 'addKey', label: 'Add keyframe', command: 'anim.path.point.add', kind: 'key' },
  { id: 'addControl', label: 'Add control point', command: 'anim.path.point.add', kind: 'control' },
  { id: 'remove', label: 'Remove', command: 'anim.path.point.remove' },
  { id: 'previous', label: 'Previous', command: 'anim.path.point.select', relation: 'prev' },
  { id: 'next', label: 'Next', command: 'anim.path.point.select', relation: 'next' },
] as const;
/** Events after which the points are read again (none of them comes per played frame). */
const REREAD = new Set([
  'anim.changed',
  'doc.changed',
  'edit.selection.changed',
  'project.opened',
  'project.closed',
]);

/** The scene views' path preview for a TCB drag (`null` ends it): `CanvasView` answers it in each scene view. */
export const PATH_PREVIEW_EVENT = 'tt-path-preview';
function previewPath(set: Record<string, unknown> | null): void {
  window.dispatchEvent(new CustomEvent<Record<string, unknown> | null>(PATH_PREVIEW_EVENT, { detail: set }));
}

export function MotionPointPage() {
  useRenderProbe('MotionPointPage');
  const { engine } = useShell();
  const actions = useActions();
  // Distances in the coordinate unit (05 line 840; ruling F-99 item 6).
  const units = useDistanceUnits();
  const [points, setPoints] = useState<MotionPoint[] | null>(null);
  const gate = useReadGate();

  const read = useCallback(() => {
    if (!engine.motionPoints) return;
    const live = gate();
    engine
      .motionPoints({})
      .then((v) => {
        if (!live()) return;
        try {
          setPoints(parseMotionPoints(v));
        } catch {
          setPoints([]);
        }
      })
      .catch(() => {
        if (live()) setPoints([]);
      });
  }, [engine, gate]);
  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    reader.current();
    void engine
      .onEvent((e) => {
        if (REREAD.has(e.name)) reader.current();
      })
      .then((u) => {
        if (stopped) {
          u();
          return;
        }
        off = u;
        // Read again once subscribed (D-86 item 2): a change between the first read and the subscription is not lost.
        reader.current();
      });
    return () => {
      stopped = true;
      off?.();
      previewPath(null);
    };
  }, [engine]);

  const facts = useMemo(() => selectionFacts(points ?? []), [points]);
  const first = points?.[0] ?? null;
  const set = useCallback(
    (members: Record<string, unknown>) => ({ pointIds: facts.ids, ...members }),
    [facts.ids],
  );
  // 05 §9.4's last row (§9.5, §9.6): add a keyframe or a control point at the current frame on the owner's path, remove
  // the selected points, step to the previous or next point (which selects it and moves the current frame to a
  // keyframe's, 05 line 718).
  const pageActions = useMemo(() => {
    if (!first) return [];
    return PAGE_ACTIONS.map((a) => ({
      ...a,
      ref: {
        commandId: a.command,
        params:
          a.command === 'anim.path.point.remove'
            ? { pointIds: facts.ids }
            : a.command === 'anim.path.point.add'
              ? { nodeId: first.nodeId, kind: a.kind }
              : { nodeId: first.nodeId, relation: a.relation },
      } satisfies CommandRef,
    }));
  }, [first, facts.ids]);
  const refs = useMemo<readonly CommandRef[]>(() => {
    if (!first) return [];
    return [
      { commandId: COMMAND, params: set({ lockInTime: first.kind !== 'key' }) },
      { commandId: COMMAND, params: set({ tension: first.tension }) },
      ...pageActions.map((a) => a.ref),
    ];
  }, [first, set, pageActions]);
  const availability = useAvailability(refs);

  // The TCB slider being dragged: its value until the release commits it (the field shows the kernel's value again
  // once the answer's notice has been read).
  const [dragging, setDragging] = useState<{ key: string; value: number } | null>(null);

  if (points === null || !first) {
    return (
      <p className="empty-page" data-tt-role="text" data-tt-id={`${PREFIX}.none`}>
        No motion point is selected. Select one with the Motion tool.
      </p>
    );
  }
  const enabled = enabledIn(availability({ commandId: COMMAND, params: set({ tension: first.tension }) }));
  const lockFacts = availability({ commandId: COMMAND, params: set({ lockInTime: first.kind !== 'key' }) });
  const one = points.length === 1;

  const numeric = (
    id: string,
    label: string,
    value: number,
    members: (v: number) => Record<string, unknown>,
    range: { min?: number; max?: number; integer?: boolean } = {},
    disabled = false,
    axis: Axis | null = null,
  ) => {
    // A distance shows and is typed in the coordinate unit and is committed in fields (F-99 item 6).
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
            disabled={!enabled || disabled}
            {...(d ? { format: d.format, parse: d.parse } : {})}
            onCommit={(v) => actions.submitTyped(COMMAND, set(members(d ? d.stored(v) : v)))}
          />
        </label>
      </div>
    );
  };
  const checkbox = (
    id: string,
    label: string,
    on: boolean,
    members: Record<string, unknown>,
    disabled = false,
  ) => (
    <label key={id} className="field check-field">
      <input
        type="checkbox"
        checked={on}
        disabled={!enabled || disabled}
        {...(id === 'lockInTime' && lockFacts?.reason ? { title: lockFacts.reason } : {})}
        data-tt-role="checkbox"
        data-tt-id={`${PREFIX}.${id}`}
        data-tt-command={COMMAND}
        data-tt-params={JSON.stringify(set(members))}
        onChange={() => {
          void actions.perform(COMMAND, set(members));
        }}
      />{' '}
      {label}
    </label>
  );
  const slider = (key: (typeof TCB)[number]['key'], label: string) => {
    const kernel = first[key];
    const value = dragging?.key === key ? dragging.value : kernel;
    const commit = () => {
      if (dragging?.key !== key) return;
      const v = dragging.value;
      setDragging(null);
      previewPath(null);
      if (v !== kernel) void actions.submitTyped(COMMAND, set({ [key]: v }));
    };
    return (
      <label key={key} className="field">
        <span className="field-label">{label}</span>{' '}
        <input
          type="range"
          min={-1}
          max={1}
          step={0.01}
          value={value}
          aria-label={label}
          disabled={!enabled}
          data-tt-role="field"
          data-tt-id={`${PREFIX}.${key}`}
          data-tt-command={COMMAND}
          data-tt-params={JSON.stringify(set({ [key]: kernel }))}
          onChange={(e) => {
            const v = Number(e.currentTarget.value);
            setDragging({ key, value: v });
            previewPath(set({ [key]: v }));
          }}
          onPointerUp={commit}
          onKeyUp={commit}
          onBlur={commit}
        />{' '}
        <output data-tt-role="text" data-tt-id={`${PREFIX}.${key}.value`}>
          {value.toFixed(2)}
        </output>
      </label>
    );
  };

  return (
    <div className="motion-point-page" data-tt-role="group" data-tt-id={PREFIX}>
      <div className="field">
        <span className="field-label">Owner</span>{' '}
        <span data-tt-role="text" data-tt-id={`${PREFIX}.owner`}>
          {facts.owner}
        </span>
        {!one && (
          <small data-tt-role="text" data-tt-id={`${PREFIX}.count`}>
            {' '}
            ({points.length} points)
          </small>
        )}
      </div>
      {first.kind === 'key' && one ? (
        numeric('frame', 'Frame', first.frame, (v) => ({ frame: v }), { min: 1, integer: true })
      ) : (
        <div className="field">
          <span className="field-label">Frame</span>{' '}
          <span data-tt-role="text" data-tt-id={`${PREFIX}.frame`}>
            {first.kind === 'key' ? String(first.frame) : first.frame.toFixed(2)}
          </span>
        </div>
      )}
      {checkbox('lockInTime', 'Lock in time', first.kind === 'key', { lockInTime: first.kind !== 'key' })}
      {checkbox(
        'constantSegment',
        'Constant segment',
        facts.allKeys && first.constantSegment,
        { constantSegment: !first.constantSegment },
        !facts.allKeys,
      )}
      <fieldset className="field-group" data-tt-role="group" data-tt-id={`${PREFIX}.position`}>
        <legend>Position</legend>
        {numeric('x', 'X', first.x, (v) => ({ x: v }), {}, false, AXES.x)}
        {numeric('y', 'Y', first.y, (v) => ({ y: v }), {}, false, AXES.y)}
        {numeric('z', 'Z', first.z, (v) => ({ z: v }), {}, false, AXES.z)}
      </fieldset>
      {facts.allKeys && first.atFrame && (
        <fieldset className="field-group" data-tt-role="group" data-tt-id={`${PREFIX}.atFrame`}>
          <legend>At the keyframe&apos;s frame</legend>
          {numeric('rotation', 'Rotation (°)', first.atFrame.rotation, (v) => ({ rotation: v }))}
          {numeric('scaleX', 'Scale X', first.atFrame.scale.x, (v) => ({
            scale: { x: v, y: first.atFrame?.scale.y ?? 1 },
          }))}
          {numeric('scaleY', 'Scale Y', first.atFrame.scale.y, (v) => ({
            scale: { x: first.atFrame?.scale.x ?? 1, y: v },
          }))}
          {numeric(
            'pivotX',
            'Pivot X',
            first.atFrame.pivot.x,
            (v) => ({ pivot: { x: v, y: first.atFrame?.pivot.y ?? 0 } }),
            {},
            false,
            AXES.x,
          )}
          {numeric(
            'pivotY',
            'Pivot Y',
            first.atFrame.pivot.y,
            (v) => ({ pivot: { x: first.atFrame?.pivot.x ?? 0, y: v } }),
            {},
            false,
            AXES.y,
          )}
        </fieldset>
      )}
      <fieldset className="field-group" data-tt-role="group" data-tt-id={`${PREFIX}.tcb`}>
        <legend>Tension, continuity, bias</legend>
        {TCB.map((t) => slider(t.key, t.label))}
      </fieldset>
      <div className="field-row" role="group" aria-label="Motion points" data-tt-role="group">
        {pageActions.map((a) => (
          <button
            key={a.id}
            type="button"
            data-tt-role="button"
            data-tt-id={`${PREFIX}.${a.id}`}
            data-tt-command={a.ref.commandId}
            data-tt-params={JSON.stringify(a.ref.params)}
            disabled={!enabledIn(availability(a.ref))}
            onClick={() => void actions.run(a.ref.commandId, a.ref.params)}
          >
            {a.label}
          </button>
        ))}
      </div>
    </div>
  );
}

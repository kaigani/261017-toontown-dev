// The tint dialogs (M7 design note 3 §5; 03 §4.5 Tint Offset, §4.6 Tint Blend), opened by the kernel's
// `shell.tintDialog` notice (`colour.tintDialog.open {mode}`). Each control is a slider kept in step with a numeric
// field; typed values are clamped. The preview: each change sends the command with `dryRun: true`, and every changed
// swatch's value after is relayed as a substitution (the colour editor's relay, §4.2), so every window's canvases draw
// it; a swatch the newest answer no longer changes is relayed `null`. The dry run runs against the document, unchanged
// until OK, so the offsets apply to the values the style had when the dialog opened (03 §4.5). Only the newest change
// is asked while one is in flight. A change to the target palette re-runs the dry run on its new values (condition 3).
// OK sends the command once (one step, "Offset Style" or "Blend Style"), then clears the previews; a refusal stays on
// the dialog. Cancel clears them and sends nothing.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import type { EngineApi } from '../ipc';
import { Dialog } from '../shell/dialogs';
import { FieldRefusal } from '../shell/FieldRefusal';
import { NumericField } from '../shell/NumericField';
import { parseNumber, type Parsed } from '../shell/numeric';
import { useShell } from '../state/context';
import { ColourPickers } from './ColourPickers';
import { ColourChip } from './ColourChip';
import type { Rgba } from './editorModel';
import { changedOf, OFFSET_RANGES, OFFSETS, tintCall, type Offsets, type TintTarget } from './tintModel';

function clamped(lo: number, hi: number) {
  return (text: string): Parsed => {
    const p = parseNumber(text, {});
    return p.ok ? { ok: true, value: Math.min(hi, Math.max(lo, Math.round(p.value))) } : p;
  };
}

/** A slider kept in step with a numeric field. */
function SliderField(props: {
  id: string;
  label: string;
  value: number;
  range: readonly [number, number];
  onChange: (v: number) => void;
}) {
  const { id, label, value, range, onChange } = props;
  const [lo, hi] = range;
  return (
    <div className="tint-field">
      <span className="tint-field-letter" aria-hidden="true">
        {label}
      </span>
      <input
        type="range"
        data-tt-role="slider"
        data-tt-id={`${id}.slider`}
        data-tt-gui-only="typing"
        aria-label={`${label} slider`}
        min={lo}
        max={hi}
        step={1}
        value={value}
        onChange={(e) => {
          onChange(Number(e.target.value));
        }}
      />
      <NumericField
        id={id}
        label={label}
        value={value}
        range={{ min: lo, max: hi, integer: true }}
        guiOnly="typing"
        parse={clamped(lo, hi)}
        onCommit={onChange}
      />
    </div>
  );
}

/** The dry runs and their relayed previews: `ask(call)` previews it; `clear()` relays null for every previewed swatch. */
function usePreview(engine: EngineApi, styleId: string) {
  const shown = useRef(new Set<string>());
  const flight = useRef<{ busy: boolean; next: { command: string; params: Record<string, unknown> } | null }>(
    {
      busy: false,
      next: null,
    },
  );
  const closed = useRef(false);
  const relay = useCallback(
    (colourId: string, value: Record<string, unknown> | null) =>
      (engine.colourPreview?.({ colourId, styleId, value }) ?? Promise.resolve()).catch(() => undefined),
    [engine, styleId],
  );
  const clear = useCallback(async () => {
    closed.current = true;
    const ids = [...shown.current];
    shown.current.clear();
    await Promise.all(ids.map((id) => relay(id, null)));
  }, [relay]);
  const ask = useCallback(
    (call: { command: string; params: Record<string, unknown> }) => {
      flight.current.next = call;
      if (flight.current.busy) return;
      flight.current.busy = true;
      const superseded = () => closed.current || flight.current.next !== null;
      void (async () => {
        while (flight.current.next && !closed.current) {
          const c = flight.current.next;
          flight.current.next = null;
          const env = await (
            c.command === 'colour.tintBlend.apply'
              ? engine.run('colour.tintBlend.apply', { ...c.params, dryRun: true })
              : engine.run('colour.tintOffset.apply', { ...c.params, dryRun: true })
          ).done.catch(() => null);
          // Closed, or a newer change waits, while this answer came: it is not drawn.
          if (superseded()) continue;
          const changed = env?.status === 'ok' ? changedOf(env.result) : null;
          if (!changed) continue;
          const gone = [...shown.current].filter((id) => !changed.has(id));
          for (const id of gone) shown.current.delete(id);
          for (const id of changed.keys()) shown.current.add(id);
          await Promise.all([
            ...gone.map((id) => relay(id, null)),
            ...[...changed].map(([id, after]) => relay(id, after)),
          ]);
        }
        flight.current.busy = false;
      })();
    },
    [engine, relay],
  );
  // A window closed without OK or Cancel leaves no preview.
  useEffect(
    () => () => {
      void clear();
    },
    [clear],
  );
  // One object for the dialog's life: the dry-run effect below depends on it and must not re-run on every render.
  return useMemo(() => ({ ask, clear }), [ask, clear]);
}

export function TintDialog({
  target,
  submit,
  close,
}: {
  target: TintTarget;
  /** The window's typed submit (a dialog renders outside the window's actions): the refusal, or null. */
  submit: (command: string, params: Record<string, unknown>) => Promise<string | null>;
  close: () => void;
}) {
  const { engine } = useShell();
  const [offsets, setOffsets] = useState<Offsets>(OFFSETS);
  const [blendColour, setBlendColour] = useState<Rgba>({ r: 0, g: 0, b: 0, a: 255 });
  const [blending, setBlending] = useState(50);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const preview = usePreview(engine, target.styleId);
  const call = tintCall(target, offsets, { colour: blendColour, blending });
  const callKey = JSON.stringify(call);
  const latest = useRef(call);
  // OK is out: the commit's own change event must not ask a dry run on the committed values (it would show the
  // tint applied twice until the preview is cleared).
  const submitting = useRef(false);
  useEffect(() => {
    latest.current = call;
  });

  // Every change asks for its dry run.
  useEffect(() => {
    preview.ask(latest.current);
  }, [callKey, preview]);
  // A change to the target palette by anyone re-runs the dry run on its new values (condition 3).
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        const p = (e.payload ?? {}) as Record<string, unknown>;
        const touched =
          (e.name === 'colour.swatch.changed' ||
            e.name === 'colour.style.changed' ||
            e.name === 'colour.palette.changed') &&
          p['paletteId'] === target.paletteId;
        if (touched && !submitting.current) preview.ask(latest.current);
      })
      .then((u) => {
        if (stopped) u();
        else off = u;
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, preview, target.paletteId]);

  const title = target.mode === 'offset' ? 'Tint Offset' : 'Tint Blend';
  const id = target.mode === 'offset' ? 'colour.tintOffset' : 'colour.tintBlend';
  const set = (k: Exclude<keyof Offsets, 'mode'>) => (v: number) => {
    setOffsets((o) => ({ ...o, [k]: v }));
  };
  return (
    <Dialog
      id={id}
      title={title}
      busy={pending}
      onCancel={() => {
        void preview.clear().then(close);
      }}
      onSubmit={() => {
        setPending(true);
        submitting.current = true;
        const c = latest.current;
        void submit(c.command, c.params).then(async (r) => {
          setPending(false);
          if (r !== null) {
            submitting.current = false;
            setRefusal(r);
            return;
          }
          await preview.clear();
          close();
        });
      }}
      submitLabel="OK"
      command={call.command}
    >
      {target.mode === 'offset' ? (
        <>
          <fieldset className="tint-mode">
            <legend>Mode</legend>
            {(['rgb', 'hsb'] as const).map((m) => (
              <label key={m}>
                <input
                  type="radio"
                  name="colour.tintOffset.mode"
                  data-tt-role="radioButton"
                  data-tt-id={`colour.tintOffset.mode.${m}`}
                  data-tt-gui-only="typing"
                  checked={offsets.mode === m}
                  onChange={() => {
                    setOffsets((o) => ({ ...o, mode: m }));
                  }}
                />{' '}
                {m.toUpperCase()}
              </label>
            ))}
          </fieldset>
          {(offsets.mode === 'rgb'
            ? ([
                ['red', 'Red'],
                ['green', 'Green'],
                ['blue', 'Blue'],
              ] as const)
            : ([
                ['hue', 'Hue'],
                ['saturation', 'Saturation'],
                ['brightness', 'Brightness'],
              ] as const)
          ).map(([k, label]) => (
            <SliderField
              key={k}
              id={`colour.tintOffset.${k}`}
              label={label}
              value={offsets[k]}
              range={OFFSET_RANGES[k]}
              onChange={set(k)}
            />
          ))}
          <SliderField
            id="colour.tintOffset.alpha"
            label="Alpha"
            value={offsets.alpha}
            range={OFFSET_RANGES.alpha}
            onChange={set('alpha')}
          />
          <SliderField
            id="colour.tintOffset.blending"
            label="Blending %"
            value={offsets.blending}
            range={OFFSET_RANGES.blending}
            onChange={set('blending')}
          />
        </>
      ) : (
        <>
          <div className="colour-editor-chips">
            <ColourChip id="colour.tintBlend.chip" name="Blend" colour={blendColour} />
          </div>
          <ColourPickers
            idPrefix="colour.tintBlend.colour"
            colour={blendColour}
            disabled={false}
            onChange={setBlendColour}
          />
          <SliderField
            id="colour.tintBlend.blending"
            label="Blending %"
            value={blending}
            range={[0, 100]}
            onChange={setBlending}
          />
        </>
      )}
      <FieldRefusal id={`${id}.refusal`} text={refusal} />
    </Dialog>
  );
}

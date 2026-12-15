// The colour flows' dialogs (M7 design note 3 §3.4): the busy line of an atomic import or export (ruling G-11), Export
// Palette's chooser, Replace Uses' colour and the missing colours.
import { useEffect, useRef, useState } from 'react';

import type { Envelope } from '../ipc';
import { Dialog } from '../shell/dialogs';
import { FieldRefusal } from '../shell/FieldRefusal';
import type { PaletteRef, Swatch } from './colourModel';
import type { ColourFlowContext, Missing } from './colourFlows';

/** A modal busy line for a call that runs as one atomic action (ruling G-11): no Cancel, and nothing dismisses it until
 *  the answer arrives. */
export function BusyLine({
  id,
  title,
  line,
  work,
  close,
}: {
  id: string;
  title: string;
  line: string;
  work: () => Promise<Envelope>;
  close: (env: Envelope | null) => void;
}) {
  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    void work().then(close, () => {
      close(null);
    });
  }, [work, close]);
  return (
    <Dialog id={id} title={title} busy onCancel={() => undefined}>
      <p className="busy-line" role="status" aria-live="polite" data-tt-role="text" data-tt-id={`${id}.busy`}>
        <span className="busy-indicator" aria-hidden="true" /> {line}
      </p>
    </Dialog>
  );
}

/** Export Palette's chooser (03 §3.7): every visible palette with a check box, the current one checked, Select all and
 *  Clear all; OK is disabled while none is checked. */
export function ExportChooser({
  palettes,
  initial,
  close,
}: {
  palettes: readonly PaletteRef[];
  initial: readonly string[];
  close: (ids: string[] | null) => void;
}) {
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set(initial));
  return (
    <Dialog
      id="colour.export"
      title="Export Palette"
      onCancel={() => {
        close(null);
      }}
      onSubmit={() => {
        close(palettes.filter((p) => chosen.has(p.id)).map((p) => p.id));
      }}
      submitLabel="Export…"
      submitDisabled={chosen.size === 0}
      command="colour.palette.export"
    >
      <ul className="export-palettes">
        {palettes.map((p) => (
          <li key={p.id}>
            <label>
              <input
                type="checkbox"
                checked={chosen.has(p.id)}
                data-tt-role="checkbox"
                data-tt-id={`colour.export.${p.id}`}
                data-tt-gui-only="typing"
                onChange={() => {
                  const next = new Set(chosen);
                  if (next.has(p.id)) next.delete(p.id);
                  else next.add(p.id);
                  setChosen(next);
                }}
              />{' '}
              {p.name}
            </label>
          </li>
        ))}
      </ul>
      <div className="buttons-inline">
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="colour.export.all"
          data-tt-gui-only="typing"
          onClick={() => {
            setChosen(new Set(palettes.map((p) => p.id)));
          }}
        >
          Select All
        </button>
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="colour.export.none"
          data-tt-gui-only="typing"
          onClick={() => {
            setChosen(new Set());
          }}
        >
          Clear All
        </button>
      </div>
    </Dialog>
  );
}

/** Replace Uses of This Colour With… (03 §16.3 `colour.recolour.apply`): the replacement chosen from the palette. */
export function ReplaceDialog({
  swatches,
  from,
  cx,
  close,
}: {
  swatches: readonly Swatch[];
  from: string;
  cx: ColourFlowContext;
  close: (env: Envelope | null) => void;
}) {
  const others = swatches.filter((s) => s.colourId !== from);
  const [to, setTo] = useState(others[0]?.colourId ?? '');
  const [refusal, setRefusal] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const fromName = swatches.find((s) => s.colourId === from)?.name ?? from;
  return (
    <Dialog
      id="colour.replace"
      title="Replace Uses of a Colour"
      busy={pending}
      onCancel={() => {
        close(null);
      }}
      onSubmit={() => {
        setPending(true);
        void cx.sendTyped('colour.recolour.apply', { fromColourId: from, toColourId: to }).then((a) => {
          setPending(false);
          if (a.refusal === null) close(a.env);
          else setRefusal(a.refusal);
        });
      }}
      submitLabel="Replace"
      submitDisabled={to === ''}
      command="colour.recolour.apply"
    >
      <label>
        Replace every use of {fromName} with{' '}
        <select
          value={to}
          data-tt-role="list"
          data-tt-id="colour.replace.to"
          data-tt-gui-only="typing"
          onChange={(e) => {
            setTo(e.target.value);
          }}
        >
          {others.map((s) => (
            <option key={s.colourId} value={s.colourId}>
              {s.name}
            </option>
          ))}
        </select>
      </label>
      <FieldRefusal id="colour.replace.refusal" text={refusal} />
    </Dialog>
  );
}

/** The missing colours of the project (03 §9.3; `colour.missing.list`), with Recover Colours (`colour.recovery.run`).
 *  Recovery recreates every missing colour: from its recovery copy, or as the placeholder "Deleted colour" when it
 *  has none (03 §11.2), so Recover Colours is available whenever a colour is missing. */
export function MissingDialog({
  missing,
  cx,
  close,
}: {
  missing: readonly Missing[];
  cx: ColourFlowContext;
  close: (env: Envelope | null) => void;
}) {
  return (
    <Dialog
      id="colour.missing"
      title="Missing Colours"
      onCancel={() => {
        close(null);
      }}
      onSubmit={() => {
        void cx.run('colour.recovery.run', { all: true }).then(close);
      }}
      submitLabel="Recover Colours"
      submitDisabled={missing.length === 0}
      command="colour.recovery.run"
    >
      {missing.length === 0 ? (
        <p data-tt-role="text" data-tt-id="colour.missing.none">
          No drawing uses a missing colour.
        </p>
      ) : (
        <ul data-tt-role="list" data-tt-id="colour.missing.list">
          {missing.map((m) => (
            <li key={m.colourId}>
              {m.colourId}: {m.drawingIds.length} drawing{m.drawingIds.length === 1 ? '' : 's'}
              {m.recoverable
                ? `, recoverable${m.recordedPaletteName ? ` (from ${m.recordedPaletteName})` : ''}`
                : ', no recovery copy (recreated as a placeholder)'}
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}

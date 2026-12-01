// The cell dialogs' views (04 §13.6, §13.10): Insert Cells and Columnate, opened by `openCellDialog` (cellDialogs.tsx).
// OK sends the command while the dialog is open (ruling E-82 item 5): taken, it closes; refused, it stays open with
// every value entered and says why.
import { useEffect, useRef, useState } from 'react';

import { Dialog } from '../shell/dialogs';
import { FieldRefusal } from '../shell/FieldRefusal';
import { NumericField } from '../shell/NumericField';
import { useTypedSubmit } from '../shell/typedSubmit';
import { columnateTotal, drawingsBetween, loopsForTotal, type LoopMode } from './columnate';

/** The Insert Cells dialog (13.6): number, named cells, in all elements (named unavailable), before or after. */
export interface InsertCellsValues {
  readonly count: number;
  readonly named: boolean;
  readonly all: boolean;
  readonly before: boolean;
}

export function InsertCellsDialog(props: {
  /** Sends the values (null: taken; else the refusal, and the dialog stays open). */
  submit: (v: InsertCellsValues) => Promise<string | null>;
  onDone: (v: InsertCellsValues | null) => void;
}) {
  const [count, setCount] = useState(1);
  const [named, setNamed] = useState(false);
  const [all, setAll] = useState(false);
  const [before, setBefore] = useState(false);
  const input = useRef<HTMLInputElement | null>(null);
  const typed = useTypedSubmit(input);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  const done = () => {
    const v = { count, named: named && !all, all, before };
    typed.submit(
      () => props.submit(v),
      () => {
        props.onDone(v);
      },
    );
  };
  return (
    <Dialog
      id="cellInsert"
      title="Insert Cells"
      onCancel={() => {
        props.onDone(null);
      }}
      onSubmit={done}
      submitLabel="OK"
      command="cell.range.add"
    >
      <label>
        Number{' '}
        <NumericField
          id="cellInsert.count"
          label="Number"
          role="field"
          guiOnly="typing"
          value={count}
          range={{ min: 1, max: 9999, integer: true }}
          inputRef={input}
          onSubmit={done}
          onCommit={(v) => {
            setCount(v);
            typed.clear();
          }}
        />
      </label>
      <label>
        <input
          type="checkbox"
          checked={named && !all}
          disabled={all}
          data-tt-role="checkbox"
          data-tt-id="cellInsert.named"
          data-tt-gui-only="typing"
          onChange={(e) => {
            setNamed(e.target.checked);
          }}
        />{' '}
        Named cells
      </label>
      <label>
        <input
          type="checkbox"
          checked={all}
          data-tt-role="checkbox"
          data-tt-id="cellInsert.all"
          data-tt-gui-only="typing"
          onChange={(e) => {
            setAll(e.target.checked);
          }}
        />{' '}
        In all elements
      </label>
      <fieldset>
        <legend>Position</legend>
        {(
          [
            [true, 'before', 'Before the selected cell'],
            [false, 'after', 'After the selected cell'],
          ] as const
        ).map(([b, key, label]) => (
          <label key={key}>
            <input
              type="radio"
              name="cellInsert.position"
              checked={before === b}
              data-tt-role="checkbox"
              data-tt-id={`cellInsert.${key}`}
              data-tt-gui-only="typing"
              onChange={() => {
                setBefore(b);
              }}
            />{' '}
            {label}
          </label>
        ))}
      </fieldset>
      <FieldRefusal id="cellInsert" text={typed.refusal} />
    </Dialog>
  );
}

export interface ColumnateValues {
  readonly firstDrawing: string;
  readonly lastDrawing: string;
  readonly exposeEach: number;
  readonly exposeLast: number;
  readonly loopMode: LoopMode;
  readonly loops: number;
  /** A typed total (the last loop truncated to it), else none. */
  readonly totalFrames: number | null;
  readonly placement: 'overwrite' | 'insert';
}

/** The Columnate dialog (13.10): the drawings from the bank, the exposures, the loop mode and loops, the total frames
 *  shown live (editing it recomputes the loops), the placement. */
export function ColumnateDialog(props: {
  readonly bank: readonly string[];
  readonly first: string;
  readonly last: string;
  readonly each: number;
  /** Sends the values (null: taken; else the refusal, and the dialog stays open). */
  readonly submit: (v: ColumnateValues) => Promise<string | null>;
  readonly onDone: (v: ColumnateValues | null) => void;
}) {
  const focus = useRef<HTMLElement | null>(null);
  const typed = useTypedSubmit(focus);
  const [first, setFirst] = useState(props.first);
  const [last, setLast] = useState(props.last);
  const [each, setEach] = useState(props.each);
  const [lastFor, setLastFor] = useState<number | null>(null);
  const [mode, setMode] = useState<LoopMode>('none');
  const [loops, setLoops] = useState(1);
  const [typedTotal, setTypedTotal] = useState<number | null>(null);
  const [placement, setPlacement] = useState<'overwrite' | 'insert'>('overwrite');
  const n = drawingsBetween(props.bank, first, last).length;
  const l = lastFor ?? each;
  const total = typedTotal ?? columnateTotal({ n, each, last: l, mode, loops });
  const done = () => {
    const v: ColumnateValues = {
      firstDrawing: first,
      lastDrawing: last,
      exposeEach: each,
      exposeLast: l,
      loopMode: mode,
      loops: mode === 'none' ? 1 : loops,
      totalFrames: mode === 'none' ? null : typedTotal,
      placement,
    };
    typed.submit(
      () => props.submit(v),
      () => {
        props.onDone(v);
      },
    );
  };
  const picker = (id: 'first' | 'last', label: string, value: string, set: (v: string) => void) => (
    <label>
      {label}{' '}
      <select
        value={value}
        aria-label={label}
        {...(id === 'first'
          ? {
              ref: (el: HTMLSelectElement | null) => {
                focus.current = el;
              },
            }
          : {})}
        data-tt-role="field"
        data-tt-id={`cellColumnate.${id}`}
        data-tt-gui-only="typing"
        onChange={(e) => {
          set(e.target.value);
          setTypedTotal(null);
          typed.clear();
        }}
      >
        {props.bank.map((name) => (
          <option
            key={name}
            value={name}
            data-tt-id={`cellColumnate.${id}.${name}`}
            data-tt-gui-only="typing"
          >
            {name}
          </option>
        ))}
      </select>
    </label>
  );
  const number = (
    id: string,
    label: string,
    value: number,
    max: number,
    set: (v: number) => void,
    disabled = false,
  ) => (
    <label>
      {label}{' '}
      <NumericField
        id={`cellColumnate.${id}`}
        label={label}
        role="field"
        guiOnly="typing"
        value={value}
        range={{ min: 1, max, integer: true }}
        {...(disabled ? { disabled: true } : {})}
        onSubmit={done}
        onCommit={(v) => {
          set(v);
          typed.clear();
        }}
      />
    </label>
  );
  return (
    <Dialog
      id="cellColumnate"
      title="Columnate"
      wide
      onCancel={() => {
        props.onDone(null);
      }}
      onSubmit={done}
      submitLabel="OK"
      submitDisabled={n === 0}
      command="cell.columnate.apply"
    >
      {picker('first', 'First drawing', first, setFirst)}
      {picker('last', 'Last drawing', last, setLast)}
      {number('each', 'Expose each drawing for', each, 9999, (v) => {
        setEach(v);
        setTypedTotal(null);
      })}
      {number('lastFor', 'Expose last drawing for', l, 9999, (v) => {
        setLastFor(v);
        setTypedTotal(null);
      })}
      <label>
        Loop mode{' '}
        <select
          value={mode}
          aria-label="Loop mode"
          data-tt-role="field"
          data-tt-id="cellColumnate.mode"
          data-tt-gui-only="typing"
          onChange={(e) => {
            setMode(e.target.value as LoopMode);
            setTypedTotal(null);
          }}
        >
          <option value="none" data-tt-id="cellColumnate.mode.none" data-tt-gui-only="typing">
            None
          </option>
          <option value="continuous" data-tt-id="cellColumnate.mode.continuous" data-tt-gui-only="typing">
            Continuous
          </option>
          <option
            value="forwardBackward"
            data-tt-id="cellColumnate.mode.forwardBackward"
            data-tt-gui-only="typing"
          >
            Forward-backward
          </option>
        </select>
      </label>
      {number(
        'loops',
        'Loops',
        mode === 'none' ? 1 : loops,
        999,
        (v) => {
          setLoops(v);
          setTypedTotal(null);
        },
        mode === 'none',
      )}
      {number(
        'total',
        'Total frames',
        Math.max(1, total),
        99_999,
        (v) => {
          setLoops(loopsForTotal({ n, each, last: l, mode }, v));
          setTypedTotal(mode === 'none' ? null : v);
        },
        mode === 'none',
      )}
      <p data-tt-role="text" data-tt-id="cellColumnate.totalShown" data-tt-value={String(total)}>
        {`The cycle writes ${String(total)} frames.`}
      </p>
      <fieldset>
        <legend>Placement</legend>
        {(
          [
            ['overwrite', 'Overwrite'],
            ['insert', 'Insert'],
          ] as const
        ).map(([key, label]) => (
          <label key={key}>
            <input
              type="radio"
              name="cellColumnate.placement"
              checked={placement === key}
              data-tt-role="checkbox"
              data-tt-id={`cellColumnate.${key}`}
              data-tt-gui-only="typing"
              onChange={() => {
                setPlacement(key);
              }}
            />{' '}
            {label}
          </label>
        ))}
      </fieldset>
      <FieldRefusal id="cellColumnate" text={typed.refusal} />
    </Dialog>
  );
}

// The Cells panel (04 §6.2; M5 C5.2b; ruling E-58), in the Properties panel and as its own Cells window: which drawing
// the selected cells expose. The element and frame label, the preview (the window's thumbnail read, E-56) with its
// toggle, the drawing name (Enter: `cell.label.set {drawing}`; an unknown name answers `cell.drawingNotFound` and the
// field keeps the text, E-53) and the drawing slider over the bank in bank order: during a drag the name field and the
// preview follow each step, and the release sends one `cell.label.set` (one undo step); Escape cancels. The slider's
// drag fixes the cells and the bank's order at the press; at the release the bank is read again, and a drag whose cells
// or bank order changed meanwhile is refused (ruling E-82 item 4, `../xsheet/windowDrag.ts`). The views follow
// at the release: the kernel's scene is what they draw, and no path draws a substituted drawing without a commit (the
// design note's §8, SI-223). Disabled when the cells are not of a drawing, image, media or annotation element; read
// again when the selection, the current frame, the cells or the bank change.
import { useCallback, useEffect, useRef, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import { useMessages } from '../shell/messagesApi';
import { useShell, useStoreValue } from '../state/context';
import { useRenderProbe } from '../state/renderProbe';
import { frameOnlyNotice, projectOpen } from '../state/selectors';
import { useReadGate, useReadQueue } from '../state/readGate';
import { parseSheet } from '../xsheet/model';
import { changedMeanwhile, sameOrder } from '../xsheet/windowDrag';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});

const CELL_BASED = new Set(['drawing', 'image', 'media', 'annotation']);
const PREVIEW_SIZE = 96;
const REREAD = new Set([
  'cell.selection.changed',
  'app.state.changed',
  'timeline.currentFrame.changed',
  'cell.exposures.changed',
  'element.drawing.changed',
  'element.state.changed',
  'doc.changed',
  'project.opened',
  'project.closed',
]);
const PROJECT = new Set(['project.opened', 'project.closed']);

interface Subject {
  readonly elementIds: readonly string[];
  readonly from: number;
  readonly to: number;
  readonly name: string;
  readonly type: string;
  /** The drawing the first cell exposes, when it exposes one. */
  readonly drawing: { readonly id: string; readonly name: string } | null;
  /** The bank in bank order. */
  readonly bank: readonly { readonly id: string; readonly name: string }[];
}

export function CellsPage({ idPrefix = 'cells' }: { readonly idPrefix?: string }) {
  const { engine } = useShell();
  const actions = useActions();
  const messages = useMessages();
  useRenderProbe('CellsPage');
  const open = useStoreValue(projectOpen);
  const [subject, setSubject] = useState<Subject | null>(null);
  const [text, setText] = useState<{ value: string; refusal?: string } | null>(null);
  /** The slider's index during a drag (`null`: not dragging). */
  const [dragAt, setDragAt] = useState<number | null>(null);
  const [preview, setPreview] = useState(true);
  const [png, setPng] = useState<string | null>(null);
  const gate = useReadGate();
  // One read of the cell in flight at a time (ruling F-82 item 3): the current frame changes every played frame.
  const queue = useReadQueue();
  const thumbGate = useReadGate();
  const sending = useRef(false);
  /** The slider's press: the cells and the bank's order then (E-82 item 4). */
  /** The slider's drag: the cells and the bank's order at the press, and the slider's place while it is dragged. The
   *  release reads the place from the slider itself (M5 C5.2b round 3, the OS-form run). */
  const slid = useRef<{ cells: string; bank: readonly string[]; at: number } | null>(null);
  const cellsKey = (x: Subject) => `${x.elementIds.join(',')}:${String(x.from)}-${String(x.to)}`;

  const read = useCallback((): Promise<void> => {
    if (!open) return Promise.resolve();
    const live = gate();
    return (async () => {
      const sel = await engine.run('cell.selection.get', {}).done;
      if (!live() || sel.status !== 'ok') return;
      const r = obj(sel.result);
      const ids = Array.isArray(r['elementIds'])
        ? r['elementIds'].filter((x): x is string => typeof x === 'string')
        : [];
      const current = typeof r['currentElementId'] === 'string' ? r['currentElementId'] : null;
      const frame = typeof r['currentFrame'] === 'number' ? r['currentFrame'] : 1;
      // The selected cells, else the current cell.
      const elementIds = ids.length > 0 ? ids : current ? [current] : [];
      const from = ids.length > 0 && typeof r['from'] === 'number' ? r['from'] : frame;
      const to = ids.length > 0 && typeof r['to'] === 'number' ? r['to'] : from;
      const first = elementIds[0];
      if (!first) {
        setSubject(null);
        return;
      }
      const [el, sheet, bank] = await Promise.all([
        engine.run('element.get', { elementId: first }).done,
        engine.run('xsheet.exposures.get', { elementIds: [first], from, to: from }).done,
        engine.run('element.drawing.list', { elementId: first }).done,
      ]);
      if (!live()) return;
      const e = obj(el.result);
      const col = (sheet.status === 'ok' ? parseSheet(sheet.result) : null)?.columns[0];
      const run = col?.runs.find((x) => from >= x.from && from <= x.to);
      const drawings = obj(bank.result)['drawings'];
      setSubject({
        elementIds,
        from,
        to,
        name: typeof e['name'] === 'string' ? e['name'] : first,
        type: typeof e['elementType'] === 'string' ? e['elementType'] : '',
        drawing: run ? { id: run.drawingId, name: run.drawing } : null,
        bank: Array.isArray(drawings)
          ? drawings
              .map(obj)
              .flatMap((d) =>
                typeof d['id'] === 'string' && typeof d['name'] === 'string'
                  ? [{ id: d['id'], name: d['name'] }]
                  : [],
              )
          : [],
      });
    })().catch(() => undefined);
  }, [engine, gate, open]);

  const reader = useRef(read);
  useEffect(() => {
    reader.current = read;
  });
  useEffect(() => {
    queue(read);
  }, [queue, read]);

  // The drawing shown: the slider's during a drag, else the cell's.
  const shown = dragAt !== null && subject ? (subject.bank[dragAt] ?? null) : (subject?.drawing ?? null);
  const shownId = shown?.id ?? null;

  const readThumb = useCallback(() => {
    if (!preview || shownId === null) return;
    const live = thumbGate();
    void engine
      .thumbnailsRead([{ drawingId: shownId, size: PREVIEW_SIZE }])
      .then((t) => {
        if (!live()) return;
        const got = t.ready.find((x) => x.drawingId === shownId);
        setPng(got ? got.png : null);
      })
      .catch(() => undefined);
  }, [engine, thumbGate, preview, shownId]);
  const thumbReader = useRef(readThumb);
  useEffect(() => {
    thumbReader.current = readThumb;
  });
  useEffect(() => {
    let off: (() => void) | null = null;
    let stopped = false;
    void engine
      .onEvent((e) => {
        // A playback frame's notice is not read for (E-84 item 3): the frame comes with `timeline.currentFrame.changed`.
        if (REREAD.has(e.name) && !frameOnlyNotice(e.name, e.payload)) queue(() => reader.current());
        // The same drawing may hold another picture: after a change, and in another project, whose ids can be the ones of
        // the project before it (ruling G-47 item 1). That project's picture is not shown meanwhile.
        if (PROJECT.has(e.name)) setPng(null);
        if (e.name === 'shell.thumbnailsReady' || e.name === 'doc.changed' || PROJECT.has(e.name))
          thumbReader.current();
      })
      .then((u) => {
        if (stopped) u();
        else off = u;
      });
    return () => {
      stopped = true;
      off?.();
    };
  }, [engine, queue]);
  useEffect(() => {
    readThumb();
  }, [readThumb]);

  const usable = subject !== null && CELL_BASED.has(subject.type);
  const id = (part: string) => `${idPrefix}.${part}`;

  /** Sends a drawing name for the cells (E-53: the kernel decides; a refusal keeps the text with its line). */
  const substitute = (name: string) => {
    if (!subject || sending.current) return;
    sending.current = true;
    void actions
      .submitTyped('cell.label.set', {
        elementIds: [...subject.elementIds],
        from: subject.from,
        to: subject.to,
        drawing: name,
      })
      .then((refused) => {
        sending.current = false;
        setText(refused === null ? null : { value: name, refusal: refused });
      });
  };

  if (!open || !subject) {
    return (
      <p className="panel-empty" data-tt-role="text" data-tt-id={id('none')}>
        No cell is selected.
      </p>
    );
  }
  const index = shown ? subject.bank.findIndex((d) => d.id === shown.id) : -1;
  const frames =
    subject.from === subject.to
      ? `Frame ${String(subject.from)}`
      : `Frames ${String(subject.from)}–${String(subject.to)}`;
  const field = text?.value ?? shown?.name ?? '';
  return (
    <div className="cells-page" data-tt-role="group" data-tt-id={id('panel')} data-tt-label="Cells">
      <p data-tt-role="text" data-tt-id={id('element')} data-tt-value={subject.name}>
        {subject.name}
      </p>
      <p data-tt-role="text" data-tt-id={id('frames')} data-tt-value={frames}>
        {frames}
      </p>
      {!usable ? (
        <p data-tt-role="text" data-tt-id={id('notCells')}>
          The selection is not a cell of a drawing, image, media or annotation element.
        </p>
      ) : null}
      <label className="field check-field">
        <input
          type="checkbox"
          checked={preview}
          data-tt-role="checkbox"
          data-tt-id={id('showPreview')}
          data-tt-gui-only="disclose"
          onChange={() => {
            setPreview((p) => !p);
          }}
        />{' '}
        Show preview
      </label>
      {preview && png !== null ? (
        <img
          alt={shown ? `Drawing ${shown.name}` : 'Drawing'}
          src={`data:image/png;base64,${png}`}
          width={PREVIEW_SIZE}
          height={PREVIEW_SIZE}
          data-tt-role="image"
          data-tt-id={id('preview')}
          data-tt-value={shown?.name ?? ''}
        />
      ) : null}
      <label className="field">
        <span className="field-label">Drawing</span>{' '}
        <input
          value={field}
          disabled={!usable}
          aria-label="Drawing name"
          {...(text?.refusal !== undefined
            ? { 'aria-invalid': true, title: text.refusal, 'data-tt-problem': text.refusal }
            : {})}
          data-tt-role="textField"
          data-tt-id={id('drawing')}
          data-tt-command="cell.label.set"
          data-tt-params={JSON.stringify({
            elementIds: subject.elementIds,
            from: subject.from,
            to: subject.to,
          })}
          style={{ userSelect: 'text' }}
          onChange={(e) => {
            setText({ value: e.currentTarget.value });
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              const v = e.currentTarget.value;
              if (v === (subject.drawing?.name ?? '')) setText(null);
              else substitute(v);
            }
            if (e.key === 'Escape') setText(null);
          }}
          onBlur={() => {
            if (text?.refusal === undefined) setText(null);
          }}
        />
      </label>
      <input
        type="range"
        min={0}
        max={Math.max(0, subject.bank.length - 1)}
        step={1}
        value={Math.max(0, index)}
        disabled={!usable || subject.bank.length < 2}
        aria-label="Drawing slider"
        data-tt-role="slider"
        data-tt-id={id('slider')}
        data-tt-command="cell.label.set"
        data-tt-params={JSON.stringify({
          elementIds: subject.elementIds,
          from: subject.from,
          to: subject.to,
        })}
        onPointerDown={() => {
          slid.current = {
            cells: cellsKey(subject),
            bank: subject.bank.map((d) => d.id),
            at: Math.max(0, index),
          };
          setDragAt(Math.max(0, index));
        }}
        onChange={(e) => {
          const at = Number(e.currentTarget.value);
          const pressed = slid.current;
          if (pressed) {
            pressed.at = at;
            setDragAt(at);
            return;
          }
          // The keyboard: each step is its own substitution.
          const d = subject.bank[at];
          if (d && d.id !== subject.drawing?.id) substitute(d.name);
        }}
        onPointerUp={(e) => {
          const pressed = slid.current;
          slid.current = null;
          setDragAt(null);
          // The drawing at the slider's place, read from the slider itself (React's change event can be skipped for a
          // range input whose value it set back meanwhile: the OS-form run, round 3), in the bank as it was at the press.
          const at = Number(e.currentTarget.value);
          const id = pressed ? pressed.bank[Number.isInteger(at) ? at : pressed.at] : undefined;
          // One substitution at the release, none when it ends where it began (E-58).
          if (!pressed || id === undefined || id === subject.drawing?.id) return;
          const first = subject.elementIds[0];
          if (first === undefined) return;
          // The cells and the bank as the kernel has them now: changed since the press, nothing is sent.
          void engine
            .run('element.drawing.list', { elementId: first })
            .done.then((env) => {
              const list = env.status === 'ok' ? obj(env.result)['drawings'] : null;
              const now = Array.isArray(list)
                ? list
                    .map(obj)
                    .flatMap((d) => (typeof d['id'] === 'string' ? [{ id: d['id'], name: d['name'] }] : []))
                : null;
              const name = now?.find((d) => d.id === id)?.name;
              if (
                !now ||
                !sameOrder(
                  now.map((d) => d.id),
                  pressed.bank,
                ) ||
                cellsKey(subject) !== pressed.cells ||
                typeof name !== 'string'
              ) {
                changedMeanwhile(messages, 'cell.label.set');
                return;
              }
              substitute(name);
            })
            .catch(() => undefined);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape' && slid.current) {
            e.preventDefault();
            slid.current = null;
            setDragAt(null);
          }
        }}
        onLostPointerCapture={() => {
          // The capture lost during the drag with the cells or the bank changed under it (ruling E-86 item 1): the
          // refusal is said here too.
          const pressed = slid.current;
          slid.current = null;
          setDragAt(null);
          if (
            pressed &&
            (cellsKey(subject) !== pressed.cells ||
              !sameOrder(
                subject.bank.map((d) => d.id),
                pressed.bank,
              ))
          )
            changedMeanwhile(messages, 'cell.label.set');
        }}
      />
    </div>
  );
}

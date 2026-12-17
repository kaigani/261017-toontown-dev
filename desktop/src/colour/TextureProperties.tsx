// Texture properties (M7 design note 3 §4.5; 03 §6.6): what the colour editor's window shows when its swatch is a
// texture (Edit Colour or a double-click on a texture swatch opens the editor, as for any swatch). Name; Width and
// Height, read-only; Tile; Deformable by bones; the current style's thumbnail; Replace image (a file choice). The
// fields are a draft: OK sends one `colour.swatch.set` with every changed field (the kernel's step "Edit Texture"),
// then closes; a refusal stays on the form with its message. Cancel closes and sends nothing. Closing the window any other
// way, or selecting another swatch, commits the form as it does a colour's edit (03 §6.2, §6.3): the editor's commit asks
// this page's (`formCommitRef`). A change elsewhere of a field the draft touches drops the whole draft with the editor's
// line; a change of another field is shown and the draft kept (design note 3 §4.2 condition 3; ruling G-34 item 2). The
// swatch is read once more before a commit, so a change whose event is still on its way is not written over.
// No live preview: 03 asks for none, and Tile applies only to zones painted afterwards.
import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';

import type { ColourEditorTarget } from '../ipc';
import { useActions } from '../shell/actionsApi';
import { FieldRefusal } from '../shell/FieldRefusal';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { chooseImage } from './colourFlows';
import { DROPPED_LINE, type FormCommit } from './useColourEditor';

interface Facts {
  name: string;
  deformable: boolean;
  tile: boolean;
  /** The current style's image, by its content: another image is another name. */
  image: string | null;
  width: number | null;
  height: number | null;
  thumbnail: string | null;
}

/** The texture's facts in the target style, from `colour.swatch.get`'s answer, or null. */
function factsOf(v: unknown, styleId: string): Facts | null {
  if (typeof v !== 'object' || v === null) return null;
  const r = v as Record<string, unknown>;
  const sw = r['swatch'] as Record<string, unknown> | undefined;
  if (typeof sw?.['name'] !== 'string' || sw['kind'] !== 'texture') return null;
  const values = sw['values'] as Record<string, unknown> | undefined;
  const value = values?.[styleId] as Record<string, unknown> | undefined;
  const num = (x: unknown) => (typeof x === 'number' && Number.isFinite(x) ? x : null);
  return {
    name: sw['name'],
    deformable: sw['deformable'] === true,
    tile: value?.['tile'] !== false,
    image: typeof value?.['image'] === 'string' ? value['image'] : null,
    width: num(r['width']),
    height: num(r['height']),
    thumbnail: typeof r['thumbnail'] === 'string' ? r['thumbnail'] : null,
  };
}

/** The fields the person changed, not yet sent; `image` is the path of the file chosen. */
interface Draft {
  readonly name?: string;
  readonly deformable?: boolean;
  readonly tile?: boolean;
  readonly image?: string;
}
const FIELDS = ['name', 'deformable', 'tile', 'image'] as const;
const NO_DRAFT: Draft = {};

/** What the draft changes of the texture: a field put back to the swatch's own value is not sent. */
function changesOf(draft: Draft, facts: Facts | null): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const f of FIELDS)
    if (draft[f] !== undefined && (f === 'image' || (facts !== null && draft[f] !== facts[f])))
      out[f] = draft[f];
  return out;
}

const fileName = (path: string) => path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1);

export function TextureProperties({
  target,
  version,
  formCommitRef,
}: {
  target: ColourEditorTarget;
  version: unknown;
  formCommitRef: RefObject<FormCommit | null>;
}) {
  const { engine } = useShell();
  const actions = useActions();
  const gate = useReadGate();
  const [facts, setFactsShown] = useState<Facts | null>(null);
  const [draft, setDraftShown] = useState<Draft>(NO_DRAFT);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [line, setLine] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // The same two as they are now, for work that waits for an answer.
  const now = useRef<{ facts: Facts | null; draft: Draft }>({ facts: null, draft: NO_DRAFT });
  const setDraft = useCallback((d: Draft) => {
    now.current.draft = d;
    setDraftShown(d);
  }, []);
  const change = (d: Draft) => {
    setDraft({ ...now.current.draft, ...d });
    setRefusal(null);
    setLine(null);
  };
  // This form's own commit is out or done: what it changed is not a change elsewhere.
  const sent = useRef(false);

  /** Reads the texture. Answers whether the draft still stands: when a field it touches was changed elsewhere, the
   *  draft is dropped with its line. A read that a newer one overtook answers what the newer one finds. */
  const newest = useRef<Promise<boolean>>(Promise.resolve(true));
  const read = useCallback((): Promise<boolean> => {
    const live = gate();
    const mine: Promise<boolean> = engine
      .run('colour.swatch.get', { colourId: target.colourId, thumbnail: true, thumbnailSize: 128 })
      .done.catch(() => null)
      .then((env) => {
        // Overtaken, or its project was left: then the draft is the old project's and is not sent.
        if (!live()) return newest.current === mine ? false : newest.current;
        const next = env?.status === 'ok' ? factsOf(env.result, target.styleId) : null;
        if (next === null) return true;
        const { facts: was, draft: d } = now.current;
        now.current.facts = next;
        setFactsShown(next);
        if (sent.current || was === null) return true;
        if (!FIELDS.some((f) => d[f] !== undefined && was[f] !== next[f])) return true;
        setDraft(NO_DRAFT);
        setRefusal(null);
        setLine(DROPPED_LINE);
        return false;
      });
    newest.current = mine;
    return mine;
  }, [engine, gate, setDraft, target.colourId, target.styleId]);

  // Read again whenever the editor's own read of the swatch changes (`version`).
  useEffect(() => {
    void read();
  }, [read, version]);

  // OK's commit while it is out, and whether the editor began to close or move on meanwhile.
  const inFlight = useRef<Promise<string | null> | null>(null);
  const leaving = useRef(false);

  /** Sends what the draft changes, if anything: the refusal's line, or null. A form the editor is leaving shows
   *  nothing: the caller tells the main window. */
  const send = async (): Promise<string | null> => {
    const changed = changesOf(now.current.draft, now.current.facts);
    if (Object.keys(changed).length === 0) return null;
    sent.current = true;
    const params = { colourId: target.colourId, styleId: target.styleId, ...changed };
    let r: string | null;
    if (leaving.current) {
      const env = await actions.run('colour.swatch.set', params, () => true, {
        editorSession: target.session,
      });
      r = env.status === 'ok' ? null : (env.error?.message ?? 'the engine gave no reason');
    } else r = await actions.submitTyped('colour.swatch.set', params, { editorSession: target.session });
    sent.current = r === null;
    return r;
  };
  /** Reads the swatch once more, then sends: why the form was not kept, or null. */
  const commit = async () => ((await read()) ? send() : DROPPED_LINE);
  const ok = async () => {
    if (inFlight.current) return;
    setBusy(true);
    inFlight.current = commit();
    const r = await inFlight.current;
    inFlight.current = null;
    // The editor closed or took another swatch while the answer was out: it tells what was refused, and there is
    // nothing here to close.
    if (leaving.current) return;
    setBusy(false);
    setRefusal(r === DROPPED_LINE ? null : r);
    if (r === null) await actions.run('colour.editor.close', { commit: false });
  };
  // What OK has sent already is waited for, not sent again.
  useEffect(() => {
    formCommitRef.current = () => {
      leaving.current = true;
      return inFlight.current ?? commit();
    };
    return () => {
      formCommitRef.current = null;
    };
  });

  const size =
    facts?.width != null && facts.height != null
      ? `${String(facts.width)} × ${String(facts.height)} pixels`
      : '—';
  return (
    <div className="colour-editor texture-properties" data-tt-role="group" data-tt-id="textureProperties">
      {/* As in the colour editor: this scrolls, the refusal and the buttons stay (ruling G-37 item 3). */}
      <div className="colour-editor-body">
        <label className="colour-editor-name">
          Name{' '}
          <input
            data-tt-role="textField"
            data-tt-id="textureProperties.name"
            data-tt-gui-only="typing"
            value={draft.name ?? facts?.name ?? ''}
            disabled={!facts}
            onChange={(e) => {
              change({ name: e.target.value });
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void ok();
            }}
          />
        </label>
        <p data-tt-role="text" data-tt-id="textureProperties.size">
          Width and height: {size}
        </p>
        <label>
          <input
            type="checkbox"
            data-tt-role="checkbox"
            data-tt-id="textureProperties.tile"
            data-tt-gui-only="typing"
            checked={draft.tile ?? facts?.tile ?? true}
            disabled={!facts}
            onChange={(e) => {
              change({ tile: e.target.checked });
            }}
          />{' '}
          Tile (zones painted afterwards repeat the image; off stretches it)
        </label>
        <label>
          <input
            type="checkbox"
            data-tt-role="checkbox"
            data-tt-id="textureProperties.deformable"
            data-tt-gui-only="typing"
            checked={draft.deformable ?? facts?.deformable ?? false}
            disabled={!facts}
            onChange={(e) => {
              change({ deformable: e.target.checked });
            }}
          />{' '}
          Deformable by bones
        </label>
        <div className="texture-properties-preview">
          <span>Image</span>
          {facts?.thumbnail ? (
            <img
              data-tt-role="image"
              data-tt-id="textureProperties.preview"
              alt="The current style's image"
              src={`data:image/png;base64,${facts.thumbnail}`}
              width={128}
              height={128}
            />
          ) : (
            <span data-tt-role="image" data-tt-id="textureProperties.preview" />
          )}
          <button
            type="button"
            data-tt-role="button"
            data-tt-id="textureProperties.replace"
            data-tt-gui-only="typing"
            disabled={!facts}
            onClick={() => {
              void chooseImage(engine, 'Replace Image').then((path) => {
                if (path) change({ image: path });
              });
            }}
          >
            Replace image…
          </button>
          {draft.image !== undefined && (
            <p data-tt-role="text" data-tt-id="textureProperties.newImage">
              New image: {fileName(draft.image)} (applied at OK)
            </p>
          )}
        </div>
      </div>
      <FieldRefusal id="textureProperties" text={refusal} />
      {line !== null && (
        <p
          className="colour-editor-line"
          role="status"
          data-tt-role="text"
          data-tt-id="textureProperties.line"
        >
          {line}
        </p>
      )}
      <div className="dialog-buttons">
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="textureProperties.cancel"
          data-tt-command="colour.editor.close"
          data-tt-params={JSON.stringify({ commit: false })}
          onClick={() => void actions.run('colour.editor.close', { commit: false })}
        >
          Cancel
        </button>
        <button
          type="button"
          className="button-default"
          data-tt-role="button"
          data-tt-id="textureProperties.ok"
          data-tt-command="colour.swatch.set"
          disabled={!facts || busy}
          onClick={() => void ok()}
        >
          OK
        </button>
      </div>
    </div>
  );
}

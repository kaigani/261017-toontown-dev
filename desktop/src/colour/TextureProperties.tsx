// Texture properties (M7 design note 3 §4.5; 03 §6.6): what the colour editor's window shows when its swatch is a
// texture (Edit Colour or a double-click on a texture swatch opens the editor, as for any swatch). Name; Width and
// Height, read-only; Tile; Deformable by bones; the current style's thumbnail; Replace image (a file choice). The
// fields are a draft: OK sends one `colour.swatch.set` with every changed field (the kernel's step "Edit Texture"),
// then closes; a refusal stays on the form with its message. Cancel closes and sends nothing. Closing the window any other
// way, or selecting another swatch, commits the form as it does a colour's edit (03 §6.2, §6.3): the editor's commit asks
// this page's (`formCommitRef`). No live preview: 03 asks for none, and Tile applies only to zones painted afterwards.
import { useEffect, useState, type RefObject } from 'react';

import type { ColourEditorTarget } from '../ipc';
import { useActions } from '../shell/actionsApi';
import { FieldRefusal } from '../shell/FieldRefusal';
import { useShell } from '../state/context';
import { useReadGate } from '../state/readGate';
import { chooseImage } from './colourFlows';

interface Facts {
  name: string;
  deformable: boolean;
  tile: boolean;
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
    width: num(r['width']),
    height: num(r['height']),
    thumbnail: typeof r['thumbnail'] === 'string' ? r['thumbnail'] : null,
  };
}

const fileName = (path: string) => path.slice(Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1);

export function TextureProperties({
  target,
  version,
  formCommitRef,
}: {
  target: ColourEditorTarget;
  version: unknown;
  formCommitRef: RefObject<(() => Promise<unknown>) | null>;
}) {
  const { engine } = useShell();
  const actions = useActions();
  const gate = useReadGate();
  const [facts, setFacts] = useState<Facts | null>(null);
  const [name, setName] = useState<string | null>(null);
  const [tile, setTile] = useState<boolean | null>(null);
  const [deformable, setDeformable] = useState<boolean | null>(null);
  const [image, setImage] = useState<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  // Read again whenever the editor's own read of the swatch changes (`version`): a change elsewhere is shown, the
  // draft kept.
  useEffect(() => {
    const live = gate();
    void engine
      .run('colour.swatch.get', { colourId: target.colourId, thumbnail: true, thumbnailSize: 128 })
      .done.then((env) => {
        if (live() && env.status === 'ok') setFacts(factsOf(env.result, target.styleId));
      })
      .catch(() => undefined);
  }, [engine, gate, target.colourId, target.styleId, version]);

  const changed: Record<string, unknown> = {};
  if (facts) {
    if (name !== null && name !== facts.name) changed['name'] = name;
    if (tile !== null && tile !== facts.tile) changed['tile'] = tile;
    if (deformable !== null && deformable !== facts.deformable) changed['deformable'] = deformable;
  }
  if (image !== null) changed['image'] = image;

  const send = () =>
    actions.submitTyped(
      'colour.swatch.set',
      { colourId: target.colourId, styleId: target.styleId, ...changed },
      target.session,
    );
  const ok = async () => {
    if (busy) return;
    if (Object.keys(changed).length > 0) {
      setBusy(true);
      const r = await send();
      setBusy(false);
      setRefusal(r);
      if (r !== null) return;
    }
    await actions.run('colour.editor.close', { commit: false });
  };
  // Sent by OK already (`busy`) or with nothing changed: nothing is left to commit.
  useEffect(() => {
    formCommitRef.current = () => (busy || Object.keys(changed).length === 0 ? Promise.resolve() : send());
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
      <label className="colour-editor-name">
        Name{' '}
        <input
          data-tt-role="textField"
          data-tt-id="textureProperties.name"
          data-tt-gui-only="typing"
          value={name ?? facts?.name ?? ''}
          disabled={!facts}
          onChange={(e) => {
            setName(e.target.value);
            setRefusal(null);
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
          checked={tile ?? facts?.tile ?? true}
          disabled={!facts}
          onChange={(e) => {
            setTile(e.target.checked);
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
          checked={deformable ?? facts?.deformable ?? false}
          disabled={!facts}
          onChange={(e) => {
            setDeformable(e.target.checked);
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
              if (path) {
                setImage(path);
                setRefusal(null);
              }
            });
          }}
        >
          Replace image…
        </button>
        {image !== null && (
          <p data-tt-role="text" data-tt-id="textureProperties.newImage">
            New image: {fileName(image)} (applied at OK)
          </p>
        )}
      </div>
      <FieldRefusal id="textureProperties" text={refusal} />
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

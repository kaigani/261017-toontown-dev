// The colour editor window's body (M7 design note 3 §4.3; 03 §6.2): Name, Kind, the colour area and its slider with the
// axis selector, the RGB and HSV fields, Alpha, the new and previous chips, Deformable, OK and Cancel. Every value
// control changes the pending value only (`useColourEditor`), staged as a form's fields are; Name, Kind and Deformable
// are their own `colour.swatch.set` calls; OK and Cancel close the editor through the kernel, whose notice commits or
// drops, so a person's close and an agent's take one path (G-5 condition 2).
import { useEffect, useState } from 'react';

import { useActions } from '../shell/actionsApi';
import { FieldRefusal } from '../shell/FieldRefusal';
import { optionRef } from '../shell/listControl';
import { css, editedColour, withColour, type EditValue, type Rgba } from './editorModel';
import { ColourPickers } from './ColourPickers';
import { GradientBar } from './GradientBar';
import { TextureProperties } from './TextureProperties';
import { chipStyle } from './swatchLayout';
import { useColourEditor } from './useColourEditor';

/** The kinds a solid or gradient converts between (03 §6.4; a texture never converts). */
const KINDS: readonly (readonly [string, string])[] = [
  ['solid', 'Solid'],
  ['linearGradient', 'Linear gradient'],
  ['radialGradient', 'Radial gradient'],
];

export function ColourEditor() {
  const ed = useColourEditor();
  const actions = useActions();
  const [stop, setStop] = useState<number | null>(null);
  const [nameDraft, setNameDraft] = useState<string | null>(null);
  const [nameRefusal, setNameRefusal] = useState<string | null>(null);

  const shown: EditValue | null = ed.pending ?? ed.base;
  const colour: Rgba | null = shown ? editedColour(shown, stop) : null;
  const disabled = !ed.target || !shown || ed.swatch?.kind === 'texture';

  // Escape is Cancel (the window's default dismissal).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && ed.target) void actions.run('colour.editor.close', { commit: false });
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, [actions, ed.target]);

  const commitName = async () => {
    const t = ed.target;
    if (nameDraft === null || !t || nameDraft === ed.swatch?.name) {
      setNameDraft(null);
      return;
    }
    const refusal = await actions.submitTyped('colour.swatch.set', { colourId: t.colourId, name: nameDraft });
    setNameRefusal(refusal);
    if (refusal === null) setNameDraft(null);
  };

  if (!ed.target) {
    return (
      <div className="colour-editor" data-tt-role="group" data-tt-id="colourEditor">
        <p className="empty" data-tt-role="text" data-tt-id="colourEditor.line">
          {ed.line ?? 'No colour is being edited.'}
        </p>
      </div>
    );
  }
  // A texture's edit is its properties (03 §5.3, §6.6), in the same window.
  if (ed.swatch?.kind === 'texture')
    return (
      <TextureProperties
        key={`${ed.target.colourId} ${ed.target.styleId}`}
        target={ed.target}
        version={ed.swatch}
      />
    );
  return (
    <div className="colour-editor" data-tt-role="group" data-tt-id="colourEditor">
      <label className="colour-editor-name">
        Name{' '}
        <input
          data-tt-role="textField"
          data-tt-id="colourEditor.name"
          data-tt-command="colour.swatch.set"
          value={nameDraft ?? ed.swatch?.name ?? ''}
          disabled={!ed.swatch}
          onChange={(e) => {
            setNameDraft(e.target.value);
            setNameRefusal(null);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void commitName();
            if (e.key === 'Escape') {
              e.stopPropagation();
              setNameDraft(null);
              setNameRefusal(null);
            }
          }}
          onBlur={() => void commitName()}
        />
      </label>
      <FieldRefusal id="colourEditor.name" text={nameRefusal} />
      <label>
        Kind{' '}
        <select
          data-tt-role="comboBox"
          data-tt-id="colourEditor.kind"
          data-tt-command="colour.swatch.set"
          value={ed.swatch?.kind ?? 'solid'}
          disabled={!ed.swatch}
          onChange={(e) => {
            const kind = e.target.value;
            const t = ed.target;
            if (!t) return;
            // A kind switch changes every style at once: the pending edit is committed first (design note 3 §4.3).
            ed.afterCommit(() => actions.run('colour.swatch.set', { colourId: t.colourId, kind }));
          }}
        >
          {KINDS.map(([kind, label]) => (
            <option
              key={kind}
              value={kind}
              {...optionRef('colourEditor.kind', kind, label, 'colour.swatch.set', {
                colourId: ed.target?.colourId ?? '',
                kind,
              })}
            >
              {label}
            </option>
          ))}
        </select>
      </label>
      {shown?.kind === 'gradient' && (
        <GradientBar
          value={shown}
          selected={stop}
          disabled={disabled}
          onSelect={setStop}
          onChange={(v) => {
            ed.edit(v);
          }}
        />
      )}
      <ColourPickers
        idPrefix="colourEditor"
        colour={colour}
        disabled={disabled}
        onChange={(c) => {
          if (shown) ed.edit(withColour(shown, stop, c));
        }}
      />
      <div className="colour-editor-chips">
        <span
          data-tt-role="image"
          data-tt-id="colourEditor.newChip"
          title="New"
          style={chipStyle(colour ? `linear-gradient(${css(colour)}, ${css(colour)})` : 'transparent')}
        />
        <span
          data-tt-role="image"
          data-tt-id="colourEditor.previousChip"
          title="Previous"
          style={(() => {
            const prev = ed.base ? editedColour(ed.base, stop) : null;
            return chipStyle(prev ? `linear-gradient(${css(prev)}, ${css(prev)})` : 'transparent');
          })()}
        />
      </div>
      <label>
        <input
          type="checkbox"
          data-tt-role="checkbox"
          data-tt-id="colourEditor.deformable"
          data-tt-command="colour.swatch.set"
          data-tt-params={JSON.stringify({
            colourId: ed.target.colourId,
            deformable: !(ed.swatch?.deformable ?? false),
          })}
          checked={ed.swatch?.deformable ?? false}
          disabled={!ed.swatch}
          onChange={(e) => {
            const t = ed.target;
            if (t)
              void actions.run('colour.swatch.set', { colourId: t.colourId, deformable: e.target.checked });
          }}
        />{' '}
        Deformable by bones
      </label>
      {ed.line !== null && (
        <p className="colour-editor-line" role="status" data-tt-role="text" data-tt-id="colourEditor.line">
          {ed.line}
        </p>
      )}
      <div className="dialog-buttons">
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="colourEditor.ok"
          data-tt-command="colour.editor.close"
          data-tt-params={JSON.stringify({ commit: true })}
          onClick={() => void actions.run('colour.editor.close', { commit: true })}
        >
          OK
        </button>
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="colourEditor.cancel"
          data-tt-command="colour.editor.close"
          data-tt-params={JSON.stringify({ commit: false })}
          onClick={() => void actions.run('colour.editor.close', { commit: false })}
        >
          Cancel
        </button>
      </div>
    </div>
  );
}

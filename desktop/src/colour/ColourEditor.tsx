// The colour editor window's body (M7 design note 3 §4.3; 03 §6.2): Name, Kind and Shape, the gradient bar, the colour
// area and its slider with the axis selector, the RGB and HSV fields, Alpha, the new and previous chips, Deformable, OK
// and Cancel. Name, Deformable and every value control change the pending edit only (`useColourEditor`), staged as a
// form's fields are. Kind and Shape send their own `colour.swatch.set`, since they convert every style; the session is
// one step all the same (03 lines 424-425). Shape and the bar are shown for a solid too, disabled. OK and Cancel
// close the editor through the kernel, whose notice commits or drops, so a person's close and an agent's take one path
// (G-5 condition 2).
import { useEffect, useRef, useState, type ChangeEvent } from 'react';

import { useActions } from '../shell/actionsApi';
import { FieldRefusal } from '../shell/FieldRefusal';
import { chosenRef, optionRef } from '../shell/listControl';
import { ColourChip, PreviousChip } from './ColourChip';
import { editedColour, withColour, type EditValue, type Rgba } from './editorModel';
import { ColourPickers } from './ColourPickers';
import { GradientBar } from './GradientBar';
import { TextureProperties } from './TextureProperties';
import { useColourEditor, type EditedSwatch } from './useColourEditor';

/** The two shapes of a gradient (03 line 469). */
const SHAPES = [
  ['linearGradient', 'Linear'],
  ['radialGradient', 'Radial'],
] as const;
/** Kind and Shape (03 lines 468-469) are two lists over the kernel's one `kind`: Gradient takes the shape last shown. */
type Shape = (typeof SHAPES)[number][0];
const shapeOf = (kind: EditedSwatch['kind'] | undefined): Shape | null =>
  kind === 'linearGradient' || kind === 'radialGradient' ? kind : null;
const SOLID_REASON = 'A solid colour has no shape and no stops. Choose Gradient in Kind.';

export function ColourEditor() {
  const ed = useColourEditor();
  const actions = useActions();
  const [stop, setStop] = useState<number | null>(null);
  // The shape Gradient takes when the swatch is solid: the one it last had in this window.
  const [lastShape, setLastShape] = useState<Shape>('linearGradient');
  const nameField = useRef<HTMLInputElement | null>(null);

  const shown: EditValue | null = ed.pending ?? ed.base;
  const colour: Rgba | null = shown ? editedColour(shown, stop) : null;
  const disabled = !ed.target || !shown || ed.swatch?.kind === 'texture';
  const gradient = shapeOf(ed.swatch?.kind);
  const shape = gradient ?? lastShape;

  /** Kind and Shape: the chosen option's declared kind, for every style. */
  const switchKind = (e: ChangeEvent<HTMLSelectElement>) => {
    const kind = chosenRef(e.target)?.params['kind'];
    if (kind !== 'solid' && kind !== 'linearGradient' && kind !== 'radialGradient') return;
    if (kind === ed.swatch?.kind) return;
    setLastShape(shapeOf(kind) ?? shape);
    ed.switchKind(kind);
  };
  /** One option of Kind or Shape. */
  const option = (list: string, value: string, kind: EditedSwatch['kind'], label: string) => (
    <option
      key={value}
      value={value}
      {...optionRef(list, value, label, 'colour.swatch.set', {
        colourId: ed.target?.colourId ?? '',
        kind,
      })}
    >
      {label}
    </option>
  );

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
        key={`${ed.target.colourId} ${ed.target.styleId} ${String(ed.target.session)}`}
        target={ed.target}
        version={ed.swatch}
        formCommitRef={ed.formCommitRef}
      />
    );
  return (
    <div className="colour-editor" data-tt-role="group" data-tt-id="colourEditor">
      {/* What scrolls when the window is too low: the messages and the buttons under it stay (ruling G-37 item 3). */}
      <div className="colour-editor-body">
        <label className="colour-editor-name">
          Name{' '}
          <input
            ref={nameField}
            data-tt-role="textField"
            data-tt-id="colourEditor.name"
            data-tt-gui-only="typing"
            value={ed.name ?? ed.swatch?.name ?? ''}
            disabled={!ed.swatch}
            onChange={(e) => {
              ed.typeName(e.target.value);
            }}
            onKeyDown={(e) => {
              if (e.key === 'Enter') ed.checkName();
              if (e.key === 'Escape') {
                e.stopPropagation();
                ed.typeName(null);
              }
            }}
            onBlur={() => {
              ed.checkName();
            }}
          />
        </label>
        <FieldRefusal id="colourEditor.name" text={ed.nameRefusal} />
        <div className="colour-editor-kinds">
          <label>
            Kind{' '}
            <select
              data-tt-role="comboBox"
              data-tt-id="colourEditor.kind"
              data-tt-command="colour.swatch.set"
              value={gradient ? 'gradient' : 'solid'}
              disabled={!ed.swatch}
              onChange={switchKind}
            >
              {option('colourEditor.kind', 'solid', 'solid', 'Solid')}
              {option('colourEditor.kind', 'gradient', shape, 'Gradient')}
            </select>
          </label>
          <label title={gradient ? undefined : SOLID_REASON}>
            Shape{' '}
            <select
              data-tt-role="comboBox"
              data-tt-id="colourEditor.shape"
              data-tt-command="colour.swatch.set"
              value={shape}
              disabled={!gradient}
              title={gradient ? undefined : SOLID_REASON}
              onChange={switchKind}
            >
              {SHAPES.map(([kind, label]) => option('colourEditor.shape', kind, kind, label))}
            </select>
          </label>
        </div>
        <GradientBar
          value={
            shown?.kind === 'gradient'
              ? shown
              : {
                  kind: 'gradient',
                  stops: colour
                    ? [
                        { index: 0, position: 0, rgba: colour },
                        { index: 1, position: 1, rgba: colour },
                      ]
                    : [],
                }
          }
          selected={gradient ? stop : null}
          disabled={disabled || !gradient}
          disabledReason={gradient ? undefined : SOLID_REASON}
          onSelect={setStop}
          onChange={(v) => {
            ed.edit(v);
          }}
        />
        <ColourPickers
          idPrefix="colourEditor"
          colour={colour}
          disabled={disabled}
          onChange={(c) => {
            if (shown) ed.edit(withColour(shown, stop, c));
          }}
        />
        <div className="colour-editor-chips">
          <ColourChip id="colourEditor.newChip" name="New" colour={colour} />
          <PreviousChip
            id="colourEditor.previousChip"
            title="Previous: go back to the colour the editor opened with"
            disabled={disabled || ed.opened === null}
            colour={ed.opened ? editedColour(ed.opened, stop) : null}
            onClick={() => {
              ed.revert();
            }}
          />
        </div>
        <label>
          <input
            type="checkbox"
            data-tt-role="checkbox"
            data-tt-id="colourEditor.deformable"
            data-tt-gui-only="typing"
            checked={ed.deformable ?? ed.swatch?.deformable ?? false}
            disabled={!ed.swatch}
            onChange={(e) => {
              ed.setDeformable(e.target.checked);
            }}
          />{' '}
          Deformable by bones
        </label>
      </div>
      {ed.line !== null && (
        <p className="colour-editor-line" role="status" data-tt-role="text" data-tt-id="colourEditor.line">
          {ed.line}
        </p>
      )}
      <div className="dialog-buttons">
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
        <button
          type="button"
          className="button-default"
          data-tt-role="button"
          data-tt-id="colourEditor.ok"
          data-tt-command="colour.editor.close"
          data-tt-params={JSON.stringify({ commit: true })}
          onClick={() => {
            // A name the kernel refuses keeps the editor open with the reason under its field.
            void ed.mayAccept().then((may) => {
              if (may) void actions.run('colour.editor.close', { commit: true });
              else nameField.current?.focus();
            });
          }}
        >
          OK
        </button>
      </div>
    </div>
  );
}

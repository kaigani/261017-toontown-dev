// The colour editor window's body (M7 design note 3 §4.3; 03 §6.2): Name, Kind, the colour area and its slider with the
// axis selector, the RGB and HSV fields, Alpha, the new and previous chips, Deformable, OK and Cancel. Every value
// control changes the pending value only (`useColourEditor`), staged as a form's fields are; Name, Kind and Deformable
// are their own `colour.swatch.set` calls; OK and Cancel close the editor through the kernel, whose notice commits or
// drops, so a person's close and an agent's take one path (G-5 condition 2).
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';

import { useActions } from '../shell/actionsApi';
import { FieldRefusal } from '../shell/FieldRefusal';
import { optionRef } from '../shell/listControl';
import { NumericField } from '../shell/NumericField';
import { parseNumber, type Parsed } from '../shell/numeric';
import {
  areaAxes,
  areaPoint,
  clampTo,
  component,
  css,
  editedColour,
  RANGES,
  toHex,
  toHsv,
  withColour,
  withComponent,
  type Axis,
  type EditValue,
  type Hsv,
  type Rgba,
} from './editorModel';
import { chipStyle } from './swatchLayout';
import { useColourEditor } from './useColourEditor';

/** The kinds a solid or gradient converts between (03 §6.4; a texture never converts). */
const KINDS: readonly (readonly [string, string])[] = [
  ['solid', 'Solid'],
  ['linearGradient', 'Linear gradient'],
  ['radialGradient', 'Radial gradient'],
];

const AXES: readonly { axis: Axis; label: string }[] = [
  { axis: 'h', label: 'H' },
  { axis: 's', label: 'S' },
  { axis: 'v', label: 'V' },
  { axis: 'r', label: 'R' },
  { axis: 'g', label: 'G' },
  { axis: 'b', label: 'B' },
];

/** The area's backing size: drawn per pixel, then scaled by the browser. */
const AREA = 64;

/** A typed component outside its range is clamped, not refused (03 §6.2). */
function clampingParse(axis: Axis | 'a') {
  return (text: string): Parsed => {
    const p = parseNumber(text, {});
    return p.ok ? { ok: true, value: clampTo(axis, p.value) } : p;
  };
}

export function ColourEditor() {
  const ed = useColourEditor();
  const actions = useActions();
  const [axis, setAxis] = useState<Axis>('h');
  const [stop, setStop] = useState<number | null>(null);
  // The HSV the controls hold for the colour shown: a grey keeps its hue while its saturation is 0.
  const [held, setHeld] = useState<{ hex: string; hsv: Hsv } | null>(null);
  const [nameDraft, setNameDraft] = useState<string | null>(null);
  const [nameRefusal, setNameRefusal] = useState<string | null>(null);

  const shown: EditValue | null = ed.pending ?? ed.base;
  const colour: Rgba | null = shown ? editedColour(shown, stop) : null;
  const hsv: Hsv | null = colour ? (held?.hex === toHex(colour) ? held.hsv : toHsv(colour)) : null;
  const disabled = !ed.target || !shown || ed.swatch?.kind === 'texture';

  const setColour = (c: Rgba, h?: Hsv) => {
    if (!shown) return;
    setHeld(h ? { hex: toHex(c), hsv: h } : null);
    ed.edit(withColour(shown, stop, c));
  };
  const setAxisValue = (a: Axis | 'a', n: number, base: Hsv | null = hsv) => {
    if (!colour) return;
    if (a === 'h' || a === 's' || a === 'v') {
      const h = { ...(base ?? toHsv(colour)), [a]: Math.min(RANGES[a][1], Math.max(0, n)) };
      setColour(withComponent(colour, a, n, base ?? undefined), h);
    } else setColour(withComponent(colour, a, n));
  };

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
  const [ax, ay] = areaAxes(axis);
  const slider = colour && hsv ? component(colour, axis, hsv) : 0;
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
      {ed.swatch?.kind === 'texture' ? (
        <p data-tt-role="text" data-tt-id="colourEditor.kind">
          Kind: Texture (a texture never converts, 03 §6.4)
        </p>
      ) : (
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
      )}
      {shown?.kind === 'gradient' && (
        <div className="colour-editor-stops" data-tt-role="group" data-tt-id="colourEditor.stops">
          {shown.stops.map((s) => (
            <button
              key={s.index}
              type="button"
              data-tt-role="button"
              data-tt-id={`colourEditor.stop.${String(s.index)}`}
              data-tt-gui-only="typing"
              aria-pressed={(stop ?? shown.stops[0]?.index) === s.index}
              title={`Stop at ${String(Math.round(s.position * 100))}%`}
              style={{ background: css(s.rgba) }}
              onClick={() => {
                setStop(s.index);
              }}
            />
          ))}
        </div>
      )}
      <div className="colour-editor-pickers">
        <ColourArea
          colour={colour}
          hsv={hsv}
          axes={[ax, ay]}
          fixed={axis}
          disabled={disabled}
          onPick={(x, y) => {
            if (!colour || !hsv) return;
            const p = areaPoint(
              axis,
              component(colour, axis, hsv),
              x * RANGES[ax][1],
              (1 - y) * RANGES[ay][1],
              colour.a,
            );
            setColour(p.rgba, p.hsv ?? undefined);
          }}
        />
        <input
          type="range"
          className="colour-editor-slider"
          data-tt-role="slider"
          data-tt-id="colourEditor.slider"
          data-tt-gui-only="typing"
          aria-label={`${axis.toUpperCase()} slider`}
          min={0}
          max={RANGES[axis][1]}
          step={1}
          value={clampTo(axis, slider)}
          disabled={disabled}
          onChange={(e) => {
            setAxisValue(axis, Number(e.target.value));
          }}
        />
      </div>
      <div className="colour-editor-model" data-tt-role="group" data-tt-id="colourEditor.model">
        {AXES.map(({ axis: a, label }) => (
          <div key={a} className="colour-editor-component">
            <input
              type="radio"
              name="colourEditor.axis"
              data-tt-role="radioButton"
              data-tt-id={`colourEditor.axis.${a}`}
              data-tt-gui-only="typing"
              aria-label={`${label} on the slider`}
              checked={axis === a}
              onChange={() => {
                setAxis(a);
              }}
            />
            <NumericField
              id={`colourEditor.field.${a}`}
              label={label}
              value={colour && hsv ? clampTo(a, component(colour, a, hsv)) : 0}
              range={{ min: 0, max: RANGES[a][1], integer: true }}
              guiOnly="typing"
              disabled={disabled}
              parse={clampingParse(a)}
              onCommit={(v) => {
                setAxisValue(a, v);
              }}
            />
          </div>
        ))}
        <div className="colour-editor-component">
          <NumericField
            id="colourEditor.field.a"
            label="Alpha"
            value={colour?.a ?? 255}
            range={{ min: 0, max: 255, integer: true }}
            guiOnly="typing"
            disabled={disabled}
            parse={clampingParse('a')}
            onCommit={(v) => {
              setAxisValue('a', v);
            }}
          />
        </div>
      </div>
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
          onClick={() => void actions.run('colour.editor.close', { commit: true })}
        >
          OK
        </button>
        <button
          type="button"
          data-tt-role="button"
          data-tt-id="colourEditor.cancel"
          data-tt-command="colour.editor.close"
          onClick={() => void actions.run('colour.editor.close', { commit: false })}
        >
          Cancel
        </button>
      </div>
    </div>
  );
}

/** The colour area: the two axes the slider does not show, drawn per pixel with the slider's axis fixed. */
function ColourArea({
  colour,
  hsv,
  axes,
  fixed,
  disabled,
  onPick,
}: {
  colour: Rgba | null;
  hsv: Hsv | null;
  axes: readonly [Axis, Axis];
  fixed: Axis;
  disabled: boolean;
  onPick: (x: number, y: number) => void;
}) {
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const [ax, ay] = axes;
  const fixedShown = colour && hsv ? Math.round(component(colour, fixed, hsv)) : 0;
  useEffect(() => {
    const ctx = canvas.current?.getContext('2d');
    if (!ctx) return;
    const img = ctx.createImageData(AREA, AREA);
    for (let j = 0; j < AREA; j += 1) {
      for (let i = 0; i < AREA; i += 1) {
        const xs = (i / (AREA - 1)) * RANGES[ax][1];
        const ys = (1 - j / (AREA - 1)) * RANGES[ay][1];
        const c = areaPoint(fixed, fixedShown, xs, ys, 255).rgba;
        const o = (j * AREA + i) * 4;
        img.data[o] = c.r;
        img.data[o + 1] = c.g;
        img.data[o + 2] = c.b;
        img.data[o + 3] = 255;
      }
    }
    ctx.putImageData(img, 0, 0);
    // The picture depends only on the slider's axis and its value: a move inside the area redraws nothing.
  }, [ax, ay, fixed, fixedShown]);
  const at = (e: ReactPointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const x = r.width > 0 ? Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) : 0;
    const y = r.height > 0 ? Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)) : 0;
    onPick(x, y);
  };
  const mx = colour && hsv ? component(colour, ax, hsv) / RANGES[ax][1] : 0;
  const my = colour && hsv ? 1 - component(colour, ay, hsv) / RANGES[ay][1] : 0;
  return (
    <div
      className="colour-editor-area"
      data-tt-role="canvas"
      data-tt-id="colourEditor.area"
      data-tt-gui-only="typing"
      aria-disabled={disabled}
      onPointerDown={(e) => {
        if (disabled) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        at(e);
      }}
      onPointerMove={(e) => {
        if (!disabled && e.currentTarget.hasPointerCapture(e.pointerId)) at(e);
      }}
      onPointerUp={(e) => {
        if (e.currentTarget.hasPointerCapture(e.pointerId))
          e.currentTarget.releasePointerCapture(e.pointerId);
      }}
    >
      <canvas ref={canvas} width={AREA} height={AREA} />
      <span
        className="colour-editor-marker"
        style={{ left: `${String(mx * 100)}%`, top: `${String(my * 100)}%` }}
      />
    </div>
  );
}

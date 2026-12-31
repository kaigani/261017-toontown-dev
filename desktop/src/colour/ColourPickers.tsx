// The colour controls the editor and the chooser share (M7 design note 3 §4.3, §4.4; 03 §6.1, §6.2): the colour area
// and its slider with the axis selector, the RGB and HSV fields and Alpha. Typed components outside a range are
// clamped. The controls hold the hue of a grey while its saturation is 0. Each change hands the new colour to
// `onChange`; what it changes (a pending value, a draft) is the caller's.
import { Fragment, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';

import { NumericField } from '../shell/NumericField';
import { parseNumber, type Parsed } from '../shell/numeric';
import {
  areaAxes,
  areaPoint,
  clampTo,
  component,
  RANGES,
  toHex,
  toHsv,
  withComponent,
  type Axis,
  type Hsv,
  type Rgba,
} from './editorModel';

/** The components in two columns; the first of each carries its colour model's heading. */
const AXES: readonly { axis: Axis; label: string; model?: string }[] = [
  { axis: 'h', label: 'H', model: 'HSV' },
  { axis: 's', label: 'S' },
  { axis: 'v', label: 'V' },
  { axis: 'r', label: 'R', model: 'RGB' },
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

export function ColourPickers({
  idPrefix,
  colour,
  alpha = true,
  disabled,
  onChange,
}: {
  /** The controls' ids: `<idPrefix>.area`, `.slider`, `.axis.<a>`, `.field.<a>`, `.alphaSlider`. */
  idPrefix: string;
  colour: Rgba | null;
  disabled: boolean;
  /** Whether Alpha is shown (a field without alpha has none). */
  alpha?: boolean;
  onChange: (c: Rgba) => void;
}) {
  const [axis, setAxis] = useState<Axis>('h');
  // The HSV the controls hold for the colour shown: a grey keeps its hue while its saturation is 0.
  const [held, setHeld] = useState<{ hex: string; hsv: Hsv } | null>(null);
  const hsv: Hsv | null = colour ? (held?.hex === toHex(colour) ? held.hsv : toHsv(colour)) : null;
  const setColour = (c: Rgba, h?: Hsv) => {
    setHeld(h ? { hex: toHex(c), hsv: h } : null);
    onChange(c);
  };
  const setAxisValue = (a: Axis | 'a', n: number, base: Hsv | null = hsv) => {
    if (!colour) return;
    if (a === 'h' || a === 's' || a === 'v') {
      const h = { ...(base ?? toHsv(colour)), [a]: Math.min(RANGES[a][1], Math.max(0, n)) };
      setColour(withComponent(colour, a, n, base ?? undefined), h);
    } else setColour(withComponent(colour, a, n));
  };
  const [ax, ay] = areaAxes(axis);
  const slider = colour && hsv ? component(colour, axis, hsv) : 0;
  return (
    <>
      <div className="colour-editor-pickers">
        <ColourArea
          id={`${idPrefix}.area`}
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
        <div className="colour-editor-component">
          <span className="colour-editor-letter" aria-hidden="true">
            {axis.toUpperCase()}
          </span>
          <input
            type="range"
            className="colour-editor-slider"
            data-tt-role="slider"
            data-tt-id={`${idPrefix}.slider`}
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
      </div>
      <div className="colour-editor-model" data-tt-role="group" data-tt-id={`${idPrefix}.model`}>
        {AXES.map(({ axis: a, label, model }) => (
          <Fragment key={a}>
            {model !== undefined && <span className="colour-editor-model-name">{model}</span>}
            <div className="colour-editor-component">
              <input
                type="radio"
                name={`${idPrefix}.axis`}
                data-tt-role="radioButton"
                data-tt-id={`${idPrefix}.axis.${a}`}
                data-tt-gui-only="typing"
                aria-label={`${label} on the slider`}
                checked={axis === a}
                onChange={() => {
                  setAxis(a);
                }}
              />
              <span className="colour-editor-letter" aria-hidden="true">
                {label}
              </span>
              <NumericField
                id={`${idPrefix}.field.${a}`}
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
          </Fragment>
        ))}
        {alpha && (
          <div className="colour-editor-component colour-editor-alpha">
            <span className="colour-editor-letter" aria-hidden="true">
              Alpha
            </span>
            <input
              type="range"
              className="colour-editor-alpha-slider"
              data-tt-role="slider"
              data-tt-id={`${idPrefix}.alphaSlider`}
              data-tt-gui-only="typing"
              aria-label="Alpha slider"
              min={0}
              max={RANGES.a[1]}
              step={1}
              value={colour?.a ?? 255}
              disabled={disabled}
              onChange={(e) => {
                setAxisValue('a', Number(e.target.value));
              }}
            />
            <NumericField
              id={`${idPrefix}.field.a`}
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
        )}
      </div>
    </>
  );
}

/** The colour area: the two axes the slider does not show, drawn per pixel with the slider's axis fixed. */
function ColourArea({
  id,
  colour,
  hsv,
  axes,
  fixed,
  disabled,
  onPick,
}: {
  id: string;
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
      data-tt-id={id}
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

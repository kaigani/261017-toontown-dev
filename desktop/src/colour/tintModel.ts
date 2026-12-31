// The tint dialogs' arithmetic (M7 design note 3 §5; 03 §4.5, §4.6): the dialog's state as the command it sends, and a
// dry run's answer as the substitutions it previews. Pure: no window, no engine.
import { toHex, type Rgba } from './editorModel';

export interface TintTarget {
  readonly mode: 'offset' | 'blend';
  readonly paletteId: string;
  readonly styleId: string;
}

export interface Offsets {
  mode: 'rgb' | 'hsb';
  red: number;
  green: number;
  blue: number;
  hue: number;
  saturation: number;
  brightness: number;
  alpha: number;
  blending: number;
}

export const OFFSETS: Offsets = {
  mode: 'rgb',
  red: 0,
  green: 0,
  blue: 0,
  hue: 0,
  saturation: 0,
  brightness: 0,
  alpha: 0,
  blending: 100,
};

/** 03 §4.5's ranges. */
export const OFFSET_RANGES: Readonly<Record<Exclude<keyof Offsets, 'mode'>, readonly [number, number]>> = {
  red: [-255, 255],
  green: [-255, 255],
  blue: [-255, 255],
  hue: [-360, 360],
  saturation: [-100, 100],
  brightness: [-100, 100],
  alpha: [-255, 255],
  blending: [0, 100],
};

/** The command and parameters a dialog's state sends: only the active mode's offsets (03 §4.5). */
export function tintCall(
  t: TintTarget,
  offsets: Offsets,
  blend: { colour: Rgba; blending: number },
): { command: string; params: Record<string, unknown> } {
  const at = { paletteId: t.paletteId, styleId: t.styleId };
  if (t.mode === 'blend')
    return {
      command: 'colour.tintBlend.apply',
      params: { ...at, colour: toHex(blend.colour), blending: blend.blending },
    };
  const o = offsets;
  const shift =
    o.mode === 'rgb'
      ? { red: o.red, green: o.green, blue: o.blue }
      : { hue: o.hue, saturation: o.saturation, brightness: o.brightness };
  return {
    command: 'colour.tintOffset.apply',
    params: { ...at, mode: o.mode, ...shift, alpha: o.alpha, blending: o.blending },
  };
}

/** The changed swatches of a dry run's answer: colour id → value after, or null when the answer is malformed. */
export function changedOf(result: unknown): Map<string, Record<string, unknown>> | null {
  if (typeof result !== 'object' || result === null) return null;
  const list = (result as Record<string, unknown>)['changed'];
  if (!Array.isArray(list)) return null;
  const out = new Map<string, Record<string, unknown>>();
  for (const c of list as unknown[]) {
    if (typeof c !== 'object' || c === null) return null;
    const r = c as Record<string, unknown>;
    const after = r['after'];
    if (typeof r['colourId'] !== 'string' || typeof after !== 'object' || after === null) return null;
    out.set(r['colourId'], after as Record<string, unknown>);
  }
  return out;
}

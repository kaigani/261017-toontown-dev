// An effect's page in Properties (06 §2.11, §3; M7 C7.2b, design note reviews/M7-design-effects-window.md §5.1): which
// fields each type shows and in what words. Ranges, units and which parameter can be animated are the kernel's
// (`fx.types.get`), so a field and the command's check cannot disagree. Pure.

import type { NumericRange } from '../shell/numeric';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});
const num = (v: unknown): number | null =>
  typeof v === 'number' && Number.isFinite(v) ? v : typeof v === 'bigint' ? Number(v) : null;

/** The particle effects' element types, whose page is `ParticleFields`. */
export const PARTICLE_PAGES = new Set(['particleNature', 'particleImpact']);
/** The other effect types with a page (a skeleton's is its own). */
export const EFFECT_PAGES = new Set(['colourTransform', 'clipping', 'dropShadow', 'blur', 'shake']);

/** One parameter's control. */
export type EffectRow =
  | {
      readonly kind: 'number';
      readonly param: string;
      readonly label: string;
      readonly step: number;
      /** The slider's end where the field's is too far for one (Wave Time, Half-life: 999). */
      readonly sliderMax?: number;
      readonly group?: string;
    }
  | { readonly kind: 'check'; readonly param: string; readonly label: string }
  | { readonly kind: 'colour'; readonly param: string; readonly label: string }
  | {
      readonly kind: 'choice';
      readonly param: string;
      readonly label: string;
      readonly options: readonly (readonly [string, string])[];
    };

const channels = (kind: 'mult' | 'add', group: string, step: number): EffectRow[] =>
  (['Red', 'Green', 'Blue', 'Alpha'] as const).map((c) => ({
    kind: 'number',
    param: `${kind}${c}`,
    label: c,
    step,
    group,
  }));

export const EFFECT_ROWS: Readonly<Record<string, readonly EffectRow[]>> = {
  colourTransform: [
    ...channels('mult', 'Multiply', 0.01),
    ...channels('add', 'Add', 1),
    { kind: 'check', param: 'flatten', label: 'Flatten' },
  ],
  clipping: [{ kind: 'check', param: 'inverted', label: 'Inverted' }],
  dropShadow: [
    { kind: 'colour', param: 'colour', label: 'Colour' },
    { kind: 'number', param: 'opacity', label: 'Opacity (%)', step: 1 },
    { kind: 'check', param: 'hideElements', label: 'Hide Elements' },
    {
      kind: 'choice',
      param: 'parentColourTransformMode',
      label: 'Parent colour transform',
      options: [
        ['drawingsOnly', 'Drawings only'],
        ['drawingsAndShadow', 'Drawings and shadow'],
        ['shadowOnly', 'Shadow only'],
      ],
    },
  ],
  blur: [
    { kind: 'check', param: 'radial', label: 'All directions' },
    { kind: 'number', param: 'radius', label: 'Radius (px)', step: 0.1 },
    { kind: 'number', param: 'angle', label: 'Angle (°)', step: 1 },
  ],
  shake: [
    {
      kind: 'choice',
      param: 'axis',
      label: 'Axis',
      options: [
        ['x', 'EW'],
        ['y', 'NS'],
        ['xy', 'EW and NS'],
        ['z', 'FB'],
        ['xyz', 'EW, NS and FB'],
      ],
    },
    { kind: 'number', param: 'waveTime', label: 'Wave Time (frames)', step: 1, sliderMax: 60 },
    { kind: 'number', param: 'decayHalfLifeFrames', label: 'Half-life (frames)', step: 0.1, sliderMax: 60 },
    { kind: 'number', param: 'amplitude', label: 'Amplitude (fields)', step: 0.1 },
  ],
};

/** A parameter's name as the function editor and the dialogs show it. */
export function effectChannelLabel(channel: string): string | null {
  for (const rows of Object.values(EFFECT_ROWS)) {
    const row = rows.find((r) => r.param === channel);
    if (row) return row.kind === 'number' && row.group ? `${row.group} ${row.label}` : row.label;
  }
  return null;
}

/** What the kernel says of a type's parameters. */
export interface EffectTypeFacts {
  readonly ranges: Readonly<Record<string, NumericRange>>;
  readonly animatable: ReadonlySet<string>;
}

/** `fx.types.get`'s answer. */
export function parseEffectType(v: unknown): EffectTypeFacts {
  const properties = obj(obj(obj(v)['paramsSchema'])['properties']);
  const ranges: Record<string, NumericRange> = {};
  const animatable = new Set<string>();
  for (const [name, raw] of Object.entries(properties)) {
    const p = obj(raw);
    const min = num(p['minimum']);
    const max = num(p['maximum']);
    if (min !== null && max !== null) ranges[name] = { min, max, integer: p['type'] === 'integer' };
    if (p['animatable'] === true) animatable.add(name);
  }
  return { ranges, animatable };
}

/** An effect, as `fx.get` answers it. */
export interface EffectFacts {
  readonly id: string;
  readonly type: string;
  readonly first: number;
  readonly last: number;
  readonly loops: number;
  readonly animated: boolean;
  /** The scene frames with a keyframe, in order. */
  readonly keyframes: readonly number[];
  /** The elements in a Clipping's mask. */
  readonly mask: readonly string[];
}

export function parseEffect(v: unknown): EffectFacts | null {
  const o = obj(v);
  const start = num(o['startFrame']);
  const duration = num(o['duration']);
  if (typeof o['id'] !== 'string' || typeof o['type'] !== 'string' || start === null || duration === null)
    return null;
  const loops = num(o['loops']) ?? 1;
  const frames = new Set<number>();
  for (const d of Object.values(obj(o['dynamic']))) {
    const keys = obj(d)['keyframes'];
    if (!Array.isArray(keys)) continue;
    for (const k of keys) {
      const f = num(obj(k)['frame']);
      if (f !== null) frames.add(f);
    }
  }
  const slots = Array.isArray(o['slots']) ? o['slots'].map(obj) : [];
  return {
    id: o['id'],
    type: o['type'],
    first: start,
    last: start + duration * loops - 1,
    loops,
    animated: o['animated'] === true,
    keyframes: [...frames].sort((a, b) => a - b),
    mask: slots
      .filter((s) => s['slot'] === 'mask' && Array.isArray(s['attachedIds']))
      .flatMap((s) => s['attachedIds'] as unknown[])
      .filter((x): x is string => typeof x === 'string'),
  };
}

/** The frame whose values the page shows at `frame`: the nearest of the effect's (06 line 248). */
export const nearestFrame = (e: Pick<EffectFacts, 'first' | 'last'>, frame: number): number =>
  Math.min(e.last, Math.max(e.first, frame));

/** The values at a frame, as `fx.params.get` answers them. */
export interface EffectValues {
  readonly values: Readonly<Record<string, unknown>>;
  readonly isKeyframe: boolean;
  /** Drop Shadow: whether its choice of the colour transforms above does anything (SI-258). */
  readonly modeApplies: boolean;
}

export function parseValues(v: unknown): EffectValues {
  const o = obj(v);
  return {
    values: obj(o['values']),
    isKeyframe: o['isKeyframe'] === true,
    modeApplies: obj(o['derived'])['parentColourTransformModeApplies'] !== false,
  };
}

/** What an edit of an animatable value does here (the kernel's `keyMode: auto`), said beforehand. */
export function keyModeText(animated: boolean, isKeyframe: boolean): string {
  if (!animated) return 'No keyframes: a change holds for the whole effect.';
  return isKeyframe ? 'At a keyframe: a change sets it.' : 'A change adds a keyframe here.';
}

/** A shadow's transform in the terms of its fields. A turn that a matrix gave the axes has no field; editing the scale
 *  or the skew drops it, as the command does. */
export interface ShadowParts {
  readonly x: number;
  readonly y: number;
  readonly scaleX: number;
  readonly scaleY: number;
  readonly skew: number;
}

/** A value as a field shows it: no more digits than a person sets. */
export const tidy = (v: number) => Number(v.toFixed(4)) + 0;

export function shadowParts(transform: unknown): ShadowParts {
  const t = obj(transform);
  const at = (axis: string, k: string, d: number) => num(obj(t[axis])[k]) ?? d;
  const yy = at('yAxis', 'y', 1);
  return {
    x: tidy(at('origin', 'x', 0)),
    y: tidy(at('origin', 'y', 0)),
    scaleX: tidy(at('xAxis', 'x', 1)),
    scaleY: tidy(yy),
    skew: yy === 0 ? 0 : tidy((Math.atan(at('yAxis', 'x', 0) / yy) * 180) / Math.PI),
  };
}

const OFFSET = { min: -12, max: 12, step: 0.05 };
const SCALE = { min: -4, max: 4, step: 0.05, skips: 0 };

/** One of the shadow's fields: what it sends to `fx.dropShadow.transform.set`. */
export const SHADOW_FIELDS: readonly {
  readonly part: keyof ShadowParts;
  readonly label: string;
  readonly params: (v: number, now: ShadowParts) => Record<string, unknown>;
  readonly range: NumericRange;
  /** The slider's own range (ruling G-46 item 3): the field and the kernel take more. A scale never stays at `skips`. */
  readonly slider: {
    readonly min: number;
    readonly max: number;
    readonly step: number;
    readonly skips?: number;
  };
}[] = [
  {
    part: 'x',
    label: 'Offset X (fields)',
    params: (v, n) => ({ offset: { x: v, y: n.y } }),
    range: {},
    slider: OFFSET,
  },
  {
    part: 'y',
    label: 'Offset Y (fields)',
    params: (v, n) => ({ offset: { x: n.x, y: v } }),
    range: {},
    slider: OFFSET,
  },
  {
    part: 'scaleX',
    label: 'Scale X',
    params: (v, n) => ({ scale: { x: v, y: n.scaleY } }),
    range: {},
    slider: SCALE,
  },
  {
    part: 'scaleY',
    label: 'Scale Y',
    params: (v, n) => ({ scale: { x: n.scaleX, y: v } }),
    range: {},
    slider: SCALE,
  },
  {
    part: 'skew',
    label: 'Skew (°)',
    params: (v) => ({ skew: v }),
    range: { min: -89, max: 89 },
    slider: { min: -80, max: 80, step: 1 },
  },
];

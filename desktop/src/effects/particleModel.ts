// A particle effect's page (06 §2.11, §3.8; M7 C7.3b, design note reviews/M7-design-particles-window.md §6): which control
// each value has and in what words, and the answers it reads. Ranges, caps, variants and sprite sets are the kernel's
// (`fx.types.get`), so a field and the command's check cannot disagree. Pure.
import type { NumericRange, Parsed } from '../shell/numeric';
import { parseNumber } from '../shell/numeric';
import { parseEffectType } from './effectModel';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const text = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const texts = (v: unknown): string[] =>
  Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];

/** The names of the types and variants. Whatever is not here shows as the kernel names it. */
const NAMES: Readonly<Record<string, string>> = {
  rain: 'Rain',
  snow: 'Snow',
  hail: 'Hail',
  fog: 'Fog',
  cloud: 'Cloud',
  eruption: 'Eruption',
  shatter: 'Shatter',
  magic: 'Magic',
  explosion: 'Explosion',
  splash: 'Splash',
  fire: 'Fire',
  celestial: 'Celestial',
  glitter: 'Glitter',
  bubbles: 'Bubbles',
  radiatingStars: 'Radiating Stars',
  spinningStars: 'Spinning Stars',
  circlingStars: 'Circling Stars',
  blast: 'Blast',
  electricSparks: 'Electric Sparks',
  fireworks: 'Fireworks',
  flame: 'Flame',
  smoke: 'Smoke',
  sparks: 'Sparks',
  fireBurst: 'Fire Burst',
  lightBurst: 'Light Burst',
  meteorRain: 'Meteor Rain',
};
export const particleName = (id: string): string => NAMES[id] ?? id;

export const BACKGROUNDS: readonly (readonly [string, string])[] = [
  ['transparent', 'Transparent'],
  ['darkSkyGradient', 'Dark sky'],
  ['lightSkyGradient', 'Light sky'],
];

/** One number of the page. */
export interface ParticleRow {
  readonly param: string;
  readonly label: string;
  readonly step: number;
  /** The slider's end where the field goes further than one can reach. */
  readonly sliderMax?: number;
  /** A field alone: its slider is the block on the Timeline. */
  readonly field?: true;
}

/** The values with keyframes (06 §3.8.4): `fx.params.set`. */
export const MOTION_ROWS: readonly ParticleRow[] = [
  { param: 'intensity', label: 'Intensity', step: 0.1, sliderMax: 300 },
  { param: 'scale', label: 'Scale (%)', step: 1 },
  { param: 'bounciness', label: 'Bounciness (%)', step: 1 },
  { param: 'speedMin', label: 'Min speed', step: 0.5, sliderMax: 100 },
  { param: 'speedMax', label: 'Max speed', step: 0.5, sliderMax: 100 },
  { param: 'directionEW', label: 'East–west', step: 10 },
  { param: 'directionNS', label: 'North–south', step: 10 },
  { param: 'directionFB', label: 'Front–back', step: 10 },
];

/** The block's own settings (06 §3.8.3): `fx.block.set`. */
export const PARTICLE_ROWS: readonly ParticleRow[] = [
  { param: 'maxParticles', label: 'Max objects', step: 10 },
  { param: 'lifetimeFrames', label: 'Lifetime (frames)', step: 1, sliderMax: 240 },
];
export const REGION_ROWS: readonly ParticleRow[] = [
  { param: 'areaWidth', label: 'Width', step: 10 },
  { param: 'areaHeight', label: 'Height', step: 10 },
  { param: 'areaDepth', label: 'Depth', step: 10 },
  { param: 'floorLevel', label: 'Floor height', step: 10 },
];
export const TIME_ROWS: readonly ParticleRow[] = [
  { param: 'firstFrame', label: 'First frame', step: 1, field: true },
  { param: 'duration', label: 'Duration (frames)', step: 1, field: true },
  { param: 'simulationStart', label: 'Start of simulation', step: 1 },
];

/** A lifetime as its field shows it: −1 is without an end (06 §3.8.3). */
export const lifetimeText = (v: number): string => (v === -1 ? 'unlimited' : String(v));
export const parseLifetime = (typed: string, range: NumericRange): Parsed =>
  /^\s*(unlimited|none)\s*$/i.test(typed) ? { ok: true, value: -1 } : parseNumber(typed, range);

/** What the kernel says of one particle type. */
export interface ParticleTypeFacts {
  readonly type: string;
  readonly ranges: Readonly<Record<string, NumericRange>>;
  readonly variants: readonly string[];
  /** The sprite sets that fit it, its own first. */
  readonly spriteSets: readonly string[];
  readonly cap: number;
}

/** The particle types of `fx.types.get`'s answer, in the kernel's order. */
export function parseParticleTypes(v: unknown): ParticleTypeFacts[] {
  const list = obj(v)['particleTypes'];
  if (!Array.isArray(list)) return [];
  return list.flatMap((raw: unknown) => {
    const o = obj(raw);
    const type = text(o['type']);
    if (type === null) return [];
    return [
      {
        type,
        ranges: parseEffectType(o).ranges,
        variants: texts(o['variants']),
        spriteSets: texts(o['spriteSets']),
        cap: num(o['maxParticles']) ?? 0,
      },
    ];
  });
}

export interface SpriteSetRef {
  readonly id: string;
  readonly name: string;
  readonly particleTypes: readonly string[];
}

/** `fx.spriteSet.list`'s answer. */
export function parseSpriteSets(v: unknown): SpriteSetRef[] {
  const list = obj(v)['spriteSets'];
  if (!Array.isArray(list)) return [];
  return list.flatMap((raw: unknown) => {
    const o = obj(raw);
    const [id, name] = [text(o['id']), text(o['name'])];
    return id === null || name === null ? [] : [{ id, name, particleTypes: texts(o['particleTypes']) }];
  });
}

/** What the page shows: the kernel's `effect_page` (§6.1). */
export interface ParticlePage {
  readonly effectId: string;
  /** The frame it was asked for, and the block's nearest to it, whose values these are. */
  readonly asked: number;
  readonly frame: number;
  readonly inside: boolean;
  /** The effect's frames. */
  readonly first: number;
  readonly last: number;
  readonly index: number;
  readonly count: number;
  /** The first frames of the blocks beside it. */
  readonly previousBlock: number | null;
  readonly nextBlock: number | null;
  readonly blockId: string;
  readonly type: string;
  /** Whether this version knows the type. */
  readonly known: boolean;
  readonly bounces: boolean;
  readonly variant: string | null;
  readonly seed: number;
  readonly spriteSetId: string | null;
  readonly blockFirst: number;
  readonly blockLast: number;
  readonly values: Readonly<Record<string, unknown>>;
  readonly isKeyframe: boolean;
  readonly animated: boolean;
  readonly previousKey: number | null;
  readonly nextKey: number | null;
  /** The drawings on the effect's Sprites row. */
  readonly drawings: number;
  /** The particles at the frame; null while nobody has simulated it. */
  readonly liveCount: number | null;
}

/** The `effect_page` answer, or null for one that cannot be read. */
export function parseParticlePage(v: unknown): ParticlePage | null {
  const o = obj(v);
  const b = obj(o['block']);
  const values = obj(o['values']);
  const must = {
    effectId: text(o['effectId']),
    asked: num(o['asked']),
    frame: num(o['frame']),
    first: num(o['first']),
    last: num(o['last']),
    index: num(b['index']),
    count: num(o['count']),
    blockId: text(b['id']),
    type: text(b['type']),
    seed: num(b['seed']),
    blockFirst: num(values['firstFrame']),
    duration: num(values['duration']),
  };
  if (Object.values(must).includes(null)) return null;
  const { duration, ...whole } = must as { [K in keyof typeof must]: NonNullable<(typeof must)[K]> };
  return {
    ...whole,
    blockLast: whole.blockFirst + duration - 1,
    inside: o['inside'] === true,
    previousBlock: num(o['previousBlock']),
    nextBlock: num(o['nextBlock']),
    known: o['known'] === true,
    bounces: o['bounces'] === true,
    variant: text(b['variant']),
    spriteSetId: text(b['spriteSetId']),
    values,
    isKeyframe: o['isKeyframe'] === true,
    animated: o['animated'] === true,
    previousKey: num(o['previousKey']),
    nextKey: num(o['nextKey']),
    drawings: num(o['drawings']) ?? 0,
    liveCount: num(o['liveCount']),
  };
}

/** The most frames a simulation begins before its block's first frame (06 §3.8.3). */
const PRE_ROLL = 999;

/** The range of a setting's field here: what depends on the block's place stands over the type's. A count over the
 *  type's greatest is sent, and the kernel holds it there (06 §3.8.3). */
export function fieldRange(page: ParticlePage, param: string, type: NumericRange): NumericRange {
  switch (param) {
    case 'maxParticles':
      return { ...(type.min === undefined ? {} : { min: type.min }), integer: true };
    case 'firstFrame':
      return { min: (page.previousBlock ?? 0) + 1, max: page.blockLast, integer: true };
    case 'simulationStart':
      return { min: page.blockFirst - PRE_ROLL, max: page.blockFirst, integer: true };
    default:
      return type;
  }
}

/** Why the page's values cannot be changed here, or null. */
export function whyFixed(page: Pick<ParticlePage, 'known' | 'inside' | 'type'>): string | null {
  if (!page.inside) return 'Move the current frame into the effect to change it.';
  if (!page.known) return `Unknown type: ${page.type}. Choose a type to use this block.`;
  return null;
}

/** What a change of a value with keyframes does here, said beforehand. */
export function particleKeyText(page: Pick<ParticlePage, 'animated' | 'isKeyframe'>): string {
  if (!page.animated) return 'No keyframes: a change holds for the whole block.';
  return page.isKeyframe ? 'At a keyframe: a change sets it.' : 'A change adds a keyframe here.';
}

/** What the function editor's button of a value says (SI-275). */
export const NO_CURVE = 'A block’s values run straight from keyframe to keyframe and have no curve to edit.';

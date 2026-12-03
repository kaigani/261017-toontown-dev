// The Properties panel's transform fields (05 §8.1-§8.2, §1.2; ruling F-5, F-19 item 1; design note 4 §3.7): the node
// read model, the display units and direction suffixes of distances, and the hint a field carries where its channel is
// animated. The component is `TransformFields.tsx`.
import { parseNumber, type NumericRange, type Parsed } from '../shell/numeric';

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Obj) : {});
const num = (v: unknown, d: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);

/** The function editor's owner (every animatable field's control beside it, disabled until then). */
export const FUNCTION_EDITOR_OWNER = 'M6 C6.2';

/** A display unit of distances (05 §1.2: the field is the canonical unit; 1 field = 1 inch = 2.54 cm). */
export type Unit = 'fields' | 'inches' | 'centimetres';
export const UNIT_FACTOR: Readonly<Record<Unit, number>> = { fields: 1, inches: 1, centimetres: 2.54 };
export const UNIT_LABEL: Readonly<Record<Unit, string>> = {
  fields: 'fields',
  inches: 'in',
  centimetres: 'cm',
};

export const unitOf = (v: unknown): Unit => (v === 'inches' || v === 'centimetres' ? v : 'fields');

/** An axis's direction letters (05 §1.2: E / W, N / S, F / B). */
export interface Axis {
  readonly pos: string;
  readonly neg: string;
}
export const AXES: Readonly<Record<'x' | 'y' | 'z', Axis>> = {
  x: { pos: 'E', neg: 'W' },
  y: { pos: 'N', neg: 'S' },
  z: { pos: 'F', neg: 'B' },
};

/** A number as a field shows it: at most six decimals, no float noise from a unit conversion. */
export const tidy = (v: number): string => String(Number(v.toFixed(6)));

/** A distance in display units as a field shows it: with the direction suffix in place of the minus sign when
 *  suffixes are shown (`3.5 E`, `1.25 S`, `2 B`), else signed. */
export function formatDistance(v: number, axis: Axis, suffix: boolean): string {
  if (!suffix || v === 0) return tidy(v);
  return `${tidy(Math.abs(v))} ${v < 0 ? axis.neg : axis.pos}`;
}

/** A typed distance: a signed number, or a number followed by one of the axis's direction letters (either case). */
export function parseDistance(text: string, range: NumericRange, axis: Axis): Parsed {
  const plain = parseNumber(text, range);
  // A number outside the range is that refusal, not "not a distance" (F-45 item 3).
  if (plain.ok || plain.range) return plain;
  const m = /^(.*?)\s*([A-Za-z])$/.exec(text.trim());
  const letter = m?.[2]?.toUpperCase();
  if (m && (letter === axis.pos || letter === axis.neg)) {
    const n = parseNumber(m[1] ?? '', {});
    if (n.ok) return parseNumber(String(letter === axis.neg ? -n.value : n.value), range);
  }
  return text.trim() === ''
    ? plain
    : {
        ok: false,
        problem: `"${text.trim()}" is not a distance: a number, or a number followed by ${axis.pos} or ${axis.neg}.`,
      };
}

/** What `anim.node.get` answers that the fields show. */
export interface NodeFacts {
  readonly kind: string;
  readonly position: { x: number; y: number; z: number };
  readonly rotation: number;
  readonly skew: number;
  readonly scale: { x: number; y: number };
  /** Pegs and skeletons. */
  readonly pivot: { x: number; y: number } | null;
  /** Elements. */
  readonly rotationPivot: { x: number; y: number } | null;
  readonly scalePivot: { x: number; y: number } | null;
  readonly options: Obj;
}

const p2 = (v: unknown): { x: number; y: number } => ({ x: num(obj(v)['x'], 0), y: num(obj(v)['y'], 0) });

export function parseNode(v: unknown): NodeFacts | null {
  const o = obj(v);
  if (typeof o['kind'] !== 'string') return null;
  const s = obj(o['static']);
  const pos = obj(s['position']);
  const scale = obj(s['scale']);
  const pivots = o['kind'] === 'peg' || o['kind'] === 'skeleton';
  return {
    kind: o['kind'],
    position: { x: num(pos['x'], 0), y: num(pos['y'], 0), z: num(pos['z'], 0) },
    rotation: num(s['rotation'], 0),
    skew: num(s['skew'], 0),
    scale: { x: num(scale['x'], 1), y: num(scale['y'], 1) },
    pivot: pivots ? p2(s['pivot']) : null,
    rotationPivot: pivots ? null : p2(s['rotationPivot']),
    scalePivot: pivots ? null : p2(s['scalePivot']),
    options: obj(o['options']),
  };
}

/** The animated values `anim.evaluate {include: ["animated"]}` answers for one node at one frame. */
export interface Animated {
  readonly position: { x: number; y: number; z: number };
  readonly rotation: number;
  readonly skew: number;
  readonly scale: { x: number; y: number };
  readonly pivot: { x: number; y: number };
}

export function parseAnimated(v: unknown): Animated | null {
  const frames = obj(v)['frames'];
  const frame = Array.isArray(frames) ? obj(frames[0]) : {};
  const nodes = frame['nodes'];
  const a = obj(Array.isArray(nodes) ? obj(nodes[0])['animated'] : undefined);
  if (Object.keys(a).length === 0) return null;
  const pos = obj(a['position']);
  const scale = obj(a['scale']);
  return {
    position: { x: num(pos['x'], 0), y: num(pos['y'], 0), z: num(pos['z'], 0) },
    rotation: num(a['rotation'], 0),
    skew: num(a['skew'], 0),
    scale: { x: num(scale['x'], 1), y: num(scale['y'], 1) },
    pivot: p2(a['pivot']),
  };
}

/** How a channel's animated value combines with the static value a field edits. */
export type Combine = 'adds' | 'multiplies';

/** F-5's hint (wording listed in SI-225): where the field's channel is animated at this frame (its animated value is
 *  not the channel's identity), a short line saying the field shows the static value and what the animation does. */
export function hintOf(
  animated: number | null,
  combine: Combine,
  shown: (v: number) => string,
): string | null {
  if (animated === null) return null;
  const identity = combine === 'adds' ? 0 : 1;
  if (Math.abs(animated - identity) < 1e-9) return null;
  return combine === 'adds'
    ? `Static value; the animation adds ${shown(animated)} at this frame.`
    : `Static value; the animation multiplies it by ${tidy(animated)} at this frame.`;
}

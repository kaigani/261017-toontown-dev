// Whether an effect's row in the Timeline shows its icon dimmed (06 §2.7: "when the effect or its parameter elements are
// inactive"; M7 C7.2b, design note 5 §4), and the rows' rules for effects. From what the rows say; pure.
import type { TimelineRow } from '../timeline/model';

/** The types with keyframes of their own (`fx.types.get`: parameters that can be animated), and the parameter the
 *  function editor opens on from a row; null where they have no curve to open (a particle effect's blocks, SI-275). */
export const KEYED_EFFECTS: ReadonlyMap<string, string | null> = new Map([
  ['colourTransform', 'multAlpha'],
  ['blur', 'radius'],
  ['shake', 'amplitude'],
  ['particleNature', null],
  ['particleImpact', null],
]);

const WHY: ReadonlyMap<string, string> = new Map([
  ['switchedOff', 'Effects in Views is off.'],
  ['hidden', 'It is hidden.'],
  ['parametersHidden', 'Its parameter row is hidden.'],
]);

/** Why the effect of `row` does nothing in the views at `frame`, or null when it acts: the kernel's row says at which
 *  frames it acts, so the playhead can move without another read. */
export function whyInactive(row: TimelineRow, frame: number): string | null {
  const acts = row.effect;
  if (!acts) return null;
  if (!acts.frames) return WHY.get(acts.why ?? '') ?? 'It does nothing now.';
  if (frame < acts.frames.start || frame > acts.frames.end) return 'It is not at this frame.';
  return null;
}

/** The effect types but the Skeleton, whose rows have rules of their own (05 §13). */
export const isEffect = (type: string): boolean => EFFECTS.has(type);

const MASKED = new Set(['drawing', 'image', 'media', 'peg']);
const EFFECTS = new Set([
  'colourTransform',
  'clipping',
  'dropShadow',
  'blur',
  'shake',
  'particleNature',
  'particleImpact',
]);

/** Whether rows of `types` go into the parameter row under an effect of `effect` (the kernel's `fits`; its answer
 *  decides at the release). A skeleton's bones and skin have their own rules there. */
export function fitsParameterRow(effect: string, types: readonly string[]): boolean {
  if (effect === 'clipping') return types.every((t) => MASKED.has(t) || EFFECTS.has(t) || t === 'skeleton');
  if (effect === 'particleNature' || effect === 'particleImpact')
    return types.every((t) => t === 'drawing' || t === 'image');
  return true;
}

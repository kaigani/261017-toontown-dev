// Whether an effect's row in the Timeline shows its icon dimmed (06 §2.7: "when the effect or its parameter elements are
// inactive"; M7 C7.2b, design note 5 §4), and the rows' rules for effects. From what the rows and the switch say; pure.
import type { TimelineRow } from '../timeline/model';

/** The types with keyframes of their own (`fx.types.get`: parameters that can be animated), and the parameter the
 *  function editor opens on from a row. */
export const KEYED_EFFECTS: ReadonlyMap<string, string> = new Map([
  ['colourTransform', 'multAlpha'],
  ['blur', 'radius'],
  ['shake', 'amplitude'],
]);

/** Why the effect of `row` does nothing in the views at `frame`, or null when it acts. A parameter row the Timeline does
 *  not show counts as active: its state is not in the rows. */
export function whyInactive(
  row: TimelineRow,
  rows: readonly TimelineRow[],
  frame: number,
  effectsShown: boolean,
): string | null {
  if (!effectsShown) return 'Effects in Views is off.';
  if (!row.visibleInScene || row.hiddenByParent) return 'It is hidden.';
  if (rows.some((r) => r.type === 'effectParameter' && r.parentId === row.elementId && !r.visibleInScene))
    return 'Its parameter row is hidden.';
  if (row.bar && (frame < row.bar.start || frame > row.bar.end)) return 'It is not at this frame.';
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

// The motion point Paste Special's model (05 §15; design note 10 §7). Pure.

/** The options of a motion point paste (01 §12.4 `MotionPointPasteOptions`), by the kernel's names. */
export type PointPasteOptions = Record<(typeof POINT_PROPERTIES)[number][0], boolean>;

/** 05 §15's table: each property, its label, its group, and whether only a copied keyframe has it. */
export const POINT_PROPERTIES = [
  ['x', 'Position X', 'Motion', false],
  ['y', 'Position Y', 'Motion', false],
  ['z', 'Position Z', 'Motion', false],
  ['tension', 'Tension', 'Motion', false],
  ['continuity', 'Continuity', 'Motion', false],
  ['bias', 'Bias', 'Motion', false],
  ['angle', 'Angle', 'Rotation', true],
  ['rotationPivot', 'Pivot (where the target pivot applies to rotation)', 'Rotation', true],
  ['scaleX', 'Scale X', 'Scale', true],
  ['scaleY', 'Scale Y', 'Scale', true],
  ['scalePivot', 'Pivot (where the target pivot applies to scaling)', 'Scale', true],
] as const;

/** Whether the clipboard (`edit.clipboard.get {includeData: true}`'s result) holds a copied keyframe: its item carries
 *  the values at its frame (a control point's does not). */
export function copiedKeyframe(clipboard: unknown): boolean {
  const items = (clipboard as { items?: unknown } | null)?.items;
  const first = Array.isArray(items) ? (items[0] as { values?: unknown } | undefined) : undefined;
  return typeof first?.values === 'object' && first.values !== null;
}

/** Whether any target point's node takes a rotation pivot and a scale pivot (`motion_points`' `pivotApplies`, the rule
 *  the kernel skips with; ruling F-87). Unknown (no read): both, and the kernel skips and reports. */
export interface TargetPivots {
  readonly rotation: boolean;
  readonly scaling: boolean;
}

export const ALL_PIVOTS: TargetPivots = { rotation: true, scaling: true };

/** The targets' pivots from a `motion_points` answer: a pivot row stays enabled when it applies to at least one target
 *  (F-87: the others are skipped and reported after the paste). */
export function targetPivots(answer: unknown): TargetPivots {
  const points = (answer as { points?: unknown } | null)?.points;
  if (!Array.isArray(points) || points.length === 0) return ALL_PIVOTS;
  const takes = (which: 'rotation' | 'scaling') =>
    points.some(
      (q) => (q as { pivotApplies?: Record<string, unknown> } | null)?.pivotApplies?.[which] !== false,
    );
  return { rotation: takes('rotation'), scaling: takes('scaling') };
}

/** Why a row is disabled, or null when it is enabled. */
export function rowOff(
  k: (typeof POINT_PROPERTIES)[number][0],
  keyOnly: boolean,
  keyframe: boolean,
  pivots: TargetPivots,
): string | null {
  if (keyOnly && !keyframe) return 'the copied point is a control point, not a keyframe (05 §15)';
  if (k === 'rotationPivot' && !pivots.rotation)
    return "no selected point's node takes a rotation pivot (its pivot applies to scaling, 05 §2.3)";
  if (k === 'scalePivot' && !pivots.scaling)
    return "no selected point's node takes a scale pivot (its pivot applies to rotation, 05 §2.3)";
  return null;
}

/** The options a paste starts from: every property the copied point has and some target takes. */
export function initialOptions(keyframe: boolean, pivots: TargetPivots = ALL_PIVOTS): PointPasteOptions {
  return Object.fromEntries(
    POINT_PROPERTIES.map(([k, , , keyOnly]) => [k, rowOff(k, keyOnly, keyframe, pivots) === null]),
  ) as PointPasteOptions;
}

const SKIP_WORDS: Record<string, string> = {
  copiedControlPoint: 'the copied point is a control point',
  notCopied: 'not copied',
  targetControlPoint: 'the target is a control point',
  targetChannel: "the target's node has no such channel",
  pivotNotForRotation: "the target's pivot applies to scaling",
  pivotNotForScaling: "the target's pivot applies to rotation",
};

/** The status line after a paste with skipped targets (F-87: reported as the kernel reports them, `skipped:
 *  [{property, reason, pointIds}]`), or null when nothing was skipped. */
export function skippedLine(result: unknown): string | null {
  const skipped = (result as { skipped?: unknown } | null)?.skipped;
  if (!Array.isArray(skipped) || skipped.length === 0) return null;
  const parts = skipped.map((x) => {
    const o = x as { property?: unknown; reason?: unknown; pointIds?: unknown };
    const label = POINT_PROPERTIES.find(([k]) => k === o.property)?.[1] ?? String(o.property);
    const n = Array.isArray(o.pointIds) ? o.pointIds.length : 0;
    const why = SKIP_WORDS[String(o.reason)] ?? String(o.reason);
    return `${label} on ${String(n)} point${n === 1 ? '' : 's'} (${why})`;
  });
  return `Paste Special skipped: ${parts.join('; ')}`;
}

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

/** The options a paste starts from: every property the copied point has. */
export function initialOptions(keyframe: boolean): PointPasteOptions {
  return Object.fromEntries(
    POINT_PROPERTIES.map(([k, , , keyOnly]) => [k, keyframe || !keyOnly]),
  ) as PointPasteOptions;
}

// What a row drag in the layer list does nothing for (ruling F-130 item 7): the window's copy of the kernel's
// `row_drop` refusals (crates/executor/src/timing_gesture.rs), so the list can show a no-drop cursor while the pointer
// is there. A drop onto a row inside the moving set (the row itself or one of its descendants), onto the moving rows'
// own parent, or between rows of a level inside the moving set changes nothing. Into a parameter row (a clipping's mask)
// a type that does not go in shows it too, before the release on which the kernel refuses it with its reason (M7 design
// note 5 §4).
import { fitsParameterRow } from '../effects/effectRow';
import { PARENTABLE, type TimelineRow } from './model';

/**
 * Whether a row drag pressed on `rows[pressed]` and released at `y` (the list's content pixels: the sample's y plus the
 * list's scroll) does nothing. `selected`: the selected rows (a press on a selected row moves them all, else the
 * pressed row alone). `zone`: the layout's `dropZoneBetween` (a drop onto a parent-capable row is between `zone` and
 * `1 - zone` of its height).
 */
export function rowDropRefused(
  rows: readonly TimelineRow[],
  pressed: number,
  selected: ReadonlySet<string>,
  y: number,
  rowHeight: number,
  zone: number,
): boolean {
  const p = rows[pressed];
  if (!p) return false;
  const moving = selected.has(p.elementId)
    ? new Set(rows.filter((r) => selected.has(r.elementId)).map((r) => r.elementId))
    : new Set([p.elementId]);
  const parentOf = new Map(rows.map((r) => [r.elementId, r.parentId]));
  const inside = (id: string | null): boolean => {
    let cur = id;
    const seen = new Set<string>();
    while (cur !== null && !seen.has(cur)) {
      if (moving.has(cur)) return true;
      seen.add(cur);
      cur = parentOf.get(cur) ?? null;
    }
    return false;
  };
  const byId = new Map(rows.map((x) => [x.elementId, x]));
  const misfit = (level: string | null): boolean => {
    const slot = level === null ? undefined : byId.get(level);
    if (slot?.type !== 'effectParameter') return false;
    const effect = slot.parentId === null ? undefined : byId.get(slot.parentId);
    // Rows already in it only change their order.
    const coming = [...moving].filter((m) => parentOf.get(m) !== level).map((m) => byId.get(m)?.type ?? '');
    return effect !== undefined && !fitsParameterRow(effect.type, coming);
  };
  const pos = y / Math.max(1, rowHeight);
  if (!Number.isFinite(pos)) return false;
  const t = Math.max(0, Math.floor(pos));
  const frac = pos - Math.floor(pos);
  const r = rows[t];
  // Below the last row: the end of the top level, never inside what moves.
  if (!r) return false;
  if (PARENTABLE.has(r.type) && frac > zone && frac < 1 - zone) {
    return (
      inside(r.elementId) || misfit(r.elementId) || [...moving].every((m) => parentOf.get(m) === r.elementId)
    );
  }
  const expandedParent = rows[t + 1]?.parentId === r.elementId;
  const level = frac < 0.5 ? r.parentId : expandedParent ? r.elementId : r.parentId;
  return inside(level) || misfit(level);
}
